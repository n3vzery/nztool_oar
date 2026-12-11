use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const EMBEDDED_XP_SOUND: &[u8] = include_bytes!("../assets/sounds/xp_gain.wav");
pub const EMBEDDED_HIT_SOUND: &[u8] = include_bytes!("../assets/sounds/hitsound.wav");

static STATE: OnceLock<Arc<Mutex<InternalTimerState>>> = OnceLock::new();
static WORKER_STARTED: AtomicBool = AtomicBool::new(false);
/// How often a full GUObjectArray widget sweep may start. One sweep reads every
/// registered object once (~150 ms of system calls, measured against the running
/// game), so it is spread over `WIDGET_SWEEP_CHUNKS` polls and never blocks the
/// 15 ms poll loop for more than one chunk (~20 ms). Between sweeps the poll only
/// re-reads the cached instances.
const WIDGET_SWEEP_INTERVAL: Duration = Duration::from_secs(1);
/// Chunks one sweep is spread over; one chunk runs per `WIDGET_SWEEP_INTERVAL /
/// WIDGET_SWEEP_CHUNKS`.
const WIDGET_SWEEP_CHUNKS: usize = 8;
/// Hard cap on the object-array walk, so a corrupt `NumElements` can never stall
/// the worker.
const WIDGET_SCAN_MAX_OBJECTS: usize = 250_000;
/// Consecutive running polls (the worker polls every 15 ms while a run is live,
/// so about 3 s) with the heist clock `RobberTruck_C.Timer` not advancing, and
/// with the world still running, that finish the run. On the win screen the game
/// stops its own clock at the final time: the 2026-11-28 in-game log shows it
/// frozen at 110.76 ("Completed in 1:50.76") while the widget count never left 0.
/// The window is deliberately wider than the one load stall the same session
/// shows with a running world (1.1 s), because a false finish ends a live run.
///
/// "World still running" is `UWorld.TimeSeconds` (`+0x5A0`), not the match clock:
/// two paused dumps 4 min 35 s apart show `+0x5A0` bit-identical while
/// `+0x5A4` (UnpausedTimeSeconds) rose by 106.7 s, so `+0x5A4` cannot guard
/// against a pause (knowledge/raw/2026-11-28-pause-dumps-widget-count-and-win-text.md).
const WIN_CLOCK_STALL_POLLS: u32 = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimerPhase {
    /// No game process attached, or the game is on the main menu.
    WaitingForGame,
    /// The game is attached and not on the menu: ready for the next heist load.
    WaitingForStart,
    /// A live run.
    Running,
    /// After a win finish (`target_met` is `Some`) or an abort freeze
    /// (`target_met` is `None`). The result stays on screen until the next run.
    Finished,
}

#[derive(Debug, Clone)]
pub struct TimerSnapshot {
    pub phase: TimerPhase,
    pub elapsed: Duration,
    pub last_finished_time: Option<Duration>,
    pub target_met: Option<bool>,
    pub is_game_connected: bool,
    pub level_name: String,
    pub target_time: f32,
    pub sound_enabled: bool,
    pub auto_enabled: bool,
    pub debug_loading_ended: i32,
    pub debug_end_heist: i32,
    pub debug_end_tutorial: i32,
    pub debug_match_active: i32,
    pub debug_match_time: f32,
    pub debug_alarm_tripped: i32,
    pub debug_pawn_interactable: i32,
    pub debug_pawn_keypad: bool,
    pub rodman_flasks_enabled: bool,
    /// Live `WinUI_C` instances in the GUObjectArray tail (1 = baseline,
    /// 2 = win screen). New decision signal.
    pub win_ui_count: u32,
    /// Live loading/fade/transition widget instances. New log-only signal.
    pub loading_ui_count: u32,
}

impl TimerSnapshot {
    pub fn display_elapsed(&self) -> Duration {
        self.elapsed
    }
}

struct InternalTimerState {
    phase: TimerPhase,
    start_time: Option<Instant>,
    elapsed: Duration,
    last_finished_time: Option<Duration>,
    target_met: Option<bool>,
    is_game_connected: bool,
    level_name: String,

    // Map-sequence tracking for the signal-based state machine.
    last_map: String,
    map_before_transitional: String,

    // Finish guard: the run must have seen the baseline count of 0 before a
    // win_ui_count of 1 can finish it. A win screen left over from the previous
    // run never drops to 0 during the new run, so it cannot finish that run.
    seen_win_ui_baseline_this_run: bool,
    /// Which signal ended the last run, for the finish log and the diag line.
    finish_reason: Option<FinishSignal>,

    // Heist-clock finish: the win screen stops `RobberTruck_C.Timer`, so a clock
    // that stops advancing while the run is live ends it at the moment it froze.
    last_game_clock: Option<f32>,
    /// Previous `UWorld+0x5A0` reading, the world-running guard.
    last_world_time: Option<f32>,
    game_clock_stalled_polls: u32,
    game_clock_advanced_this_run: bool,
    game_clock_last_change_at: Option<Duration>,

    // Latest observed counts, kept for the snapshot and the diag line.
    win_ui_count: u32,
    loading_ui_count: u32,

    // Memory diagnostics, straight from GameMemoryData.
    debug_loading_ended: i32,
    debug_end_heist: i32,
    debug_end_tutorial: i32,
    debug_match_active: i32,
    debug_match_time: f32,
    debug_alarm_tripped: i32,
    debug_pawn_interactable: i32,
    debug_pawn_keypad: bool,

    auto_enabled: bool,
    sound_enabled: bool,
    target_time: f32,
    custom_success_sound: Option<String>,
    custom_fail_sound: Option<String>,
    rodman_flasks_enabled: bool,
}

