use std::{collections::BTreeMap, sync::Arc};
const SIDE: usize = 64;
const AREA: usize = SIDE * SIDE;
type TileIndex = BTreeMap<(usize, usize), Arc<[u32; AREA]>>;
/// Sparse copy-on-write tiles: history shares all tiles untouched by an edit.
#[derive(Clone, Debug)]
pub struct Pixels {
    pub width: usize,
    pub height: usize,
    pub default: u32,
    tiles: Arc<TileIndex>,
}
impl Pixels {
    pub fn new(width: usize, height: usize, default: u32) -> Self {
        Self {
            width,
            height,
            default,
            tiles: Arc::new(BTreeMap::new()),
        }
    }
    pub fn get(&self, x: usize, y: usize) -> u32 {
        if x >= self.width || y >= self.height {
            return 0;
        }
        self.tiles
            .get(&(x / SIDE, y / SIDE))
            .map_or(self.default, |t| t[(y % SIDE) * SIDE + x % SIDE])
    }
    pub fn set(&mut self, x: usize, y: usize, color: u32) {
        if x >= self.width || y >= self.height || self.get(x, y) == color {
            return;
        }
        let t = Arc::make_mut(&mut self.tiles)
            .entry((x / SIDE, y / SIDE))
            .or_insert_with(|| Arc::new([self.default; AREA]));
        Arc::make_mut(t)[(y % SIDE) * SIDE + x % SIDE] = color;
    }
    pub(crate) fn account(&self, seen: &mut std::collections::HashSet<usize>) -> usize {
        if !seen.insert(Arc::as_ptr(&self.tiles) as usize) {
            return 0;
        }
        let mut bytes = self.tiles.len() * 64;
        for tile in self.tiles.values() {
            if seen.insert(Arc::as_ptr(tile) as usize) {
                bytes += AREA * 4;
            }
        }
        bytes
    }
    pub fn uniform(&self) -> bool {
        self.tiles.is_empty()
    }
    pub(crate) fn write_sparse(&self, w: &mut impl std::io::Write) -> std::io::Result<()> {
        crate::history::put(w, self.default)?;
        crate::history::put(w, self.tiles.len() as u32)?;
        for ((x, y), tile) in self.tiles.iter() {
            crate::history::put(w, *x as u32)?;
            crate::history::put(w, *y as u32)?;
            let mut bytes = [0u8; AREA * 4];
            for (i, n) in tile.iter().enumerate() {
                bytes[i * 4..i * 4 + 4].copy_from_slice(&n.to_le_bytes());
            }
            w.write_all(&bytes)?;
        }
        Ok(())
    }
    pub(crate) fn read_sparse(
        r: &mut impl std::io::Read,
        width: usize,
        height: usize,
    ) -> std::io::Result<Self> {
        let default = crate::history::get(r)?;
        let count = crate::history::get(r)? as usize;
        if count > width.div_ceil(SIDE) * height.div_ceil(SIDE) {
            return Err(std::io::Error::other("Demasiadas teselas"));
        }
        let mut tiles = BTreeMap::new();
        for _ in 0..count {
            let x = crate::history::get(r)? as usize;
            let y = crate::history::get(r)? as usize;
            if x >= width.div_ceil(SIDE)
                || y >= height.div_ceil(SIDE)
                || tiles.contains_key(&(x, y))
            {
                return Err(std::io::Error::other("Tesela inválida"));
            }
            let mut tile = [0; AREA];
            let mut bytes = [0u8; AREA * 4];
            r.read_exact(&mut bytes)?;
            for (i, n) in tile.iter_mut().enumerate() {
                *n = u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
            }
            tiles.insert((x, y), Arc::new(tile));
        }
        Ok(Self {
            width,
            height,
            default,
            tiles: Arc::new(tiles),
        })
    }
    pub fn transparent(&self) -> bool {
        self.default == 0 && self.tiles.is_empty()
    }
    pub fn fill(&mut self, color: u32) {
        self.default = color;
        self.tiles = Arc::new(BTreeMap::new());
    }
}
fn lum(c: [f64; 3]) -> f64 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}
fn sat(c: [f64; 3]) -> f64 {
    c.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - c.iter().copied().fold(f64::INFINITY, f64::min)
}
fn set_lum(mut c: [f64; 3], l: f64) -> [f64; 3] {
    let delta = l - lum(c);
    for v in &mut c {
        *v += delta;
    }
    let lo = c.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = c.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if lo < 0. {
        for v in &mut c {
            *v = l + (*v - l) * l / (l - lo);
        }
    }
    if hi > 1. {
        for v in &mut c {
            *v = l + (*v - l) * (1. - l) / (hi - l);
        }
    }
    c
}
fn set_sat(mut c: [f64; 3], s: f64) -> [f64; 3] {
    let mut a = [0, 1, 2];
    a.sort_by(|i, j| c[*i].total_cmp(&c[*j]));
    let lo = c[a[0]];
    let hi = c[a[2]];
    c[a[1]] = if hi > lo {
        (c[a[1]] - lo) * s / (hi - lo)
    } else {
        0.
    };
    c[a[2]] = if hi > lo { s } else { 0. };
    c[a[0]] = 0.;
    c
}
/// Port of engine/core/components/layers/blending, preserving numeric mode IDs.
pub fn composite(src: u32, dst: u32, opacity: f32, mode: u32) -> u32 {
    let sa = (src >> 24) as f64 / 255. * opacity as f64;
    let da = (dst >> 24) as f64 / 255.;
    let a = sa + da * (1. - sa);
    if a <= 0. {
        return 0;
    }
    if sa <= 0. {
        return if da > 0. { dst } else { 0 };
    }
    if mode == 0 && sa >= 1. {
        return src;
    }
    if da <= 0. {
        return (((sa * 255.).round() as u32) << 24) | (src & 0xffffff);
    }
    let s = [
        ((src >> 16) & 255) as f64 / 255.,
        ((src >> 8) & 255) as f64 / 255.,
        (src & 255) as f64 / 255.,
    ];
    let d = [
        ((dst >> 16) & 255) as f64 / 255.,
        ((dst >> 8) & 255) as f64 / 255.,
        (dst & 255) as f64 / 255.,
    ];
    let mut b = s;
    if mode >= 12 {
        b = match mode {
            12 => set_lum(s, lum(d)),
            13 => set_lum(d, lum(s)),
            14 => set_lum(set_sat(s, sat(d)), lum(d)),
            15 => set_lum(set_sat(d, sat(s)), lum(d)),
            _ => s,
        };
    } else {
        for i in 0..3 {
            let s = s[i];
            let d = d[i];
            b[i] = match mode {
                1 => s * d,
                2 => {
                    if d >= 1. {
                        1.
                    } else if s <= 0. {
                        0.
                    } else {
                        1. - ((1. - d) / s).min(1.)
                    }
                }
                3 => {
                    if d <= 0. {
                        0.
                    } else if s >= 1. {
                        1.
                    } else {
                        (d / (1. - s)).min(1.)
                    }
                }
                4 => {
                    if d <= 0.5 {
                        2. * s * d
                    } else {
                        1. - 2. * (1. - s) * (1. - d)
                    }
                }
                5 => (d - s).abs(),
                6 => s.max(d),
                7 => s.min(d),
                8 => 1. - (1. - s) * (1. - d),
                9 => ((s * 255.).round() as u32 ^ (d * 255.).round() as u32) as f64 / 255.,
                10 => {
                    if s <= 0.5 {
                        2. * s * d
                    } else {
                        1. - 2. * (1. - s) * (1. - d)
                    }
                }
                11 => {
                    if s <= 0.5 {
                        d - (1. - 2. * s) * d * (1. - d)
                    } else {
                        d + (2. * s - 1.)
                            * ((if d <= 0.25 {
                                ((16. * d - 12.) * d + 4.) * d
                            } else {
                                d.sqrt()
                            }) - d)
                    }
                }
                _ => s,
            }
            .clamp(0., 1.);
        }
    }
    let mut out = ((a * 255.).round() as u32) << 24;
    for i in 0..3 {
        let c = (sa * (1. - da) * s[i] + sa * da * b[i] + (1. - sa) * da * d[i]) / a;
        out |= ((c * 255.).round().clamp(0., 255.) as u32) << (16 - 8 * i);
    }
    out
}

/// Flutter decodeImageFromPixels consumes premultiplied channels; VLYCORE stores straight ARGB.
pub fn premultiplied_rgba(color: u32) -> [u8; 4] {
    let a = color >> 24;
    [
        ((((color >> 16) & 255) * a + 127) / 255) as u8,
        ((((color >> 8) & 255) * a + 127) / 255) as u8,
        (((color & 255) * a + 127) / 255) as u8,
        a as u8,
    ]
}
