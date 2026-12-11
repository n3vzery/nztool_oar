use crate::channel::{self, Mirror};
use log::{error, info, warn};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

fn curl_command() -> std::process::Command {
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new("curl.exe");
    #[cfg(windows)]
    cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    cmd
}

#[derive(Debug, Clone, PartialEq)]
pub enum UpdateProgress {
    Idle,
    Downloading { downloaded: u64, total: Option<u64> },
    Verifying,
    ReadyToRestart,
    Failed(String),
}

pub struct UpdateState {
    pub has_update: bool,
    pub new_version: String,
    pub release_url: String,
    pub download_url: Option<String>,
    pub sha256_url: Option<String>,
    pub expected_sha256: Option<String>,
    pub skipped: bool,
    pub status: String,
    pub body: Option<String>,
    pub progress: UpdateProgress,
}

pub static UPDATE_STATE: OnceLock<Arc<Mutex<UpdateState>>> = OnceLock::new();

#[derive(Debug, Clone)]
struct ParsedRelease {
    tag_name: String,
    body: Option<String>,
    html_url: Option<String>,
    download_url: Option<String>,
    sha256_url: Option<String>,
    sha256: Option<String>,
}

/// A reachable mirror together with the latest release it advertises.
#[derive(Debug, Clone)]
struct AutoCandidate {
    mirror: Mirror,
    release: ParsedRelease,
    version: String,
}

impl AutoCandidate {
    fn new(mirror: Mirror, release: ParsedRelease) -> Self {
        let version = release.tag_name.trim().trim_start_matches('v').to_string();
        Self {
            mirror,
            release,
            version,
        }
    }
}

pub fn extract_sha256(text: &str) -> Option<String> {
    for word in text.split(|c: char| {
        c.is_whitespace()
            || c == '`'
            || c == '|'
            || c == ','
            || c == '"'
            || c == '\''
            || c == '('
            || c == ')'
    }) {
        let clean = word.trim();
        if clean.len() == 64 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(clean.to_ascii_uppercase());
        }
    }
    None
}

/// Split a version into its numeric core and an optional pre-release suffix.
fn split_version(version: &str) -> (&str, Option<&str>) {
    let trimmed = version.trim().trim_start_matches(['v', 'V']);
    match trimmed.find(['-', '+']) {
        Some(idx) => (&trimmed[..idx], Some(&trimmed[idx + 1..])),
        None => (trimmed, None),
    }
}

/// Compare dotted version strings by numeric component (not lexicographically).
/// A release sorts after the matching pre-release (e.g. 1.0.0 > 1.0.0-beta).
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let (a_core, a_pre) = split_version(a);
    let (b_core, b_pre) = split_version(b);
    let a_parts: Vec<&str> = a_core.split('.').collect();
    let b_parts: Vec<&str> = b_core.split('.').collect();

    for i in 0..std::cmp::max(a_parts.len(), b_parts.len()) {
        let a_part = a_parts
            .get(i)
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let b_part = b_parts
            .get(i)
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        match a_part.cmp(&b_part) {
            Ordering::Equal => {}
            other => return other,
        }
    }

    match (a_pre, b_pre) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a_pre), Some(b_pre)) => a_pre.cmp(b_pre),
    }
}

pub fn is_version_newer(new: &str, current: &str) -> bool {
    compare_versions(new, current) == Ordering::Greater
}

fn lock_update(state: &Arc<Mutex<UpdateState>>) -> Option<MutexGuard<'_, UpdateState>> {
    match state.lock() {
        Ok(guard) => Some(guard),
        Err(poisoned) => {
            error!("Update state mutex poisoned, recovering");
            Some(poisoned.into_inner())
        }
    }
}

pub fn init_state() -> Arc<Mutex<UpdateState>> {
    UPDATE_STATE
        .get_or_init(|| {
            Arc::new(Mutex::new(UpdateState {
                has_update: false,
                new_version: String::new(),
                release_url: String::new(),
                download_url: None,
                sha256_url: None,
                expected_sha256: None,
                skipped: false,
                status: String::new(),
                body: None,
                progress: UpdateProgress::Idle,
            }))
        })
        .clone()
}

const ALLOWED_DOWNLOAD_HOSTS: &[&str] = &[
    "gitlab.com",
    "codeberg.org",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

fn is_allowed_download_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = match authority.split_once(':') {
        Some((h, "443")) => h,
        Some(_) => return false,
        None => authority,
    };
    ALLOWED_DOWNLOAD_HOSTS
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
}

