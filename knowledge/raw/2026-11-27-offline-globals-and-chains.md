# Offline derivation of the engine globals for the installed OAR build

Date: 2026-11-27. Game: `OAR-Win64-Shipping.exe`, mtime 2026-11-25, UE 4.27.
Mode: **static analysis + memory dumps only**. The game process had exited before
this work started, so nothing here is a live read and nothing here is an in-game
result.

Inputs: five full-memory snapshots in `C:\Users\nzboost\AppData\Local\Temp\nztool_live\dumps\`
(`menu`, `menu2`, `gameplay`, `endheist`, `end2`), each a `*.bin` blob plus a
`*.index.json` chunk map. Reads must be stitched across contiguous chunks and must
return nothing on a hole; a read that stops at the current region boundary silently
truncates 64 KB name blocks and produced false negatives earlier in this work.
All five snapshots report module base `0x7FF710830000`; the module image is
`0x4E5A000` bytes, `.text` starts at RVA `0x1000`, `.data` at RVA `0x45D5000`
(`0x6E31C4` bytes).

Tools: Python 3.14 with `struct`/`bisect` only (scripts under
`C:\Users\nzboost\AppData\Local\Temp\nztool_live\`). No live process and no
disassembler were needed for the parts below: every RVA here is confirmed by dump
content, not by documentation.

## 1. FNamePool - PROVEN

`base + 0x4ACC140` is the pool. Observed fields (`menu2`):

| Offset | Value | Meaning |
|---|---|---|
| `+0x00` | 8 bytes | `FRWLock` |
| `+0x08` | `39` (`0x27`) | `CurrentBlock` |
| `+0x0C` | `0x330C` | `CurrentByteCursor` (13,068 bytes used in block 39) |
| `+0x10` | block pointer array | `Blocks[]`, so the array itself is at RVA `0x4ACC150` |

`Blocks[0..39]` are 40 non-null pointers; `Blocks[40..79]` are all null. Each block
reads as a full 64 KB. `CurrentBlock = 39` with a 13 KB cursor in that block agrees
with 40 allocated blocks.

Block pointers observed in `menu2`:

```
 0:243663D0000  1:24366560000  2:24366660000  3:24366790000  4:24366810000
 5:243675E0000  6:24367F60000  7:24368D40000  8:24368D60000  9:24368D80000
