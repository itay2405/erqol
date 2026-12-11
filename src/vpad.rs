//! Virtual Xbox controller: hooks XInputGetState inside the game process and ORs in synthetic
//! buttons/sticks (dev harness and auto-continue). Nothing leaves the game process.
use std::sync::{Mutex, Once, OnceLock, atomic::{AtomicBool, Ordering::Relaxed}};

use retour::GenericDetour;
use windows::{Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW}, core::{PCSTR, w}};

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct XInputState {
    pub packet: u32,
    pub buttons: u16,
    pub lt: u8,
    pub rt: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
}

type GetState = extern "system" fn(u32, *mut XInputState) -> u32;

/// Synthetic pad state for user 0: buttons held and sticks.
pub static PAD: Mutex<XInputState> = Mutex::new(XInputState { packet: 0, buttons: 0, lt: 0, rt: 0, lx: 0, ly: 0, rx: 0, ry: 0 });
/// Report a pad on slot 0 even if none is plugged in (dev harness; auto-continue while it runs).
static FAKE_PAD: AtomicBool = AtomicBool::new(false);
/// A real pad button was pressed (auto-continue cancels on it).
static USER: AtomicBool = AtomicBool::new(false);
static INSTALLED: AtomicBool = AtomicBool::new(false);
pub fn set_fake_pad(on: bool) { FAKE_PAD.store(on, Relaxed); }
/// Auto-walk's left stick and buttons, merged over PAD (which the dev harness rewrites every frame).
pub static STEER: Mutex<(i16, i16, u16)> = Mutex::new((0, 0, 0));
/// The real left stick was pushed (auto-walk hands control back).
static STICK: AtomicBool = AtomicBool::new(false);
pub fn stick_moved() -> bool { STICK.swap(false, Relaxed) }
/// Only meaningful once the hooks are installed (dev harness); otherwise real pads aren't watched.
pub fn user_pressed() -> bool { INSTALLED.load(Relaxed) && USER.swap(false, Relaxed) }
/// Leaked detours (as addresses) so the originals can be called.
static ORIG: OnceLock<[usize; 2]> = OnceLock::new();

fn merged(user: u32, out: *mut XInputState, which: usize) -> u32 {
    let Some(d) = ORIG.get().map(|o| o[which]).filter(|p| *p != 0) else { return 1167 }; // not connected
    let d = unsafe { &*(d as *const GenericDetour<GetState>) };
    let r = d.call(user, out);
    if user != 0 {
        return r;
    }
    let mut v = *PAD.lock().unwrap();
    let steer = *STEER.lock().unwrap();
    if steer.0 != 0 || steer.1 != 0 { v.lx = steer.0; v.ly = steer.1; }
    v.buttons |= steer.2;
    if r == 0 && unsafe { (*out).buttons } & !v.buttons != 0 { USER.store(true, Relaxed); }
    if r == 0 && unsafe { ((*out).lx as i32).pow(2) + ((*out).ly as i32).pow(2) } > 14000 * 14000 { STICK.store(true, Relaxed); }
    if v.buttons == 0 && v.lx == 0 && v.ly == 0 && v.rx == 0 && v.ry == 0 && v.lt == 0 && v.rt == 0 {
        return r;
    }
    let s = unsafe { &mut *out };
    if r != 0 {
        *s = XInputState::default();
    }
    static PACKET: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    s.packet = PACKET.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    s.buttons |= v.buttons;
    s.lt = s.lt.max(v.lt);
    s.rt = s.rt.max(v.rt);
    if v.lx != 0 || v.ly != 0 { s.lx = v.lx; s.ly = v.ly; }
    if v.rx != 0 || v.ry != 0 { s.rx = v.rx; s.ry = v.ry; }
    0
}

extern "system" fn hook_by_name(user: u32, out: *mut XInputState) -> u32 { merged(user, out, 0) }
extern "system" fn hook_ex(user: u32, out: *mut XInputState) -> u32 { merged(user, out, 1) }

