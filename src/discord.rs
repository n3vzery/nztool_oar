//! Discord Rich Presence over the Discord client's local IPC pipe.
//!
//! Presence talks only to the Discord desktop client: it opens one of the
//! `\\.\pipe\discord-ipc-N` named pipes and sends `SET_ACTIVITY` frames. No DLL
//! is injected and the game process is never touched. If Discord is not
//! running there is no pipe, so every attempt fails silently and the next
//! re-assert (20 s) tries again.

use std::io::Write;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::timer::{self, TimerPhase};

/// Discord application "nztool oar"; it owns the art asset `nztool`.
pub const DISCORD_APPLICATION_ID: &str = "1576292210213916763";

/// How often the worker re-sends the current activity, so the card comes back
/// after a Discord restart or after anything else cleared it.
const REASSERT_INTERVAL: Duration = Duration::from_secs(20);

/// How often the worker reads the timer's game state. This is a cheap local
/// read, not IPC: SET_ACTIVITY still goes out only on a change or a re-assert.
const POLL_INTERVAL: Duration = Duration::from_millis(250);

const DETAILS: &str = "Nztool use";
const LARGE_IMAGE: &str = "nztool";
const LARGE_IMAGE_TEXT: &str = "Nztool";
const BUTTON_SPEEDRUN: (&str, &str) = ("Speedrun.com", "https://www.speedrun.com/oar");
const BUTTON_DOWNLOAD: (&str, &str) = (
    "Download Nztool",
    "https://gitlab.com/n3vzery/nztool_oar/-/releases",
);
const MENU_STATE: &str = "Main Menu";

/// Tier suffix appended to the state line for a licensed role. `User` carries
/// none, so the card stays exactly as it was before licenses existed.
const TESTER_TIER: &str = "Tester";
const DEVELOPER_TIER: &str = "Developer";

/// License tier shared with the presence worker: 0 = User, 1 = Tester,
/// 2 = Developer. Written by the license refresh path on the UI thread and read
/// once per poll on the presence thread, so a role change reaches the card
/// without a single frame being painted.
static LICENSE_TIER: AtomicU8 = AtomicU8::new(0);

/// The state-line suffix for a license role; `None` for `User`.
pub fn tier_label(role: crate::license::Role) -> Option<&'static str> {
    match role {
        crate::license::Role::User => None,
        crate::license::Role::Tester => Some(TESTER_TIER),
        crate::license::Role::Developer => Some(DEVELOPER_TIER),
    }
}

/// Publish the current license role to the presence worker.
pub fn set_license_tier(role: crate::license::Role) {
    let code = match role {
        crate::license::Role::User => 0,
        crate::license::Role::Tester => 1,
        crate::license::Role::Developer => 2,
    };
    LICENSE_TIER.store(code, Ordering::Relaxed);
}

fn current_tier() -> Option<&'static str> {
    match LICENSE_TIER.load(Ordering::Relaxed) {
        1 => Some(TESTER_TIER),
        2 => Some(DEVELOPER_TIER),
        _ => None,
    }
}

/// Raw map name -> the name a player knows it by. Covers the heist maps listed
/// in `knowledge/game-states.md`; anything else is prettified from its
/// identifier (`Map_NewHeist` -> `Map New Heist`).
const MAP_DISPLAY_NAMES: &[(&str, &str)] = &[
    ("Bar_drugs", "Bar"),
    ("Casino", "Casino"),
    ("CIA_Base", "CIA Base"),
    ("Halloween_Mansion", "Halloween Mansion"),
    ("JewelleryStore", "Jewellery Store"),
    ("Knightsbridge_day", "Knightsbridge"),
    ("Mansion_Car", "Mansion"),
    ("Map_AIDataCenter", "AI Data Center"),
    ("Map_Harbour", "Harbour"),
    ("Map_NewsStation", "News Station"),
    ("Map_PostalOffice", "Postal Office"),
    ("Map_Sciencelab", "Science Lab"),
    ("Map_WineStore", "Wine Store"),
    ("Museum_night", "Museum"),
    ("Small_Bank", "Small Bank"),
    ("Tutorial_Loud", "Tutorial (Loud)"),
    ("Tutorial_Stealth", "Tutorial (Stealth)"),
];

