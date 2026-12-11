//! While the journal is open, stop the game from re-centring/clipping/hiding the OS cursor so the
//! mouse can be used in the window, and keep keyboard/mouse from reaching the game.
//! Hooks are installed once and pass through otherwise.
use std::sync::OnceLock;

use retour::GenericDetour;
use windows::{Win32::{Foundation::RECT, System::LibraryLoader::{GetModuleHandleW, GetProcAddress}}, core::{PCSTR, w}};

type SetPos = extern "system" fn(i32, i32) -> i32;
type Clip = extern "system" fn(*const RECT) -> i32;

static SET_POS: OnceLock<&'static GenericDetour<SetPos>> = OnceLock::new();
static CLIP: OnceLock<&'static GenericDetour<Clip>> = OnceLock::new();

fn active() -> bool { crate::hotkeys::journal_open() }

extern "system" fn set_pos(x: i32, y: i32) -> i32 {
    if active() { return 1; }
    SET_POS.get().map(|d| d.call(x, y)).unwrap_or(0)
}

extern "system" fn clip(r: *const RECT) -> i32 {
    let r = if active() { std::ptr::null() } else { r };
    CLIP.get().map(|d| d.call(r)).unwrap_or(0)
}

/// Called every frame from the game thread while the journal is open: release any clip.
pub fn release() {
    if active() { if let Some(d) = CLIP.get() { d.call(std::ptr::null()); } }
}

pub fn install() {
    unsafe {
        let Ok(m) = GetModuleHandleW(w!("user32.dll")) else { return };
        let get = |n: &std::ffi::CStr| GetProcAddress(m, PCSTR(n.as_ptr() as _));
        if let Some(p) = get(c"SetCursorPos") {
            if let Ok(d) = GenericDetour::<SetPos>::new(std::mem::transmute(p), set_pos) {
                let d: &'static _ = Box::leak(Box::new(d));
                let _ = d.enable();
                let _ = SET_POS.set(d);
            }
        }
        if let Some(p) = get(c"ClipCursor") {
            if let Ok(d) = GenericDetour::<Clip>::new(std::mem::transmute(p), clip) {
                let d: &'static _ = Box::leak(Box::new(d));
                let _ = d.enable();
                let _ = CLIP.set(d);
            }
        }
        let di = dinput::install();
        crate::log!("[cursor] hooks: setpos={} clip={} dinput={di}", SET_POS.get().is_some(), CLIP.get().is_some());
    }
}

