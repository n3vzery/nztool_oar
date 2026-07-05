# nztool_oar Project Development Rules

These rules apply automatically when working on the `nztool_oar` codebase:

1. **Footer Watermark**:
   - The watermark at the bottom of the window must read exactly `by n3vzery`.
   - `by` is normal static grey text.
   - `n3vzery` must be a clickable hyperlink leading to `https://github.com/n3vzery`.
   - Do NOT include any other name variants (like name in brackets).

2. **Release Policy**:
   - Releases, git tags, and release pushes to GitHub (prod/dev) must **only** be compiled and published when the user explicitly requests it.

3. **Lock-Free Hot Paths**:
   - Keep the keyboard and mouse hooks in `src/hooks.rs` and background polling loops in `src/worker.rs` lock-free using atomics (`GLOBAL_STATE`) and read-heavy rwlocks (`BIND_TABLE`).
   - Do NOT acquire the main `AppState` Mutex lock on the hot path (for standard keypresses/clicks) to avoid UI freezing or thread contention.

4. **Changelog Formatting**:
   - Always put the English changelog first, followed by the Russian changelog, separated by a horizontal rule `---`.