/// One observation of the timer's game state, the only input the presence needs.
pub struct GamePresenceInput {
    pub connected: bool,
    pub level: String,
    pub running: bool,
    /// License tier to show next to the state; `None` for `User`.
    pub tier: Option<&'static str>,
    /// Run time the timer has already counted, so the Discord start stamp is the
    /// real start even when the presence starts watching mid-run.
    pub elapsed_ms: i64,
}

/// What is on the card right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresenceState {
    pub details: String,
    pub state: Option<String>,
    /// Unix milliseconds when the current run started; `None` when no run is live.
    pub started_ms: Option<i64>,
    /// SEAM for a host/client segment. Stage 1 concluded the role cannot be
    /// proven from the existing dumps (PlayerArray count is the lobby size, not
    /// the role, and NetMode cannot be located offline), so this stays `None`
    /// and contributes nothing to the state line. Once a signal is proven, fill
    /// this field and render it in `activity_payload`; nothing else changes.
    #[allow(dead_code)]
    pub role: Option<String>,
    /// License tier shown after the state line ("Tester" / "Developer").
    /// Separate from `role`: this is entitlement data from the signed license,
    /// never a game host/client claim.
    pub tier: Option<&'static str>,
}

/// Turns successive game-state observations into presence states, remembering
/// the last meaningful one so a travel world never flashes a raw name.
pub struct PresenceTracker {
    last_meaningful: Option<String>,
    started_ms: Option<i64>,
    last_elapsed_ms: Option<i64>,
}

impl PresenceTracker {
    pub fn new() -> Self {
        Self {
            last_meaningful: None,
            started_ms: None,
            last_elapsed_ms: None,
        }
    }

    pub fn observe(&mut self, input: &GamePresenceInput, now_ms: i64) -> PresenceState {
        if !input.connected {
            // Nothing to describe: drop the memory too, so the next session
            // starts from the world it actually loads.
            self.last_meaningful = None;
            self.started_ms = None;
            self.last_elapsed_ms = None;
            return PresenceState {
                details: DETAILS.to_string(),
                state: None,
                started_ms: None,
                role: None,
                tier: input.tier,
            };
        }

        if input.running {
            let restarted = self
                .last_elapsed_ms
                .is_some_and(|prev| input.elapsed_ms < prev);
            if self.started_ms.is_none() || restarted {
                self.started_ms = Some(now_ms - input.elapsed_ms);
            }
            self.last_elapsed_ms = Some(input.elapsed_ms);
        } else {
            self.started_ms = None;
            self.last_elapsed_ms = None;
        }

        let level = input.level.trim();
        let visible = if is_main_menu(level) {
            let name = MENU_STATE.to_string();
            self.last_meaningful = Some(name.clone());
            Some(name)
        } else if is_real_map(level) {
            let name = display_name(level);
            self.last_meaningful = Some(name.clone());
            Some(name)
        } else {
            // Travel world, failed read or empty name: keep the last state.
            self.last_meaningful.clone()
        };

        PresenceState {
            details: DETAILS.to_string(),
            state: visible,
            started_ms: self.started_ms,
            role: None,
            tier: input.tier,
        }
    }
}

fn is_main_menu(level: &str) -> bool {
    level.to_ascii_lowercase().contains("mainmenu")
}

/// A level name that names a place: not the menu, not a travel world, not a
/// failed read.
fn is_real_map(level: &str) -> bool {
    !is_main_menu(level) && !is_transition_level(level)
}

fn is_transition_level(level: &str) -> bool {
    let lower = level.to_ascii_lowercase();
    lower.is_empty()
        || lower == "unknown"
        || lower == "none"
        || lower == "persistentlevel"
        || lower.contains("transition")
        || lower.contains("menuload")
}

/// The display name for a raw level name: the table first, then words split out
/// of the identifier.
pub fn display_name(raw: &str) -> String {
    let raw = raw.trim();
    if let Some((_, name)) = MAP_DISPLAY_NAMES
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(raw))
    {
        return (*name).to_string();
    }
    prettify(raw)
}

