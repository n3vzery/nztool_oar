# Live win moment: the heist clock freezes, the widget counts do not

Date: 2026-11-28 (local MSK). Source: `%APPDATA%\nzconfig\nztool.log`, the
append-only diagnostic log of `nztool_oar` v26.11.1 produced by the user's own
in-game test of the auto timer.

File state at extraction: 1419 lines, 265509 bytes, last write
2026-11-28 14:12:37. The win is at **14:10:54**, not at the 14:14 the user first
quoted from memory: the clock freezes there and the overlay reading 01:52.886 fits
the 14:10:56 diag line (01:53.595), so this is that run.

## The run

- `14:09:03.186 run started (level=JewelleryStore ... win_ui=0 loading_ui=0)`
  (`game_clock=Some(0.0)` on the same poll, `match_time=0.00`).
- The run was live for 1:51.3 and ended on the win screen. The game's own result
  screen read **Completed in 1:50.76**; the app's overlay read 01:52.886 and kept
  counting, so the timer never finished.

## The decisive lines (verbatim, `OAR Timer diag` once per second)

The block below is a filtered extraction, not contiguous: it keeps every
`run started` / `left the heist` line of the session, the diag window around the
win (14:10:47 - 14:11:04) and the runs that followed. The full log carries a diag
line every second throughout.

```text
2026-11-28 14:08:47.373 - INFO - OAR Timer: run started (connected=true level=Transition win_ui=0 loading_ui=0)
2026-11-28 14:08:51.890 - INFO - OAR Timer: run started (connected=true level=JewelleryStore win_ui=0 loading_ui=0)
2026-11-28 14:08:59.078 - INFO - OAR Timer: run started (connected=true level=JewelleryStore win_ui=0 loading_ui=0)
2026-11-28 14:09:03.186 - INFO - OAR Timer: run started (connected=true level=JewelleryStore win_ui=0 loading_ui=0)
2026-11-28 14:10:47.076 - INFO - OAR Timer diag: phase=Running elapsed=01:43.889 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(103.86) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=103.85 alarm=-1201760268 pawn_interactable=0 keypad=false
2026-11-28 14:10:48.136 - INFO - OAR Timer diag: phase=Running elapsed=01:44.949 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(104.92) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=104.92 alarm=-1201760268 pawn_interactable=0 keypad=false
2026-11-28 14:10:49.156 - INFO - OAR Timer diag: phase=Running elapsed=01:45.970 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(105.87) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=105.87 alarm=-1201760268 pawn_interactable=1 keypad=false
2026-11-28 14:10:50.176 - INFO - OAR Timer diag: phase=Running elapsed=01:46.989 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(106.96) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=106.93 alarm=-1201760268 pawn_interactable=0 keypad=false
2026-11-28 14:10:51.309 - INFO - OAR Timer diag: phase=Running elapsed=01:48.122 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(108.02) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=108.02 alarm=-1201760268 pawn_interactable=1 keypad=false
2026-11-28 14:10:52.425 - INFO - OAR Timer diag: phase=Running elapsed=01:49.237 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(109.15) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=109.14 alarm=-1201760268 pawn_interactable=1 keypad=false
2026-11-28 14:10:53.573 - INFO - OAR Timer diag: phase=Running elapsed=01:50.386 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(110.27) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=110.24 alarm=-1201760268 pawn_interactable=1 keypad=false
2026-11-28 14:10:54.661 - INFO - OAR Timer diag: phase=Running elapsed=01:51.474 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(110.76) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=111.33 alarm=-1201760268 pawn_interactable=1 keypad=false
2026-11-28 14:10:55.750 - INFO - OAR Timer diag: phase=Running elapsed=01:52.563 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(110.76) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=112.47 alarm=-1201760268 pawn_interactable=1 keypad=false
2026-11-28 14:10:56.782 - INFO - OAR Timer diag: phase=Running elapsed=01:53.595 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(110.76) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=113.47 alarm=-1201760268 pawn_interactable=1 keypad=false
2026-11-28 14:10:57.941 - INFO - OAR Timer diag: phase=Running elapsed=01:54.754 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(110.76) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=114.52 alarm=-1201760268 pawn_interactable=1 keypad=false
2026-11-28 14:10:59.023 - INFO - OAR Timer diag: phase=Running elapsed=01:55.837 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(110.76) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=115.75 alarm=-1201760268 pawn_interactable=1 keypad=false
2026-11-28 14:11:00.035 - INFO - OAR Timer diag: phase=Running elapsed=01:56.848 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(110.76) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=116.74 alarm=-1201760268 pawn_interactable=1 keypad=false
2026-11-28 14:11:01.341 - INFO - OAR Timer diag: phase=Running elapsed=01:58.154 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(110.76) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=117.83 alarm=-1201760268 pawn_interactable=1 keypad=false
2026-11-28 14:11:02.428 - INFO - OAR Timer diag: phase=Running elapsed=01:59.241 last_finished=- connected=true level=JewelleryStore win_ui=0 loading_ui=0 game_clock=Some(110.76) truck=true hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=118.16 alarm=-1201760268 pawn_interactable=1 keypad=false
2026-11-28 14:11:02.921 - INFO - OAR Timer: run started (connected=true level=Transition win_ui=0 loading_ui=0)
2026-11-28 14:11:03.429 - INFO - OAR Timer diag: phase=Running elapsed=00:00.508 last_finished=- connected=true level=Transition win_ui=0 loading_ui=0 game_clock=None truck=false hud=false win=false pause=false menu=false gameover=false loading_ended=1 end_heist=0 end_tutorial=0 match_active=1 match_time=119.32 alarm=9109640 pawn_interactable=0 keypad=false
2026-11-28 14:11:03.565 - INFO - OAR Timer: left the heist to the menu, frozen at 00:00.644 with no result
2026-11-28 14:11:04.443 - INFO - OAR Timer diag: phase=Finished elapsed=00:00.644 last_finished=- connected=true level=MainMenu win_ui=0 loading_ui=0 game_clock=None truck=false hud=false win=false pause=false menu=false gameover=false loading_ended=0 end_heist=0 end_tutorial=0 match_active=1 match_time=120.36 alarm=-268124927 pawn_interactable=0 keypad=false
2026-11-28 14:11:52.001 - INFO - OAR Timer: run started (connected=true level=Transition win_ui=0 loading_ui=0)
2026-11-28 14:11:53.655 - INFO - OAR Timer: run started (connected=true level=JewelleryStore win_ui=0 loading_ui=0)
2026-11-28 14:12:02.092 - INFO - OAR Timer: run started (connected=true level=JewelleryStore win_ui=0 loading_ui=0)
2026-11-28 14:12:06.220 - INFO - OAR Timer: run started (connected=true level=Menuload win_ui=0 loading_ui=0)
2026-11-28 14:12:06.975 - INFO - OAR Timer: left the heist to the menu, frozen at 00:00.754 with no result
2026-11-28 14:12:12.498 - INFO - OAR Timer: run started (connected=true level=Transition win_ui=0 loading_ui=0)
2026-11-28 14:12:13.969 - INFO - OAR Timer: run started (connected=true level=Mansion_Car win_ui=0 loading_ui=0)
2026-11-28 14:12:19.977 - INFO - OAR Timer: run started (connected=true level=Mansion_Car win_ui=0 loading_ui=0)
2026-11-28 14:12:28.490 - INFO - OAR Timer: run started (connected=true level=Menuload win_ui=0 loading_ui=0)
2026-11-28 14:12:29.399 - INFO - OAR Timer: left the heist to the menu, frozen at 00:00.909 with no result
```

