use num_bigint::{BigInt, BigUint, Sign};
use num_traits::Zero;
use rand::RngCore;
use sha2::{Digest, Sha512};
use thiserror::Error;

pub const SRP_LEN: usize = 256; // 2048-bit modulus

#[derive(Debug, Error)]
pub enum SrpError {
    #[error("Server ephemeral out of bounds")]
    InvalidServerEphemeral,
    #[error("Modulus length invalid: expected {SRP_LEN} bytes, got {0}")]
    InvalidModulus(usize),
    #[error("Bcrypt hashing failed: {0}")]
    Bcrypt(String),
    #[error("Could not find safe parameters after iterations")]
    UnsafeParameters,
}

/// Concatenation of 4 SHA-512 hashes with suffixes 0, 1, 2, 3 producing exactly 256 bytes.
pub fn expand_hash(data: &[u8]) -> [u8; SRP_LEN] {
    let mut out = [0u8; SRP_LEN];
    for i in 0..4u8 {
        let mut hasher = Sha512::new();
        hasher.update(data);
        hasher.update([i]);
        let hash = hasher.finalize();
        out[i as usize * 64..(i as usize + 1) * 64].copy_from_slice(&hash);
    }
    out
}

/// Converts Little-Endian bytes to BigUint.
pub fn le_bytes_to_biguint(bytes: &[u8]) -> BigUint {
    BigUint::from_bytes_le(bytes)
}

/// Converts BigUint to Little-Endian bytes of fixed length (zero-padded).
pub fn biguint_to_le_bytes(n: &BigUint, len: usize) -> Vec<u8> {
    let mut bytes = n.to_bytes_le();
    bytes.resize(len, 0);
    bytes
}

/// Proton Version 4 password hashing (bcrypt + N + expand_hash).
pub fn hash_password_v4(password: &str, salt: &[u8], modulus_le: &[u8]) -> Result<[u8; SRP_LEN], SrpError> {
    // 1. bcrypt with cost 10 and 16-byte salt
    let mut salt_16 = [0u8; 16];
    let copy_len = salt.len().min(16);
    salt_16[..copy_len].copy_from_slice(&salt[..copy_len]);

    let hashed_str = bcrypt::hash_with_salt(password, 10, salt_16)
        .map_err(|e| SrpError::Bcrypt(e.to_string()))?
        .to_string();

    // 2. Concatenate bcrypt string + modulusArray, then expand_hash
    let mut combined = Vec::with_capacity(hashed_str.len() + modulus_le.len());
    combined.extend_from_slice(hashed_str.as_bytes());
    combined.extend_from_slice(modulus_le);

    Ok(expand_hash(&combined))
}

pub struct SrpProofs {
    pub client_ephemeral: Vec<u8>,
    pub client_proof: Vec<u8>,
    pub expected_server_proof: Vec<u8>,
    pub shared_session: Vec<u8>,
}

