

## [2026-06-09] ingest | Document Lua dumper / live UE inspection workflow for map/level name

- Updated `knowledge/tooling.md`: added section “Lua dumper / live UE object inspection (current inspection workflow for map/level name)”. Documents the conceptual UE4SS-style workflow to read current world/map name matching `src/timer.rs::map_name` resolution order (GWorld `base+0x4C4FE30`, PersistentLevel at `GWorld+0x30`, FName at `level+0x18`/outer fallback, `GWorld+0x18` fallback, normalization/real-name rules), with key layout notes (FName pool `base+0x4ACC140`) and cross-references to `memory-signals.md` and `raw/2026-11-27-name-pool-acceptance.md`. Notes that concrete “other tool” Lua dumper files were not located in the workspace search performed during this edit (so the workflow is recorded from in-repo code + recorded raw findings).
- Updated `knowledge/memory-signals.md`: added “Map / level name resolution” section describing the in-process resolution logic (`map_name`/normalize/is_real) and linking to the tooling section for the Lua-dumper inspection workflow.
- No code changes; knowledge-only edit.

## [2026-11-28] ingest | Timer state machine v26.11.1: map sequence, wall clock, `win_ui_count` baseline

- Rewrote `src/timer.rs` around one signal-based state machine. Per poll the worker builds
  `Observation { connected, level, win_ui_count, loading_ui_count }` and calls
  `step_timer(state, obs, auto_enabled)`, which returns at most one
  `TimerEvent::{None, Started, Finished, Aborted}`. Four phases:
  `WaitingForGame`, `WaitingForStart`, `Running`, `Finished`.
- Start is the map travel `MainMenu` -> `TRANSITIONAL` -> heist map, with the automatic timer
  enabled. The map seen before `TRANSITIONAL` is remembered, so attaching the tool mid-heist
  stays in `WaitingForStart`. Restart Heist is the same travel from `Running`, one step
  shorter (never passing `MainMenu`).
- The displayed time is the wall clock of the run. The heist clock
  (`RobberTruck_C.Timer`) is still read and logged but no longer times anything, so it cannot
  stop or jump the shown value.
- Win is a count rule, not an edge: `win_ui_count` must reach 2 after the run has seen 1.
  That is the stale-screen guard (a win screen still up while the next map loads is 2 from
  the first poll and never seen at 1) and it also covers a screen created once and toggled.
  The 1 = baseline / 2 = win mapping is the user's memory-dump fact, **unproven in game**.
- Abort is the map becoming `MainMenu` while running, and requires the previous map not to be
  `MainMenu`, so a manual start on the menu is not killed by the next poll. `Finished` sticks
  until the next `MainMenu` -> `TRANSITIONAL` -> heist travel or a manual start.
- Pause decides nothing: no rule reads the pause menu and the display keeps counting. This
  supersedes the earlier "freeze the displayed value" requirement, which is kept visible as
  superseded in `game-states.md`.
- `loading_ui_count` is counted, shown in the snapshot and logged, but no rule reads it.
  It exists to be validated at the first loading screen.
- `is_widget_instance` is now used by `scan_ui_widget_counts` instead of being an unused
  helper; no `#[allow(dead_code)]` was added.
- The once-per-second diagnostic line now carries phase, displayed value, last finished value,
  map name, both widget counts, the heist clock, the legacy widget booleans and every
  `debug_*` signal.
- Public surface unchanged for callers: `get_snapshot`, `sync_settings`, `manual_start`,
  `manual_stop`, `manual_reset`, `finish_run`, and the `TimerSnapshot` fields `ui.rs` reads
  (`debug_*` are still the real memory signals). `TimerSnapshot` gained `win_ui_count` and
  `loading_ui_count`; nothing reads them yet outside diagnostics.