fn resolve_redirect_url(current: &str, location: &str) -> String {
    let scheme_prefix = location.split(['/', '?', '#']).next().unwrap_or("");
    if scheme_prefix.ends_with(':') || location.contains("://") {
        return location.to_string();
    }
    let Some(scheme_end) = current.find("://") else {
        return location.to_string();
    };
    if location.starts_with("//") {
        return format!("{}:{}", &current[..scheme_end], location);
    }
    let after_scheme = &current[scheme_end + 3..];
    let origin_end = after_scheme
        .find(['/', '?', '#'])
        .map(|i| scheme_end + 3 + i)
        .unwrap_or(current.len());
    if location.starts_with('/') {
        return format!("{}{}", &current[..origin_end], location);
    }
    let base = current.split(['?', '#']).next().unwrap_or(current);
    if location.starts_with('?') {
        return format!("{base}{location}");
    }
    let dir_end = base
        .rfind('/')
        .filter(|&i| i >= scheme_end + 3)
        .map(|i| i + 1)
        .unwrap_or(origin_end);
    let prefix = &base[..dir_end];
    if prefix.ends_with('/') {
        format!("{prefix}{location}")
    } else {
        format!("{prefix}/{location}")
    }
}

fn get_validated_download(url: &str) -> Result<ureq::Response, String> {
    if !is_allowed_download_url(url) {
        return Err(format!("Blocked untrusted download URL: {url}"));
    }
    let agent = ureq::AgentBuilder::new().redirects(0).build();
    let mut current = url.to_string();
    for _ in 0..=5 {
        let resp = agent
            .get(&current)
            .set("User-Agent", "nztool_oar")
            .call()
            .map_err(|e| format!("Download failed: {e}"))?;
        if (300..400).contains(&resp.status()) {
            let Some(loc) = resp.header("location") else {
                return Err("Redirect missing Location header.".into());
            };
            let resolved = resolve_redirect_url(&current, loc);
            if !is_allowed_download_url(&resolved) {
                return Err(format!("Blocked untrusted redirect URL: {resolved}"));
            }
            current = resolved;
            continue;
        }
        if !is_allowed_download_url(resp.get_url()) {
            return Err(format!(
                "Blocked untrusted final URL: {}",
                resp.get_url()
            ));
        }
        return Ok(resp);
    }
    Err("Too many redirects while downloading update.".into())
}

fn verify_update_hash(
    expected: Option<&str>,
    actual: &str,
    temp_exe: &std::path::Path,
) -> Result<(), String> {
    let Some(expected) = expected else {
        let _ = std::fs::remove_file(temp_exe);
        return Err("SHA-256 verification failed: release has no expected hash.".into());
    };
    if !expected.eq_ignore_ascii_case(actual) {
        let _ = std::fs::remove_file(temp_exe);
        return Err(format!(
            "SHA-256 verification failed!\nExpected: {expected}\nGot: {actual}"
        ));
    }
    Ok(())
}

pub fn fetch_channel_text(url: &str) -> Result<String, String> {
    match ureq::get(url)
        .set("User-Agent", "nztool_oar")
        .set(
            "Accept",
            "text/html,application/xhtml+xml,application/json,*/*",
        )
        .call()
    {
        Ok(resp) => resp.into_string().map_err(|e| e.to_string()),
        Err(e) => {
            if cfg!(windows) {
                let mut cmd = curl_command();
                cmd.args([
                    "-L",
                    "-s",
                    "--ssl-revoke-best-effort",
                    "--retry",
                    "3",
                    "--max-time",
                    "15",
                    url,
                ]);
                if let Ok(output) = cmd.output() {
                    if output.status.success() {
                        if let Ok(s) = String::from_utf8(output.stdout) {
                            if !s.is_empty() {
                                return Ok(s);
                            }
                        }
                    }
                }
            }
            Err(format!("Request failed: {e}"))
        }
    }
}

