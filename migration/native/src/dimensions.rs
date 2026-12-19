//! Atomic full-document geometry; history snapshots retain dimensions as well as pixels.
use crate::{document::Document, pixels::Pixels, selection::Selection};
fn limit(w: usize, h: usize, layers: usize) -> Result<(), String> {
    if w == 0 || h == 0 || w > 6000 || h > 6000 {
        return Err("Dimensiones entre 1 y 6000 píxeles por lado".into());
    }
    if w.saturating_mul(h).saturating_mul(layers).saturating_mul(4) > 256 * 1024 * 1024 {
        return Err(
            "La operación supera el presupuesto de 256 MiB de capas; reduce tamaño o capas".into(),
        );
    }
    Ok(())
}
fn bilinear(src: &Pixels, x: f64, y: f64) -> u32 {
    let ix = x.floor();
    let iy = y.floor();
    let fx = x - ix;
    let fy = y - iy;
    let mut alpha = 0.;
    let mut rgb = [0.; 3];
    for (dy, wy) in [(0., 1. - fy), (1., fy)] {
        for (dx, wx) in [(0., 1. - fx), (1., fx)] {
            let p = src.get(
                (ix + dx).clamp(0., (src.width - 1) as f64) as usize,
                (iy + dy).clamp(0., (src.height - 1) as f64) as usize,
            );
            let a = (p >> 24) as f64 * wx * wy;
            alpha += a;
            for (c, n) in rgb.iter_mut().enumerate() {
                *n += ((p >> (16 - c * 8)) & 255) as f64 * a;
            }
        }
    }
    let a = alpha.round() as u32;
    if a == 0 {
        return 0;
    }
    let mut p = a << 24;
    for (c, n) in rgb.iter().enumerate() {
        p |= ((*n / alpha).round().clamp(0., 255.) as u32) << (16 - c * 8);
    }
    p
}
fn translated(src: &Pixels, w: usize, h: usize, dx: i32, dy: i32) -> Pixels {
    let contained = dx <= 0
        && dy <= 0
        && w as i32 <= src.width as i32 + dx
        && h as i32 <= src.height as i32 + dy;
    if contained && src.uniform() {
        return Pixels::new(w, h, src.default);
    }
    let mut out = Pixels::new(w, h, if contained { src.default } else { 0 });
    for y in 0..h {
        let sy = y as i32 - dy;
        if sy < 0 || sy >= src.height as i32 {
            continue;
        }
        for x in 0..w {
            let sx = x as i32 - dx;
            if sx >= 0 && sx < src.width as i32 {
                out.set(x, y, src.get(sx as usize, sy as usize));
            }
        }
    }
    out
}
impl Document {
    pub fn resize_image(&mut self, w: usize, h: usize, method: &str) -> Result<(), String> {
        limit(w, h, self.state.layers.len())?;
        if !["nearest", "bilinear"].contains(&method) {
            return Err("Método de interpolación inválido".into());
        }
        if (w, h) == (self.width, self.height) {
            return Ok(());
        }
        let mut next = self.state.clone();
        let sx = self.width as f64 / w as f64;
        let sy = self.height as f64 / h as f64;
        for layer in &mut next.layers {
            let src = &layer.pixels;
            let mut out = Pixels::new(
                w,
                h,
                if method == "bilinear" && src.default >> 24 == 0 {
                    0
                } else {
                    src.default
                },
            );
            if !src.uniform() {
                for y in 0..h {
                    for x in 0..w {
                        let xx = (x as f64 + 0.5) * sx;
                        let yy = (y as f64 + 0.5) * sy;
                        out.set(
                            x,
                            y,
                            if method == "nearest" {
                                src.get(
                                    (xx as usize).min(src.width - 1),
                                    (yy as usize).min(src.height - 1),
                                )
                            } else {
                                bilinear(src, xx - 0.5, yy - 0.5)
                            },
                        );
                    }
                }
            }
            layer.pixels = out;
            layer.extras = std::sync::Arc::new(vec![]);
        }
        next.selection = self.state.selection.as_ref().map(|s| {
            let mut out = Selection::empty(w, h);
            for y in 0..h {
                for x in 0..w {
                    if s.get(
                        (((x as f64 + 0.5) * sx) as usize).min(s.width - 1),
                        (((y as f64 + 0.5) * sy) as usize).min(s.height - 1),
                    ) {
                        out.set(x, y, true);
                    }
                }
            }
            out
        });
        next.width = w;
        next.height = h;
        next.curve = None;
        self.begin();
        self.restore_state(next);
        self.mark_all();
        self.end();
        Ok(())
    }
    pub fn resize_canvas(&mut self, w: usize, h: usize, anchor: usize) -> Result<(), String> {
        limit(w, h, self.state.layers.len())?;
        if anchor > 8 {
            return Err("Anclaje inválido".into());
        }
        if (w, h) == (self.width, self.height) {
            return Ok(());
        }
        let dx = (w as i32 - self.width as i32) * (anchor % 3) as i32 / 2;
        let dy = (h as i32 - self.height as i32) * (anchor / 3) as i32 / 2;
        self.shift_canvas(w, h, dx, dy)
    }
    fn shift_canvas(&mut self, w: usize, h: usize, dx: i32, dy: i32) -> Result<(), String> {
        let mut next = self.state.clone();
        for l in &mut next.layers {
            l.pixels = translated(&l.pixels, w, h, dx, dy);
            // Retained placement is translated without resampling its original source.
            if l.extras.len() >= 40 && l.extras[..4] == 1u32.to_le_bytes() {
                let data = std::sync::Arc::make_mut(&mut l.extras);
                for (i, delta) in [(4, dx), (5, dy)] {
                    let at = 4 + i * 4;
                    let value =
                        f32::from_le_bytes(data[at..at + 4].try_into().unwrap()) + delta as f32;
                    data[at..at + 4].copy_from_slice(&value.to_le_bytes());
                }
            }
        }
        next.selection = self.state.selection.as_ref().map(|s| {
            let mut out = Selection::empty(w, h);
            for y in 0..h {
                for x in 0..w {
                    let (sx, sy) = (x as i32 - dx, y as i32 - dy);
                    if sx >= 0 && sy >= 0 && s.get(sx as usize, sy as usize) {
                        out.set(x, y, true);
                    }
                }
            }
            out
        });
        next.width = w;
        next.height = h;
        next.curve = None;
        self.begin();
        self.restore_state(next);
        self.mark_all();
        self.end();
        Ok(())
    }
    pub fn crop_rect(&mut self, left: usize, top: usize, right: usize, bottom: usize) -> Result<(), String> {
        if left >= right || top >= bottom || right > self.width || bottom > self.height {
            return Err("Marca un área de recorte dentro del lienzo".into());
        }
        let (w, h) = (right - left, bottom - top);
        limit(w, h, self.state.layers.len())?;
        if (w, h) == (self.width, self.height) { return Ok(()); }
        self.shift_canvas(w, h, -(left as i32), -(top as i32))
    }
    pub fn crop_selection(&mut self) -> Result<(), String> {
        let [l, t, r, b] = self
            .state
            .selection
            .as_ref()
            .and_then(Selection::bounds)
            .ok_or("Selecciona el área que quieres recortar")?;
        let (w, h) = (r - l, b - t);
        limit(w, h, self.state.layers.len())?;
        if (w, h) == (self.width, self.height) {
            return Ok(());
        }
        self.shift_canvas(w, h, -(l as i32), -(t as i32))
    }
}