impl InternalTimerState {
    fn new() -> Self {
        Self {
            phase: TimerPhase::WaitingForGame,
            start_time: None,
            elapsed: Duration::ZERO,
            last_finished_time: None,
            target_met: None,
            is_game_connected: false,
            level_name: String::new(),
            last_map: String::from("Unknown"),
            map_before_transitional: String::from("Unknown"),
            seen_win_ui_baseline_this_run: false,
            finish_reason: None,
            last_game_clock: None,
            last_world_time: None,
            game_clock_stalled_polls: 0,
            game_clock_advanced_this_run: false,
            game_clock_last_change_at: None,
            win_ui_count: 0,
            loading_ui_count: 0,
            debug_loading_ended: 0,
            debug_end_heist: 0,
            debug_end_tutorial: 0,
            debug_match_active: 0,
            debug_match_time: 0.0,
            debug_alarm_tripped: 0,
            debug_pawn_interactable: 0,
            debug_pawn_keypad: false,
            auto_enabled: false,
            sound_enabled: true,
            target_time: 60.0,
            custom_success_sound: None,
            custom_fail_sound: None,
            rodman_flasks_enabled: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerEvent {
    None,
    Started,
    Finished,
    Aborted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FinishMode {
    /// The win screen finished the run: record the target result, play the sound.
    Win,
    /// The player left the heist without a win: freeze the time, no result, no
    /// sound.
    Abort,
    /// The START / STOP button in the app.
    Manual,
}

/// Which signal ended the run. Logged as `finish_reason` in the once-per-second
/// diagnostic line and in the finish log entry, so one session shows which path
/// did the work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FinishSignal {
    /// `win_ui_count` reached 1 after the run had seen the baseline 0: the win
    /// screen spawned its `WinUI_C` instance.
    WinUi,
    /// The heist clock stopped while the world kept running.
    Clock,
    /// The run was left without a win (back to the main menu).
    Abort,
    /// The STOP button in the app.
    Manual,
}

impl FinishSignal {
    fn as_str(self) -> &'static str {
        match self {
            FinishSignal::WinUi => "win_ui",
            FinishSignal::Clock => "clock",
            FinishSignal::Abort => "abort",
            FinishSignal::Manual => "manual",
        }
    }
}

/// One poll of the game process, reduced to the signals the timer decides on.
/// The map name (or TRANSITIONAL), the win UI count, the loading UI count, the
/// heist clock and the connection are read here. The loading count is logged for
/// validation and decides nothing.
#[derive(Debug, Clone, Default)]
struct Observation {
    connected: bool,
    level: String,
    win_ui_count: u32,
    loading_ui_count: u32,
    /// `RobberTruck_C.Timer` in seconds, `None` when there is no truck actor.
    game_clock: Option<f32>,
    /// `UWorld+0x5A4` UnpausedTimeSeconds. Diagnostic only, printed in the diag
    /// line and replayed by the pause test: it keeps rising during a pause, so
    /// the finish rules must never read it.
    match_time: f32,
    /// `UWorld.TimeSeconds` (`+0x5A0`): frozen while the world is paused or
    /// loading, still rising on the win screen. This is the world-running guard
    /// of the clock rule.
    world_time: f32,
}

impl Observation {
    /// The observation vector carried by the once-per-second diagnostic line.
    fn diag(&self) -> String {
        format!(
            "connected={} level={} win_ui={} loading_ui={}",
            self.connected,
            if self.level.is_empty() { "-" } else { &self.level },
            self.win_ui_count,
            self.loading_ui_count
        )
    }
}

/// A playable heist map: not the menu, not a travel transition, not a failed read.
fn is_heist_map(map: &str) -> bool {
    !map.is_empty() && map != "Unknown" && !is_main_menu(map) && !is_transition_map(map)
}

fn is_transition_map(map: &str) -> bool {
    map.eq_ignore_ascii_case("transitional")
}

fn is_main_menu(map: &str) -> bool {
    map.to_ascii_lowercase().contains("mainmenu")
}

fn begin_run(state: &mut InternalTimerState, level: &str, win_ui_count: u32) {
    state.phase = TimerPhase::Running;
    state.start_time = Some(Instant::now());
    state.elapsed = Duration::ZERO;
    state.level_name = level.to_string();
    state.target_met = None;
    state.finish_reason = None;
    // A win screen left over from the previous run (count 1) must be seen at the
    // baseline count (0) during this run before a count of 1 can finish it.
    state.seen_win_ui_baseline_this_run = win_ui_count == 0;
    // A new run starts its own heist-clock tracking; the clock it starts at is
    // not "frozen", it has simply not advanced yet.
    state.last_game_clock = None;
    state.last_world_time = None;
    state.game_clock_stalled_polls = 0;
    state.game_clock_advanced_this_run = false;
    state.game_clock_last_change_at = None;
}

/// The whole timer state machine. One observation per poll in, at most one event
/// out. Nothing here reads a clock, the cursor or window focus.
fn step_timer(
    state: &mut InternalTimerState,
    obs: &Observation,
    auto_enabled: bool,
) -> TimerEvent {
    if !obs.connected {
        // No game process. The idle phase says so, while a live run and a
        // finished result are left untouched so the last run survives a restart
        // of the game.
        state.win_ui_count = 0;
        state.loading_ui_count = 0;
        state.last_map = String::from("Unknown");
        if state.phase == TimerPhase::WaitingForStart {
            state.phase = TimerPhase::WaitingForGame;
        }
        return TimerEvent::None;
    }

    let cur = obs.level.as_str();
    let prev = state.last_map.clone();

    // Remember which map the world travelled away from, so a return to a heist
    // map through TRANSITIONAL can be told apart from the menu start sequence.
    if is_transition_map(cur) && !is_transition_map(&prev) {
        state.map_before_transitional = prev.clone();
    }

    // Keep the snapshot-visible signals up to date.
    state.win_ui_count = obs.win_ui_count;
    state.loading_ui_count = obs.loading_ui_count;
    if !cur.is_empty() {
        state.level_name = cur.to_string();
    }

    // Idle phases only mirror where the game is, so the UI can say what it waits
    // for. They never start a run on their own.
    if state.phase == TimerPhase::WaitingForGame || state.phase == TimerPhase::WaitingForStart {
        state.phase = if is_main_menu(cur) || cur == "Unknown" || cur.is_empty() {
            TimerPhase::WaitingForGame
        } else {
            TimerPhase::WaitingForStart
        };
    }

    let mut event = TimerEvent::None;

    // Start and next mission: the map goes MainMenu -> TRANSITIONAL -> heist
    // map. A stale win count cannot finish that fresh run, see begin_run.
    if auto_enabled
        && is_heist_map(cur)
        && is_transition_map(&prev)
        && is_main_menu(&state.map_before_transitional)
    {
        begin_run(state, cur, obs.win_ui_count);
        event = TimerEvent::Started;
    } else if state.phase == TimerPhase::Running {
        if obs.win_ui_count == 0 {
            state.seen_win_ui_baseline_this_run = true;
        }

        let now = state
            .start_time
            .map(|start| start.elapsed())
            .unwrap_or(state.elapsed);
        let clock_finished_at =
            track_game_clock(state, obs.game_clock, obs.world_time, now);

        if obs.win_ui_count >= 1 && state.seen_win_ui_baseline_this_run {
            // 1) Win finish: the win screen spawned its single `WinUI_C` instance,
            // guarded by the baseline count seen during the run. The widget pass
            // runs at most once per second, so when the game's own heist clock has
            // already stopped with the world still running, the run is stamped at
            // that freeze (the timestamp the clock rule would use) instead of the
            // wall clock of the late poll.
            let at = if state.game_clock_advanced_this_run && state.game_clock_stalled_polls > 0
            {
                state.game_clock_last_change_at
            } else {
                None
            };
            finish_run(state, FinishMode::Win, at, FinishSignal::WinUi);
            event = TimerEvent::Finished;
        } else if let Some(at) = clock_finished_at {
            // 2) The game's own heist clock stopped while the run is live: the
            // win screen froze `RobberTruck_C.Timer` at the final time. Proven
            // in game on 2026-11-28, where the widget count stayed at 0 for the
            // whole run and only the clock marked the win.
            finish_run(state, FinishMode::Win, Some(at), FinishSignal::Clock);
            event = TimerEvent::Finished;
        } else if is_main_menu(cur) && !is_main_menu(&prev) {
            // 3) Abort: the run was live and the map became the main menu
            // without a win finish. Freeze the time, no result, no sound.
            finish_run(state, FinishMode::Abort, None, FinishSignal::Abort);
            event = TimerEvent::Aborted;
        } else if is_heist_map(cur) && is_transition_map(&prev) {
            // 4) Restart: TRANSITIONAL and back to a heist map, without a win
            // finish and without the menu in between.
            begin_run(state, cur, obs.win_ui_count);
            event = TimerEvent::Started;
        } else {
            // 5) Normal running. Pause is deliberately unhandled: the pause menu
            // is not a decision signal, so the run keeps counting.
            state.elapsed = now;
        }
    }

    state.last_map = cur.to_string();
    event
}

/// Ends the run. `at` overrides the wall clock for a finish that is detected a
/// moment after it happened: the heist clock stops on the win screen and the
/// stall is only confirmed a few polls later, so the run is recorded at the
/// moment the game clock froze, not at the moment the app noticed.
fn finish_run(
    state: &mut InternalTimerState,
    mode: FinishMode,
    at: Option<Duration>,
    signal: FinishSignal,
) {
    let final_elapsed = at.unwrap_or_else(|| {
        state
            .start_time
            .map(|start| start.elapsed())
            .unwrap_or(state.elapsed)
    });
    state.start_time = None;
    state.elapsed = final_elapsed;
    state.phase = TimerPhase::Finished;
    state.finish_reason = Some(signal);

    match mode {
        FinishMode::Win | FinishMode::Manual => {
            state.last_finished_time = Some(final_elapsed);
            let met = final_elapsed.as_secs_f32() <= state.target_time;
            state.target_met = Some(met);
            if state.sound_enabled {
                if met {
                    play_success_sound(state.custom_success_sound.as_deref());
                } else {
                    play_fail_sound(state.custom_fail_sound.as_deref());
                }
            }
        }
        FinishMode::Abort => {
            // Freeze the shown time, record no result, play no sound.
            state.target_met = None;
        }
    }
}

/// Feeds one heist-clock reading into the stall tracker. Returns the run time to
/// finish at once the clock has been frozen for `WIN_CLOCK_STALL_POLLS` polls
/// after it had been running: that is the win screen, where the game stops
/// `RobberTruck_C.Timer` at the final time.
///
/// A clock that never advanced during this run cannot finish it, so a truck
/// parked at 0.0 (loadout room, loading screen) never ends a run by itself.
///
/// The world must also be running, tested on `UWorld+0x5A0` (TimeSeconds): it
/// freezes together with the heist clock while the level loads or the game is
/// paused (2026-11-28 log, 14:08:52 = 0.4 / 45.04 on two consecutive seconds;
/// two paused dumps 4 min 35 s apart with `+0x5A0` bit-identical), and it keeps
/// rising on the win screen (gameplay dump 3978.38 -> win dump 4245.50). The
/// match clock `+0x5A4` is *not* used here: it rises during a pause, so a paused
/// run would otherwise be finished as a win after the 3 s window.
fn track_game_clock(
    state: &mut InternalTimerState,
    clock: Option<f32>,
    world_time: f32,
    now: Duration,
) -> Option<Duration> {
    let Some(value) = clock else {
        state.last_game_clock = None;
        state.game_clock_stalled_polls = 0;
        return None;
    };

    let world_running = state
        .last_world_time
        .map_or(true, |prev| world_time > prev);
    state.last_world_time = Some(world_time);

    match state.last_game_clock {
        Some(prev) if value > prev => {
            state.game_clock_advanced_this_run = true;
            state.game_clock_stalled_polls = 0;
            state.game_clock_last_change_at = Some(now);
        }
        Some(_) if world_running => {
            state.game_clock_stalled_polls = state.game_clock_stalled_polls.saturating_add(1);
        }
        Some(_) => {
            // The clock and the world are both frozen: loading or paused, not
            // the win screen, so the stall window starts over when it resumes.
            state.game_clock_stalled_polls = 0;
        }
        None => {}
    }
    state.last_game_clock = Some(value);

    if state.game_clock_advanced_this_run
        && state.game_clock_stalled_polls >= WIN_CLOCK_STALL_POLLS
    {
        return Some(state.game_clock_last_change_at.unwrap_or(now));
    }
    None
}

fn get_state() -> Arc<Mutex<InternalTimerState>> {
    STATE
        .get_or_init(|| Arc::new(Mutex::new(InternalTimerState::new())))
        .clone()
}

pub fn sync_settings(
    auto_enabled: bool,
    sound_enabled: bool,
    target_time: f32,
    _start_delay_ms: u32,
    custom_success: Option<String>,
    custom_fail: Option<String>,
    rodman_flasks_enabled: bool,
) {
    let state_lock = get_state();
    let mut state = state_lock.lock().unwrap();
    if state.auto_enabled && !auto_enabled {
        if state.phase == TimerPhase::Running {
            state.phase = if state.is_game_connected {
                TimerPhase::WaitingForStart
            } else {
                TimerPhase::WaitingForGame
            };
            state.start_time = None;
            state.elapsed = Duration::ZERO;
            state.target_met = None;
            state.seen_win_ui_baseline_this_run = false;
        }
    }
    state.auto_enabled = auto_enabled;
    state.sound_enabled = sound_enabled;
    state.target_time = target_time;
    state.custom_success_sound = custom_success;
    state.custom_fail_sound = custom_fail;
    state.rodman_flasks_enabled = rodman_flasks_enabled;
}

/// Converts an Unreal `FTimespan` tick count (100 ns units) to seconds.
/// Values outside a plausible single-heist range are rejected so a stale or
/// wrong truck pointer cannot put garbage on the overlay.
fn timespan_ticks_to_seconds(ticks: i64) -> Option<f32> {
    const TICKS_PER_SECOND: f64 = 10_000_000.0;
    const MAX_HEIST_SECONDS: f64 = 24.0 * 60.0 * 60.0;

    if ticks < 0 {
        return None;
    }

    let seconds = ticks as f64 / TICKS_PER_SECOND;
    if !seconds.is_finite() || seconds > MAX_HEIST_SECONDS {
        return None;
    }

    Some(seconds as f32)
}

pub fn format_time(d: Duration) -> String {
    let total_millis = d.as_millis();
    let mins = total_millis / 60_000;
    let secs = (total_millis % 60_000) / 1000;
    let millis = total_millis % 1000;
    format!("{:02}:{:02}.{:03}", mins, secs, millis)
}

pub fn play_sound(path: &str) {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = OsStr::new(path).encode_wide().chain(Some(0)).collect();
        const SND_ASYNC: u32 = 0x0001;
        const SND_FILENAME: u32 = 0x00020000;
        const SND_NODEFAULT: u32 = 0x0002;
        unsafe {
            #[link(name = "winmm")]
            unsafe extern "system" {
                fn PlaySoundW(pszSound: *const u16, hmod: isize, fdwSound: u32) -> i32;
            }
            PlaySoundW(wide.as_ptr(), 0, SND_ASYNC | SND_FILENAME | SND_NODEFAULT);
        }
    }
}

pub fn play_sound_bytes(bytes: &'static [u8]) {
    #[cfg(windows)]
    {
        const SND_ASYNC: u32 = 0x0001;
        const SND_MEMORY: u32 = 0x0004;
        const SND_NODEFAULT: u32 = 0x0002;
        unsafe {
            #[link(name = "winmm")]
            unsafe extern "system" {
                fn PlaySoundW(pszSound: *const u16, hmod: isize, fdwSound: u32) -> i32;
            }
            PlaySoundW(
                bytes.as_ptr() as *const u16,
                0,
                SND_ASYNC | SND_MEMORY | SND_NODEFAULT,
            );
        }
    }
}

pub fn play_success_sound(custom_path: Option<&str>) {
    if let Some(path) = custom_path {
        if std::path::Path::new(path).exists() {
            play_sound(path);
            return;
        }
    }
    play_sound_bytes(EMBEDDED_XP_SOUND);
}

pub fn play_fail_sound(custom_path: Option<&str>) {
    if let Some(path) = custom_path {
        if std::path::Path::new(path).exists() {
            play_sound(path);
            return;
        }
    }
    play_sound_bytes(EMBEDDED_HIT_SOUND);
}

pub fn get_snapshot(target_time: f32, sound_enabled: bool, auto_enabled: bool) -> TimerSnapshot {
    let state_lock = get_state();
    let state = state_lock.lock().unwrap();

    // A live run is interpolated from its start instant so the display does not
    // step at the poll rate; every other phase shows the value the machine froze.
    let current_elapsed = if state.phase == TimerPhase::Running {
        state.start_time.map(|s| s.elapsed()).unwrap_or(state.elapsed)
    } else {
        state.elapsed
    };

    TimerSnapshot {
        phase: state.phase.clone(),
        elapsed: current_elapsed,
        last_finished_time: state.last_finished_time,
        target_met: state.target_met,
        is_game_connected: state.is_game_connected,
        level_name: state.level_name.clone(),
        target_time,
        sound_enabled,
        auto_enabled,
        debug_loading_ended: state.debug_loading_ended,
        debug_end_heist: state.debug_end_heist,
        debug_end_tutorial: state.debug_end_tutorial,
        debug_match_active: state.debug_match_active,
        debug_match_time: state.debug_match_time,
        debug_alarm_tripped: state.debug_alarm_tripped,
        debug_pawn_interactable: state.debug_pawn_interactable,
        debug_pawn_keypad: state.debug_pawn_keypad,
        rodman_flasks_enabled: state.rodman_flasks_enabled,
        win_ui_count: state.win_ui_count,
        loading_ui_count: state.loading_ui_count,
    }
}

pub fn manual_start() {
    let state_lock = get_state();
    let mut state = state_lock.lock().unwrap();
    let level = if state.level_name.is_empty() {
        String::from("Unknown")
    } else {
        state.level_name.clone()
    };
    let win_ui_count = state.win_ui_count;
    begin_run(&mut state, &level, win_ui_count);
    log::info!("OAR Timer: started manually ({})", level);
}

pub fn manual_stop(
    target_time: f32,
    sound_enabled: bool,
    custom_success: Option<&str>,
    custom_fail: Option<&str>,
) {
    let state_lock = get_state();
    let mut state = state_lock.lock().unwrap();
    if state.phase != TimerPhase::Running {
        return;
    }
    // The settings the app passes in win over the last synced copy.
    state.target_time = target_time;
    state.sound_enabled = sound_enabled;
    if let Some(path) = custom_success {
        state.custom_success_sound = Some(path.to_string());
    }
    if let Some(path) = custom_fail {
        state.custom_fail_sound = Some(path.to_string());
    }
    finish_run(&mut state, FinishMode::Manual, None, FinishSignal::Manual);
    log::info!(
        "OAR Timer: stopped manually at {} (finish_reason=manual, target {}s, met={:?})",
        format_time(state.elapsed),
        state.target_time,
        state.target_met
    );
}

pub fn manual_reset() {
    let state_lock = get_state();
    let mut state = state_lock.lock().unwrap();
    state.phase = if state.is_game_connected {
        TimerPhase::WaitingForStart
    } else {
        TimerPhase::WaitingForGame
    };
    state.start_time = None;
    state.elapsed = Duration::ZERO;
    state.target_met = None;
    state.seen_win_ui_baseline_this_run = false;
}

pub fn trigger_restart() {
    if let Some(state_arc) = crate::hooks::MOUSE_HOOK_STATE.get() {
        if let Ok(s) = state_arc.lock() {
            let x = s.x_offset;
            let w = s.width;
            let y = s.y_offset + s.restart_y_offset;
            let options = s.advanced_options;
            log::info!("OAR: Dispatching Restart (x={}, w={}, y={})", x, w, y);
            if let Some(tx) = crate::hooks::MOUSE_HOOK_TX.get() {
                let _ = tx.send(crate::worker::WorkerMessage::Restart { x, w, y, options });
            } else {
                std::thread::spawn(move || {
                    crate::worker::Worker::restart(x, w, y, options);
                });
            }
        }
    } else {
        log::warn!("OAR: trigger_restart failed: MOUSE_HOOK_STATE not initialized");
    }
}

pub fn trigger_auto_hack() {
    if let Some(state_arc) = crate::hooks::MOUSE_HOOK_STATE.get() {
        if let Ok(s) = state_arc.lock() {
            let x = s.x_offset;
            let y = s.y_offset;
            let w = s.width;
            let h = s.height;
            let offset_y = s.hacking_esc_y_offset;
            let options = s.advanced_options;
            log::info!(
                "OAR: Dispatching Auto Hacking (x={}, y={}, w={}, h={}, offset_y={})",
                x,
                y,
                w,
                h,
                offset_y
            );
            if let Some(tx) = crate::hooks::MOUSE_HOOK_TX.get() {
                let _ = tx.send(crate::worker::WorkerMessage::AutoHacking {
                    x,
                    y,
                    w,
                    h,
                    offset_y,
                    options,
                });
            } else {
                std::thread::spawn(move || {
                    crate::worker::Worker::auto_hacking(x, y, w, h, offset_y, options);
                });
            }
        }
    } else {
        log::warn!("OAR: trigger_auto_hack failed: MOUSE_HOOK_STATE not initialized");
    }
}

pub fn start_worker() {
    if WORKER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    std::thread::Builder::new()
        .name("oar-auto-timer".into())
        .spawn(move || {
            worker_loop();
        })
        .expect("failed to spawn timer worker");
}

fn worker_loop() {
    let mut reader = OarMemoryReader::new();
    let mut last_auto_restart = Instant::now() - Duration::from_secs(10);
    let mut last_auto_hack = Instant::now() - Duration::from_secs(10);
    let mut last_flask_check = Instant::now() - Duration::from_secs(10);
    let mut poll_interval = Duration::from_millis(15);
    let mut last_diag = Instant::now() - Duration::from_secs(5);

    loop {
        std::thread::sleep(poll_interval);

        let rodman_flasks_enabled = {
            let state_lock = get_state();
            let state = state_lock.lock().unwrap();
            state.rodman_flasks_enabled
        };

        let polled = reader.poll();

        let state_lock = get_state();
        let mut state = state_lock.lock().unwrap();

        state.is_game_connected = polled.is_some();
        // Keep the fast cadence while a run is live or OAR is attached;
        // otherwise idle at 4 Hz (the attach scan is cached in poll()).
        poll_interval = if polled.is_some() || state.phase == TimerPhase::Running {
            Duration::from_millis(15)
        } else {
            Duration::from_millis(250)
        };

        let auto_enabled = state.auto_enabled;

        // One observation per poll feeds the single state machine. The timer no
        // longer looks at the cursor or at window focus: only the game's map
        // name and the two widget counts decide anything.
        let obs = match polled {
            Some(ref data) => Observation {
                connected: true,
                level: data.level.clone(),
                win_ui_count: data.win_ui_count,
                loading_ui_count: data.loading_ui_count,
                game_clock: data.game_elapsed,
                match_time: data.match_time,
                world_time: data.world_time,
            },
            None => Observation::default(),
        };

        match step_timer(&mut state, &obs, auto_enabled) {
            TimerEvent::Started => log::info!("OAR Timer: run started ({})", obs.diag()),
            TimerEvent::Finished => log::info!(
                "OAR Timer: run finished at {} (finish_reason={}, target {}s, met={:?})",
                format_time(state.elapsed),
                state.finish_reason.map(FinishSignal::as_str).unwrap_or("-"),
                state.target_time,
                state.target_met
            ),
            TimerEvent::Aborted => log::info!(
                "OAR Timer: left the heist to the menu, frozen at {} with no result (finish_reason=abort)",
                format_time(state.elapsed)
            ),
            TimerEvent::None => {}
        }

        let Some(data) = polled else {
            continue;
        };

        state.debug_loading_ended = data.loading_ended;
        state.debug_end_heist = data.end_heist;
        state.debug_end_tutorial = data.end_tutorial;
        state.debug_match_active = data.match_active;
        state.debug_match_time = data.match_time;
        state.debug_alarm_tripped = data.alarm_tripped;
        state.debug_pawn_interactable = data.pawn_interactable;
        state.debug_pawn_keypad = data.pawn_is_keypad;

        // One line per second carries the whole observation vector, so a single
        // recorded session answers every open question about the game's states.
        // win_ui_count and loading_ui_count are the two signals still being
        // validated in game; the debug values are the memory-map sanity panel.
        if last_diag.elapsed() >= Duration::from_secs(1) {
            last_diag = Instant::now();
            log::info!(
                "OAR Timer diag: phase={:?} elapsed={} last_finished={} finish_reason={} {} game_clock={:?} truck={} hud={} win={} pause={} menu={} gameover={} loading_ended={} end_heist={} end_tutorial={} match_active={} match_time={:.2} world_time={:.2} alarm={} pawn_interactable={} keypad={}",
                state.phase,
                format_time(state.elapsed),
                state
                    .last_finished_time
                    .map(format_time)
                    .unwrap_or_else(|| "-".to_string()),
                state.finish_reason.map(FinishSignal::as_str).unwrap_or("-"),
                obs.diag(),
                data.game_elapsed,
                data.truck_present,
                data.hud_present,
                data.win_present,
                data.pause_present,
                data.menu_present,
                data.game_over_present,
                state.debug_loading_ended,
                state.debug_end_heist,
                state.debug_end_tutorial,
                state.debug_match_active,
                obs.match_time,
                data.world_time,
                state.debug_alarm_tripped,
                state.debug_pawn_interactable,
                state.debug_pawn_keypad
            );
        }

        let auto_restart_enabled = crate::state::GLOBAL_STATE.feature_enabled
            [crate::features::FeatureId::AutoRestart as usize]
            .load(Ordering::SeqCst);
        let auto_hacking_enabled = crate::state::GLOBAL_STATE.feature_enabled
            [crate::features::FeatureId::AutoHacking as usize]
            .load(Ordering::SeqCst);
        let all_macros_disabled = crate::state::GLOBAL_STATE
            .all_macros_disabled
            .load(Ordering::SeqCst);

        if auto_restart_enabled
            && !all_macros_disabled
            && data.loading_ended == 1
            && data.end_heist == 0
            && data.alarm_tripped != 0
        {
            if last_auto_restart.elapsed() >= Duration::from_secs(3) {
                last_auto_restart = Instant::now();
                log::info!(
                    "OAR: Alarm detected (alarm_tripped={})! Triggering Auto Restart...",
                    data.alarm_tripped
                );
                trigger_restart();
            }
        }

        if auto_hacking_enabled
            && !all_macros_disabled
            && data.loading_ended == 1
            && data.end_heist == 0
            && data.pawn_interactable == 1
            && data.pawn_is_keypad
        {
            if last_auto_hack.elapsed() >= Duration::from_millis(1500) {
                last_auto_hack = Instant::now();
                log::info!(
                    "OAR: Keypad interactable detected (target=0x{:X})! Triggering Auto Hacking...",
                    data.pawn_target
                );
                trigger_auto_hack();
            }
        }

        if rodman_flasks_enabled && data.end_heist == 0 {
            if last_flask_check.elapsed() >= Duration::from_millis(150) {
                last_flask_check = Instant::now();
                reader.patch_beaker_flasks(&data.level);
            }
        }
    }
}


#[derive(Debug, Default, Clone)]
struct GameMemoryData {
    loading_ended: i32,
    level: String,
    end_tutorial: i32,
    end_heist: i32,
    /// Read from the game's own replicated heist timer on the truck actor.
    game_elapsed: Option<f32>,
    /// A `RobberTruck_C` actor exists in the persistent level.
    truck_present: bool,
    /// The in-mission HUD widget instance exists.
    hud_present: bool,
    /// The win screen widget instance exists.
    win_present: bool,
    /// The pause menu widget instance exists.
    pause_present: bool,
    /// The main menu widget instance exists.
    menu_present: bool,
    /// The failure / downed screen widget instance exists.
    game_over_present: bool,
    /// Spawned (not `Default__`) `WinUI_C` instances: 0 in a heist, 1 on the win
    /// screen.
    win_ui_count: u32,
    /// Spawned loading/fade/transition widget instances.
    loading_ui_count: u32,
    /// `UWorld+0x5A4` UnpausedTimeSeconds, diagnostic only.
    match_time: f32,
    /// `UWorld+0x5A0` TimeSeconds: frozen in pause and loading, running on the
    /// win screen. The world-running guard of the clock rule.
    world_time: f32,
    match_active: i32,
    alarm_tripped: i32,
    pawn_interactable: i32,
    pawn_target: usize,
    pawn_is_keypad: bool,
}

struct OarMemoryReader {
    process_handle: isize,
    base_address: usize,
    pid: u32,
    /// Earliest time to scan the process list again after a failed attach.
    next_attach_attempt: Instant,
    /// Spawned UI widget instances from the last completed sweep. The 15 ms poll
    /// only re-reads these addresses; a slot that died is dropped.
    widget_cache: Vec<CachedWidget>,
    /// The sweep in progress, if any: one full-array pass, taken a chunk at a time.
    widget_sweep: Option<WidgetSweep>,
    /// Class names decoded so far, keyed by FName id, so one sweep does not
    /// re-decode the name of every class of the array.
    widget_class_names: WidgetClassNames,
    /// When the last sweep started; a new one waits `WIDGET_SWEEP_INTERVAL`.
    widget_sweep_at: Option<Instant>,
    /// When the last chunk of the sweep in progress ran.
    widget_chunk_at: Option<Instant>,
}

impl OarMemoryReader {
    fn new() -> Self {
        Self {
            process_handle: 0,
            base_address: 0,
            pid: 0,
            next_attach_attempt: Instant::now(),
            widget_cache: Vec::new(),
            widget_sweep: None,
            widget_class_names: WidgetClassNames::new(),
            widget_sweep_at: None,
            widget_chunk_at: None,
        }
    }

