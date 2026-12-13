//! Byte-compatible VLYCORE v1–v4 adapter. Image/text metadata survives unchanged
//! until its layer is raster-edited; that edit intentionally rasterizes the layer.
use crate::{
    document::{Document, Layer},
    pixels::Pixels,
};
use std::io::{Cursor, Read};
fn get(r: &mut Cursor<&[u8]>) -> Result<u32, String> {
    let mut b = [0; 4];
    r.read_exact(&mut b).map_err(|_| "Proyecto truncado")?;
    Ok(u32::from_le_bytes(b))
}
fn bytes(r: &mut Cursor<&[u8]>, len: usize) -> Result<Vec<u8>, String> {
    let start = r.position() as usize;
    let end = start.checked_add(len).ok_or("Longitud inválida")?;
    let v = r
        .get_ref()
        .get(start..end)
        .ok_or("Proyecto truncado")?
        .to_vec();
    r.set_position(end as u64);
    Ok(v)
}
fn put(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}
pub fn decode(data: &[u8]) -> Result<Document, String> {
    if data.len() > 512 * 1024 * 1024
        || data.len() < 24
        || &data[..7] != b"VLYCORE"
        || !(1..=4).contains(&data[7])
    {
        return Err("Proyecto Velyntora no válido".into());
    }
    let version = data[7];
    let mut r = Cursor::new(data);
    r.set_position(8);
    let w = get(&mut r)? as usize;
    let h = get(&mut r)? as usize;
    let count = get(&mut r)? as usize;
    let active = get(&mut r)? as usize;
    if !(1..=32).contains(&count) || active >= count {
        return Err("Capas inválidas".into());
    }
    let mut d = Document::new(w, h)?;
    let raster_bytes = w
        .checked_mul(h)
        .and_then(|n| n.checked_mul(4))
        .ok_or("Dimensiones inválidas")?;
    if raster_bytes.checked_mul(count).ok_or("Capas inválidas")? > data.len() {
        return Err("Faltan píxeles del proyecto".into());
    }
    d.state.layers.clear();
    for _ in 0..count {
        let n = get(&mut r)? as usize;
        if n > 4096 {
            return Err("Nombre inválido".into());
        }
        let name = String::from_utf8(bytes(&mut r, n)?).map_err(|_| "Nombre UTF-8 inválido")?;
        let visible = get(&mut r)?;
        let opacity = f32::from_bits(get(&mut r)?);
        let mode = if version >= 2 { get(&mut r)? } else { 0 };
        if visible > 1 || !opacity.is_finite() || !(0.0..=1.).contains(&opacity) || mode > 15 {
            return Err("Propiedades inválidas".into());
        }
        let first = get(&mut r)?;
        let mut pixels = Pixels::new(w, h, first);
        for i in 1..w * h {
            pixels.set(i % w, i / w, get(&mut r)?);
        }
        let start = r.position() as usize;
        if version >= 3 {
            let has = get(&mut r)?;
            if has > 1 {
                return Err("Imagen inválida".into());
            }
            if has == 1 {
                for _ in 0..9 {
                    let v = f32::from_bits(get(&mut r)?);
                    if !v.is_finite() || v.abs() > 1_000_000. {
                        return Err("Transformación inválida".into());
                    }
                }
                let n = get(&mut r)? as usize;
                if n == 0 || n > 256 * 1024 * 1024 {
                    return Err("Imagen demasiado grande".into());
                }
                bytes(&mut r, n)?;
            }
        }
        if version >= 4 {
            let has = get(&mut r)?;
            if has > 1 {
                return Err("Texto inválido".into());
            }
            if has == 1 {
                let n = get(&mut r)? as usize;
                if n == 0 || n > 16384 {
                    return Err("Texto inválido".into());
                }
                bytes(&mut r, n)?;
                for _ in 0..5 {
                    get(&mut r)?;
                }
            }
        }
        let extras = data[start..r.position() as usize].to_vec();
        d.state.layers.push(Layer {
            name,
            pixels,
            visible: visible == 1,
            opacity,
            mode,
            extras: extras.into(),
        });
    }
    if r.position() as usize != data.len() {
        return Err("Datos sobrantes en el proyecto".into());
    }
    d.state.active = active;
    d.project_version = version.max(2);
    Ok(d)
}
pub fn encode(d: &Document) -> Vec<u8> {
    let mut out = b"VLYCORE".to_vec();
    out.push(d.project_version);
    put(&mut out, d.width as u32);
    put(&mut out, d.height as u32);
    put(&mut out, d.state.layers.len() as u32);
    put(&mut out, d.state.active as u32);
    for l in &d.state.layers {
        put(&mut out, l.name.len() as u32);
        out.extend_from_slice(l.name.as_bytes());
        put(&mut out, u32::from(l.visible));
        put(&mut out, l.opacity.to_bits());
        put(&mut out, l.mode);
        for y in 0..d.height {
            for x in 0..d.width {
                put(&mut out, l.pixels.get(x, y));
            }
        }
        if !l.extras.is_empty() {
            out.extend_from_slice(&l.extras);
            // Undo snapshots loaded from v3 can outlive a later text insertion.
            // Upgrade each opaque record at serialization without cloning sources.
            if d.project_version >= 4 {
                let image_end = if l.extras.get(..4) == Some(&0u32.to_le_bytes()) {
                    Some(4)
                } else {
                    l.extras
                        .get(40..44)
                        .map(|b| 44 + u32::from_le_bytes(b.try_into().unwrap()) as usize)
                };
                if image_end == Some(l.extras.len()) {
                    put(&mut out, 0);
                }
            }
        } else {
            if d.project_version >= 3 {
                put(&mut out, 0);
            }
            if d.project_version >= 4 {
                put(&mut out, 0);
            }
        }
    }
    out
}
