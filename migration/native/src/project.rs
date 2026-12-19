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
fn needs_text_flag(extras: &[u8], version: u8) -> bool {
    if version < 4 {
        return false;
    }
    let end = if extras.get(..4) == Some(&0u32.to_le_bytes()) {
        Some(4)
    } else {
        extras
            .get(40..44)
            .map(|b| 44 + u32::from_le_bytes(b.try_into().unwrap()) as usize)
    };
    end == Some(extras.len())
}
pub fn encoded_size(d: &Document) -> usize {
    let raster = d.width.saturating_mul(d.height).saturating_mul(4);
    24usize.saturating_add(
        d.state
            .layers
            .iter()
            .map(|l| {
                let extras = if l.extras.is_empty() {
                    if d.project_version >= 4 {
                        8
                    } else if d.project_version >= 3 {
                        4
                    } else {
                        0
                    }
                } else {
                    l.extras.len()
                        + if needs_text_flag(&l.extras, d.project_version) {
                            4
                        } else {
                            0
                        }
                };
                raster
                    .saturating_add(l.name.len())
                    .saturating_add(16)
                    .saturating_add(extras)
            })
            .fold(0usize,usize::saturating_add),
    )
}
/// Stream rows and retained sources without a second full-project allocation.
pub fn write_to(d: &Document, out: &mut impl std::io::Write) -> std::io::Result<()> {
    fn integer(out: &mut impl std::io::Write, n: u32) -> std::io::Result<()> {
        out.write_all(&n.to_le_bytes())
    }
    out.write_all(b"VLYCORE")?;
    out.write_all(&[d.project_version])?;
    for n in [d.width, d.height, d.state.layers.len(), d.state.active] {
        integer(out, n as u32)?;
    }
    let mut row = vec![0u8; d.width * 4];
    for layer in &d.state.layers {
        integer(out, layer.name.len() as u32)?;
        out.write_all(layer.name.as_bytes())?;
        for n in [
            u32::from(layer.visible),
            layer.opacity.to_bits(),
            layer.mode,
        ] {
            integer(out, n)?;
        }
        for y in 0..d.height {
            for x in 0..d.width {
                row[x * 4..x * 4 + 4].copy_from_slice(&layer.pixels.get(x, y).to_le_bytes());
            }
            out.write_all(&row)?;
        }
        if layer.extras.is_empty() {
            if d.project_version >= 3 {
                integer(out, 0)?;
            }
            if d.project_version >= 4 {
                integer(out, 0)?;
            }
        } else {
            out.write_all(&layer.extras)?;
            if needs_text_flag(&layer.extras, d.project_version) {
                integer(out, 0)?;
            }
        }
    }
    Ok(())
}
pub fn encode(d: &Document) -> Vec<u8> {
    let mut out = Vec::with_capacity(encoded_size(d));
    write_to(d, &mut out).expect("writing to Vec cannot fail");
    out
}