/// DirectInput keyboard/mouse reads return "nothing pressed" while the journal is open, and can
/// report one extra key as held (auto-continue).
/// The device vtable is shared by every IDirectInputDevice8W, so we take it from a throwaway
/// keyboard device of our own.
pub mod dinput {
    use std::{ffi::c_void, sync::OnceLock};
    use retour::GenericDetour;
    use windows::{Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW}, core::{GUID, PCSTR, w}};

    type Create = unsafe extern "system" fn(*mut c_void, u32, *const GUID, *mut *mut c_void, *mut c_void) -> i32;
    type CreateDevice = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void, *mut c_void) -> i32;
    type GetState = extern "system" fn(*mut c_void, u32, *mut c_void) -> i32;
    type GetData = extern "system" fn(*mut c_void, u32, *mut c_void, *mut u32, u32) -> i32;

    static STATE: OnceLock<&'static GenericDetour<GetState>> = OnceLock::new();
    /// DIK scan code reported as held on the keyboard (auto-continue), 0 = none.
    pub static INJECT_KEY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
    /// A real key or mouse button was down in a read (before our injection); auto-continue cancels on it.
    pub static USER_INPUT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    /// Auto-run: hold forward (W) until the player presses W or S themselves.
    pub static AUTORUN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    /// Auto-run is steering along a route with the virtual pad instead of holding W.
    pub static STEER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static DATA: OnceLock<&'static GenericDetour<GetData>> = OnceLock::new();

    const IID_DI8W: GUID = GUID::from_u128(0xBF798031_483A_4DA2_AA99_5D64ED369700);
    const SYS_KEYBOARD: GUID = GUID::from_u128(0x6F1D2B61_D5A0_11CF_BFC7_444553540000);

    extern "system" fn get_state(dev: *mut c_void, n: u32, buf: *mut c_void) -> i32 {
        let r = STATE.get().map(|d| d.call(dev, n, buf)).unwrap_or(-1);
        if r >= 0 && super::active() && !buf.is_null() { unsafe { std::ptr::write_bytes(buf as *mut u8, 0, n as usize) }; }
        if r >= 0 && !buf.is_null() {
            let b = unsafe { std::slice::from_raw_parts(buf as *const u8, n as usize) };
            // Keyboard: 256 key bytes. Mouse (DIMOUSESTATE/2): buttons after the three i32 axes.
            let real = match n { 256 => b.iter().any(|x| x & 0x80 != 0), 16 | 20 => b[12..].iter().any(|x| x & 0x80 != 0), _ => false };
            if real { USER_INPUT.store(true, std::sync::atomic::Ordering::Relaxed); }
            // Your own W/S hands control back (and A/D too while it steers for you).
            let steer = STEER.load(std::sync::atomic::Ordering::Relaxed);
            if n == 256 && (b[0x11] | b[0x1F] | if steer { b[0x1E] | b[0x20] } else { 0 }) & 0x80 != 0 { AUTORUN.store(false, std::sync::atomic::Ordering::Relaxed); }
        }
        if n == 256 && r >= 0 && !buf.is_null() && AUTORUN.load(std::sync::atomic::Ordering::Relaxed) && !STEER.load(std::sync::atomic::Ordering::Relaxed) {
            unsafe { *(buf as *mut u8).add(0x11) = 0x80 };
        }
        let k = INJECT_KEY.load(std::sync::atomic::Ordering::Relaxed);
        if r >= 0 && k != 0 && n == 256 && !buf.is_null() { unsafe { *(buf as *mut u8).add(k as usize) = 0x80 }; }
        r
    }

    extern "system" fn get_data(dev: *mut c_void, sz: u32, items: *mut c_void, count: *mut u32, flags: u32) -> i32 {
        let r = DATA.get().map(|d| d.call(dev, sz, items, count, flags)).unwrap_or(-1);
        if r >= 0 && super::active() && !count.is_null() { unsafe { *count = 0 }; }
        r
    }

    pub fn install() -> bool {
        unsafe {
            let m = GetModuleHandleW(w!("dinput8.dll")).or_else(|_| LoadLibraryW(w!("dinput8.dll")));
            let Ok(m) = m else { return false };
            let Some(p) = GetProcAddress(m, PCSTR(c"DirectInput8Create".as_ptr() as _)) else { return false };
            let create: Create = std::mem::transmute(p);
            let hinst = GetModuleHandleW(None).map(|h| h.0).unwrap_or(std::ptr::null_mut());
            let mut di: *mut c_void = std::ptr::null_mut();
            if create(hinst, 0x0800, &IID_DI8W, &mut di, std::ptr::null_mut()) < 0 || di.is_null() { return false; }
            let vt = *(di as *const *const usize);
            let create_device: CreateDevice = std::mem::transmute(*vt.add(3));
            let mut dev: *mut c_void = std::ptr::null_mut();
            if create_device(di, &SYS_KEYBOARD, &mut dev, std::ptr::null_mut()) < 0 || dev.is_null() { return false; }
            let dvt = *(dev as *const *const usize);
            let (gs, gd) = (*dvt.add(9), *dvt.add(10));
            // Objects stay alive (tiny, once) so the vtable can never be unloaded under the hooks.
            if let Ok(d) = GenericDetour::<GetState>::new(std::mem::transmute(gs), get_state) {
                let d: &'static _ = Box::leak(Box::new(d));
                let _ = d.enable();
                let _ = STATE.set(d);
            }
            if let Ok(d) = GenericDetour::<GetData>::new(std::mem::transmute(gd), get_data) {
                let d: &'static _ = Box::leak(Box::new(d));
                let _ = d.enable();
                let _ = DATA.set(d);
            }
            STATE.get().is_some() && DATA.get().is_some()
        }
    }
}
