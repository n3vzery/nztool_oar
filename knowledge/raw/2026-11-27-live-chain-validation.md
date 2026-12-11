# Live chain validation, 2026-11-27

Evidence captured against the running game in one session. Nothing here is a
conclusion; the wiki pages carry the conclusions.

## Session

- Process: `OAR-Win64-Shipping.exe`, PID 10936, module base `0x7FF710830000`,
  started 2026-11-27 20:20:39 (Steam launcher `OAR.exe` PID 3732 was not the game).
- Shipping exe `OAR/Binaries/Win64/OAR-Win64-Shipping.exe`,
  82,118,656 bytes, mtime **2026-11-25 17:47:56**.
- Upstream autosplitter `https://raw.githubusercontent.com/lionelthemenace/OAR-Autosplitter/main/OAR-Autosplitter.asl`
  fetched 2026-11-27, 1,294 bytes, last repo commit **2025-04-08**.
- The fetched ASL declares exactly the four chains the user supplied
  (`loadingEnded 0x04C1A5C8/0x10/0x8/0x558`, `level 0x04C1FAF0/0x58/0x30/0xF8/0x14`,
  `endTutorial 0x04A49230/0x0/0x1D0`, `endHeist 0x04A572B8/0xA98`), so the user's
  file is the current upstream one and is **19 months older than the exe**.
- LiveSplit pointer-path semantics (from the LiveSplit.AutoSplitters docs read the
  same day): `a = base+static; while offsets: a = *(a) + offset; value = *(a)`,
  i.e. read-then-add for every offset including the last one.

## Static resolve at the main menu (live, 4 Hz probe)

| Chain | static address (`base + rva`) | value stored at the static |
|---|---|---|
| loadingEnded | `0x7FF71544A5C8` | `0x7FF7140395E8` (inside the module image, `rva 0x038095E8`) |
| level | `0x7FF71544FAF0` | `0x7FF71544FB60`, which is the static `+ 0x70`: a table of FName-keyed nodes |
| endTutorial | `0x7FF715279230` | `0x0000000000000000` |
| endHeist | `0x7FF7152872B8` | `0x0000000000000000` (96 zero bytes around it) |

`endTutorial` and `endHeist` statics sit in a zero-filled block; the game never
writes them in this build.

## Chain evaluation

Three dereference interpretations plus the flat one were evaluated per chain:

- S1 (Cheat Engine style): `p = *(base+s); for o in offs[:-1]: p = *(p+o); value = *(p+offs[-1])`
- S2 (read-then-add for all offsets, the LiveSplit definition)
- S3 (read for all but the last offset, last offset added then read)
- FLAT: `value = *(base+s+sum(offs))`

Gameplay (standing in the truck) and the end-heist result screen were both probed.
Result on the result screen, where `endHeist` must read non-zero:

```
loadingEnded  S1=0x55207889481875E1  S2=garbage  S3=garbage  FLAT=0
level         S1/S2/S3 fail at hop 0x120000 / none   FLAT=<empty>
endTutorial   all interpretations 0
endHeist      all interpretations 0
```

Flat-address checks read directly from the snapshots at the addresses the ASL
would land on (`base+0x4A49400` for endTutorial+0x1D0, `base+0x4A57D50` for
endHeist+0xA98): **zero in both the menu and the result-screen snapshot**.

## Snapshots (outside the repo)