/// `JewelleryStore` -> `Jewellery Store`, `Map_NewHeist` -> `Map New Heist`,
/// `AIDataCenter` -> `AI Data Center`.
fn prettify(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    for (i, ch) in chars.iter().copied().enumerate() {
        if !ch.is_alphanumeric() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            continue;
        }
        let prev = i.checked_sub(1).and_then(|p| chars.get(p)).copied();
        let next = chars.get(i + 1).copied();
        let starts_word = ch.is_uppercase()
            && (prev.is_some_and(|p| p.is_lowercase() || p.is_ascii_digit())
                || (prev.is_some_and(|p| p.is_uppercase())
                    && next.is_some_and(|n| n.is_lowercase())));
        if starts_word && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        word.push(ch);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
        .iter()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The `activity` object sent in `SET_ACTIVITY`.
pub fn activity_payload(state: &PresenceState) -> Value {
    let mut activity = json!({
        "details": state.details,
        "assets": { "large_image": LARGE_IMAGE, "large_text": LARGE_IMAGE_TEXT },
        "buttons": [
            { "label": BUTTON_SPEEDRUN.0, "url": BUTTON_SPEEDRUN.1 },
            { "label": BUTTON_DOWNLOAD.0, "url": BUTTON_DOWNLOAD.1 },
        ],
    });
    if let Some(text) = &state.state {
        let line = match state.tier {
            Some(tier) => format!("{text} · {tier}"),
            None => text.clone(),
        };
        activity["state"] = json!(line);
    }
    if let Some(start) = state.started_ms {
        activity["timestamps"] = json!({ "start": start });
    }
    // `state.role` is deliberately not read: the role is unproven (see the
    // field's comment), so the state line only ever names the place.
    activity
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// The timer's game state, read on the presence thread. The presence must not
/// depend on the window painting a frame: Nztool sits behind the game (or
/// minimized) for whole sessions, and egui only calls `update` on a repaint.
fn current_input() -> GamePresenceInput {
    // The three arguments only fill display-only snapshot fields
    // (`target_time`, `sound_enabled`, `auto_enabled`), which the presence never
    // reads; phase, elapsed, connection and level are raw timer state.
    let snapshot = timer::get_snapshot(0.0, false, false);
    GamePresenceInput {
        connected: snapshot.is_game_connected,
        level: snapshot.level_name,
        running: snapshot.phase == TimerPhase::Running,
        elapsed_ms: snapshot.elapsed.as_millis() as i64,
        tier: current_tier(),
    }
}

enum Command {
    Enabled(bool),
    Stop,
}

/// Handle to the presence worker thread.
pub struct DiscordPresence {
    tx: Sender<Command>,
    enabled: bool,
}

impl DiscordPresence {
    pub fn new(enabled: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("discord-presence".to_string())
            .spawn(move || worker(rx, enabled));
        Self { tx, enabled }
    }

    /// Mirror the option value to the worker. Cheap and frame-local: only a
    /// change crosses the channel, and only the worker talks to Discord.
    pub fn set_enabled(&mut self, enabled: bool) {
        if enabled != self.enabled {
            self.enabled = enabled;
            let _ = self.tx.send(Command::Enabled(enabled));
        }
    }
}

impl Drop for DiscordPresence {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Stop);
    }
}

