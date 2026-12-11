# 2026-11-28 pause dumps: what pause freezes, why the widget scan reads 0, where the win text lives

Evidence captured on the running build (game version 26.11.x, `OAR-Win64-Shipping.exe`),
processed offline with the same object-array / FNamePool walk the tool uses
(`GUObjectArray` `base+0x4B08480`, chunk table `+0x10`, `NumElements` `+0x24`,
65536 slots per chunk, stride 24; `FNamePool` `base+0x4ACC140`, `Blocks[]` at `+0x10`;
`GWorld` `base+0x4C4FE30`). No game code was run for this; the tool was not attached.

## Dumps used

| dump | captured | map | objects | GWorld |
|---|---|---|---|---|
| gameplay.bin | 2026-11-27 21:50:23 | JewelleryStore | 53377 | 0x24301C47120 |
| endheist.bin | 2026-11-27 20:47:26 | Map_Harbour | 53377 | (win screen) |
| end2.bin | 2026-11-27 21:55:09 | JewelleryStore | 53377 | 0x24301C47120 |
| menu2.bin | 2026-11-27 22:05:39 | MainMenu | 53377 | - |
| pause.bin | 2026-11-28 15:01:28 | JewelleryStore | 52947 | 0x20706C0A8B0 |
| pause2.bin | 2026-11-28 15:06:03 | JewelleryStore | 52947 | 0x20706C0A8B0 |

gameplay.bin and end2.bin are the same session (identical GWorld and GameState
pointers, 0x24301C47120 / 0x2430B9A2C40), 5 minutes apart, so they are the clean A/B
pair for "running" vs "win screen". pause.bin and pause2.bin are the same paused
session, 4 min 35 s apart.

## 1. Pause: which clocks move

```
pause.bin  15:01:28  TimeSeconds(UWorld+0x5A0)=16.7221  UnpausedTimeSeconds(+0x5A4)=142.2523
                    GameState+0x24C=16.6420
                    RobberTruck_C 0x207039A84D0 +0x420 i64=122667904 ticks = 12.2667904 s
pause2.bin 15:06:03  TimeSeconds(+0x5A0)=16.7221  UnpausedTimeSeconds(+0x5A4)=248.9388
                    GameState+0x24C=16.6420
                    RobberTruck_C 0x207039A84D0 +0x420 i64=122667904 ticks = 12.2667904 s
```

* `UWorld+0x5A0` (TimeSeconds) is **identical** to the last bit across 275 s of pause: the
  world is not ticking, this is a real engine pause, not just an open menu.
* `UWorld+0x5A4` (UnpausedTimeSeconds) **advances** while paused, here by +106.6865 s.
  It does not track wall time one-to-one (the engine throttles the paused tick loop),
  but it rises monotonically, which is all the timer's world-running guard tests.
* `RobberTruck_C+0x420` (the heist clock the tool shows) is **frozen** at 12.2667904 s;
  the whole `+0x400..+0x440` window is byte-identical in both dumps.

Consequence for v26.11.1: `read_game_data` prefers `+0x5A4` for `match_time`, so while
paused `match_time` keeps rising and `track_game_clock`'s "world still running" test
passes. The heist clock is frozen, so after 200 polls (~3 s) the clock rule fires
`finish_run(Win, ...)` with the frozen 12.27 s as the final time. A paused run is
finished as a win by construction. (Not observed live: the tool was not running on
2026-11-28 after 14:12; this is dump evidence plus the rule as written.)

## 2. Widget instances and `WIDGET_TAIL_SCAN`

Spawned (non-`Default__`) instances of the UI widget classes in each dump, with the
distance from the end of the object array:

| dump | instance | index | objects | tail offset |
|---|---|---|---|---|
| endheist | `WinUI_C` | 50955 | 53377 | 2422 |
| end2 | `WinUI_C` | 49926 | 53377 | 3451 |
| menu2 | `MainMenuUI_C` | 49599 | 53377 | 3778 |
| gameplay | `PauseMenu_C` | 51830 | 53377 | 1547 |
| pause | `PauseMenu_C` | 52921 | 52947 | 26 |

Classes whose name contains `WBP_`, counted over every object in each dump:

```
endheist  num=53377  WBP_classes=0  instances=[('WinUI_C', 50955, 2422)]
end2      num=53377  WBP_classes=0  instances=[('WinUI_C', 49926, 3451)]
pause     num=52947  WBP_classes=0  instances=[('PauseMenu_C', 52921, 26)]
gameplay  num=53377  WBP_classes=0  instances=[('PauseMenu_C', 51830, 1547)]
menu2     num=53377  WBP_classes=0  instances=[('MainMenuUI_C', 49599, 3778)]
```

So `scan_ui_widget_counts` cannot count anything in this build, for two independent
reasons:

1. `cname.starts_with("WBP_")` (timer.rs, the gate right after the class-name read)
   matches no class in any dump. The generated class names are `WinUI_C`,
   `PauseMenu_C`, `MainMenuUI_C`, `HUDUI_C`, `LoadingUI_C`, `GameOverUI_C`.
