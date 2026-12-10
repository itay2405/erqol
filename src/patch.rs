//! AOB scanning over the game's code and in-place byte patches.
use pelite::pe64::{Pe, PeView};
use windows::Win32::System::{
    LibraryLoader::GetModuleHandleW,
    Memory::{PAGE_EXECUTE_READWRITE, PAGE_PROTECTION_FLAGS, VirtualProtect},
};

/// Parses "48 8b ? 05" into bytes with `None` wildcards.
fn parse(pat: &str) -> Vec<Option<u8>> {
    pat.split_whitespace()
        .map(|t| if t.starts_with('?') { None } else { Some(u8::from_str_radix(t, 16).expect("bad pattern byte")) })
        .collect()
}

/// All `.text` sections of the main module as (start address, bytes).
fn code_sections() -> Vec<&'static [u8]> {
    let base = unsafe { GetModuleHandleW(None).unwrap().0 as *const u8 };
    let pe = unsafe { PeView::module(base) };
    pe.section_headers()
        .iter()
        .filter(|s| s.Name.starts_with(b".text"))
        .map(|s| unsafe { std::slice::from_raw_parts(base.add(s.VirtualAddress as usize), s.VirtualSize as usize) })
        .collect()
}

/// Returns every match of `pat` in the game's code.
pub fn scan(pat: &str) -> Vec<*mut u8> {
    let pat = parse(pat);
    let mut hits = Vec::new();
    for sec in code_sections() {
        // Anchor on the first concrete byte to keep the scan fast.
        let (anchor_i, anchor) = pat.iter().enumerate().find_map(|(i, b)| b.map(|b| (i, b))).unwrap();
        let mut i = 0;
        while i + pat.len() <= sec.len() {
            match memchr(anchor, &sec[i + anchor_i..sec.len() - (pat.len() - anchor_i - 1)]) {
                None => break,
                Some(off) => i += off,
            }
            if pat.iter().zip(&sec[i..]).all(|(p, b)| p.is_none_or(|p| p == *b)) {
                hits.push(sec[i..].as_ptr() as *mut u8);
            }
            i += 1;
        }
    }
    hits
}

fn memchr(b: u8, hay: &[u8]) -> Option<usize> {
    hay.iter().position(|x| *x == b)
}

/// Writes `bytes` at `addr` after checking the expected original bytes.
pub unsafe fn write(addr: *mut u8, expect: &[u8], bytes: &[u8]) -> Result<(), String> {
    let cur = unsafe { std::slice::from_raw_parts(addr, expect.len()) };
    if cur != expect {
        return Err(format!("unexpected bytes {cur:02x?}, wanted {expect:02x?}"));
    }
    let mut old = PAGE_PROTECTION_FLAGS(0);
    unsafe {
        VirtualProtect(addr as _, bytes.len(), PAGE_EXECUTE_READWRITE, &mut old).map_err(|e| e.to_string())?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), addr, bytes.len());
        VirtualProtect(addr as _, bytes.len(), old, &mut old).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Finds a unique pattern, then patches at `offset` from its start.
pub fn apply(name: &str, pat: &str, offset: isize, expect: &[u8], bytes: &[u8]) -> bool {
    let hits = scan(pat);
    let result = match hits.as_slice() {
        [one] => unsafe { write(one.offset(offset), expect, bytes) },
        [] => Err("pattern not found".into()),
        many => Err(format!("pattern matched {} times", many.len())),
    };
    match result {
        Ok(()) => { crate::log!("[patch] {name}: ok"); true }
        Err(e) => { crate::log!("[patch] {name}: FAILED ({e})"); false }
    }
}
