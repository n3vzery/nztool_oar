# Game states

What the game does, in the order a speedrunner sees it, and which signal can
observe each state. `Proven` means the fact is visible in the shipped game files
or the game binary. `Unproven` means the tool assumes it and nobody has confirmed
it in game yet.

Related: [memory-signals.md](memory-signals.md) (how each value is read),
[failed-approaches.md](failed-approaches.md) (what already broke),
[index.md](index.md).

## Engine facts

- Game: *One-armed Robber*, `OAR-Win64-Shipping.exe`, Steam install
  `C:\Program Files (x86)\Steam\steamapps\common\One-armed robber`.
- Engine: UE 4.27, `++UE4+Release-4.27` present in the shipping exe. **Proven.**
- Content: a single non-IoStore pak, `OAR/Content/Paks/OAR-WindowsNoEditor.pak`
  (1,100,399,135 bytes, 33,781 entries). **Proven.**
- No anti-cheat module and no loader in the install folder; speedrun.com lists
  the tool as a resource for the game. **Proven from the install folder listing.**

## States

### 1. Main menu

Map `Maps/Menu/MainMenu` (class path `/Game/Maps/Menu/MainMenu`). The `/Game/UI/Menu/`
folder holds `MainMenuUI`, `WinUI`; `RobberGI_C` (`/Game/BP/Player/RobberGI`) drives
session and level travel (`OpenLevel`, `GetCurrentLevelName`). **Proven from the pak.**

Observable signal: `MainMenuUI_C` widget instance, and the level name string
`MainMenu`. The level string is the weaker signal: it can be empty, `None`,
`PersistentLevel`, `Menuload` or `Transition` while the menu is on screen, because
the game travels through those maps. See [failed-approaches.md](failed-approaches.md).

### 2. Loading into a heist

Heist maps (all in `Maps/HeistMaps/`): `Bar_drugs`, `Casino`, `CIA_Base`,
`Halloween_Mansion`, `JewelleryStore`, `Knightsbridge_day`, `Mansion_Car`,
`Map_AIDataCenter`, `Map_Harbour`, `Map_PostalOffice`, `Map_Sciencelab`,
`Map_WineStore`, `Museum_night`, `Small_Bank`, `Tutorial_Loud`, `Tutorial_Stealth`.
Setup maps live in `Maps/SetupMaps/`, plus `Maps/Bank`, `Maps/HighRise`,
`Maps/Map_NewsStation`. **Proven from the pak.**

Travel maps: `Maps/Menu/Menuload`, `Maps/Menu/Transition`, `Maps/ExampleMap`,
`Maps/TestMap`, `Maps/CheatLevel`. **Proven from the pak.**

Observable signal: no `HUDUI_C` yet, no `RobberTruck_C` actor yet, level string
changes. Loading is a transition, not a state the timer should react to.

`WinUI_C` travel and the loading screen are also candidate signals: the tail of
`GUObjectArray` is walked once per poll and the live instances of a widget class
are counted, which is where `win_ui_count` and `loading_ui_count` come from (see
[memory-signals.md](memory-signals.md)). `loading_ui_count` is logged only: no
timer rule reads it yet. Whether the loading screen owns a live widget class of
its own, and what its baseline count is, is **unproven**; the first in-game test
answers it (see the log).

### 3. Mission active

The heist itself. Two independent, game-owned signals exist:

- `HUDUI_C` widget instance (the in-mission HUD, `/Game/UI/HUDUI`), which itself
  reads `RobberTruck_C.Clock`/`Clock1` and formats the updated `Timer` with
  `BreakTimespan`. **Proven from the HUDUI name table**, instance lifetime
  **unproven**.
- `RobberTruck_C` actor present in the persistent level, holding the heist clock
  as an FTimespan in its `Timer` property, accumulated with
  `Add_TimespanTimespan`, stopped by `StopTimer`, paused by `K2_PauseTimer`.
  **Proven from the RobberTruck name table.**