10:24368DB0000 11:24368DD0000 12:24368DF0000 13:24368E20000 14:24368E40000
15:24368E80000 16:24368EA0000 17:24368EC0000 18:24368EF0000 19:24368FD0000
20:24368FF0000 21:24369010000 22:24369030000 23:24369170000 24:24369190000
25:243691B0000 26:243691E0000 27:24369200000 28:24369220000 29:24369250000
30:24369270000 31:243692A0000 32:243799B0000 33:24379AA0000 34:24379B30000
35:24379D60000 36:2437A550000 37:243679E0000 38:2437CC30000 39:2436E5F0000
```

### Entry format (byte level)

`[u16 header][name bytes][pad to even]`, `length = header >> 6`,
`bIsWide = header & 1`. Block 0 starts with:

```
0x0000: 1E 01 "None"               header 0x011E -> len 4
0x0006: 10 03 "ByteProperty"       header 0x0310 -> len 12
0x0014: C0 02 "IntProperty"        header 0x02C0 -> len 11
0x0021: 34 03 "BoolProperty"       header 0x0334 -> len 12
```

### Id encoding - the decisive part

A sequential walk of all 40 blocks with the format above yields **58,918** entries
in `menu2`. Locating known names by walking gives their exact `(block, byte offset)`:

| Name | Block | Offset | Id that resolves to it |
|---|---|---|---|
| `Class` | 0 | `0x300` | `0x180` |
| `Object` | 0 | `0x2C4` | `0x162` |
| `PersistentLevel` | 0 | `0x3B4` | `0x1DA` |
| `TheWorld` | 0 | `0x3C6` | `0x1E3` |
| `GameInstance` | 5 | `0x1656` | `0x50B2B` |
| `SteamCoreSubsystem` | 5 | `0x16B8` | `0x50B5C` |
| `WinUI_C` | 13 | `0xE6B8` | `0xD735C` |

So the id packs as **`id = (block << 16) | (byteOffset >> 1)`**, i.e.
`block = id >> 16` and `byteOffset = 2 * (id & 0xFFFF)`. The ids `0x50B2B` and
`0x50B5C` are the actual `+0x18` values read from the live `GameInstance` and
`SteamCoreSubsystem` class objects in the object array, and `0x180` is the `+0x18`
of the `Class` metaclass object. Because a block is 64 KB, a valid id always has bit
15 of the low half clear (`byteOffset < 0x10000`).

The competing packing used earlier in this work, `block = id >> 15`,
`byteOffset = 2 * (id & 0x7FFF)` (identical for ids under `0x8000`, which is why
`Class`/`Object`/`PersistentLevel`/`TheWorld` validated under both), is **wrong for
ids at or above `0x8000`**: it puts `GameInstance` in block 10 instead of 5 and
`WinUI_C` in block 26 instead of 13. Scored over all 37,793 live objects of `menu2`:

```
rule B (block = id >> 16, offset = 2*(id & 0xFFFF))  : 17,947 decodes
rule A (block = id >> 15, offset = 2*(id & 0x7FFF))  :  1,131 decodes
```

Every rule-B decode printed during scoring was a real engine name; rule A produced
`/Game/Mats/Color_LightGreen` for id `0x50B28`, which is really `Apps` at block 5
offset `0x1650`. Rule A is rejected.

Residual, reported as a gap: about half the objects still do not decode, because
their `+0x18` value has bit 15 set and therefore cannot be a pool id under any
packing that fits 40 blocks. Those objects were left unnamed rather than guessed.

## 2. GUObjectArray - PROVEN

`base + 0x4B08480` is `FUObjectArray`. Fields read in all four snapshots
(`menu2`, `gameplay`, `endheist`, `end2`); the values are identical in all four:

| Offset | Value | Meaning |
|---|---|---|
| `+0x00` | `0x445F` | `ObjFirstGCIndex` |
| `+0x04` | `0x445E` | `ObjLastNonGCIndex` |
| `+0x08` | `0x445F` | `MaxObjectsNotConsideredByGC` |
| `+0x0C` | `0` | `OpenForDisregardForGC` |
| `+0x10` | `0x24369CC8440` | `ObjectItems` (`FUObjectItem**`) - RVA `0x4B08490` |
| `+0x20` | `0x00210000` | `MaxElements` (2,162,688 = 33 x 65,536) |
| `+0x24` | `0x0000D081` (53,377) | `NumElements` |
| `+0x28` | `0x21` (33) | `MaxChunks` |
| `+0x2C` | `1` | `NumChunks` |
| `+0x30` | `0x24370D18DE0` | `GC` bookkeeping pointer |

`ObjectItems[0]` (the only array slot) points at chunk 0, base `0x2436B650008`.
`FUObjectItem` is 24 bytes: `Object*` at `+0x00`, flags `u32` at `+0x08`,
`ClusterRootIndex` `u32` at `+0x0C`, `SerialNumber` `u32` at `+0x10`, 4 bytes
padding.

### Validation

An item counts as a live object only if its `Object*` is a heap pointer
(`0x10000000000 .. 0x7FFFFFFFFFFF`), its vtable lies inside the module image, and
**`+0x0C` of the object equals the item slot index** (`InternalIndex` is the slot
index). The third test is the decisive one: it rejects stale slots and every garbage
pointer that happens to point at a real object.

| Snapshot | `NumElements` | live objects | internal-index mismatches |
|---|---|---|---|
| `menu2` | 53,377 | 37,781 | 12 |
| `gameplay` | 53,377 | 51,991 | - |
| `endheist` | 53,377 | 47,418 | - |
| `end2` | 53,377 | 51,296 | - |

Class histogram for `menu2` (class name resolved through the pool): `Function`
10,162, `Class` 2,709, `Package` 2,566, `ScriptStruct` 1,915, `Enum` 1,132,
`SceneComponent` 877, `InheritableComponentHandler` 627, `BodySetup` 477,
`Texture2D` 464; 1,763 distinct class names overall. `item[0]` is a `Package` named
`/Script/CoreUObject`, `item[1]` is the `Class` object named `Object`, and the
`Class` metaclass object is `0x24367EFE2C0` (self-referential class pointer, name
`Class`, flags `0x43`, internal index `0x493`). This is a coherent UE object graph,
not a lucky pattern match.

## 3. GWorld - PROVEN

`base + 0x4C4FE30` holds the live `UWorld*` in every snapshot. Searching the whole
captured `.data` for a qword equal to the live world returns exactly one hit in
each dump, and it is this RVA:

| Snapshot | `[base+0x4C4FE30]` | world name | `PersistentLevel` | `WinUI_C` instances |
|---|---|---|---|---|
| `menu2` | `0x2439FB0B0A0` | `MainMenu` | `0x2430B996600` | 1 (`0x24308E38DD0`) |
| `gameplay` | `0x24301C47120` | `JewelleryStore` | `0x2430A85FA80` | 1 (`0x24308E38DD0`) |
| `endheist` | `0x2437F167910` | id does not decode | `0x243093989C0` | 2 (`0x243096789E0` new) |
| `end2` | `0x24301C47120` | `JewelleryStore` | `0x2430A85FA80` | 2 (`0x24308E3B140` new) |

Cross-checks: the `ULevel` named `PersistentLevel` has `Outer` equal to exactly that
world in each dump, and the world itself has `Outer` equal to a `Package`. The
`0x24367777910` object that is also class `World` is the class default object
(`Outer` = the `/Script/CoreUObject` package, name does not decode) and is not the
live world.

## 4. Chains, in ASL shape

Notation as in the autosplitter: `[[base+0xRVA] + 0xAA]` means read a pointer at
`base+0xRVA`, add `0xAA`, read the value there.

### 4a. Current world and level (map) name - validated on three dumps

```
world      = [[base+0x4C4FE30]]           # UWorld*
name id    = [[base+0x4C4FE30] + 0x18]    # u32 FNameEntryId
block      = name id >> 16
byte off   = 2 * (name id & 0xFFFF)
name       = [base+0x4ACC150 + block*8] -> entry at byte off
```

| Snapshot | `[base+0x4C4FE30]` | pool entry | result |
|---|---|---|---|
| `menu2` | `0x2439FB0B0A0` | decodes | `MainMenu` - correct |
| `gameplay` | `0x24301C47120` | decodes | `JewelleryStore` - correct |
| `end2` | `0x24301C47120` | decodes | `JewelleryStore` - correct |
| `endheist` | `0x2437F167910` | format check fails | no name (transitional world) |

The `UWorld` name is the map name in this game (`MainMenu`, `JewelleryStore`), so
this single chain gives both "current world" and "level name" without a second
offset. The level object (`PersistentLevel`) is reached through the graph, not
through a world offset: no `UWorld::PersistentLevel` field was located in the first
`0x2000` bytes of the world, so no `world + offset -> level` chain is claimed.

### 4b. Win screen - proven signal, not a pointer chain

`WinUI_C` is loaded at startup: one instance at index 32,937 (`0x24308E38DD0`,
`Outer` = a `Package`) exists in all four snapshots. A **second** instance named
exactly `WinUI_C` exists only in the two end-heist snapshots:

```
endheist: 0x243096789E0  index 50955  Outer 0x24367B8E740
end2    : 0x24308E3B140  index 49926  Outer 0x24367B8E740
```

`gameplay` and `end2` are the same session, the same world and the same level
(`0x24301C47120` / `0x2430A85FA80`); they differ by exactly this widget, which makes
that pair a clean A/B test. "A second `WinUI_C` instance exists" is therefore
**proven** as a win-screen signal on two dumps from different states.

It is **not** a chain: no module static and no object field points at the widget. A
breadth-first search from the live world through object pointer fields (depth 4,
54 -> 239 -> 1,172 -> 0 objects, 1,466 objects visited) never reached
`0x24308E3B140`, and a full search for qwords equal to it returns 29 hits, 27 of
which are outside any `UObject` (Slate/widget memory) and 2 inside objects created
after the widget (indices 53,218 and 18,098). Reaching the signal needs an
`FUObjectArray` walk plus a class-name match, which is not an ASL chain.

### 4c. Loading in progress - no chain, no dump

None of the five snapshots was taken during a load. There is exactly one hint: in
`endheist` the live world exists but its name does not decode, i.e. during a
transition the map name is not readable. That is not a validated loading signal; it
is recorded as an open item, not as a chain.

## 5. Candidates that are now disproved

| Candidate | What it really is |
|---|---|
| name pool `base+0x04ACE890` | no `None`/`ByteProperty` entry at any documented encoding; superseded by `0x4ACC140` |
| `GUObjectArray base+0x04B0ABC0` | chunks/count read 0; superseded by `0x4B08480` |
| `GWorld base+0x04C52570` | points at `0x2437A1C0F60`, a `UFunction` (class = the `Function` UClass), not a `UWorld` |
| `loadingEnded 0x04C1A5C8`, `level 0x04C1FAF0`, `endTutorial 0x04A49230`, `endHeist 0x04A572B8` | all four remain dead (see `2026-11-27-live-chain-validation.md`) |

## 6. Gaps handed over

- 12,556 of 37,781 objects in `menu2` have a class name whose `+0x18` id does not
  decode; those objects are unnamed in every table above.
- `UWorld::PersistentLevel`, `UWorld::GameInstance` and the actor array offsets were
  not located in this pass, so no chain through them is claimed.
- No snapshot exists during a load or during a map transition that completes, so the
  loading signal cannot be validated offline.
- Nothing here was confirmed in game: all of it is static/dump evidence.