- Wiki: `game-states.md` state map replaced with the implemented machine (table of detected
  transitions, seven numbered rules, five open questions); `memory-signals.md` rows for both
  counts and the diagnostic line updated; `index.md` signal table updated (`game-clock`
  diagnostic, new phase list, `Win UI` decision signal, `Loading UI` diagnostic only).
- Contradiction kept visible: the 2026-11-27 raw evidence says the level name cannot be read
  at all in this build, while the machine now uses the map name as its start/restart signal.
  Whichever the next in-game test shows wins; the map-name path stays **unproven in game**
  until then.
- Checks actually run: `cargo check` clean, no warnings; `cargo test` 70 passed, 0 failed,
  0 ignored (14 of them in `timer::tests`); `cargo build --release` finished, exit 0.
- Removed the temporary artifacts used during the rewrite: `.cargo_check_tmp.txt`,
  `.tmp_timer_diff.txt`, `.tmp_timer_head.rs`, `src/timer.rs_backup.rs`, `.check_out.txt`,
  `.test_out.txt`, `.test_err.txt`.
- Not done, by instruction: no version bump, no commit, no push, no game launch. In-game
  validation is the user's next test run.

## [2026-11-28] ingest | Win screen did not stop the timer: the heist clock is the finish signal

- Reported in game: start, Restart Heist and quit-to-menu abort work, but on the win screen the
  app's timer keeps counting (game: "Completed in 1:50.76"; overlay 01:52.886 and rising).
- Diagnosis from the live log (`%APPDATA%\nzconfig\nztool.log`, 1419 lines, last write
  14:12:37; evidence copied to `raw/2026-11-28-win-screen-clock-freeze.md`). The win is at
  **14:10:54**, not 14:14: `14:10:53.573 ... elapsed=01:50.386 ... win_ui=0 ... game_clock=Some(110.27)`,
  then `14:10:54.661 ... elapsed=01:51.474 ... win_ui=0 ... game_clock=Some(110.76)` and unchanged
  through `14:11:02.428 ... elapsed=01:59.241 ... game_clock=Some(110.76)`. 110.76 is exactly
  1:50.76.
- Which of the three it was: **(1)** - `win_ui` never reached 2, not even 1. The whole file has 0
  lines with `win_ui=1`, 0 with `win_ui=2` and 0 `win screen finished` lines; `hud/win/pause/menu`
  are false on every line, menu and win screen included. The stale-count guard never engaged, so
  the count path is dead live and not just unlucky (contradicts the 1-baseline/2-win dump fact,
  kept visible in `game-states.md` open question 1 and `memory-signals.md`).
- The only state change at the win: the game's own heist clock stopped (`RobberTruck_C.Timer`,
  already read and logged) while the map stayed `JewelleryStore` and `match_time` kept rising
  (111.33 -> 118.16).
- Fix (smallest change on that proven signal): `Observation` gained `game_clock`
  (`data.game_elapsed`) and `match_time` (`data.match_time`); `track_game_clock` ends a run when
  the clock has not advanced for `WIN_CLOCK_STALL_POLLS` = 200 running polls (15 ms cadence,
  about 3 s) after it advanced at least once in the run, **and** the match clock advanced since
  the previous poll. `finish_run` takes an optional finish instant, so the run is recorded at the
  moment the clock stopped, not 3 s later. The count rule is kept as a second trigger. Start,
  Restart Heist and abort rules and the phase mapping are untouched.
- The first cut used 90 polls (1.4 s) and no world guard, then the session's own log was scanned
  for every repeated clock sample (`raw/2026-11-28-frozen-clock-vs-frozen-world.md`): the heist
  clock and `match_time` freeze **together** on every load (14:08:52, 14:08:59, 14:12:02,
  14:12:20) and separate only on the win screen - but 14:12:04 shows the clock frozen ~1.1 s
  while the world ran again right after a load. That is too close to a 1.4 s window for a live
  throw, so the window became 3 s and a frozen `match_time` (loading, paused world) resets the
  counter.
