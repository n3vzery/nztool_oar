# Changelog

All notable changes to nztool_oar are documented here.

## v3.4.7

### Fix

- Window resize now uses native Windows hit-testing (`WM_NCHITTEST`) instead of egui `BeginResize` on mouse release

---

## v3.4.6

### Fix

- Fixed window resize with custom title bar: thin edge zones (8px) that do not block UI clicks

---

## v3.4.5

### Fix

- Fixed broken UI input in v3.4.4 (resize overlay blocked all clicks and drags)

---

## v3.4.4

### UI

- Fixed window resize with custom title bar (drag edges and corners to resize)
- Minimum window size lowered to 560x460

---

## v3.4.3

### Themes

- Added **Kanagawa Wave** (dark blue accents, warm text)
- Added **Kanagawa Dragon** (dark red/gold palette)
- Added **Rose Pine** (Rosé Pine inspired)
- Added **Midnight Frost** (cold dark UI with icy blue accent)
- Added **Night Owl** (classic Night Owl palette)
- Added **Iceberg** (cool gray-blue tones)
- Renamed **Tsar** to **Czar** (old config values still load)
- **Catppuccin** now shown as **Catppuccin Mocha** in the theme list

Total: **29 presets** + Custom.

### Docs

- Added Russian README (`README.ru.md`)

---

## v3.4.2

### UI

- Custom themed title bar replaces native Windows decorations
- Window drag, minimize, maximize, close on the custom bar
- Double-click title area toggles maximize

---

## v3.4.1

### Themes

- Added 10 editor themes: Dracula, Monokai, Catppuccin, Tokyo Night, One Dark, Solarized, GitHub Dark, Synthwave, Material, Everforest

---

## v3.4.0

### Themes

- Added Tsar, Nord, Sakura, Forest, Midnight, Rose, Sunset, Ocean

---

## v3.3.1

### Settings

- Moved **Allow Duplicate Binds** checkbox to Advanced > Monitor & Window

---

## v3.3.0

### Features

- **Allow Duplicate Binds**: multiple macros can share the same key (off by default)