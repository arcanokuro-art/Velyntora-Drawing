use crate::{
    document::Document,
    pixels::{composite, Pixels},
    selection::{flood, Clipboard, Selection},
};
use serde_json::{json, Value};
impl Document {
    pub fn select_region(
        &mut self,
        kind: &str,
        points: &[[f32; 2]],
        mode: &str,
        tolerance: u32,
    ) -> Result<(), String> {
        let mut selection = match kind {
            "all" => Selection::all(self.width, self.height),
            "invert" => self.state.selection.as_ref().map_or_else(
                || Selection::all(self.width, self.height),
                Selection::invert,
            ),
            "wand" => {
                if points.is_empty() {
                    return Err("Falta el punto de selección".into());
                }
                let mut merged = Pixels::new(self.width, self.height, 0);
                for y in 0..self.height {
                    for x in 0..self.width {
                        merged.set(x, y, self.pixel(x, y));
                    }
                }
                flood(
                    &merged,
                    points[0][0].max(0.) as usize,
                    points[0][1].max(0.) as usize,
                    tolerance,
                )
            }
            "none" => {
                self.begin();
                self.state.selection = None;
                self.end();
                return Ok(());
            }
            _ => Selection::shape(self.width, self.height, kind, points)?,
        };
        if mode != "replace" {
            if let Some(old) = &self.state.selection {
                let mut combined = old.clone();
                combined.combine(&selection, mode);
                selection = combined;
            }
        }
        self.begin();
        self.state.selection = Some(selection);
        self.end();
        Ok(())
    }
    pub fn selection_info(&self) -> Value {
        self.state
            .selection
            .as_ref()
            .map_or(Value::Null, |s| json!({"id":s.id,"bounds":s.bounds()}))
    }
    pub fn selection_outline(&self) -> Value {
        json!(self
            .state
            .selection
            .as_ref()
            .map(|s| s.outline())
            .unwrap_or_default())
    }
    pub fn delete_selected(&mut self) {
        self.begin();
        let mask = self.state.selection.clone();
        let width = self.width;
        let height = self.height;
        let p = self.raster();
        if let Some(mask) = mask {
            if let Some([l, t, r, b]) = mask.bounds() {
                for y in t..b {
                    for x in l..r {
                        if mask.get(x, y) {
                            p.set(x, y, 0);
                        }
                    }
                }
            }
        } else {
            p.fill(0);
        }
        let _ = (width, height);
        self.mark_all();
        self.end();
    }
    pub fn copy_selection(&mut self) -> Result<(), String> {
        let full = Selection::all(self.width, self.height);
        let mask = self.state.selection.as_ref().unwrap_or(&full);
        let Some([l, t, r, b]) = mask.bounds() else {
            return Err("No hay píxeles seleccionados".into());
        };
        let mut copy = Clipboard {
            pixels: Pixels::new(r - l, b - t, 0),
            mask: Selection::empty(r - l, b - t),
        };
        for y in t..b {
            for x in l..r {
                if mask.get(x, y) {
                    copy.mask.set(x - l, y - t, true);
                    copy.pixels.set(
                        x - l,
                        y - t,
                        self.state.layers[self.state.active].pixels.get(x, y),
                    );
                }
            }
        }
        self.clipboard = Some(copy);
        Ok(())
    }
    pub fn paste_clipboard(&mut self, left: i32, top: i32) -> Result<(), String> {
        let copy = self
            .clipboard
            .clone()
            .ok_or("Primero copia una selección")?;
        self.begin();
        let w = self.width;
        let h = self.height;
        let mut selection = Selection::empty(w, h);
        let p = self.raster();
        for y in 0..copy.pixels.height {
            for x in 0..copy.pixels.width {
                let dx = x as i32 + left;
                let dy = y as i32 + top;
                if dx >= 0
                    && dy >= 0
                    && (dx as usize) < w
                    && (dy as usize) < h
                    && copy.mask.get(x, y)
                {
                    let dx = dx as usize;
                    let dy = dy as usize;
                    p.set(
                        dx,
                        dy,
                        composite(copy.pixels.get(x, y), p.get(dx, dy), 1., 0),
                    );
                    selection.set(dx, dy, true);
                }
            }
        }
        self.state.selection = Some(selection);
        self.mark_all();
        self.end();
        Ok(())
    }
    pub fn move_selected(&mut self, dx: i32, dy: i32, pixels: bool) -> Result<(), String> {
        self.begin();
        if let Err(e) = self.move_impl(dx, dy, pixels) {
            self.cancel();
            return Err(e);
        }
        self.end();
        Ok(())
    }
    pub fn preview_move(&mut self, dx: i32, dy: i32, pixels: bool) -> Result<(), String> {
        self.begin();
        self.state = self.pending_snapshot();
        self.move_impl(dx, dy, pixels)?;
        self.revision += 1;
        Ok(())
    }
    fn move_impl(&mut self, dx: i32, dy: i32, pixels: bool) -> Result<(), String> {
        if dx.unsigned_abs() > 12000 || dy.unsigned_abs() > 12000 {
            return Err("Desplazamiento demasiado grande".into());
        }
        let mask = self
            .state
            .selection
            .clone()
            .unwrap_or_else(|| Selection::all(self.width, self.height));
        let Some([l, t, r, b]) = mask.bounds() else {
            return Ok(());
        };
        if pixels {
            let source = self.state.layers[self.state.active].pixels.clone();
            let w = self.width;
            let h = self.height;
            let p = self.raster();
            for y in t..b {
                for x in l..r {
                    if mask.get(x, y) {
                        p.set(x, y, 0);
                    }
                }
            }
            for y in t..b {
                for x in l..r {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if mask.get(x, y)
                        && nx >= 0
                        && ny >= 0
                        && (nx as usize) < w
                        && (ny as usize) < h
                    {
                        let nx = nx as usize;
                        let ny = ny as usize;
                        p.set(nx, ny, composite(source.get(x, y), p.get(nx, ny), 1., 0));
                    }
                }
            }
            self.mark_all();
        }
        self.state.selection = Some(mask.translated(dx, dy));
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    pub fn sampled_stroke(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        size: f32,
        color: u32,
        opacity: f32,
        clone: bool,
        dx: i32,
        dy: i32,
        tolerance: u32,
    ) -> Result<(), String> {
        if ![x0, y0, x1, y1, size, opacity]
            .iter()
            .all(|n| n.is_finite())
            || size <= 0.
            || size > 300.
            || dx.unsigned_abs() > 12000
            || dy.unsigned_abs() > 12000
        {
            return Err("Trazo inválido".into());
        }
        let source = self.pending_layer_pixels();
        let mask = self.state.selection.clone();
        let w = self.width;
        let h = self.height;
        let first = source.get(x0.max(0.) as usize, y0.max(0.) as usize);
        let target = *self.sampled_target.get_or_insert(first);
        let mut stroke_coverage = self
            .stroke_coverage
            .take()
            .unwrap_or_else(|| Pixels::new(w, h, 0));
        let radius = size / 2.;
        let vx = x1 - x0;
        let vy = y1 - y0;
        let length = vx * vx + vy * vy;
        let p = self.raster();
        for y in ((y0.min(y1) - radius - 1.).floor().max(0.) as usize).min(h)
            ..((y0.max(y1) + radius + 1.).ceil().max(0.) as usize).min(h)
        {
            for x in ((x0.min(x1) - radius - 1.).floor().max(0.) as usize).min(w)
                ..((x0.max(x1) + radius + 1.).ceil().max(0.) as usize).min(w)
            {
                if mask.as_ref().is_some_and(|m| !m.get(x, y)) {
                    continue;
                }
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let t = if length > 0. {
                    ((px - x0) * vx + (py - y0) * vy) / length
                } else {
                    0.
                }
                .clamp(0., 1.);
                let distance = ((px - x0 - t * vx).powi(2) + (py - y0 - t * vy).powi(2)).sqrt();
                let coverage = (radius + 0.5 - distance).clamp(0., 1.) * opacity.clamp(0., 1.);
                if coverage <= 0. {
                    continue;
                }
                let previous = f32::from_bits(stroke_coverage.get(x, y));
                if coverage <= previous {
                    continue;
                }
                stroke_coverage.set(x, y, coverage.to_bits());
                let old = source.get(x, y);
                if !clone && (old >> 24) == 0 {
                    continue;
                }
                let paint = if clone {
                    let sx = x as i32 + dx;
                    let sy = y as i32 + dy;
                    if sx < 0 || sy < 0 || (sx as usize) >= w || (sy as usize) >= h {
                        continue;
                    }
                    source.get(sx as usize, sy as usize)
                } else {
                    if ![0, 8, 16].iter().all(|shift| {
                        (((source.get(x, y) >> shift) & 255) as i32
                            - ((target >> shift) & 255) as i32)
                            .unsigned_abs()
                            <= tolerance
                    }) {
                        continue;
                    }
                    (old & 0xff000000) | (color & 0xffffff)
                };
                if clone {
                    p.set(x, y, composite(paint, old, coverage, 0));
                } else {
                    let weight = coverage * (color >> 24) as f32 / 255.;
                    let mut result = old & 0xff000000;
                    for shift in [0, 8, 16] {
                        let c = (((paint >> shift) & 255) as f32 * weight
                            + ((old >> shift) & 255) as f32 * (1. - weight))
                            .round() as u32;
                        result |= c << shift;
                    }
                    p.set(x, y, result);
                }
            }
        }
        self.stroke_coverage = Some(stroke_coverage);
        self.mark_all();
        self.revision += 1;
        Ok(())
    }
    pub fn transform_active(&mut self, kind: &str) -> Result<(), String> {
        if !["flip_h", "flip_v", "rotate_cw", "rotate_ccw"].contains(&kind) {
            return Err("Transformación inválida".into());
        }
        let mask = self
            .state
            .selection
            .clone()
            .unwrap_or_else(|| Selection::all(self.width, self.height));
        let Some([l, t, r, b]) = mask.bounds() else {
            return Ok(());
        };
        let source = self.state.layers[self.state.active].pixels.clone();
        self.begin();
        let w = self.width;
        let h = self.height;
        let p = self.raster();
        for y in t..b {
            for x in l..r {
                if mask.get(x, y) {
                    p.set(x, y, 0);
                }
            }
        }
        let cx = (l + r) as f32 / 2.;
        let cy = (t + b) as f32 / 2.;
        let mut new_mask = Selection::empty(w, h);
        for y in t..b {
            for x in l..r {
                if !mask.get(x, y) {
                    continue;
                }
                let (xx, yy) = match kind {
                    "flip_h" => (r - 1 - (x - l), y),
                    "flip_v" => (x, b - 1 - (y - t)),
                    _ => {
                        let dx = x as f32 + 0.5 - cx;
                        let dy = y as f32 + 0.5 - cy;
                        let (nx, ny) = if kind == "rotate_cw" {
                            (cx - dy, cy + dx)
                        } else {
                            (cx + dy, cy - dx)
                        };
                        if nx < 0. || ny < 0. {
                            continue;
                        }
                        (nx.floor() as usize, ny.floor() as usize)
                    }
                };
                if xx < w && yy < h {
                    p.set(xx, yy, source.get(x, y));
                    new_mask.set(xx, yy, true);
                }
            }
        }
        self.state.selection = Some(new_mask);
        self.mark_all();
        self.end();
        Ok(())
    }
}
