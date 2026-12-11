//! Offline license codes: Ed25519-signed text, verified without any network.
//!
//! Format (`NZLIC1:` + Base64URL, no padding):
//!
//! ```text
//! NZLIC1: base64url( payload JSON bytes || 64-byte Ed25519 signature )
//! ```
//!
//! The signature covers exactly the payload bytes that precede it. The app
//! only ever holds the public key below; the private key is created and kept
//! by the owner with `cargo run --bin nzlicgen -- keygen` (see
//! `src/bin/nzlicgen.rs`). Verification is fully offline: the code is checked
//! against this machine's hardware ID and the local clock.

use base64::Engine;
use ed25519_dalek::Verifier;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;

/// Prefix for version 1 license codes.
pub const CODE_PREFIX: &str = "NZLIC1:";
/// Length of an Ed25519 signature in bytes.
pub const SIGNATURE_LEN: usize = 64;
/// Longest code accepted from user input, after whitespace is stripped.
pub const MAX_CODE_LEN: usize = 8 * 1024;
/// Longest payload accepted after decoding.
pub const MAX_PAYLOAD_LEN: usize = 4 * 1024;

/// Production Ed25519 public key (32 bytes as lowercase hex), minted by
/// `nzlicgen keygen` on the owner's machine. The matching private key is
/// never part of this repository.
pub const PRODUCTION_PUBLIC_KEY: &str = "98da279db28ad4a9da8e07cf65fc7b89bf5425542fbba3852039626f5dc2b1ad";

/// License tier. Declaration order is the privilege order: User < Tester <
/// Developer, so `>=` comparisons are the entitlement check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// No code, or a code that no longer verifies.
    #[default]
    User,
    Tester,
    Developer,
}

impl Role {
    /// True when this role grants at least `required`.
    pub fn allows(self, required: Role) -> bool {
        self >= required
    }

    /// Display name used on the License card.
    pub fn label(self) -> &'static str {
        match self {
            Role::User => "User",
            Role::Tester => "Tester",
            Role::Developer => "Developer",
        }
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// The signed part of a license code.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LicensePayload {
    pub role: Role,
    /// Lowercase hex SHA-256 of the machine id string this code is bound to.
    pub hwid: String,
    /// Unix seconds after which the code stops validating; `None` never expires.
    #[serde(default)]
    pub expires: Option<i64>,
    /// Free-form label for who the code was issued to.
    #[serde(default)]
    pub name: Option<String>,
}

/// Why a code was rejected, or why the machine has no usable identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LicenseError {
    EmptyCode,
    WrongPrefix,
    TooLong,
    InvalidBase64,
    Truncated,
    InvalidPayload(String),
    BadSignature,
    WrongMachine,
    Expired { expires: i64 },
    MachineIdUnavailable,
    /// The compiled-in public key cannot be parsed (a build-time mistake).
    BadPublicKey,
}

impl fmt::Display for LicenseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyCode => write!(f, "Paste a license code first."),
            Self::WrongPrefix => write!(
                f,
                "That is not a license code (expected the NZLIC1: prefix)."
            ),
            Self::TooLong => write!(f, "That code is too long to be a license."),
            Self::InvalidBase64 => write!(f, "The license code is corrupted (bad encoding)."),
            Self::Truncated => write!(f, "The license code is truncated."),
            Self::InvalidPayload(_) => write!(f, "The license code does not contain a valid license."),
            Self::BadSignature => write!(
                f,
                "The license signature is invalid. The code is corrupted or forged."
            ),
            Self::WrongMachine => write!(f, "This license was issued for a different machine."),
            Self::Expired { expires } => write!(
                f,
                "This license expired on {}.",
                format_utc_date(*expires)
            ),
            Self::MachineIdUnavailable => write!(
                f,
                "This machine's hardware ID could not be read, so no license can be validated."
            ),
            Self::BadPublicKey => write!(f, "The built-in license public key is invalid."),
        }
    }
}

impl std::error::Error for LicenseError {}

