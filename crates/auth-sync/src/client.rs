use reqwest::{Method, header::{HeaderMap, HeaderValue}, redirect::Policy};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use thiserror::Error;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

fn format_http_error(err: &reqwest::Error) -> &'static str {
    if err.is_timeout() {
        "Connection timed out. Check your internet connection."
    } else if err.is_connect() || err.is_request() {
        "Could not reach Proton servers. Check your internet connection."
    } else {
        "Network request failed. Check your internet connection."
    }
}

#[derive(Debug, Error)]
pub enum SyncClientError {
    #[error("{}", format_http_error(.0))]
    Http(#[from] reqwest::Error),
    #[error("Proton API error {code}: {message}")]
    Api { code: u32, message: String },
    #[error("Invalid server response: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Invalid login callback")]
    InvalidCallback,
    #[error("Could not decrypt login session")]
    InvalidPayload,
    #[error("Sign in again to resume sync")]
    Unauthorized,
}

#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Session {
    pub uid: String,
    pub access_token: String,
    pub refresh_token: String,
    pub key_password: String,
    pub email: String,
    pub user_id: String,
}

#[derive(Clone)]
pub struct ProtonApiClient {
    client: reqwest::Client,
    base_url: String,
    pub session: Option<Session>,
}

impl Default for ProtonApiClient {
    fn default() -> Self { Self::new("https://authenticator-api.proton.me") }
}
impl ProtonApiClient {
    pub fn new(base_url: &str) -> Self {
        let mut headers = HeaderMap::new();
        headers.insert("x-pm-appversion", HeaderValue::from_static("linux-authenticator@1.1.6"));
        Self {
            client: reqwest::Client::builder()
                .default_headers(headers)
                .redirect(Policy::none())
                .connect_timeout(std::time::Duration::from_secs(10))
                .timeout(std::time::Duration::from_secs(30))
                .pool_idle_timeout(std::time::Duration::from_secs(10))
                .tcp_keepalive(std::time::Duration::from_secs(30))
                .build()
                .expect("HTTP client"),
            base_url: base_url.trim_end_matches('/').into(),
            session: None,
        }
    }
    fn validate_base_url(&self) -> Result<(), SyncClientError> {
        let allowed_http = self.base_url.starts_with("http://127.0.0.1")
            || self.base_url.starts_with("http://localhost")
            || self.base_url.starts_with("http://[::1]");
        if !self.base_url.starts_with("https://") && !allowed_http {
            return Err(SyncClientError::Api {
                code: 0,
                message: "Insecure HTTP base_url is not allowed".into(),
            });
        }
        Ok(())
    }
    async fn send_request<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        data: Option<Value>,
        include_bearer: bool,
    ) -> Result<T, SyncClientError> {
        self.validate_base_url()?;
        let url = format!("{}/{}", self.base_url, path);
        let max_attempts = if method == Method::GET { 2 } else { 1 };
        let mut response = None;
        for attempt in 0..max_attempts {
            let mut request = self.client.request(method.clone(), &url);
            if let Some(session) = &self.session {
                request = request.header("x-pm-uid", &session.uid);
                if include_bearer {
                    request = request.bearer_auth(&session.access_token);
                }
            }
            if let Some(ref data) = data {
                request = request.json(data);
            }
            match request.send().await {
                Ok(resp) => {
                    response = Some(resp);
                    break;
                }
                Err(err)
                    if attempt + 1 < max_attempts
                        && (err.is_connect() || err.is_request() || err.is_timeout()) =>
                {
                    log::debug!("Retrying transient GET /{path} error: {err:?}");
                    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                }
                Err(err) => return Err(err.into()),
            }
        }
        let response = response.expect("retry loop always resolves");
        if response.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(SyncClientError::Unauthorized);
        }
        let status = response.status();
        let body = response.text().await?;
        let parsed: Result<Value, _> = serde_json::from_str(&body);
        if !status.is_success() {
            let (code, message) = match parsed {
                Ok(ref value) => (
                    value["Code"].as_u64().unwrap_or(status.as_u16() as u64) as u32,
                    value["Error"]
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("HTTP {}", status)),
                ),
                Err(_) => {
                    let snippet: String = body.trim().chars().take(200).collect();
                    let message = if snippet.is_empty() {
                        format!("HTTP {}", status)
                    } else {
                        format!("HTTP {}: {}", status, snippet)
                    };
                    (status.as_u16() as u32, message)
                }
            };
            return Err(SyncClientError::Api { code, message });
        }
        let value = parsed?;
        if value.get("Code").and_then(Value::as_u64) != Some(1000) {
            return Err(SyncClientError::Api {
                code: value["Code"].as_u64().unwrap_or(status.as_u16() as u64) as u32,
                message: value["Error"].as_str().unwrap_or("Request rejected").into(),
            });
        }
        Ok(serde_json::from_value(value)?)
    }
    pub async fn request<T: DeserializeOwned>(&self, method: Method, path: &str, data: Option<Value>) -> Result<T, SyncClientError> {
        self.send_request(method, path, data, true).await
    }
    pub async fn refresh(&mut self) -> Result<(), SyncClientError> {
        let session = self.session.as_ref().ok_or(SyncClientError::Unauthorized)?;
        let value: Value = self.send_request(Method::POST, "auth/refresh", Some(serde_json::json!({
            "ResponseType": "token", "GrantType": "refresh_token", "RefreshToken": session.refresh_token,
            "RedirectURI": "https://protonmail.com"
        })), false).await?;
        let new_access = value["AccessToken"].as_str().ok_or(SyncClientError::InvalidPayload)?.to_owned();
        let new_refresh = value["RefreshToken"].as_str().ok_or(SyncClientError::InvalidPayload)?.to_owned();
        let session = self.session.as_mut().ok_or(SyncClientError::Unauthorized)?;
        session.access_token.zeroize();
        session.refresh_token.zeroize();
        session.access_token = new_access;
        session.refresh_token = new_refresh;
        Ok(())
    }
    pub async fn consume_fork(&mut self, fragment: &str, expected_state: &str) -> Result<(), SyncClientError> {
        use base64::{Engine, engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD, URL_SAFE}};
        let params: std::collections::HashMap<_,_> = url::form_urlencoded::parse(fragment.as_bytes()).into_owned().collect();
        if params.get("state").map(String::as_str) != Some(expected_state) { return Err(SyncClientError::InvalidCallback); }
        let selector = params.get("selector").filter(|s| !s.is_empty() && s.len() <= 1024).ok_or(SyncClientError::InvalidCallback)?;
        let encoded = params.get("sk").ok_or(SyncClientError::InvalidCallback)?;
        let key = Zeroizing::new(
            URL_SAFE_NO_PAD.decode(encoded).or_else(|_| URL_SAFE.decode(encoded)).map_err(|_| SyncClientError::InvalidCallback)?
        );
        let value: Value = self.request(Method::GET, &format!("auth/v4/sessions/forks/{}", urlencoding::encode(selector)), None).await?;
        let encrypted = STANDARD.decode(value["Payload"].as_str().ok_or(SyncClientError::InvalidPayload)?).map_err(|_| SyncClientError::InvalidPayload)?;
        let version = params.get("pv").map(String::as_str).unwrap_or("1");
        let plaintext = Zeroizing::new(decrypt_fork(&key, &encrypted, version)?);
        let payload: Value = serde_json::from_slice(&plaintext)?;
        let field = |name: &str| value[name].as_str().map(str::to_owned).ok_or(SyncClientError::InvalidPayload);
        self.session = Some(Session { uid: field("UID")?, access_token: field("AccessToken")?, refresh_token: field("RefreshToken")?,
            key_password: payload["keyPassword"].as_str().ok_or(SyncClientError::InvalidPayload)?.into(), email: String::new(), user_id: field("UserID")? });
        Ok(())
    }
}