Note the truck is also the loadout room and the extraction point, so `RobberTruck_C`
exists from the moment the map loads, not only during the timed part.

### 4. Pause (Esc)

`/Game/UI/PauseMenu` → `PauseMenu_C`. **Proven 2026-11-28 from two paused dumps 4 min
35 s apart:** the engine pause stops the world. `UWorld.TimeSeconds` (`+0x5A0`) stayed
at exactly 16.7221 and the heist clock `RobberTruck_C+0x420` stayed at exactly
12.2667904 s, while `UWorld.UnpausedTimeSeconds` (`+0x5A4`) went 142.2523 -> 248.9388
([raw/2026-11-28-pause-dumps-widget-count-and-win-text.md](raw/2026-11-28-pause-dumps-widget-count-and-win-text.md)).

Consequence for v26.11.1 (the bug fixed on 2026-11-28): the clock rule's "world still
running" guard read `match_time` = `UWorld+0x5A4` (`UnpausedTimeSeconds`), which keeps
rising while paused, so a paused run was finished as a **win** after 200 polls (~3 s)
even though the heist clock was frozen. The guard now reads `UWorld+0x5A0`
(`TimeSeconds`), the world clock that stops with the pause and with a load and rises on
the win screen, so a paused heist no longer looks like a won one. Everything else about
the clock rule is unchanged: the heist clock has to stay frozen for ~3 s after having
advanced, and the run is stamped at the freeze instant. **Dump-proven, not yet live:**
the two pause dumps prove the addresses, the user's next run has to show that a 10 s
pause mid-heist does not finish the timer.

Earlier requirement, superseded: "pause must not stop the run and must not reset
it; it may only freeze the displayed value." The pause menu is still not a signal the
timer decides on - `PauseMenu_C` has a spawned instance in an unpaused heist, so its
presence says nothing about the pause - so the wall clock keeps counting through a
pause and the shown value keeps moving. That is a deliberate, documented gap: it would
be right if the game clock also kept counting on pause, and it is wrong because it
does. The `RobberTruck_C.Timer` question (open question 4 below) is answered: it stops.

### 5. Restart Heist

Re-entered from the pause menu. The level reloads and the heist clock goes back
to zero. The invariant that matters: inside one run the game clock never goes
backwards, so any backwards jump is a restart. **Proven invariant by construction;
the exact restart behaviour is unproven.**

### 6. Win screen

`/Game/UI/Menu/WinUI` → `WinUI_C`. This is the only win/result screen asset in the
pak; `GameOverUI_C` is the failure/downed screen. **Proven from the pak.**

Whether `WinUI_C` is created on the win and destroyed afterwards, or created once
and toggled, is **proven created per use**: `gameplay.bin` (a running heist) has only
the class default `Default__WinUI_C`, while both win dumps have one spawned instance
named `WinUI_C` at object index 50955 / 49926. `MainMenuUI_C` behaves the same way
(spawned instance only in the main-menu dump). **Exception:** `PauseMenu_C` had a
spawned instance in a running, unpaused heist as well, so widget presence is not the
same as widget visible, and pause presence is therefore not a pause signal.

