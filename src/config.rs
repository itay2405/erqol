//! erqol.toml next to the DLL. Missing keys fall back to defaults; a missing file is created.
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Config {
    /// Keep your runes when you die (no bloodstain).
    pub no_rune_loss: bool,
    /// No damage or death from falling onto ground. Bottomless pits still kill.
    pub no_fall_damage: bool,
    /// Drops deeper than this (metres) still kill, so bottomless pits work as normal.
    pub fall_pit_depth: f32,
    /// Skip the long wait after "YOU DIED".
    pub fast_respawn: bool,
    /// Render the full width of 21:9 / 32:9 screens instead of 16:9 with black bars.
    pub ultrawide: bool,
    /// Frame-rate cap. 60 = vanilla. Turn VSync off in-game for caps above your refresh rate.
    pub fps_limit: u32,
    /// Lets exclusive fullscreen use your monitor's real refresh rate instead of 60 Hz.
    pub unlock_fullscreen_refresh: bool,
    /// Posture/status bars over enemies you're fighting, plus a panel above boss bars.
    pub status_overlay: bool,
    /// Include the stance (posture) bar.
    pub show_posture: bool,
    /// Floating damage numbers.
    pub damage_numbers: bool,
    /// Max distance (m) for enemy bars.
    pub overlay_range: f32,
    /// Key that shows/hides the whole overlay.
    pub overlay_toggle_key: String,
    /// Skip the publisher/engine logos at startup.
    pub skip_intro_logos: bool,
    /// From launch straight into your last save: confirms "Press any button", the offline/network
    /// notices and "Continue". Any key or button you press cancels it.
    pub auto_continue: bool,
    /// Copies of your save kept in erqol\save_backups (one per launch). 0 = off.
    pub save_backups: u32,
    /// Stop the camera from swinging behind you while you move.
    pub disable_camera_auto_rotate: bool,
    /// Lock-on with no target no longer snaps the camera forward.
    pub disable_camera_reset: bool,
    /// Field of view, as a multiple of the game's own (1.0 = unchanged).
    pub fov_scale: f32,
    /// Carry this many times more of each stackable consumable (1 = the game's limits; capped at 999).
    pub stack_multiplier: u32,
    /// Toggle auto-run (keyboard: holds forward until you press it again, W or S).
    pub autorun_key: String,
    /// Opens Magic Storage (everything you own, sortable, with details).
    pub storage_key: String,
    /// Journal: quests, bosses, graces, item search, pins, respec/storage/level up.
    pub journal_key: String,
    /// Pause/unpause anywhere.
    pub pause_key: String,
    /// Mod manager: takes the mouse; map, quests, NPCs, endings, settings and key bindings.
    pub manager_key: String,
    /// Opens the mod manager on the full world map.
    pub map_key: String,
    /// Compass strip at the top of the screen pointing to your target, with turn / climb hints.
    pub nav_compass: bool,
    /// Follow quests automatically when you start them; stop following finished or ended ones.
    pub auto_follow: bool,
    /// Line under the minimap with the runes still needed for your next level.
    pub show_level_cost: bool,
    /// WoW-style quest tracker on the right side of the screen.
    pub quest_tracker: bool,
    /// Minimap with graces, bosses, pins and the route to your target.
    pub minimap: bool,
    pub minimap_key: String,
    /// Minimap radius in metres at default zoom.
    pub minimap_range: f32,
    /// Minimap radius in pixels at 1080p (Shift + '=' / '-' or the journal's Tools tab change it).
    pub minimap_size: f32,
    /// Dev/testing: show bars for every living character in range.
    pub overlay_show_all: bool,
    /// Pulse the screen edges red when your HP is low.
    pub low_hp_warning: bool,
    /// HP fraction that counts as low.
    pub low_hp_at: f32,
    /// Mod manager text size in pixels at 1080p (one of ui::FONT_SIZES).
    pub ui_font_size: f32,
    /// Mod manager background opacity (0.4 to 1).
    pub window_opacity: f32,
    /// Mod manager size preset: 0 auto, 1 small, 2 medium, 3 large, 4 full screen.
    pub window_size: u8,
    /// Minimap opacity (0.2 to 1).
    pub minimap_opacity: f32,
    /// Pop-up when you carry a lot of runes you'd lose on death (only while rune loss is on).
    pub rune_reminder: bool,
    /// Hide details most players never need (item lore, sell prices, storage limits).
    pub hide_extra: bool,
    /// The first-launch setup was finished or skipped.
    pub setup_done: bool,
    /// Cheats (offline): no death, one-hit kills, no stamina / FP / item / arrow use, enemies ignore you,
    /// frozen enemies, free shops, no stat requirements.
    pub cheat_no_death: bool,
    pub cheat_one_hit: bool,
    pub cheat_stamina: bool,
    pub cheat_fp: bool,
    pub cheat_items: bool,
    pub cheat_arrows: bool,
    pub cheat_hidden: bool,
    pub cheat_freeze: bool,
    pub cheat_free_shops: bool,
    pub cheat_no_reqs: bool,
    /// Hide the quest tracker in boss arenas (near a boss you haven't beaten).
    pub tracker_hide_boss: bool,
    /// Typeface of the mod manager (one of overlay::FACES).
    pub ui_font: String,
    /// Typeface of the HUD: quest tracker, minimap, enemy bars.
    pub hud_font: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            no_rune_loss: true,
            no_fall_damage: true,
            fall_pit_depth: 120.0,
            fast_respawn: true,
            ultrawide: true,
            fps_limit: 144,
            unlock_fullscreen_refresh: true,
            status_overlay: true,
            show_posture: true,
            damage_numbers: true,
            overlay_range: 40.0,
            overlay_toggle_key: "F8".into(),
            skip_intro_logos: true,
            auto_continue: true,
            save_backups: 10,
            disable_camera_auto_rotate: true,
            disable_camera_reset: false,
            fov_scale: 1.0,
            stack_multiplier: 1,
            autorun_key: "F11".into(),
            storage_key: "F3".into(),
            journal_key: "F5".into(),
            pause_key: "F9".into(),
            manager_key: "F6".into(),
            map_key: "F10".into(),
            show_level_cost: true,
            auto_follow: true,
            nav_compass: true,
            quest_tracker: true,
            minimap: true,
            minimap_key: "F7".into(),
            minimap_range: 200.0,
            minimap_size: 170.0,
            overlay_show_all: false,
            low_hp_warning: true,
            low_hp_at: 0.3,
            ui_font_size: 21.0,
            window_opacity: 0.97,
            window_size: 0,
            minimap_opacity: 1.0,
            setup_done: false,
            rune_reminder: true,
            hide_extra: true,
            cheat_no_death: false,
            cheat_one_hit: false,
            cheat_stamina: false,
            cheat_fp: false,
            cheat_items: false,
            cheat_arrows: false,
            cheat_hidden: false,
            cheat_freeze: false,
            cheat_free_shops: false,
            cheat_no_reqs: false,
            tracker_hide_boss: true,
            ui_font: "Inter".into(),
            hud_font: "Inter".into(),
        }
    }
}

impl Config {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("erqol.toml");
        match std::fs::read_to_string(&path) {
            Ok(s) => {
                let mut c: Self = toml::from_str(&s).unwrap_or_else(|e| {
                    crate::log!("[config] erqol.toml is invalid, using defaults: {e}");
                    Self::default()
                });
                // Older files used F6 for pause; F6 is the mod manager now.
                if !s.contains("manager_key") && c.pause_key.eq_ignore_ascii_case("F6") { c.pause_key = "F9".into(); }
                c
            }
            Err(_) => {
                let cfg = Self::default();
                let _ = std::fs::write(&path, toml::to_string_pretty(&cfg).unwrap());
                cfg
            }
        }
    }

    /// Write erqol.toml (the in-game mod manager calls this when you change a setting).
    pub fn save(&self, dir: &Path) {
        let body = toml::to_string_pretty(self).unwrap_or_default();
        let text = format!("# erqol settings. Easiest to change in game: press {} (mod manager).\n# Missing keys use defaults.\n\n{body}", self.manager_key);
        if let Err(e) = std::fs::write(dir.join("erqol.toml"), text) { crate::log!("[config] save failed: {e}"); }
    }
}
