//! One-shot code patches (applied in DllMain, before the game reads them) and param tweaks.
use crate::{config::Config, patch};

pub fn apply_code_patches(cfg: &Config) {
    if cfg.no_rune_loss {
        // Death handler: `mov r8b,1; mov rdx,rbx; call <drop runes + bloodstain>` -> NOP the call.
        patch::apply("no_rune_loss", "b0 01 ? 8b ? e8 ? ? ? ? ? 8b ? ? ? 32 c0 ? 83 ? 28 c3", 5, &[0xe8], &[0x90; 5]);
    }
    if cfg.fast_respawn {
        // Respawn fade: `test rcx,rcx; je` -> always take the zero-delay branch.
        patch::apply("fast_respawn", "74 ? f3 0f 10 19", 0, &[0x74], &[0xeb]);
    }
    if cfg.ultrawide {
        // Viewport setup: skip the 16:9 aspect clamp (`test eax,eax; je` at +0x94).
        patch::apply(
            "ultrawide",
            "48 c7 45 b8 fe ff ff ff 48 89 58 10 48 89 70 18 48 89 78 20 0f 29 70 c8 48 8b",
            0x94, &[0x74], &[0xeb],
        );
    }
    if cfg.fps_limit != 60 && cfg.fps_limit >= 30 {
        // Frame limiter: `mov [rbx+1c], 0x3c888889` (1/60 s) -> 1/limit.
        let ft = (1.0f32 / cfg.fps_limit as f32).to_le_bytes();
        patch::apply("fps_limit", "c7 ? ? 89 88 88 3c eb ? 89 ? 18 eb ? 89 ? 18 c7", 3, &[0x89, 0x88, 0x88, 0x3c], &ft);
    }
    if cfg.skip_intro_logos {
        // Boot sequence: `je` 60 bytes before the logo-state setup -> NOP (techiew SkipTheIntro).
        patch::apply("skip_intro_logos", "c6 ? ? ? ? ? 01 ? 03 00 00 00 ? 8b ? e8 ? ? ? ? e9 ? ? ? ? ? 8d", -60, &[0x74], &[0x90, 0x90]);
    }
    if cfg.disable_camera_auto_rotate {
        // Camera update: drop the `movaps [rsi+150],xmm4` that writes the auto-rotate target (techiew CameraFix).
        patch::apply("camera_auto_rotate", "0f 29 ? ? ? ? ? ? 0f 28 ? ? 8b ? e8 ? ? ? ? ? 0f b6 ? ? ? ? 0f 28 ? ? 8b ? e8 ? ? ? ? ? 8b ? ? 0f 28 ? ? 8b ? e8 ? ? ? ? ? 8d ? ? ? 8b ? ? 8d", 0, &[0x0f, 0x29], &[0x90; 7]);
    }
    if cfg.disable_camera_reset {
        // `cmp byte [rsi+331],0; je` -> always jump past the reset.
        patch::apply("camera_reset", "80 ? ? ? ? ? 00 74 ? ? 8b ? e8 ? ? ? ? eb ? 0f 28 ? ? ? ? ? ? 8d", 7, &[0x74], &[0xeb]);
    }
    if cfg.unlock_fullscreen_refresh {
        // Fullscreen mode desc RefreshRate = 60/1 -> 0/1 ("any").
        patch::apply("fullscreen_refresh", "c7 ? ef 3c 00 00 00 c7 ? f3 01 00 00 00", 3, &[0x3c, 0, 0, 0], &[0; 4]);
    }
}

/// Param tweaks; returns true once applied (params load a while after boot).
pub fn apply_params(cfg: &Config) -> bool {
    use eldenring::cs::{HitMtrlParam, SoloParamRepository};
    use fromsoftware_shared::FromStatic;
    let Ok(repo) = (unsafe { SoloParamRepository::instance_mut() }) else { return false };
    let mut n = 0;
    if cfg.no_fall_damage {
        for (_, row) in repo.rows_mut::<HitMtrlParam>() {
            row.set_disable_fall_damage(true);
            n += 1;
        }
        if n == 0 {
            return false; // not loaded yet
        }
    }
    crate::log!("[params] no_fall_damage applied to {n} floor materials");
    true
}