fn worker(rx: Receiver<Command>, mut enabled: bool) {
    let mut conn: Option<Connection> = None;
    let mut tracker = PresenceTracker::new();
    // What the card is known to show, and when a re-assert last succeeded.
    let mut shown: Option<Value> = None;
    let mut last_ok: Option<Instant> = None;
    let mut next_retry = Instant::now();
    let mut online: Option<bool> = None;
    loop {
        let now = Instant::now();
        let input = current_input();
        let state = tracker.observe(&input, now_unix_ms());
        let desired = enabled.then(|| activity_payload(&state));

        let changed = desired != shown;
        let due = last_ok.is_some_and(|t| t.elapsed() >= REASSERT_INTERVAL);
        if now >= next_retry && (changed || due) {
            if push(&mut conn, desired.as_ref()) {
                if online != Some(true) {
                    log::info!("Discord Presence: IPC connected");
                    online = Some(true);
                }
                match &desired {
                    Some(payload) => log::info!(
                        "Discord Presence: SET_ACTIVITY ts={} level={} state={:?} running={} changed={} assert={} payload={}",
                        now_unix_ms(),
                        input.level,
                        state.state,
                        input.running,
                        changed,
                        !changed,
                        payload
                    ),
                    None => log::info!("Discord Presence: SET_ACTIVITY activity=null"),
                }
                shown = desired.clone();
                last_ok = desired.as_ref().map(|_| Instant::now());
                next_retry = Instant::now();
            } else {
                if online != Some(false) {
                    log::info!("Discord Presence: no Discord IPC pipe, retrying");
                    online = Some(false);
                }
                // Discord is gone, so nothing shows; rebuild the card on return.
                shown = None;
                last_ok = None;
                next_retry = Instant::now() + REASSERT_INTERVAL;
            }
        }

        match rx.recv_timeout(POLL_INTERVAL) {
            Ok(Command::Enabled(value)) => enabled = value,
            Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}

/// One IPC attempt. Returns whether the frame was written.
fn push(conn: &mut Option<Connection>, activity: Option<&Value>) -> bool {
    if conn.is_none() {
        *conn = Connection::open();
    }
    let ok = match conn.as_mut() {
        Some(conn) => match activity {
            Some(activity) => conn.set_activity(activity),
            None => conn.clear_activity(),
        },
        None => false,
    };
    if !ok {
        // Discord closed the pipe (quit or restart): drop it and reconnect on a
        // later tick.
        *conn = None;
    }
    ok
}

struct Connection {
    pipe: std::fs::File,
    nonce: u64,
}

impl Connection {
    fn open() -> Option<Self> {
        for slot in 0..10 {
            let path = format!(r"\\.\pipe\discord-ipc-{slot}");
            let Ok(mut pipe) = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&path)
            else {
                continue;
            };
            let handshake = json!({ "v": 1, "client_id": DISCORD_APPLICATION_ID });
            if pipe.write_all(&frame(0, &handshake.to_string())).is_ok()
                && pipe.flush().is_ok()
            {
                return Some(Self { pipe, nonce: 0 });
            }
        }
        None
    }

    fn set_activity(&mut self, activity: &Value) -> bool {
        self.send_activity(Some(activity))
    }

    fn clear_activity(&mut self) -> bool {
        self.send_activity(None)
    }

    fn send_activity(&mut self, activity: Option<&Value>) -> bool {
        self.nonce += 1;
        let payload = json!({
            "cmd": "SET_ACTIVITY",
            "args": {
                "pid": std::process::id(),
                "activity": activity.cloned().unwrap_or(Value::Null),
            },
            "nonce": format!("nztool-{}", self.nonce),
        });
        self.pipe
            .write_all(&frame(1, &payload.to_string()))
            .is_ok()
            && self.pipe.flush().is_ok()
    }
}

/// One IPC frame: little-endian opcode, little-endian payload length, JSON.
fn frame(opcode: u32, payload: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&opcode.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(connected: bool, level: &str, running: bool) -> GamePresenceInput {
        GamePresenceInput {
            connected,
            level: level.to_string(),
            running,
            elapsed_ms: 0,
            tier: None,
        }
    }

    #[test]
    fn menu_shows_main_menu() {
        let mut tracker = PresenceTracker::new();
        let state = tracker.observe(&input(true, "MainMenu", false), 1_000);
        assert_eq!(state.details, "Nztool use");
        assert_eq!(state.state.as_deref(), Some("Main Menu"));
        assert!(state.started_ms.is_none());
        assert!(state.role.is_none());
    }

    #[test]
    fn known_heist_map_shows_its_display_name() {
        let mut tracker = PresenceTracker::new();
        let state = tracker.observe(&input(true, "JewelleryStore", true), 5_000);
        assert_eq!(state.state.as_deref(), Some("Jewellery Store"));
        assert_eq!(state.started_ms, Some(5_000));
    }

    #[test]
    fn unknown_heist_map_is_split_into_words() {
        assert_eq!(display_name("Map_NewHeist"), "Map New Heist");
        assert_eq!(display_name("Brand_New_Map"), "Brand New Map");
        let mut tracker = PresenceTracker::new();
        let state = tracker.observe(&input(true, "New_Museum_Wing", false), 0);
        assert_eq!(state.state.as_deref(), Some("New Museum Wing"));
    }

    #[test]
    fn transitional_world_keeps_the_last_meaningful_state() {
        let mut tracker = PresenceTracker::new();
        let heist = tracker.observe(&input(true, "Map_Harbour", true), 1_000);
        assert_eq!(heist.state.as_deref(), Some("Harbour"));

        for transitional in [
            "TRANSITIONAL",
            "Transition",
            "Menuload",
            "PersistentLevel",
            "",
            "Unknown",
            "None",
        ] {
            let state = tracker.observe(&input(true, transitional, true), 2_000);
            assert_eq!(
                state.state.as_deref(),
                Some("Harbour"),
                "{transitional} flashed to {:?}",
                state.state
            );
        }
    }

    #[test]
    fn no_game_has_no_state_line() {
        let mut tracker = PresenceTracker::new();
        let _ = tracker.observe(&input(true, "Small_Bank", true), 1_000);
        let state = tracker.observe(&input(false, "", false), 2_000);
        assert!(state.state.is_none());
        assert!(state.started_ms.is_none());
        assert_eq!(state.details, "Nztool use");
    }

    #[test]
    fn the_start_stamp_lives_through_the_run_and_clears_after_it() {
        let mut tracker = PresenceTracker::new();
        let first = tracker.observe(&input(true, "Small_Bank", true), 1_000);
        let later = tracker.observe(&input(true, "Small_Bank", true), 9_000);
        assert_eq!(first.started_ms, Some(1_000));
        assert_eq!(later.started_ms, Some(1_000), "the stamp must not move");
        let stopped = tracker.observe(&input(true, "Small_Bank", false), 10_000);
        assert!(stopped.started_ms.is_none());
    }

    #[test]
    fn the_start_stamp_matches_the_timers_elapsed_time() {
        let mut tracker = PresenceTracker::new();
        let mut observation = input(true, "Small_Bank", true);
        observation.elapsed_ms = 1_200;
        let state = tracker.observe(&observation, 5_000);
        assert_eq!(state.started_ms, Some(3_800));
    }

    #[test]
    fn the_state_line_follows_menu_map_a_map_b_menu() {
        let mut tracker = PresenceTracker::new();
        let steps = [
            ("MainMenu", "Main Menu"),
            ("JewelleryStore", "Jewellery Store"),
            ("Map_Harbour", "Harbour"),
            ("MainMenu", "Main Menu"),
        ];
        let mut previous: Option<String> = None;
        for (step, (level, expected)) in steps.iter().enumerate() {
            let state = tracker.observe(&input(true, level, false), 1_000 + 250 * step as i64);
            let payload = activity_payload(&state);
            let current = payload["state"].as_str().map(str::to_string);
            assert_eq!(current.as_deref(), Some(*expected), "step {level}");
            if step > 0 {
                assert_ne!(current, previous, "step {level} did not change the state line");
            }
            previous = current;
        }
    }

    #[test]
    fn the_payload_carries_the_artifact_the_buttons_and_no_role() {
        let mut tracker = PresenceTracker::new();
        let state = tracker.observe(&input(true, "JewelleryStore", true), 4_200);
        let payload = activity_payload(&state);
        assert_eq!(payload["details"], "Nztool use");
        assert_eq!(payload["state"], "Jewellery Store");
        assert_eq!(payload["assets"]["large_image"], "nztool");
        assert_eq!(payload["timestamps"]["start"], 4_200);
        assert_eq!(payload["buttons"][0]["label"], "Speedrun.com");
        assert_eq!(payload["buttons"][0]["url"], "https://www.speedrun.com/oar");
        assert_eq!(payload["buttons"][1]["label"], "Download Nztool");
        assert_eq!(
            payload["buttons"][1]["url"],
            "https://gitlab.com/n3vzery/nztool_oar/-/releases"
        );
        let text = payload.to_string().to_ascii_lowercase();
        assert!(!text.contains("host") && !text.contains("solo") && !text.contains("client"));
    }

    fn input_with_tier(
        connected: bool,
        level: &str,
        running: bool,
        tier: Option<&'static str>,
    ) -> GamePresenceInput {
        GamePresenceInput {
            tier,
            ..input(connected, level, running)
        }
    }

    #[test]
    fn the_tier_suffix_maps_only_testers_and_developers() {
        assert_eq!(tier_label(crate::license::Role::User), None);
        assert_eq!(tier_label(crate::license::Role::Tester), Some("Tester"));
        assert_eq!(
            tier_label(crate::license::Role::Developer),
            Some("Developer")
        );
    }

    #[test]
    fn the_state_line_carries_the_license_tier() {
        let mut tracker = PresenceTracker::new();

        let payload = activity_payload(&tracker.observe(
            &input_with_tier(true, "MainMenu", false, Some("Tester")),
            1_000,
        ));
        assert_eq!(payload["state"], "Main Menu · Tester");

        let payload = activity_payload(&tracker.observe(
            &input_with_tier(true, "JewelleryStore", true, Some("Developer")),
            2_000,
        ));
        assert_eq!(payload["state"], "Jewellery Store · Developer");

        let payload = activity_payload(&tracker.observe(
            &input_with_tier(true, "MainMenu", false, Some("Developer")),
            3_000,
        ));
        assert_eq!(payload["state"], "Main Menu · Developer");

        let payload = activity_payload(&tracker.observe(
            &input_with_tier(true, "JewelleryStore", false, Some("Tester")),
            4_000,
        ));
        assert_eq!(payload["state"], "Jewellery Store · Tester");
        assert_eq!(payload["details"], "Nztool use");
        assert!(payload.get("role").is_none());

        // User: exactly the line the card had before licenses.
        let payload = activity_payload(&tracker.observe(
            &input_with_tier(true, "MainMenu", false, None),
            5_000,
        ));
        assert_eq!(payload["state"], "Main Menu");
        let payload = activity_payload(&tracker.observe(
            &input_with_tier(true, "JewelleryStore", false, None),
            6_000,
        ));
        assert_eq!(payload["state"], "Jewellery Store");
    }

    #[test]
    fn a_license_change_updates_the_active_state_line() {
        let mut tracker = PresenceTracker::new();
        let active = |tier| input_with_tier(true, "JewelleryStore", true, tier);

        let before = activity_payload(&tracker.observe(&active(None), 1_000));
        assert_eq!(before["state"], "Jewellery Store");

        let upgraded = activity_payload(&tracker.observe(&active(Some("Developer")), 1_250));
        assert_eq!(upgraded["state"], "Jewellery Store · Developer");
        assert_eq!(upgraded["details"], before["details"]);
        assert_eq!(upgraded["assets"], before["assets"]);
        assert_eq!(upgraded["buttons"], before["buttons"]);
        assert_eq!(upgraded["timestamps"], before["timestamps"]);
        assert_ne!(upgraded, before, "the card must be re-sent");

        let removed = activity_payload(&tracker.observe(&active(None), 1_500));
        assert_eq!(removed, before);
    }

    #[test]
    fn frames_use_the_discord_ipc_header() {
        let bytes = frame(1, "{\"cmd\":\"x\"}");
        assert_eq!(&bytes[0..4], &1u32.to_le_bytes());
        assert_eq!(&bytes[4..8], &11u32.to_le_bytes());
        assert_eq!(&bytes[8..], b"{\"cmd\":\"x\"}");
    }

    #[test]
    fn restarting_a_running_heist_resets_the_start_stamp() {
        let mut tracker = PresenceTracker::new();
        let run1 = tracker.observe(
            &GamePresenceInput {
                connected: true,
                level: "JewelleryStore".to_string(),
                running: true,
                tier: None,
                elapsed_ms: 5_000,
            },
            100_000,
        );
        assert_eq!(run1.started_ms, Some(95_000));

        // During Restart Heist, timer.rs stays Running across TRANSITIONAL until begin_run.
        let transitional = tracker.observe(
            &GamePresenceInput {
                connected: true,
                level: "TRANSITIONAL".to_string(),
                running: true,
                tier: None,
                elapsed_ms: 6_000,
            },
            101_000,
        );
        assert_eq!(transitional.state.as_deref(), Some("Jewellery Store"));
        assert_eq!(transitional.started_ms, Some(95_000));

        // After begin_run resets the timer, elapsed drops back near 0 while running stays true.
        let run2 = tracker.observe(
            &GamePresenceInput {
                connected: true,
                level: "JewelleryStore".to_string(),
                running: true,
                tier: None,
                elapsed_ms: 100,
            },
            112_000,
        );
        assert_eq!(run2.started_ms, Some(111_900));
        assert_ne!(activity_payload(&run2), activity_payload(&run1));
    }
}