2. `WIDGET_TAIL_SCAN = 512` only reaches the last 512 slots, while the live
   instances sit 1547-3778 slots before the end. Only today's pause-menu instance
   (tail offset 26) happens to fall inside the window.

`WinUI_C` has no spawned instance in the heist dumps (`gameplay`), so the widget is
created when the win screen opens and is a genuine state signal - the counting path
is what is broken, not the object.

Note: `PauseMenu_C` had a spawned instance in `gameplay.bin` as well (a running,
unpaused heist; both world clocks were advancing), so widget presence is not equal to
"the screen is visible". Only `WinUI_C` / `MainMenuUI_C` were absent outside their
state in the dumps examined.

The chunk walk itself matches: the offline reader uses the same `i/65536`, stride-24,
`+0x10`/`+0x18` name decode and returns correct names for all 53k objects, so the
divergence is the class-name gate and the tail limit, not the walk or the FName
decoding.

## 3. `Completed in` occurrences

UTF-8 and UTF-16LE scans over the whole dump. Three strings exist in **every** dump and
are static (they carry another run's time, 01:23):

* UTF-8 `\x1fCompleted in\r\n` at 0x243083220FA (2026-11-27 session) / 0x2070CAF3EBA
  (2026-11-28 session) - a length-prefixed format template.
* UTF-16 `Completed in \r\n01:23` at 0x24369B31000 and 0x24369B31060 (2026-11-27)
  / 0x207059448D0 and 0x20705944900 (2026-11-28).

The formatted result strings exist **only** in the win dumps:

```
endheist  'Completed in\r\n1:18,20'  0x2430E96C2E0 0x243774A8DA0 0x2438E3369D0
          'Completed in'             0x2433D251180
end2      'Completed in\r\n4:15,90'  0x2432DC58560 0x2433D407570 0x2435E255DA0
                                      0x2438D5CA9C0 0x2438E333430
          'Completed in'             0x2437A9E52A0
gameplay  none beyond the three static strings
menu2     none beyond the three static strings
pause     none beyond the three static strings (0x207059448D0 / 0x20705944900 /
          0x2070CAF3EBA)
```

Points to note for a live signal: the formatted buffer is a heap FString/FText payload
whose address changes every run (0x2430E96C2E0 vs 0x2432DC58560 for the same text), so
its address is not usable. A pointer search for the end2 buffer found it referenced
from a 0x48-byte record table at 0x243909302C8 (`{char*, len, max, ...}` entries of the
text/localization cache), not from a UObject property; no chain from `GWorld`, the
GameState or the win widget to the buffer was found. The owning `TextBlock` objects
(296-299 of them per dump, class `TextBlock`) exist in every dump, so their presence
is not a state signal either; only their `Text` property would be, and that needs the
property offset, which this evidence does not give.

## 4. Field diffs running vs win screen

gameplay.bin vs end2.bin, same session, dword-wise over the whole structure:

* `UWorld` 0x0..0x1600: 282 differing dwords, but only these are inside the structure:
  `+0x10C`, `+0x1B8`, `+0x330` (counters), `+0x5A0`/`+0x5A4`/`+0x5A8`/`+0x5AC` (clocks),
  `+0x5B0` (DeltaTimeSeconds). Everything from `+0xFE0` on is memory outside `UWorld`
  (adjacent heap allocations) and differs because the heap moved between captures.
* `GameState` (`RobberGameState_C`, 0x2430B9A2C40) 0x0..0x900: 5 differing dwords -
  `+0x24C` (the GameState clock) and `+0x580`/`+0x584`/`+0x588`/`+0x58C`, whose values
  (`0x2430B9A6080` vs `0x1E31302C0`, `0x0` vs `0x2430B9A1BC0`) are not object addresses
  and not booleans; they read as handles/indices, semantics unknown.
* `RobberTruck_C` (0x2437B388DF0) 0x0..0x1400: 5 differing dwords - `+0x114` (a timer),
  `+0x410` (0 -> 0x3FED), `+0x418` (1 -> 0), `+0x420` (the heist clock, 50.6 s -> 255.9 s
  = `Completed in 4:15,90`), `+0x750` (0x0C -> 0x0A).

No boolean or enum field flips in a way that reads as "mission complete" and nothing
analogous to the old ASL `endHeist` static was found on the objects reachable from the
proven globals. The heist clock stopping is the only decisive state difference in these
ranges; the win-screen `WinUI_C` instance is the other difference, and it lives in the
object array, not in a flag.

## How this was produced

`snap` dumps taken with `snapshot.py` (4 MB readable committed regions, `.bin` +
`.index.json`), then read with a throwaway Python reader in
`%TEMP%\nztool_live\an.py` (bisect over the index, same offsets as `src/timer.rs`).
Scripts used: `an3.py` (widget classes and tail offsets), `an4.py` (spawned instances
per dump), `textscan.py` (UTF-8/UTF-16 scan), `ptrs.py` (pointer search),
`diffw.py`/`truckdiff.py`/`final.py` (field diffs).