    fn poll(&mut self) -> Option<GameMemoryData> {
        #[cfg(windows)]
        {
            // Enumerating every process is expensive. When OAR is absent, retry
            // twice a second instead of on every 15 ms poll; once attached the
            // game is only checked with the cheap process-alive query.
            const ATTACH_RETRY: Duration = Duration::from_millis(500);

            if self.process_handle == 0 {
                if Instant::now() < self.next_attach_attempt {
                    return None;
                }
                if !self.attach() {
                    self.next_attach_attempt = Instant::now() + ATTACH_RETRY;
                    return None;
                }
            } else if !self.is_process_alive() {
                self.close();
                if !self.attach() {
                    self.next_attach_attempt = Instant::now() + ATTACH_RETRY;
                    return None;
                }
            }

            self.read_game_data()
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    #[cfg(windows)]
    fn is_process_alive(&self) -> bool {
        if self.process_handle == 0 {
            return false;
        }
        unsafe {
            unsafe extern "system" {
                fn GetExitCodeProcess(hProcess: isize, lpExitCode: *mut u32) -> i32;
            }
            let mut exit_code: u32 = 0;
            if GetExitCodeProcess(self.process_handle, &mut exit_code) != 0 {
                exit_code == 259 // STILL_ACTIVE
            } else {
                false
            }
        }
    }

    #[cfg(windows)]
    fn close(&mut self) {
        if self.process_handle != 0 {
            unsafe {
                unsafe extern "system" {
                    fn CloseHandle(hObject: isize) -> i32;
                }
                CloseHandle(self.process_handle);
            }
            self.process_handle = 0;
            self.base_address = 0;
            self.pid = 0;
        }
    }

    #[cfg(windows)]
    fn attach(&mut self) -> bool {
        let (pid, base) = match find_oar_process_and_base() {
            Some(pair) => pair,
            None => return false,
        };

        const PROCESS_VM_READ: u32 = 0x0010;
        const PROCESS_VM_WRITE: u32 = 0x0020;
        const PROCESS_VM_OPERATION: u32 = 0x0008;
        const PROCESS_QUERY_INFORMATION: u32 = 0x0400;

        unsafe {
            unsafe extern "system" {
                fn OpenProcess(
                    dwDesiredAccess: u32,
                    bInheritHandle: i32,
                    dwProcessId: u32,
                ) -> isize;
            }
            let handle = OpenProcess(
                PROCESS_VM_READ
                    | PROCESS_VM_WRITE
                    | PROCESS_VM_OPERATION
                    | PROCESS_QUERY_INFORMATION,
                0,
                pid,
            );
            if handle == 0 {
                return false;
            }

            self.process_handle = handle;
            self.base_address = base;
            self.pid = pid;
            // Addresses cached from an earlier process mean nothing now.
            self.widget_cache.clear();
            self.widget_sweep = None;
            self.widget_class_names.clear();
            self.widget_sweep_at = None;
            self.widget_chunk_at = None;
            log::info!("Attached to OAR (PID: {}, Base: 0x{:X})", pid, base);
            true
        }
    }

    #[cfg(windows)]
    fn read_game_data(&mut self) -> Option<GameMemoryData> {
        let base = self.base_address;
        let h = self.process_handle;

        // Obtain valid GWorld pointer (checks standard UE4 offsets: 0x04C52570, etc.)
        let gworld = get_gworld_ptr(h, base).unwrap_or(0);

        // Map name via proven GWorld/PersistentLevel chain.
        let level = map_name(h, base, gworld);

        // Standard UE4 World navigation:
        // +0x120: GameState (RobberGameState_C)
        // +0x180: OwningGameInstance (RobberGI_C) -> +0x38: LocalPlayers[0] -> +0x30: PlayerController -> +0x2A0: Pawn
        let gs = if gworld > 0x10000 {
            unsafe { read_memory_raw::<usize>(h, gworld.wrapping_add(0x120)) }.unwrap_or(0)
        } else {
            0
        };

        let mut match_time = 0.0f32;
        let mut match_active = 0i32;

        if gworld > 0x10000 {
            // Core engine timers: +0x5A4 (UnpausedTimeSeconds) and +0x5A0 (TimeSeconds)
            if let Some(t) = unsafe { read_memory_raw::<f32>(h, gworld.wrapping_add(0x5A4)) } {
                if t > 0.0 {
                    match_time = t;
                    match_active = 1;
                }
            }
            if match_active == 0 {
                if let Some(t) = unsafe { read_memory_raw::<f32>(h, gworld.wrapping_add(0x5A0)) } {
                    if t > 0.0 {
                        match_time = t;
                        match_active = 1;
                    }
                }
            }
        }

        if match_active == 0 && gs > 0x10000 {
            if let Some(t) = unsafe { read_memory_raw::<f32>(h, gs.wrapping_add(0x228)) } {
                if t > 0.0 {
                    match_time = t;
                    match_active = 1;
                }
            }
            if match_active == 0 {
                if let Some(t) = unsafe { read_memory_raw::<f32>(h, gs.wrapping_add(0x24C)) } {
                    if t > 0.0 {
                        match_time = t;
                        match_active = 1;
                    }
                }
            }
        }

        // `+0x5A0` TimeSeconds: freezes with the world (pause, level load) and
        // keeps running on the win screen. UnpausedTimeSeconds (`+0x5A4`, read
        // above as `match_time`) rises during a pause and must not guard a
        // finish, so the clock rule takes this value instead.
        let world_time = if gworld > 0x10000 {
            unsafe { read_memory_raw::<f32>(h, gworld.wrapping_add(0x5A0)) }.unwrap_or(0.0)
        } else {
            0.0
        };

        // Alarm tripped flag at GWorld + 0x11A8
        let alarm_tripped = if gworld > 0x10000 {
            unsafe { read_memory_raw::<i32>(h, gworld.wrapping_add(0x11A8)) }.unwrap_or(0)
        } else {
            0
        };

        // Player pawn resolution via GameInstance -> LocalPlayer[0] -> PlayerController -> Pawn (+0x2A0, fallback +0x260)
        let mut pawn = 0usize;
        if gworld > 0x10000 {
            if let Some(gi) = unsafe { read_memory_raw::<usize>(h, gworld.wrapping_add(0x180)) } {
                if gi > 0x10000 {
                    if let Some(lp_arr) =
                        unsafe { read_memory_raw::<usize>(h, gi.wrapping_add(0x38)) }
                    {
                        if lp_arr > 0x10000 {
                            if let Some(lp0) = unsafe { read_memory_raw::<usize>(h, lp_arr) } {
                                if lp0 > 0x10000 {
                                    if let Some(pc) = unsafe {
                                        read_memory_raw::<usize>(h, lp0.wrapping_add(0x30))
                                    } {
                                        if pc > 0x10000 {
                                            pawn = unsafe {
                                                read_memory_raw::<usize>(h, pc.wrapping_add(0x2A0))
                                            }
                                            .filter(|&p| p > 0x10000)
                                            .or_else(|| {
                                                unsafe {
                                                    read_memory_raw::<usize>(
                                                        h,
                                                        pc.wrapping_add(0x260),
                                                    )
                                                }
                                                .filter(|&p| p > 0x10000)
                                            })
                                            .unwrap_or(0);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Dynamic loading screen & in-game detection
        let is_main_menu = level.eq_ignore_ascii_case("mainmenu")
            || level.to_ascii_lowercase().contains("mainmenu")
            || level.is_empty()
            || level == "None";

        // Scan actors array in PersistentLevel (+0x30 -> +0x98) for RobberTruck / WinUI / End Heist trigger
        let mut end_heist = 0i32;
        let mut end_tutorial = 0i32;
        let mut game_elapsed = None;
        let mut truck_present = false;

        if gworld > 0x10000 {
            if let Some(plvl) = unsafe { read_memory_raw::<usize>(h, gworld.wrapping_add(0x30)) } {
                if plvl > 0x10000 {
                    if let Some(actors_data) =
                        unsafe { read_memory_raw::<usize>(h, plvl.wrapping_add(0x98)) }
                    {
                        if let Some(actors_count) =
                            unsafe { read_memory_raw::<i32>(h, plvl.wrapping_add(0xA0)) }
                        {
                            let count = (actors_count.max(0) as usize).min(3000);
                            for idx in 0..count {
                                if let Some(actor) = unsafe {
                                    read_memory_raw::<usize>(h, actors_data.wrapping_add(idx * 8))
                                } {
                                    if actor > 0x10000 {
                                        if let Some(name_id) = unsafe {
                                            read_memory_raw::<u32>(h, actor.wrapping_add(0x18))
                                        } {
                                            if let Some(name) = read_fname_string(h, base, name_id)
                                            {
                                                let name_lower = name.to_ascii_lowercase();

                                                // The truck replicates the heist clock as an FTimespan
                                                // at RobberTruck_C + 0x420. This is the value the game's
                                                // own HUD timer formats.
                                                if name_lower.contains("robbertruck") {
                                                    truck_present = true;
                                                    if game_elapsed.is_none() {
                                                        game_elapsed = unsafe {
                                                            read_memory_raw::<i64>(
                                                                h,
                                                                actor.wrapping_add(0x420),
                                                            )
                                                        }
                                                        .and_then(timespan_ticks_to_seconds);
                                                    }
                                                }

                                                // 1. Direct Win / UI actor check
                                                if name_lower.contains("winui")
                                                    || name_lower.contains("ui_win")
                                                    || name_lower.contains("tutorialwin")
                                                    || name_lower.contains("endscreen")
                                                    || name_lower.contains("victoryscreen")
                                                    || name_lower.contains("heistend")
                                                    || name_lower.contains("victoryui")
                                                {
                                                    end_heist = 1;
                                                    if name_lower.contains("tutorial") {
                                                        end_tutorial = 1;
                                                    }
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Spawned widget instances (GUObjectArray): a full object-array pass at
        // most once per second, re-read from the cache on every other poll.
        let ui_counts = self.read_ui_widget_counts(h, base, gworld > 0x10000);
        let win_ui_count = win_ui_count(&ui_counts);
        let loading_ui_count = loading_ui_count(&ui_counts);
        let win_present = ui_counts.win_present;
        let pause_present = ui_counts.pause_present;
        let menu_present = ui_counts.menu_present;
        let hud_present = ui_counts.hud_present;
        let game_over_present = ui_counts.game_over_present;
        if ui_counts.end_heist != 0 {
            end_heist = 1;
        }
        if ui_counts.end_tutorial != 0 {
            end_tutorial = 1;
        }

        // Playable means: valid world outside the menu with a pawn or game state present,
        // and no loading screen widget active. A destroyed pawn alone (escape into the
        // van, pause menu) must not be read as a live heist.
        let loading_ended = if !is_main_menu
            && gworld > 0x10000
            && (pawn > 0x10000 || gs > 0x10000)
            && loading_ui_count == 0
        {
            1
        } else {
            0
        };

        let (pawn_interactable, pawn_target, pawn_is_keypad) = if pawn != 0 {
            let interactable_raw =
                unsafe { read_memory_raw::<i32>(h, pawn.wrapping_add(0x02C0)) }.unwrap_or(0);
            let interactable = if interactable_raw != 0 { 1 } else { 0 };
            let target =
                unsafe { read_memory_raw::<usize>(h, pawn.wrapping_add(0x0298)) }.unwrap_or(0);
            let is_keypad = if interactable == 1 {
                is_keypad_target(h, base, target) || is_active_keypad_holding(h, base, pawn)
            } else {
                false
            };
            (interactable, target, is_keypad)
        } else {
            (0, 0, false)
        };

        Some(GameMemoryData {
            loading_ended,
            level,
            end_tutorial,
            end_heist,
            game_elapsed,
            truck_present,
            hud_present,
            win_present,
            pause_present,
            menu_present,
            game_over_present,
            win_ui_count,
            loading_ui_count,
            match_time,
            world_time,
            match_active,
            alarm_tripped,
            pawn_interactable,
            pawn_target,
            pawn_is_keypad,
        })
    }

    #[cfg(windows)]
    fn patch_beaker_flasks(&self, level: &str) {
        if self.process_handle == 0 || self.base_address == 0 {
            return;
        }

        let is_rodman = level.is_empty()
            || level.to_lowercase().contains("sciencelab")
            || level.to_lowercase().contains("science")
            || level.to_lowercase().contains("rodman");

        if !is_rodman {
            return;
        }

        let h = self.process_handle;
        let base = self.base_address;

        let gworld: usize = match get_gworld_ptr(h, base) {
            Some(w) if w > 0x10000 => w,
            _ => return,
        };

        let level_ptr: usize =
            match unsafe { read_memory_raw::<usize>(h, gworld.wrapping_add(0x30)) } {
                Some(lvl) if lvl > 0x10000 => lvl,
                _ => return,
            };

        let actors_ptr: usize =
            match unsafe { read_memory_raw::<usize>(h, level_ptr.wrapping_add(0x98)) } {
                Some(ptr) if ptr > 0x10000 => ptr,
                _ => return,
            };

        let actors_cnt: i32 =
            match unsafe { read_memory_raw::<i32>(h, level_ptr.wrapping_add(0xA0)) } {
                Some(cnt) if cnt > 0 => cnt.min(4000),
                _ => return,
            };

        static CACHED_VALUE_OFFSET: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0x260);
        let mut cached_offset = CACHED_VALUE_OFFSET.load(Ordering::Relaxed);

        const TARGET_FLASK_VALUE: i32 = 20_000;

        for i in 0..actors_cnt {
            let actor: usize = match unsafe {
                read_memory_raw::<usize>(h, actors_ptr.wrapping_add(i as usize * 8))
            } {
                Some(a) if a > 0x10000 => a,
                _ => continue,
            };

            if !check_name_is_beaker(h, base, actor) {
                continue;
            }

            if cached_offset == 0 {
                if let Some(off) = find_beaker_value_offset(h, base, actor) {
                    CACHED_VALUE_OFFSET.store(off, Ordering::Relaxed);
                    cached_offset = off;
                    log::info!("OAR: Discovered beaker Value property offset: 0x{:X}", off);
                }
            }

            if cached_offset != 0 {
                let current_val =
                    unsafe { read_memory_raw::<i32>(h, actor.wrapping_add(cached_offset)) }
                        .unwrap_or(0);
                if current_val >= 1000 && current_val != TARGET_FLASK_VALUE {
                    if unsafe {
                        write_memory_raw::<i32>(
                            h,
                            actor.wrapping_add(cached_offset),
                            &TARGET_FLASK_VALUE,
                        )
                    } {
                        log::info!(
                            "OAR: Set beaker at 0x{:X} (offset 0x{:X}) Value: {} -> {}",
                            actor,
                            cached_offset,
                            current_val,
                            TARGET_FLASK_VALUE
                        );
                    }
                }
            }
        }
    }

    #[cfg(not(windows))]
    fn patch_beaker_flasks(&self, _level: &str) {}
}

#[cfg(windows)]
unsafe fn read_memory_raw<T: Copy>(h_process: isize, addr: usize) -> Option<T> {
    if addr == 0 {
        return None;
    }
    unsafe extern "system" {
        fn ReadProcessMemory(
            hProcess: isize,
            lpBaseAddress: usize,
            lpBuffer: *mut u8,
            nSize: usize,
            lpNumberOfBytesRead: *mut usize,
        ) -> i32;
    }

    let mut buffer = std::mem::MaybeUninit::<T>::uninit();
    let mut bytes_read = 0usize;
    let success = unsafe {
        ReadProcessMemory(
            h_process,
            addr,
            buffer.as_mut_ptr() as *mut u8,
            std::mem::size_of::<T>(),
            &mut bytes_read,
        )
    };

    if success != 0 && bytes_read == std::mem::size_of::<T>() {
        Some(unsafe { buffer.assume_init() })
    } else {
        None
    }
}

#[cfg(windows)]
unsafe fn read_memory_bytes(h_process: isize, addr: usize, buf: &mut [u8]) -> bool {
    if addr == 0 || buf.is_empty() {
        return false;
    }
    unsafe extern "system" {
        fn ReadProcessMemory(
            hProcess: isize,
            lpBaseAddress: usize,
            lpBuffer: *mut u8,
            nSize: usize,
            lpNumberOfBytesRead: *mut usize,
        ) -> i32;
    }

    let mut bytes_read = 0usize;
    let success = unsafe {
        ReadProcessMemory(
            h_process,
            addr,
            buf.as_mut_ptr(),
            buf.len(),
            &mut bytes_read,
        )
    };

    success != 0 && bytes_read == buf.len()
}

#[cfg(windows)]
unsafe fn write_memory_raw<T: Copy>(h_process: isize, addr: usize, val: &T) -> bool {
    if addr == 0 {
        return false;
    }
    unsafe extern "system" {
        fn WriteProcessMemory(
            hProcess: isize,
            lpBaseAddress: usize,
            lpBuffer: *const u8,
            nSize: usize,
            lpNumberOfBytesWritten: *mut usize,
        ) -> i32;
    }

    let mut bytes_written = 0usize;
    let success = unsafe {
        WriteProcessMemory(
            h_process,
            addr,
            val as *const T as *const u8,
            std::mem::size_of::<T>(),
            &mut bytes_written,
        )
    };

    success != 0 && bytes_written == std::mem::size_of::<T>()
}

/// Proven GWorld global: base + 0x4C4FE30 (see knowledge/raw/2026-11-27-offline-globals-and-chains.md).
#[cfg(windows)]
const GWORLD_RVA: usize = 0x4C4FE30;

/// Proven FNamePool global: base + 0x4ACC140, Blocks[] at pool+0x10.
#[cfg(windows)]
const FNAME_POOL_RVA: usize = 0x4ACC140;

/// Proven GUObjectArray global: base + 0x4B08480.
#[cfg(windows)]
const GUOBJECT_ARRAY_RVA: usize = 0x4B08480;

#[cfg(windows)]
fn is_real_map_name(name: &str) -> bool {
    let n = name.trim();
    !n.is_empty() && n != "None" && n != "PersistentLevel"
}

#[cfg(windows)]
fn normalize_map_name(mut lvl_str: String) -> String {
    if let Some(pos) = lvl_str.rfind('/') {
        lvl_str = lvl_str[pos + 1..].to_string();
    }
    lvl_str
}

/// Resolve the current world map name. Returns "TRANSITIONAL" when no real map is readable.
#[cfg(windows)]
fn map_name(h: isize, base: usize, gworld: usize) -> String {
    if gworld <= 0x10000 {
        return "TRANSITIONAL".to_string();
    }

    let mut lvl_str = String::new();
    let level_ptr =
        unsafe { read_memory_raw::<usize>(h, gworld.wrapping_add(0x30)) }.unwrap_or(0);
    if level_ptr > 0x10000 {
        let level_name_id =
            unsafe { read_memory_raw::<u32>(h, level_ptr.wrapping_add(0x18)) }.unwrap_or(0);
        if level_name_id > 0 {
            if let Some(n) = read_fname_string(h, base, level_name_id) {
                lvl_str = n;
            }
        }

        if !is_real_map_name(&lvl_str) {
            if let Some(outer) =
                unsafe { read_memory_raw::<usize>(h, level_ptr.wrapping_add(0x20)) }
            {
                if outer > 0x10000 {
                    let oid =
                        unsafe { read_memory_raw::<u32>(h, outer.wrapping_add(0x18)) }.unwrap_or(0);
                    if oid > 0 {
                        if let Some(oname) = read_fname_string(h, base, oid) {
                            if is_real_map_name(&oname) {
                                lvl_str = oname;
                            }
                        }
                    }
                }
            }
        }
    }

    if !is_real_map_name(&lvl_str) {
        lvl_str = unsafe { read_memory_raw::<u32>(h, gworld.wrapping_add(0x18)) }
            .and_then(|id| read_fname_string(h, base, id))
            .unwrap_or_default();
    }

    let name = normalize_map_name(lvl_str);
    if is_real_map_name(&name) {
        name
    } else {
        "TRANSITIONAL".to_string()
    }
}

#[cfg(windows)]
#[derive(Debug, Default, Clone, Copy)]
struct UiWidgetCounts {
    win_ui_count: u32,
    loading_ui_count: u32,
    win_present: bool,
    pause_present: bool,
    menu_present: bool,
    hud_present: bool,
    game_over_present: bool,
    end_heist: i32,
    end_tutorial: i32,
}

/// A spawned UI widget instance found by the last full object-array pass.
#[cfg(windows)]
#[derive(Debug, Clone, Copy)]
struct CachedWidget {
    /// Absolute address of the UObject in the game process.
    addr: usize,
    /// Absolute address of the object-array item that holds `addr`, re-read on
    /// every poll: a destroyed object is unregistered there before its memory is
    /// reused, so this drops a dead widget instead of counting it.
    item_addr: usize,
    /// FName id of its class, re-checked on every poll as a second guard.
    class_id: u32,
    kind: WidgetKind,
    /// The class name contains "tutorial" (the tutorial win screen).
    tutorial: bool,
}

#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WidgetKind {
    Win,
    Loading,
    Pause,
    Menu,
    Hud,
    GameOver,
}

/// Maps a spawned object's class name to its widget family. Proven class names
/// in this build are `WinUI_C`, `LoadingUI_C`, `PauseMenu_C`, `MainMenuUI_C`,
/// `HUDUI_C`, `GameOverUI_C`; no class name contains `WBP_` (five dumps, ~53k
/// objects, knowledge/raw/2026-11-28-pause-dumps-widget-count-and-win-text.md).
#[cfg(windows)]
fn classify_widget_class(name: &str) -> Option<(WidgetKind, bool)> {
    let lower = name.to_ascii_lowercase();
    if lower.contains("safetydoor") || lower.contains("doorunlock") {
        return None;
    }
    if lower.contains("winui")
        || lower.contains("win_ui")
        || lower.contains("winmenu")
        || lower.contains("success")
    {
        return Some((WidgetKind::Win, lower.contains("tutorial")));
    }
    // "loading" and not the bare "load": a class such as a loadout screen must
    // not turn the loading count on and switch the auto features off mid-heist.
    if lower.contains("loading")
        || lower.contains("fade")
        || lower.contains("transition")
        || lower.starts_with("ls_")
    {
        return Some((WidgetKind::Loading, false));
    }
    if lower.contains("gameover") || lower.contains("fail") || lower.contains("downed") {
        return Some((WidgetKind::GameOver, false));
    }
    if lower.contains("pause") {
        return Some((WidgetKind::Pause, false));
    }
    if lower.contains("menu") && !lower.contains("game") {
        return Some((WidgetKind::Menu, false));
    }
    if (lower.contains("hud") || lower.contains("in_game")) && !lower.contains("menu") {
        return Some((WidgetKind::Hud, false));
    }
    None
}

/// `Default__X_C` is the class default object of `X_C`, not a spawned instance:
/// the win dumps hold one spawned `WinUI_C` next to one `Default__WinUI_C`.
#[cfg(windows)]
fn is_class_default_object(h: isize, base: usize, obj: usize) -> bool {
    unsafe { read_memory_raw::<u32>(h, obj.wrapping_add(0x18)) }
        .and_then(|id| read_fname_string(h, base, id))
        .is_some_and(|name| name.starts_with("Default__"))
}


/// Size of one memory page, the unit of the class-pointer reads of a pass.
#[cfg(windows)]
const WIDGET_PAGE_SIZE: usize = 4096;

/// Objects per bulk read of the object-array item structs (24 bytes each).
#[cfg(windows)]
const WIDGET_SCAN_BLOCK_ITEMS: usize = 8192;

/// Class pointer -> (FName id, family, tutorial) for a class already seen in
/// this sweep, or `None` for a class that is not a widget.
#[cfg(windows)]
type WidgetClassCache = std::collections::HashMap<usize, Option<(u32, WidgetKind, bool)>>;

/// FName id -> (family, tutorial) for every class name ever decoded. Keyed by
/// the name id that the class object itself holds, so it can never go stale, not
/// even when the engine reuses a class pointer for another class: the decode of a
/// name is what costs, and each name is decoded once per attached process.
#[cfg(windows)]
type WidgetClassNames = std::collections::HashMap<u32, Option<(WidgetKind, bool)>>;

/// Considers one object-array slot: an object of a widget class that is a
/// spawned instance is pushed to `found`. `cls` is the object's class pointer,
/// already read by the caller.
#[cfg(windows)]
fn consider_widget_object(
    h: isize,
    base: usize,
    obj: usize,
    item_addr: usize,
    cls: usize,
    class_cache: &mut WidgetClassCache,
    names: &mut WidgetClassNames,
    found: &mut Vec<CachedWidget>,
) {
    // A spawned instance has a class pointer that is not itself; the class
    // object and a null slot do not pass this test.
    if cls <= 0x10000 || cls == obj {
        return;
    }
    let class = *class_cache.entry(cls).or_insert_with(|| {
        let class_id = unsafe { read_memory_raw::<u32>(h, cls.wrapping_add(0x18)) }?;
        if class_id == 0 {
            return None;
        }
        // The name id is the class name, so this lookup is exact even if the
        // engine freed the class and reused its pointer for another one.
        let family = match names.get(&class_id) {
            Some(&family) => family,
            None => {
                let family = read_fname_string(h, base, class_id)
                    .and_then(|name| classify_widget_class(&name));
                names.insert(class_id, family);
                family
            }
        };
        family.map(|(kind, tutorial)| (class_id, kind, tutorial))
    });
    let Some((class_id, kind, tutorial)) = class else {
        return;
    };
    if is_class_default_object(h, base, obj) {
        return;
    }
    found.push(CachedWidget {
        addr: obj,
        item_addr,
        class_id,
        kind,
        tutorial,
    });
}

/// One sweep of the whole GUObjectArray: every registered object with the
/// address of the array item that holds it. The spawned instances sit anywhere
/// from tail offset 26 to 3778 in the 2026-11-28 dumps, so no tail window sees
/// them all. The item structs of a chunk are contiguous, so the walk costs one
/// read per block of `WIDGET_SCAN_BLOCK_ITEMS` items, not one per object.
#[cfg(windows)]
fn collect_object_slots(h: isize, base: usize) -> Vec<(usize, usize)> {
    let mut slots: Vec<(usize, usize)> = Vec::new();
    let Some(chunks_table) =
        (unsafe { read_memory_raw::<usize>(h, base.wrapping_add(GUOBJECT_ARRAY_RVA + 0x10)) })
    else {
        return slots;
    };
    if chunks_table <= 0x10000 {
        return slots;
    }
    let Some(num_elements) =
        (unsafe { read_memory_raw::<i32>(h, base.wrapping_add(GUOBJECT_ARRAY_RVA + 0x24)) })
    else {
        return slots;
    };
    let total = (num_elements as usize).min(WIDGET_SCAN_MAX_OBJECTS);
    let mut buf = vec![0u8; WIDGET_SCAN_BLOCK_ITEMS * 24];
    let mut curr_chunk_idx = usize::MAX;
    let mut curr_chunk_ptr = 0usize;
    let mut i = 0usize;
    while i < total {
        let chunk_idx = i / 65536;
        if chunk_idx != curr_chunk_idx {
            curr_chunk_ptr =
                unsafe { read_memory_raw::<usize>(h, chunks_table.wrapping_add(chunk_idx * 8)) }
                    .unwrap_or(0);
            curr_chunk_idx = chunk_idx;
        }
        let end = ((chunk_idx + 1) * 65536).min(total);
        if curr_chunk_ptr <= 0x10000 {
            i = end;
            continue;
        }
        let in_chunk_idx = i % 65536;
        let count = (end - i).min(WIDGET_SCAN_BLOCK_ITEMS);
        let addr = curr_chunk_ptr.wrapping_add(in_chunk_idx * 24);
        let block = &mut buf[..count * 24];
        let bulk = unsafe { read_memory_bytes(h, addr, block) };
        for k in 0..count {
            let obj = if bulk {
                let slot = &block[k * 24..k * 24 + 8];
                u64::from_le_bytes(slot.try_into().unwrap_or([0; 8])) as usize
            } else {
                // An uncommitted page inside the block: read this slot alone.
                unsafe { read_memory_raw::<usize>(h, addr.wrapping_add(k * 24)) }.unwrap_or(0)
            };
            if obj > 0x10000 {
                slots.push((obj, addr.wrapping_add(k * 24)));
            }
        }
        i += count;
    }
    // Sorting by object address also orders the pages of the class pointers, so
    // one page read serves every object that lives on it.
    slots.sort_unstable_by_key(|&(obj, _)| obj);
    slots
}

/// One sweep in progress. `slots` is the full object list taken when the sweep
/// started, `next` the first slot of the chunk still to scan.
#[cfg(windows)]
struct WidgetSweep {
    slots: Vec<(usize, usize)>,
    next: usize,
    /// Slots per chunk, so the sweep finishes after `WIDGET_SWEEP_CHUNKS` chunks.
    chunk: usize,
    found: Vec<CachedWidget>,
    class_cache: WidgetClassCache,
}

/// Scans one chunk of the sweep: for every slot in it, reads the class pointer
/// (one page read per page of object memory, not one read per object) and keeps
/// the spawned widget instances.
#[cfg(windows)]
fn scan_slot_chunk(h: isize, base: usize, sweep: &mut WidgetSweep, names: &mut WidgetClassNames) {
    let end = (sweep.next + sweep.chunk).min(sweep.slots.len());
    let mut page = vec![0u8; WIDGET_PAGE_SIZE];
    let mut i = sweep.next;
    while i < end {
        let page_base = sweep.slots[i].0.wrapping_add(0x10) / WIDGET_PAGE_SIZE * WIDGET_PAGE_SIZE;
        let mut j = i + 1;
        while j < end
            && sweep.slots[j].0.wrapping_add(0x10) / WIDGET_PAGE_SIZE * WIDGET_PAGE_SIZE
                == page_base
        {
            j += 1;
        }
        let readable = unsafe { read_memory_bytes(h, page_base, &mut page) };
        for k in i..j {
            let (obj, item_addr) = sweep.slots[k];
            let off = obj.wrapping_add(0x10) - page_base;
            let cls = if readable && off + 8 <= WIDGET_PAGE_SIZE {
                u64::from_le_bytes(page[off..off + 8].try_into().unwrap_or([0; 8])) as usize
            } else {
                // The pointer crosses the page break, or the page is uncommitted.
                unsafe { read_memory_raw::<usize>(h, obj.wrapping_add(0x10)) }.unwrap_or(0)
            };
            consider_widget_object(
                h,
                base,
                obj,
                item_addr,
                cls,
                &mut sweep.class_cache,
                names,
                &mut sweep.found,
            );
        }
        i = j;
    }
    sweep.next = end;
}

/// True while the object array still registers the cached instance and its class
/// is unchanged. Two reads per cached instance per poll; a destroyed widget
/// fails the first and is dropped from the cache.
#[cfg(windows)]
fn cached_widget_alive(h: isize, widget: &CachedWidget) -> bool {
    if (unsafe { read_memory_raw::<usize>(h, widget.item_addr) }) != Some(widget.addr) {
        return false;
    }
    let Some(cls) = (unsafe { read_memory_raw::<usize>(h, widget.addr.wrapping_add(0x10)) }) else {
        return false;
    };
    if cls <= 0x10000 || cls == widget.addr {
        return false;
    }
    (unsafe { read_memory_raw::<u32>(h, cls.wrapping_add(0x18)) }) == Some(widget.class_id)
}

#[cfg(windows)]
impl OarMemoryReader {
    /// Advances the widget sweep by at most one chunk and counts the cached
    /// instances. A sweep starts at most every `WIDGET_SWEEP_INTERVAL`, and each
    /// of its `WIDGET_SWEEP_CHUNKS` chunks runs on its own poll, so no single poll
    /// pays for the whole pass.
    fn read_ui_widget_counts(&mut self, h: isize, base: usize, world_ok: bool) -> UiWidgetCounts {
        let mut out = UiWidgetCounts::default();
        if !world_ok {
            self.widget_cache.clear();
            self.widget_sweep = None;
            self.widget_sweep_at = None;
            self.widget_chunk_at = None;
            return out;
        }
        self.advance_widget_sweep(h, base);
        self.widget_cache
            .retain(|widget| cached_widget_alive(h, widget));
        for widget in &self.widget_cache {
            match widget.kind {
                WidgetKind::Win => {
                    out.win_ui_count = out.win_ui_count.saturating_add(1);
                    out.win_present = true;
                    out.end_heist = 1;
                    if widget.tutorial {
                        out.end_tutorial = 1;
                    }
                }
                WidgetKind::Loading => {
                    out.loading_ui_count = out.loading_ui_count.saturating_add(1);
                }
                WidgetKind::GameOver => out.game_over_present = true,
                WidgetKind::Pause => out.pause_present = true,
                WidgetKind::Menu => out.menu_present = true,
                WidgetKind::Hud => out.hud_present = true,
            }
        }
        out
    }

    /// Starts a sweep when one is due, otherwise scans the next chunk of the
    /// sweep in progress. The cache is replaced only when a sweep completes, so a
    /// poll never sees half a pass.
    fn advance_widget_sweep(&mut self, h: isize, base: usize) {
        let now = Instant::now();
        if self.widget_sweep.is_none() {
            let due = self.widget_sweep_at.map_or(true, |at| {
                now.duration_since(at) >= WIDGET_SWEEP_INTERVAL
            });
            if !due {
                return;
            }
            let slots = collect_object_slots(h, base);
            if slots.is_empty() {
                self.widget_sweep_at = Some(now);
                return;
            }
            let chunk = slots.len().div_ceil(WIDGET_SWEEP_CHUNKS);
            self.widget_sweep = Some(WidgetSweep {
                slots,
                next: 0,
                chunk,
                found: Vec::new(),
                class_cache: WidgetClassCache::new(),
            });
            self.widget_sweep_at = Some(now);
            self.widget_chunk_at = None;
        }

        let chunk_at = WIDGET_SWEEP_INTERVAL / WIDGET_SWEEP_CHUNKS as u32;
        let chunk_due = self
            .widget_chunk_at
            .map_or(true, |at| now.duration_since(at) >= chunk_at);
        if !chunk_due {
            return;
        }
        self.widget_chunk_at = Some(now);
        {
            let Self {
                widget_sweep,
                widget_class_names,
                ..
            } = self;
            let Some(sweep) = widget_sweep.as_mut() else {
                return;
            };
            scan_slot_chunk(h, base, sweep, widget_class_names);
        }
        let complete = self
            .widget_sweep
            .as_ref()
            .is_some_and(|sweep| sweep.next >= sweep.slots.len());
        if complete {
            if let Some(done) = self.widget_sweep.take() {
                self.widget_cache = done.found;
            }
        }
    }
}

/// Count spawned win/end-screen UI widget instances from an already-scanned GUObjectArray tail.
#[cfg(windows)]
fn win_ui_count(counts: &UiWidgetCounts) -> u32 {
    counts.win_ui_count
}

/// Count spawned loading/fade/transition UI widget instances from an already-scanned GUObjectArray tail.
#[cfg(windows)]
fn loading_ui_count(counts: &UiWidgetCounts) -> u32 {
    counts.loading_ui_count
}

#[cfg(windows)]
fn get_gworld_ptr(h: isize, base: usize) -> Option<usize> {
    // Proven candidate first; keep a small fallback probe for robustness.
    for &off in &[GWORLD_RVA, 0x04C4EC30, 0x04C2FD00, 0x04C1FAF0] {
        if let Some(w) = unsafe { read_memory_raw::<usize>(h, base.wrapping_add(off)) } {
            if w > 0x10000 {
                let lvl = unsafe { read_memory_raw::<usize>(h, w.wrapping_add(0x30)) }.unwrap_or(0);
                let gs = unsafe { read_memory_raw::<usize>(h, w.wrapping_add(0x120)) }.unwrap_or(0);
                if lvl > 0x10000 && gs > 0x10000 {
                    return Some(w);
                }
            }
        }
    }
    for &off in &[GWORLD_RVA, 0x04C4EC30, 0x04C2FD00, 0x04C1FAF0] {
        if let Some(w) = unsafe { read_memory_raw::<usize>(h, base.wrapping_add(off)) } {
            if w > 0x10000 {
                return Some(w);
            }
        }
    }
    None
}

#[cfg(windows)]
fn read_fname_string(h: isize, base: usize, comparison_index: u32) -> Option<String> {
    if comparison_index == 0 {
        return None;
    }

    // Proven packing: id = (block << 16) | (byteOffset >> 1)
    // (knowledge/raw/2026-11-27-offline-globals-and-chains.md)
    let block_index = (comparison_index >> 16) as usize;
    let offset = ((comparison_index & 0xFFFF) * 2) as usize;
    if block_index >= 8192 {
        return None;
    }

    // FNamePool at base + 0x4ACC140, Blocks[] at pool+0x10.
    let pool = base.wrapping_add(FNAME_POOL_RVA);
    let block_ptr = unsafe {
        read_memory_raw::<usize>(h, pool.wrapping_add(0x10).wrapping_add(block_index * 8))
            .filter(|&p| p > 0x10000)
            .or_else(|| {
                // Legacy fallback
                read_memory_raw::<usize>(
                    h,
                    base.wrapping_add(0x04ACE890).wrapping_add(block_index * 8),
                )
                .filter(|&p| p > 0x10000)
            })
    }?;
    if block_ptr == 0 {
        return None;
    }

    let entry_addr = block_ptr.wrapping_add(offset);
    let header = unsafe { read_memory_raw::<u16>(h, entry_addr) }?;
    let is_wide = (header & 1) != 0;
    let len = ((header >> 6) as usize).min(128);

    if len == 0 {
        return None;
    }

    if !is_wide {
        let mut buf = vec![0u8; len];
        if unsafe { read_memory_bytes(h, entry_addr.wrapping_add(2), &mut buf) } {
            return Some(String::from_utf8_lossy(&buf).to_string());
        }
    } else {
        let mut buf = vec![0u8; len * 2];
        if unsafe { read_memory_bytes(h, entry_addr.wrapping_add(2), &mut buf) } {
            let u16_chars: Vec<u16> = buf
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            return Some(String::from_utf16_lossy(&u16_chars));
        }
    }

    None
}

#[cfg(windows)]
fn check_name_is_keypad(h: isize, base: usize, obj: usize) -> bool {
    if obj <= 0x10000 {
        return false;
    }

    let is_match = |name: &str| -> bool {
        let lower = name.to_ascii_lowercase();
        lower.contains("keypad")
            || lower.contains("hack")
            || lower.contains("guardphone")
            || lower.contains("guardscan")
            || lower.contains("powerbox")
            || lower.contains("phone")
            || lower.contains("card")
    };

    // check FName of the instance itself
    if let Some(name_id) = unsafe { read_memory_raw::<u32>(h, obj.wrapping_add(0x18)) } {
        if let Some(name) = read_fname_string(h, base, name_id) {
            if is_match(&name) {
                return true;
            }
        }
    }

    // if instance name is generic, inspect UClass (+0x10 -> +0x18)
    if let Some(uclass) = unsafe { read_memory_raw::<usize>(h, obj.wrapping_add(0x10)) } {
        if uclass > 0x10000 {
            if let Some(class_name_id) =
                unsafe { read_memory_raw::<u32>(h, uclass.wrapping_add(0x18)) }
            {
                if let Some(name) = read_fname_string(h, base, class_name_id) {
                    if is_match(&name) {
                        return true;
                    }
                }
            }
        }
    }

    false
}

#[cfg(windows)]
fn check_name_is_beaker(h: isize, base: usize, obj: usize) -> bool {
    if obj <= 0x10000 {
        return false;
    }

    let mut is_prop = false;
    if let Some(name_id) = unsafe { read_memory_raw::<u32>(h, obj.wrapping_add(0x18)) } {
        if let Some(name) = read_fname_string(h, base, name_id) {
            let lower = name.to_ascii_lowercase();
            if lower.contains("sm_prop") {
                is_prop = true;
            } else if lower.contains("beaker") {
                return true;
            }
        }
    }

    if !is_prop {
        if let Some(uclass) = unsafe { read_memory_raw::<usize>(h, obj.wrapping_add(0x10)) } {
            if uclass > 0x10000 {
                if let Some(class_name_id) =
                    unsafe { read_memory_raw::<u32>(h, uclass.wrapping_add(0x18)) }
                {
                    if let Some(name) = read_fname_string(h, base, class_name_id) {
                        let lower = name.to_ascii_lowercase();
                        if !lower.contains("staticmesh") && lower.contains("beaker") {
                            return true;
                        }
                    }
                }
            }
        }
    }

    false
}

#[cfg(windows)]
fn find_property_offset_by_name(
    h: isize,
    base: usize,
    mut uclass: usize,
    prop_name: &str,
) -> Option<usize> {
    for _ in 0..8 {
        if uclass <= 0x10000 {
            break;
        }

        for &head_off in &[0x50, 0x48] {
            let mut prop =
                match unsafe { read_memory_raw::<usize>(h, uclass.wrapping_add(head_off)) } {
                    Some(p) if p > 0x10000 => p,
                    _ => continue,
                };

            for _ in 0..50 {
                if let Some(name_id) = unsafe { read_memory_raw::<u32>(h, prop.wrapping_add(0x28)) }
                {
                    if let Some(name) = read_fname_string(h, base, name_id) {
                        if name.eq_ignore_ascii_case(prop_name) {
                            for &off_internal in &[0x4C, 0x44] {
                                if let Some(poff) = unsafe {
                                    read_memory_raw::<i32>(h, prop.wrapping_add(off_internal))
                                } {
                                    if (0x100..0x1000).contains(&poff) {
                                        return Some(poff as usize);
                                    }
                                }
                            }
                        }
                    }
                }

                prop = match unsafe { read_memory_raw::<usize>(h, prop.wrapping_add(0x20)) } {
                    Some(next) if next > 0x10000 => next,
                    _ => break,
                };
            }
        }

        uclass = match unsafe { read_memory_raw::<usize>(h, uclass.wrapping_add(0x40)) } {
            Some(super_cls) if super_cls > 0x10000 && super_cls != uclass => super_cls,
            _ => break,
        };
    }

    None
}

#[cfg(windows)]
fn find_beaker_value_offset(h: isize, base: usize, actor: usize) -> Option<usize> {
    if actor <= 0x10000 {
        return None;
    }

    if let Some(uclass) = unsafe { read_memory_raw::<usize>(h, actor.wrapping_add(0x10)) } {
        if uclass > 0x10000 {
            if let Some(off) = find_property_offset_by_name(h, base, uclass, "Value") {
                return Some(off);
            }
        }
    }

    const CANDIDATES: &[usize] = &[0x260, 0x258, 0x254, 0x25C, 0x264, 0x268, 0x250, 0x270];
    for &off in CANDIDATES {
        if let Some(val) = unsafe { read_memory_raw::<i32>(h, actor.wrapping_add(off)) } {
            if val == 20_000 || (val >= 1000 && val <= 100_000 && val != 0x4120_0000) {
                return Some(off);
            }
        }
    }

    None
}

#[cfg(windows)]
fn is_keypad_target(h: isize, base: usize, target: usize) -> bool {
    if target <= 0x10000 {
        return false;
    }

    if check_name_is_keypad(h, base, target) {
        return true;
    }

    // Check OwnerPrivate (offset 0xE0 in UE 4.27 UActorComponent)
    if let Some(owner) = unsafe { read_memory_raw::<usize>(h, target.wrapping_add(0x0E0)) } {
        if owner > 0x10000 && check_name_is_keypad(h, base, owner) {
            return true;
        }
    }

    let mut curr = target;
    for _ in 0..4 {
        if check_name_is_keypad(h, base, curr) {
            return true;
        }
        match unsafe { read_memory_raw::<usize>(h, curr.wrapping_add(0x20)) } {
            Some(outer) if outer > 0x10000 && outer != curr => curr = outer,
            _ => break,
        }
    }

    false
}

#[cfg(windows)]
fn is_active_keypad_holding(h: isize, base: usize, pawn: usize) -> bool {
    if pawn <= 0x10000 {
        return false;
    }

    let gworld: usize = match get_gworld_ptr(h, base) {
        Some(w) if w > 0x10000 => w,
        _ => return false,
    };

    let level: usize = match unsafe { read_memory_raw::<usize>(h, gworld.wrapping_add(0x30)) } {
        Some(lvl) if lvl > 0x10000 => lvl,
        _ => return false,
    };

    let actors_ptr: usize = match unsafe { read_memory_raw::<usize>(h, level.wrapping_add(0x98)) } {
        Some(ptr) if ptr > 0x10000 => ptr,
        _ => return false,
    };

    let actors_cnt: i32 = match unsafe { read_memory_raw::<i32>(h, level.wrapping_add(0xA0)) } {
        Some(cnt) if cnt > 0 => cnt.min(3000),
        _ => return false,
    };

    for i in 0..actors_cnt {
        let actor: usize =
            match unsafe { read_memory_raw::<usize>(h, actors_ptr.wrapping_add(i as usize * 8)) } {
                Some(a) if a > 0x10000 => a,
                _ => continue,
            };

        if check_name_is_keypad(h, base, actor) {
            // active keypad/hackpoint stores player pawn in HoldingInteractComponent
            if let Some(holding) = unsafe { read_memory_raw::<usize>(h, actor.wrapping_add(0x258)) }
            {
                if holding > 0x10000 {
                    if let Some(p_in_h) =
                        unsafe { read_memory_raw::<usize>(h, holding.wrapping_add(0xD8)) }
                    {
                        if p_in_h == pawn {
                            return true;
                        }
                    }
                }
            }
        }
    }

    false
}

#[allow(dead_code)]
#[cfg(windows)]
fn resolve_pointer_chain_and_read<T: Copy>(
    h_process: isize,
    base_module: usize,
    base_offset: usize,
    intermediate_offsets: &[usize],
    final_offset: usize,
) -> Option<T> {
    unsafe {
        let first_ptr_addr = base_module.wrapping_add(base_offset);
        let mut current_ptr: usize = read_memory_raw::<usize>(h_process, first_ptr_addr)?;

        for &offset in intermediate_offsets {
            if current_ptr == 0 {
                return None;
            }
            let next_addr = current_ptr.wrapping_add(offset);
            current_ptr = read_memory_raw::<usize>(h_process, next_addr)?;
        }

        if current_ptr == 0 {
            return None;
        }

        let final_addr = current_ptr.wrapping_add(final_offset);
        read_memory_raw::<T>(h_process, final_addr)
    }
}

#[cfg(windows)]
fn find_oar_process_and_base() -> Option<(u32, usize)> {
    const TH32CS_SNAPPROCESS: u32 = 0x00000002;
    const TH32CS_SNAPMODULE: u32 = 0x00000008;
    const TH32CS_SNAPMODULE32: u32 = 0x00000010;

    #[repr(C)]
    #[allow(non_snake_case)]
    struct PROCESSENTRY32W {
        dwSize: u32,
        cntUsage: u32,
        th32ProcessID: u32,
        th32DefaultHeapID: usize,
        th32ModuleID: u32,
        cntThreads: u32,
        th32ParentProcessID: u32,
        pcPriClassBase: i32,
        dwFlags: u32,
        szExeFile: [u16; 260],
    }

    #[repr(C)]
    #[allow(non_snake_case)]
    struct MODULEENTRY32W {
        dwSize: u32,
        th32ModuleID: u32,
        th32ProcessID: u32,
        GlblcntUsage: u32,
        ProccntUsage: u32,
        modBaseAddr: *mut u8,
        modBaseSize: u32,
        hModule: isize,
        szModule: [u16; 256],
        szExePath: [u16; 260],
    }

    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(dwFlags: u32, th32ProcessID: u32) -> isize;
        fn Process32FirstW(hSnapshot: isize, lppe: *mut PROCESSENTRY32W) -> i32;
        fn Process32NextW(hSnapshot: isize, lppe: *mut PROCESSENTRY32W) -> i32;
        fn Module32FirstW(hSnapshot: isize, lpme: *mut MODULEENTRY32W) -> i32;
        fn CloseHandle(hObject: isize) -> i32;
    }

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == -1 || snap == 0 {
            return None;
        }

        let mut pe = std::mem::zeroed::<PROCESSENTRY32W>();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        let mut target_pid = None;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let name = String::from_utf16_lossy(&pe.szExeFile);
                let clean = name.trim_matches('\0');
                if clean.eq_ignore_ascii_case("OAR-Win64-Shipping.exe") {
                    target_pid = Some(pe.th32ProcessID);
                    break;
                }
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);

        let pid = target_pid?;

        let mod_snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
        if mod_snap == -1 || mod_snap == 0 {
            return None;
        }

        let mut me = std::mem::zeroed::<MODULEENTRY32W>();
        me.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;

        let mut base_addr = None;
        if Module32FirstW(mod_snap, &mut me) != 0 {
            base_addr = Some(me.modBaseAddr as usize);
        }
        CloseHandle(mod_snap);

        base_addr.map(|base| (pid, base))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_truck_timespan_ticks() {
        assert_eq!(timespan_ticks_to_seconds(0), Some(0.0));
        let seconds = timespan_ticks_to_seconds(1_500_000_000).expect("valid timespan");
        assert!((seconds - 150.0).abs() < 0.001);

        assert_eq!(timespan_ticks_to_seconds(-1), None);
        assert_eq!(timespan_ticks_to_seconds(i64::MAX), None);
    }

    #[test]
    fn formats_duration_correctly() {
        assert_eq!(format_time(Duration::from_millis(0)), "00:00.000");
        assert_eq!(format_time(Duration::from_millis(1500)), "00:01.500");
        assert_eq!(format_time(Duration::from_millis(65432)), "01:05.432");
        assert_eq!(format_time(Duration::from_millis(3600000)), "60:00.000");
    }

    #[test]
    fn snapshot_evaluates_target() {
        let snapshot = get_snapshot(60.0, true, true);
        assert_eq!(snapshot.target_time, 60.0);
    }


    /// A state that never plays a sound while a test drives it.
    fn state() -> InternalTimerState {
        let mut state = InternalTimerState::new();
        state.sound_enabled = false;
        state
    }

    fn obs(level: &str, win_ui_count: u32) -> Observation {
        Observation {
            connected: true,
            level: level.to_string(),
            win_ui_count,
            loading_ui_count: 0,
            game_clock: None,
            match_time: 0.0,
            world_time: 0.0,
        }
    }

    /// The same observation with the game's own heist clock and the world clock
    /// (`UWorld+0x5A0`, the clock-rule guard). In a live run the unpaused clock
    /// rises with the world clock, so both get the same value.
    fn obs_clock(
        level: &str,
        win_ui_count: u32,
        game_clock: Option<f32>,
        world_time: f32,
    ) -> Observation {
        Observation {
            game_clock,
            match_time: world_time,
            world_time,
            ..obs(level, win_ui_count)
        }
    }

    fn tick(timer: &mut InternalTimerState, observation: &Observation) -> TimerEvent {
        step_timer(timer, observation, true)
    }

    /// MainMenu -> TRANSITIONAL -> heist map: the only automatic start sequence.
    fn enter_heist(timer: &mut InternalTimerState, map: &str) {
        assert_eq!(tick(timer, &obs("MainMenu", 0)), TimerEvent::None);
        assert_eq!(timer.phase, TimerPhase::WaitingForGame);
        assert_eq!(tick(timer, &obs("TRANSITIONAL", 0)), TimerEvent::None);
        assert_eq!(timer.phase, TimerPhase::WaitingForStart);
        assert_eq!(tick(timer, &obs(map, 0)), TimerEvent::Started);
        assert_eq!(timer.phase, TimerPhase::Running);
    }

    #[test]
    fn run_starts_on_the_menu_transition_heist_sequence() {
        let mut timer = state();
        assert_eq!(timer.phase, TimerPhase::WaitingForGame);

        enter_heist(&mut timer, "Small_Bank");

        assert_eq!(timer.phase, TimerPhase::Running);
        assert_eq!(timer.level_name, "Small_Bank");
        assert_eq!(timer.elapsed, Duration::ZERO);
        assert!(timer.start_time.is_some());
    }

    #[test]
    fn a_heist_map_without_the_menu_sequence_never_starts() {
        let mut timer = state();
        // The tool was attached while the game was already inside a heist.
        assert_eq!(tick(&mut timer, &obs("Small_Bank", 0)), TimerEvent::None);
        assert_eq!(timer.phase, TimerPhase::WaitingForStart);
        assert_eq!(timer.elapsed, Duration::ZERO);
    }

    #[test]
    fn auto_disabled_never_starts_a_run() {
        let mut timer = state();
        assert_eq!(
            step_timer(&mut timer, &obs("MainMenu", 0), false),
            TimerEvent::None
        );
        assert_eq!(
            step_timer(&mut timer, &obs("TRANSITIONAL", 0), false),
            TimerEvent::None
        );
        assert_eq!(
            step_timer(&mut timer, &obs("Small_Bank", 0), false),
            TimerEvent::None
        );
        assert_eq!(timer.phase, TimerPhase::WaitingForStart);
    }

    #[test]
    fn the_loading_count_never_decides_anything() {
        let mut timer = state();
        enter_heist(&mut timer, "Small_Bank");
        timer.start_time = Some(Instant::now() - Duration::from_secs(5));

        let mut loading = obs("Small_Bank", 0);
        loading.loading_ui_count = 7;
        assert_eq!(tick(&mut timer, &loading), TimerEvent::None);
        assert_eq!(timer.phase, TimerPhase::Running);

        loading.loading_ui_count = 0;
        assert_eq!(tick(&mut timer, &loading), TimerEvent::None);
        assert_eq!(timer.phase, TimerPhase::Running);
    }

    #[test]
    fn restart_through_transitional_resets_the_run() {
        let mut timer = state();
        enter_heist(&mut timer, "Small_Bank");
        timer.start_time = Some(Instant::now() - Duration::from_secs(42));

        // TRANSITIONAL on its own changes nothing.
        assert_eq!(tick(&mut timer, &obs("TRANSITIONAL", 0)), TimerEvent::None);
        assert_eq!(timer.phase, TimerPhase::Running);

        // Back into the heist map: the run restarts from zero.
        assert_eq!(tick(&mut timer, &obs("Small_Bank", 0)), TimerEvent::Started);
        assert_eq!(timer.phase, TimerPhase::Running);
        assert_eq!(timer.elapsed, Duration::ZERO);
        assert!(timer
            .start_time
            .expect("restart sets a fresh start instant")
            .elapsed()
            < Duration::from_secs(5));
    }

    #[test]
    fn win_screen_finishes_with_a_target_result() {
        let mut timer = state();
        timer.target_time = 60.0;
        enter_heist(&mut timer, "Small_Bank");
        timer.start_time = Some(Instant::now() - Duration::from_secs(30));

        assert_eq!(tick(&mut timer, &obs("Small_Bank", 1)), TimerEvent::Finished);
        assert_eq!(timer.phase, TimerPhase::Finished);
        assert_eq!(timer.target_met, Some(true));
        // The widget count, not the heist clock (which never moved), finished it.
        assert_eq!(timer.finish_reason, Some(FinishSignal::WinUi));

        let finished = timer.last_finished_time.expect("finished run recorded");
        assert!(finished >= Duration::from_secs(30));
        assert_eq!(timer.elapsed, finished);

        // A second poll of the same win screen must not finish again.
        assert_eq!(tick(&mut timer, &obs("Small_Bank", 1)), TimerEvent::None);
        assert_eq!(timer.elapsed, finished);
        assert_eq!(timer.last_finished_time, Some(finished));
    }

    #[test]
    fn a_slow_run_finishes_below_the_target() {
        let mut timer = state();
        timer.target_time = 10.0;
        enter_heist(&mut timer, "Casino");
        timer.start_time = Some(Instant::now() - Duration::from_secs(30));

        assert_eq!(tick(&mut timer, &obs("Casino", 1)), TimerEvent::Finished);
        assert_eq!(timer.target_met, Some(false));
    }

    #[test]
    fn a_stale_win_screen_cannot_finish_a_fresh_run() {
        let mut timer = state();
        // The previous win screen is still up while the next map loads: its
        // single WinUI_C instance never goes away, so the new run starts with the
        // count already at 1.
        assert_eq!(tick(&mut timer, &obs("MainMenu", 1)), TimerEvent::None);
        assert_eq!(tick(&mut timer, &obs("TRANSITIONAL", 1)), TimerEvent::None);
        assert_eq!(tick(&mut timer, &obs("Small_Bank", 1)), TimerEvent::Started);
        assert_eq!(timer.phase, TimerPhase::Running);
        assert!(!timer.seen_win_ui_baseline_this_run);

        // That stale count alone must not finish the run.
        assert_eq!(tick(&mut timer, &obs("Small_Bank", 1)), TimerEvent::None);
        assert_eq!(timer.phase, TimerPhase::Running);
        assert_eq!(timer.target_met, None);

        // Only after the baseline count (0) was seen does 1 become a win.
        assert_eq!(tick(&mut timer, &obs("Small_Bank", 0)), TimerEvent::None);
        assert!(timer.seen_win_ui_baseline_this_run);
        assert_eq!(tick(&mut timer, &obs("Small_Bank", 1)), TimerEvent::Finished);
        assert_eq!(timer.phase, TimerPhase::Finished);
        assert_eq!(timer.finish_reason, Some(FinishSignal::WinUi));
    }

    #[test]
    fn leaving_the_heist_to_the_menu_freezes_without_a_result() {
        let mut timer = state();
        timer.target_time = 60.0;
        enter_heist(&mut timer, "Small_Bank");
        timer.start_time = Some(Instant::now() - Duration::from_secs(17));

        assert_eq!(tick(&mut timer, &obs("MainMenu", 0)), TimerEvent::Aborted);
        assert_eq!(timer.phase, TimerPhase::Finished);
        assert_eq!(timer.target_met, None);
        assert_eq!(timer.last_finished_time, None);
        let frozen = timer.elapsed;
        assert!(frozen >= Duration::from_secs(17));

        // The menu stays; the frozen run must not change, restart or clear.
        for _ in 0..20 {
            assert_eq!(tick(&mut timer, &obs("MainMenu", 0)), TimerEvent::None);
        }
        assert_eq!(timer.phase, TimerPhase::Finished);
        assert_eq!(timer.elapsed, frozen);

        // The next heist starts a new run from zero.
        assert_eq!(tick(&mut timer, &obs("TRANSITIONAL", 0)), TimerEvent::None);
        assert_eq!(tick(&mut timer, &obs("Small_Bank", 0)), TimerEvent::Started);
        assert_eq!(timer.phase, TimerPhase::Running);
        assert_eq!(timer.elapsed, Duration::ZERO);
    }

    #[test]
    fn losing_the_game_returns_the_idle_phase_to_waiting() {
        let mut idle = state();
        assert_eq!(tick(&mut idle, &obs("MainMenu", 0)), TimerEvent::None);
        assert_eq!(
            step_timer(&mut idle, &Observation::default(), true),
            TimerEvent::None
        );
        assert_eq!(idle.phase, TimerPhase::WaitingForGame);

        // A live run is not dropped just because the process vanished.
        let mut live = state();
        enter_heist(&mut live, "Small_Bank");
        assert_eq!(
            step_timer(&mut live, &Observation::default(), true),
            TimerEvent::None
        );
        assert_eq!(live.phase, TimerPhase::Running);
    }

    #[test]
    fn the_logged_win_moment_finishes_on_the_frozen_heist_clock() {
        // Replays the live 2026-11-28 run (started 14:09:03, won 14:10:54):
        // JewelleryStore, win_ui = 0 on every single poll, the heist clock runs
        // from 0 to 110.76 (the game's "Completed in 1:50.76") and then stops
        // while the app's wall clock keeps counting. Only the clock marks the
        // win; the widget count and the stale-count guard never engage.
        let mut timer = state();
        timer.target_time = 120.0;

        assert_eq!(
            tick(&mut timer, &obs_clock("MainMenu", 0, None, 0.0)),
            TimerEvent::None
        );
        assert_eq!(
            tick(&mut timer, &obs_clock("TRANSITIONAL", 0, None, 0.0)),
            TimerEvent::None
        );
        assert_eq!(
            tick(&mut timer, &obs_clock("JewelleryStore", 0, Some(0.0), 0.0)),
            TimerEvent::Started
        );

        let mut clock = 0.0f32;
        while clock < 110.76 {
            clock = (clock + 1.03).min(110.76);
            let world_time = clock + 0.05;
            assert_eq!(
                tick(
                    &mut timer,
                    &obs_clock("JewelleryStore", 0, Some(clock), world_time)
                ),
                TimerEvent::None
            );
            assert_eq!(timer.phase, TimerPhase::Running);
        }
        let frozen_at = timer
            .game_clock_last_change_at
            .expect("the clock ran during the run");

        // The win screen: the heist clock holds 110.76, the widget count holds 0,
        // and UWorld+0x5A0 keeps climbing with the world (111.33 -> 118.16 in
        // the log), which is what separates it from a frozen world.
        let mut world_time = 110.81f32;
        for _ in 1..WIN_CLOCK_STALL_POLLS {
            world_time += 0.02;
            assert_eq!(
                tick(
                    &mut timer,
                    &obs_clock("JewelleryStore", 0, Some(110.76), world_time)
                ),
                TimerEvent::None
            );
            assert_eq!(timer.phase, TimerPhase::Running);
        }
        world_time += 0.02;
        assert_eq!(
            tick(
                &mut timer,
                &obs_clock("JewelleryStore", 0, Some(110.76), world_time)
            ),
            TimerEvent::Finished
        );
        assert_eq!(timer.phase, TimerPhase::Finished);
        assert_eq!(timer.target_met, Some(true));
        // The run is recorded at the moment the game clock stopped, not at the
        // moment the stall was confirmed a second later.
        assert_eq!(timer.elapsed, frozen_at);
        assert_eq!(timer.last_finished_time, Some(frozen_at));

        // The frozen win screen stays up; it must not finish the run twice.
        for _ in 0..20 {
            world_time += 0.02;
            assert_eq!(
                tick(
                    &mut timer,
                    &obs_clock("JewelleryStore", 0, Some(110.76), world_time)
                ),
                TimerEvent::None
            );
        }
        assert_eq!(timer.elapsed, frozen_at);
        // Whichever signal comes first: here the clock, because the widget count
        // stayed 0 for the whole run.
        assert_eq!(timer.finish_reason, Some(FinishSignal::Clock));
    }

    #[test]
    fn a_heist_clock_that_never_advanced_never_finishes_the_run() {
        // A truck parked at 0.0 (loadout room, level loading) must not end a
        // run: only a clock that ran and then stopped is the win screen.
        let mut timer = state();
        timer.target_time = 60.0;
        assert_eq!(tick(&mut timer, &obs("MainMenu", 0)), TimerEvent::None);
        assert_eq!(tick(&mut timer, &obs("TRANSITIONAL", 0)), TimerEvent::None);
        assert_eq!(
            tick(&mut timer, &obs_clock("Small_Bank", 0, Some(0.0), 0.0)),
            TimerEvent::Started
        );

        let mut world_time = 0.0f32;
        for _ in 0..(WIN_CLOCK_STALL_POLLS * 10) {
            world_time += 0.02;
            assert_eq!(
                tick(
                    &mut timer,
                    &obs_clock("Small_Bank", 0, Some(0.0), world_time)
                ),
                TimerEvent::None
            );
        }
        assert_eq!(timer.phase, TimerPhase::Running);
        assert_eq!(timer.target_met, None);
    }

    #[test]
    fn a_clock_that_resumes_restarts_the_stall_count() {
        let mut timer = state();
        timer.target_time = 60.0;
        assert_eq!(tick(&mut timer, &obs("MainMenu", 0)), TimerEvent::None);
        assert_eq!(tick(&mut timer, &obs("TRANSITIONAL", 0)), TimerEvent::None);
        assert_eq!(
            tick(&mut timer, &obs_clock("Small_Bank", 0, Some(0.0), 0.0)),
            TimerEvent::Started
        );
        assert_eq!(
            tick(&mut timer, &obs_clock("Small_Bank", 0, Some(1.0), 1.0)),
            TimerEvent::None
        );
        assert_eq!(
            tick(&mut timer, &obs_clock("Small_Bank", 0, Some(2.0), 2.0)),
            TimerEvent::None
        );

        // A load hitch just short of the threshold, then the clock runs again.
        let mut world_time = 2.0f32;
        for _ in 1..WIN_CLOCK_STALL_POLLS {
            world_time += 0.02;
            assert_eq!(
                tick(
                    &mut timer,
                    &obs_clock("Small_Bank", 0, Some(2.0), world_time)
                ),
                TimerEvent::None
            );
        }
        assert_eq!(timer.phase, TimerPhase::Running);
        world_time += 0.02;
        assert_eq!(
            tick(
                &mut timer,
                &obs_clock("Small_Bank", 0, Some(3.0), world_time)
            ),
            TimerEvent::None
        );

        // The full stall window again: the resumed clock reset the count, so the
        // run only ends on the last of these polls.
        for _ in 1..WIN_CLOCK_STALL_POLLS {
            world_time += 0.02;
            assert_eq!(
                tick(
                    &mut timer,
                    &obs_clock("Small_Bank", 0, Some(3.0), world_time)
                ),
                TimerEvent::None
            );
        }
        world_time += 0.02;
        assert_eq!(
            tick(
                &mut timer,
                &obs_clock("Small_Bank", 0, Some(3.0), world_time)
            ),
            TimerEvent::Finished
        );
        assert_eq!(timer.phase, TimerPhase::Finished);
    }

    #[test]
    fn a_frozen_clock_in_a_frozen_world_is_not_the_win_screen() {
        // Replays the load stalls of the same session, 14:08:52.378 -> 53.525
        // and 14:08:59.940 -> 14:09:01.066: the heist clock sat at 0.4 while
        // world clock (UWorld+0x5A0) sat at 45.04 with it. A paused or loading
        // world freezes both the same way, so it must never be mistaken for the
        // win screen, however long
        // the stall lasts.
        let mut timer = state();
        timer.target_time = 60.0;
        assert_eq!(tick(&mut timer, &obs("MainMenu", 0)), TimerEvent::None);
        assert_eq!(tick(&mut timer, &obs("TRANSITIONAL", 0)), TimerEvent::None);
        assert_eq!(
            tick(&mut timer, &obs_clock("JewelleryStore", 0, Some(0.4), 45.04)),
            TimerEvent::Started
        );

        for _ in 0..(WIN_CLOCK_STALL_POLLS * 20) {
            assert_eq!(
                tick(&mut timer, &obs_clock("JewelleryStore", 0, Some(0.4), 45.04)),
                TimerEvent::None
            );
        }
        assert_eq!(timer.phase, TimerPhase::Running);
        assert_eq!(timer.target_met, None);

        // The world resumes: the clock runs again and the run is still live.
        assert_eq!(
            tick(&mut timer, &obs_clock("JewelleryStore", 0, Some(0.8), 45.9)),
            TimerEvent::None
        );
        assert_eq!(timer.phase, TimerPhase::Running);
    }

    #[test]
    fn a_pause_does_not_finish_the_run() {
        // Replays the live 2026-11-28 pause
        // (knowledge/raw/2026-11-28-pause-dumps-widget-count-and-win-text.md):
        // pause.bin and pause2.bin, 4 min 35 s apart, hold the heist clock at
        // 12.2667904 s and UWorld+0x5A0 at 16.7221, while UWorld+0x5A4
        // (UnpausedTimeSeconds) climbs from 142.2523 to 248.9388. The old guard
        // read +0x5A4, so it finished this pause as a win after ~3 s.
        let mut timer = state();
        timer.target_time = 60.0;
        assert_eq!(tick(&mut timer, &obs("MainMenu", 0)), TimerEvent::None);
        assert_eq!(tick(&mut timer, &obs("TRANSITIONAL", 0)), TimerEvent::None);
        assert_eq!(
            tick(&mut timer, &obs_clock("Small_Bank", 0, Some(0.0), 16.0)),
            TimerEvent::Started
        );
        let mut clock = 0.0f32;
        while clock < 12.2667904 {
            clock = (clock + 1.0).min(12.2667904);
            assert_eq!(
                tick(&mut timer, &obs_clock("Small_Bank", 0, Some(clock), 16.7221)),
                TimerEvent::None
            );
        }

        // The pause: the heist clock and +0x5A0 both hold, +0x5A4 keeps running.
        let mut unpaused = 142.2523f32;
        for _ in 0..(WIN_CLOCK_STALL_POLLS * 4) {
            unpaused += 0.02;
            let paused = Observation {
                match_time: unpaused,
                ..obs_clock("Small_Bank", 0, Some(12.2667904), 16.7221)
            };
            assert_eq!(tick(&mut timer, &paused), TimerEvent::None);
            assert_eq!(timer.phase, TimerPhase::Running);
            assert_eq!(timer.target_met, None);
        }
        // The stall window never started: it only counts while the world runs.
        assert_eq!(timer.game_clock_stalled_polls, 0);

        // Unpausing resumes the heist with nothing recorded for the pause.
        assert_eq!(
            tick(&mut timer, &obs_clock("Small_Bank", 0, Some(12.9), 16.9)),
            TimerEvent::None
        );
        assert_eq!(timer.phase, TimerPhase::Running);
        assert_eq!(timer.target_met, None);
    }

    #[test]
    fn the_single_win_screen_widget_finishes_the_run() {
        // end2.bin: the win screen holds exactly one spawned WinUI_C (tail offset
        // 49926) next to its Default__WinUI_C, so win_ui_count goes 0 -> 1 once
        // per run; the seeded main menu instance is already gone at that point.
        let mut timer = state();
        timer.target_time = 60.0;
        enter_heist(&mut timer, "Small_Bank");
        timer.start_time = Some(Instant::now() - Duration::from_secs(30));

        // A heist: no WinUI_C instance at all, the count stays 0.
        for _ in 0..10 {
            assert_eq!(tick(&mut timer, &obs("Small_Bank", 0)), TimerEvent::None);
        }
        assert_eq!(timer.phase, TimerPhase::Running);

        // The win screen spawns it; the clock rule has not run its 3 s window.
        assert_eq!(tick(&mut timer, &obs("Small_Bank", 1)), TimerEvent::Finished);
        assert_eq!(timer.phase, TimerPhase::Finished);
        assert_eq!(timer.finish_reason, Some(FinishSignal::WinUi));
        assert_eq!(timer.target_met, Some(true));
        let finished = timer.last_finished_time.expect("finished run recorded");
        assert!(finished >= Duration::from_secs(30));

        // The win screen stays up: the same count must not finish it twice.
        assert_eq!(tick(&mut timer, &obs("Small_Bank", 1)), TimerEvent::None);
        assert_eq!(timer.last_finished_time, Some(finished));
    }

    #[cfg(windows)]
    #[test]
    fn the_widget_classes_of_this_build_need_no_wbp_prefix() {
        // The five dumps of 2026-11-28 hold no class whose name contains
        // "WBP_", so nothing may be gated on that prefix.
        assert_eq!(classify_widget_class("WinUI_C"), Some((WidgetKind::Win, false)));
        assert_eq!(
            classify_widget_class("LoadingUI_C"),
            Some((WidgetKind::Loading, false))
        );
        assert_eq!(
            classify_widget_class("PauseMenu_C"),
            Some((WidgetKind::Pause, false))
        );
        assert_eq!(
            classify_widget_class("MainMenuUI_C"),
            Some((WidgetKind::Menu, false))
        );
        assert_eq!(classify_widget_class("HUDUI_C"), Some((WidgetKind::Hud, false)));
        assert_eq!(
            classify_widget_class("GameOverUI_C"),
            Some((WidgetKind::GameOver, false))
        );
        // The blueprinted variant of the win screen still matches.
        assert_eq!(
            classify_widget_class("WBP_WinUI_C"),
            Some((WidgetKind::Win, false))
        );
        // A heist actor is not a widget, and a loadout screen is not loading.
        assert_eq!(classify_widget_class("RobberTruck_C"), None);
        assert_eq!(classify_widget_class("LoadoutUI_C"), None);
    }

    #[test]
    fn manual_controls_drive_the_public_surface() {
        // These go through the process-wide state, so this is one test: start,
        // stop, reset, in that order.
        manual_start();
        assert_eq!(get_snapshot(60.0, false, true).phase, TimerPhase::Running);

        manual_stop(60.0, false, None, None);
        let stopped = get_snapshot(60.0, false, true);
        assert_eq!(stopped.phase, TimerPhase::Finished);
        assert_eq!(stopped.target_met, Some(true));

        manual_reset();
        let idle = get_snapshot(60.0, false, true);
        assert_eq!(idle.elapsed, Duration::ZERO);
        assert_eq!(idle.target_met, None);
    }
}