## What the log proves

1. `win_ui=0` on **every** one of the 266 diag lines of 2026-11-28, including the
   whole win screen: the log contains 0 lines with `win_ui=1` and 0 lines with
   `win_ui=2`, and 0 `win screen finished` lines. The win rule
   (`win_ui_count >= 2`, guarded by a baseline count of 1 seen during the run)
   could not fire, and the stale-count guard never even engaged.
2. `game_clock` (`RobberTruck_C.Timer`) tracks the game and then stops dead at
   `Some(110.76)` while the app's wall clock keeps running: at `14:10:54.661`
   the diag already shows `game_clock=Some(110.76)` with `elapsed=01:51.474`,
   and it still shows `Some(110.76)` at `14:11:02.428` with
   `elapsed=01:59.241`. `110.76` is exactly the game's 1:50.76.
3. Everything else is unchanged across the win: `level=JewelleryStore`,
   `match_active=1`, `match_time` still rises (111.33 -> 118.16), `truck=true`,
   `menu=false`, `gameover=false`, `end_heist=0`, `loading_ended=1`.
   `hud/win/pause/menu` are `false` on every line of the session, including the
   menu and the win screen, so the widget scan yields nothing live in this
   build (see `memory-signals.md`).
4. Leaving the win screen to the menu does not abort the run either: with the
   clock gone (`game_clock=None`) and the map on `MainMenu`, the abort rule ran
   (`14:11:02.921 run started (level=Transition)`, then
   `14:11:03.565 left the heist to the menu, frozen at 00:00.644`) - but the win
   had already been missed, so that freeze is the 0.6 s transitional run.

## Reproduce

```powershell
$f = Join-Path $env:APPDATA 'nzconfig\nztool.log'
Select-String -LiteralPath $f -SimpleMatch 'win_ui=1'   # 0 lines
Select-String -LiteralPath $f -SimpleMatch 'win_ui=2'   # 0 lines
$lines = Get-Content -LiteralPath $f
$lines | Where-Object { $_ -match '14:10:5[0-9]' }
```

The same observation sequence is replayed by the unit test
`timer::tests::the_logged_win_moment_finishes_on_the_frozen_heist_clock`.