type GetCaps = extern "system" fn(u32, u32, *mut u8) -> u32;
static CAPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Report a standard wired gamepad on slot 0 so the game creates a pad device for it.
extern "system" fn hook_caps(user: u32, flags: u32, out: *mut u8) -> u32 {
    let d = CAPS.load(std::sync::atomic::Ordering::Relaxed);
    let r = if d != 0 { unsafe { &*(d as *const GenericDetour<GetCaps>) }.call(user, flags, out) } else { 1167 };
    if user != 0 || r == 0 || !FAKE_PAD.load(Relaxed) { return r; }
    // XINPUT_CAPABILITIES: Type, SubType, Flags, Gamepad{buttons,lt,rt,lx,ly,rx,ry}, Vibration{l,r}
    unsafe {
        std::ptr::write_bytes(out, 0, 20);
        *out = 1; // XINPUT_DEVTYPE_GAMEPAD
        *out.add(1) = 1; // XINPUT_DEVSUBTYPE_GAMEPAD
        *(out.add(4) as *mut u16) = 0xF3FF;
        *out.add(6) = 0xFF; *out.add(7) = 0xFF;
        for i in 0..4 { *(out.add(8 + i * 2) as *mut i16) = -64; }
    }
    0
}

pub fn install() {
    static ONCE: Once = Once::new();
    ONCE.call_once(install_hooks);
    INSTALLED.store(true, Relaxed);
}

fn install_hooks() {
    unsafe {
        let m = GetModuleHandleW(w!("XINPUT1_4.dll")).or_else(|_| LoadLibraryW(w!("XINPUT1_4.dll")));
        let Ok(m) = m else { crate::log!("[vpad] XINPUT1_4 not available"); return };
        let targets: [(PCSTR, GetState); 2] = [(PCSTR(c"XInputGetState".as_ptr() as _), hook_by_name), (PCSTR(100 as _), hook_ex)];
        let mut origs = [0usize; 2];
        for (i, (name, hook)) in targets.into_iter().enumerate() {
            let Some(p) = GetProcAddress(m, name) else { continue };
            let target: GetState = std::mem::transmute(p);
            match GenericDetour::new(target, hook) {
                Ok(d) => {
                    let _ = d.enable();
                    origs[i] = Box::leak(Box::new(d)) as *const _ as usize; // lives for the whole process
                }
                Err(e) => crate::log!("[vpad] hook failed: {e}"),
            }
        }
        if let Some(p) = GetProcAddress(m, PCSTR(c"XInputGetCapabilities".as_ptr() as _)) {
            if let Ok(d) = GenericDetour::<GetCaps>::new(std::mem::transmute(p), hook_caps) {
                let _ = d.enable();
                CAPS.store(Box::leak(Box::new(d)) as *const _ as usize, std::sync::atomic::Ordering::Relaxed);
            }
        }
        crate::log!("[vpad] installed XInput hooks: {:?}", origs.map(|o| o != 0));
        let _ = ORIG.set(origs);
    }
}

/// Dev-only: the game polls input only while it thinks it is the foreground window.
/// Report its own window as foreground/active, inside this process only.
mod focus {
    use retour::GenericDetour;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use windows::{Win32::{Foundation::HWND, System::LibraryLoader::{GetModuleHandleW, GetProcAddress}, UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId}}, core::{PCSTR, w}};

    type GetWnd = extern "system" fn() -> HWND;
    static GAME: AtomicUsize = AtomicUsize::new(0);
    static ORIG_FG: AtomicUsize = AtomicUsize::new(0);

    fn game_hwnd() -> Option<HWND> {
        let h = GAME.load(Ordering::Relaxed);
        if h != 0 { return Some(HWND(h as _)); }
        let h = unsafe { FindWindowW(None, w!("ELDEN RING™")) }.ok().filter(|h| !h.is_invalid())?;
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        if pid != std::process::id() { return None; }
        GAME.store(h.0 as usize, Ordering::Relaxed);
        Some(h)
    }

    /// The real foreground window (for our own hotkey focus check).
    pub fn real_foreground() -> HWND {
        let d = ORIG_FG.load(Ordering::Relaxed);
        if d == 0 { return unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }; }
        unsafe { &*(d as *const GenericDetour<GetWnd>) }.call()
    }

    extern "system" fn fake() -> HWND { game_hwnd().unwrap_or_else(real_foreground) }

    pub fn install() {
        unsafe {
            let Ok(m) = GetModuleHandleW(w!("user32.dll")) else { return };
            for (i, name) in [c"GetForegroundWindow", c"GetActiveWindow"].iter().enumerate() {
                let Some(p) = GetProcAddress(m, PCSTR(name.as_ptr() as _)) else { continue };
                if let Ok(d) = GenericDetour::<GetWnd>::new(std::mem::transmute(p), fake) {
                    let _ = d.enable();
                    let leaked = Box::leak(Box::new(d)) as *const _ as usize;
                    if i == 0 { ORIG_FG.store(leaked, Ordering::Relaxed); }
                }
            }
            crate::log!("[vpad] focus hooks installed");
        }
    }
}
pub use focus::{install as install_focus, real_foreground};
