# Memory signals

Every value the tool reads out of `OAR-Win64-Shipping.exe`, where the offset came
from, and how much it can be trusted. Nothing here is independently derived yet:
the offsets are constants in `src/memory.rs` / `src/timer.rs` inherited from the
tool's earlier work, so they are **unproven** until the diagnostic log shows them
tracking the real game.

Related: [game-states.md](game-states.md), [failed-approaches.md](failed-approaches.md),
[tooling.md](tooling.md).

## Live status, 2026-11-27

Live probe against the installed build (exe mtime 2026-11-25) plus five full-memory
snapshots. Evidence:
[raw/2026-11-27-live-chain-validation.md](raw/2026-11-27-live-chain-validation.md).

The four chains used by the upstream autosplitter
(`lionelthemenace/OAR-Autosplitter`, last commit 2025-04-08 - the user's file is
byte-identical) are **dead for this build**. Every static resolves to a table or a
zero-filled block, and on the end-heist result screen - where `endHeist` must read
non-zero - all four chains still read zero or garbage under all four dereference
interpretations (S1 read-then-deref, S2 read-then-add for every offset, S3
add-then-deref for the last, and flat `base+static+sum(offsets)`):

| Chain | Static (RVA) | Offsets | Live status |
|---|---|---|---|
| `loadingEnded` | `0x04C1A5C8` | `0x10, 0x8, 0x558` | **dead** - static points into a table, chain reads garbage (`0x55207889481875E1`) |
| `level` | `0x04C1FAF0` | `0x58, 0x30, 0xF8, 0x14` | **dead** - hop fails, never yields a name |
| `endTutorial` | `0x04A49230` | `0x0, 0x1D0` | **dead** - static and flat target zero in menu and on the win screen |
| `endHeist` | `0x04A572B8` | `0xA98` | **dead** - static and flat target zero on the win screen (96 zero bytes around the static) |

Two more inherited globals are stale: the name pool at `base+0x04ACE890` contains
no `None`/`ByteProperty` entry in any documented header encoding (0 hits over all
readable memory), and `GUObjectArray` at `base+0x04B0ABC0` reads chunks `0`, count
`0`. So `read_fname_string` and the object-array scan cannot work on this build as
written. `GWorld` (`base+0x04C52570`) still resolves to a plausible world with a
persistent level, but `GameState` at `+0x120` reads 0, so it stays **unproven**.

No re-derived chain is validated. A same-map snapshot pair gives 113 byte `0 -> 1`
flags between the truck and the win screen; two of them have module-side parents
(`0x4B05388` with a negative offset, `0x46ABFC0`/`0x4B086D0`/`0x4B177C0` with
`+0xA10`/`+0xB90`/`+0x890`), but their semantics were never confirmed in game and
negative offsets do not fit the ASL chain shape.

## Proven globals, 2026-11-27 (dumps only)

Evidence:
[raw/2026-11-27-offline-globals-and-chains.md](raw/2026-11-27-offline-globals-and-chains.md).
Derived and validated against five full-memory snapshots; **nothing here was
confirmed in game**, and no live process existed during this pass.

| Global | RVA from module base | Proven shape | Status |
|---|---|---|---|
| `FNamePool` (`GNames`) | `0x4ACC140`; `Blocks[]` at `0x4ACC150` | `[+0x08]` `CurrentBlock` = 39, `[+0x0C]` byte cursor, `[+0x10]` 40 non-null 64 KB block pointers; entry `[u16 header][bytes][pad2]`, `len = header >> 6`, `bIsWide = header & 1`; **`id = (block << 16) \| (byteOffset >> 1)`** | **proven** - 58,918 names walked, `None`/`ByteProperty`/`Class`/`Object` all byte-checked |
| `GUObjectArray` | `0x4B08480`; `ObjectItems` at `0x4B08490` | `+0x10` item array, `+0x20` `MaxElements` 2,162,688, `+0x24` `NumElements` 53,377, `+0x28` `MaxChunks` 33, `+0x2C` `NumChunks` 1; chunk 0 at `0x2436B650008`; item = 24 B `[Object*][flags][ClusterRoot][Serial][pad]` | **proven** - 37,781 live objects in `menu2` and 51,991 in `gameplay`, each with `InternalIndex` == item slot |
| `GWorld` | `0x4C4FE30` | `UWorld*` - the only `.data` slot equal to the live world in every snapshot | **proven** - resolves to `MainMenu`, `JewelleryStore`, a transitional world and `JewelleryStore` in the four snapshots |