/// This machine's identity as used by licenses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineId {
    /// The Windows MachineGuid string exactly as read from the registry.
    pub guid: String,
    /// Lowercase hex SHA-256 of `guid`; this is what a code pins.
    pub hash: String,
    /// First 16 hex characters of `hash`, grouped in fours for display.
    pub short: String,
}

/// Canonical bytes that are signed and carried by a code.
pub fn payload_bytes(payload: &LicensePayload) -> Result<Vec<u8>, LicenseError> {
    serde_json::to_vec(payload).map_err(|error| LicenseError::InvalidPayload(error.to_string()))
}

/// Assemble a code from payload bytes and the signature over exactly them.
pub fn encode_signed(payload: &[u8], signature: &[u8; SIGNATURE_LEN]) -> String {
    let mut bytes = Vec::with_capacity(payload.len() + SIGNATURE_LEN);
    bytes.extend_from_slice(payload);
    bytes.extend_from_slice(signature);
    format!("{CODE_PREFIX}{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

/// Verify a code against the production public key and return its role.
pub fn verify(code: &str, current_hwid_hash: &str, now: i64) -> Result<Role, LicenseError> {
    verified_license(code, current_hwid_hash, now).map(|payload| payload.role)
}

/// Verify against the production key and return the whole payload (the UI
/// needs `expires` for the status line).
pub fn verified_license(
    code: &str,
    current_hwid_hash: &str,
    now: i64,
) -> Result<LicensePayload, LicenseError> {
    verify_with_public_key(PRODUCTION_PUBLIC_KEY, code, current_hwid_hash, now)
}

/// Verify a code against an explicit public key (hex). Used by tests and by
/// the generator's self-check; the app always goes through `verify`.
pub fn verify_with_public_key(
    public_key_hex: &str,
    code: &str,
    current_hwid_hash: &str,
    now: i64,
) -> Result<LicensePayload, LicenseError> {
    let key = parse_public_key(public_key_hex)?;
    let (payload, signature) = decode(code)?;
    let signature = ed25519_dalek::Signature::from_bytes(&signature);
    key.verify(&payload, &signature)
        .map_err(|_| LicenseError::BadSignature)?;
    let payload: LicensePayload = serde_json::from_slice(&payload)
        .map_err(|error| LicenseError::InvalidPayload(error.to_string()))?;
    if !payload.hwid.trim().eq_ignore_ascii_case(current_hwid_hash.trim()) {
        return Err(LicenseError::WrongMachine);
    }
    if let Some(expires) = payload.expires
        && now > expires
    {
        return Err(LicenseError::Expired { expires });
    }
    Ok(payload)
}

/// Split a code into payload bytes and its signature. Never panics on input.
pub fn decode(code: &str) -> Result<(Vec<u8>, [u8; SIGNATURE_LEN]), LicenseError> {
    let mut normalized = String::with_capacity(code.len().min(MAX_CODE_LEN));
    for character in code.chars() {
        if character.is_ascii_whitespace() {
            continue;
        }
        if normalized.len() + character.len_utf8() > MAX_CODE_LEN {
            return Err(LicenseError::TooLong);
        }
        normalized.push(character);
    }
    if normalized.is_empty() {
        return Err(LicenseError::EmptyCode);
    }
    let Some(body) = strip_prefix(&normalized) else {
        return Err(LicenseError::WrongPrefix);
    };
    if body.is_empty() {
        return Err(LicenseError::Truncated);
    }
    if body.contains('=') {
        return Err(LicenseError::InvalidBase64);
    }
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(body)
        .map_err(|_| LicenseError::InvalidBase64)?;
    if bytes.len() <= SIGNATURE_LEN {
        return Err(LicenseError::Truncated);
    }
    let payload_len = bytes.len() - SIGNATURE_LEN;
    if payload_len > MAX_PAYLOAD_LEN {
        return Err(LicenseError::TooLong);
    }
    let (payload, signature) = bytes.split_at(payload_len);
    let mut signature_bytes = [0u8; SIGNATURE_LEN];
    signature_bytes.copy_from_slice(signature);
    Ok((payload.to_vec(), signature_bytes))
}

/// Strip `NZLIC1:` case-insensitively without slicing through a char boundary.
fn strip_prefix(code: &str) -> Option<&str> {
    if code.get(..CODE_PREFIX.len())?.eq_ignore_ascii_case(CODE_PREFIX) {
        Some(&code[CODE_PREFIX.len()..])
    } else {
        None
    }
}

fn parse_public_key(hex: &str) -> Result<ed25519_dalek::VerifyingKey, LicenseError> {
    let bytes = decode_hex_32(hex.trim()).ok_or(LicenseError::BadPublicKey)?;
    ed25519_dalek::VerifyingKey::from_bytes(&bytes).map_err(|_| LicenseError::BadPublicKey)
}

fn decode_hex_32(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (index, chunk) in hex.as_bytes().chunks_exact(2).enumerate() {
        let high = hex_value(chunk[0])?;
        let low = hex_value(chunk[1])?;
        out[index] = (high << 4) | low;
    }
    Some(out)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Lowercase hex encoding.
pub fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

/// Lowercase hex SHA-256 of the machine id string.
pub fn hash_machine_id(guid: &str) -> String {
    hex_lower(&Sha256::digest(guid.as_bytes()))
}

/// First 16 hex characters of `hash`, grouped in fours: `0123-4567-89ab-cdef`.
pub fn display_hwid(hash: &str) -> String {
    let head: String = hash.chars().take(16).collect();
    let mut out = String::new();
    for (index, chunk) in head.as_bytes().chunks(4).enumerate() {
        if index > 0 {
            out.push('-');
        }
        out.push_str(std::str::from_utf8(chunk).unwrap_or_default());
    }
    out
}

/// Current Unix time in seconds; 0 when the clock is before 1970.
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0)
}

/// Format Unix seconds as `YYYY-MM-DD` in UTC.
pub fn format_utc_date(seconds: i64) -> String {
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    format!("{year:04}-{month:02}-{day:02}")
}

/// Howard Hinnant's days-to-civil conversion (proleptic Gregorian, UTC).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month as u32, day as u32)
}

