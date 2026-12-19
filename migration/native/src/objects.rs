//! Retained image/text layers compatible with the original VLYCORE v3/v4 layout.
//! Flutter supplies codec-decoded straight RGBA; Rust owns placement, resampling,
//! metadata and the atomic undo transaction. Transforms always use the source.
use crate::{
    document::{Document, Layer},
    pixels::Pixels,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::{Cursor, Read},
    sync::Arc,
};
const MAX_SOURCE: usize = 256 * 1024 * 1024;
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct TextElement {
    pub content: String,
    pub style: [i32; 5],
}
impl TextElement {
    pub fn validate(&self) -> Result<(), String> {
        let s = self.style;
        if self.content.trim().is_empty()
            || self.content.len() > 16384
            || self.content.contains('\0')
            || !(4..=6000).contains(&s[0])
            || !(0..=2).contains(&s[2])
            || !(0..=3).contains(&s[3])
            || !(8..=6000).contains(&s[4])
        {
            return Err("Texto o tipografía inválidos".into());
        }
        Ok(())
    }
}
#[derive(Debug, Deserialize)]
pub struct ObjectRequest {
    pub transform: [f32; 9],
    pub source_width: usize,
    pub source_height: usize,
    #[serde(default)]
    pub new_layer: bool,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub text: Option<TextElement>,
}
struct Retained<'a> {
    transform: [f32; 9],
    source: &'a [u8],
    text: Option<TextElement>,
}
fn take<'a>(data: &mut &'a [u8], len: usize) -> Result<&'a [u8], String> {
    if len > data.len() {
        return Err("Metadatos incompletos".into());
    }
    let (a, b) = data.split_at(len);
    *data = b;
    Ok(a)
}
fn get(data: &mut &[u8]) -> Result<u32, String> {
    Ok(u32::from_le_bytes(take(data, 4)?.try_into().unwrap()))
}
fn put(data: &mut Vec<u8>, n: u32) {
    data.extend_from_slice(&n.to_le_bytes());
}
fn retained(mut data: &[u8], version: u8) -> Result<Option<Retained<'_>>, String> {
    if data.is_empty() || version < 3 {
        return Ok(None);
    }
    match get(&mut data)? {
        0 => return Ok(None),
        1 => {}
        _ => return Err("Imagen inválida".into()),
    }
    let mut transform = [0.; 9];
    for n in &mut transform {
        *n = f32::from_bits(get(&mut data)?);
    }
    let len = get(&mut data)? as usize;
    if len == 0 || len > MAX_SOURCE {
        return Err("Fuente inválida".into());
    }
    let source = take(&mut data, len)?;
    let text = if version >= 4 && !data.is_empty() && get(&mut data)? == 1 {
        let len = get(&mut data)? as usize;
        if len > 16384 {
            return Err("Texto demasiado largo".into());
        }
        let content = String::from_utf8(take(&mut data, len)?.to_vec())
            .map_err(|_| "Texto UTF-8 inválido")?;
        let mut style = [0; 5];
        for s in &mut style {
            *s = get(&mut data)? as i32;
        }
        Some(TextElement { content, style })
    } else {
        None
    };
    Ok(Some(Retained {
        transform,
        source,
        text,
    }))
}
fn validate_transform(t: &[f32; 9], w: usize, h: usize) -> Result<(), String> {
    if t.iter().any(|n| !n.is_finite() || n.abs() > 1_000_000.)
        || t[0] < 0.
        || t[1] < 0.
        || t[2] <= t[0]
        || t[3] <= t[1]
        || t[2] > w as f32
        || t[3] > h as f32
        || t[6].abs() < 1.
        || t[7].abs() < 1.
        || t[6].abs() > 24000.
        || t[7].abs() > 24000.
    {
        return Err("Recorte, tamaño o posición inválidos".into());
    }
    Ok(())
}
fn interpolate(rgba: &[u8], w: usize, h: usize, x: f64, y: f64, crop: [f64; 4]) -> u32 {
    // Coordinates are source pixel centres. Clamp to crop edges to avoid bleed.
    let x = x - 0.5;
    let y = y - 0.5;
    let ix = x.floor();
    let iy = y.floor();
    let fx = x - ix;
    let fy = y - iy;
    let mut a = 0.;
    let mut channels = [0.; 3];
    let left = crop[0].floor().max(0.) as usize;
    let top = crop[1].floor().max(0.) as usize;
    let right = (crop[2].ceil() as usize).min(w).max(left + 1) - 1;
    let bottom = (crop[3].ceil() as usize).min(h).max(top + 1) - 1;
    for (dy, wy) in [(0., 1. - fy), (1., fy)] {
        for (dx, wx) in [(0., 1. - fx), (1., fx)] {
            let sx = (ix + dx).clamp(left as f64, right as f64) as usize;
            let sy = (iy + dy).clamp(top as f64, bottom as f64) as usize;
            let p = &rgba[(sy * w + sx) * 4..][..4];
            let weight = wx * wy;
            let alpha = p[3] as f64 * weight;
            a += alpha;
            for c in 0..3 {
                channels[c] += p[c] as f64 * alpha;
            }
        }
    }
    let alpha = a.round().clamp(0., 255.) as u32;
    if alpha == 0 {
        return 0;
    }
    let mut p = alpha << 24;
    for (c, n) in channels.iter().enumerate() {
        p |= ((n / a).round().clamp(0., 255.) as u32) << (16 - c * 8);
    }
    p
}
pub fn raster_object(
    canvas_w: usize,
    canvas_h: usize,
    request: &ObjectRequest,
    rgba: &[u8],
) -> Result<Pixels, String> {
    let w = request.source_width;
    let h = request.source_height;
    if w == 0 || h == 0 || w > 6000 || h > 6000 || rgba.len() != w * h * 4 {
        return Err("Dimensiones de imagen inválidas".into());
    }
    let t = request.transform;
    validate_transform(&t, w, h)?;
    let [l, top, r, b, cx, cy, dw, dh, angle] = t.map(|n| n as f64);
    let rad = angle.to_radians();
    let (sin, cos) = rad.sin_cos();
    let half_w = dw.abs() / 2.;
    let half_h = dh.abs() / 2.;
    let ex = cos.abs() * half_w + sin.abs() * half_h;
    let ey = sin.abs() * half_w + cos.abs() * half_h;
    let left = (cx - ex - 1.).floor().clamp(0., canvas_w as f64) as usize;
    let right = (cx + ex + 1.).ceil().clamp(0., canvas_w as f64) as usize;
    let upper = (cy - ey - 1.).floor().clamp(0., canvas_h as f64) as usize;
    let bottom = (cy + ey + 1.).ceil().clamp(0., canvas_h as f64) as usize;
    let mut out = Pixels::new(canvas_w, canvas_h, 0);
    for y in upper..bottom {
        for x in left..right {
            let dx = x as f64 + 0.5 - cx;
            let dy = y as f64 + 0.5 - cy;
            let u = (cos * dx + sin * dy) / dw + 0.5;
            let v = (-sin * dx + cos * dy) / dh + 0.5;
            if !(0.0..1.).contains(&u) || !(0.0..1.).contains(&v) {
                continue;
            }
            out.set(
                x,
                y,
                interpolate(
                    rgba,
                    w,
                    h,
                    l + u * (r - l),
                    top + v * (b - top),
                    [l, top, r, b],
                ),
            );
        }
    }
    Ok(out)
}
impl Document {
    pub fn object_info(&self) -> Value {
        match retained(
            &self.state.layers[self.state.active].extras,
            self.project_version,
        ) {
            Ok(Some(o)) => {
                json!({"transform":o.transform,"text":o.text,"source_bytes":o.source.len()})
            }
            _ => Value::Null,
        }
    }
    pub fn object_source(&self, index: usize) -> Result<&[u8], String> {
        let layer = self.state.layers.get(index).ok_or("Capa inválida")?;
        retained(&layer.extras, self.project_version)?
            .map(|o| o.source)
            .ok_or("La capa no conserva una fuente editable".into())
    }
    pub fn apply_object(
        &mut self,
        request: ObjectRequest,
        source: &[u8],
        rgba: &[u8],
    ) -> Result<(), String> {
        if source.is_empty() || source.len() > MAX_SOURCE {
            return Err("Imagen de origen demasiado grande o vacía".into());
        }
        if request.new_layer && self.state.layers.len() >= 32 {
            return Err("Máximo de 32 capas".into());
        }
        if let Some(text) = &request.text {
            text.validate()?;
        }
        let pixels = raster_object(self.width, self.height, &request, rgba)?;
        let version = if request.text.is_some() {
            4
        } else {
            self.project_version.max(3)
        };
        let mut extras = Vec::with_capacity(source.len() + 128);
        put(&mut extras, 1);
        for n in request.transform {
            put(&mut extras, n.to_bits());
        }
        put(&mut extras, source.len() as u32);
        extras.extend_from_slice(source);
        if version >= 4 {
            put(&mut extras, u32::from(request.text.is_some()));
            if let Some(text) = &request.text {
                put(&mut extras, text.content.len() as u32);
                extras.extend_from_slice(text.content.as_bytes());
                for n in text.style {
                    put(&mut extras, n as u32);
                }
            }
        }
        self.begin();
        if self.project_version == 3 && version == 4 {
            for layer in &mut self.state.layers {
                if !layer.extras.is_empty() {
                    Arc::make_mut(&mut layer.extras).extend_from_slice(&0u32.to_le_bytes());
                }
            }
        }
        // The format version is a file capability, not editable content. Keeping the
        // highest version across undo is safe: each snapshot carries its own extras.
        self.project_version = version;
        if request.new_layer {
            let index = self.state.active + 1;
            self.state.layers.insert(
                index,
                Layer {
                    name: request
                        .name
                        .unwrap_or_else(|| {
                            if request.text.is_some() {
                                "Texto".into()
                            } else {
                                "Imagen".into()
                            }
                        })
                        .chars()
                        .take(256)
                        .collect(),
                    pixels,
                    visible: true,
                    opacity: 1.,
                    mode: 0,
                    extras: extras.into(),
                },
            );
            self.state.active = index;
        } else {
            let layer = &mut self.state.layers[self.state.active];
            layer.pixels = pixels;
            layer.extras = extras.into();
        }
        self.mark_all();
        self.end();
        Ok(())
    }
    pub fn rasterize_object(&mut self) {
        if self.state.layers[self.state.active].extras.is_empty() {
            return;
        }
        self.begin();
        self.state.layers[self.state.active].extras = Arc::new(vec![]);
        self.end();
    }
    /// Packet = VLYOBJ 1 0, JSON length + JSON, source length + source,
    /// RGBA length + decoded pixels. No raw JSON arrays for image buffers.
    pub fn apply_object_packet(&mut self, data: &[u8]) -> Result<(), String> {
        if data.len() > 512 * 1024 * 1024 || data.get(..8) != Some(b"VLYOBJ\x01\0") {
            return Err("Objeto inválido".into());
        }
        let mut c = Cursor::new(&data[8..]);
        let mut n = [0u8; 4];
        c.read_exact(&mut n).map_err(|_| "Objeto truncado")?;
        let json_len = u32::from_le_bytes(n) as usize;
        if json_len > 65536 {
            return Err("Metadatos demasiado grandes".into());
        }
        let at = c.position() as usize;
        let mut rest = &data[8 + at..];
        let json = take(&mut rest, json_len)?;
        let request: ObjectRequest =
            serde_json::from_slice(json).map_err(|_| "Metadatos de objeto inválidos")?;
        let source_len = get(&mut rest)? as usize;
        let source = take(&mut rest, source_len)?;
        let rgba_len = get(&mut rest)? as usize;
        let rgba = take(&mut rest, rgba_len)?;
        if !rest.is_empty() {
            return Err("Datos sobrantes en el objeto".into());
        }
        self.apply_object(request, source, rgba)
    }
}