- Tests: 4 new in `timer::tests` -
  `the_logged_win_moment_finishes_on_the_frozen_heist_clock` (replays the logged observations:
  `win_ui=0` all the way, clock 0.0 -> 110.76 then frozen while the match clock climbs, asserts
  `Finished` and the frozen time), `a_heist_clock_that_never_advanced_never_finishes_the_run`
  (parked truck at 0.0), `a_clock_that_resumes_restarts_the_stall_count`,
  `a_frozen_clock_in_a_frozen_world_is_not_the_win_screen` (replays 14:08:52 and 14:09:01).
  The replay test also asserts that a finished screen is not finished twice.
- Checks actually run: `cargo check` clean, no warnings; `cargo test` 74 passed, 0 failed (18 in
  `timer::tests`); `cargo build --release` exit 0 (`target\release\nztool_oar.exe`).
- Wiki: two new raw files, `2026-11-28-win-screen-clock-freeze.md` and
  `2026-11-28-frozen-clock-vs-frozen-world.md`; `game-states.md` table and rules
  updated (count rule marked dead live, clock rule added as rule 4, pause caveat in rule 7,
  open questions 1 and 4 answered/annotated); `memory-signals.md` heist-clock section now
  **proven in game** and the `win_ui_count` row marked "reads 0 in game"; `index.md` signal
  table and dump list updated.
- Open risk kept visible: pause. If the game also stops `RobberTruck_C.Timer` while the pause
  menu is open *and* keeps `match_time` running, the clock rule would finish a paused run after
  3 s; the log freezes both clocks on load, which suggests a world pause freezes `match_time`
  too, but the 2026-11-28 session has no pause in it, so the user's pause test decides it. The `WBP_` prefix gate in `scan_ui_widget_counts` (this
  game's widgets are `WinUI_C` / `MainMenuUI_C`, no `WBP_`) is the likely reason every widget
  boolean is false, but it was left unchanged: unverifiable without the game and not needed for
  the finish any more.
- Not done, by instruction: version stays 26.11.1, no commit, no push, no game or exe launch.
## [2026-11-28] ingest | Pause dumps: pause freezes the heist clock but not `+0x5A4`; widget scan reads 0; where the win text lives

- Captured `pause.bin` (15:01:28) and `pause2.bin` (15:06:03) of the same paused heist in
  `JewelleryStore` and analysed them together with `gameplay.bin` / `endheist.bin` /
  `end2.bin` / `menu2.bin`. New raw file:
  `raw/2026-11-28-pause-dumps-widget-count-and-win-text.md`.
- Pause verdict (**proven**): `UWorld+0x5A0` stays 16.7221 and `RobberTruck_C+0x420` stays
  122667904 ticks (12.2667904 s) across 4 min 35 s of pause, while `+0x5A4` climbs
  142.2523 -> 248.9388. `match_time` is read from `+0x5A4`, so the clock rule's
  world-running guard passes during a pause and a paused run is finished as a **win**
  after 200 polls (~3 s). The earlier open question (does the clock stop on pause?) is
  answered yes; the false finish is a rule bug, not an unknown.
- Widget count (**proven**): `scan_ui_widget_counts` can never return non-zero on this
  build. The `WBP_` gate matches nothing (0 classes contain `WBP_` in all five dumps; the
  classes are `WinUI_C`, `MainMenuUI_C`, `PauseMenu_C`, `HUDUI_C`, ...), and
  `WIDGET_TAIL_SCAN = 512` is too small - the spawned instances sit at tail offsets
  (endheist WinUI 2422, end2 WinUI 3451, menu2 MainMenuUI 3778, gameplay PauseMenu 1547).
  The object-array chunk walk and the FName decode match the offline walk, so those are
  not the divergence.
- Widget lifetime (**proven**): `WinUI_C` and `MainMenuUI_C` are created per use (no
  spawned instance in a running heist); `PauseMenu_C` had one while unpaused, so presence
  is not visibility.
