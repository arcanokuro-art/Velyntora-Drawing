//! Rust port of Velyntora's existing TipBrushEngine; uses the original 128² tips,
//! textures, pressure curves and parameter IDs, without substituting brush names.
use crate::{
    pixels::{composite, Pixels},
    selection::Selection,
};
use serde::Deserialize;
use std::sync::OnceLock;
pub struct Asset {
    pub json: &'static str,
    pub tip: &'static [u8],
    pub texture: &'static [u8],
}
include!("brush_assets.rs");
#[derive(Clone, Deserialize)]
pub struct Preset {
    pub id: u32,
    pub name: String,
    pub category: String,
    pub folder: String,
    pub params: [f32; 13],
    pub curves: [Vec<[f32; 2]>; 3],
    #[serde(skip)]
    pub tips: &'static [u8],
    #[serde(skip)]
    pub texture: &'static [u8],
}
pub fn catalogue() -> &'static [Preset] {
    static DATA: OnceLock<Vec<Preset>> = OnceLock::new();
    DATA.get_or_init(|| {
        ASSETS
            .iter()
            .map(|a| {
                let mut p: Preset =
                    serde_json::from_str(a.json).expect("validated embedded brush preset");
                p.tips = a.tip;
                p.texture = a.texture;
                p
            })
            .collect()
    })
}
#[derive(Default)]
pub struct TipSession {
    pub id: u32,
    remaining: f32,
    started: bool,
    carry: Option<u32>,
    dab_index: usize,
    coverage: Option<Pixels>,
}
impl TipSession {
    pub(crate) fn account_memory(&self, seen: &mut std::collections::HashSet<usize>) -> usize {
        self.coverage.as_ref().map_or(0, |p| p.account(seen))
    }

