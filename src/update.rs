use log::{error, warn};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;

pub struct UpdateState {
    pub has_update: bool,
    pub new_version: String,
    pub release_url: String,
    pub skipped: bool,
    pub status: String,
    pub body: Option<String>,
}

pub static UPDATE_STATE: OnceLock<Arc<Mutex<UpdateState>>> = OnceLock::new();

const GITLAB_RELEASES_API: &str =
    "https://gitlab.com/api/v4/projects/n3vzery%2Fnztool_oar/releases?per_page=1";
const GITLAB_RELEASE_PAGE_BASE: &str = "https://gitlab.com/n3vzery/nztool_oar/-/releases";

#[derive(serde::Deserialize)]
pub struct GitlabRelease {
    pub tag_name: String,
    pub description: Option<String>,
}

pub fn is_version_newer(new: &str, current: &str) -> bool {
    let new_parts: Vec<&str> = new.split('.').collect();
    let cur_parts: Vec<&str> = current.split('.').collect();
    for i in 0..std::cmp::max(new_parts.len(), cur_parts.len()) {
        let n = new_parts
            .get(i)
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        let c = cur_parts
            .get(i)
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        if n > c {
            return true;
        } else if n < c {
            return false;
        }
    }
    false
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
                skipped: false,
                status: String::new(),
                body: None,
            }))
        })
        .clone()
}

pub fn check_for_updates() {
    let state = init_state();
    thread::spawn(move || {
        let response = ureq::get(GITLAB_RELEASES_API)
            .set("User-Agent", "nztool_oar")
            .call();

        let response = match response {
            Ok(r) => r,
            Err(e) => {
                warn!("Failed to check for updates: {:?}", e);
                return;
            }
        };

        let releases: Vec<GitlabRelease> = match response.into_json() {
            Ok(r) => r,
            Err(e) => {
                warn!("Failed to parse update release JSON: {:?}", e);
                return;
            }
        };

        let Some(release) = releases.into_iter().next() else {
            warn!("GitLab release list is empty");
            return;
        };

        let clean_tag = release.tag_name.trim_start_matches('v');
        let current_version = env!("CARGO_PKG_VERSION");

        if is_version_newer(clean_tag, current_version)
            && let Some(mut s) = lock_update(&state)
        {
            let release_notes = release
                .description
                .map(|body| body.trim_start_matches('\u{feff}').to_owned())
                .filter(|body| !body.trim().is_empty());

            s.has_update = true;
            s.new_version = release.tag_name.clone();
            s.release_url = format!("{}/{}", GITLAB_RELEASE_PAGE_BASE, release.tag_name);
            s.status = format!("New version {} is available!", release.tag_name);
            s.body = release_notes;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::is_version_newer;

    #[test]
    fn compares_numeric_versions() {
        assert!(is_version_newer("3.5.0", "3.4.7"));
        assert!(!is_version_newer("3.5.0", "3.5.0"));
        assert!(!is_version_newer("3.4.9", "3.5.0"));
    }
}
