//! Owner-only offline license generator. It is a separate binary, never
//! shipped with the app: the release scripts upload only `nztool_oar.exe` and
//! its sha256. The app itself only ever holds the public key.
//!
//! Usage:
//!   nzlicgen keygen
//!   nzlicgen issue --role tester|developer --hwid <64-hex> [--days N] [--name "Label"]
//!
//! `keygen` writes the 32-byte private seed as lowercase hex to
//! `nzlic-private.key` in the current directory (refusing to overwrite one) and
//! prints the matching public key as a ready-to-paste Rust constant. `issue`
//! reads that file and prints one finished `NZLIC1:` code on stdout; every
//! status line goes to stderr so the code can be piped.

#![allow(dead_code)]

#[path = "../license.rs"]
mod license;

use ed25519_dalek::{Signer, SigningKey};
use license::{LicensePayload, Role};
use std::io::Write;

const PRIVATE_KEY_FILE: &str = "nzlic-private.key";
const DEFAULT_TESTER_DAYS: u32 = 90;
const MAX_DAYS: u32 = 36_500;

const USAGE: &str = "nzlicgen - offline license generator (owner only)

usage:
  nzlicgen keygen
  nzlicgen issue --role tester|developer --hwid <64-hex> [--days N] [--name \"Label\"]

keygen writes nzlic-private.key (32-byte hex seed) to the current directory
and prints the matching public key. issue prints one NZLIC1: code on stdout.
tester defaults to 90 days; developer defaults to no expiry.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("keygen") => keygen(),
        Some("issue") => issue(&args[1..]),
        Some("help") | Some("--help") | Some("-h") | None => {
            println!("{USAGE}");
            Ok(())
        }
        Some(other) => Err(format!("unknown subcommand `{other}`\n\n{USAGE}")),
    };
    if let Err(error) = result {
        eprintln!("nzlicgen: {error}");
        std::process::exit(1);
    }
}

/// Create a fresh Ed25519 keypair and print the public key.
fn keygen() -> Result<(), String> {
    let path = std::path::Path::new(PRIVATE_KEY_FILE);
    if path.exists() {
        return Err(format!(
            "{PRIVATE_KEY_FILE} already exists; refusing to overwrite it. Move it away and run keygen again."
        ));
    }
    let mut seed = [0u8; 32];
    getrandom::getrandom(&mut seed)
        .map_err(|error| format!("could not read OS randomness: {error}"))?;
    let signing = SigningKey::from_bytes(&seed);
    let public = license::hex_lower(&signing.verifying_key().to_bytes());

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("could not create {PRIVATE_KEY_FILE}: {error}"))?;
    file.write_all(format!("{}\n", license::hex_lower(&seed)).as_bytes())
        .and_then(|_| file.sync_all())
        .map_err(|error| format!("could not write {PRIVATE_KEY_FILE}: {error}"))?;

    let absolute = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    println!("Private key seed written to {}", absolute.display());
    println!("Keep it private; it is ignored by git.");
    println!();
    println!("Paste this into src/license.rs (PRODUCTION_PUBLIC_KEY):");
    println!();
    println!("pub const PRODUCTION_PUBLIC_KEY: &str = \"{public}\";");
    Ok(())
}

/// Sign one license payload and print the finished code.
fn issue(args: &[String]) -> Result<(), String> {
    let request = IssueRequest::parse(args)?;
    let signing = load_signing_key()?;
    let now = license::now_unix();
    let expires = request.days.map(|days| now + i64::from(days) * 86_400);
    let payload = LicensePayload {
        role: request.role,
        hwid: request.hwid,
        expires,
        name: request.name,
    };
    let bytes = license::payload_bytes(&payload).map_err(|error| error.to_string())?;
    let signature = signing.sign(&bytes);
    let code = license::encode_signed(&bytes, &signature.to_bytes());

    // Self-check: the code must verify with the key that signed it.
    let public = license::hex_lower(&signing.verifying_key().to_bytes());
    license::verify_with_public_key(&public, &code, &payload.hwid, now)
        .map_err(|error| format!("internal self-check failed: {error}"))?;

    println!("{code}");
    Ok(())
}