- Win text (**proven state-dependent, not usable**): the formatted `Completed in\r\n<time>`
  (UTF-16) exists only in the win dumps; the three `Completed in ... 01:23` templates exist
  everywhere. The buffer address changes per run, is referenced from a text-cache record
  table, and no chain from `GWorld` / GameState / the win widget was found.
- Mission-complete flag (**negative result**): dword diffs of `UWorld` 0x0..0x1600,
  `RobberGameState_C` 0x0..0x900 and `RobberTruck_C` 0x0..0x1400 between `gameplay.bin`
  and `end2.bin` (same session, same pointers) show only the clocks plus counters and a
  few pointer-like fields; no boolean flips like the old ASL `endHeist`.
- Updated `game-states.md` (pause section, state table row, open questions 1 and 4, win
  screen creation), `memory-signals.md` (clock paragraph, widget lifetime, corrected
  '3,000 slots' to the real 512 and the measured tail offsets, new sections on the `WBP_`
  gate and on the win text) and `index.md`.
- Not done, by instruction: no code changes, version stays 26.11.1, no commit, no push, no
  game or exe launch.



## [2026-11-28] implementation | Pause guard on `UWorld+0x5A0`, spawned-instance widget sweep, `finish_reason`

- Two fixes from the pause-dump evidence
  (`raw/2026-11-28-pause-dumps-widget-count-and-win-text.md`), implementation only, nothing
  confirmed in game yet.
- **Fix A, pause must not finish a run:** the clock rule's world-running guard now reads
  `UWorld+0x5A0` (`TimeSeconds`, frozen in a pause and on a load, rising on the win screen)
  instead of `+0x5A4` (`UnpausedTimeSeconds`, which rises during a pause). `Observation`
  carries both: `world_time` (`+0x5A0`) is the guard, `match_time` (`+0x5A4`) is only logged.
  Everything else about the rule is unchanged: 200 running polls (~3 s) after the clock
  advanced at least once, and the run is stamped at the freeze instant.
- **Fix B, the widget signal:** the `WBP_` class-name gate is gone (no class of this build has
  that prefix) and the 512-slot tail window is replaced by a full-array sweep. The sweep walks
  every element of `GUObjectArray` (`base+0x4B08480`), reads the class pointer of every object,
  resolves the class name once per FName id per attached process, and keeps the spawned
  instances of `WinUI_C` / `LoadingImageUI_C` / `PauseMenu_C` / `MainMenuUI_C` / `HUDUI_C` /
  `GameOverUI_C`; `Default__` objects are excluded by object name. Counts are spawned instances
  only: `win_ui_count` 0 in a heist, 1 on the win screen. `PauseMenu_C` is not used as a pause
  signal (an unpaused heist dump has one).
- **Cost control:** one sweep costs ~150 ms (median of twelve measured passes against the
  running game, release build, 51,849 objects; 135-185 ms, up to ~250 ms under load), so it
  starts at most once per second and is spread over `WIDGET_SWEEP_CHUNKS = 8` polls - measured
  worst poll 26-30 ms, typical chunk 5-20 ms. Between sweeps the 15 ms poll only re-reads the
  cached instances (2 reads each, ~0.04 ms/poll for 4 instances) and drops dead ones.
- **Finish logic:** a run finishes when `win_ui_count` reaches 1 after having been 0 during the
  run (the stale-screen guard adapted to the corrected semantics) **or** when the frozen-clock
  rule fires, whichever comes first. `FinishSignal` (`win_ui` / `clock` / `abort` / `manual`)
  is logged as `finish_reason` in the once-per-second diagnostic line and in the finish entry.
  Start, restart and abort behaviour untouched.
