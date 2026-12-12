//! Game text lookup (FMG) from MsgRepository, following the layout documented by The Grand Archives
//! CT (GetThingName). Category lists include base, patch and DLC tables.
use eldenring::cs::MsgRepositoryImp;
use fromsoftware_shared::FromStatic;

pub const GOODS: &[u32] = &[111, 10, 319, 419];
pub const WEAPON: &[u32] = &[115, 11, 310, 410];
pub const PROTECTOR: &[u32] = &[117, 12, 313, 413];
pub const ACCESSORY: &[u32] = &[113, 13, 316, 416];
// Binder ids in item_dlc02.msgbnd (base, _dlc01, _dlc02). 335/435 are GoodsInfo2, not gem names.
pub const GEM: &[u32] = &[35, 322, 422];
pub const GOODS_CAPTION: &[u32] = &[24, 321, 421];
pub const WEAPON_CAPTION: &[u32] = &[25, 312, 412];
pub const PROTECTOR_CAPTION: &[u32] = &[26, 315, 415];
pub const ACCESSORY_CAPTION: &[u32] = &[27, 318, 418];
pub const GEM_CAPTION: &[u32] = &[37, 324, 424];
pub const MAGIC_CAPTION: &[u32] = &[29, 327, 427];
// Short effect lines shown in the game's inventory ("Info"), base / _dlc01 / _dlc02.
pub const GOODS_INFO: &[u32] = &[20, 320, 420];
pub const ACCESSORY_INFO: &[u32] = &[23, 317, 417];
pub const GEM_INFO: &[u32] = &[36, 323, 423];
pub const MAGIC_INFO: &[u32] = &[28, 326, 426];
pub const PLACE: &[u32] = &[120, 19, 329, 429];

unsafe fn rd<T: Copy>(p: usize) -> T { unsafe { std::ptr::read_unaligned(p as *const T) } }

fn find(cat: u32, id: i32) -> Option<usize> {
    if id < 0 || cat >= 512 { return None; }
    unsafe {
        let obj = MsgRepositoryImp::instance_ptr().ok()? as usize;
        let versions: usize = rd(obj + 8);
        if versions == 0 { return None; }
        let table: usize = rd(versions);
        if table == 0 { return None; }
        let fmg: usize = rd(table + cat as usize * 8);
        if fmg == 0 { return None; }
        let lut = fmg + 0x30;
        let offsets: usize = rd(fmg + 0x18);
        let count: i32 = rd(fmg + 0xC);
        if count <= 0 { return None; }
        let entry = |i: i64, f: usize| -> i32 { rd((lut as i64 + i * 0x10) as usize + f) };
        let (mut left, mut right) = (0i64, count as i64 - 1);
        if entry(right, 0) < id || rd::<i32>(fmg + 0x2C) > id { return None; }
        while left <= right {
            let mid = (left + right) / 2;
            if entry(mid, 0) < id {
                left = mid + 1;
            } else {
                let prev = mid - 1;
                let prev_id = entry(prev, 0xC);
                if prev_id <= id {
                    let idx = (id - prev_id + entry(prev, 8)) as usize;
                    let off: u64 = rd(offsets + idx * 8);
                    return (off != 0).then_some(fmg + off as usize);
                }
                right = prev;
            }
        }
        None
    }
}

fn read_wstr(p: usize) -> String {
    let mut v = Vec::new();
    unsafe {
        let mut q = p as *const u16;
        while *q != 0 && v.len() < 512 { v.push(*q); q = q.add(1); }
    }
    String::from_utf16_lossy(&v)
}

pub fn text(cats: &[u32], id: i32) -> Option<String> {
    cats.iter().find_map(|c| find(*c, id)).map(read_wstr).filter(|s| !s.is_empty() && s != "[ERROR]")
}

/// From Shadow of the Erdtree: its name lives only in the DLC text tables (ids 300 and up).
pub fn is_dlc(cats: &[u32], id: i32) -> bool {
    let has = |c: &u32| find(*c, id).map(read_wstr).is_some_and(|s| !s.is_empty() && s != "[ERROR]");
    !cats.iter().filter(|c| **c < 300).any(has) && cats.iter().filter(|c| **c >= 300).any(has)
}

/// Display name for an inventory item id (category + param id).
pub fn item_name(cat: eldenring::cs::ItemCategory, id: u32) -> Option<String> {
    use eldenring::cs::ItemCategory as C;
    let id = id as i32;
    match cat {
        // Weapons: the low two digits are the upgrade level.
        C::Weapon => text(WEAPON, id - id % 100).or_else(|| text(WEAPON, id - id % 10000)),
        C::Protector => text(PROTECTOR, id),
        C::Accessory => text(ACCESSORY, id),
        C::Goods => text(GOODS, id),
        C::Gem => text(GEM, id),
        #[allow(unreachable_patterns)]
        _ => None,
    }
}
