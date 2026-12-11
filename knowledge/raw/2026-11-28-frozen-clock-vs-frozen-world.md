# 2026-11-28: repeated heist-clock samples vs the match clock

Second extraction from the same log as
[2026-11-28-win-screen-clock-freeze.md](2026-11-28-win-screen-clock-freeze.md):
`%APPDATA%\nzconfig\nztool.log`, 1419 lines, 265509 bytes, last write
2026-11-28 14:12:37. Nothing here was edited; the block below is the command's
complete stdout.

Question it answers: when the heist clock stops advancing, does the world stop
too? The win screen is the only place where they separate.

## Command

```powershell
$f = Join-Path $env:APPDATA 'nzconfig\nztool.log'
$lines = Get-Content -LiteralPath $f
$prev = $null
foreach ($l in $lines) {
  if ($l -notmatch '^2026-11-28 .*OAR Timer diag: phase=Running') { continue }
  $c = [regex]::Match($l, 'game_clock=([^ ]+)').Groups[1].Value
  $mt = [regex]::Match($l, 'match_time=([^ ]+)').Groups[1].Value
  $ts = $l.Substring(0, 23)
  $lv = [regex]::Match($l, 'level=([^ ]+)').Groups[1].Value
  if ($prev -ne $null -and $c -eq $prev.c) { Write-Output ($prev.ts + '  clock=' + $prev.c + ' mt=' + $prev.mt + ' ' + $prev.lv + '  ->  ' + $ts + '  mt=' + $mt + ' ' + $lv) }
  $prev = @{ c = $c; mt = $mt; ts = $ts; lv = $lv }
}
```

Every consecutive pair of `phase=Running` diag samples whose `game_clock` did not
change. The diag line is once per second, so a pair bounds a stall to roughly
1.0 - 1.2 s; the worker itself polls every 15 ms.

## Output (17 pairs)

```text
2026-11-28 14:08:48.128  clock=None mt=41.20 Transition  ->  2026-11-28 14:08:49.158  mt=42.21 Transition
2026-11-28 14:08:49.158  clock=None mt=42.21 Transition  ->  2026-11-28 14:08:50.179  mt=43.24 Transition
2026-11-28 14:08:50.179  clock=None mt=43.24 Transition  ->  2026-11-28 14:08:51.203  mt=44.25 Transition
2026-11-28 14:08:52.378  clock=Some(0.4) mt=45.04 JewelleryStore  ->  2026-11-28 14:08:53.525  mt=45.04 JewelleryStore
2026-11-28 14:08:59.940  clock=Some(0.4) mt=0.42 JewelleryStore  ->  2026-11-28 14:09:01.066  mt=0.42 JewelleryStore
2026-11-28 14:10:54.661  clock=Some(110.76) mt=111.33 JewelleryStore  ->  2026-11-28 14:10:55.750  mt=112.47 JewelleryStore
2026-11-28 14:10:55.750  clock=Some(110.76) mt=112.47 JewelleryStore  ->  2026-11-28 14:10:56.782  mt=113.47 JewelleryStore
2026-11-28 14:10:56.782  clock=Some(110.76) mt=113.47 JewelleryStore  ->  2026-11-28 14:10:57.941  mt=114.52 JewelleryStore
2026-11-28 14:10:57.941  clock=Some(110.76) mt=114.52 JewelleryStore  ->  2026-11-28 14:10:59.023  mt=115.75 JewelleryStore
2026-11-28 14:10:59.023  clock=Some(110.76) mt=115.75 JewelleryStore  ->  2026-11-28 14:11:00.035  mt=116.74 JewelleryStore
2026-11-28 14:11:00.035  clock=Some(110.76) mt=116.74 JewelleryStore  ->  2026-11-28 14:11:01.341  mt=117.83 JewelleryStore
2026-11-28 14:11:01.341  clock=Some(110.76) mt=117.83 JewelleryStore  ->  2026-11-28 14:11:02.428  mt=118.16 JewelleryStore
2026-11-28 14:11:03.429  clock=None mt=119.32 Transition  ->  2026-11-28 14:11:52.692  mt=3.70 Transition
2026-11-28 14:12:02.585  clock=Some(0.4) mt=0.42 JewelleryStore  ->  2026-11-28 14:12:03.705  mt=0.42 JewelleryStore
2026-11-28 14:12:04.706  clock=Some(0.8) mt=0.95 JewelleryStore  ->  2026-11-28 14:12:05.857  mt=2.08 JewelleryStore
2026-11-28 14:12:06.859  clock=None mt=0.00 TRANSITIONAL  ->  2026-11-28 14:12:12.936  mt=5.39 Transition
2026-11-28 14:12:20.250  clock=Some(0.4) mt=0.43 Mansion_Car  ->  2026-11-28 14:12:21.334  mt=0.43 Mansion_Car
```

## What it shows

- **12 pairs carry a real clock value; 4 of them also have `match_time` unchanged**
  (14:08:52, 14:08:59, 14:12:02, 14:12:20 - all `JewelleryStore` / `Mansion_Car`
  right after a load). The heist clock and the world freeze together there: it is
  loading, and it is not a win screen.
- **7 pairs are the win** (14:10:54 -> 14:11:02): the clock holds `Some(110.76)`
  while `match_time` climbs 111.33 -> 118.16. This is the only place in the
  session where a frozen clock and a running world coincide for long.
- **1 pair is a caution** (14:12:04.706 -> 14:12:05.857): clock `Some(0.8)` on both
  samples while `match_time` runs 0.95 -> 2.08. The world had just resumed from the
  14:12:02 load freeze and the truck clock lagged behind it, so the clock sat still
  for about 1.1 s while the world was running. Not a win: the player left for
  `TRANSITIONAL` 1 s later.
- The 5 `None` pairs are transitions to `Transition` / `TRANSITIONAL`, where the
  truck (and its clock) does not exist. They are included only because the scan
  prints every repeated value.

## What it does not prove

- **Pause is absent.** No pause happens in this session, so nothing here says
  whether the pause menu freezes the world (`match_time`), the truck clock, or
  both. If it freezes only the truck clock, a paused run looks like a win screen.
- The 14:12:04 caution is one sample pair, not a clean measurement of the stall:
  the 15 ms poll would be needed to time it exactly.

## Consequences taken into the code

- The finish requires the clock to be frozen **and** the world to be running: a
  frozen `match_time` resets the stall counter, so loading can never end a run.
- The stall window is `WIN_CLOCK_STALL_POLLS` = 200 polls (about 3 s at the 15 ms
  cadence), not 90 (1.4 s): the 14:12:04 stall shows about 1.1 s of frozen clock
  with a running world is normal right after a load, and a false finish would end
  a live run.
- Replay test: `timer::tests::the_logged_win_moment_finishes_on_the_frozen_heist_clock`
  (win) and `timer::tests::a_frozen_clock_in_a_frozen_world_is_not_the_win_screen`
  (load).
