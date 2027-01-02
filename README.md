# Fola Client

A soft, glassmorphic utility client for [Horizon](https://github.com/horizon-rust/horizon), built as a native Horizon mod.

Fola Client is written **only against the stable Horizon mod API** (`horizon-mod-api`, `api = "0.2"`). It uses no mixins, no engine internals and no undocumented hooks, so Horizon's native loader can recompile it for other Horizon builds automatically.

## Features

Press **Right Shift** in game to open the menu.

| Page | What it does |
| --- | --- |
| **Modules** | Search, filter by category (All / HUD / Visual / Gameplay / Chat & Tab / Enabled) and toggle modules. Click a card for its detail dialog with every option. |
| **Wardrobe** | Accent color, HUD opacity, panel corner radius, HUD background and text shadow toggles, plus a live preview. |
| **Waypoints** | Add waypoints (current position or manual coordinates), color them, show/hide each one and delete them. Waypoints are drawn in the world with a distance readout. |
| **Browser** | Open any URL in the system browser, plus a grid of quick links. |
| **Profiles** | Save the whole configuration as a named profile, load, copy (export to clipboard), import from clipboard and delete. |
| **Settings** | Rebind the three key mappings, save/reload/reset the configuration, and open the config, data and screenshots folders. |
| **HUD Editor** | Drag widgets to move them, scroll (or `-`/`=` / `[`/`]`) to resize the selected one, nudge with the arrow keys (hold Shift for 5 px steps), toggle grid snapping and reset the layout. Opened with **Right Ctrl** or from the Modules page. |

### Modules

**HUD** (all widgets can be moved and scaled in the HUD editor):

| Module | Options |
| --- | --- |
| Watermark | client name, accent/white color |
| FPS | label, frame time |
| Coordinates | decimals, dimension label |
| Direction | yaw/pitch numbers, facing axis |
| Speed | unit (blocks/s, km/h, blocks/tick) |
| Biome | biome id |
| Time | 24-hour / 12-hour clock, in-game day |
| Ping | show label, color by latency |
| TPS | show estimate label |
| Health | numeric health, absorption |
| Effects | show amplifier level |
| Armor | show durability percent, show empty slots |
| Keystrokes | show mouse buttons, show space bar |
| Target | show health, show distance |
| Inventory | show hotbar as a row |
| Durability | item name, count, durability percent |
| Tab Info | show coordinates, show ping |

**Visual:** Fullbright (mirrors Horizon's own fullbright setting and restores your previous setting when turned off), Menu Blur (blurs the world behind the Fola menu).

**Gameplay:** Copy Coordinates (press `Z` to copy `x y z`).

**Chat & Tab:** Chat Prefix (prepended to outgoing chat, never to `/commands`), Longer Chat (512 / 1024 / 2048 lines of chat history), Wide Tab Ping (40 / 56 / 72 px latency column).

### Default keybinds

| Action | Default key |
| --- | --- |
| Toggle menu | `Right Shift` |
| HUD editor | `Right Ctrl` |
| Copy coordinates | `Z` (only while the module is enabled) |

All three can be rebound from **Settings** (any keyboard key or mouse button).

## Building

Requirements: the Horizon launcher (`horizon-launcher` on `PATH`) with its pinned native Rust toolchain installed (`horizon-launcher rust install`).

```powershell
horizon-launcher native-lock .
horizon-launcher native-build . --version nightly-2026-12-20-c666da0 --trust-native-code -v
```

The build compiles the mod against the selected Horizon version's prebuilt game and installs it into that version as a native mod: `folaclient.dll` is placed in the version folder, recorded in `native-mods.json`, and the source package is copied to `horizon-native-mods/folaclient`. The launcher then selects the new build for the Horizon instance, so it is active the next time you press Play. On success the launcher prints `native-<commit>-<hash> built and selected for its instance.`

No `.hmod` archive is produced by this route; the launcher installs the compiled mod directly into its versions folder. Launch the game from the launcher (or with `horizon-launcher play`).

## Configuration

Everything is stored in `config/folaclient/config.json` inside Horizon's client folder (use **Settings → Open config folder** to find it). The file holds the enabled state, position, scale and options of every module, the HUD style, waypoints, profiles and the HUD editor's snap setting. Changes are saved automatically.

## Compatibility notes

- Package manifest: `api = "0.2"`, `side = "client"`, `game = "26.3"`.
- No `[[native.mixin]]`, no `module`/`bridge`/`loop` blocks and no `horizon-internals` dependency.
- The launcher's build record lists no internal hooks for this mod (`internals: []`), so its fit test can recompile the mod against other Horizon builds automatically.
- Verified with Horizon `nightly-2026-12-20-c666da0` (build `native-c666da0-62d1f7152d89`, Rust 1.99.1).
- Client-side only: the mod never sends extra packets and keeps all features cosmetic/utility (HUD, chat formatting, clipboard, fullbright, waypoints).

## Project layout

```
horizon-mod.toml          package manifest
Cargo.toml                crate manifest (depends only on horizon-mod-api)
icon.png                  package icon (256x256)
assets/folaclient/lang/   translation keys for the key mappings
src/model.rs              module catalog, state, actions, config/profile serialization
src/store.rs              config file load/save through the host config API
src/theme.rs              virtual 640x360 canvas, color palette, drawing helpers
src/hud.rs                HUD widget rendering, editor widgets, waypoint projection
src/ui.rs                 menu layout, hit testing, click/key/text handlers
src/lib.rs                mod state, keybinds, settings, all Horizon hooks
```
