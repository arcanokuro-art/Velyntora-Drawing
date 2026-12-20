use crate::pixels::Pixels;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, OnceLock,
};
#[derive(Clone, Debug)]
pub struct Selection {
    pub width: usize,
    pub height: usize,
    pub id: u64,
    bits: Arc<Vec<u64>>,
    cached_bounds: OnceLock<Option<[usize; 4]>>,
}
impl Selection {
    pub fn empty(w: usize, h: usize) -> Self {
        static ID: AtomicU64 = AtomicU64::new(1);
        Self {
            width: w,
            height: h,
            id: ID.fetch_add(1, Ordering::Relaxed),
            bits: Arc::new(vec![0; (w * h).div_ceil(64)]),
            cached_bounds: OnceLock::new(),
        }
    }
    pub(crate) fn account(&self, seen: &mut std::collections::HashSet<usize>) -> usize {
        if seen.insert(Arc::as_ptr(&self.bits) as usize) {
            self.bits.len() * 8
        } else {
            0
        }
    }
    pub(crate) fn write_history(&self, w: &mut impl std::io::Write) -> std::io::Result<()> {
        for n in self.bits.iter() {
            w.write_all(&n.to_le_bytes())?;
        }
        Ok(())
    }
    pub(crate) fn read_history(
        r: &mut impl std::io::Read,
        w: usize,
        h: usize,
    ) -> std::io::Result<Self> {
        let mut mask = Self::empty(w, h);
        let mut words = vec![0; (w * h).div_ceil(64)];
        for n in &mut words {
            let mut b = [0; 8];
            r.read_exact(&mut b)?;
            *n = u64::from_le_bytes(b);
        }
        mask.bits = Arc::new(words);
        Ok(mask)
    }
    pub fn get(&self, x: usize, y: usize) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        let i = y * self.width + x;
        self.bits[i / 64] & (1u64 << (i % 64)) != 0
    }
    pub fn set(&mut self, x: usize, y: usize, value: bool) {
        if x >= self.width || y >= self.height {
            return;
        }
        self.cached_bounds.take();
        let i = y * self.width + x;
        let bits = Arc::make_mut(&mut self.bits);
        if value {
            bits[i / 64] |= 1u64 << (i % 64);
        } else {
            bits[i / 64] &= !(1u64 << (i % 64));
        }
    }
    pub fn bounds(&self) -> Option<[usize; 4]> {
        *self.cached_bounds.get_or_init(|| self.compute_bounds())
    }
    fn compute_bounds(&self) -> Option<[usize; 4]> {
        let mut b = [self.width, self.height, 0, 0];
        for (word_index, &word) in self.bits.iter().enumerate() {
            let mut word = word;
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                let i = word_index * 64 + bit;
                word &= word - 1;
                if i >= self.width * self.height {
                    continue;
                }
                let x = i % self.width;
                let y = i / self.width;
                b[0] = b[0].min(x);
                b[1] = b[1].min(y);
                b[2] = b[2].max(x + 1);
                b[3] = b[3].max(y + 1);
            }
        }
        if b[0] < b[2] && b[1] < b[3] {
            Some(b)
        } else {
            None
        }
    }
    pub fn all(w: usize, h: usize) -> Self {
        let mut s = Self::empty(w, h);
        Arc::make_mut(&mut s.bits).fill(u64::MAX);
        s
    }
    pub fn shape(w: usize, h: usize, kind: &str, points: &[[f32; 2]]) -> Result<Self, String> {
        if points.len() < 2
            || points.len() > 65536
            || points.iter().flatten().any(|v| !v.is_finite())
        {
            return Err("Selección inválida".into());
        }
        let mut s = Self::empty(w, h);
        let x0 = points.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min);
        let x1 = points
            .iter()
            .map(|p| p[0])
            .fold(f32::NEG_INFINITY, f32::max);
        let y0 = points.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        let y1 = points
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max);
        for y in (y0.floor().max(0.) as usize).min(h)..(y1.ceil().max(0.) as usize).min(h) {
            for x in (x0.floor().max(0.) as usize).min(w)..(x1.ceil().max(0.) as usize).min(w) {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let inside = match kind {
                    "rectangle" => true,
                    "ellipse" => {
                        let rx = (x1 - x0) / 2.;
                        let ry = (y1 - y0) / 2.;
                        rx > 0.
                            && ry > 0.
                            && ((px - (x0 + x1) / 2.) / rx).powi(2)
                                + ((py - (y0 + y1) / 2.) / ry).powi(2)
                                <= 1.
                    }
                    "lasso" => {
                        let mut inside = false;
                        let mut j = points.len() - 1;
                        for i in 0..points.len() {
                            let [ax, ay] = points[i];
                            let [bx, by] = points[j];
                            if (ay > py) != (by > py) && px < (bx - ax) * (py - ay) / (by - ay) + ax
                            {
                                inside = !inside;
                            }
                            j = i;
                        }
                        inside
                    }
                    _ => return Err("Tipo de selección inválido".into()),
                };
                if inside {
                    s.set(x, y, true);
                }
            }
        }
        Ok(s)
    }
    pub fn combine(&mut self, other: &Self, mode: &str) {
        self.id = other.id;
        self.cached_bounds.take();
        let bits = Arc::make_mut(&mut self.bits);
        for (a, b) in bits.iter_mut().zip(other.bits.iter()) {
            match mode {
                "add" => *a |= *b,
                "subtract" => *a &= !*b,
                "intersect" => *a &= *b,
                _ => *a = *b,
            }
        }
    }
    pub fn invert(&self) -> Self {
        let mut s = Self::empty(self.width, self.height);
        for (a, b) in Arc::make_mut(&mut s.bits).iter_mut().zip(self.bits.iter()) {
            *a = !*b;
        }
        s
    }
    pub fn translated(&self, dx: i32, dy: i32) -> Self {
        let mut s = Self::empty(self.width, self.height);
        if let Some([l, t, r, b]) = self.bounds() {
            for y in t..b {
                for x in l..r {
                    if self.get(x, y) {
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        if nx >= 0 && ny >= 0 {
                            s.set(nx as usize, ny as usize, true);
                        }
                    }
                }
            }
        }
        s
    }
    /// Bounded outline for UI, independent of the exact pixel mask used by tools.
    pub fn outline(&self) -> Vec<[usize; 4]> {
        let mut lines = vec![];
        let step = self.width.max(self.height).div_ceil(512).max(1);
        for y in (0..self.height).step_by(step) {
            for x in (0..self.width).step_by(step) {
                if !self.get(x, y) {
                    continue;
                }
                let r = (x + step).min(self.width);
                let b = (y + step).min(self.height);
                if x < step || !self.get(x - step, y) {
                    lines.push([x, y, x, b]);
                }
                if y < step || !self.get(x, y - step) {
                    lines.push([x, y, r, y]);
                }
                if r == self.width || !self.get(r, y) {
                    lines.push([r, y, r, b]);
                }
                if b == self.height || !self.get(x, b) {
                    lines.push([x, b, r, b]);
                }
            }
        }
        lines
    }
}
pub fn matches(color: u32, target: u32, tolerance: u32) -> bool {
    [0, 8, 16, 24].iter().all(|s| {
        (((color >> s) & 255) as i32 - ((target >> s) & 255) as i32).unsigned_abs() <= tolerance
    })
}
/// Scanline flood fill uses a bit mask, not a width*height queue of coordinates.
pub fn flood(pixels: &Pixels, sx: usize, sy: usize, tolerance: u32) -> Selection {
    let w = pixels.width;
    let h = pixels.height;
    let mut s = Selection::empty(w, h);
    if sx >= w || sy >= h {
        return s;
    }
    let target = pixels.get(sx, sy);
    let mut stack = vec![(sx, sy)];
    while let Some((x, y)) = stack.pop() {
        if s.get(x, y) || !matches(pixels.get(x, y), target, tolerance) {
            continue;
        }
        let mut l = x;
        while l > 0 && !s.get(l - 1, y) && matches(pixels.get(l - 1, y), target, tolerance) {
            l -= 1;
        }
        let mut r = x;
        while r + 1 < w && !s.get(r + 1, y) && matches(pixels.get(r + 1, y), target, tolerance) {
            r += 1;
        }
        for xx in l..=r {
            s.set(xx, y, true);
        }
        for yy in [y.checked_sub(1), if y + 1 < h { Some(y + 1) } else { None }]
            .into_iter()
            .flatten()
        {
            let mut run = false;
            for xx in l..=r {
                let good = !s.get(xx, yy) && matches(pixels.get(xx, yy), target, tolerance);
                if good && !run {
                    stack.push((xx, yy));
                }
                run = good;
            }
        }
    }
    s
}
#[derive(Clone)]
pub struct Clipboard {
    pub pixels: Pixels,
    pub mask: Selection,
}
