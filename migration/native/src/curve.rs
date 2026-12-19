//! Geometry ported from engine/tools/line_curve/CurveDraft.java, including its
//! per-node cardinal tension formula. The existing Android implementation is intact.
use crate::document::Document;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tiny_skia::PathBuilder;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub x: f32,
    pub y: f32,
    pub tension: f32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    pub nodes: Vec<Node>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CurveGroup {
    pub lines: Vec<Curve>,
    pub active: usize,
}
#[derive(Default)]
pub struct CurveSession {
    pub selected: Option<usize>,
    drag: Option<i32>,
    backup: Option<CurveGroup>,
    pub undo: Vec<Option<CurveGroup>>,
    pub redo: Vec<Option<CurveGroup>>,
}
impl CurveSession {
    pub(crate) fn account_memory(&self) -> usize {
        self.undo
            .iter()
            .chain(self.redo.iter())
            .chain(std::iter::once(&self.backup))
            .flatten()
            .map(|g| {
                g.lines
                    .iter()
                    .map(|l| l.nodes.capacity() * std::mem::size_of::<Node>())
                    .sum::<usize>()
                    + g.lines.capacity() * std::mem::size_of::<Curve>()
            })
            .sum()
    }
}
impl Curve {
    pub fn new(x: f32, y: f32) -> Self {
        Self {
            nodes: vec![Node { x, y, tension: 0. }, Node { x, y, tension: 0. }],
        }
    }
    pub fn tangent(&self, i: usize) -> [f32; 2] {
        let last = self.nodes.len() - 1;
        let factor = self.nodes[i].tension
            * if i == 0 || i == last {
                1.
            } else {
                i as f32 / last as f32
            };
        let a = &self.nodes[(i + 1).min(last)];
        let b = &self.nodes[i.saturating_sub(1)];
        [factor * (a.x - b.x), factor * (a.y - b.y)]
    }
    pub fn segment(&self, i: usize, t: f32) -> [f32; 2] {
        let u = 1. - t;
        let a = &self.nodes[i];
        let b = &self.nodes[i + 1];
        let ta = self.tangent(i);
        let tb = self.tangent(i + 1);
        [
            u * u * u * a.x
                + 3. * u * u * t * (a.x + ta[0])
                + 3. * u * t * t * (b.x - tb[0])
                + t * t * t * b.x,
            u * u * u * a.y
                + 3. * u * u * t * (a.y + ta[1])
                + 3. * u * t * t * (b.y - tb[1])
                + t * t * t * b.y,
        ]
    }
    pub fn hit(&self, x: f32, y: f32, radius: f32) -> Option<usize> {
        let mut found = None;
        let mut best = radius;
        for (i, n) in self.nodes.iter().enumerate() {
            let d = (n.x - x).hypot(n.y - y);
            if d <= best {
                best = d;
                found = Some(i);
            }
        }
        found
    }
    pub fn insert(&mut self, x: f32, y: f32, radius: f32) -> Option<usize> {
        if self.nodes.len() >= 4096 {
            return None;
        }
        let mut best = radius;
        let mut index = None;
        for i in 0..self.nodes.len() - 1 {
            let mut a = self.segment(i, 0.);
            for step in 1..=40 {
                let b = self.segment(i, step as f32 / 40.);
                let dx = b[0] - a[0];
                let dy = b[1] - a[1];
                let length = dx * dx + dy * dy;
                let f = if length > 0. {
                    ((x - a[0]) * dx + (y - a[1]) * dy) / length
                } else {
                    0.
                }
                .clamp(0., 1.);
                let d = (x - a[0] - f * dx).hypot(y - a[1] - f * dy);
                if d <= best {
                    best = d;
                    index = Some(i + 1);
                }
                a = b;
            }
        }
        if let Some(i) = index {
            self.nodes.insert(
                i,
                Node {
                    x,
                    y,
                    tension: 1. / 3.,
                },
            );
        }
        index
    }
}
impl Document {
    fn record_curve(&mut self, before: Option<CurveGroup>) {
        if self.state.curve != before {
            self.curve_session.undo.push(before);
            if self.curve_session.undo.len() > 128 {
                self.curve_session.undo.remove(0);
            }
            while self.curve_session.undo.len() > 1
                && self
                    .curve_session
                    .undo
                    .iter()
                    .flatten()
                    .map(|g| {
                        g.lines
                            .iter()
                            .map(|l| l.nodes.len() * std::mem::size_of::<Node>())
                            .sum::<usize>()
                    })
                    .sum::<usize>()
                    > 32 * 1024 * 1024
            {
                self.curve_session.undo.remove(0);
            }
            self.curve_session.redo.clear();
        }
    }
    pub fn curve_info(&self) -> Value {
        json!({"group":self.state.curve,"selected":self.curve_session.selected})
    }
    #[allow(clippy::too_many_arguments)]
    pub fn curve_action(
        &mut self,
        action: &str,
        x: f32,
        y: f32,
        radius: f32,
        value: f32,
        color: u32,
        size: f32,
        opacity: f32,
    ) -> Result<(), String> {
        if ![x, y, radius, value, size, opacity]
            .iter()
            .all(|v| v.is_finite())
            || radius <= 0.
            || radius > 10000.
        {
            return Err("Punto de curva inválido".into());
        }
        if action == "confirm" {
            let Some(group) = self.state.curve.clone() else {
                return Ok(());
            };
            let mut path = PathBuilder::new();
            for curve in &group.lines {
                let first = &curve.nodes[0];
                path.move_to(first.x, first.y);
                for i in 0..curve.nodes.len() - 1 {
                    let a = &curve.nodes[i];
                    let b = &curve.nodes[i + 1];
                    let ta = curve.tangent(i);
                    let tb = curve.tangent(i + 1);
                    path.cubic_to(a.x + ta[0], a.y + ta[1], b.x - tb[0], b.y - tb[1], b.x, b.y);
                }
            }
            if let Some(path) = path.finish() {
                self.begin();
                if let Err(e) = self.paint_vector(&path, color, opacity, Some(size)) {
                    self.cancel();
                    return Err(e);
                }
                self.state.curve = None;
                self.end();
                self.curve_session = CurveSession::default();
            }
            return Ok(());
        }
        if action == "abort" {
            self.state.curve = self.curve_session.backup.take();
            self.curve_session.drag = None;
            self.curve_session.selected = None;
            return Ok(());
        }
        if action == "cancel" {
            self.state.curve = None;
            self.curve_session = CurveSession::default();
            return Ok(());
        }
        let before = self.state.curve.clone();
        match action {
            "down" => {
                self.curve_session.backup = before.clone();
                let mut group = before.clone().unwrap_or(CurveGroup {
                    lines: vec![],
                    active: 0,
                });
                let mut handle = None;
                for offset in 0..group.lines.len() {
                    let index = if offset == 0 {
                        group.active
                    } else {
                        (group.active + offset) % group.lines.len()
                    };
                    let curve = &mut group.lines[index];
                    if let Some(point) = curve.hit(x, y, radius) {
                        group.active = index;
                        handle = Some(point);
                        break;
                    }
                    if let Some(point) = curve.insert(x, y, radius * 0.67) {
                        group.active = index;
                        handle = Some(point);
                        break;
                    }
                }
                if let Some(point) = handle {
                    self.curve_session.drag = Some(point as i32);
                    self.curve_session.selected = Some(point);
                } else {
                    if group.lines.len() >= 128 {
                        return Err("Confirma las líneas pendientes antes de añadir más".into());
                    }
                    group.lines.push(Curve::new(x, y));
                    group.active = group.lines.len() - 1;
                    self.curve_session.drag = Some(-2);
                    self.curve_session.selected = Some(1);
                }
                self.state.curve = Some(group);
            }
            "move" | "up" => {
                if let (Some(group), Some(handle)) =
                    (&mut self.state.curve, self.curve_session.drag)
                {
                    let index = if handle == -2 { 1 } else { handle as usize };
                    let node = &mut group.lines[group.active].nodes[index];
                    node.x = x;
                    node.y = y;
                }
                if action == "up" {
                    let backup = self.curve_session.backup.take();
                    self.record_curve(backup);
                    self.curve_session.drag = None;
                }
            }
            "corner" | "smooth" | "tension" | "remove" => {
                let group = self
                    .state
                    .curve
                    .as_mut()
                    .ok_or("Primero dibuja una línea")?;
                let i = self.curve_session.selected.ok_or("Selecciona un punto")?;
                let curve = &mut group.lines[group.active];
                if i >= curve.nodes.len() {
                    return Err("Punto inválido".into());
                }
                if action == "remove" {
                    if i == 0 || i + 1 == curve.nodes.len() {
                        return Err("No se pueden eliminar los extremos".into());
                    }
                    curve.nodes.remove(i);
                    self.curve_session.selected = Some(i.min(curve.nodes.len() - 1));
                } else {
                    if !(0.0..=1.).contains(&value) {
                        return Err("Tensión fuera de rango".into());
                    }
                    curve.nodes[i].tension = if action == "corner" {
                        0.
                    } else if action == "smooth" {
                        1. / 3.
                    } else {
                        value
                    };
                }
                self.record_curve(before);
            }
            _ => return Err("Operación de curva inválida".into()),
        }
        Ok(())
    }
}