struct IssueRequest {
    role: Role,
    hwid: String,
    days: Option<u32>,
    name: Option<String>,
}

impl IssueRequest {
    fn parse(args: &[String]) -> Result<Self, String> {
        let mut role = None;
        let mut hwid = None;
        let mut days = None;
        let mut name = None;
        let mut index = 0;
        while index < args.len() {
            let (flag, inline) = split_argument(args, index)?;
            let value = match inline {
                Some(value) => {
                    index += 1;
                    value
                }
                None => {
                    let value = args
                        .get(index + 1)
                        .cloned()
                        .ok_or_else(|| format!("{flag} needs a value"))?;
                    index += 2;
                    value
                }
            };
            match flag.as_str() {
                "--role" => role = Some(parse_role(&value)?),
                "--hwid" => hwid = Some(normalize_hwid(&value)?),
                "--days" => days = Some(parse_days(&value)?),
                "--name" => name = Some(value),
                other => return Err(format!("unknown option `{other}`\n\n{USAGE}")),
            }
        }
        let role = role.ok_or_else(|| format!("--role is required\n\n{USAGE}"))?;
        let hwid = hwid.ok_or_else(|| format!("--hwid is required\n\n{USAGE}"))?;
        let days = match (role, days) {
            (Role::Tester, None) => Some(DEFAULT_TESTER_DAYS),
            (_, days) => days,
        };
        let name = name
            .map(|label| label.trim().to_string())
            .filter(|label| !label.is_empty());
        Ok(Self {
            role,
            hwid,
            days,
            name,
        })
    }
}

/// Split `--flag=value` or return the flag with `None` (value is the next word).
fn split_argument(args: &[String], index: usize) -> Result<(String, Option<String>), String> {
    let argument = &args[index];
    if let Some((flag, value)) = argument.split_once('=')
        && flag.starts_with("--")
    {
        return Ok((flag.to_string(), Some(value.to_string())));
    }
    if !argument.starts_with("--") {
        return Err(format!("unexpected argument `{argument}`\n\n{USAGE}"));
    }
    Ok((argument.clone(), None))
}

fn parse_role(value: &str) -> Result<Role, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "tester" => Ok(Role::Tester),
        "developer" => Ok(Role::Developer),
        "user" => Err("`user` is the default role and needs no code".to_string()),
        other => Err(format!("unknown role `{other}` (use tester or developer)")),
    }
}

fn normalize_hwid(value: &str) -> Result<String, String> {
    let hwid = value.trim().to_ascii_lowercase();
    if hwid.len() != 64 || !hwid.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("--hwid must be the full 64-character hex hash from the License card".to_string());
    }
    Ok(hwid)
}

fn parse_days(value: &str) -> Result<u32, String> {
    let days: u32 = value
        .trim()
        .parse()
        .map_err(|_| format!("--days must be a positive whole number, got `{value}`"))?;
    if days == 0 || days > MAX_DAYS {
        return Err(format!("--days must be between 1 and {MAX_DAYS}"));
    }
    Ok(days)
}

fn load_signing_key() -> Result<SigningKey, String> {
    let text = std::fs::read_to_string(PRIVATE_KEY_FILE).map_err(|error| {
        format!("could not read {PRIVATE_KEY_FILE} (run `nzlicgen keygen` first): {error}")
    })?;
    let seed = decode_seed(text.trim()).ok_or_else(|| {
        format!("{PRIVATE_KEY_FILE} must contain the 32-byte seed as 64 hex characters")
    })?;
    Ok(SigningKey::from_bytes(&seed))
}

fn decode_seed(hex: &str) -> Option<[u8; 32]> {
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