fn decrypt_fork(key: &[u8], data: &[u8], version: &str) -> Result<Vec<u8>, SyncClientError> {
    use aes_gcm::{Aes256Gcm, AesGcm, KeyInit, aead::{Aead, Payload, consts::U16}};
    let n = if version == "3" { 12 } else { 16 };
    if data.len() < n + 16 || key.len() != 32 || !matches!(version, "1" | "2" | "3") { return Err(SyncClientError::InvalidPayload); }
    let payload = Payload { msg: &data[n..], aad: if version == "1" { b"" } else { b"fork" } };
    let decrypted = if n == 12 {
        Aes256Gcm::new_from_slice(key)
            .map_err(|_| SyncClientError::InvalidPayload)?
            .decrypt(data[..n].into(), payload)
    } else {
        AesGcm::<aes_gcm::aes::Aes256, U16>::new_from_slice(key)
            .map_err(|_| SyncClientError::InvalidPayload)?
            .decrypt(data[..n].into(), payload)
    };
    decrypted.map_err(|_| SyncClientError::InvalidPayload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::{Read, Write}, net::TcpListener, thread};

    fn spawn_once(status_line: &'static str, content_type: &'static str, body: &'static str) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            let mut data = Vec::new();
            let end = loop {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                data.push(byte[0]);
                if data.ends_with(b"\r\n\r\n") {
                    break data.len();
                }
            };
            let headers = String::from_utf8_lossy(&data).into_owned();
            let length = headers.lines().find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().unwrap())
            }).unwrap_or(0);
            data.resize(end + length, 0);
            stream.read_exact(&mut data[end..]).unwrap();
            write!(
                stream,
                "HTTP/1.1 {status_line}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            ).unwrap();
            headers
        });
        (url, handle)
    }

    #[tokio::test]
    async fn refresh_omits_expired_bearer_header_and_keeps_uid() {
        let (url, handle) = spawn_once(
            "200 OK",
            "application/json",
            r#"{"Code":1000,"AccessToken":"new-access","RefreshToken":"new-refresh"}"#,
        );
        let mut client = ProtonApiClient::new(&url);
        client.session = Some(Session {
            uid: "uid-123".into(),
            access_token: "expired-access".into(),
            refresh_token: "old-refresh".into(),
            key_password: "pw".into(),
            email: "a@b.c".into(),
            user_id: "u1".into(),
        });
        client.refresh().await.unwrap();
        let headers = handle.join().unwrap();
        let lower = headers.to_ascii_lowercase();
        assert!(lower.contains("x-pm-uid: uid-123"), "missing x-pm-uid header: {headers}");
        assert!(!lower.contains("authorization:"), "refresh must omit expired bearer header: {headers}");
        let session = client.session.unwrap();
        assert_eq!(session.access_token, "new-access");
        assert_eq!(session.refresh_token, "new-refresh");
    }

    #[tokio::test]
    async fn non_json_http_error_surfaces_status_and_body_snippet() {
        let (url, handle) = spawn_once(
            "502 Bad Gateway",
            "text/html",
            "<html><body>502 Bad Gateway</body></html>",
        );
        let client = ProtonApiClient::new(&url);
        let err = client.request::<Value>(Method::GET, "authenticator/v1/entry", None).await.unwrap_err();
        handle.join().unwrap();
        match err {
            SyncClientError::Api { code, message } => {
                assert_eq!(code, 502);
                assert!(message.contains("502"), "unexpected message: {message}");
                assert!(message.contains("Bad Gateway"), "unexpected message: {message}");
            }
            other => panic!("expected Api error, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn refresh_missing_refresh_token_does_not_overwrite_access_token() {
        let (url, handle) = spawn_once(
            "200 OK",
            "application/json",
            r#"{"Code":1000,"AccessToken":"new-access"}"#,
        );
        let mut client = ProtonApiClient::new(&url);
        client.session = Some(Session {
            uid: "uid-123".into(),
            access_token: "old-access".into(),
            refresh_token: "old-refresh".into(),
            key_password: "pw".into(),
            email: "a@b.c".into(),
            user_id: "u1".into(),
        });
        let err = client.refresh().await.unwrap_err();
        handle.join().unwrap();
        assert!(matches!(err, SyncClientError::InvalidPayload));
        let session = client.session.unwrap();
        assert_eq!(session.access_token, "old-access");
        assert_eq!(session.refresh_token, "old-refresh");
    }

    #[tokio::test]
    async fn external_http_base_url_is_rejected() {
        let client = ProtonApiClient::new("http://authenticator-api.proton.me");
        let err = client.request::<Value>(Method::GET, "authenticator/v1/entry", None).await.unwrap_err();
        assert!(matches!(err, SyncClientError::Api { .. }));
    }

    #[tokio::test]
    async fn get_retries_once_on_dropped_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let handle = thread::spawn(move || {
            // First connection: drop immediately to simulate a stale keep-alive socket.
            let (stream1, _) = listener.accept().unwrap();
            drop(stream1);

            // Second connection: read request and respond normally.
            let (mut stream2, _) = listener.accept().unwrap();
            stream2.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            let mut data = Vec::new();
            loop {
                let mut byte = [0];
                stream2.read_exact(&mut byte).unwrap();
                data.push(byte[0]);
                if data.ends_with(b"\r\n\r\n") {
                    break;
                }
            }
            let body = r#"{"Code":1000,"ok":true}"#;
            write!(
                stream2,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            ).unwrap();
        });

        let client = ProtonApiClient::new(&url);
        let value: Value = client.request(Method::GET, "authenticator/v1/entry", None).await.unwrap();
        handle.join().unwrap();
        assert_eq!(value["ok"], Value::Bool(true));
    }

    #[tokio::test]
    async fn http_error_message_hides_raw_url() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let handle = thread::spawn(move || {
            for _ in 0..2 {
                if let Ok((stream, _)) = listener.accept() {
                    drop(stream);
                }
            }
        });

        let client = ProtonApiClient::new(&url);
        let err = client.request::<Value>(Method::GET, "authenticator/v1/entry", None).await.unwrap_err();
        handle.join().unwrap();
        let message = err.to_string();
        assert!(!message.contains("http://"), "raw URL leaked: {message}");
        assert!(!message.contains("https://"), "raw URL leaked: {message}");
        assert!(!message.contains("authenticator/v1/entry"), "raw path leaked: {message}");
    }
}
