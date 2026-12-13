use crate::{AuthenticatorClient, AuthenticatorEntry, AuthenticatorError};

/// Codes belong to a Unix-time interval, not to a particular timer callback.
/// A delayed frame, resume, or clock correction must select the current interval.
#[derive(Default)]
pub struct CodeClock {
    uri: String,
    entry: Option<AuthenticatorEntry>,
    interval: Option<u64>,
    current: String,
    next: String,
}

impl CodeClock {
    pub fn refresh(&mut self, uri: &str, unix_seconds: u64) -> Result<bool, AuthenticatorError> {
        let client = AuthenticatorClient::new();
        if self.uri != uri || self.entry.is_none() {
            self.clear();
            self.entry = Some(client.entry_from_uri(uri.to_owned())?);
            self.uri = uri.to_owned();
        }
        let entry = self.entry.as_ref().unwrap();
        let interval = unix_seconds / u64::from(entry.period().max(1));
        if self.interval == Some(interval) {
            return Ok(false);
        }
        match client.generate_codes(std::slice::from_ref(entry), unix_seconds) {
            Ok(mut codes) => {
                let code = codes.pop().expect("one entry produces one code pair");
                self.current = code.current_code;
                self.next = code.next_code;
                self.interval = Some(interval);
                Ok(true)
            }
            Err(error) => {
                self.clear();
                Err(error)
            }
        }
    }

    pub fn current(&self) -> &str {
        &self.current
    }

    pub fn next(&self) -> &str {
        &self.next
    }

    pub fn period(&self) -> Option<u16> {
        self.entry.as_ref().map(|entry| entry.period().max(1))
    }

    fn clear(&mut self) {
        self.entry = None;
        self.interval = None;
        self.current.clear();
        self.next.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA1_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    fn uri(secret: &str, algorithm: &str, period: u32) -> String {
        format!(
            "otpauth://totp/Test?secret={secret}&algorithm={algorithm}&digits=8&period={period}"
        )
    }

    #[test]
    fn matches_all_rfc_6238_test_vectors() {
        let secrets = [
            SHA1_SECRET,
            "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA",
            "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNA",
        ];
        let vectors = [
            (59, ["94287082", "46119246", "90693936"]),
            (1_111_111_109, ["07081804", "68084774", "25091201"]),
            (1_111_111_111, ["14050471", "67062674", "99943326"]),
            (1_234_567_890, ["89005924", "91819424", "93441116"]),
            (2_000_000_000, ["69279037", "90698825", "38618901"]),
            (20_000_000_000, ["65353130", "77737706", "47863826"]),
        ];
        for (index, algorithm) in ["SHA1", "SHA256", "SHA512"].iter().enumerate() {
            let mut clock = CodeClock::default();
            let uri = uri(secrets[index], algorithm, 30);
            for (timestamp, expected) in vectors {
                clock.refresh(&uri, timestamp).unwrap();
                assert_eq!(
                    clock.current(),
                    expected[index],
                    "{algorithm} at {timestamp}"
                );
            }
        }
    }

    #[test]
    fn delayed_frames_resume_and_clock_corrections_select_the_current_interval() {
        let uri = uri(SHA1_SECRET, "SHA1", 30);
        let mut clock = CodeClock::default();
        clock.refresh(&uri, 29).unwrap();
        let next = clock.next().to_owned();
        // No callback during the first 250 ms (or even the first second).
        assert!(clock.refresh(&uri, 31).unwrap());
        assert_eq!(clock.current(), next);
        assert_eq!(clock.current(), "94287082");
        assert!(!clock.refresh(&uri, 59).unwrap());
        let next = clock.next().to_owned();
        assert!(clock.refresh(&uri, 61).unwrap());
        assert_eq!(clock.current(), next);
        // Resume after many periods, then an NTP correction backwards.
        clock.refresh(&uri, 1_111_111_111).unwrap();
        assert_eq!(clock.current(), "14050471");
        clock.refresh(&uri, 1_111_111_109).unwrap();
        assert_eq!(clock.current(), "07081804");
    }

    #[test]
    fn non_default_periods_and_edits_in_the_same_second_are_respected() {
        let mut clock = CodeClock::default();
        for period in [30, 45, 60] {
            let uri = uri(SHA1_SECRET, "SHA1", period);
            clock.refresh(&uri, u64::from(period - 1)).unwrap();
            assert_eq!(clock.period(), Some(period as u16));
            let next = clock.next().to_owned();
            clock.refresh(&uri, u64::from(period + 1)).unwrap();
            assert_eq!(clock.current(), next);
            assert_eq!(clock.current(), "94287082");
        }
        clock.refresh(&uri(SHA1_SECRET, "SHA1", 30), 59).unwrap();
        let old = clock.current().to_owned();
        clock.refresh(&uri(SHA1_SECRET, "SHA256", 30), 59).unwrap();
        assert_ne!(clock.current(), old);
        assert!(clock.refresh("otpauth://totp/Test?secret=", 59).is_err());
        assert!(clock.current().is_empty() && clock.next().is_empty());
    }
}
