//! A page cut into tiles at a scale, and the two bounded caches of tiles:
//! rasters in memory (CPU LRU) and uploaded pixmaps (GPU LRU).

use std::{collections::HashMap, hash::Hash};

use calcita_render::{PxRect, MAX_TILE_SIDE};
use celestina_app::{controls::ImageHandle, ImageCx};

/// A tile's longest side in device px; under the 2048 an upload takes.
/// Token candidate.
pub const TILE: u32 = MAX_TILE_SIDE;
/// Rasters kept in memory, unfiltered.
pub const CPU_BUDGET: usize = 96 * 1024 * 1024;
/// Pixmaps kept uploaded, plain and filtered.
pub const GPU_BUDGET: usize = 64 * 1024 * 1024;

/// One tile of one page at one scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TileKey {
    pub page: usize,
    scale_bits: u32,
    pub col: u32,
    pub row: u32,
}

impl TileKey {
    pub fn new(page: usize, scale: f32, col: u32, row: u32) -> TileKey {
        TileKey {
            page,
            scale_bits: scale.to_bits(),
            col,
            row,
        }
    }

    pub fn scale(&self) -> f32 {
        f32::from_bits(self.scale_bits)
    }

    /// The tile's rect on its page drawn `page_px` large.
    pub fn region(&self, page_px: (u32, u32)) -> PxRect {
        let x = self.col * TILE;
        let y = self.row * TILE;
        PxRect::new(
            x,
            y,
            page_px.0.saturating_sub(x).min(TILE),
            page_px.1.saturating_sub(y).min(TILE),
        )
    }

    /// A number unique per page, column and row, for a node's key.
    pub fn index(&self) -> u64 {
        ((self.page as u64) << 32)
            | (u64::from(self.row & 0xffff) << 16)
            | u64::from(self.col & 0xffff)
    }
}

/// A page of `size` points drawn at `scale`, in whole device px.
pub fn page_px(size: (f32, f32), scale: f32) -> (u32, u32) {
    let side = |pt: f32| (pt * scale).ceil().max(1.0) as u32;
    (side(size.0), side(size.1))
}

/// The tiles of `page` at `scale` that meet `area` = (x0, y0, x1, y1) in
/// the page's px, row by row.
pub fn tiles_in(
    page: usize,
    scale: f32,
    px: (u32, u32),
    area: (f32, f32, f32, f32),
) -> Vec<TileKey> {
    let (x0, y0, x1, y1) = area;
    let (w, h) = (px.0 as f32, px.1 as f32);
    if x1 <= 0.0 || y1 <= 0.0 || x0 >= w || y0 >= h || x1 <= x0 || y1 <= y0 {
        return Vec::new();
    }
    let side = TILE as f32;
    let cols = px.0.div_ceil(TILE);
    let rows = px.1.div_ceil(TILE);
    let first = |v: f32| (v.max(0.0) / side).floor() as u32;
    let last = |v: f32, n: u32| (((v / side).ceil() as u32).max(1) - 1).min(n - 1);
    let mut out = Vec::new();
    for row in first(y0)..=last(y1, rows) {
        for col in first(x0)..=last(x1, cols) {
            out.push(TileKey::new(page, scale, col, row));
        }
    }
    out
}

/// Least-recently-used values bounded by their bytes.
#[derive(Debug)]
pub struct Lru<K, V> {
    map: HashMap<K, Slot<V>>,
    bytes: usize,
    budget: usize,
    clock: u64,
}

#[derive(Debug)]
struct Slot<V> {
    value: V,
    bytes: usize,
    used: u64,
}

impl<K: Copy + Eq + Hash, V: Clone> Lru<K, V> {
    pub fn new(budget: usize) -> Lru<K, V> {
        Lru {
            map: HashMap::new(),
            bytes: 0,
            budget,
            clock: 0,
        }
    }

    /// The value, marked as just used.
    pub fn get(&mut self, key: &K) -> Option<V> {
        self.clock += 1;
        let clock = self.clock;
        self.map.get_mut(key).map(|slot| {
            slot.used = clock;
            slot.value.clone()
        })
    }

    pub fn peek(&self, key: &K) -> Option<&V> {
        self.map.get(key).map(|slot| &slot.value)
    }

    pub fn contains(&self, key: &K) -> bool {
        self.map.contains_key(key)
    }

    /// Keeps `value`; the one it replaces, if any.
    pub fn insert(&mut self, key: K, value: V, bytes: usize) -> Option<V> {
        self.clock += 1;
        let old = self.map.insert(
            key,
            Slot {
                value,
                bytes,
                used: self.clock,
            },
        );
        self.bytes += bytes;
        old.map(|slot| {
            self.bytes -= slot.bytes;
            slot.value
        })
    }

    /// Drops the oldest values until the bytes fit the budget, never one
    /// `keep` holds; what was dropped.
    pub fn evict(&mut self, keep: impl Fn(&K) -> bool) -> Vec<V> {
        let mut dropped = Vec::new();
        while self.bytes > self.budget {
            let oldest = self
                .map
                .iter()
                .filter(|(key, _)| !keep(key))
                .min_by_key(|(_, slot)| slot.used)
                .map(|(key, _)| *key);
            let Some(slot) = oldest.and_then(|key| self.map.remove(&key)) else {
                break;
            };
            self.bytes -= slot.bytes;
            dropped.push(slot.value);
        }
        dropped
    }

    /// Drops the values whose key `drop` holds; what was dropped.
    pub fn remove_where(&mut self, drop: impl Fn(&K) -> bool) -> Vec<V> {
        let keys: Vec<K> = self.map.keys().filter(|k| drop(k)).copied().collect();
        let mut out = Vec::new();
        for key in keys {
            if let Some(slot) = self.map.remove(&key) {
                self.bytes -= slot.bytes;
                out.push(slot.value);
            }
        }
        out
    }

    /// Drops every value; what was dropped.
    pub fn clear(&mut self) -> Vec<V> {
        self.bytes = 0;
        self.map.drain().map(|(_, slot)| slot.value).collect()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.map.keys()
    }
}

/// Where pixmaps are uploaded and released: the window's painter, or a
/// test's record.
pub trait Gpu {
    fn upload(&mut self, rgba: &[u8], size: (u32, u32)) -> Option<ImageHandle>;
    fn release(&mut self, image: ImageHandle);
}

impl Gpu for ImageCx<'_> {
    fn upload(&mut self, rgba: &[u8], size: (u32, u32)) -> Option<ImageHandle> {
        ImageCx::upload(self, rgba, size)
    }

    fn release(&mut self, image: ImageHandle) {
        ImageCx::release(self, image);
    }
}

/// The bytes an RGBA8 picture of `size` takes.
pub fn rgba_bytes(size: (u32, u32)) -> usize {
    size.0 as usize * size.1 as usize * 4
}
