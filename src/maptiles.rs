//! The game's own world-map art for the minimap.
//!
//! `erqol_map.pak` (built by tools/mapx/build_pack.py from the game's menu/71_maptile files)
//! holds fully revealed 256x256 JPEG tiles at ~1 m per pixel. A worker thread decodes them
//! with Windows' WIC; the render thread uploads them into a fixed pool of textures (hudhook
//! has no texture delete, so slots are reused LRU).
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    sync::{mpsc, Arc, Mutex},
};

use hudhook::{imgui::TextureId, RenderContext};

pub const TILE: u32 = 256;
/// World position of tile (0, 0)'s south-west corner (calibrated against grace positions).
pub const ORIGIN_X: f32 = 7040.0;
pub const ORIGIN_Z: f32 = 6016.0;
const POOL: usize = 200;
const UPLOADS_PER_FRAME: usize = 6;

pub type Key = (u8, u8, u8); // layer, x, y

type Index = HashMap<Key, (u32, u32)>;

fn read_index(path: &PathBuf) -> Option<Index> {
    let mut f = File::open(path).ok()?;
    let mut hdr = [0u8; 8];
    f.read_exact(&mut hdr).ok()?;
    if &hdr[..4] != b"ERQM" { return None; }
    let n = u32::from_le_bytes(hdr[4..8].try_into().ok()?) as usize;
    let mut tab = vec![0u8; n * 12];
    f.read_exact(&mut tab).ok()?;
    Some(tab.chunks_exact(12).map(|e| {
        let u = |i: usize| u32::from_le_bytes(e[i..i + 4].try_into().unwrap());
        ((e[0], e[1], e[2]), (u(4), u(8)))
    }).collect())
}

mod wic {
    use windows::{
        core::Result,
        Win32::{Graphics::Imaging::*, System::Com::*},
    };

    pub struct Decoder(IWICImagingFactory);

    impl Decoder {
        pub fn new() -> Result<Self> {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                Ok(Self(CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?))
            }
        }

        /// JPEG/PNG bytes -> RGBA8, (w, h).
        pub fn rgba(&self, data: &[u8]) -> Result<(Vec<u8>, u32, u32)> {
            unsafe {
                let stream = self.0.CreateStream()?;
                stream.InitializeFromMemory(data)?;
                let dec = self.0.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
                let frame = dec.GetFrame(0)?;
                let conv = self.0.CreateFormatConverter()?;
                conv.Initialize(&frame, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
                let (mut w, mut h) = (0, 0);
                conv.GetSize(&mut w, &mut h)?;
                let mut buf = vec![0u8; (w * h * 4) as usize];
                conv.CopyPixels(std::ptr::null(), w * 4, &mut buf)?;
                Ok((buf, w, h))
            }
        }
    }
}

struct Slot { tex: TextureId, key: Option<Key>, used: u64 }

pub struct Tiles {
    index: Option<Arc<Index>>,
    tx: Option<mpsc::Sender<Key>>,
    done: Arc<Mutex<Vec<(Key, Vec<u8>)>>>,
    slots: Vec<Slot>,
    resident: HashMap<Key, usize>,
    pending: HashSet<Key>,
    frame: u64,
}

impl Tiles {
    pub fn new() -> Self {
        let path = crate::DIR.get().cloned().unwrap_or_default().join("erqol_map.pak");
        let index = read_index(&path).map(Arc::new);
        let done = Arc::new(Mutex::new(Vec::new()));
        let mut tx = None;
        match &index {
            Some(ix) => {
                crate::log!("[map] {} tiles in {}", ix.len(), path.display());
                let (s, r) = mpsc::channel::<Key>();
                tx = Some(s);
                let (ix, done) = (ix.clone(), done.clone());
                std::thread::spawn(move || worker(path, ix, r, done));
            }
            None => crate::log!("[map] no map pack at {} - minimap shows no map art", path.display()),
        }
        Self { index, tx, done, slots: Vec::new(), resident: HashMap::new(), pending: HashSet::new(), frame: 0 }
    }

