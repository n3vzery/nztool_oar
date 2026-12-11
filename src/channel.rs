//! Mirror / distribution host configuration.
//!
//! Mirrors can be selected at runtime in Settings, with URLs and update APIs
//! adapting dynamically. Mirror::Auto polls the release-capable mirrors and
//! installs from whichever offers the newest version.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Author display name (always nevzery branding).
pub const AUTHOR: &str = "nevzery";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mirror {
    /// Pick the mirror offering the newest release automatically.
    #[default]
    Auto,
    GitLab,
    Codeberg,
    GitHub,
}

impl Mirror {
    pub const ALL: [Mirror; 4] = [
        Mirror::Auto,
        Mirror::GitLab,
        Mirror::Codeberg,
        Mirror::GitHub,
    ];

    /// Mirrors polled by Mirror::Auto, in tie-break order.
    pub const AUTO_MIRRORS: [Mirror; 3] = [Mirror::GitLab, Mirror::Codeberg, Mirror::GitHub];

    pub const fn id(&self) -> &'static str {
        match self {
            Mirror::Auto => "auto",
            Mirror::GitLab => "gitlab",
            Mirror::Codeberg => "codeberg",
            Mirror::GitHub => "github",
        }
    }

    pub const fn label(&self) -> &'static str {
        match self {
            Mirror::Auto => "Auto",
            Mirror::GitLab => "GitLab",
            Mirror::Codeberg => "Codeberg",
            Mirror::GitHub => "GitHub",
        }
    }

    pub const fn profile_url(&self) -> &'static str {
        match self {
            // Auto resolves to a concrete mirror at update time; GitLab is the
            // canonical fallback for static links.
            Mirror::Auto | Mirror::GitLab => "https://gitlab.com/n3vzery",
            Mirror::Codeberg => "https://codeberg.org/nevzery",
            Mirror::GitHub => "https://github.com/sambukuper",
        }
    }

    pub const fn project_url(&self) -> &'static str {
        match self {
            Mirror::Auto | Mirror::GitLab => "https://gitlab.com/n3vzery/nztool_oar",
            Mirror::Codeberg => "https://codeberg.org/nevzery/nztool_oar",
            Mirror::GitHub => "https://github.com/sambukuper/nztool_oar",
        }
    }

    pub const fn releases_page(&self) -> &'static str {
        match self {
            Mirror::Auto | Mirror::GitLab => "https://gitlab.com/n3vzery/nztool_oar/-/releases",
            Mirror::Codeberg => "https://codeberg.org/nevzery/nztool_oar/releases",
            Mirror::GitHub => "https://github.com/sambukuper/nztool_oar/releases",
        }
    }

    pub const fn releases_api(&self) -> &'static str {
        match self {
            Mirror::Auto | Mirror::GitLab => {
                "https://gitlab.com/api/v4/projects/n3vzery%2Fnztool_oar/releases?per_page=1"
            }
            Mirror::Codeberg => {
                "https://codeberg.org/api/v1/repos/nevzery/nztool_oar/releases?limit=1"
            }
            Mirror::GitHub => {
                "https://api.github.com/repos/sambukuper/nztool_oar/releases?per_page=1"
            }
        }
    }

    pub fn release_page_for_tag(&self, tag: &str) -> String {
        match self {
            Mirror::Auto | Mirror::GitLab => {
                format!("https://gitlab.com/n3vzery/nztool_oar/-/releases/{tag}")
            }
            Mirror::Codeberg => {
                format!("https://codeberg.org/nevzery/nztool_oar/releases/tag/{tag}")
            }
            Mirror::GitHub => {
                format!("https://github.com/sambukuper/nztool_oar/releases/tag/{tag}")
            }
        }
    }
}

impl std::fmt::Display for Mirror {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}

static CURRENT_MIRROR: AtomicUsize = AtomicUsize::new(0);

pub fn set_current_mirror(m: Mirror) {
    let val = match m {
        Mirror::Auto => 0,
        Mirror::GitLab => 1,
        Mirror::Codeberg => 2,
        Mirror::GitHub => 3,
    };
    CURRENT_MIRROR.store(val, Ordering::SeqCst);
}

pub fn current_mirror() -> Mirror {
    match CURRENT_MIRROR.load(Ordering::SeqCst) {
        1 => Mirror::GitLab,
        2 => Mirror::Codeberg,
        3 => Mirror::GitHub,
        _ => Mirror::Auto,
    }
}

pub fn id() -> &'static str {
    current_mirror().id()
}

pub fn label() -> &'static str {
    current_mirror().label()
}

pub fn profile_url() -> &'static str {
    current_mirror().profile_url()
}

pub fn project_url() -> &'static str {
    current_mirror().project_url()
}

pub fn releases_page() -> &'static str {
    current_mirror().releases_page()
}

pub fn releases_api() -> &'static str {
    current_mirror().releases_api()
}

pub fn release_page_for_tag(tag: &str) -> String {
    current_mirror().release_page_for_tag(tag)
}

#[cfg(test)]
mod tests {
    use super::Mirror;

    #[test]
    fn available_mirrors_are_auto_gitlab_codeberg_github() {
        assert_eq!(
            Mirror::ALL,
            [
                Mirror::Auto,
                Mirror::GitLab,
                Mirror::Codeberg,
                Mirror::GitHub
            ]
        );
        assert_eq!(
            Mirror::AUTO_MIRRORS,
            [Mirror::GitLab, Mirror::Codeberg, Mirror::GitHub]
        );
    }
}
