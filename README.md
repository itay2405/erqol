<div align="center">

# ⚔️ erqol

**Quality-of-life mod for Elden Ring, offline play**

Quest tracker · world map & minimap · choice warnings before you miss things · enemy posture bars ·
straight from launch into your save · automatic save backups · and many small fixes

![Game](https://img.shields.io/badge/Elden%20Ring-exe%202.7.2.0-c8aa6e)
![DLC](https://img.shields.io/badge/Shadow%20of%20the%20Erdtree-supported-8a6d3b)
![Loader](https://img.shields.io/badge/loader-Mod%20Engine%202-555)
![Rust](https://img.shields.io/badge/Rust-2024%20edition-b7410e)
![Mode](https://img.shields.io/badge/offline%20only-red)

<img src="docs/hud.jpg" width="900" alt="In-game HUD: compass with directions, minimap, quest tracker and a choice warning">

</div>

> [!WARNING]
> **Offline only.** erqol changes game code and params. Never play online with it, or Easy Anti-Cheat may flag your account.
> Mod Engine 2 starts the game without EAC, so you are offline automatically.

---

## Contents

- [Features](#-features)
- [Install](#-install)
- [Keys](#-keys)
- [Settings](#-settings)
- [Save backups](#-save-backups)
- [Game updates](#-game-updates)
- [Building from source](#-building-from-source)
- [Optional: map art and navigation packs](#-optional-map-art-and-navigation-packs)
- [How it works](#-how-it-works)
- [Troubleshooting](#-troubleshooting)

---

## ✨ Features

### Straight into the game
| | |
|---|---|
| **Skip intro logos** | The publisher and studio logos are skipped. |
| **Auto-continue** | Confirms *Press any button*, the *previous session did not end properly* and *unable to start in online mode* notices, then picks **Continue**. Press any key or pad button during start-up to stay on the title screen instead. It only runs when you already have a save. |
| **Save backups** | Each launch copies your save into `erqol\save_backups\` and keeps the newest 10. |

### Journal & mod manager (`F6`)
Pages are grouped in a sidebar by what you're doing: **Journey** (Overview, Where to go), **World** (Map, Bosses, Sites of grace, Collectibles, Find an item, My pins), **Quests** (Quests, Characters, Choices, Endings, Flowchart), **Character** (Inventory, Equipment, Loadouts, Armor optimizer, Build planner, Game menus) and **Cheats** (Player, Runes and shops, Item Gib, Base game, Shadow of the Erdtree), with **Settings** (Interface, HUD, Gameplay, Display, Keys, Setup) at the bottom. Open a group to see its pages; each group remembers the page you used last. Every page has a heading, sections with clear titles, and its explanation behind the **ⓘ** next to the title. Drag the header to move the window. Settings → Interface: **text size** (14–24 px, default 21; the layout follows it), the **font** for the menu and for the HUD (default Inter, drawn for screens and clear at small sizes; also Atkinson Hyperlegible, Segoe UI, Verdana, Calibri, Tahoma or the game-style Garamond; they switch live), and **Hide extra details** (on by default: item lore, sell prices and storage limits stay hidden; effects, stats and warnings always show). Keyboard: `Tab` / arrows move between controls, `Enter` activates, `Esc` closes. `F6` reopens the page you used last, even after a restart. The search box at the top of the sidebar (`Ctrl+F`) filters every page and shows the number of matches next to each page.

**First-time setup.** The first time you load a character, a short setup walks you through it: text size and fonts, what you want on screen (tracker, minimap, compass, enemy bars, …) and which gameplay changes you want (rune loss, fall damage, respawn, camera, logos, ultrawide, …). Nothing is hidden: everything you turn off stays in Settings, and **Settings → Setup → Open setup** runs it again.

| | |
|---|---|
| **Overview** | Your character (level, runes, what the next level costs), your progress (play time, bosses, graces, quests, deaths) and this session at a glance, with the next five things to do and a **Go** button for each. |
| **World map** | The game's own map art: Lands Between, underground and the Realm of Shadow. Pan and zoom, graces, bosses, item spots, pins, and every **lift and ladder** (toggle). Click to set a waypoint, right-click to pin a spot. |
| **Quests** | Main story, every ending and plus the DLC: **43 character questlines** (33 base game, 10 Shadow of the Erdtree), each checked step by step against the wiki, with missable steps, where the NPC moves next and what locks the questline out. Steps tick themselves from game flags, items received and the conversations you had. Steps the game doesn't record can be ticked by hand. |
| **Flowchart** | **All questlines** side by side, like a printed quest guide: one colored column per questline, rows lined up on the big story bosses (Godrick, Rennala, Radahn, …) so you see what to do before each, boss steps as gold ribbons, missable steps dashed, ✓ / ✕ for done and lost, lines to the questlines a step needs first, and the endings each one unlocks. Arrows show the order down each column and route "needs first" links through the gaps between boxes; hover a column, or any part of an arrow, to light it up. Names stay pinned while you scroll; **mouse wheel zooms** around the cursor, drag to pan; click a step to set its waypoint, a name to open it. **One questline** shows a single quest top to bottom with each choice and its options side by side. |
| **Choices** | The 54 decisions and points of no return that lock content: what each option costs, which quests it ends, and what you already chose. Decisions you haven't reached yet stay hidden (no spoilers) unless you tick *Show ones I haven't reached*. |
| **Warnings** | A banner warns *before* a point of no return, and only while it matters: when you are close to it (same map, real 3D distance, so no warnings through floors or from the next valley), or the affected questline is under way. Several warnings at one spot are all listed. NPC summon-sign warnings use the same condition the game checks before it places the sign. |
| **Item finder** | Type any item, weapon, spell, talisman or armor: **how to get it** (which boss drops it, which merchant sells it and after what, Enia's remembrance trades, NPC quest rewards, Teardrop Scarabs, enemy drops) with a waypoint, plus every one of 2,600+ world pickups, nearest first. Sources come from the game's own item lots and shops, named with the community's Paramdex tables. |
| **Magic Storage** (`F3`) | Everything you carry and everything in the storage chest in one table. Search, filter by category / place / equipped, sort by name, newest, weight, attack, absorption or quantity. Copies of the same item are **one row** (with how many you carry and keep in the chest) unless they're upgraded, infused or fitted with an Ash of War differently; the Ash of War shows on the item. Each item shows **what it does to you**, worked out from the game's effect data (e.g. *Okina Mask: Dexterity +3, Focus −50*; *Radagon's Soreseal: Vigor, Endurance, Strength, Dexterity +5, damage taken +15%*) plus the game's own effect line, and items from Shadow of the Erdtree carry a **DLC** tag; weapons show their attack with your stats (compared with your right hand), scaling, requirements, **damage types** (standard / strike / slash / pierce), **status buildup** (bleed, frost, poison, …) at their upgrade level, guard and critical, and the stones for the next upgrade; armor shows the equip load and roll you'd get wearing it. **Equip straight from the list**: weapons (right/left 1-3), arrows and bolts, armor, talismans, quick items and pouch, through the same game functions the Equipment menu uses (checked against the game's own equipped-item indices first; on a mismatch it turns itself off). Items in the storage chest are shown, and **Open storage chest** (top right) opens the game's own chest from anywhere to move them. **Equipment** view: every slot as a card (hands, ammo, armor, talismans, all 10 quick items, 6 pouch slots, Great Rune); click one to pick what fits it. **Loadouts**: save your whole set under a name and put it back on with one click (per character, in `erqol_loadouts.txt`). **Armor optimizer**: the best head/chest/arms/legs you carry for one damage type, all types or poise, within a light, medium or heavy roll. |
| **Build path** | **118 meta builds**, at least 20 per main attribute (Strength, Dexterity, Intelligence, Faith, Arcane), taken from the community's build lists and tier lists, base game and Shadow of the Erdtree, shown as a **tier list** (S to D, averaged from six community tier lists for patches 1.14–1.17.2, DLC builds tagged, filter by attribute, description on hover). Pick one and it plans your character through the game, stage by stage: which attribute to level next (stage targets rise toward the build's final spread and never sit below what that stage's gear needs), what to get and where with a waypoint, the gear's real requirements and attack rating with your stats, what to upgrade and how many smithing stones you have, and which weapons to use until the build's own gear is in your hands. |
| **Where to go** | Lost after Limgrave? Every region with the level it's usually played at, how many of its graces you've found, whether it's *right for you*, *too early* or *below your level*, and **Go** to the nearest grace you haven't found there. It also tells you when you're under-leveled where you stand. |
| **Collectibles** | Golden Seeds, Sacred Tears, Memory Stones, Larval Tears, Stonesword Keys, Ancient Dragon stones, pots, gloveworts, Scadutree Fragments and more: found / total from your save and a waypoint to the nearest one left. |
| **Bosses / graces** | Checklists of 212 bosses and 419 graces, with what you have found. Each boss shows what it's **weak to** and how many **tries** you've had at it (deaths near it before it falls); hover it for its full damage negation and status resistances (from the game's own data). |
| **Game menus** | Rebirth (respec), storage chest and level up from anywhere, and pause the game. |
| **Cheats** | For offline play, using the same game hooks as the community's Hexinton cheat table, on five pages. **Player:** no death, infinite stamina, FP, consumables and arrows, one-hit kills, enemies don't notice you, freeze enemies. **Runes and shops:** add or take runes (quick +10k / +100k / +1M or an exact amount), free shopping and no stat requirements (both undone when switched off). **Item Gib:** search any item (filter base game / Shadow of the Erdtree), then add it with quantity, upgrade level and affinity (double-click a row to add one). **Base game** and **Shadow of the Erdtree:** add every weapon, armor piece, talisman, spell, Ash of War, spirit ash, consumable or material of that expansion at once, optionally fully upgraded; the DLC page also sets your **Scadutree Blessing** (0–20) and **Revered Spirit Ash Blessing** (0–10). The sidebar shows how many cheats are on. Items and runes go into your save at the game's next autosave. |

<div align="center">
<img src="docs/map.jpg" width="49%" alt="World map tab"> <img src="docs/flowchart.jpg" width="49%" alt="Quest flowchart tab">
<img src="docs/items.jpg" width="49%" alt="Item finder tab">
</div>

### Navigation
- **Real walking routes** over the game's own navmeshes (the ones enemies path on): around cliffs, holes and walls instead of a straight line. The route shows on the compass, minimap, full map and as a trail of markers in the world. **Lifts and ladders** (including both Grand Lifts) are built into the routes from the map files, so a route rides the lift instead of walking around the mountain; the tracker says "Take the lift up in 80 m". Drops and waygates are learned the first time you use them. Needs the [navigation pack](#-optional-map-art-and-navigation-packs); without it, directions are straight-line.
- **Auto-walk** follows the same route with a virtual stick, jumps once if blocked, and stops at the destination, at a lift, ladder or portal you have to use yourself, or when you touch the stick.
- **Compass bar** with turn-by-turn direction ("Turn right 40° · 320 m · 12 m up") to the followed quest, a waypoint, item or boss.
- **Minimap** (`F7`) with graces, bosses, pins, lifts and ladders, the quest target and your route. Zoom with `-` / `=`.
- **Quest tracker** under the minimap that follows the quests you are working on. For each quest it shows the current step, a live direction arrow and distance, height, fast-travel hints, when to return to an NPC, and warnings before a choice.
- **Notifications** when a quest step ticks itself, in the style of the game's own notices.
- Runes still needed for your next level.

### Combat & HUD (`F8`)
- **Stance (posture) and status buildup bars** under the game's enemy HP bars, and a boss panel over the boss bar.
  They are drawn in the game's own style: a dark trough with no box, a silver rule underneath, and the game's status colors.
- Popups when a status procs or a stance breaks, and damage numbers.
- Everything erqol draws uses a Garamond serif and the game's notice style: dark bands that fade at the ends, with thin gold rules.
  Garamond comes with Office; without it, erqol falls back to Palatino or Georgia.

<div align="center"><img src="docs/settings.jpg" width="80%" alt="Mod manager settings"></div>

### Gameplay tweaks
| Tweak | Default |
|---|---|
| No rune loss on death | on |
| No fall damage (bottomless pits still kill) | on |
| Fast respawn | on |
| Ultrawide, no black bars | on |
| FPS limit | 144 |
| Full refresh rate in exclusive fullscreen | on |
| No camera auto-rotate while moving | on |
| Field of view (×0.8 to ×1.5, live) | ×1.00 |
| Stack size multiplier for consumables (flasks excluded, capped at 999) | ×1 (off) |
| Auto-run (`F11`; press `W` or `S` to stop) | |
| Low HP warning: red pulsing screen edges below a set HP (10-60%) | on, 30% |
| Pause anywhere (`F9`) | |

---

## 📦 Install

**You need:**
- Elden Ring on Steam, current patch (`eldenring.exe` file version **2.7.2.0**; right-click the exe → Properties → Details).
- [**Mod Engine 2**](https://github.com/soulsmods/ModEngine2/releases).
- `erqol.dll`, from [Releases](../../releases) or [built yourself](#-building-from-source).

**Steps:**
1. **Install Mod Engine 2.** Extract it into the game folder so `modengine2_launcher.exe` sits next to `eldenring.exe`:
   ```
   …\steamapps\common\ELDEN RING\Game\
   ```
2. **Add erqol.** Create the folder `Game\erqol\` and put `erqol.dll` in it (and `erqol_map.pak`, if you have it).
3. **Register the DLL.** Open `Game\config_eldenring.toml` and set:
   ```toml
   [modengine]
   external_dlls = [
     "erqol\\erqol.dll",
   ]
   ```
4. **Play.** Start the game with `launchmod_eldenring.bat`. After about 20 seconds you are in your last save.

Settings are saved to `Game\erqol\erqol.toml` the first time you change something. The log is `Game\erqol\erqol.log`.

**Uninstall:** remove the line from `external_dlls`, or delete the `erqol` folder. Your saves are never modified.

---

## 🎮 Keys

| Key | Action |
|---|---|
| `F6` | Mod manager: map, quests, NPCs, endings, bosses, graces, items, Magic Storage, flowchart, choices, pins, tools, settings and keys |
| `F10` | Mod manager on the map tab |
| `F5` | Journal |
| `F7` | Minimap on/off |
| `-` / `=` | Minimap zoom |
| `F8` | Enemy bars on/off |
| `F9` | Pause |
| `F11` | Auto-run (keyboard): holds forward until you press it again, `W` or `S` |
| `F3` | Magic Storage |

Change any of them in **F6 → Keys**.

---

## ⚙️ Settings

Every option is in **F6 → Settings** (Interface, HUD, Gameplay, Display, Keys, Setup). Changes apply live and are saved to `erqol.toml`; you can also edit that file directly.

<details>
<summary><b>All settings in <code>erqol.toml</code></b></summary>

| Key | Default | |
|---|---|---|
| `no_rune_loss` | `true` | |
| `no_fall_damage` | `true` | |
| `fall_pit_depth` | `120.0` | a drop deeper than this (in metres) still kills |
| `fast_respawn` | `true` | |
| `ultrawide` | `true` | |
| `fps_limit` | `144` | 60 is the game's own limit |
| `unlock_fullscreen_refresh` | `true` | |
| `skip_intro_logos` | `true` | takes effect at the next launch |
| `auto_continue` | `true` | |
| `save_backups` | `10` | `0` turns backups off |
| `disable_camera_auto_rotate` | `true` | |
| `disable_camera_reset` | `false` | lock-on with no target doesn't reset the camera |
| `fov_scale` | `1.0` | 0.8 to 1.5 |
| `stack_multiplier` | `1` | 1 to 10 |
| `autorun_key` | `F11` | |
| `storage_key` | `F3` | Magic Storage |
| `low_hp_warning`, `low_hp_at` | `true`, `0.3` | Red screen edges below this HP fraction |
| `status_overlay`, `show_posture`, `damage_numbers` | `true` | |
| `overlay_range` | `40.0` | metres |
| `minimap`, `quest_tracker`, `nav_compass`, `auto_follow`, `show_level_cost` | `true` | |
| `rune_reminder` | `true` | "Runes at risk" under the minimap when you carry two level-ups' worth (only with `no_rune_loss` off) |
| `ui_font_size` | `21.0` | Text size in the mod manager (14–24) |
| `window_opacity` | `0.97` | Mod manager background opacity (0.4–1) |
| `window_size` | `0` | Mod manager size: 0 auto, 1 small, 2 medium, 3 large, 4 full |
| `minimap_opacity` | `1.0` | Minimap opacity (0.2–1) |
| `setup_done` | `false` | Set once the first-time setup is finished or skipped |
| `ui_font`, `hud_font` | `"Inter"` | Menu and HUD typeface: `Inter`, `Atkinson Hyperlegible`, `Segoe UI`, `Verdana`, `Calibri`, `Tahoma`, `Garamond` (each is scaled to the same text width, so layouts hold) |
| `hide_extra` | `true` | Hide item lore, sell prices and storage limits |
| `tracker_hide_boss` | `true` | Hide the quest tracker in boss arenas |
| `cheat_no_death`, `cheat_one_hit`, `cheat_stamina`, `cheat_fp`, `cheat_items`, `cheat_arrows`, `cheat_hidden`, `cheat_freeze`, `cheat_free_shops`, `cheat_no_reqs` | `false` | The Cheats page toggles |
| `minimap_range` / `minimap_size` | `200.0` / `170.0` | |
| `journal_key`, `manager_key`, `map_key`, `minimap_key`, `overlay_toggle_key`, `pause_key` | `F5` `F6` `F10` `F7` `F8` `F9` | |

</details>

Your progress is stored per character next to the DLL:
- `erqol_journal.toml`: ticked steps and pins
- `erqol_talk.toml`: conversations had
- `erqol_view.toml`: map view

---

## 💾 Save backups

On every launch, erqol copies `%APPDATA%\EldenRing\<steam id>\ER0000.sl2` (and `.co2`) to:

```
Game\erqol\save_backups\<steam id>\<YYYY-MM-DD_HH-MM-SS>\
```

It keeps the newest `save_backups` copies (10 by default).

**To restore a backup:**
1. Close the game.
2. Copy the files from a backup folder back into `%APPDATA%\EldenRing\<steam id>\`.

---

## 🛡️ Game updates

erqol is built so a game patch can't crash your game:

- **Byte patches** (rune loss, respawn, logos, FPS, ultrawide, camera) find their code by pattern and check the original bytes before writing. If a patch no longer matches, it is skipped and logged.
- **Everything else** (overlay, map, tracker, menus) reads game structures through [fromsoftware-rs](https://github.com/vswarte/fromsoftware-rs) at known offsets. These change with every game update. erqol checks the exe version first. On a version it doesn't know, it runs only the self-checking byte patches and shows a one-time notice. The game itself starts and plays normally.
- Every per-frame task runs behind a panic guard, so a bug skips that frame's work instead of crashing the game.

**To support a new game version:**
1. Bump the `fromsoftware-rs` revision in `Cargo.toml` once it supports the new exe.
2. Add the version to `src/version.rs`.
3. Rebuild.

---

## 🔤 Font

Two fonts are built in, both under the SIL Open Font License: [Inter](https://rsms.me/inter/) by Rasmus Andersson (the default; `fonts/Inter-OFL.txt`) and [Atkinson Hyperlegible](https://www.brailleinstitute.org/freefont/) by the Braille Institute (`fonts/Atkinson-OFL.txt`).

## 🔨 Building from source

**Requirements:**
- Windows 10/11 (x64).
- [Rust](https://rustup.rs) stable, 1.85 or newer (edition 2024), with the `x86_64-pc-windows-msvc` toolchain.
- Visual Studio Build Tools with the **Desktop development with C++** workload (MSVC linker and Windows SDK).
- Git. Cargo fetches `fromsoftware-rs` and `hudhook` from GitHub at pinned commits.

**Build:**
```powershell
git clone https://github.com/itay2405/erqol.git
cd erqol
cargo test --release      # unit tests
cargo build --release     # -> target\release\erqol.dll
copy target\release\erqol.dll "C:\Program Files (x86)\Steam\steamapps\common\ELDEN RING\Game\erqol\"
```

**Check the quest data** (all references to bosses, graces, items, flags and conversations; reads your game files, and `python talkesd.py` first enables the conversation check):
```powershell
cd tools\mapx
python validate_quests.py ..\..\data\quests.toml ..\..\data\npcs.toml
```

---

## 🗺️ Optional: map art and navigation packs

The world map and minimap use the game's own map art, and routes use the game's own navmeshes. Neither can be redistributed, so you build the packs yourself from your game files. The builds only read the game archives.

```powershell
pip install cryptography Pillow numpy        # Python 3.14+
cd tools\mapx
python build_pack.py "C:\Program Files (x86)\Steam\steamapps\common\ELDEN RING\Game\erqol\erqol_map.pak"
```

Navigation pack (about 10 minutes, 12 MB):
```powershell
python navgraph.py "C:\Program Files (x86)\Steam\steamapps\common\ELDEN RING\Game\erqol\erqol_nav.bin"
```

Set `ER_GAME` if your game is installed somewhere else. Without the map pack, the map shows markers on a plain background; without the navigation pack, directions are straight-line.

---

## 🧭 How it works

| File | What it does |
|---|---|
| `src/lib.rs` | DLL entry: config, backups, patches, version gate, hooks, per-frame tasks |
| `src/features.rs`, `src/patch.rs` | AOB-located, byte-verified code patches |
| `src/autoload.rs` | Auto-continue: presses confirm through the game's own DirectInput keyboard reads |
| `src/backup.rs` | Save backups and pruning |
| `src/version.rs` | Exe version gate |
| `src/world.rs` | World model, twice a second: player position, graces, bosses, pickups, inventory, quest state |
| `src/quests.rs` + `data/*.toml` | Quest, step and choice definitions and their conditions (`flag:`, `boss:`, `grace:`, `item:`, `talk:`) |
| `src/talk.rs` | Remembers which dialogue scripts you have heard, per character |
| `src/nav.rs` | Routes: A* over the navmesh graph on a worker thread, learned lifts / ladders / portals |
| `src/equip.rs` | Equipping through the game's own equip functions (signatures from [The Grand Archives](https://github.com/The-Grand-Archives/Elden-Ring-CT-TGA) cheat table), run on the game thread after an index self-check |
| `src/items.rs` | Item stats from the game's params, attack-rating formula, upgrade costs, slot fitting, armor optimizer |
| `src/ui/gear.rs` | Magic Storage equipment cards, loadouts and armor optimizer |
| `src/ui.rs`, `src/ui/*` | Overlay, compass, minimap and the mod manager (hudhook + Dear ImGui on DX12) |
| `src/status.rs`, `src/overlay.rs` | Enemy bars, damage numbers |
| `tools/mapx/` | Python extractors for map art, item locations and talk scripts, and the quest validator |

The dev test harness (`src/dev.rs`, `src/vpad.rs`, `tools/*.py`) is inactive unless a file named `erqol_dev` sits next to the DLL.

**Performance:**
- The world refresh averages under 1 ms, twice a second, on the game thread.
- Names are shared, place flags are re-read in rotation, and the inventory is rebuilt only when it changes.
- Drawing is plain ImGui.

---

## ❓ Troubleshooting

| Problem | Fix |
|---|---|
| Nothing happens, no `erqol.log` | Start the game with `launchmod_eldenring.bat`, not Steam. Check `external_dlls` in `config_eldenring.toml`. |
| *erqol: Unsupported game version* | The game was updated. Only the byte patches are active until erqol is updated; see [Game updates](#-game-updates). |
| Auto-continue doesn't start | It needs an existing save, and the game window must have focus. Any key press during start-up cancels it. |
| Map is plain | Build the [map art pack](#-optional-map-art-and-navigation-packs). |
| A quest step is wrong | Tick it by hand in **F6 → Quests**. Steps the game doesn't record are marked *manual*. |

<div align="center"><sub>Not affiliated with FromSoftware or Bandai Namco. For single-player, offline use.</sub></div>
