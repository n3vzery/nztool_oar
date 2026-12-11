use log::{info, warn};
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Locates the OBS Studio executable or shortcut.
pub fn find_obs(custom_path: Option<&str>) -> Option<PathBuf> {
    if let Some(cp) = custom_path {
        let p = PathBuf::from(cp);
        if p.is_file() {
            info!("Found OBS from custom path: {:?}", p);
            return Some(p);
        }
    }

    if let Some(p) = find_in_registry() {
        info!("Found OBS via Registry: {:?}", p);
        return Some(p);
    }

    if let Some(p) = find_in_steam() {
        info!("Found OBS via Steam: {:?}", p);
        return Some(p);
    }

    if let Some(p) = find_in_common_paths() {
        info!("Found OBS via common paths: {:?}", p);
        return Some(p);
    }

    if let Some(p) = find_in_start_menu() {
        info!("Found OBS shortcut in Start Menu: {:?}", p);
        return Some(p);
    }

    warn!("OBS Studio was not found on the system");
    None
}

/// Launches OBS Studio, ensuring the working directory is set to bin\64bit.
pub fn launch_obs(custom_path: Option<&str>) -> Result<(), String> {
    let obs_path = find_obs(custom_path).ok_or_else(|| "OBS not found".to_string())?;

    if obs_path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("lnk"))
        .unwrap_or(false)
    {
        // Launching .lnk shortcut
        let mut cmd = Command::new("explorer.exe");
        cmd.arg(&obs_path);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        cmd.spawn()
            .map_err(|e| format!("Failed to open shortcut: {e}"))?;
        return Ok(());
    }

    let work_dir = obs_path.parent().unwrap_or_else(|| Path::new("."));
    info!(
        "Launching OBS from {:?} with working dir {:?}",
        obs_path, work_dir
    );

    let mut cmd = Command::new(&obs_path);
    cmd.current_dir(work_dir);

    #[cfg(windows)]
    {
        // CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS to run completely independently
        const DETACHED: u32 = 0x00000008 | 0x00000200;
        cmd.creation_flags(DETACHED);
    }

    cmd.spawn()
        .map_err(|e| format!("Failed to spawn OBS process: {e}"))?;
    Ok(())
}

fn query_reg(key: &str, value_name: Option<&str>) -> Option<String> {
    let mut cmd = Command::new("reg.exe");
    cmd.arg("query").arg(key);
    if let Some(val) = value_name {
        cmd.arg("/v").arg(val);
    } else {
        cmd.arg("/ve");
    }
    #[cfg(windows)]
    cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW

    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        if line.contains("REG_SZ") || line.contains("REG_EXPAND_SZ") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if let Some(idx) = parts
                .iter()
                .position(|&p| p == "REG_SZ" || p == "REG_EXPAND_SZ")
            {
                if idx + 1 < parts.len() {
                    let data = parts[idx + 1..].join(" ");
                    return Some(data.trim().to_string());
                }
            }
        }
    }
    None
}

fn check_obs_dir(dir: &Path) -> Option<PathBuf> {
    let cand64 = dir.join("bin").join("64bit").join("obs64.exe");
    if cand64.is_file() {
        return Some(cand64);
    }
    let cand32 = dir.join("bin").join("32bit").join("obs32.exe");
    if cand32.is_file() {
        return Some(cand32);
    }
    let root_exe = dir.join("obs64.exe");
    if root_exe.is_file() {
        return Some(root_exe);
    }
    None
}