- **Checks, run for real:** `cargo check` clean (0 warnings), `cargo test` 77 passed / 0 failed
  (2 new: `a_pause_does_not_finish_the_run` replaying the two pause dumps, and
  `the_single_win_screen_widget_finishes_the_run` for 0 -> 1), `cargo build --release`
  finished (8.7 MB exe).
- **Not done, by instruction:** version stays 26.11.1, no commit, no push, no game or exe
  launch. Both fixes are unproven in game: the next run has to show that a 10 s pause mid-heist
  does not finish the timer and that a win logs `win_ui=1` with `finish_reason=win_ui`.
## [2026-11-28] ingest | World role signals (host vs client) read out of the seven dumps

- Re-read the seven full-memory dumps (`menu`, `menu2`, `gameplay`, `endheist`,
  `end2`, `pause`, `pause2`) through their chunk indexes with a throwaway
  reader: `GWorld` -> object map, FName decode, `PlayerArray` scan. No product
  code changed.
- New, proven from the dumps: `UWorld+0x118` is the GameMode pointer
  (`MainMenuGM_C` / `RobberGM_C` / `RobberGM_Rain_C`), `UWorld+0x120` the
  GameState (this closes the old "0x120 unproven" note), `UWorld+0x180` the
  GameInstance, and `GameState+0x238` the `PlayerArray` (`TArray<APlayerState*>`, `Num=1`,
  `Max=4` in every dump, same offset in `GameStateBase` and `RobberGameState_C`).
- Trap recorded: a `SteamNetDriver` exists even in the main menu, so a net
  driver is not a multiplayer signal.
- Still unproven: host vs client. No dump is a client session, no dump has more
  than one player, and `ENetMode` cannot be located without a non-standalone
  value. The claim that a client has no `AuthorityGameMode` is the UE invariant,
  not a measurement.
- What settles it: one `client_heist` dump (joined) and one `host_heist` dump
  (hosting with a second player); read `[GWorld+0x118]` and
  `[[GWorld+0x120]+0x238].Num` in both.
- Files: `raw/2026-11-28-world-role-signals.md` (new), `memory-signals.md`
  (world role section, map-name re-check), `index.md` (signal and raw rows).

## [2026-11-28] implementation | Card inset: page body inset from the panel edges (PANEL_INSET)

- The border-and-corner fix from earlier in the day was still flush in the
  user's build: with a 0.5 px frame margin the cards touched the clip rect, so
  the side borders and arcs read as cut off.