### Chains (ASL shape) and per-dump validation

`[[base+0xRVA] + 0xAA]` = read a pointer at `base+0xRVA`, add `0xAA`, read there.

| Signal | Chain | `menu2` | `gameplay` | `endheist` | `end2` | Status |
|---|---|---|---|---|---|---|
| world / level (map) name | `[[base+0x4C4FE30] + 0x18]` -> name pool | `MainMenu` | `JewelleryStore` | no name (id fails the format check) | `JewelleryStore` | **validated on three dumps**; unproven in game |
| win screen | none - object-array scan for a second `WinUI_C` instance | 1 instance = no | 1 instance = no | 2 instances = yes | 2 instances = yes | **signal proven on two end-state dumps**; not a chain |
| loading in progress | none | - | - | - | - | **unproven** - no snapshot was taken during a load |
| level object | none | - | - | - | - | `UWorld::PersistentLevel` offset not located; level reached only through the graph |

The map-name chain needs the pool walk, not just the pointer: take `block = id >> 16`,
`byteOffset = 2 * (id & 0xFFFF)`, read the block base from `base+0x4ACC150 + block*8`,
then `length = header >> 6` at `block + byteOffset`. Ids with bit 15 set are not pool
ids and must be rejected instead of decoded.

`gameplay` and `end2` are the same session, world and level, and differ only by the
win widget - that pair is the clean A/B test for the win signal.

### Contradictions with the notes above (both kept visible)

- The name pool is **not** `base+0x04ACE890`; that address holds no `None` entry under
  any encoding. The pool is `base+0x4ACC140` (proven by decoding).
- `GUObjectArray` is **not** `base+0x04B0ABC0`; that address reads chunks `0`, count
  `0`. It is `base+0x4B08480` (proven by 37,781 coherent objects).
- `GWorld` is **not** the old `base+0x04C52570` candidate: that static points at
  `0x2437A1C0F60`, a `UFunction` whose class is the `Function` UClass. The proven
  world static is `base+0x4C4FE30`.
- The earlier scan that reported `RobberTruck`, `MainMenuUI_C` and `PauseMenu_C`
  **absent** from the pool searched `base+0x04ACE890`, which is not the pool. At
  `base+0x4ACC140` they are present as `RobberTruck_C`, `MainMenuUI`, `PauseMenu`
  (evidence: [raw/2026-11-27-name-pool-acceptance.md](raw/2026-11-27-name-pool-acceptance.md)).
- The four autosplitter statics stay **dead**; none of them points at anything this
  pass proved (see [raw/2026-11-27-live-chain-validation.md](raw/2026-11-27-live-chain-validation.md)).
- `ULevel+0x98` actors, `ULevel+0xA0` count, `GameState+0x120`, `GameInstance+0x180`
  and the `PlayerController`/`Pawn` offsets were **not** re-checked in this pass and
  remain unproven.

## Reading primitives

- Process attach by image name `OAR-Win64-Shipping.exe` plus module base from a
  Toolhelp32 snapshot.
- `ReadProcessMemory` / `WriteProcessMemory` on an `OpenProcess` handle with
  `PROCESS_VM_READ | PROCESS_VM_WRITE | PROCESS_VM_OPERATION | PROCESS_QUERY_INFORMATION`.
- `FName` resolution: a name id is read as a `u32`, the string is looked up in the
  engine name pool (`GNames` chunks) by `read_fname_string`. **Fails on the installed
  build as written** - the pool it targets does not exist, so every lookup returns
  nothing (*Live status*). Superseded: the pool is at `base+0x4ACC140` with the id
  packing above (*Proven globals*).