    pub fn reset(&mut self) {
        self.remaining = 0.;
        self.started = false;
        self.carry = None;
        self.dab_index = 0;
        self.coverage = None;
    }
    pub fn configure(&mut self, id: u32) -> Result<(), String> {
        if id != 0 && !catalogue().iter().any(|p| p.id == id) {
            return Err("Pincel desconocido".into());
        }
        self.id = id;
        self.reset();
        Ok(())
    }
    fn curve(p: &Preset, index: usize, pressure: f32) -> f32 {
        let points = &p.curves[index];
        if points.len() < 2 {
            return pressure;
        }
        if pressure <= points[0][0] {
            return points[0][1];
        }
        for i in 1..points.len() {
            if pressure <= points[i][0] {
                let dx = points[i][0] - points[i - 1][0];
                return if dx > 0. {
                    points[i - 1][1]
                        + (points[i][1] - points[i - 1][1]) * (pressure - points[i - 1][0]) / dx
                } else {
                    points[i][1]
                };
            }
        }
        points.last().unwrap()[1]
    }
    #[allow(clippy::too_many_arguments)]
    pub fn stroke(
        &mut self,
        pixels: &mut Pixels,
        base: &Pixels,
        mask: Option<&Selection>,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        size: f32,
        color: u32,
        opacity: f32,
        pressure: f32,
    ) -> Result<(), String> {
        let preset = catalogue()
            .iter()
            .find(|p| p.id == self.id)
            .ok_or("Pincel no configurado")?;
        if ![x0, y0, x1, y1, size, opacity, pressure]
            .iter()
            .all(|v| v.is_finite())
            || size <= 0.
            || size > 300.
        {
            return Err("Trazo inválido".into());
        }
        let pressure = pressure.clamp(0., 1.);
        let mut radius = (size / 2.).clamp(0.5, 150.);
        let p = &preset.params;
        if p[4] > 0. {
            radius *= Self::curve(preset, 0, pressure).max(0.02);
        }
        let opacity = (opacity
            * p[2]
            * if p[5] > 0. {
                Self::curve(preset, 1, pressure)
            } else {
                1.
            })
        .clamp(0., 1.);
        if opacity <= 0. {
            return Ok(());
        }
        if self.coverage.is_none() {
            self.coverage = Some(Pixels::new(pixels.width, pixels.height, 0));
        }
        let step = (radius * 2. * p[0].clamp(0.02, 2.)).max(0.5);
        let dx = x1 - x0;
        let dy = y1 - y0;
        let length = dx.hypot(dy);
        if !self.started {
            self.started = true;
            self.dab(
                preset, pixels, base, mask, x0, y0, radius, color, opacity, pressure,
            );
            self.remaining = step;
        }
        if length == 0. {
            if p[11] > 0. {
                self.dab(
                    preset, pixels, base, mask, x1, y1, radius, color, opacity, pressure,
                );
            }
            return Ok(());
        }
        let mut distance = self.remaining;
        let mut count = 0;
        while distance <= length && count < 24001 {
            self.dab(
                preset,
                pixels,
                base,
                mask,
                x0 + dx * distance / length,
                y0 + dy * distance / length,
                radius,
                color,
                opacity,
                pressure,
            );
            distance += step;
            count += 1;
        }
        self.remaining = (distance - length).max(0.);
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    fn dab(
        &mut self,
        preset: &Preset,
        pixels: &mut Pixels,
        base: &Pixels,
        mask: Option<&Selection>,
        cx: f32,
        cy: f32,
        radius: f32,
        mut color: u32,
        opacity: f32,
        pressure: f32,
    ) {
        let p = &preset.params;
        let co = p[1].cos();
        let si = p[1].sin();
        let extent = radius * (co.abs() + si.abs()) + 1.;
        let left = (cx - extent).floor().clamp(0., pixels.width as f32) as usize;
        let right = (cx + extent).ceil().clamp(0., pixels.width as f32) as usize;
        let top = (cy - extent).floor().clamp(0., pixels.height as f32) as usize;
        let bottom = (cy + extent).ceil().clamp(0., pixels.height as f32) as usize;
        let frame = (self.dab_index % (preset.tips.len() / 16384)) * 16384;
        let sample = |x: f32, y: f32| -> f32 {
            let dx = (x - cx) / radius;
            let dy = (y - cy) / radius;
            let u = (dx * co + dy * si + 1.) * 64. - 0.5;
            let v = (-dx * si + dy * co + 1.) * 64. - 0.5;
            if !(0.0..=127.).contains(&u) || !(0.0..=127.).contains(&v) {
                return 0.;
            }
            let ix = u as usize;
            let iy = v as usize;
            let ix1 = (ix + 1).min(127);
            let iy1 = (iy + 1).min(127);
            let fx = u - ix as f32;
            let fy = v - iy as f32;
            ((preset.tips[frame + iy * 128 + ix] as f32 * (1. - fx)
                + preset.tips[frame + iy * 128 + ix1] as f32 * fx)
                * (1. - fy)
                + (preset.tips[frame + iy1 * 128 + ix] as f32 * (1. - fx)
                    + preset.tips[frame + iy1 * 128 + ix1] as f32 * fx)
                    * fy)
                / 255.
        };
        if p[7] > 0. {
            let mut weights = 0f64;
            let mut alpha = 0f64;
            let mut channels = [0f64; 3];
            let step = ((radius / 5.) as usize).max(1);
            for y in (top..bottom).step_by(step) {
                for x in (left..right).step_by(step) {
                    if mask.is_some_and(|m| !m.get(x, y)) {
                        continue;
                    }
                    let weight = sample(x as f32 + 0.5, y as f32 + 0.5) as f64;
                    let pixel = pixels.get(x, y);
                    let a = (pixel >> 24) as f64 / 255.;
                    weights += weight;
                    alpha += a * weight;
                    for (i, shift) in [16, 8, 0].iter().enumerate() {
                        channels[i] += ((pixel >> shift) & 255) as f64 * a * weight;
                    }
                }
            }
            let mut under = 0;
            if alpha > 0. && weights > 0. {
                under = ((alpha / weights * 255.).round() as u32) << 24;
                for (i, shift) in [16, 8, 0].iter().enumerate() {
                    under |= ((channels[i] / alpha).round() as u32) << shift;
                }
            }
            self.carry = Some(
                self.carry
                    .map_or(under, |carry| mix(carry, under, 0.12 * p[9].clamp(0., 1.))),
            );
            color = mix(self.carry.unwrap(), color, (p[8] * pressure).clamp(0., 1.));
        }
        let mut flow = (p[3]
            * if p[6] > 0. {
                Self::curve(preset, 2, pressure)
            } else {
                1.
            })
        .clamp(0., 1.);
        if p[11] > 0. {
            flow *= 0.08;
        }
        let coverage = self.coverage.as_mut().unwrap();
        for y in top..bottom {
            for x in left..right {
                if mask.is_some_and(|m| !m.get(x, y)) {
                    continue;
                }
                let mut weight = if radius < 1.5 {
                    (sample(x as f32 + 0.25, y as f32 + 0.25)
                        + sample(x as f32 + 0.75, y as f32 + 0.25)
                        + sample(x as f32 + 0.25, y as f32 + 0.75)
                        + sample(x as f32 + 0.75, y as f32 + 0.75))
                        * 0.25
                } else {
                    sample(x as f32 + 0.5, y as f32 + 0.5)
                };
                if preset.texture.len() == 16384 {
                    let grain = preset.texture[(y % 128) * 128 + x % 128] as f32 / 255.;
                    weight *= 1. - p[10].clamp(0., 1.) * (1. - grain);
                }
                let hash = (x as u32).wrapping_mul(73856093) ^ (y as u32).wrapping_mul(19349663);
                if (hash % 1000) as f32 / 1000. > p[12] {
                    continue;
                }
                let amount = (weight * flow).clamp(0., 1.);
                if amount <= 0. {
                    continue;
                }
                let old = f32::from_bits(coverage.get(x, y));
                let value = old + (1. - old) * amount;
                coverage.set(x, y, value.to_bits());
                pixels.set(x, y, composite(color, base.get(x, y), opacity * value, 0));
            }
        }
        self.dab_index += 1;
    }
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let aa = (a >> 24) as f32 / 255.;
    let ba = (b >> 24) as f32 / 255.;
    let alpha = aa * (1. - t) + ba * t;
    if alpha <= 0. {
        return 0;
    }
    let mut result = ((alpha * 255.).round() as u32) << 24;
    for shift in [0, 8, 16] {
        result |= (((((a >> shift) & 255) as f32 * aa * (1. - t)
            + ((b >> shift) & 255) as f32 * ba * t)
            / alpha)
            .round()
            .clamp(0., 255.) as u32)
            << shift;
    }
    result
}
impl crate::document::Document {
    pub fn configure_brush(&mut self, id: u32) -> Result<(), String> {
        self.brush.configure(id)
    }
    pub fn brush_catalogue(&self) -> serde_json::Value {
        serde_json::json!({"presets":catalogue().iter().map(|p|serde_json::json!({"id":p.id,"name":p.name,"category":p.category,"spray":p.params[11]>0.})).collect::<Vec<_>>()})
    }
    #[allow(clippy::too_many_arguments)]
    pub fn tip_stroke(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        size: f32,
        color: u32,
        opacity: f32,
        pressure: f32,
    ) -> Result<(), String> {
        let base = self.pending_layer_pixels();
        let mask = self.state.selection.clone();
        let mut session = std::mem::take(&mut self.brush);
        let result = session.stroke(
            self.raster(),
            &base,
            mask.as_ref(),
            x0,
            y0,
            x1,
            y1,
            size,
            color,
            opacity,
            pressure,
        );
        self.brush = session;
        result?;
        let r = size * 0.8 + 2.;
        self.mark_region((
            (x0.min(x1) - r).floor().max(0.) as usize,
            (y0.min(y1) - r).floor().max(0.) as usize,
            ((x0.max(x1) + r).ceil().max(0.) as usize).min(self.width),
            ((y0.max(y1) + r).ceil().max(0.) as usize).min(self.height),
        ));
        self.revision += 1;
        Ok(())
    }
}