- Fix at the container, not per card: `page_scroll()` (the one scroll area that
  holds every tab) wraps its content in `Frame::none().inner_margin(left/right =
  `PANEL_INSET = 6.0)`; all 17 `section_card` call sites inherit it, the
  `set_min_width(ui.available_width())` fill still works against the narrower
  column, and the 0.5 px stroke margin is kept.
- The regression test now checks: page inset 6 px from the panel, both columns
  spanning the inset page, every card filling its column exactly, left painted
  edge at panel + 6 + 0.5, painted rects inside the clip rect and clear of the
  right panel edge by the inset.
- Verified: `cargo check` clean, `cargo test` 86 passed / 0 failed,
  `cargo build --release` finished (8,679,424 B exe). Not confirmed visually in
  game - the user checks the release exe.

## [2026-11-28] implementation | Window chrome: full-window wallpaper, dock card, centered title

- The wallpaper used to be painted inside the `CentralPanel` only, so the title
  bar and the left dock stayed opaque. It is now one backdrop on
  `LayerId::background()` (the layer every panel draws into, appended before any
  panel), filled with `theme.background` and then the image with the unchanged
  `background_image_opacity` alpha. The central panel frame became transparent;
  with no image the backdrop is just the solid theme color, which is exactly
  what `clear_color` already painted.
- The dock is now a card: `dock_card_rect(panel) = panel.shrink(PANEL_INSET)`,
  fill `themed_alpha(theme.card, card_alpha * 255)` - the section-card fill and
  the same Cards value - plus a `theme.border` stroke and `CARD_RADIUS`. The
  page-side nav rows allocate `ui.available_width()`, so the 52 px highlight and
  the icon centers stay at x = 35. The version/watermark block stays at the
  bottom inside the card.
- The title is painted centered on the bar and clipped 4 px short of the window
  buttons; the buttons moved to a right-to-left layout. Dragging and
  double-click are unchanged because they live in `window_chrome.rs` (the strip
  stays `HTCAPTION` up to the 138 px button block), not in egui. Over the
  wallpaper the bar is transparent and has no divider; without one it keeps the
  solid `theme.sidebar` fill and border.
- Tests: the existing `every_card_fills_the_inset_column` still passes
  unchanged. Added `the_backdrop_covers_the_whole_window`,
  `the_dock_is_an_inset_card_on_the_cards_opacity` (card rect, radius, 127/255
  alpha from `card_opacity = 0.5`, version block inside the card) and
  `the_title_is_centered_and_the_bar_follows_the_wallpaper` (center, clip, solid
  fallback bar).
- Verified: `cargo check` clean, `cargo test` 89 passed / 0 failed,
  `cargo build --release` finished (8,681,472 B exe). Not confirmed visually -
  the user checks the release exe with and without a wallpaper.

## [2026-11-28] implementation | Dock divider line removed (SidePanel separator)

- The straight light line right of the dock was not the dock card outline:
  egui's `SidePanel` (and `TopBottomPanel`) draw their own 1 px `vline` /
  `hline` at the panel's inner edge, colored with
  `visuals.widgets.noninteractive.bg_stroke`, and `show_separator_line`
  defaults to `true`. It sat at `SIDEBAR_WIDTH - 1` in the wallpaper gutter,
  one pixel right of the rounded card, for the full window height.
- `render_sidebar` now sets `.show_separator_line(false)`. The dock card's
  rounded `theme.border` stroke stays the only edge there and the 6 px gutter
  shows the wallpaper. The title bar already had the flag off; its divider is
  our explicit `theme.border` hline and only appears without a wallpaper.
- Tests: the dock test also asserts no painted vertical line or thin tall rect
  at the dock edge and that the card stroke survives; the title test asserts no
  painted horizontal divider over the wallpaper and that the no-wallpaper bar
  keeps its border. Checked red: with the flag back on, the dock test fails on
  the divider assertion. egui still emits the line shape when the flag is off,
  with `Stroke::NONE`, so the assertions only count painted strokes.
- Verified: `cargo check` clean, `cargo test` 89 passed / 0 failed,
  `cargo build --release` finished (8,681,472 B exe). Not confirmed visually.

## [2026-11-28] implementation | Title back to the left of the title bar

- The user asked for the title on the left again, i.e. its position before the
  centering change: `title_text_layout` now places the galley at
  `bar.left() + TITLE_TEXT_INSET` (14 px, the old `drag_rect` + 14 offset), still
  vertically centered. Everything else in the bar is unchanged: transparent over
  a wallpaper, solid `theme.sidebar` plus its `theme.border` bottom line without
  one, buttons on the right, `HTCAPTION` dragging in `window_chrome.rs`.
- The clip is unchanged (`bar.left() + 8` to `buttons_left - 4`), so at any
  width the painted title stops short of the 3 x 46 px button strip.
- Test renamed to `the_title_is_left_aligned_and_the_bar_follows_the_wallpaper`;
  it now asserts the left edge at 14 px and that the clip does not cut it, keeps
  the vertical-center, clip-vs-buttons, transparent-bar, solid-bar and border
  assertions, and adds a 420 px window case proving the clip still stops before
  the buttons. Added `frame_in` (same frame runner, custom window size).
- Verified: `cargo check` clean, `cargo test` 89 passed / 0 failed,
  `cargo build --release` finished (8,681,472 B exe). Not confirmed visually.

## [2026-11-28] implementation | Discord Rich Presence

- New `src/discord.rs`: a worker thread speaks the Discord IPC protocol to the
  local client only (`\\.\pipe\discord-ipc-0..9`, opcode 0 handshake,
  `SET_ACTIVITY` frames, `activity: null` clears). No DLL is injected and the
  game process is never touched. The application ID `1576292210213916763`
  lives in one constant. With Discord closed the pipe open fails silently and
  the worker retries on the same 20 s tick that re-asserts the card.
- Content: large image `nztool` (text "Nztool"), details "Nztool use", state
  from the timer's game state: `MainMenu` -> "Main Menu", a heist map -> its
  display name, a travel world (`TRANSITIONAL`, `Transition`, `Menuload`,
  `PersistentLevel`, empty, `Unknown`, `None`) keeps the last meaningful name,
  no game -> no state line. `timestamps.start` is set when a run starts
  (backdated by the timer's elapsed, so enabling presence mid-run still shows
  the true start) and dropped when no run is active. Buttons: Speedrun.com ->
  `https://www.speedrun.com/oar`, Download Nztool -> the GitLab releases page.