- Unreal `FTimespan` is 100 ns ticks (`10_000_000` per second), signed 64-bit.
  `timespan_ticks_to_seconds` rejects negative values and anything above 24 h so a
  wrong pointer cannot put garbage on the overlay.

## Offsets

| Purpose | Address | Value type | Provenance | Reliability |
|---|---|---|---|---|
| Engine world | `base + 0x04C52570` (with fallbacks in `get_gworld_ptr`) | `UWorld*` | code constant | **disproved** - that static points at a `UFunction`; the proven `GWorld` is `base+0x4C4FE30` |
| Persistent level | `GWorld + 0x30` | `ULevel*` | UE4 layout | unproven |
| Actors array | `ULevel + 0x98` | `AActor**` | UE4 layout | unproven |
| Actor count | `ULevel + 0xA0` | `i32` | UE4 layout | unproven |
| Actor name | `actor + 0x18` | `FName` id | UE4 `UObject` layout | unproven |
| Object class | `actor + 0x10` | `UClass*` | UE4 `UObject` layout | unproven |
| Object flags | `actor + 0x8` | `u32` | UE4 `UObject` layout | unproven |
| Game state | `GWorld + 0x120` | `AGameStateBase*` | code constant | unproven |
| Game instance | `GWorld + 0x180` | `UGameInstance*` | code constant | unproven |
| Local player | `GameInstance + 0x38` → `[0] + 0x30` | `APlayerController*` | code constant | unproven |
| Pawn | `PlayerController + 0x2A0` (fallback `+0x260`) | `APawn*` | code constant | unproven |
| Heist clock | `RobberTruck_C + 0x420` | `FTimespan` (i64) | code constant | unproven, but the truck class and the property are proven |
| World clock (run guard) | `UWorld + 0x5A0` | `f32` `TimeSeconds` | code constant | **proven 2026-11-28:** frozen at 16.7221 in both pause dumps, rises on the win screen |
| World unpaused clock (log only) | `UWorld + 0x5A4` | `f32` `UnpausedTimeSeconds` | code constant | **proven 2026-11-28:** rises during a pause (142.2523 -> 248.9388), never a run guard |
| Global object array | `base + 0x04B0ABC0` | `FUObjectArray` | code constant | **disproved** - reads chunks `0`, count `0`; the proven array is `base+0x4B08480` |
| Object chunks | `GUObjectArray + 0x10` | `FUObjectItem**` | UE4 layout | unproven |
| Object count | `GUObjectArray + 0x24` | `i32` | UE4 layout | unproven |
| Object item stride | `24` bytes | `FUObjectItem` | UE4.27 layout | unproven |

`UObject` header layout is the usual UE4 one: vtable at `+0x0`, flags at `+0x8`,
class at `+0x10`, name at `+0x18`, outer at `+0x20`. `RF_ClassDefaultObject` is
`0x10` and `RF_ArchetypeObject` is `0x20`. The widget sweep does not read flags at
all: it excludes a class default by object name (`Default__WinUI_C`), which needs
the same one name read and cannot be confused with a real instance.

## The heist clock is real, the address is not proven

The pak proves the design: `/Game/BP/Player/RobberTruck` declares a `Timer`
property (`Timespan`), accumulates it with `Add_TimespanTimespan`, stops it with
`StopTimer`, pauses it with `K2_PauseTimer`, and mirrors it to a `Clock1`
`TextRenderComponent` and to `HUDUI` (which calls `BreakTimespan` for
days/hours/minutes/seconds/milliseconds). So the game does have its own heist
clock and the HUD shows it. **Proven.**