    pub fn has(&self, k: Key) -> bool { self.index.as_ref().is_some_and(|i| i.contains_key(&k)) }

    /// Texture for a tile if uploaded; otherwise queue it. Call while drawing.
    pub fn get(&mut self, k: Key) -> Option<TextureId> {
        if let Some(&i) = self.resident.get(&k) {
            self.slots[i].used = self.frame;
            return Some(self.slots[i].tex);
        }
        if self.has(k) && self.pending.insert(k) {
            if let Some(tx) = &self.tx { let _ = tx.send(k); }
        }
        None
    }

    /// Upload decoded tiles. Call from before_render.
    pub fn upload(&mut self, rc: &mut dyn RenderContext) {
        self.frame += 1;
        let ready: Vec<_> = {
            let mut d = self.done.lock().unwrap();
            let n = d.len().min(UPLOADS_PER_FRAME);
            d.drain(..n).collect()
        };
        for (k, rgba) in ready {
            self.pending.remove(&k);
            if rgba.is_empty() { continue; } // decode failed; don't retry every frame
            let slot = if self.slots.len() < POOL {
                match rc.load_texture(&rgba, TILE, TILE) {
                    Ok(tex) => { self.slots.push(Slot { tex, key: None, used: 0 }); self.slots.len() - 1 }
                    Err(e) => { crate::log!("[map] load_texture: {e:?}"); continue; }
                }
            } else {
                // Evict the least recently drawn tile (never one drawn this frame).
                let Some(i) = (0..self.slots.len()).filter(|&i| self.slots[i].used + 1 < self.frame).min_by_key(|&i| self.slots[i].used) else {
                    continue;
                };
                if rc.replace_texture(self.slots[i].tex, &rgba, TILE, TILE).is_err() { continue; }
                i
            };
            if let Some(old) = self.slots[slot].key.take() { self.resident.remove(&old); }
            self.slots[slot].key = Some(k);
            self.slots[slot].used = self.frame;
            self.resident.insert(k, slot);
        }
    }
}

fn worker(path: PathBuf, index: Arc<Index>, rx: mpsc::Receiver<Key>, done: Arc<Mutex<Vec<(Key, Vec<u8>)>>>) {
    let (Ok(mut f), Ok(dec)) = (File::open(&path), wic::Decoder::new()) else {
        crate::log!("[map] worker could not start");
        return;
    };
    for k in rx {
        let Some(&(off, len)) = index.get(&k) else { continue };
        let mut buf = vec![0u8; len as usize];
        let ok = f.seek(SeekFrom::Start(off as u64)).is_ok() && f.read_exact(&mut buf).is_ok();
        let rgba = match ok.then(|| dec.rgba(&buf)) {
            Some(Ok((px, w, h))) if w == TILE && h == TILE => px,
            _ => { crate::log!("[map] tile {k:?} failed to decode"); Vec::new() }
        };
        done.lock().unwrap().push((k, rgba));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decodes a real tile from the installed pack (skips if the game folder is elsewhere).
    #[test]
    fn decodes_installed_pack() {
        let path = PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\ELDEN RING\Game\erqol\erqol_map.pak");
        let Some(ix) = read_index(&path) else { return };
        let (off, len) = ix[&(0, 14, 12)]; // Limgrave, Church of Elleh
        let mut f = File::open(&path).unwrap();
        let mut buf = vec![0u8; len as usize];
        f.seek(SeekFrom::Start(off as u64)).unwrap();
        f.read_exact(&mut buf).unwrap();
        let (px, w, h) = wic::Decoder::new().unwrap().rgba(&buf).unwrap();
        assert_eq!((w, h, px.len()), (TILE, TILE, (TILE * TILE * 4) as usize));
        assert!(px.chunks(4).all(|p| p[3] == 255) && px.chunks(4).any(|p| p[1] > 60));
    }
}