fn find_in_registry() -> Option<PathBuf> {
    for root in [
        "HKLM\\SOFTWARE\\OBS Studio",
        "HKCU\\SOFTWARE\\OBS Studio",
        "HKLM\\SOFTWARE\\WOW6432Node\\OBS Studio",
    ] {
        if let Some(install_dir) = query_reg(root, None) {
            if let Some(p) = check_obs_dir(Path::new(&install_dir)) {
                return Some(p);
            }
        }
    }

    for root in [
        "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\obs64.exe",
        "HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\obs64.exe",
        "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\obs.exe",
    ] {
        if let Some(exe_path) = query_reg(root, None) {
            let p = PathBuf::from(exe_path);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    None
}

fn find_in_steam() -> Option<PathBuf> {
    let steam_path = query_reg("HKCU\\Software\\Valve\\Steam", Some("SteamPath"))?;
    let steam_dir = PathBuf::from(steam_path.replace('/', "\\"));

    // Check main steamapps
    let main_obs = steam_dir
        .join("steamapps")
        .join("common")
        .join("OBS Studio");
    if let Some(p) = check_obs_dir(&main_obs) {
        return Some(p);
    }

    // Parse libraryfolders.vdf for external Steam libraries on other drives
    let vdf = steam_dir.join("steamapps").join("libraryfolders.vdf");
    if let Ok(content) = std::fs::read_to_string(&vdf) {
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("\"path\"") {
                let parts: Vec<&str> = trimmed.split('"').collect();
                if parts.len() >= 4 {
                    let lib_dir = PathBuf::from(parts[3].replace("\\\\", "\\"));
                    let obs_dir = lib_dir.join("steamapps").join("common").join("OBS Studio");
                    if let Some(p) = check_obs_dir(&obs_dir) {
                        return Some(p);
                    }
                }
            }
        }
    }

    None
}

fn find_in_common_paths() -> Option<PathBuf> {
    let drives = ['C', 'D', 'E', 'F', 'G', 'H', 'X', 'Y', 'Z'];
    let relative_paths = [
        "Program Files\\obs-studio",
        "Program Files (x86)\\obs-studio",
        "Program Files\\OBS Studio",
        "Program Files (x86)\\OBS Studio",
        "obs-studio",
        "OBS Studio",
        "OBS-Studio",
        "SteamLibrary\\steamapps\\common\\OBS Studio",
        "Games\\SteamLibrary\\steamapps\\common\\OBS Studio",
    ];

    for drive in drives {
        for rel in relative_paths {
            let dir = PathBuf::from(format!("{drive}:\\{rel}"));
            if let Some(p) = check_obs_dir(&dir) {
                return Some(p);
            }
        }
    }

    // Check user-specific directories
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let p = PathBuf::from(local_app_data)
            .join("Programs")
            .join("obs-studio");
        if let Some(found) = check_obs_dir(&p) {
            return Some(found);
        }
    }

    if let Ok(user_profile) = std::env::var("USERPROFILE") {
        let p = PathBuf::from(user_profile)
            .join("scoop")
            .join("apps")
            .join("obs-studio")
            .join("current");
        if let Some(found) = check_obs_dir(&p) {
            return Some(found);
        }
    }

    None
}

fn find_in_start_menu() -> Option<PathBuf> {
    let dirs = [
        PathBuf::from("C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs"),
        std::env::var("APPDATA")
            .map(|a| PathBuf::from(a).join("Microsoft\\Windows\\Start Menu\\Programs"))
            .unwrap_or_default(),
    ];

    for dir in dirs {
        if !dir.exists() {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    if name.to_ascii_lowercase().contains("obs") && name.ends_with(".lnk") {
                        return Some(p);
                    }
                } else if p.is_dir() {
                    let folder_name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    if folder_name.to_ascii_lowercase().contains("obs") {
                        if let Ok(sub_entries) = std::fs::read_dir(&p) {
                            for sub in sub_entries.flatten() {
                                let sub_path = sub.path();
                                if sub_path
                                    .extension()
                                    .and_then(|s| s.to_str())
                                    .map(|s| s.eq_ignore_ascii_case("lnk"))
                                    .unwrap_or(false)
                                {
                                    return Some(sub_path);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_obs() {
        if let Some(obs) = find_obs(None) {
            assert!(obs.exists());
        }
    }
}
