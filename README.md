# erqol: Elden Ring QoL (offline, 1.17.2 / exe 2.7.2.0, DLC)

Loaded by Mod Engine 2 (`config_eldenring.toml` → `external_dlls = ["erqol\\erqol.dll"]`). Settings: `Game\erqol\erqol.toml`.

| Feature | How |
|---|---|
| No rune loss, fast respawn, ultrawide, FPS cap (144), fullscreen refresh, skip logos, no camera auto-rotate | code patches at load (`src/features.rs`) |
| No fall damage (pits still kill) | HitMtrlParam `disable_fall_damage` |
| Posture + status buildup bars under the game's enemy HP bars, boss panel, proc/stance-break popups, damage numbers | `status.rs` + `overlay.rs` (F8) |
| Journal: quests (main, endings, NPC, DLC) with auto progress, boss/grace checklists, inventory+storage search, map pins | `F5`, `world.rs`, `quests.rs`, `data/quests.toml` |
| Rebirth (respec), storage chest, level up from anywhere | Journal → Tools (ESD talk commands, `menu.rs`) |
| Quest tracker, waypoint diamond + direction arrow, nearest-grace hint, minimap with graces/bosses/pins/route | `ui.rs`; F7 minimap, `-`/`=` zoom |
| Pause anywhere | F9 (the game's own world-update branch) |
| Mod manager: frees the mouse; full world map (game art, pan/zoom, graces/bosses/pins/quest targets, click = waypoint, right-click = pin), quests, NPCs, endings, bosses, graces, items, pins, tools, every setting (applied live, saved to `erqol.toml`) and key rebinding | F6 (F10 opens it on the map), `ui/mapview.rs`, `ui/settings.rs` |
| Runes needed for the next level under the minimap | `ui.rs` |

Quest steps tick themselves from boss/grace flags and the save's "item received" flags (items carried into NG+ or added from outside the game don't count); steps without a reliable signal are ticked by hand (saved per character in `erqol_journal.toml` / `erqol_progress.toml`).

Build: `cargo build --release`, copy `target\release\erqol.dll` to `Game\erqol\`. Dev harness (`tools/`, `src/dev.rs`, `src/vpad.rs`) is active only when a file named `erqol_dev` sits next to the DLL.