/// This machine's `MachineId`, read once and cached for the process lifetime.
/// `None` means the registry read failed and no license can validate here.
pub fn machine_id() -> Option<MachineId> {
    static CACHED: std::sync::OnceLock<Option<MachineId>> = std::sync::OnceLock::new();
    CACHED
        .get_or_init(|| {
            read_machine_guid().map(|guid| {
                let hash = hash_machine_id(&guid);
                let short = display_hwid(&hash);
                MachineId { guid, hash, short }
            })
        })
        .clone()
}

/// Read `HKLM\SOFTWARE\Microsoft\Cryptography\MachineGuid`.
fn read_machine_guid() -> Option<String> {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };

    let mut key = HKEY::default();
    // SAFETY: the subkey and value names are static, NUL-terminated wide
    // strings; `key` is a valid out-pointer and is closed below.
    let opened = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            windows::core::w!("SOFTWARE\\Microsoft\\Cryptography"),
            0,
            KEY_READ,
            &mut key,
        )
    };
    if opened.0 != 0 {
        return None;
    }
    let mut buffer = [0u16; 256];
    let mut size = (buffer.len() * std::mem::size_of::<u16>()) as u32;
    let mut kind = REG_SZ;
    // SAFETY: the buffer is 512 bytes and `size` describes its capacity;
    // the call writes at most `size` bytes and updates it to the real length.
    let read = unsafe {
        RegQueryValueExW(
            key,
            windows::core::w!("MachineGuid"),
            None,
            Some(&mut kind),
            Some(buffer.as_mut_ptr().cast::<u8>()),
            Some(&mut size),
        )
    };
    // SAFETY: `key` was opened above and is not used again.
    unsafe {
        let _ = RegCloseKey(key);
    }
    if read.0 != 0 {
        return None;
    }
    let len = (size as usize / std::mem::size_of::<u16>()).min(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..len]);
    let trimmed = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    if kind.0 != REG_SZ.0 || trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    /// Throwaway test key. Never the production key.
    fn test_signing_key() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }

    const TEST_HWID: &str =
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const OTHER_HWID: &str =
        "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
    const NOW: i64 = 1_700_000_000;

    fn issue(
        signing: &SigningKey,
        role: Role,
        hwid: &str,
        expires: Option<i64>,
        name: Option<&str>,
    ) -> String {
        let payload = LicensePayload {
            role,
            hwid: hwid.to_string(),
            expires,
            name: name.map(str::to_string),
        };
        let bytes = payload_bytes(&payload).unwrap();
        let signature = signing.sign(&bytes);
        encode_signed(&bytes, &signature.to_bytes())
    }

    fn test_public_key() -> String {
        hex_lower(&test_signing_key().verifying_key().to_bytes())
    }

    fn check(code: &str, hwid: &str, now: i64) -> Result<LicensePayload, LicenseError> {
        verify_with_public_key(&test_public_key(), code, hwid, now)
    }

    #[test]
    fn every_role_round_trips() {
        let signing = test_signing_key();
        for role in [Role::User, Role::Tester, Role::Developer] {
            let code = issue(&signing, role, TEST_HWID, None, Some("tester label"));
            let payload = check(&code, TEST_HWID, NOW).expect("valid code");
            assert_eq!(payload.role, role);
            assert_eq!(payload.hwid, TEST_HWID);
            assert_eq!(payload.name.as_deref(), Some("tester label"));
            assert_eq!(verify_with_public_key(&test_public_key(), &code, TEST_HWID, NOW), Ok(payload));
        }
    }

    #[test]
    fn tampered_payload_is_rejected() {
        let signing = test_signing_key();
        let code = issue(&signing, Role::Tester, TEST_HWID, Some(NOW + 100), None);
        let (mut payload, signature) = decode(&code).unwrap();
        let last = payload.len() - 1;
        payload[last] ^= 0x01;
        let tampered = encode_signed(&payload, &signature);
        assert_eq!(check(&tampered, TEST_HWID, NOW), Err(LicenseError::BadSignature));
    }

    #[test]
    fn tampering_the_signature_is_rejected() {
        let signing = test_signing_key();
        let code = issue(&signing, Role::Developer, TEST_HWID, None, None);
        let (payload, mut signature) = decode(&code).unwrap();
        signature[0] ^= 0x01;
        let tampered = encode_signed(&payload, &signature);
        assert_eq!(check(&tampered, TEST_HWID, NOW), Err(LicenseError::BadSignature));
    }

    #[test]
    fn wrong_hwid_is_rejected() {
        let signing = test_signing_key();
        let code = issue(&signing, Role::Tester, TEST_HWID, Some(NOW + 100), None);
        assert_eq!(check(&code, OTHER_HWID, NOW), Err(LicenseError::WrongMachine));
    }

    #[test]
    fn expired_tester_is_rejected() {
        let signing = test_signing_key();
        let expires = NOW - 1;
        let code = issue(&signing, Role::Tester, TEST_HWID, Some(expires), None);
        assert_eq!(
            check(&code, TEST_HWID, NOW),
            Err(LicenseError::Expired { expires })
        );
    }

    #[test]
    fn the_expiry_is_inclusive() {
        let signing = test_signing_key();
        let code = issue(&signing, Role::Tester, TEST_HWID, Some(NOW), None);
        assert!(check(&code, TEST_HWID, NOW).is_ok());
        assert_eq!(
            check(&code, TEST_HWID, NOW + 1),
            Err(LicenseError::Expired { expires: NOW })
        );
    }

    #[test]
    fn developer_without_expiry_is_accepted() {
        let signing = test_signing_key();
        let code = issue(&signing, Role::Developer, TEST_HWID, None, None);
        let payload = check(&code, TEST_HWID, NOW + 10_000_000).expect("no expiry");
        assert_eq!(payload.role, Role::Developer);
        assert_eq!(payload.expires, None);
    }

    #[test]
    fn malformed_and_empty_codes_are_rejected_without_panic() {
        let signing = test_signing_key();
        let valid = issue(&signing, Role::Tester, TEST_HWID, None, None);
        let cases = vec![
            String::new(),
            "   \t\r\n  ".to_string(),
            "NZLIC1:".to_string(),
            "NZLIC1:=".to_string(),
            "NZLIC1:!!!!".to_string(),
            "NZLIC1:AAAA".to_string(),
            "NZLIC1:AAAA=".to_string(),
            "hello world".to_string(),
            "NZCFG1:AAAA".to_string(),
            "nzlic1:AAAA".to_string(),
            "NZLIC1:.\u{1F600}".to_string(),
            format!("NZLIC1:{}", "A".repeat(MAX_CODE_LEN + 1)),
            valid.chars().take(valid.len() - 10).collect::<String>(),
            valid.replace("NZLIC1:", ""),
        ];
        for case in cases {
            assert!(
                check(&case, TEST_HWID, NOW).is_err(),
                "accepted malformed code: {case}"
            );
        }
    }

    #[test]
    fn a_signed_payload_with_an_unknown_field_is_rejected() {
        let signing = test_signing_key();
        let json = format!(
            "{{\"role\":\"tester\",\"hwid\":\"{TEST_HWID}\",\"expires\":null,\"name\":null,\"admin\":true}}"
        );
        let signature = signing.sign(json.as_bytes());
        let code = encode_signed(json.as_bytes(), &signature.to_bytes());
        assert!(matches!(
            check(&code, TEST_HWID, NOW),
            Err(LicenseError::InvalidPayload(_))
        ));
    }

    #[test]
    fn a_payload_from_a_different_key_is_rejected() {
        let foreign = SigningKey::from_bytes(&[9u8; 32]);
        let code = issue(&foreign, Role::Developer, TEST_HWID, None, None);
        assert_eq!(check(&code, TEST_HWID, NOW), Err(LicenseError::BadSignature));
    }

    #[test]
    fn roles_are_ordered_by_privilege() {
        assert!(Role::Developer > Role::Tester);
        assert!(Role::Tester > Role::User);
        assert!(Role::Developer.allows(Role::Developer));
        assert!(Role::Developer.allows(Role::Tester));
        assert!(Role::Developer.allows(Role::User));
        assert!(Role::Tester.allows(Role::Tester));
        assert!(!Role::Tester.allows(Role::Developer));
        assert!(!Role::User.allows(Role::Tester));
        assert!(!Role::User.allows(Role::Developer));
    }

    #[test]
    fn the_hwid_hash_is_sha256_lowercase_hex() {
        assert_eq!(
            hash_machine_id("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn the_short_hwid_is_sixteen_hex_characters_in_groups_of_four() {
        let hash = hash_machine_id("some-machine-guid");
        let short = display_hwid(&hash);
        assert_eq!(short.len(), 19);
        assert_eq!(short.split('-').count(), 4);
        assert!(short.split('-').all(|group| group.len() == 4));
        assert_eq!(
            display_hwid("0123456789abcdef0123456789abcdef"),
            "0123-4567-89ab-cdef"
        );
    }

    #[test]
    fn dates_are_formatted_as_utc_yyyy_mm_dd() {
        assert_eq!(format_utc_date(0), "1970-01-01");
        assert_eq!(format_utc_date(1_700_000_000), "2023-11-14");
        assert_eq!(format_utc_date(NOW + 90 * 86_400), "2024-02-12");
    }

    #[test]
    fn the_production_public_key_parses() {
        assert!(
            parse_public_key(PRODUCTION_PUBLIC_KEY).is_ok(),
            "paste the key printed by `nzlicgen keygen` into PRODUCTION_PUBLIC_KEY"
        );
    }
}