**Proven in game (2026-11-28):** the value at `RobberTruck_C + 0x420` is that clock.
It tracked the run - `Some(110.27)` at 01:50.386 of the run - and then stopped dead
at `Some(110.76)`, exactly the game's `Completed in 1:50.76`, while `match_time`
kept rising. The win screen therefore freezes it at the final time, which is what
makes it a win signal
([raw/2026-11-28-win-screen-clock-freeze.md](raw/2026-11-28-win-screen-clock-freeze.md)).
**Proven 2026-11-28:** it does stop while the pause menu is open. Two dumps of the
same paused heist, 4 min 35 s apart, have the same `RobberTruck_C+0x420` value to the
bit (122667904 ticks = 12.2667904 s); the same dumps show `UWorld+0x5A0`
(`TimeSeconds`) frozen at 16.7221 while `+0x5A4` (`UnpausedTimeSeconds`) climbs
142.2523 -> 248.9388. So a paused world looks exactly like a won one to the clock
rule below, and `match_time` must not be read from `+0x5A4` if the rule is to be
pause-safe ([raw/2026-11-28-pause-dumps-widget-count-and-win-text.md](raw/2026-11-28-pause-dumps-widget-count-and-win-text.md)).

## Widget classes as state signals

The UI states are widgets, and a widget instance is an object in the global object
array, so it can be found by name without touching the level:

| Widget class | Asset | State it means |
|---|---|---|
| `HUDUI_C` | `/Game/UI/HUDUI` | mission active |
| `PauseMenu_C` | `/Game/UI/PauseMenu` | pause open |
| `WinUI_C` | `/Game/UI/Menu/WinUI` | win screen |
| `MainMenuUI_C` | `/Game/UI/Menu/MainMenuUI` | main menu |
| `GameOverUI_C` | `/Game/UI/GameOverUI` | death / failure screen |
| `WaitToLeaveUI_C` | `/Game/UI/WaitToLeaveUI` | extraction prompt in the truck |
| `LoadingImageUI_C` | `/Game/UI/Menu/LoadingImageUI` | loading |

**Proven:** the classes exist in the pak, and `WinUI_C` / `MainMenuUI_C` are created
per use - a running heist dump has only `Default__WinUI_C`, both win dumps have one
spawned `WinUI_C` instance. **Exception:** `PauseMenu_C` had a spawned instance in a
running, unpaused heist, so its presence does not mean the pause menu is visible and
the timer does not use it as one. The scan therefore treats *presence of a spawned
instance* as "the screen exists".

### The full-array sweep (2026-11-28)

Until 2026-11-28 the scan had two defects, both proven from the dumps: it dropped
every object whose class name did not start with `WBP_` (no class of this build has
that prefix, so the count could never leave 0), and it read only the last
`WIDGET_TAIL_SCAN = 512` objects of the array, while the spawned instances sit
1547-3778 slots before the end (win-screen `WinUI_C` at tail offsets 2422 and 3451,
main-menu `MainMenuUI_C` at 3778, running-heist `PauseMenu_C` at 1547).
([raw/2026-11-28-pause-dumps-widget-count-and-win-text.md](raw/2026-11-28-pause-dumps-widget-count-and-win-text.md))

One **sweep** now walks every element of `GUObjectArray` (52,947 elements in the
2026-11-28 live process; the walk is capped at 250,000 so a corrupt count cannot stall
the worker) and keeps the spawned instances of these families:

- `WinUI_C` (also the tutorial variant) -> `win_ui_count`,
- `LoadingImageUI_C` / `LS_*` / fade / transition -> `loading_ui_count`,
- `PauseMenu_C`, `MainMenuUI_C`, `HUDUI_C`, `GameOverUI_C` -> booleans in the snapshot.

What makes an object a spawned instance of a family:

- its class pointer at `+0x10` is a real pointer and is not the object itself;
- the **class name** (FName at `class + 0x18`, resolved through the name pool) is the
  family name - a spawned instance's class is `WinUI_C`, while the class object itself
  has the class `WidgetBlueprintGeneratedClass`, so the class object cannot be
  mistaken for an instance;
- its **object name** does not start with `Default__`, which is what a class default
  object (`Default__WinUI_C`) is called.

Counts are spawned instances only: `win_ui_count` is 0 during a heist and 1 on the win
screen (one spawned `WinUI_C` in both win dumps, index 50955 / 49926), never 2.