- The table covers the 16 heist maps from `game-states.md` plus
  `Map_NewsStation`; unknown identifiers are split into words
  (`Map_NewHeist` -> "Map New Heist").
- Role seam: `PresenceState::role` is always `None` and never rendered; the
  state line names only the place, per the Stage 1 conclusion that host/client
  is unproven.
- OPTIONS has a "Discord Rich Presence" card with an Enable toggle
  (`discord_presence_enabled`, default on, saved like the other toggles);
  turning it off sends `activity: null` and then the worker is silent.
- Verified: `cargo check` clean, `cargo test` 98 passed / 0 failed,
  `cargo build --release` finished (8,768,000 B exe). Not confirmed against a
  live Discord client: that check is the user's.

## [2026-11-28] bugfix | Discord presence followed the paint loop

- Live test: the state line lagged the map by minutes (stayed "Main Menu"
  through a heist, caught up when Nztool restarted, then lagged again on the
  next map). Cause, in our code: the presence was only recomputed inside
  `eframe::App::update`, and no repaint is requested while the window sits
  behind the game (the only `request_repaint_after` calls are for key
  selection, an update download and an animated wallpaper). The card therefore
  moved only on the next incidental paint, and the worker's 20 s re-assert kept
  re-sending that stale payload, which is why it never disappeared. The timer's
  own diag kept logging every second in the same log (`OAR Timer diag: phase=…
  level=…` at 23:28:40 → 23:29:07), from the timer worker thread, so the
  observed game state was fresh and the late stage was our send.
- Fix: the presence worker owns the observation. It reads `timer::get_snapshot`
  every 250 ms (cheap local state, no IPC), diffs the payload, and writes
  SET_ACTIVITY only on a change plus the 20 s re-assert; the UI only mirrors the
  Enable toggle through `set_enabled`. The card no longer depends on the window
  painting. Worst-case latency is one poll.
- Instrumentation: every frame actually written to the pipe logs `Discord
  Presence: SET_ACTIVITY ts=… level=… state=… running=… changed=… assert=…
  payload=…` in the same file and clock as the once-per-second diag, so a send
  can be compared with the map change to the millisecond. The logged payload
  contains the buttons array.
- Buttons: no code change. The activity already sends `buttons:` two objects
  `{label, url}` (Speedrun.com, Download Nztool), the documented shape for
  SET_ACTIVITY (array of label 1-32 / url 1-512, max 2), and both are present in
  the logged payload. Discord does not render Rich Presence buttons on the
  owner's own profile; other viewers see them.
- Verified: `cargo check` clean, `cargo test` 99 passed / 0 failed,
  `cargo build --release` finished (8,768,000 B exe). The send-vs-diag timing
  needs the user's next live run, which the new log line now measures.