/// Calculates Proton SRP-6a proofs according to Proton specifications.
pub fn calculate_srp_proofs(
    modulus_le: &[u8],
    server_ephemeral_le: &[u8],
    hashed_password_le: &[u8],
) -> Result<SrpProofs, SrpError> {
    if modulus_le.len() != SRP_LEN {
        return Err(SrpError::InvalidModulus(modulus_le.len()));
    }

    let modulus = le_bytes_to_biguint(modulus_le);
    let generator = BigUint::from(2u32);

    // Multiplier k = expand_hash(generator_le || modulus_le)
    let gen_le = biguint_to_le_bytes(&generator, SRP_LEN);
    let mut gen_mod = Vec::with_capacity(SRP_LEN * 2);
    gen_mod.extend_from_slice(&gen_le);
    gen_mod.extend_from_slice(modulus_le);
    let k_bytes = expand_hash(&gen_mod);
    let multiplier = le_bytes_to_biguint(&k_bytes);

    let server_ephemeral = le_bytes_to_biguint(server_ephemeral_le);
    if server_ephemeral.is_zero() || &server_ephemeral >= &modulus {
        return Err(SrpError::InvalidServerEphemeral);
    }

    let hashed_password = le_bytes_to_biguint(hashed_password_le);
    let modulus_minus_one = &modulus - BigUint::from(1u32);
    let multiplier_reduced = &multiplier % &modulus;

    // Ephemeral parameters: a, A = g^a mod N, u = H(A || B)
    let mut rng = rand::rng();
    let mut client_secret_bytes = [0u8; 32]; // 256 bits of randomness
    rng.fill_bytes(&mut client_secret_bytes);
    let client_secret = le_bytes_to_biguint(&client_secret_bytes);

    let client_ephemeral = generator.modpow(&client_secret, &modulus);
    let client_ephemeral_le = biguint_to_le_bytes(&client_ephemeral, SRP_LEN);

    let mut ab = Vec::with_capacity(SRP_LEN * 2);
    ab.extend_from_slice(&client_ephemeral_le);
    ab.extend_from_slice(server_ephemeral_le);
    let u_bytes = expand_hash(&ab);
    let scrambling_param = le_bytes_to_biguint(&u_bytes);

    if scrambling_param.is_zero() {
        return Err(SrpError::UnsafeParameters);
    }

    // kgx = (multiplier_reduced * (g^x mod N)) mod N
    let gx = generator.modpow(&hashed_password, &modulus);
    let kgx = (&multiplier_reduced * &gx) % &modulus;

    // sharedSessionKeyBase = (server_ephemeral - kgx) mod N
    let base_bi = BigInt::from_biguint(Sign::Plus, server_ephemeral.clone())
        - BigInt::from_biguint(Sign::Plus, kgx);
    let mod_bi = BigInt::from_biguint(Sign::Plus, modulus.clone());
    let base_rem = ((base_bi % &mod_bi) + &mod_bi) % &mod_bi;
    let (_, base_digits) = base_rem.to_u32_digits();
    let shared_session_base = BigUint::new(base_digits);

    // sharedSessionKeyExponent = (u * x + a) mod (N - 1)
    let exp_bi = (&scrambling_param * &hashed_password) + &client_secret;
    let shared_session_exponent = &exp_bi % &modulus_minus_one;

    let shared_session_key = shared_session_base.modpow(&shared_session_exponent, &modulus);
    let shared_session_le = biguint_to_le_bytes(&shared_session_key, SRP_LEN);

    // Client proof: H(A || B || S)
    let mut abs = Vec::with_capacity(SRP_LEN * 3);
    abs.extend_from_slice(&client_ephemeral_le);
    abs.extend_from_slice(server_ephemeral_le);
    abs.extend_from_slice(&shared_session_le);
    let client_proof = expand_hash(&abs);

    // Expected server proof: H(A || M1 || S)
    let mut am1s = Vec::with_capacity(SRP_LEN * 3);
    am1s.extend_from_slice(&client_ephemeral_le);
    am1s.extend_from_slice(&client_proof);
    am1s.extend_from_slice(&shared_session_le);
    let expected_server_proof = expand_hash(&am1s);

    Ok(SrpProofs {
        client_ephemeral: client_ephemeral_le,
        client_proof: client_proof.to_vec(),
        expected_server_proof: expected_server_proof.to_vec(),
        shared_session: shared_session_le,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_expand_hash_produces_256_bytes() {
        let input = b"proton-authenticator-native-rust";
        let out = expand_hash(input);
        assert_eq!(out.len(), 256);

        // Deterministic
        let out2 = expand_hash(input);
        assert_eq!(out, out2);
    }

    #[test]
    fn test_biguint_le_roundtrip() {
        let num = BigUint::from(12345678901234567890u128);
        let le = biguint_to_le_bytes(&num, 256);
        assert_eq!(le.len(), 256);
        let recovered = le_bytes_to_biguint(&le);
        assert_eq!(num, recovered);
    }

    #[test]
    fn test_hash_password_v4_bcrypt() {
        let salt = [42u8; 16];
        let modulus = vec![1u8; 256];
        let res = hash_password_v4("MySecretProtonPass123!", &salt, &modulus);
        assert!(res.is_ok());
        let hashed = res.unwrap();
        assert_eq!(hashed.len(), 256);
    }
}