The cost of one pass, measured against the running game (release build, 2026-11-28,
51,849 registered objects): the item walk is 7 bulk reads of 192 KB, the class
pointers need 10,221 reads because they are grouped per 4 KB page of object memory
rather than one read per object (9,435 pages in the dumps' state), and the class names
of 3,704 distinct classes are decoded once per process. Measured whole pass: 135-185 ms
(median 150 ms over twelve consecutive passes), 140-250 ms under heavier machine load.
It therefore runs at most **once per second**, spread over `WIDGET_SWEEP_CHUNKS = 8`
polls, so one poll pays at most one chunk (measured worst poll 26-30 ms, typical chunk
5-20 ms; the poll that also walks the item array is the expensive one). Between
sweeps the 15 ms poll only re-reads the cached instances - 2 reads each, ~0.04 ms per
poll for 4 instances - and drops a cached slot whose array item no longer holds the
object.

A sweep result is swapped in only when the sweep completes, so a poll never sees half
a pass. A new widget is therefore visible within about one second, which is why the
finish timestamp falls back to the moment the heist clock froze when that already
happened (see the clock rule below).
### The win-screen text is state-dependent, but not a signal

`Completed in\r\n<time>` (UTF-16, the run's real time, e.g. `1:18,20` / `4:15,90`)
exists only in the two win dumps. A running heist, the main menu and the pause have
only the static templates (`Completed in \r\n01:23`, three of them). The buffer
address changes every run (0x2430E96C2E0 vs 0x2432DC58560), it is referenced from a
text-cache record table rather than from a `UObject` property, and no chain from
`GWorld`, the GameState or the win widget to it was found. The `TextBlock` objects
(296-299 per dump) exist in every state, so their presence means nothing. The text is
therefore not a live-checkable win signal.
([raw/2026-11-28-pause-dumps-widget-count-and-win-text.md](raw/2026-11-28-pause-dumps-widget-count-and-win-text.md))

## Diagnostics

The worker logs to `%APPDATA%\nzconfig\nztool.log`. Every state transition is
logged with a `OAR Timer:` prefix, and a periodic snapshot line carries the whole
observation vector:

```
OAR Timer diag: phase=Running elapsed=02:14.317 source=game-clock last_finished=- finish_reason=- level=Small_Bank clock=134.32 world_time=145.20 match_time=145.82 win_ui=0 loading_ui=0 truck=1 hud=1 win=0 pause=0 menu=0 over=0
```

`source` is `game-clock` while the truck clock is the time source and
`wall-clock` after the run switched to wall time (the clock never appeared, or it
stopped moving for 6 s during a live unpaused run).

With that line in the log, each open question in
[game-states.md](game-states.md#open-questions) can be answered from a recorded
session instead of guesswork.


## Win_ / Loading UI widget counts (wired 2026-11-28)

| Field | Source | Notes | Status |
| --- | --- | --- | --- |
| \`win_ui_count\` | \`OarMemoryReader::read_ui_widget_counts\` (full-array sweep, see above), exposed via \`win_ui_count(&UiWidgetCounts)\` | Count of spawned \`WinUI_C\` instances, 0 in a heist and 1 on the win screen. Wired into \`read_game_data()\` -> \`GameMemoryData.win_ui_count\` -> \`Observation.win_ui_count\` -> \`step_timer\` and the once-per-second diag log. Since 2026-11-28 the machine finishes a run when the count reaches 1 after the run has seen 0 (the stale-screen guard), or when the clock rule fires, whichever comes first; \`finish_reason\` in the log says which. **The semantics are dump-proven, the live count is not yet confirmed** - every diag line of the 2026-11-28 session read 0 because of the two scan defects fixed that day. Historical 1.7.1/33.2 MB capture dumped 69 entities with 0 Win_* before the process vanished. | WIRED after the 2026-11-28 fix; live count pending the user\'s next win |
| \`loading_ui_count\` | \`OarMemoryReader::read_ui_widget_counts\` (same sweep), exposed via \`loading_ui_count(&UiWidgetCounts)\` | Count of spawned Loading/LS_*/fade/transition UI widget instances. Wired into \`read_game_data()\` -> \`GameMemoryData.loading_ui_count\` -> \`Observation.loading_ui_count\` -> diag log and snapshot. No timer rule reads it in v26.11.1: it is there to be validated at the first loading screen. No dump of 2026-11-28 holds a spawned \`LoadingUI_C\`, so the count there is 0 in all five states. Historical 1.7.1 capture observed LS_LoadingScreen present in other states (weak/non-deciding). | WIRED (diagnostic only); baseline unproven in game |

## The heist clock finishes the run (2026-11-28)

`game_elapsed` (`RobberTruck_C.Timer`) is now an `Observation` field,
`game_clock`, and `step_timer` ends a run when it stops advancing: 200
consecutive running polls (the worker polls every 15 ms while a run is live, so
about 3 s) without an increase, after the clock advanced at least once in that run
and while the world clock `UWorld+0x5A0` (`Observation.world_time`) keeps rising.
`+0x5A0` is the world guard: a load and a pause freeze it together with the heist
clock, so only a frozen heist clock in a *running* world counts. The run is recorded
at the moment the clock last advanced, so a finish confirmed 3 s late still shows the
time the game itself stopped at.

**Fixed 2026-11-28:** the guard read `+0x5A4` (`UnpausedTimeSeconds`, still exposed
as `Observation.match_time` for the log) until that day, and `+0x5A4` keeps rising
while the game is paused - which finished a paused heist as a win (see the pause
section of [game-states.md](game-states.md)). The two pause dumps prove the pair:
`+0x5A0` frozen at 16.7221, `+0x5A4` 142.2523 -> 248.9388 over 4 min 35 s
([raw/2026-11-28-pause-dumps-widget-count-and-win-text.md](raw/2026-11-28-pause-dumps-widget-count-and-win-text.md)).
Both finish paths log `finish_reason` (`clock` or `win_ui`), and a win-screen finish
stamps the run at the freeze instant when the clock had already stopped, so the ~1 s
widget-sweep latency does not move the recorded time.

- **Proven:** the 2026-11-28 run froze at `Some(110.76)` from 14:10:54.661 to
  14:11:02.428 with `win_ui=0` on every line, and the game showed
  `Completed in 1:50.76`.
- **Why 3 s and why the world guard:** the same log shows the two clocks freezing
  together on every load (14:08:52, 14:08:59, 14:12:02, 14:12:20) and one post-load
  stall of about 1.1 s at 14:12:04 with the world running again. A 1.4 s window
  would have ended that live run
  ([raw/2026-11-28-frozen-clock-vs-frozen-world.md](raw/2026-11-28-frozen-clock-vs-frozen-world.md)).
- A clock that never advanced cannot finish a run, so a truck parked at 0.0
  (loadout room, level loading) never ends one.
- A hitch shorter than the window, or a clock that resumes, resets the count and
  does not finish the run.
- The replay tests are
  `timer::tests::the_logged_win_moment_finishes_on_the_frozen_heist_clock` (the
  logged win moment) and `timer::tests::a_pause_does_not_finish_the_run` (the two
  pause dumps: heist clock frozen, `+0x5A0` frozen, `+0x5A4` rising, no finish).

Pause is no longer the open edge: the guard clocks were chosen so that a paused
heist can never satisfy both halves of the rule (open question 4 in
[game-states.md](game-states.md#open-questions) is answered).

## Map / level name resolution

The tool reads the current world/map name from the running process memory. The
resolution order follows `src/timer.rs::map_name()`, and it matches the in-game
display that shows `map=...`:

1. **GWorld null check** – if the resolved `GWorld` address is <= 0x10000, the
   map name is considered unavailable → **TRANSITIONAL**.
2. **Read PersistentLevel** – from `GWorld + 0x30`. If valid, read the
   `FName` id at `level + 0x18` and resolve it via the FName pool. If the
   resolved string is a **real map name** (non-empty, not `"None"`, not
   `"PersistentLevel"`), use it.
3. **Try outer** – if step 2 did not yield a real map name, read the outer
   `UObject*` at `level + 0x20`, read its `FName` id at `outer + 0x18`,
   resolve, and if real use it.
4. **Fallback via GWorld** – read `u32` at `GWorld + 0x18` as an `FName`
   id; resolve via pool if real.
5. **Normalize** – strip any trailing path after `/` and trim whitespace.
   If the normalized string fails the “real name” test → **TRANSITIONAL**.

This logic is implemented in `fn map_name(h, base, gworld)`, `fn normalize_map_name`,
and `fn is_real_map_name` of `src/timer.rs`.

See also: [Lua dumper / live UE object inspection](tooling.md#lua-dumper--live-ue-object-inspection-current-inspection-workflow-for-maplevel-name) for a complementary inspection method using a Lua-capable dumper tool, documented from the Rust implementation and UE4.27 in-memory layout facts recorded in `raw/2026-11-27-name-pool-acceptance.md` and the layout notes in this file.

Diagnostic log (once per second, \`OAR Timer diag\`): \`phase\`, the displayed value, the last finished value, \`map=<name|TRANSITIONAL> win_ui={} loading_ui={}\` via \`Observation::diag()\`, then the heist clock, the legacy widget booleans (truck/hud/win/pause/menu/game-over) and every \`debug_*\` memory signal. One recorded session therefore answers both the map and the count questions.

### Map names seen in the dumps (2026-11-28 re-check)

Re-reading the seven full-memory dumps with the shipped chain gives a real map
name in every captured state: `MainMenu` (both menu dumps), `JewelleryStore`
(heist, win screen, both pause dumps) and `Map_Harbour` (end of a Harbour
heist). In every dump the PersistentLevel object is named `PersistentLevel`
(rejected by `is_real_map_name`), so steps 3 and 4 of the chain above are what
produce the name. The `TRANSITIONAL` branch is the not-yet-captured case: no
dump was taken during a level load.

Display names ("Jewellery Store", "Main Menu") do **not** exist in the game's
code or in the timer: `level_name` carries the raw map name only, so anything
that needs a human-readable map name has to map it. The Discord presence
(`src/discord.rs`) does exactly that with a small table plus a word-splitting
fallback for unknown identifiers; the timer card still shows the raw name.

## World role: host vs client (unproven, 2026-11-28)

Evidence: [raw/2026-11-28-world-role-signals.md](raw/2026-11-28-world-role-signals.md).

**Proven from the dumps** (all seven, all single-player):

- `UWorld + 0x118` is `AuthorityGameMode`: `MainMenuGM_C` in the menu,
  `RobberGM_C` in the JewelleryStore dumps, `RobberGM_Rain_C` in `endheist`.
- `UWorld + 0x120` is the GameState (`GameStateBase` in the menu,
  `RobberGameState_C` in the heist dumps); this confirms the previously
  unproven `GWorld + 0x120` read.
- `GameState + 0x238` is `PlayerArray`: a `TArray<APlayerState*>`, `Num = 1`
  and `Max = 4` in every dump, first element `PlayerState` or
  `RobberPlayerState_C`. The offset is the same in the base `GameStateBase`
  and in the BP `RobberGameState_C`.
- `UWorld + 0x180` is the GameInstance (`RobberGI_C`).

**Unproven**: that the GameMode pointer is null on a client (the UE invariant
is that `AGameModeBase` exists only on the authority, but no client session has
ever been captured), that `PlayerArray.Num` counts the lobby with two or more
players, and the offset of `UWorld::NetMode` (every candidate reads 0 in these
standalone dumps, so there is no value diff that would locate it).

**Trap**: a `SteamNetDriver` object is present even in the main-menu dumps
(`UWorld + 0x38`), so "a net driver exists" must not be read as "in a
multiplayer session".

**What settles it**: one `client_heist` dump (joined someone else's heist) and
one `host_heist` dump (hosting with a second player), then read `[GWorld +
0x118]` and `[[GWorld + 0x120] + 0x238].Num` in both. Expected: client ->
GameMode 0 and `Num >= 2`; host -> GameMode non-zero and `Num >= 2`. Until
then, host/client must not be shown to the user.
