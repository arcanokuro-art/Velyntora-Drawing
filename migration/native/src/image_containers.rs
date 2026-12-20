//! Static image extraction from CUR/ANI, ICNS and QuickTime image containers.
use image::RgbaImage;
use std::collections::HashMap;
fn word(b: &[u8], p: usize, little: bool) -> Result<usize, String> {
    let v: [u8; 4] = b
        .get(p..p + 4)
        .ok_or("Contenedor incompleto")?
        .try_into()
        .unwrap();
    Ok(if little {
        u32::from_le_bytes(v)
    } else {
        u32::from_be_bytes(v)
    } as usize)
}
fn tag(b: &[u8], p: usize) -> Result<&[u8], String> {
    b.get(p..p + 4)
        .ok_or("Etiqueta de contenedor incompleta".into())
}
fn decode(b: &[u8], depth: usize) -> Result<RgbaImage, String> {
    crate::codecs::decode_image_at(b, None, depth + 1)
}
fn chunks<'a>(
    b: &'a [u8],
    mut p: usize,
    end: usize,
    depth: usize,
    frames: &mut Vec<&'a [u8]>,
    sequence: &mut Vec<usize>,
    count: &mut usize,
) -> Result<(), String> {
    if depth > 4 {
        return Err("ANI demasiado anidado".into());
    }
    while p < end {
        *count += 1;
        if *count > 256 || end - p < 8 {
            return Err("ANI demasiado complejo o incompleto".into());
        }
        let len = word(b, p + 4, true)?;
        if len > end - p - 8 {
            return Err("Bloque ANI fuera de límites".into());
        }
        let kind = tag(b, p)?;
        let start = p + 8;
        let stop = start + len;
        if kind == b"LIST" {
            if len < 4 {
                return Err("Lista ANI incompleta".into());
            }
            chunks(b, start + 4, stop, depth + 1, frames, sequence, count)?;
        } else if kind == b"icon" {
            if frames.len() >= 256 {
                return Err("Demasiadas imágenes ANI".into());
            }
            frames.push(&b[start..stop]);
        } else if kind == b"seq " {
            if len % 4 != 0 || len > 4096 {
                return Err("Secuencia ANI inválida".into());
            }
            for i in (start..stop).step_by(4) {
                sequence.push(word(b, i, true)?);
            }
        }
        p = stop + (len & 1);
        if p > end {
            return Err("Relleno ANI incompleto".into());
        }
    }
    Ok(())
}
pub fn ani(b: &[u8], depth: usize) -> Result<RgbaImage, String> {
    if tag(b, 8)? != b"ACON" {
        return Err("ANI inválido".into());
    }
    let end = word(b, 4, true)?
        .checked_add(8)
        .filter(|n| *n >= 12 && *n <= b.len())
        .ok_or("ANI fuera de límites")?;
    let mut frames = Vec::new();
    let mut sequence = Vec::new();
    chunks(b, 12, end, 0, &mut frames, &mut sequence, &mut 0)?;
    let index = sequence.first().copied().unwrap_or(0);
    decode(frames.get(index).ok_or("ANI sin imagen")?, depth)
}
pub fn quicktime(b: &[u8], depth: usize) -> Result<RgbaImage, String> {
    let mut p = 0;
    for _ in 0..256 {
        if p == b.len() {
            break;
        }
        let len = word(b, p, false)?;
        if len < 8 || len > b.len() - p {
            return Err("Átomo QuickTime inválido".into());
        }
        if tag(b, p + 4)? == b"idat" {
            return decode(&b[p + 8..p + len], depth);
        }
        p += len;
    }
    Err("QuickTime sin imagen compatible".into())
}
pub fn icns(b: &[u8], depth: usize) -> Result<RgbaImage, String> {
    if word(b, 4, false)? != b.len() {
        return Err("Tamaño ICNS inválido".into());
    }
    let mut blocks = HashMap::new();
    let mut p = 8;
    let mut count = 0;
    while p < b.len() {
        count += 1;
        if count > 256 {
            return Err("Demasiados bloques ICNS".into());
        }
        let id = tag(b, p)?;
        let len = word(b, p + 4, false)?;
        if len < 8 || len > b.len() - p {
            return Err("Bloque ICNS inválido".into());
        }
        blocks.insert(id, &b[p + 8..p + len]);
        p += len;
    }
    let mut best: Option<RgbaImage> = None;
    for id in [
        b"icp4", b"icp5", b"icp6", b"ic07", b"ic08", b"ic09", b"ic10", b"ic11", b"ic12", b"ic13",
        b"ic14",
    ] {
        if let Some(encoded) = blocks.get(id.as_slice()) {
            if encoded.starts_with(b"\x89PNG\r\n\x1a\n") {
                if let Ok(candidate) = decode(encoded, depth) {
                    if best.as_ref().is_none_or(|old| {
                        candidate.width() as u64 * candidate.height() as u64
                            > old.width() as u64 * old.height() as u64
                    }) {
                        best = Some(candidate);
                    }
                }
            }
        }
    }
    if let Some(best) = best {
        return Ok(best);
    }
    for (id, mask, size) in [
        (b"it32", b"t8mk", 128),
        (b"ih32", b"h8mk", 48),
        (b"il32", b"l8mk", 32),
        (b"is32", b"s8mk", 16),
    ] {
        let (Some(rgb), Some(alpha)) = (blocks.get(id.as_slice()), blocks.get(mask.as_slice()))
        else {
            continue;
        };
        let n = size * size;
        if alpha.len() != n {
            continue;
        }
        let mut out = vec![0; n * 4];
        for i in 0..n {
            out[i * 4 + 3] = alpha[i];
        }
        if rgb.len() == n * 4 {
            for i in 0..n {
                out[i * 4..i * 4 + 3].copy_from_slice(&rgb[i * 4 + 1..i * 4 + 4]);
            }
        } else {
            let mut pos = if id == b"it32" && rgb.starts_with(&[0; 4]) {
                4
            } else {
                0
            };
            for channel in 0..3 {
                let mut dest = 0;
                while dest < n {
                    let control = *rgb.get(pos).ok_or("ICNS RLE incompleto")? as usize;
                    pos += 1;
                    let count = if control >= 128 {
                        control - 125
                    } else {
                        control + 1
                    };
                    if count > n - dest {
                        return Err("ICNS RLE fuera de límites".into());
                    }
                    if control >= 128 {
                        let value = *rgb.get(pos).ok_or("ICNS RLE incompleto")?;
                        pos += 1;
                        for _ in 0..count {
                            out[dest * 4 + channel] = value;
                            dest += 1;
                        }
                    } else {
                        let values = rgb.get(pos..pos + count).ok_or("ICNS RLE incompleto")?;
                        for value in values {
                            out[dest * 4 + channel] = *value;
                            dest += 1;
                        }
                        pos += count;
                    }
                }
            }
            if pos != rgb.len() {
                return Err("ICNS RLE con datos sobrantes".into());
            }
        }
        return RgbaImage::from_raw(size as u32, size as u32, out).ok_or("ICNS inválido".into());
    }
    Err("ICNS sin PNG ni RGB clásico compatible; JPEG 2000 no admitido".into())
}
