//! Pixel effects matching engine/core/effects/PixelEffects.cpp, with bounded blur scratch memory.
use crate::{document::Document, pixels::Pixels};
use std::collections::VecDeque;
fn sample(p: u32) -> [i64; 4] {
    let a = (p >> 24) as i64;
    [
        a,
        ((p >> 16) & 255) as i64 * a,
        ((p >> 8) & 255) as i64 * a,
        (p & 255) as i64 * a,
    ]
}
fn color(sum: [i64; 4], count: i64) -> u32 {
    if sum[0] <= 0 {
        return 0;
    }
    let a = ((sum[0] + count / 2) / count) as u32;
    if a == 0 {
        return 0;
    }
    let mut p = a << 24;
    for (i, n) in sum.iter().enumerate().skip(1) {
        p |= (((n + sum[0] / 2) / sum[0]).clamp(0, 255) as u32) << (24 - i * 8);
    }
    p
}
fn row(src: &Pixels, w: usize, y: usize, r: usize) -> Vec<[u16; 4]> {
    let mut sum = [0i64; 4];
    let count = (r * 2 + 1) as i64;
    for x in -(r as isize)..=r as isize {
        let p = sample(src.get(x.clamp(0, w as isize - 1) as usize, y));
        for c in 0..4 {
            sum[c] += p[c];
        }
    }
    let mut out = Vec::with_capacity(w);
    for x in 0..w {
        out.push(sum.map(|n| ((n + count / 2) / count) as u16));
        let a = sample(src.get(x.saturating_sub(r), y));
        let b = sample(src.get((x + r + 1).min(w - 1), y));
        for c in 0..4 {
            sum[c] += b[c] - a[c];
        }
    }
    out
}
// MT19937 + unbiased multiply-high integer distribution used by the C++ reference.
pub(crate) struct Noise {
    state: [u32; 624],
    index: usize,
}
impl Noise {
    pub(crate) fn new() -> Self {
        let mut state = [0u32; 624];
        state[0] = 0x564c5943;
        for i in 1..624 {
            state[i] = 1812433253u32
                .wrapping_mul(state[i - 1] ^ (state[i - 1] >> 30))
                .wrapping_add(i as u32);
        }
        Self { state, index: 624 }
    }
    pub(crate) fn next(&mut self) -> u32 {
        if self.index == 624 {
            for i in 0..624 {
                let y = (self.state[i] & 0x80000000) | (self.state[(i + 1) % 624] & 0x7fffffff);
                self.state[i] = self.state[(i + 397) % 624]
                    ^ (y >> 1)
                    ^ if y & 1 != 0 { 0x9908b0df } else { 0 };
            }
            self.index = 0;
        }
        let mut y = self.state[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c5680;
        y ^= (y << 15) & 0xefc60000;
        y ^= y >> 18;
        y
    }
    fn delta(&mut self, amount: i32) -> i32 {
        let range = (2 * amount + 1) as u32;
        let threshold = range.wrapping_neg() % range;
        loop {
            let product = self.next() as u64 * range as u64;
            if product as u32 >= threshold {
                return (product >> 32) as i32 - amount;
            }
        }
    }
}
impl Document {
    pub fn effect(&mut self, kind: u32, amount: i32) -> Result<(), String> {
        if kind > 6 || !(1..=100).contains(&amount) {
            return Err("Parámetros del efecto inválidos".into());
        }
        let w = self.width;
        let h = self.height;
        let src = self.state.layers[self.state.active].pixels.clone();
        let mask = self.state.selection.clone();
        let mut out = src.clone();
        let mut write = |x, y, p| {
            if mask.as_ref().is_none_or(|s| s.get(x, y)) {
                out.set(x, y, p);
            }
        };
        match kind {
            0 => {
                let r = amount.min(64) as usize;
                let count = (2 * r + 1) as i64;
                let mut rows = VecDeque::new();
                let mut sums = vec![[0i64; 4]; w];
                for y in -(r as isize)..=r as isize {
                    let values = row(&src, w, y.clamp(0, h as isize - 1) as usize, r);
                    for (x, p) in values.iter().enumerate() {
                        for c in 0..4 {
                            sums[x][c] += p[c] as i64;
                        }
                    }
                    rows.push_back(values);
                }
                for y in 0..h {
                    for (x, sum) in sums.iter().enumerate() {
                        write(x, y, color(*sum, count));
                    }
                    if y + 1 < h {
                        let old = rows.pop_front().unwrap();
                        let next = row(&src, w, (y + r + 1).min(h - 1), r);
                        for x in 0..w {
                            for c in 0..4 {
                                sums[x][c] += next[x][c] as i64 - old[x][c] as i64;
                            }
                        }
                        rows.push_back(next);
                    }
                }
            }
            1..=3 => {
                let kernel = match kind {
                    1 => [0, -1, 0, -1, 5, -1, 0, -1, 0],
                    2 => [-1, -1, -1, -1, 8, -1, -1, -1, -1],
                    _ => [-2, -1, 0, -1, 1, 1, 0, 1, 2],
                };
                for y in 0..h {
                    for x in 0..w {
                        let srcp = src.get(x, y);
                        if srcp >> 24 == 0 {
                            continue;
                        }
                        let mut p = srcp & 0xff000000;
                        for shift in [0, 8, 16] {
                            let mut val = if kind == 3 { 128 } else { 0 };
                            let mut k = 0;
                            for dy in -1isize..=1 {
                                for dx in -1isize..=1 {
                                    let n = src.get(
                                        (x as isize + dx).clamp(0, w as isize - 1) as usize,
                                        (y as isize + dy).clamp(0, h as isize - 1) as usize,
                                    );
                                    val += kernel[k]
                                        * ((((n >> shift) & 255) * (n >> 24) / 255) as i32);
                                    k += 1;
                                }
                            }
                            let before = ((srcp >> shift) & 255) as i32;
                            val = (before * (100 - amount) + val.clamp(0, 255) * amount + 50) / 100;
                            p |= (val as u32) << shift;
                        }
                        write(x, y, p);
                    }
                }
            }
            4 => {
                let block = amount.min(64) as usize;
                for top in (0..h).step_by(block) {
                    for left in (0..w).step_by(block) {
                        let right = (left + block).min(w);
                        let bottom = (top + block).min(h);
                        let mut sum = [0i64; 4];
                        for y in top..bottom {
                            for x in left..right {
                                let s = sample(src.get(x, y));
                                for c in 0..4 {
                                    sum[c] += s[c];
                                }
                            }
                        }
                        let p = color(sum, ((right - left) * (bottom - top)) as i64);
                        for y in top..bottom {
                            for x in left..right {
                                write(x, y, p);
                            }
                        }
                    }
                }
            }
            5 => {
                let mut noise = Noise::new();
                for y in 0..h {
                    for x in 0..w {
                        let before = src.get(x, y);
                        if before >> 24 == 0 {
                            continue;
                        }
                        let delta = noise.delta(amount);
                        let mut p = before & 0xff000000;
                        for shift in [0, 8, 16] {
                            p |= ((((before >> shift) & 255) as i32 + delta).clamp(0, 255) as u32)
                                << shift;
                        }
                        write(x, y, p);
                    }
                }
            }
            _ => {
                for y in 0..h {
                    for x in 0..w {
                        let before = src.get(x, y);
                        let dx = (x as f64 + 0.5 - w as f64 / 2.) / (w as f64 / 2.);
                        let dy = (y as f64 + 0.5 - h as f64 / 2.) / (h as f64 / 2.);
                        let f =
                            (1. - amount as f64 / 100. * (dx * dx + dy * dy) / 2.).clamp(0., 1.);
                        let mut p = before & 0xff000000;
                        for shift in [0, 8, 16] {
                            p |= ((((before >> shift) & 255) as f64 * f).round() as u32) << shift;
                        }
                        write(x, y, p);
                    }
                }
            }
        }
        self.begin();
        *self.raster() = out;
        self.mark_all();
        self.end();
        Ok(())
    }
}