`C:\Users\nzboost\AppData\Local\Temp\nztool_live\dumps\`

| File | State | Size | Chunks |
|---|---|---|---|
| `endheist.bin` | result screen, run 1 | 2,325.7 MB | 9,207 |
| `menu.bin` | main menu | 1,857.8 MB | 8,880 |
| `gameplay.bin` | truck, run 2 | 2,456.0 MB | 12,691 |
| `end2.bin` | result screen, run 2 | 2,655.0 MB | 13,381 |
| `menu2.bin` | main menu after run 2 | 1,849.4 MB | 10,340 |
| `rec.base.bin` + `rec.bin` | `.data` baseline + changed pages, 0.5 s cadence | 6.9 + 164 MB | - |

Each `*.index.json` maps virtual address ranges to file offsets (`base`,
`chunks[{addr,size,file}]`). `.data` is `RVA 0x045D5000`, virtual size `0x006E31C4`
(7.2 MB).

Runs 1 and 2 were **different heist maps** (different rooms and totals), so only
`gameplay.bin` vs `end2.bin` is a same-map pair.

## Diffs

| Pair | changed 4 KB pages | small (<=8 byte) changes |
|---|---|---|
| `gameplay` vs `endheist` (different maps) | 131,436 | 4,291 |
| `gameplay` vs `end2` (same map) | 51,774 | 3,656 |

`gameplay` vs `endheist` `.data` page diff: 28 small changes, all counters or
timers (frame/stat counters, floats going to 0), none a state flag.

Same-map pair, pattern histogram of small changes (top entries):

```
113  old=0000000000000000 new=0100000000000000   (byte 0 -> 1)
 87  old=bf5082f349ff7f00 new=803081f349ff7f00
 58  old=0100000000000000 new=0000000000000000   (byte 1 -> 0)
```

The 113 byte `0 -> 1` flags are the raw candidate set for an `endHeist`-like
signal. A pointer walk over `end2.bin` (all qwords inside `flag +/- 0x1000`) found
parents for 11 of them; only 2 have **module-side** parents, which is what a static
chain root needs:

```
flag=0x00000243663B6E94  static_rva=0x4B05388 -> 0x00000243663B7E10  off=-3964 (0xFFFFF084)
flag=0x00000243663B6E94  static_rva=0x4B05418 -> 0x00000243663B7E18  off=-3972 (0xFFFFF07C)
flag=0x00000243676797B0  static_rva=0x46ABFC0 -> 0x0000024367678DA0  off=+2576 (0xA10)
flag=0x00000243676797B0  static_rva=0x4B086D0 -> 0x0000024367678C20  off=+2960 (0xB90)
flag=0x00000243676797B0  static_rva=0x4B177C0 -> 0x0000024367678F20  off=+2192 (0x890)
```

These are **not validated**: they only show a byte that was 0 in the truck and 1
on the result screen of one run. Negative offsets do not fit the ASL's chain shape,
and the 0x4B05388 statics each have 1,705 pointers into them, which is a table, not
a game-state global.

## Level name attempts

1. Package-name `FString`s (`"Menuload.umap"` at `0x00000243664B57A0`,
   `"Menuload.uexp"` at `0x00000243664B5780`, both `num=14 max=16`) have **zero**
   pointers to them anywhere in memory: the owner holds an interior pointer into a
   larger allocation, so no chain can be built from them.
2. `FString` structs whose pointer field lands exactly on a UTF-16 `Menuload`
   substring: 0 of 26 buffers in `menu2.bin`.
3. `FString` structs holding a `/Game/Maps...` package path in `menu2.bin`: scan did
   not finish inside the 120 s tool limit, so **no result** - not a negative.

## Engine globals in this build

- UE4.27 name pool at `base+0x04ACE890` (and the `0x04A9F700+0x10` fallback) does not
  hold `None`/`ByteProperty`: searching all 1,860-2,650 MB of readable memory for the
  entry pair in every documented encoding returned **0 hits**:
  `00 01 'None' 00 03 'ByteProperty'` (len<<6), `08 00 'None' 18 00 'ByteProperty'`
  (len<<1), the wide variants, and a `u32` length prefix.
  The 229 `ByteProperty` hits that do exist are asset name maps
  (`0d 00 00 00 'ByteProperty'`), not the runtime pool.
- `'RobberTruck'` ASCII appears 28 times; none of those occurrences is preceded by a
  name-entry header in any encoding. The runtime pool could not be located.
- `GUObjectArray` at `base+0x04B0ABC0`: chunks `0`, count `0` - stale for this build.
- `GWorld` candidate `base+0x04C52570` resolves to `world=0x000002437A1C0F60` with
  `PersistentLevel=0x0000024379F7A510`, but `GameState (world+0x120)` reads 0 and no
  level name is reachable, so the candidate stays unproven.

## Conclusion carried to the wiki

All four ASL chains are dead for the installed build. No re-derived chain reached a
validated state in this session; two unverified byte-flag candidates exist for an
`endHeist`-like signal. `level` and `loadingEnded` have no candidate at all.
