use crate::pixels::{composite, Pixels};
use serde_json::{json, Value};
#[derive(Clone, Debug)]
pub struct Layer {
    pub name: String,
    pub pixels: Pixels,
    pub visible: bool,
    pub opacity: f32,
    pub mode: u32,
    pub extras: Vec<u8>,
}
#[derive(Clone, Debug)]
pub struct State {
    pub layers: Vec<Layer>,
    pub active: usize,
}
struct Preview {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}
pub struct Document {
    pub width: usize,
    pub height: usize,
    pub state: State,
    pub revision: u64,
    pub project_version: u8,
    undo: Vec<State>,
    redo: Vec<State>,
    pending: Option<State>,
    preview: Option<Preview>,
    dirty: Option<(usize, usize, usize, usize)>,
}
impl Document {
    pub fn new(w: usize, h: usize) -> Result<Self, String> {
        if w == 0 || h == 0 || w > 6000 || h > 6000 {
            return Err("El lienzo debe medir entre 1 y 6000 píxeles por lado".into());
        }
        Ok(Self {
            width: w,
            height: h,
            state: State {
                layers: vec![Layer {
                    name: "Fondo".into(),
                    pixels: Pixels::new(w, h, 0xffffffff),
                    visible: true,
                    opacity: 1.,
                    mode: 0,
                    extras: vec![],
                }],
                active: 0,
            },
            revision: 1,
            project_version: 2,
            undo: vec![],
            redo: vec![],
            pending: None,
            preview: None,
            dirty: Some((0, 0, w, h)),
        })
    }
    pub fn begin(&mut self) {
        if self.pending.is_none() {
            self.pending = Some(self.state.clone());
        }
    }
    pub fn end(&mut self) {
        if let Some(old) = self.pending.take() {
            self.undo.push(old);
            if self.undo.len() > 128 {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.revision += 1;
        }
    }
    pub fn cancel(&mut self) {
        if let Some(old) = self.pending.take() {
            self.state = old;
            self.mark_all();
            self.revision += 1;
        }
    }
    pub fn undo(&mut self) {
        self.end();
        if let Some(s) = self.undo.pop() {
            self.redo.push(self.state.clone());
            self.state = s;
            self.mark_all();
            self.revision += 1;
        }
    }
    pub fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(self.state.clone());
            self.state = s;
            self.mark_all();
            self.revision += 1;
        }
    }
    pub fn info(&self) -> Value {
        json!({"width":self.width,"height":self.height,"active":self.state.active,"revision":self.revision,"undo":!self.undo.is_empty(),"redo":!self.redo.is_empty(),"layers":self.state.layers.iter().map(|l|json!({"name":l.name,"visible":l.visible,"opacity":l.opacity,"mode":l.mode})).collect::<Vec<_>>()})
    }
    pub fn pixel(&self, x: usize, y: usize) -> u32 {
        self.state
            .layers
            .iter()
            .filter(|l| l.visible)
            .fold(0, |dst, l| {
                composite(l.pixels.get(x, y), dst, l.opacity, l.mode)
            })
    }
    pub fn mark_all(&mut self) {
        self.dirty = Some((0, 0, self.width, self.height));
    }
    fn mark_region(&mut self, rect: (usize, usize, usize, usize)) {
        self.dirty = Some(match self.dirty {
            Some(old) => (
                old.0.min(rect.0),
                old.1.min(rect.1),
                old.2.max(rect.2),
                old.3.max(rect.3),
            ),
            None => rect,
        });
    }
    pub fn rgba(&self, out: &mut [u8]) {
        let layers: Vec<_> = self
            .state
            .layers
            .iter()
            .filter(|l| l.visible && !l.pixels.transparent())
            .collect();
        for (i, p) in out.chunks_exact_mut(4).enumerate() {
            let x = i % self.width;
            let y = i / self.width;
            let c = layers.iter().fold(0, |dst, l| {
                composite(l.pixels.get(x, y), dst, l.opacity, l.mode)
            });
            p.copy_from_slice(&crate::pixels::premultiplied_rgba(c));
        }
    }
    /// Cache only the bounded preview, updating the document region touched by edits.
    pub fn preview_rgba(&mut self, out: &mut [u8], width: usize, height: usize) {
        let mut cache = self
            .preview
            .take()
            .filter(|p| p.width == width && p.height == height);
        if cache.is_none() {
            cache = Some(Preview {
                width,
                height,
                rgba: vec![0; width * height * 4],
            });
            self.mark_all();
        }
        let mut cache = cache.unwrap();
        if let Some((left, top, right, bottom)) = self.dirty.take() {
            let x0 = (left * width / self.width).min(width);
            let y0 = (top * height / self.height).min(height);
            let x1 = (right * width).div_ceil(self.width).min(width);
            let y1 = (bottom * height).div_ceil(self.height).min(height);
            let layers: Vec<_> = self
                .state
                .layers
                .iter()
                .filter(|l| l.visible && !l.pixels.transparent())
                .collect();
            for y in y0..y1 {
                for x in x0..x1 {
                    let dx = x * self.width / width;
                    let dy = y * self.height / height;
                    let c = layers.iter().fold(0, |dst, l| {
                        composite(l.pixels.get(dx, dy), dst, l.opacity, l.mode)
                    });
                    let i = (y * width + x) * 4;
                    cache.rgba[i..i + 4].copy_from_slice(&crate::pixels::premultiplied_rgba(c));
                }
            }
        }
        out.copy_from_slice(&cache.rgba);
        self.preview = Some(cache);
    }
    fn raster(&mut self) -> &mut Pixels {
        let l = &mut self.state.layers[self.state.active];
        l.extras.clear();
        &mut l.pixels
    }
    #[allow(clippy::too_many_arguments)]
    pub fn stroke(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        size: f32,
        color: u32,
        opacity: f32,
        eraser: bool,
        hard: bool,
    ) -> Result<(), String> {
        if ![x0, y0, x1, y1, size, opacity]
            .iter()
            .all(|v| v.is_finite())
            || size <= 0.
            || size > 300.
        {
            return Err("Trazo inválido".into());
        }
        let dx = x1 - x0;
        let dy = y1 - y0;
        let d2 = dx * dx + dy * dy;
        let radius = size / 2.;
        let w = self.width as i32;
        let h = self.height as i32;
        self.mark_region((
            (x0.min(x1) - radius - 1.).floor().clamp(0., w as f32) as usize,
            (y0.min(y1) - radius - 1.).floor().clamp(0., h as f32) as usize,
            (x0.max(x1) + radius + 2.).ceil().clamp(0., w as f32) as usize,
            (y0.max(y1) + radius + 2.).ceil().clamp(0., h as f32) as usize,
        ));
        let p = self.raster();
        for y in ((y0.min(y1) - radius - 1.).floor() as i32).max(0)
            ..=((y0.max(y1) + radius + 1.).ceil() as i32).min(h - 1)
        {
            for x in ((x0.min(x1) - radius - 1.).floor() as i32).max(0)
                ..=((x0.max(x1) + radius + 1.).ceil() as i32).min(w - 1)
            {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let t = if d2 > 0. {
                    ((px - x0) * dx + (py - y0) * dy) / d2
                } else {
                    0.
                }
                .clamp(0., 1.);
                let distance = ((px - x0 - t * dx).powi(2) + (py - y0 - t * dy).powi(2)).sqrt();
                let coverage = if hard {
                    if distance <= radius {
                        1.
                    } else {
                        0.
                    }
                } else {
                    (radius + 0.5 - distance).clamp(0., 1.)
                };
                let amount = coverage * opacity.clamp(0., 1.);
                if amount <= 0. {
                    continue;
                }
                let old = p.get(x as usize, y as usize);
                let next = if eraser {
                    ((((old >> 24) as f32 * (1. - amount)).round() as u32) << 24) | (old & 0xffffff)
                } else {
                    composite(color, old, amount, 0)
                };
                p.set(x as usize, y as usize, next);
            }
        }
        self.revision += 1;
        Ok(())
    }
    pub fn bucket(&mut self, x: usize, y: usize, color: u32, tolerance: u32) -> Result<(), String> {
        if x >= self.width || y >= self.height {
            return Ok(());
        }
        let w = self.width;
        let h = self.height;
        self.mark_all();
        let p = self.raster();
        let target = p.get(x, y);
        if target == color {
            return Ok(());
        }
        let matches = |c: u32| {
            [0, 8, 16, 24].iter().all(|s| {
                (((c >> s) & 255) as i32 - ((target >> s) & 255) as i32).unsigned_abs() <= tolerance
            })
        };
        let mut seen = vec![false; w * h];
        let mut stack = vec![(x, y)];
        while let Some((sx, sy)) = stack.pop() {
            if seen[sy * w + sx] || !matches(p.get(sx, sy)) {
                continue;
            }
            let mut left = sx;
            while left > 0 && !seen[sy * w + left - 1] && matches(p.get(left - 1, sy)) {
                left -= 1;
            }
            let mut right = sx;
            while right + 1 < w && !seen[sy * w + right + 1] && matches(p.get(right + 1, sy)) {
                right += 1;
            }
            for xx in left..=right {
                seen[sy * w + xx] = true;
                p.set(xx, sy, color);
            }
            for yy in [
                sy.checked_sub(1),
                if sy + 1 < h { Some(sy + 1) } else { None },
            ]
            .into_iter()
            .flatten()
            {
                let mut run = false;
                for xx in left..=right {
                    let eligible = !seen[yy * w + xx] && matches(p.get(xx, yy));
                    if eligible && !run {
                        stack.push((xx, yy));
                    }
                    run = eligible;
                }
            }
        }
        Ok(())
    }
    pub fn layer_command(&mut self, op: &str, index: usize, value: &Value) -> Result<(), String> {
        let count = self.state.layers.len();
        if index >= count {
            return Err("Capa inválida".into());
        }
        if op == "select" {
            self.state.active = index;
            return Ok(());
        }
        if op == "add" && count >= 32 {
            return Err("Máximo de 32 capas".into());
        }
        let mode = value.as_u64().unwrap_or(0) as u32;
        if op == "mode" && mode > 15 {
            return Err("Modo de mezcla inválido".into());
        }
        self.begin();
        match op {
            "add" => {
                self.state.layers.push(Layer {
                    name: format!("Capa {}", count + 1),
                    pixels: Pixels::new(self.width, self.height, 0),
                    visible: true,
                    opacity: 1.,
                    mode: 0,
                    extras: vec![],
                });
                self.state.active = count;
            }
            "duplicate" if count < 32 => {
                let mut l = self.state.layers[index].clone();
                l.name.push_str(" copia");
                self.state.layers.insert(index + 1, l);
                self.state.active = index + 1;
            }
            "remove" if count > 1 => {
                self.state.layers.remove(index);
                self.state.active = self.state.active.min(count - 2);
            }
            "visible" => self.state.layers[index].visible = value.as_bool().unwrap_or(true),
            "opacity" => {
                self.state.layers[index].opacity = value.as_f64().unwrap_or(1.).clamp(0., 1.) as f32
            }
            "mode" => self.state.layers[index].mode = mode,
            "rename" => {
                self.state.layers[index].name =
                    value.as_str().unwrap_or("Capa").chars().take(256).collect()
            }
            "clear" => {
                self.state.layers[index].pixels.fill(0);
                self.state.layers[index].extras.clear();
            }
            "up" if index + 1 < count => {
                self.state.layers.swap(index, index + 1);
                self.state.active = index + 1;
            }
            "down" if index > 0 => {
                self.state.layers.swap(index, index - 1);
                self.state.active = index - 1;
            }
            _ => {
                self.cancel();
                return Err("Operación de capa no disponible".into());
            }
        }
        self.mark_all();
        self.end();
        Ok(())
    }
}
