# Failed approaches

Approaches the user already tested in game and that **must not be retried blindly**.
Treat the user's in-game result as ground truth above any static analysis. Each
entry records what was tried, what was observed, and the lesson.

Related: [game-states.md](game-states.md), [memory-signals.md](memory-signals.md).

## 1. Cursor visibility as the only state signal

- **Tried:** start the timer when the game hides the cursor, stop it when the
  cursor comes back (with an Esc grace window and focus-change suppression).
- **Observed (user):** pause and main menu both show the cursor, so the two are
  indistinguishable; menu exit could leave the run running, and a cursor left
  visible over a loading screen could end the run.
- **Why it fails:** the cursor is an input-mode signal, not a game-state signal.
  Several different states share it.
- **Do not:** reintroduce cursor transitions as a start or stop trigger.

## 2. Truck clock plus guessed thresholds

- **Tried:** treat a drop of more than ~1 s in the truck clock as a restart, and
  a clock missing for more than ~3 s as leaving the mission.
- **Observed (user):** the timer did not start on level entry, appeared after
  Restart Heist and then ran forever; restarts did not reset; quitting to the menu
  did not stop it.
- **Why it fails:** thresholds are guesses, and both rules hang off the clock
  rather than off the game's state. A clock that is still zero or briefly
  unreadable is not the same thing as a heist that is not running.
- **Do not:** reuse 1 s / 3 s thresholds or any other tuned millisecond constants
  as state evidence.

## 3. `mainmenu` level-name string check

- **Tried:** read the level name and treat `mainmenu` as the menu.
- **Observed (user):** the menu does not always report under that name.
- **Why it fails:** the game travels through `Menuload` and `Transition`, and the
  name read can be empty, `None` or `PersistentLevel` depending on which of the
  three fallbacks produced it.
- **Do not:** make the menu state depend on a single level-name comparison.

## 4. Matching widget classes by name instead of instances

- **Tried (found in review, not yet shipped):** scan the global object array for an
  object whose name contains `WinUI` and accept it as the win screen.
- **Observed (static):** the object array also holds the *class* `WinUI_C` and the
  class default `Default__WinUI_C`. The class is loaded long before a win, so the
  test fires permanently and every run finishes immediately.
- **Why it fails:** a class being loaded is not a screen being shown.
- **Do not:** accept an object as a screen unless its name has the spawned-instance
  shape (`<Class>_C_<n>`) and it is not a class default. See
  [memory-signals.md](memory-signals.md#widget-classes-as-state-signals).

## 5. The upstream autosplitter's static chains

- **Tried:** read the four chains from `OAR-Autosplitter.asl`
  (`loadingEnded 0x04C1A5C8`, `level 0x04C1FAF0`, `endTutorial 0x04A49230`,
  `endHeist 0x04A572B8`) under every dereference interpretation, live and in dumps.
- **Observed (measured 2026-11-27):** every static lands on a table or a zero block;
  on the win screen, where `endHeist` must read non-zero, all four chains still read
  zero or garbage. The exe (2026-11-25) is 19 months newer than the autosplitter
  (last commit 2025-04-08).
- **Why it fails:** the offsets are tied to a build that is no longer installed.
- **Do not:** reuse those statics, or assume the older build's name pool / object
  array addresses (`0x04ACE890`, `0x04B0ABC0`) either. See
  [memory-signals.md](memory-signals.md#live-status-2026-11-27).

## 6. What must be preserved

- The win-screen finish (target result plus success/fail sound) and the menu-exit
  freeze (no result, no sound) split was already correct and must survive.
- Esc pause must not stop and must not reset the run.