Since 2026-11-28 the count means **spawned instances only**: `win_ui_count` is 0
during a heist and 1 on the win screen, and a run finishes when it reaches 1 *after*
the run has seen 0 (the stale-screen guard, adapted to that semantics). The
2-after-1 rule of the previous version was wrong: the win dumps hold one spawned
`WinUI_C`, not two. The count is produced by a full-array sweep instead of a `WBP_`
class-name gate plus a 512-slot window - see
[memory-signals.md](memory-signals.md#widget-classes-as-state-signals). **Unproven in
game:** the dumps prove the semantics, the user's next win has to show `win_ui=1` in
the diagnostic line and a finish driven by it.

The autosplitter signal for this state is **dead on the installed build**: the
`endHeist` (`0x04A572B8` + `0xA98`) and `endTutorial` (`0x04A49230` + `0x0`,
`0x1D0`) statics read zero on the win screen itself, in a build whose exe is 19
months newer than the autosplitter. So `WinUI_C` presence stays the only candidate
signal, and it is still unproven. Evidence:
[raw/2026-11-27-live-chain-validation.md](raw/2026-11-27-live-chain-validation.md).

### 7. Exit to main menu after a win

The level travels back through `Transition`/`Menuload` to `MainMenu`. The truck
actor disappears. The run is already finished, so this must not change the result
and must not play a second sound.

### 8. Quit to the menu without a win

Same travel, but no `WinUI_C` was ever shown. Requirement: freeze the time, show
no target result, play no sound.

## Live evidence, 2026-11-27

One session with the game running, five full-memory snapshots and a 4 Hz probe.
Evidence:
[raw/2026-11-27-live-chain-validation.md](raw/2026-11-27-live-chain-validation.md).

- The four autosplitter chains (`loadingEnded`, `level`, `endTutorial`, `endHeist`)
  are **dead** for this build: every static points into a table or a zero block, and
  nothing changes between the truck and the win screen.
- **Contradiction with the menu section above:** the level name cannot be read at
  all right now. The `level` chain is dead *and* the name pool that `read_fname_string`
  needs cannot be located in this build, so the `MainMenu` string test in rule 5 below
  has no data source. The claim "the menu is visible as `MainMenuUI_C`, and the
  level string is the weaker signal" still stands as design intent, but no part of
  the level-string path is proven.
- **Contradiction with rule 4 and rule 5 below:** they rest on widget instances found
  through `GUObjectArray`, and that global reads chunks `0` / count `0` in this
  build. Either its address moved or the array is read differently; until that is
  settled, the widget path is unproven end to end. **Settled 2026-11-28:** the array
  is `base+0x4B08480` (the older constant read chunks `0` / count `0`), see
  [memory-signals.md](memory-signals.md#offsets).
- Two runs in this session ended on different heist maps with different totals
  (`$79,838` and `$16,365`), which is why only same-map snapshot pairs may be diffed.

Not established in this session: a working `level` source, a loading signal, a
validated win signal, and the truck-clock questions 1-4 above.

## Timer state machine, as v26.11.1 implements it

One `Observation` per poll (connected, map name, `win_ui_count`,
`loading_ui_count`, the heist clock `game_clock`) feeds one pure function,
`step_timer`, which returns at most one `TimerEvent`. The worker only builds the observation and logs the event; it
contains no timer logic, which is why every rule below is testable without the
game running (`cargo test`).

Four phases, `WaitingForGame`, `WaitingForStart`, `Running`, `Finished`, and three
events, `Started`, `Finished`, `Aborted`. The map name decides *when a run starts
or restarts*, never how much time it shows: the display stays the wall clock of the
run. Since the 2026-11-28 in-game log the heist clock (`RobberTruck_C.Timer`,
already read and logged) is an observation as well: it decides *whether the run is
over*, because the game stops it on the win screen, and it never drives the
displayed value.

| Detected | From | To | Display | Result | Sound |
|---|---|---|---|---|---|
| game attached, map is `MainMenu` or unknown | `WaitingForGame` | `WaitingForGame` | 00:00.000 | none | none |
| game attached inside a heist, no menu sequence seen | any idle | `WaitingForStart` | 00:00.000 | none | none |
| `MainMenu` -> `TRANSITIONAL` -> heist map, auto timer on | `WaitingForStart` | `Running` | counts from 0 | none | none |
| `TRANSITIONAL` -> heist map while running (Restart Heist) | `Running` | `Running` | back to 0 | none | none |
| `win_ui_count` reaches 1 after the run saw 0 | `Running` | `Finished` | frozen final time | target met/not | success/fail |
| the heist clock stops for 200 polls (~3 s) while `UWorld+0x5A0` keeps rising, after it ran | `Running` | `Finished` | the moment the clock stopped | target met/not | success/fail |
| map becomes `MainMenu` while running | `Running` | `Finished` | frozen final time | none | none |
| next `MainMenu` -> `TRANSITIONAL` -> heist map | `Finished` | `Running` | counts from 0 | cleared | none |
| pause menu open/closed | `Running` | `Running` | keeps counting | none | none |
| pause menu open while the heist clock is frozen by the pause | `Running` | `Running` | keeps counting | none | none |
| the heist clock frozen by the pause *and* `UWorld+0x5A0` still rising | `Running` | `Finished` (impossible on the dumps; would be a game change) | the moment the clock stopped | target met/not | success/fail |
| game process gone | idle phases | `WaitingForGame` | unchanged | unchanged | none |
| game process gone | `Running` | `Running` | keeps counting | none | none |

Rules, in the order the machine applies them:

1. **Start needs the whole travel.** A run starts only when the map goes
   `MainMenu` -> `TRANSITIONAL` -> a heist map and the automatic timer is on. The
   map seen before `TRANSITIONAL` is remembered, so attaching the tool in the
   middle of a heist leaves the phase at `WaitingForStart` instead of inventing a
   run. The heist map list is the pak list in the section above; `TRANSITIONAL` is
   the name the world reports for the transition map. **Map names unproven in
   game.**
2. **Restart Heist is the same travel, one step shorter.** From `Running`, a
   `TRANSITIONAL` followed by a heist map (never passing `MainMenu`) starts the
   run again from zero. The heist clock is never a start/restart signal (only the
   win finish reads it), so a restart cannot be confused with a backwards jump of
   a value the game rewrites.
3. **Win by the count.** `win_ui_count` is the number of spawned `WinUI_C`
   instances found by one full-array sweep of `GUObjectArray` (spawned only: a
   `Default__WinUI_C` class default never counts). It is 0 during a heist and 1 on
   the win screen, so the rule finishes a run when the count reaches 1 *after* the
   run has already seen 0 - that guards a stale win screen still up while the next
   map loads. Both signals finish, whichever comes first, and the log says which
   (`finish_reason=win_ui` or `=clock`). **Live this rule did nothing until the
   2026-11-28 fix:** the count was 0 on all 266 diagnostic lines, the win screen
   included, because of a `WBP_` class-name gate and a 512-slot window (open
   question 1).
4. **Win by the game's own clock.** The win screen stops
   `RobberTruck_C.Timer` at the final time: in the 2026-11-28 run it froze at
   110.76 - the game's `Completed in 1:50.76` - while the map stayed
   `JewelleryStore` and `match_time` kept rising. A run therefore also finishes
   when the heist clock has not advanced for `WIN_CLOCK_STALL_POLLS` = 200 running
   polls (15 ms cadence, about 3 s) *after* it advanced at least once during the
   run, **and the world is still running** - `UWorld+0x5A0` (`TimeSeconds`) rose
   since the previous poll. `+0x5A0` is the world clock that stops with a load
   *and* with a pause (the pause dumps hold it at exactly 16.7221 while
   `+0x5A4` climbs), so a frozen heist clock with a rising `+0x5A0` only happens on
   the win screen. A frozen `+0x5A0` resets the counter: in the 2026-11-28 log the
   two clocks freeze together on every load (14:08:52, 14:08:59, 14:12:02,
   14:12:20) and separate only on the win screen. The run is recorded at the
   moment the clock stopped, not when the stall was confirmed. A clock that never
   advanced cannot finish a run, so a truck parked at 0.0 (loadout room, level
   loading) is safe. The guard used `match_time` = `+0x5A4` until 2026-11-28, which
   is what finished paused runs.
   **Proven in game on 2026-11-28** for the freeze itself; the 3 s window is a
   margin over a measured 1.1 s post-load stall with a running world
   ([raw/2026-11-28-frozen-clock-vs-frozen-world.md](raw/2026-11-28-frozen-clock-vs-frozen-world.md)).
5. **Abort needs a map change.** From `Running`, the map becoming `MainMenu`
   freezes the shown time with no result and no sound. Because the check also
   requires the previous map not to be `MainMenu`, a manual start on the menu is
   not aborted by the next poll.
6. **`Finished` sticks until the next start sequence.** Leaving after a win keeps
   the result on screen; the win screen or the menu do not clear it. Only the next
   `MainMenu` -> `TRANSITIONAL` -> heist travel (or a manual start) begins a new
   run and clears the result.
7. **Pause decides nothing on its own.** No rule reads the pause menu: the display
   keeps counting while the game is paused. Since 2026-11-28 the clock rule (4)
   cannot fire on a pause either, because its world guard (`UWorld+0x5A0`) freezes
   with the pause exactly as the heist clock does (open question 4).
8. **`loading_ui_count` decides nothing.** It is counted, shown in the snapshot
   and logged, but no rule reads it. It is there to be validated: the loading
   screen is the only state the map-name machine cannot see reliably.

Manual controls go through the same functions: `manual_start` begins a run
whatever the map is, `manual_stop` applies the settings the UI passes in and
finishes with a target result, `manual_reset` returns to the idle phase and clears
the run. `auto` off only stops the automatic start; a run already going is not
killed by it.

The diagnostic log line, once per second, carries the map name, both widget counts,
the heist clock and the world clock (when readable), `finish_reason`, the legacy
widget booleans and every `debug_*` memory signal, so one recorded session answers the
questions below.

## Open questions

1. Does `win_ui_count` go 1 -> 2 on the win screen, and is 1 the baseline on the
   menu, loading and heist states? **2026-11-28: no - it read 0 on all 266 lines
   of the session, win screen included** ([raw/2026-11-28-win-screen-clock-freeze.md](raw/2026-11-28-win-screen-clock-freeze.md)).
   **Answered 2026-11-28:** both guesses were right, and both are needed. The
   `WBP_` gate matches no class at all in this build (0 classes contain `WBP_` in
   five dumps; the classes are `WinUI_C`, `MainMenuUI_C`, `PauseMenu_C`, ...), and
   `WIDGET_TAIL_SCAN = 512` only reaches the last 512 slots while the spawned
   instances sit 1547-3778 slots before the end (the win-screen `WinUI_C` was at
   tail offset 2422 and 3451 in the two win dumps).
   ([raw/2026-11-28-pause-dumps-widget-count-and-win-text.md](raw/2026-11-28-pause-dumps-widget-count-and-win-text.md))
   **Implemented 2026-11-28:** the `WBP_` gate is gone and the count comes from a
   full-array sweep of spawned instances, so the semantics the dumps show (0 in a
   heist, 1 on the win screen) are what the machine now runs on. Pending live
   confirmation: the next win has to show `win_ui=1` in the diagnostic line.
2. Does `loading_ui_count` identify the loading screen, and with what baseline?
3. Does the map name read `MainMenu` and `TRANSITIONAL` exactly, and does the
   transition stay visible long enough for a 15 ms poll? A restart that skips
   `TRANSITIONAL` entirely would be missed.
4. Does `RobberTruck_C.Timer` stop while the pause menu is open? **Yes, it does** -
   and so does `UWorld.TimeSeconds`, while `UnpausedTimeSeconds` keeps rising
   (2026-11-28 pause.bin vs pause2.bin, 4 min 35 s apart, identical clock bytes).
   So the clock rule (4) *does* finish a paused run the same way it finishes a won
   one; that is the false-finish bug in v26.11.1, not an open question.
   **Fixed 2026-11-28:** the world guard reads `+0x5A0` instead of `+0x5A4`, and the
   replay test `timer::tests::a_pause_does_not_finish_the_run` encodes the two dumps
   (`+0x5A0` frozen, `+0x5A4` rising, no finish). Pending live confirmation: 10 s of
   pause mid-heist must not finish the run.
5. Are `WinUI_C` / `PauseMenu_C` / `MainMenuUI_C` created per use or kept alive?

Questions 1-5 are answered by the diagnostic log described in
[memory-signals.md](memory-signals.md#diagnostics).