/// Parse the latest release from a mirror's JSON response.
fn parse_latest_release(channel: &str, body: &str) -> Option<ParsedRelease> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;

    match channel {
        "gitlab" => {
            // GitLab returns an array of releases.
            let first = value.as_array()?.first()?;
            let tag = first.get("tag_name")?.as_str()?.to_string();
            let body = first
                .get("description")
                .or_else(|| first.get("body"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let html_url = first
                .pointer("/_links/self")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            let download_url = first
                .pointer("/assets/links")
                .and_then(|v| v.as_array())
                .and_then(|links| {
                    links.iter().find(|link| {
                        link.get("name")
                            .and_then(|n| n.as_str())
                            .map(|name| name.ends_with(".exe"))
                            .unwrap_or(false)
                    })
                })
                .and_then(|link| {
                    link.get("direct_asset_url")
                        .or_else(|| link.get("url"))
                        .and_then(|u| u.as_str())
                        .map(|s| s.to_string())
                })
                .or_else(|| {
                    Some(format!(
                        "https://gitlab.com/n3vzery/nztool_oar/-/releases/{tag}/downloads/nztool_oar.exe"
                    ))
                });

            let sha256_url = first
                .pointer("/assets/links")
                .and_then(|v| v.as_array())
                .and_then(|links| {
                    links.iter().find(|link| {
                        link.get("name")
                            .and_then(|n| n.as_str())
                            .map(|name| name.ends_with(".sha256"))
                            .unwrap_or(false)
                    })
                })
                .and_then(|link| {
                    link.get("direct_asset_url")
                        .or_else(|| link.get("url"))
                        .and_then(|u| u.as_str())
                        .map(|s| s.to_string())
                })
                .or_else(|| {
                    Some(format!(
                        "https://gitlab.com/n3vzery/nztool_oar/-/releases/{tag}/downloads/nztool_oar.exe.sha256"
                    ))
                });

            let sha256 = body.as_deref().and_then(extract_sha256);

            Some(ParsedRelease {
                tag_name: tag,
                body,
                html_url,
                download_url,
                sha256_url,
                sha256,
            })
        }
        _ => {
            // Codeberg / Forgejo / GitHub: array of releases with the same
            // asset shape (`assets[].browser_download_url`).
            let first = value.as_array()?.first()?;
            let tag = first.get("tag_name")?.as_str()?.to_string();
            let body = first
                .get("body")
                .or_else(|| first.get("description"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let html_url = first
                .get("html_url")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let download_url = first
                .get("assets")
                .and_then(|v| v.as_array())
                .and_then(|assets| {
                    assets.iter().find(|asset| {
                        asset
                            .get("name")
                            .and_then(|n| n.as_str())
                            .map(|name| name.ends_with(".exe"))
                            .unwrap_or(false)
                    })
                })
                .and_then(|asset| {
                    asset
                        .get("browser_download_url")
                        .and_then(|u| u.as_str())
                        .map(|s| s.to_string())
                });
            let sha256_url = first
                .get("assets")
                .and_then(|v| v.as_array())
                .and_then(|assets| {
                    assets.iter().find(|asset| {
                        asset
                            .get("name")
                            .and_then(|n| n.as_str())
                            .map(|name| name.ends_with(".sha256"))
                            .unwrap_or(false)
                    })
                })
                .and_then(|asset| {
                    asset
                        .get("browser_download_url")
                        .and_then(|u| u.as_str())
                        .map(|s| s.to_string())
                });
            let sha256 = body.as_deref().and_then(extract_sha256);

            Some(ParsedRelease {
                tag_name: tag,
                body,
                html_url,
                download_url,
                sha256_url,
                sha256,
            })
        }
    }
}

/// Fetch and parse the latest release advertised by one concrete mirror.
fn fetch_latest_release(mirror: Mirror) -> Result<ParsedRelease, String> {
    let text = fetch_channel_text(mirror.releases_api())?;
    parse_latest_release(mirror.id(), &text)
        .ok_or_else(|| "release list is empty or unparseable".to_string())
}

/// Auto tie-break order: the first entry of Mirror::AUTO_MIRRORS wins.
fn auto_priority(mirror: Mirror) -> usize {
    Mirror::AUTO_MIRRORS
        .iter()
        .position(|candidate| *candidate == mirror)
        .unwrap_or(usize::MAX)
}

/// Pick the candidate with the newest usable version, preferring the
/// deterministic tie-break order when mirrors report the same version.
fn select_auto_candidate(current: &str, candidates: &[AutoCandidate]) -> Option<usize> {
    let mut best: Option<usize> = None;

    for (idx, candidate) in candidates.iter().enumerate() {
        if !is_version_newer(&candidate.version, current) {
            continue;
        }

        match best {
            None => best = Some(idx),
            Some(best_idx) => {
                let best_candidate = &candidates[best_idx];
                match compare_versions(&candidate.version, &best_candidate.version) {
                    Ordering::Greater => best = Some(idx),
                    Ordering::Equal
                        if auto_priority(candidate.mirror)
                            < auto_priority(best_candidate.mirror) =>
                    {
                        best = Some(idx)
                    }
                    _ => {}
                }
            }
        }
    }

    best
}

/// Store a release selected by either manual or automatic mirror selection.
fn store_update(
    state: &Arc<Mutex<UpdateState>>,
    mirror: Mirror,
    release: ParsedRelease,
    status: String,
) {
    let ParsedRelease {
        tag_name,
        body,
        html_url,
        download_url,
        sha256_url,
        sha256,
    } = release;

    let release_notes = body
        .map(|body| body.trim_start_matches('\u{feff}').to_owned())
        .filter(|body| !body.trim().is_empty());
    let release_url = html_url.unwrap_or_else(|| mirror.release_page_for_tag(&tag_name));

    let Some(mut s) = lock_update(state) else {
        return;
    };
    s.has_update = true;
    s.new_version = tag_name;
    s.release_url = release_url;
    s.download_url = download_url;
    s.sha256_url = sha256_url;
    s.expected_sha256 = sha256;
    s.status = status;
    s.body = release_notes;
    s.progress = UpdateProgress::Idle;
}

/// Manual mirror selection: exactly one configured mirror is queried.
fn check_for_updates_single(state: &Arc<Mutex<UpdateState>>, mirror: Mirror) {
    let text = match fetch_channel_text(mirror.releases_api()) {
        Ok(t) => t,
        Err(e) => {
            warn!("Failed to check for updates ({}): {}", mirror.id(), e);
            return;
        }
    };

    let Some(release) = parse_latest_release(mirror.id(), &text) else {
        warn!("{} release list is empty or unparseable", mirror.label());
        return;
    };

    let clean_tag = release.tag_name.trim_start_matches('v');
    if is_version_newer(clean_tag, env!("CARGO_PKG_VERSION")) {
        let status = format!(
            "New version {} is available on {}!",
            release.tag_name,
            mirror.label()
        );
        store_update(state, mirror, release, status);
    }
}

/// Auto mode: query every auto mirror, then install from the newest one.
fn check_for_updates_auto(state: &Arc<Mutex<UpdateState>>) {
    let current_version = env!("CARGO_PKG_VERSION");
    let mirror_names = Mirror::AUTO_MIRRORS
        .iter()
        .map(|mirror| mirror.label())
        .collect::<Vec<_>>()
        .join(", ");
    info!(
        "Auto update: checking {} for releases newer than v{}",
        mirror_names, current_version
    );

    let mut handles = Vec::new();
    for mirror in Mirror::AUTO_MIRRORS {
        handles.push((mirror, thread::spawn(move || fetch_latest_release(mirror))));
    }

    let mut candidates = Vec::new();
    let mut checked = Vec::new();
    for (mirror, handle) in handles {
        match handle.join() {
            Ok(Ok(release)) => {
                let candidate = AutoCandidate::new(mirror, release);
                info!(
                    "Auto update: {} reports v{}",
                    mirror.label(),
                    candidate.version
                );
                checked.push(format!("{} v{}", mirror.label(), candidate.version));

                if candidate.release.download_url.is_none() {
                    warn!(
                        "Auto update: {} v{} has no downloadable asset; not a viable source",
                        mirror.label(),
                        candidate.version
                    );
                    continue;
                }
                candidates.push(candidate);
            }
            Ok(Err(e)) => {
                warn!("Auto update: {} is unavailable: {}", mirror.label(), e);
                checked.push(format!("{} unavailable", mirror.label()));
            }
            Err(_) => {
                error!("Auto update: {} check thread panicked", mirror.label());
                checked.push(format!("{} unavailable", mirror.label()));
            }
        }
    }

    if candidates.is_empty() {
        let message = format!(
            "Update check failed: no usable update mirror was found ({}). The current installation was not changed.",
            checked.join(", ")
        );
        error!("Auto update: {}", message);
        if let Some(mut s) = lock_update(state) {
            s.status = message;
        }
        return;
    }

    let versions = candidates
        .iter()
        .map(|candidate| format!("{} v{}", candidate.mirror.label(), candidate.version))
        .collect::<Vec<_>>()
        .join(", ");

    let Some(best_idx) = select_auto_candidate(current_version, &candidates) else {
        info!(
            "Auto update: no newer release found (current v{}; {})",
            current_version, versions
        );
        if let Some(mut s) = lock_update(state) {
            s.status = format!(
                "You are up to date (current v{}; {}).",
                current_version, versions
            );
        }
        return;
    };

    let best_version = candidates[best_idx].version.clone();
    let selected_mirror = candidates[best_idx].mirror;
    let all_equal = candidates
        .iter()
        .all(|candidate| compare_versions(&candidate.version, &best_version) == Ordering::Equal);
    let reason = if candidates.len() == 1 {
        format!("it is the only working mirror ({versions})")
    } else if all_equal {
        format!(
            "all {} mirrors offer v{}; chose {} as the deterministic tie-break",
            candidates.len(),
            best_version,
            selected_mirror.label()
        )
    } else {
        format!("it offers the newest version ({versions})")
    };

    info!(
        "Auto update: selected {} for v{} because {}",
        selected_mirror.label(),
        best_version,
        reason
    );

    let status = format!(
        "New version {} is available on {} (auto: {}).",
        candidates[best_idx].release.tag_name,
        selected_mirror.label(),
        reason
    );
    let best = candidates.swap_remove(best_idx);
    store_update(state, best.mirror, best.release, status);
}

pub fn check_for_updates() {
    let state = init_state();
    let mirror = channel::current_mirror();

    thread::spawn(move || {
        if mirror == Mirror::Auto {
            check_for_updates_auto(&state);
        } else {
            check_for_updates_single(&state, mirror);
        }
    });
}

pub fn start_auto_update() {
    let state = init_state();
    {
        let Some(mut s) = lock_update(&state) else {
            return;
        };
        if matches!(
            s.progress,
            UpdateProgress::Downloading { .. }
                | UpdateProgress::Verifying
                | UpdateProgress::ReadyToRestart
        ) {
            return;
        }
        s.progress = UpdateProgress::Downloading {
            downloaded: 0,
            total: None,
        };
    }

    thread::spawn(move || {
        let (download_url, sha256_url, mut expected_sha256, new_version) = {
            let Some(s) = lock_update(&state) else {
                return;
            };
            (
                s.download_url.clone(),
                s.sha256_url.clone(),
                s.expected_sha256.clone(),
                s.new_version.clone(),
            )
        };

        // If sha256 wasn't in release notes text, fetch from .sha256 asset
        if expected_sha256.is_none()
            && let Some(ref s_url) = sha256_url
            && is_allowed_download_url(s_url)
            && let Ok(text) = fetch_channel_text(s_url)
        {
            expected_sha256 = extract_sha256(&text);
        }

        let Some(url) = download_url else {
            if let Some(mut s) = lock_update(&state) {
                s.progress = UpdateProgress::Failed(
                    "Direct download link is not available for this release.".into(),
                );
            }
            return;
        };

        info!(
            "Starting download of update v{} from {} ({} mode)",
            new_version,
            url,
            channel::current_mirror().label()
        );
        let current_exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => {
                if let Some(mut s) = lock_update(&state) {
                    s.progress =
                        UpdateProgress::Failed(format!("Cannot determine executable path: {e}"));
                }
                return;
            }
        };
        let temp_exe = current_exe.with_extension("exe.new");

        let resp = match get_validated_download(&url) {
            Ok(r) => r,
            Err(e) => {
                if let Some(mut s) = lock_update(&state) {
                    s.progress = UpdateProgress::Failed(e);
                }
                return;
            }
        };

        let total_bytes = resp
            .header("Content-Length")
            .and_then(|len| len.parse::<u64>().ok());

        let mut file = match std::fs::File::create(&temp_exe) {
            Ok(f) => f,
            Err(e) => {
                if let Some(mut s) = lock_update(&state) {
                    s.progress =
                        UpdateProgress::Failed(format!("Cannot create temporary update file: {e}"));
                }
                return;
            }
        };

        let mut reader = resp.into_reader();
        let mut buffer = [0u8; 65536];
        let mut downloaded: u64 = 0;
        let mut last_progress = std::time::Instant::now();

        loop {
            match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    if let Err(e) = file.write_all(&buffer[..n]) {
                        let _ = std::fs::remove_file(&temp_exe);
                        if let Some(mut s) = lock_update(&state) {
                            s.progress =
                                UpdateProgress::Failed(format!("Error writing update file: {e}"));
                        }
                        return;
                    }
                    downloaded += n as u64;

                    if last_progress.elapsed() >= std::time::Duration::from_millis(50) {
                        last_progress = std::time::Instant::now();
                        if let Some(mut s) = lock_update(&state) {
                            s.progress = UpdateProgress::Downloading {
                                downloaded,
                                total: total_bytes,
                            };
                        }
                    }
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&temp_exe);
                    if let Some(mut s) = lock_update(&state) {
                        s.progress = UpdateProgress::Failed(format!("Download error: {e}"));
                    }
                    return;
                }
            }
        }
        drop(file);

        if let Some(mut s) = lock_update(&state) {
            s.progress = UpdateProgress::Verifying;
        }

        let mut hasher = Sha256::new();
        let mut file = match std::fs::File::open(&temp_exe) {
            Ok(f) => f,
            Err(e) => {
                let _ = std::fs::remove_file(&temp_exe);
                if let Some(mut s) = lock_update(&state) {
                    s.progress =
                        UpdateProgress::Failed(format!("Cannot open downloaded update file: {e}"));
                }
                return;
            }
        };
        let mut buf = [0u8; 65536];
        while let Ok(n) = file.read(&mut buf) {
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        drop(file);

        let calculated_hash = format!("{:02X}", hasher.finalize());
        if let Err(msg) =
            verify_update_hash(expected_sha256.as_deref(), &calculated_hash, &temp_exe)
        {
            if let Some(mut s) = lock_update(&state) {
                s.progress = UpdateProgress::Failed(msg);
            }
            return;
        }

        if let Some(mut s) = lock_update(&state) {
            s.progress = UpdateProgress::ReadyToRestart;
        }

        thread::sleep(std::time::Duration::from_millis(400));

        if let Err(e) = apply_update_and_restart(&current_exe, &temp_exe) {
            let _ = std::fs::remove_file(&temp_exe);
            if let Some(mut s) = lock_update(&state) {
                s.progress = UpdateProgress::Failed(format!("Failed to replace binary: {e}"));
            }
        }
    });
}

