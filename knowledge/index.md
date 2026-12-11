# Knowledge index

One-line catalog of every page in the wiki. If you add, merge, or retire a page,
update this file in the same change. Pages are plain Markdown and link to each
other with relative paths. The schema for all of this is
described in the repository root `README.md`.

## Signal status (high level)

| Signal | Status | Notes |
| --- | --- | --- |
| `GWorld` | FOUND | stable pointer in `read_game_data()` |
| `game-clock` | FOUND (decision) | heist clock read from `RobberTruck_C.Timer`. It still times nothing (the display is the wall clock), but since 2026-11-28 it finishes the run: the win screen stops it at the final time, and a run ends after 200 polls (~3 s) without an increase once the clock has run, while the world clock `UWorld+0x5A0` still rises (a frozen world means a load or a pause, not a win). Proven in game for the win freeze. Pause is **safe since the 2026-11-28 fix**: the guard reads `+0x5A0`, which the pause freezes exactly like the heist clock (the 2026-11-28 pause dumps), so a paused run no longer finishes; the old guard read `+0x5A4`, which rises during a pause. Not yet confirmed in game. |
| `phase` | FOUND | `TimerPhase::{WaitingForGame, WaitingForStart, Running, Finished}` |
| `map-name` | FOUND | resolved via `resolve_map_name()`, returns "TRANSITIONAL" when unavailable; the seven dumps resolve `MainMenu`, `JewelleryStore` and `Map_Harbour` |
| `world role` (host/client) | UNPROVEN | `UWorld+0x118` = `AuthorityGameMode` and `[[UWorld+0x120]+0x238]` = `PlayerArray` (`Num=1`, `Max=4` in all seven single-player dumps). GameMode is server-only in UE, but no client session has been captured, so host/client must not be shown yet. Needs one `client_heist` and one `host_heist` dump (`raw/2026-11-28-world-role-signals.md`). |
| `Win UI` | WIRED, live-unconfirmed | `win_ui_count` from a full-array sweep of `GUObjectArray` (spawned `WinUI_C` instances only, `Default__` excluded), refreshed at most once per second by one pass spread over 8 polls. The count reads 0 during a heist and 1 on the win screen (the 2026-11-28 dumps), and a run finishes when it reaches 1 after the run saw 0, or on the clock rule, whichever comes first (`finish_reason` in the log). The 2026-11-28 zero is explained: the old scan gated on a `WBP_` prefix that no class of this build has, and a 512-slot tail window that misses instances sitting 1547-3778 slots before the end. Both are gone; the live count is pending the user's next win. |
| `Loading UI` | WIRED (diagnostic only) | `loading_ui_count` from the same sweep, in the snapshot and the once-per-second log; no timer rule reads it. No 2026-11-28 dump holds a spawned `LoadingUI_C` (0 in all five states). Historical 1.7.1 capture observed LS_LoadingScreen in other states (weak/non-deciding). |
| `Wins` | FOUND (clock) | 2026-11-28 in-game: the run won at 1:50.76, the count stayed 0 and the clock froze at 110.76 - the finish fires on the frozen clock (3 s window, `+0x5A0` world guard) and, since the count fix, also on `win_ui_count` 0 -> 1, whichever comes first. See `raw/2026-11-28-win-screen-clock-freeze.md` and `raw/2026-11-28-frozen-clock-vs-frozen-world.md`. |

## Dumps

| Dump file | Size | Content |
| --- | --- | --- |
| `raw/2026-11-27-name-pool-acceptance.md` | 1285 | name-pool acceptance test |
| `raw/2026-11-28-name-pool-acceptance.md` | (generated) |  |
| `raw/2026-11-28-win-screen-clock-freeze.md` | 11360 | live win moment: the clock freezes at 110.76 while `win_ui` stays 0 |
| `raw/2026-11-28-frozen-clock-vs-frozen-world.md` | 5516 | repeated clock samples: loads freeze clock + match clock together, only the win screen separates them |
| `raw/2026-11-28-world-role-signals.md` | 5487 | `UWorld` field map (`0x30` level, `0x38` net driver, `0x118` GameMode, `0x120` GameState, `0x180` game instance), `GameState+0x238` `PlayerArray` per dump, map names per dump, what a host/client signal still needs |
| `raw/2026-11-28-pause-dumps-widget-count-and-win-text.md` | 8771 | pause.bin/pause2.bin: heist clock and `+0x5A0` frozen, `+0x5A4` rising; widget instances and tail offsets; `WBP_` gate matches nothing; `Completed in` only formatted on the win; running-vs-win field diffs |

## Signals

- [memory-signals.md](memory-signals.md) - Every value the tool reads out of the game process: GWorld, world-name pointer, game timers, AHUD, player pawn, and the LVL_07 objective. Includes the offsets, how to validate them, and Win/loss detection signals.

## Log

[log.md](log.md) - append-only record of every ingest, query and lint.
