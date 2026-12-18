use crate::pixels::{composite, Pixels};
use crate::selection::{Clipboard, Selection};
use serde_json::{json, Value};
use std::sync::Arc;
#[derive(Clone, Debug)]
pub struct Layer {
    pub name: String,
    pub pixels: Pixels,
    pub visible: bool,
    pub opacity: f32,
    pub mode: u32,
    pub extras: Arc<Vec<u8>>,
}
#[derive(Clone, Debug)]
pub struct State {
    pub width: usize,
    pub height: usize,
    pub layers: Vec<Layer>,
    pub active: usize,
    pub selection: Option<Selection>,
    pub curve: Option<crate::curve::CurveGroup>,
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
    undo: Vec<crate::history::Entry>,
    redo: Vec<crate::history::Entry>,
    history_directory: Option<std::path::PathBuf>,
    history_disk_budget: u64,
    pub history_error: Option<String>,
    pending: Option<State>,
    pub(crate) clipboard: Option<Clipboard>,
    pub(crate) brush: crate::brush::TipSession,
    pub(crate) curve_session: crate::curve::CurveSession,
    pub(crate) stroke_coverage: Option<Pixels>,
    pub(crate) sampled_target: Option<u32>,
    preview: Option<Preview>,
    dirty: Option<(usize, usize, usize, usize)>,
    history_budget: usize,
    pub(crate) print_page: Option<[f64; 3]>,
    pub(crate) encoded_export: Option<(u32, Vec<u8>)>,
    history_estimate: usize,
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
                width: w,
                height: h,
                layers: vec![Layer {
                    name: "Fondo".into(),
                    pixels: Pixels::new(w, h, 0xffffffff),
                    visible: true,
                    opacity: 1.,
                    mode: 0,
                    extras: Arc::new(vec![]),
                }],
                active: 0,
                selection: None,
                curve: None,
            },
            revision: 1,
            history_budget: 128 * 1024 * 1024,
            print_page: None,
            encoded_export: None,
            history_estimate: 0,
            project_version: 2,
            history_directory: None,
            history_disk_budget: 256 * 1024 * 1024,
            history_error: None,
            undo: vec![],
            redo: vec![],
            pending: None,
            clipboard: None,
            brush: crate::brush::TipSession::default(),
            curve_session: crate::curve::CurveSession::default(),
            stroke_coverage: None,
            sampled_target: None,
            preview: None,
            dirty: Some((0, 0, w, h)),
        })
    }
    fn state_bytes(state: &State, seen: &mut std::collections::HashSet<usize>) -> usize {
        let mut bytes = 0;
        for layer in &state.layers {
            bytes += layer.name.capacity() + std::mem::size_of::<Layer>();
            bytes += layer.pixels.account(seen);
            if seen.insert(Arc::as_ptr(&layer.extras) as usize) {
                bytes += layer.extras.capacity();
            }
        }
        if let Some(selection) = &state.selection {
            bytes += selection.account(seen);
        }
        if let Some(curve) = &state.curve {
            bytes += curve
                .lines
                .iter()
                .map(|line| line.nodes.capacity() * std::mem::size_of::<crate::curve::Node>())
                .sum::<usize>();
        }
        bytes
    }
    pub(crate) fn preview_allocation(&self, width: usize, height: usize) -> u64 {
        if self
            .preview
            .as_ref()
            .is_some_and(|p| p.width == width && p.height == height)
        {
            0
        } else {
            (width as u64) * (height as u64) * 4
        }
    }
    pub(crate) fn state_resident_bytes(&self) -> u64 {
        Self::state_bytes(&self.state, &mut std::collections::HashSet::new()) as u64
    }
    pub(crate) fn account_memory(&self, seen: &mut std::collections::HashSet<usize>) -> u64 {
        let mut n = Self::state_bytes(&self.state, seen);
        for state in self
            .undo
            .iter()
            .chain(self.redo.iter())
            .filter_map(|e| e.memory())
            .chain(self.pending.iter())
        {
            n += Self::state_bytes(state, seen);
        }
        if let Some(c) = &self.clipboard {
            n += c.pixels.account(seen) + c.mask.account(seen);
        }
        if let Some(p) = &self.stroke_coverage {
            n += p.account(seen);
        }
        n += self.brush.account_memory(seen) + self.curve_session.account_memory();
        if let Some(p) = &self.preview {
            n += p.rgba.capacity();
        }
        if let Some((_, bytes)) = &self.encoded_export {
            n += bytes.capacity();
        }
        n as u64
    }
    pub(crate) fn restore_bytes(&self, op: &str) -> u64 {
        let entry = if op == "undo" {
            self.undo.last()
        } else {
            self.redo.last()
        };
        match entry {
            Some(crate::history::Entry::Disk(a)) => a.raw_bytes,
            _ => 0,
        }
    }
    fn history_bytes(&self) -> usize {
        let mut seen = std::collections::HashSet::new();
        Self::state_bytes(&self.state, &mut seen);
        self.undo
            .iter()
            .chain(self.redo.iter())
            .filter_map(|entry| entry.memory())
            .map(|state| Self::state_bytes(state, &mut seen))
            .sum()
    }
    fn trim_history(&mut self) {
        self.history_estimate = self.history_bytes();
        while self.history_estimate > self.history_budget {
            let candidate = self
                .undo
                .iter()
                .position(|e| e.memory().is_some())
                .map(|i| (false, i))
                .or_else(|| {
                    self.redo
                        .iter()
                        .position(|e| e.memory().is_some())
                        .map(|i| (true, i))
                });
            let Some((redo, index)) = candidate else {
                break;
            };
            let used = self.disk_bytes();
            let stack = if redo { &mut self.redo } else { &mut self.undo };
            if let Some(dir) = &self.history_directory {
                match crate::history::Archive::save(
                    stack[index].memory().unwrap(),
                    dir,
                    self.history_disk_budget.saturating_sub(used),
                ) {
                    Ok(archive) => {
                        self.history_error = None;
                        stack[index] = crate::history::Entry::Disk(archive);
                        self.history_estimate = self.history_bytes();
                        continue;
                    }
                    Err(error) => {
                        self.history_error = Some(error);
                    }
                }
            }
            if self.undo.len() + self.redo.len() <= 1 {
                break;
            }
            // Fall back to the original bounded-RAM policy if storage is unavailable/full.
            if !self.undo.is_empty() {
                self.undo.remove(0);
            } else {
                self.redo.remove(0);
            }
            self.history_estimate = self.history_bytes();
        }
    }
    fn disk_bytes(&self) -> u64 {
        self.undo
            .iter()
            .chain(&self.redo)
            .map(|e| e.disk_bytes())
            .sum()
    }
    pub fn configure_history(
        &mut self,
        dir: std::path::PathBuf,
        budget: u64,
    ) -> Result<(), String> {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let _probe = tempfile::tempfile_in(&dir).map_err(|e| e.to_string())?;
        self.history_directory = Some(dir);
        self.history_disk_budget = budget.clamp(1024 * 1024, 512 * 1024 * 1024);
        self.history_error = None;
        while self.disk_bytes() > self.history_disk_budget {
            if !self.undo.is_empty() {
                self.undo.remove(0);
            } else if !self.redo.is_empty() {
                self.redo.remove(0);
            } else {
                break;
            }
        }
        self.trim_history();
        Ok(())
    }
    pub fn set_history_budget(&mut self, bytes: usize) {
        self.history_budget = bytes.clamp(16 * 1024, 1024 * 1024 * 1024);
        self.trim_history();
    }
    pub fn begin(&mut self) {
        self.state.width = self.width;
        self.state.height = self.height;
        if self.pending.is_none() {
            self.pending = Some(self.state.clone());
            if self.state.curve.is_none() {
                self.curve_session = crate::curve::CurveSession::default();
            }
            self.brush.reset();
            self.stroke_coverage = None;
            self.sampled_target = None;
        }
    }
    pub fn end(&mut self) {
        if let Some(old) = self.pending.take() {
            self.undo.push(crate::history::Entry::Memory(old));
            if self.undo.len() > 128 {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.trim_history();
            self.revision += 1;
        }
    }
    pub fn cancel(&mut self) {
        if let Some(old) = self.pending.take() {
            self.restore_state(old);
            self.mark_all();
            self.revision += 1;
        }
    }
    pub fn undo(&mut self) {
        if let Err(e) = self.try_undo() {
            self.history_error = Some(e);
        }
    }
    pub fn try_undo(&mut self) -> Result<(), String> {
        if self.state.curve.is_some() {
            if let Some(previous) = self.curve_session.undo.pop() {
                self.curve_session.redo.push(self.state.curve.clone());
                self.state.curve = previous;
                self.curve_session.selected = None;
                return Ok(());
            }
        }

        self.end();
        if let Some(entry) = self.undo.last_mut() {
            let s = entry.load()?;
            self.undo.pop();
            self.redo
                .push(crate::history::Entry::Memory(self.state.clone()));
            self.restore_state(s);
            self.trim_history();
            self.mark_all();
            self.revision += 1;
        }
        Ok(())
    }
    pub fn redo(&mut self) {
        if let Err(e) = self.try_redo() {
            self.history_error = Some(e);
        }
    }
    pub fn try_redo(&mut self) -> Result<(), String> {
        if let Some(next) = self.curve_session.redo.pop() {
            self.curve_session.undo.push(self.state.curve.clone());
            self.state.curve = next;
            self.curve_session.selected = None;
            return Ok(());
        }

        if let Some(entry) = self.redo.last_mut() {
            let s = entry.load()?;
            self.redo.pop();
            self.undo
                .push(crate::history::Entry::Memory(self.state.clone()));
            self.restore_state(s);
            self.trim_history();
            self.mark_all();
            self.revision += 1;
        }
        Ok(())
    }
    pub(crate) fn restore_state(&mut self, state: State) {
        self.width = state.width;
        self.height = state.height;
        self.state = state;
        self.preview = None;
        self.encoded_export = None;
        self.stroke_coverage = None;
        self.sampled_target = None;
        self.curve_session = crate::curve::CurveSession::default();
    }
    pub fn info(&self) -> Value {
        json!({"history_disk_bytes":self.disk_bytes(),"history_disk_budget":self.history_disk_budget,"history_error":self.history_error,"history_bytes":self.history_estimate,"history_budget":self.history_budget,"undo_steps":self.undo.len(),"width":self.width,"height":self.height,"active":self.state.active,"revision":self.revision,"undo":!self.undo.is_empty()||!self.curve_session.undo.is_empty(),"redo":!self.redo.is_empty()||!self.curve_session.redo.is_empty(),"curve":self.curve_info(),"selection":self.selection_info(),"clipboard":self.clipboard.is_some(),"object":self.object_info(),"layers":self.state.layers.iter().map(|l|json!({"name":l.name,"visible":l.visible,"opacity":l.opacity,"mode":l.mode})).collect::<Vec<_>>()})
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
    pub(crate) fn mark_region(&mut self, rect: (usize, usize, usize, usize)) {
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
    pub(crate) fn raster(&mut self) -> &mut Pixels {
        let l = &mut self.state.layers[self.state.active];
        l.extras = Arc::new(vec![]);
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
        let selection = self.state.selection.clone();
        let grouped = self.pending.is_some();
        let base = self.pending_layer_pixels();
        let mut stroke_coverage = self
            .stroke_coverage
            .take()
            .unwrap_or_else(|| Pixels::new(self.width, self.height, 0));
        let p = self.raster();
        for y in ((y0.min(y1) - radius - 1.).floor() as i32).max(0)
            ..=((y0.max(y1) + radius + 1.).ceil() as i32).min(h - 1)
        {
            for x in ((x0.min(x1) - radius - 1.).floor() as i32).max(0)
                ..=((x0.max(x1) + radius + 1.).ceil() as i32).min(w - 1)
            {
                if selection
                    .as_ref()
                    .is_some_and(|mask| !mask.get(x as usize, y as usize))
                {
                    continue;
                }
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
                if grouped {
                    let before = f32::from_bits(stroke_coverage.get(x as usize, y as usize));
                    if amount <= before {
                        continue;
                    }
                    stroke_coverage.set(x as usize, y as usize, amount.to_bits());
                }
                let old = if grouped {
                    base.get(x as usize, y as usize)
                } else {
                    p.get(x as usize, y as usize)
                };
                let next = if eraser {
                    ((((old >> 24) as f32 * (1. - amount)).round() as u32) << 24) | (old & 0xffffff)
                } else {
                    composite(color, old, amount, 0)
                };
                p.set(x as usize, y as usize, next);
            }
        }
        self.stroke_coverage = Some(stroke_coverage);
        self.revision += 1;
        Ok(())
    }
    pub fn bucket(&mut self, x: usize, y: usize, color: u32, tolerance: u32) -> Result<(), String> {
        if x >= self.width || y >= self.height {
            return Ok(());
        }
        let region = crate::selection::flood(
            &self.state.layers[self.state.active].pixels,
            x,
            y,
            tolerance,
        );
        let selection = self.state.selection.clone();
        let Some([l, t, r, b]) = region.bounds() else {
            return Ok(());
        };
        let p = self.raster();
        for yy in t..b {
            for xx in l..r {
                if region.get(xx, yy) && selection.as_ref().is_none_or(|mask| mask.get(xx, yy)) {
                    p.set(xx, yy, color);
                }
            }
        }
        self.mark_all();
        Ok(())
    }
    pub(crate) fn pending_snapshot(&self) -> State {
        self.pending.as_ref().unwrap_or(&self.state).clone()
    }
    pub(crate) fn pending_layer_pixels(&self) -> Pixels {
        self.pending.as_ref().map_or_else(
            || self.state.layers[self.state.active].pixels.clone(),
            |s| s.layers[s.active].pixels.clone(),
        )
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
        if op == "reorder" && value.as_u64().is_none_or(|target| target >= count as u64) {
            return Err("Destino de capa inválido".into());
        }
        self.begin();
        match op {
            "reorder" => {
                let target = value.as_u64().unwrap() as usize;
                let layer = self.state.layers.remove(index);
                self.state.layers.insert(target, layer);
                self.state.active = target;
            }
            "add" => {
                self.state.layers.insert(
                    index + 1,
                    Layer {
                        name: format!("Capa {}", count + 1),
                        pixels: Pixels::new(self.width, self.height, 0),
                        visible: true,
                        opacity: 1.,
                        mode: 0,
                        extras: Arc::new(vec![]),
                    },
                );
                self.state.active = index + 1;
            }
            "duplicate" if count < 32 => {
                let mut l = self.state.layers[index].clone();
                l.name.push_str(" copia");
                self.state.layers.insert(index + 1, l);
                self.state.active = index + 1;
            }
            "remove" if count > 1 => {
                self.state.layers.remove(index);
                self.state.active = if self.state.active > index {
                    self.state.active - 1
                } else {
                    self.state.active.min(count - 2)
                };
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
            "merge_down" if index > 0 => {
                let upper = self.state.layers[index].clone();
                let lower = &mut self.state.layers[index - 1];
                let lo = if lower.visible { lower.opacity } else { 0. };
                let up = if upper.visible { upper.opacity } else { 0. };
                for y in 0..self.height {
                    for x in 0..self.width {
                        let bottom = composite(lower.pixels.get(x, y), 0, lo, 0);
                        lower.pixels.set(
                            x,
                            y,
                            composite(upper.pixels.get(x, y), bottom, up, upper.mode),
                        );
                    }
                }
                lower.opacity = 1.;
                lower.visible = true;
                lower.mode = 0;
                lower.extras = Arc::new(vec![]);
                self.state.layers.remove(index);
                self.state.active = index - 1;
            }
            "clear" => {
                self.state.layers[index].pixels.fill(0);
                self.state.layers[index].extras = Arc::new(vec![]);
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
