//! Additional effects ported from the six original C++ effect families.
//! Work happens on a COW snapshot; validation and computation precede mutation.
use crate::{document::Document, pixels::Pixels, selection::Selection};
use serde_json::Value;
use std::{collections::VecDeque, f64::consts::PI};
type Sample = [f64; 4];
fn c(p: u32, s: u32) -> i32 {
    ((p >> s) & 255) as i32
}
fn luma(p: u32) -> i32 {
    (299 * c(p, 16) + 587 * c(p, 8) + 114 * c(p, 0) + 500) / 1000
}
fn unpack(p: u32) -> Sample {
    let a = (p >> 24) as f64;
    [
        a,
        c(p, 16) as f64 * a,
        c(p, 8) as f64 * a,
        c(p, 0) as f64 * a,
    ]
}
fn add(sum: &mut Sample, p: Sample, weight: f64) {
    for i in 0..4 {
        sum[i] += p[i] * weight;
    }
}
fn pack(p: Sample) -> u32 {
    let a = p[0].round().clamp(0., 255.) as u32;
    if a == 0 || p[0] <= 0. {
        return 0;
    }
    let mut out = a << 24;
    for i in 1..4 {
        out |= ((p[i] / p[0]).round().clamp(0., 255.) as u32) << (24 - i * 8);
    }
    out
}
fn sample(src: &Pixels, w: usize, h: usize, x: f64, y: f64) -> Sample {
    let x = x.clamp(0., (w - 1) as f64);
    let y = y.clamp(0., (h - 1) as f64);
    let (ix, iy) = (x as usize, y as usize);
    let (fx, fy) = (x - ix as f64, y - iy as f64);
    let mut out = [0.; 4];
    for dy in 0..2 {
        for dx in 0..2 {
            add(
                &mut out,
                unpack(src.get((ix + dx).min(w - 1), (iy + dy).min(h - 1))),
                if dx == 0 { 1. - fx } else { fx } * if dy == 0 { 1. - fy } else { fy },
            );
        }
    }
    out
}
fn at(src: &Pixels, w: usize, h: usize, x: i32, y: i32) -> u32 {
    src.get(
        x.clamp(0, w as i32 - 1) as usize,
        y.clamp(0, h as i32 - 1) as usize,
    )
}
fn param(v: &Value, key: &str, default: i32, min: i32, max: i32) -> Result<i32, String> {
    let n = match v.get(key) {
        None => default as i64,
        Some(n) => n
            .as_i64()
            .ok_or_else(|| format!("Parámetro entero inválido: {key}"))?,
    };
    if n < min as i64 || n > max as i64 {
        return Err(format!("Parámetro fuera de rango: {key}"));
    }
    Ok(n as i32)
}
fn u32param(v: &Value, key: &str, default: u32) -> Result<u32, String> {
    v.get(key).map_or(Ok(default), |n| {
        n.as_u64()
            .filter(|n| *n <= u32::MAX as u64)
            .map(|n| n as u32)
            .ok_or_else(|| format!("Parámetro inválido: {key}"))
    })
}
fn boolean(v: &Value, key: &str) -> Result<bool, String> {
    v.get(key).map_or(Ok(false), |n| {
        n.as_bool()
            .ok_or_else(|| format!("Parámetro inválido: {key}"))
    })
}
fn gaussian_row(src: &Pixels, w: usize, y: usize, r: i32, weights: &[f64]) -> Vec<[f32; 4]> {
    (0..w)
        .map(|x| {
            let mut sum = [0.; 4];
            for dx in -r..=r {
                add(
                    &mut sum,
                    unpack(src.get((x as i32 + dx).clamp(0, w as i32 - 1) as usize, y)),
                    weights[(dx + r) as usize],
                );
            }
            sum.map(|v| v as f32)
        })
        .collect()
}
fn blur(
    src: &Pixels,
    w: usize,
    h: usize,
    kind: i32,
    amount: i32,
    angle: i32,
    cx: i32,
    cy: i32,
) -> Pixels {
    if amount == 0 {
        return src.clone();
    }
    let mut out = src.clone();
    if kind == 0 {
        let r = amount;
        let sigma = (amount as f64 / 2.).max(0.5);
        let mut weights: Vec<_> = (-r..=r)
            .map(|i| (-(i * i) as f64 / (2. * sigma * sigma)).exp())
            .collect();
        let total: f64 = weights.iter().sum();
        for v in &mut weights {
            *v /= total;
        }
        // At most 65 rows, instead of a full width*height*16 intermediate image.
        let mut rows = VecDeque::new();
        for y in -r..=r {
            rows.push_back(gaussian_row(
                src,
                w,
                y.clamp(0, h as i32 - 1) as usize,
                r,
                &weights,
            ));
        }
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0.; 4];
                for (row, weight) in rows.iter().zip(&weights) {
                    for c in 0..4 {
                        sum[c] += row[x][c] as f64 * weight;
                    }
                }
                out.set(x, y, pack(sum));
            }
            if y + 1 < h {
                rows.pop_front();
                rows.push_back(gaussian_row(
                    src,
                    w,
                    (y + r as usize + 1).min(h - 1),
                    r,
                    &weights,
                ));
            }
        }
    } else {
        let direction = angle as f64 * PI / 180.;
        let center_x = (w - 1) as f64 * cx as f64 / 100.;
        let center_y = (h - 1) as f64 * cy as f64 / 100.;
        let samples = (amount + 1).clamp(2, 32);
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0.; 4];
                for i in 0..samples {
                    let t = i as f64 / (samples - 1) as f64;
                    let (mut sx, mut sy) = (x as f64, y as f64);
                    if kind == 1 {
                        let d = (t - 0.5) * amount as f64;
                        sx += direction.cos() * d;
                        sy += direction.sin() * d;
                    } else if kind == 2 {
                        let a = (t - 0.5) * amount as f64 * PI / 180.;
                        let (dx, dy) = (sx - center_x, sy - center_y);
                        sx = center_x + dx * a.cos() - dy * a.sin();
                        sy = center_y + dx * a.sin() + dy * a.cos();
                    } else {
                        let scale = 1. - t * amount as f64 / 200.;
                        sx = center_x + (sx - center_x) * scale;
                        sy = center_y + (sy - center_y) * scale;
                    }
                    add(&mut sum, sample(src, w, h, sx, sy), 1. / samples as f64);
                }
                out.set(x, y, pack(sum));
            }
        }
    }
    out
}
fn distortion(
    src: &Pixels,
    w: usize,
    h: usize,
    kind: i32,
    amount: i32,
    size: i32,
    angle: i32,
    cx: i32,
    cy: i32,
) -> Pixels {
    if amount == 0 {
        return src.clone();
    }
    let mut out = src.clone();
    let center_x = (w - 1) as f64 * cx as f64 / 100.;
    let center_y = (h - 1) as f64 * cy as f64 / 100.;
    let radius = (w.min(h) as f64 * size as f64 / 200.).max(0.5);
    let direction = angle as f64 * PI / 180.;
    let mut random = crate::effects::Noise::new();
    for y in 0..h {
        for x in 0..w {
            let dx = x as f64 - center_x;
            let dy = y as f64 - center_y;
            let r = dx.hypot(dy);
            let (mut sx, mut sy) = (x as f64, y as f64);
            match kind {
                0 => {
                    if r >= radius {
                        continue;
                    }
                    let a = amount as f64 * PI / 180. * (1. - r / radius).powi(2);
                    sx = center_x + dx * a.cos() - dy * a.sin();
                    sy = center_y + dx * a.sin() + dy * a.cos();
                }
                1 => {
                    if r >= radius || r == 0. {
                        continue;
                    }
                    let f = (r / radius).powf(amount as f64 / 100.);
                    sx = center_x + dx * f;
                    sy = center_y + dy * f;
                }
                2 => {
                    if r == 0. {
                        continue;
                    }
                    let f = (r + amount as f64 / 5. * (r * 2. * PI / size as f64).sin()) / r;
                    sx = center_x + dx * f;
                    sy = center_y + dy * f;
                }
                3 => {
                    let u = dx * direction.cos() + dy * direction.sin();
                    let vv = -dx * direction.sin() + dy * direction.cos();
                    let du = amount as f64 / 5. * (vv * 2. * PI / size as f64).sin();
                    let dv = amount as f64 / 5. * (u * 2. * PI / size as f64).sin();
                    sx += du * direction.cos() - dv * direction.sin();
                    sy += du * direction.sin() + dv * direction.cos();
                }
                _ => {
                    let mut scatter = || {
                        let lo = random.next() as f64;
                        let hi = random.next() as f64;
                        ((lo + hi * 4294967296.) / 18446744073709551616.)
                            .min(1. - f64::EPSILON / 2.)
                            * 2.
                            - 1.
                    };
                    sx += scatter() * amount.abs() as f64 / 5.;
                    sy += scatter() * amount.abs() as f64 / 5.;
                }
            }
            out.set(x, y, pack(sample(src, w, h, sx, sy)));
        }
    }
    out
}
struct Histogram {
    weights: [i64; 32],
    colors: [[i64; 3]; 32],
    hist: [[i32; 256]; 3],
    blocks: [[i32; 16]; 3],
    total: i32,
}
impl Histogram {
    fn column(
        &mut self,
        src: &Pixels,
        w: usize,
        h: usize,
        x: i32,
        y: i32,
        r: i32,
        kind: i32,
        strength: i32,
        sign: i32,
    ) {
        for dy in -r..=r {
            let p = at(src, w, h, x, y + dy);
            let alpha = (p >> 24) as i32;
            if alpha == 0 {
                continue;
            }
            if kind == 0 {
                let bin = (luma(p) * (strength - 1) / 255) as usize;
                self.weights[bin] += (sign * alpha) as i64;
                for cc in 0..3 {
                    self.colors[bin][cc] += (sign * c(p, 16 - cc as u32 * 8) * alpha) as i64;
                }
            } else {
                self.total += sign;
                for cc in 0..3 {
                    let value = c(p, 16 - cc as u32 * 8) as usize;
                    self.hist[cc][value] += sign;
                    self.blocks[cc][value / 16] += sign;
                }
            }
        }
    }
}
fn neighborhood(src: &Pixels, w: usize, h: usize, kind: i32, strength: i32, r: i32) -> Pixels {
    let mut out = src.clone();
    for y in 0..h {
        let mut hist = Histogram {
            weights: [0; 32],
            colors: [[0; 3]; 32],
            hist: [[0; 256]; 3],
            blocks: [[0; 16]; 3],
            total: 0,
        };
        for x in -r..=r {
            hist.column(src, w, h, x, y as i32, r, kind, strength, 1);
        }
        for x in 0..w {
            let p = src.get(x, y);
            if p >> 24 != 0 {
                let mut result = p & 0xff000000;
                if kind == 0 {
                    let mut best = 0;
                    for i in 1..strength as usize {
                        if hist.weights[i] > hist.weights[best] {
                            best = i;
                        }
                    }
                    for cc in 0..3 {
                        result |= (((hist.colors[best][cc] + hist.weights[best] / 2)
                            / hist.weights[best]) as u32)
                            << (16 - cc * 8);
                    }
                } else {
                    for cc in 0..3 {
                        let target = (hist.total - 1) * strength / 100;
                        let (mut acc, mut block) = (0, 0);
                        while block < 15 && acc + hist.blocks[cc][block] <= target {
                            acc += hist.blocks[cc][block];
                            block += 1;
                        }
                        let mut value = block * 16;
                        while value < 255 && acc + hist.hist[cc][value] <= target {
                            acc += hist.hist[cc][value];
                            value += 1;
                        }
                        result |= (value as u32) << (16 - cc * 8);
                    }
                }
                out.set(x, y, result);
            }
            hist.column(src, w, h, x as i32 - r, y as i32, r, kind, strength, -1);
            hist.column(src, w, h, x as i32 + r + 1, y as i32, r, kind, strength, 1);
        }
    }
    out
}
fn mix(old: i32, new: i32, strength: i32) -> u32 {
    ((old * (100 - strength) + new * strength + 50) / 100).clamp(0, 255) as u32
}
fn artistic(
    src: &Pixels,
    w: usize,
    h: usize,
    kind: i32,
    strength: i32,
    r: i32,
    threshold: i32,
) -> Pixels {
    if strength == 0 && kind != 5 {
        return src.clone();
    }
    if kind == 0 || kind == 5 {
        return neighborhood(src, w, h, kind, strength, r);
    }
    let blurred = if [1, 3, 4].contains(&kind) {
        Some(blur(src, w, h, 0, r, 0, 50, 50))
    } else {
        None
    };
    let mut out = src.clone();
    for y in 0..h {
        for x in 0..w {
            let p = src.get(x, y);
            if p >> 24 == 0 {
                continue;
            }
            let mut result = p & 0xff000000;
            if kind == 1 {
                let base = luma(p);
                let smooth = luma(blurred.as_ref().unwrap().get(x, y)).max(1);
                let sketch = ((base * 255 + smooth / 2) / smooth).min(255);
                for shift in [0, 8, 16] {
                    result |= mix(c(p, shift), sketch, strength) << shift;
                }
            } else if kind == 2 {
                let kx = [-1, 0, 1, -2, 0, 2, -1, 0, 1];
                let ky = [-1, -2, -1, 0, 0, 0, 1, 2, 1];
                let (mut gx, mut gy, mut k) = (0, 0, 0);
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let n = at(src, w, h, x as i32 + dx, y as i32 + dy);
                        let v = if n >> 24 != 0 { luma(n) } else { luma(p) };
                        gx += v * kx[k];
                        gy += v * ky[k];
                        k += 1;
                    }
                }
                let edge = (gx as f64).hypot(gy as f64) / 4. > threshold as f64;
                for shift in [0, 8, 16] {
                    let old = c(p, shift);
                    let ink = if edge {
                        0
                    } else {
                        ((old * 5 + 127) / 255) * 51
                    };
                    result |= mix(old, ink, strength) << shift;
                }
            } else if kind == 6 {
                let (mut r, g, b) = (c(p, 16), c(p, 8), c(p, 0));
                if r >= threshold && r * 2 > 3 * g.max(b) {
                    r = mix(r, (g + b) / 2, strength) as i32;
                }
                result |= (r as u32) << 16 | (g as u32) << 8 | b as u32;
            } else {
                for shift in [0, 8, 16] {
                    let old = c(p, shift);
                    let soft = c(blurred.as_ref().unwrap().get(x, y), shift);
                    let mut value = 255 - ((255 - old) * (255 - soft) + 127) / 255;
                    if kind == 4 {
                        let warm = (soft
                            + if shift == 16 {
                                8
                            } else if shift == 0 {
                                -8
                            } else {
                                0
                            })
                        .clamp(0, 255);
                        value = (old + warm) / 2;
                    }
                    result |= mix(old, value, strength) << shift;
                }
            }
            out.set(x, y, result);
        }
    }
    out
}
fn hash(x: i32, y: i32, seed: u32) -> u32 {
    let mut n = (x as u32)
        .wrapping_mul(0x9e3779b9)
        .wrapping_add((y as u32).wrapping_mul(0x85ebca6b))
        .wrapping_add(seed);
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846ca68b);
    n ^ (n >> 16)
}
fn random(x: i32, y: i32, seed: u32) -> f64 {
    hash(x, y, seed) as f64 / 4294967295.
}
fn noise(x: f64, y: f64, seed: u32) -> f64 {
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let (mut fx, mut fy) = (x - ix as f64, y - iy as f64);
    fx = fx * fx * (3. - 2. * fx);
    fy = fy * fy * (3. - 2. * fy);
    (random(ix, iy, seed) * (1. - fx) + random(ix + 1, iy, seed) * fx) * (1. - fy)
        + (random(ix, iy + 1, seed) * (1. - fx) + random(ix + 1, iy + 1, seed) * fx) * fy
}
fn utility(
    src: &Pixels,
    w: usize,
    h: usize,
    kind: i32,
    amount: i32,
    size: i32,
    parameter: i32,
) -> Pixels {
    if amount == 0 {
        return src.clone();
    }
    let mut out = src.clone();
    let mut offsets = Vec::new();
    if kind == 0 {
        for i in 0..size {
            let a = (parameter as f64 + 360. * i as f64 / size as f64) * PI / 180.;
            offsets.push((a.cos() * amount as f64, a.sin() * amount as f64));
        }
    }
    if kind == 1 {
        for i in 0..24 {
            let r = amount as f64 * ((i as f64 + 0.5) / 24.).sqrt();
            let a = i as f64 * 2.399963229728653;
            offsets.push((a.cos() * r, a.sin() * r));
            offsets.push((-a.cos() * r, -a.sin() * r));
        }
    }
    let bayer = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    for y in 0..h {
        for x in 0..w {
            let p = src.get(x, y);
            if kind <= 3 {
                let mut sum = [0.; 4];
                if kind <= 1 {
                    for (dx, dy) in &offsets {
                        add(
                            &mut sum,
                            sample(src, w, h, x as f64 + dx, y as f64 + dy),
                            1. / offsets.len() as f64,
                        );
                    }
                } else if kind == 2 {
                    let sx = x as f64
                        + (noise(
                            x as f64 / size as f64,
                            y as f64 / size as f64,
                            parameter as u32,
                        ) - 0.5)
                            * amount as f64
                            / 2.;
                    let sy = y as f64
                        + (noise(
                            x as f64 / size as f64,
                            y as f64 / size as f64,
                            (parameter + 7919) as u32,
                        ) - 0.5)
                            * amount as f64
                            / 2.;
                    sum = sample(src, w, h, sx, sy);
                } else {
                    let dx = x as f64 - (w - 1) as f64 / 2.;
                    let dy = y as f64 - (h - 1) as f64 / 2.;
                    let r2 = dx * dx + dy * dy;
                    let radius = w.min(h) as f64 * size as f64 / 200.;
                    if r2 == 0. {
                        continue;
                    }
                    let factor =
                        1. - amount as f64 / 100. + amount as f64 / 100. * radius * radius / r2;
                    sum = sample(
                        src,
                        w,
                        h,
                        (w - 1) as f64 / 2. + dx * factor,
                        (h - 1) as f64 / 2. + dy * factor,
                    );
                }
                out.set(x, y, pack(sum));
                continue;
            }
            if p >> 24 == 0 {
                continue;
            }
            let mut result = p & 0xff000000;
            if kind == 4 {
                let mut sum = [0.; 4];
                let mut total = 0.;
                for dy in -size..=size {
                    for dx in -size..=size {
                        let n = at(src, w, h, x as i32 + dx, y as i32 + dy);
                        if n >> 24 == 0 {
                            continue;
                        }
                        let diff = [0, 8, 16]
                            .into_iter()
                            .map(|s| (c(p, s) - c(n, s)).abs())
                            .max()
                            .unwrap();
                        if diff > parameter {
                            continue;
                        }
                        let weight = 1. / (1 + dx * dx + dy * dy) as f64;
                        add(&mut sum, unpack(n), weight);
                        total += weight;
                    }
                }
                if total == 0. {
                    continue;
                }
                let smooth = pack(sum);
                for shift in [0, 8, 16] {
                    result |= mix(c(p, shift), c(smooth, shift), amount) << shift;
                }
            } else if kind == 5 {
                let (mut low, mut high) = (255, 0);
                for dy in -size..=size {
                    for dx in -size..=size {
                        let n = at(src, w, h, x as i32 + dx, y as i32 + dy);
                        let v = if n >> 24 != 0 { luma(n) } else { luma(p) };
                        low = low.min(v);
                        high = high.max(v);
                    }
                }
                let edge = 255 - (high - low);
                for shift in [0, 8, 16] {
                    result |= mix(c(p, shift), edge, amount) << shift;
                }
            } else if kind == 6 {
                let a = parameter as f64 * PI / 180.;
                let n = pack(sample(
                    src,
                    w,
                    h,
                    x as f64 + a.cos() * size as f64,
                    y as f64 + a.sin() * size as f64,
                ));
                for shift in [0, 8, 16] {
                    let v = (128 + c(p, shift) - c(n, shift)).clamp(0, 255);
                    result |= mix(c(p, shift), v, amount) << shift;
                }
            } else {
                for shift in [0, 8, 16] {
                    let biased = c(p, shift) as f64 * (size - 1) as f64 / 255.
                        + (bayer[(y % 4) * 4 + x % 4] as f64 + 0.5) / 16.
                        - 0.5;
                    let band = (biased.round() as i32).clamp(0, size - 1);
                    let value = (band * 255 + (size - 1) / 2) / (size - 1);
                    result |= mix(c(p, shift), value, amount) << shift;
                }
            }
            out.set(x, y, result);
        }
    }
    out
}
fn render(
    w: usize,
    h: usize,
    kind: i32,
    scale: i32,
    detail: i32,
    seed: u32,
    first: u32,
    second: u32,
) -> Pixels {
    let mut out = Pixels::new(w, h, 0);
    for y in 0..h {
        for x in 0..w {
            let mut value = 0.;
            if kind == 0 {
                let (mut total, mut weight, mut frequency) = (0., 1., 1.);
                for i in 0..detail.min(8) {
                    value += noise(
                        x as f64 * frequency / scale as f64,
                        y as f64 * frequency / scale as f64,
                        seed.wrapping_add(i as u32 * 997),
                    ) * weight;
                    total += weight;
                    frequency *= 2.;
                    weight *= 0.5;
                }
                value /= total;
            } else if kind <= 2 {
                let (ix, iy) = (x as i32 / scale, y as i32 / scale);
                let mut nearest = f64::MAX;
                let (mut bx, mut by) = (0, 0);
                for dy in -2..=2 {
                    for dx in -2..=2 {
                        let (gx, gy) = (ix + dx, iy + dy);
                        let px = (gx as f64 + random(gx, gy, seed)) * scale as f64;
                        let py = (gy as f64 + random(gx, gy, seed ^ 0xa5a5a5a5)) * scale as f64;
                        let d = (x as f64 - px).hypot(y as f64 - py);
                        if d < nearest {
                            nearest = d;
                            bx = gx;
                            by = gy;
                        }
                    }
                }
                value = if kind == 1 {
                    random(bx, by, seed ^ 0x3c6ef372)
                } else {
                    (nearest / (scale as f64 * 0.8)).clamp(0., 1.)
                };
            } else {
                let span = 3.5 / scale as f64;
                let px = (x as f64 + 0.5 - w as f64 / 2.) / w.min(h) as f64 * span
                    + if kind == 3 { -0.75 } else { 0. };
                let py = (y as f64 + 0.5 - h as f64 / 2.) / w.min(h) as f64 * span;
                let (mut zx, mut zy) = if kind == 3 { (0., 0.) } else { (px, py) };
                let cx = if kind == 3 {
                    px
                } else if seed == 0 {
                    -0.8
                } else {
                    random(0, 0, seed) * 1.6 - 0.8
                };
                let cy = if kind == 3 {
                    py
                } else if seed == 0 {
                    0.156
                } else {
                    random(1, 0, seed) * 1.6 - 0.8
                };
                let mut iteration = 0;
                while iteration < detail && zx * zx + zy * zy <= 4. {
                    let next = zx * zx - zy * zy + cx;
                    zy = 2. * zx * zy + cy;
                    zx = next;
                    iteration += 1;
                }
                value = if iteration == detail {
                    0.
                } else {
                    1. - iteration as f64 / detail as f64
                };
            }
            let t = value.clamp(0., 1.);
            let mut sum = [0.; 4];
            add(&mut sum, unpack(first), 1. - t);
            add(&mut sum, unpack(second), t);
            out.set(x, y, pack(sum));
        }
    }
    out
}
fn edt(input: &[f32], output: &mut [f32], positions: &mut [usize], boundaries: &mut [f64]) {
    let n = input.len();
    let mut k = 0;
    positions[0] = 0;
    boundaries[0] = f64::NEG_INFINITY;
    boundaries[1] = f64::INFINITY;
    for q in 1..n {
        let mut s;
        loop {
            let p = positions[k];
            s = (input[q] as f64 + (q * q) as f64 - input[p] as f64 - (p * p) as f64)
                / (2. * (q - p) as f64);
            if s > boundaries[k] || k == 0 {
                break;
            }
            k -= 1;
        }
        k += 1;
        positions[k] = q;
        boundaries[k] = s;
        boundaries[k + 1] = f64::INFINITY;
    }
    k = 0;
    for (q, out) in output.iter_mut().enumerate() {
        while boundaries[k + 1] < (q as f64) {
            k += 1;
        }
        let delta = q as f64 - positions[k] as f64;
        *out = (delta * delta + input[positions[k]] as f64) as f32;
    }
}
fn distances(
    src: &Pixels,
    w: usize,
    h: usize,
    threshold: i32,
    to_opaque: bool,
) -> Result<Vec<f32>, String> {
    let mut grid = Vec::new();
    grid.try_reserve_exact(w * h)
        .map_err(|_| "Memoria insuficiente para distancias de objeto")?;
    for y in 0..h {
        for x in 0..w {
            grid.push(if ((src.get(x, y) >> 24) as i32 > threshold) == to_opaque {
                0.
            } else {
                1_000_000_000.
            });
        }
    }
    let n = w.max(h);
    let mut input = vec![0.; n];
    let mut output = vec![0.; n];
    let mut positions = vec![0; n];
    let mut boundaries = vec![0.; n + 1];
    for y in 0..h {
        input[..w].copy_from_slice(&grid[y * w..(y + 1) * w]);
        edt(
            &input[..w],
            &mut output[..w],
            &mut positions,
            &mut boundaries,
        );
        grid[y * w..(y + 1) * w].copy_from_slice(&output[..w]);
    }
    for x in 0..w {
        for y in 0..h {
            input[y] = grid[y * w + x];
        }
        edt(
            &input[..h],
            &mut output[..h],
            &mut positions,
            &mut boundaries,
        );
        for y in 0..h {
            grid[y * w + x] = output[y];
        }
    }
    Ok(grid)
}
fn over(top: u32, bottom: u32) -> u32 {
    let a = (top >> 24) as f64 / 255.;
    let b = (bottom >> 24) as f64 / 255.;
    let alpha = a + b * (1. - a);
    if alpha <= 0. {
        return 0;
    }
    let mut out = ((alpha * 255.).round() as u32) << 24;
    for s in [0, 8, 16] {
        out |= (((c(top, s) as f64 * a + c(bottom, s) as f64 * b * (1. - a)) / alpha)
            .round()
            .clamp(0., 255.) as u32)
            << s;
    }
    out
}
fn object(
    src: &Pixels,
    w: usize,
    h: usize,
    kind: i32,
    amount: i32,
    tolerance: i32,
    color: u32,
    option: bool,
    selection: Option<&Selection>,
) -> Result<Pixels, String> {
    let selected = |x, y| selection.is_none_or(|s| s.get(x, y));
    let mut out = src.clone();
    if kind == 0 {
        let (mut left, mut top, mut right, mut bottom, mut sl, mut st, mut sr, mut sb) =
            (w as i32, h as i32, -1, -1, w as i32, h as i32, -1, -1);
        for y in 0..h {
            for x in 0..w {
                if !selected(x, y) {
                    continue;
                }
                let (x, y) = (x as i32, y as i32);
                sl = sl.min(x);
                st = st.min(y);
                sr = sr.max(x);
                sb = sb.max(y);
                if (src.get(x as usize, y as usize) >> 24) as i32 <= tolerance {
                    continue;
                }
                left = left.min(x);
                right = right.max(x);
                top = top.min(y);
                bottom = bottom.max(y);
            }
        }
        if right < left || bottom < top {
            return Ok(out);
        }
        let bw = right - left + 1;
        let bh = bottom - top + 1;
        let horizontal = amount % 3;
        let vertical = amount / 3;
        let nx = if horizontal == 0 {
            sl
        } else if horizontal == 1 {
            sl + (sr - sl + 1 - bw) / 2
        } else {
            sr - bw + 1
        };
        let ny = if vertical == 0 {
            st
        } else if vertical == 1 {
            st + (sb - st + 1 - bh) / 2
        } else {
            sb - bh + 1
        };
        if nx == left && ny == top {
            return Ok(out);
        }
        for y in 0..h {
            for x in 0..w {
                if selected(x, y) {
                    out.set(x, y, 0);
                }
            }
        }
        for y in top..=bottom {
            for x in left..=right {
                if !selected(x as usize, y as usize) {
                    continue;
                }
                let (dx, dy) = ((nx + x - left) as usize, (ny + y - top) as usize);
                if selected(dx, dy) {
                    out.set(dx, dy, src.get(x as usize, y as usize));
                }
            }
        }
        return Ok(out);
    }
    if amount == 0 {
        return Ok(out);
    }
    let grid = distances(src, w, h, tolerance, kind == 2)?;
    for y in 0..h {
        for x in 0..w {
            if !selected(x, y) {
                continue;
            }
            let p = src.get(x, y);
            let mut d = (grid[y * w + x] as f64).sqrt();
            if kind == 1 {
                if p >> 24 == 0 {
                    continue;
                }
                if option {
                    d = d.min(x.min(y).min(w - 1 - x).min(h - 1 - y) as f64);
                }
                let alpha = ((p >> 24) as f64 * (d / amount as f64).min(1.)).round() as u32;
                out.set(x, y, (p & 0xffffff) | (alpha << 24));
            } else {
                if d > amount as f64 {
                    continue;
                }
                let weight = if option {
                    (1. - d / (amount as f64 + 1.)).clamp(0., 1.)
                } else {
                    1.
                };
                let alpha = ((color >> 24) as f64 * weight).round() as u32;
                out.set(x, y, over(p, (color & 0xffffff) | (alpha << 24)));
            }
        }
    }
    Ok(out)
}
impl Document {
    pub fn advanced_effect(&mut self, family: &str, v: &Value) -> Result<(), String> {
        let kind = param(v, "kind", 0, 0, 7)?;
        let w = self.width;
        let h = self.height;
        let src = &self.state.layers[self.state.active].pixels;
        let out = match family {
            "blur" => {
                if kind > 3 {
                    return Err("Desenfoque desconocido".into());
                }
                let max = if kind == 0 {
                    32
                } else if kind == 2 {
                    45
                } else {
                    100
                };
                let amount = param(v, "amount", 5, 0, max)?;
                let angle = param(v, "angle", 0, -180, 180)?;
                let cx = param(v, "cx", 50, 0, 100)?;
                let cy = param(v, "cy", 50, 0, 100)?;
                if amount == 0 {
                    return Ok(());
                }
                blur(src, w, h, kind, amount, angle, cx, cy)
            }
            "distortion" => {
                if kind > 4 {
                    return Err("Distorsión desconocida".into());
                }
                let max = if kind == 0 { 180 } else { 100 };
                let amount = param(v, "amount", 30, -max, max)?;
                let size = param(v, "size", 50, 1, 100)?;
                let angle = param(v, "angle", 0, -180, 180)?;
                let cx = param(v, "cx", 50, 0, 100)?;
                let cy = param(v, "cy", 50, 0, 100)?;
                if amount == 0 {
                    return Ok(());
                }
                distortion(src, w, h, kind, amount, size, angle, cx, cy)
            }
            "artistic" => {
                if kind > 6 {
                    return Err("Estilo desconocido".into());
                }
                let strength = param(
                    v,
                    "strength",
                    if kind == 0 { 12 } else { 50 },
                    if kind == 0 { 2 } else { 0 },
                    if kind == 0 { 32 } else { 100 },
                )?;
                let radius = param(
                    v,
                    "radius",
                    3,
                    1,
                    if kind == 0 {
                        8
                    } else if kind == 5 {
                        4
                    } else {
                        16
                    },
                )?;
                let threshold = param(v, "threshold", 80, 0, 255)?;
                if strength == 0 && kind != 5 {
                    return Ok(());
                }
                artistic(src, w, h, kind, strength, radius, threshold)
            }
            "utility" => {
                let max = if kind == 0 {
                    64
                } else if kind == 1 {
                    32
                } else {
                    100
                };
                let amount = param(v, "amount", 25, 0, max)?;
                let (min, max) = match kind {
                    0 | 7 => (2, 16),
                    4 => (1, 3),
                    5 | 6 => (1, 8),
                    _ => (1, 128),
                };
                let size = param(v, "size", if kind == 4 { 2 } else { 4 }, min, max)?;
                let (min, max) = match kind {
                    0 | 6 => (-180, 180),
                    2 => (0, 10000),
                    4 => (0, 255),
                    _ => (i32::MIN, i32::MAX),
                };
                let parameter = param(v, "parameter", if kind == 4 { 32 } else { 0 }, min, max)?;
                if amount == 0 {
                    return Ok(());
                }
                utility(src, w, h, kind, amount, size, parameter)
            }
            "render" => {
                if kind > 4 || w * h > 4_000_000 {
                    return Err("Los patrones admiten hasta 4 millones de píxeles".into());
                }
                let scale = param(v, "scale", 32, 1, 512)?;
                let detail = param(v, "detail", 16, 1, 128)?;
                let seed = u32param(v, "seed", 0)?;
                let first = u32param(v, "first", 0xff000000)?;
                let second = u32param(v, "second", 0xffffffff)?;
                render(w, h, kind, scale, detail, seed, first, second)
            }
            "object" => {
                if kind > 2 {
                    return Err("Efecto de objeto desconocido".into());
                }
                let amount = param(
                    v,
                    "amount",
                    if kind == 0 { 4 } else { 8 },
                    0,
                    if kind == 0 { 8 } else { 64 },
                )?;
                let tolerance = param(v, "tolerance", 0, 0, 255)?;
                let color = u32param(v, "color", 0xff000000)?;
                let option = boolean(v, "option")?;
                if kind != 0 && amount == 0 {
                    return Ok(());
                }
                object(
                    src,
                    w,
                    h,
                    kind,
                    amount,
                    tolerance,
                    color,
                    option,
                    self.state.selection.as_ref(),
                )?
            }
            _ => return Err("Familia de efectos desconocida".into()),
        };
        let mask = self.state.selection.clone();
        self.begin();
        let pixels = self.raster();
        if let Some(mask) = mask {
            for y in 0..h {
                for x in 0..w {
                    if mask.get(x, y) {
                        pixels.set(x, y, out.get(x, y));
                    }
                }
            }
        } else {
            *pixels = out;
        }
        self.mark_all();
        self.end();
        Ok(())
    }
}