fn apply_update_and_restart(
    current_exe: &std::path::Path,
    temp_exe: &std::path::Path,
) -> Result<(), std::io::Error> {
    let old_exe = current_exe.with_extension("exe.old");
    if old_exe.exists() {
        let _ = std::fs::remove_file(&old_exe);
    }

    // Windows locks active binaries against write/delete, but renaming is allowed
    std::fs::rename(current_exe, &old_exe)?;

    if let Err(e) = std::fs::rename(temp_exe, current_exe) {
        let _ = std::fs::rename(&old_exe, current_exe);
        return Err(e);
    }

    std::process::Command::new(current_exe).spawn()?;
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::{
        AutoCandidate, ParsedRelease, compare_versions, extract_sha256, is_version_newer,
        parse_latest_release, select_auto_candidate,
    };
    use crate::channel::Mirror;
    use std::cmp::Ordering;

    fn candidate(mirror: Mirror, tag: &str) -> AutoCandidate {
        AutoCandidate::new(
            mirror,
            ParsedRelease {
                tag_name: tag.to_string(),
                body: None,
                html_url: None,
                download_url: Some("https://example/nztool_oar.exe".to_string()),
                sha256_url: None,
                sha256: None,
            },
        )
    }

    #[test]
    fn compares_numeric_versions() {
        assert!(is_version_newer("3.5.0", "3.4.7"));
        assert!(!is_version_newer("3.5.0", "3.5.0"));
        assert!(!is_version_newer("3.4.9", "3.5.0"));
        assert!(is_version_newer("3.6.0", "3.5.3"));
        // Lexicographic comparison would get this wrong.
        assert_eq!(compare_versions("26.11.0", "26.9.0"), Ordering::Greater);
        assert_eq!(compare_versions("v26.11.0", "26.11.0"), Ordering::Equal);
        assert_eq!(compare_versions("26.11.0-beta", "26.11.0"), Ordering::Less);
    }

    #[test]
    fn auto_picks_newest_mirror() {
        let candidates = vec![
            candidate(Mirror::GitLab, "v26.11.0"),
            candidate(Mirror::Codeberg, "v26.12.0"),
        ];
        let idx = select_auto_candidate("26.10.4", &candidates).unwrap();
        assert_eq!(candidates[idx].mirror, Mirror::Codeberg);
    }

    #[test]
    fn auto_picks_gitlab_when_it_is_newer() {
        let candidates = vec![
            candidate(Mirror::Codeberg, "v26.10.4"),
            candidate(Mirror::GitLab, "v26.11.0"),
        ];
        let idx = select_auto_candidate("26.10.4", &candidates).unwrap();
        assert_eq!(candidates[idx].mirror, Mirror::GitLab);
    }

    #[test]
    fn auto_tie_prefers_gitlab_regardless_of_order() {
        let candidates = vec![
            candidate(Mirror::Codeberg, "v26.12.0"),
            candidate(Mirror::GitLab, "v26.12.0"),
        ];
        let idx = select_auto_candidate("26.11.0", &candidates).unwrap();
        assert_eq!(candidates[idx].mirror, Mirror::GitLab);
    }

    #[test]
    fn auto_picks_github_when_it_is_newest() {
        let candidates = vec![
            candidate(Mirror::GitLab, "v26.11.0"),
            candidate(Mirror::Codeberg, "v26.11.0"),
            candidate(Mirror::GitHub, "v26.12.0"),
        ];
        let idx = select_auto_candidate("26.11.0", &candidates).unwrap();
        assert_eq!(candidates[idx].mirror, Mirror::GitHub);
    }

    #[test]
    fn auto_tie_prefers_gitlab_over_github() {
        let candidates = vec![
            candidate(Mirror::GitHub, "v26.12.0"),
            candidate(Mirror::Codeberg, "v26.12.0"),
            candidate(Mirror::GitLab, "v26.12.0"),
        ];
        let idx = select_auto_candidate("26.11.0", &candidates).unwrap();
        assert_eq!(candidates[idx].mirror, Mirror::GitLab);
    }

    #[test]
    fn auto_tie_prefers_codeberg_over_github() {
        let candidates = vec![
            candidate(Mirror::GitHub, "v26.12.0"),
            candidate(Mirror::Codeberg, "v26.12.0"),
        ];
        let idx = select_auto_candidate("26.11.0", &candidates).unwrap();
        assert_eq!(candidates[idx].mirror, Mirror::Codeberg);
    }

    #[test]
    fn auto_falls_back_to_the_only_working_github_mirror() {
        let candidates = vec![candidate(Mirror::GitHub, "v26.12.0")];
        let idx = select_auto_candidate("26.11.0", &candidates).unwrap();
        assert_eq!(candidates[idx].mirror, Mirror::GitHub);
    }

    #[test]
    fn auto_falls_back_to_the_only_working_mirror() {
        let candidates = vec![candidate(Mirror::Codeberg, "v26.12.0")];
        let idx = select_auto_candidate("26.11.0", &candidates).unwrap();
        assert_eq!(candidates[idx].mirror, Mirror::Codeberg);
    }

    #[test]
    fn auto_ignores_releases_that_are_not_newer() {
        let candidates = vec![
            candidate(Mirror::GitLab, "v26.11.0"),
            candidate(Mirror::Codeberg, "v26.10.4"),
        ];
        assert!(select_auto_candidate("26.11.0", &candidates).is_none());
    }

    #[test]
    fn auto_returns_none_when_no_mirror_is_usable() {
        assert!(select_auto_candidate("26.11.0", &[]).is_none());
    }

    #[test]
    fn extracts_sha256_from_markdown() {
        let text = "| nztool_oar.exe (7.1 MB) | `06C9D23CB450467233DB19E256A1E9992E746C9D3EA668FF3E8F0C75845A3973` |";
        assert_eq!(
            extract_sha256(text).as_deref(),
            Some("06C9D23CB450467233DB19E256A1E9992E746C9D3EA668FF3E8F0C75845A3973")
        );
    }

    #[test]
    fn parses_codeberg_list() {
        let j = r#"[{"tag_name":"v3.6.0","body":"notes","html_url":"https://example/r"}]"#;
        let r = parse_latest_release("codeberg", j).unwrap();
        assert_eq!(r.tag_name, "v3.6.0");
        assert_eq!(r.html_url.as_deref(), Some("https://example/r"));
    }

    #[test]
    fn parses_github_list() {
        let j = r#"[{"tag_name":"v26.12.0","body":"notes","html_url":"https://github.com/sambukuper/nztool_oar/releases/tag/v26.12.0","assets":[{"name":"nztool_oar.exe","browser_download_url":"https://github.com/sambukuper/nztool_oar/releases/download/v26.12.0/nztool_oar.exe"},{"name":"nztool_oar.exe.sha256","browser_download_url":"https://github.com/sambukuper/nztool_oar/releases/download/v26.12.0/nztool_oar.exe.sha256"}]}]"#;
        let r = parse_latest_release("github", j).unwrap();
        assert_eq!(r.tag_name, "v26.12.0");
        assert_eq!(
            r.html_url.as_deref(),
            Some("https://github.com/sambukuper/nztool_oar/releases/tag/v26.12.0")
        );
        assert_eq!(
            r.download_url.as_deref(),
            Some(
                "https://github.com/sambukuper/nztool_oar/releases/download/v26.12.0/nztool_oar.exe"
            )
        );
        assert_eq!(
            r.sha256_url.as_deref(),
            Some(
                "https://github.com/sambukuper/nztool_oar/releases/download/v26.12.0/nztool_oar.exe.sha256"
            )
        );
    }

    #[test]
    fn parses_gitlab_list() {
        let j = r#"[{"tag_name":"v3.6.0","description":"release notes","_links":{"self":"https://gitlab.example/r"},"assets":{"links":[{"name":"nztool_oar.exe","direct_asset_url":"https://example/nztool.exe"},{"name":"nztool_oar.exe.sha256","direct_asset_url":"https://example/nztool.exe.sha256"}]}}]"#;
        let r = parse_latest_release("gitlab", j).unwrap();
        assert_eq!(r.tag_name, "v3.6.0");
        assert_eq!(r.html_url.as_deref(), Some("https://gitlab.example/r"));
        assert_eq!(
            r.download_url.as_deref(),
            Some("https://example/nztool.exe")
        );
        assert_eq!(
            r.sha256_url.as_deref(),
            Some("https://example/nztool.exe.sha256")
        );
    }

    #[test]
    fn missing_hash_fails_closed_and_deletes_temp_exe() {
        let dir = std::env::temp_dir().join("nztool_oar_test_missing_hash");
        let _ = std::fs::create_dir_all(&dir);
        let temp_exe = dir.join("nztool_oar.exe.new");
        std::fs::write(&temp_exe, b"unverified").unwrap();
        assert!(temp_exe.exists());

        let err = super::verify_update_hash(None, "AABBCCDD", &temp_exe).unwrap_err();
        assert!(err.contains("no expected hash"));
        assert!(!temp_exe.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_url_allowlist_accepts_mirrors_and_rejects_others() {
        for ok in [
            "https://gitlab.com/user/repo/-/releases/v1/downloads/nztool_oar.exe",
            "https://codeberg.org/user/repo/releases/download/v1/nztool_oar.exe",
            "https://github.com/user/repo/releases/download/v1/nztool_oar.exe",
            "https://objects.githubusercontent.com/github-production-release-asset/123",
            "https://release-assets.githubusercontent.com/github-production-release-asset/123",
            "https://github.com:443/user/repo/releases/download/v1/nztool_oar.exe",
        ] {
            assert!(super::is_allowed_download_url(ok), "expected allowed: {ok}");
        }

        for bad in [
            "",
            "http://github.com/user/repo/releases/download/v1/nztool_oar.exe",
            "https://evil.com/nztool_oar.exe",
            "https://github.com.evil.com/nztool_oar.exe",
            "https://gitlab.com@evil.com/nztool_oar.exe",
            "https://github.com:8443/user/repo/releases/download/v1/nztool_oar.exe",
            "/relative/path/nztool_oar.exe",
        ] {
            assert!(!super::is_allowed_download_url(bad), "expected rejected: {bad}");
        }
    }

    #[test]
    fn relative_redirect_resolves_against_current_and_enforces_allowlist() {
        let same_host = super::resolve_redirect_url(
            "https://gitlab.com/n3vzery/nztool_oar/-/releases/v26.12.0/downloads/nztool_oar.exe",
            "/n3vzery/nztool_oar/uploads/abc/nztool_oar.exe",
        );
        assert_eq!(
            same_host,
            "https://gitlab.com/n3vzery/nztool_oar/uploads/abc/nztool_oar.exe"
        );
        assert!(super::is_allowed_download_url(&same_host));

        let proto_rel_evil = super::resolve_redirect_url(
            "https://github.com/sambukuper/nztool_oar/releases/download/v26.12.0/nztool_oar.exe",
            "//evil.com/nztool_oar.exe",
        );
        assert_eq!(proto_rel_evil, "https://evil.com/nztool_oar.exe");
        assert!(!super::is_allowed_download_url(&proto_rel_evil));
    }

    #[test]
    #[ignore]
    fn live_smoke_test_v26_12_0_mirrors() {
        use sha2::{Digest, Sha256};
        use std::io::Read;

        let mirrors = [
            (
                "gitlab",
                "https://gitlab.com/api/v4/projects/n3vzery%2Fnztool_oar/releases?per_page=1",
            ),
            (
                "codeberg",
                "https://codeberg.org/api/v1/repos/nevzery/nztool_oar/releases?limit=1",
            ),
            (
                "github",
                "https://api.github.com/repos/sambukuper/nztool_oar/releases?per_page=1",
            ),
        ];

        for (kind, api_url) in mirrors {
            let body = super::fetch_channel_text(api_url)
                .unwrap_or_else(|e| panic!("{kind} API fetch failed: {e}"));
            let rel = parse_latest_release(kind, &body)
                .unwrap_or_else(|| panic!("{kind} release parse failed"));
            assert_eq!(rel.tag_name, "v26.12.0", "{kind} tag mismatch");

            let exe_url = rel
                .download_url
                .unwrap_or_else(|| panic!("{kind} missing download_url"));
            let sha_url = rel
                .sha256_url
                .unwrap_or_else(|| panic!("{kind} missing sha256_url"));

            let sha_resp = super::get_validated_download(&sha_url)
                .unwrap_or_else(|e| panic!("{kind} sha256 download failed: {e}"));
            let sha_text = sha_resp
                .into_string()
                .unwrap_or_else(|e| panic!("{kind} sha256 read failed: {e}"));
            let expected = extract_sha256(&sha_text)
                .unwrap_or_else(|| panic!("{kind} invalid sha256 text: {sha_text}"));

            let exe_resp = super::get_validated_download(&exe_url)
                .unwrap_or_else(|e| panic!("{kind} exe download failed: {e}"));
            let mut reader = exe_resp.into_reader();
            let mut hasher = Sha256::new();
            let mut buf = [0u8; 32768];
            loop {
                let n = reader
                    .read(&mut buf)
                    .unwrap_or_else(|e| panic!("{kind} exe read failed: {e}"));
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            let actual = format!("{:02x}", hasher.finalize());
            assert!(
                expected.eq_ignore_ascii_case(&actual),
                "{kind} sha256 mismatch: expected {expected}, got {actual}"
            );
            println!("{kind}: OK ({actual})");
        }
    }
}
