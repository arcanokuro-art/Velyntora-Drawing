//! Bounded decoders for the original portable PCX and X bitmap/pixmap variants.
use image::{Rgba, RgbaImage};
use std::collections::HashMap;
fn image(w: usize, h: usize) -> Result<RgbaImage, String> {
    if w == 0 || h == 0 || w > 6000 || h > 6000 {
        return Err("Dimensiones auxiliares fuera de rango".into());
    }
    Ok(RgbaImage::new(w as u32, h as u32))
}
fn u16le(b: &[u8], p: usize) -> usize {
    u16::from_le_bytes([b[p], b[p + 1]]) as usize
}
pub fn pcx(b: &[u8]) -> Result<RgbaImage, String> {
    if b.len() < 128 || b.len() > 64 * 1024 * 1024 || b[0] != 10 || b[2] != 1 {
        return Err("PCX no compatible".into());
    }
    let bits = b[3] as usize;
    let planes = b[65] as usize;
    let w = u16le(b, 8)
        .checked_sub(u16le(b, 4))
        .ok_or("PCX ancho inválido")?
        + 1;
    let h = u16le(b, 10)
        .checked_sub(u16le(b, 6))
        .ok_or("PCX alto inválido")?
        + 1;
    let stride = u16le(b, 66);
    if stride == 0
        || stride < (w * bits).div_ceil(8)
        || if bits == 8 {
            planes != 1 && planes != 3
        } else {
            bits != 1 || planes < 1 || planes > 4
        }
    {
        return Err("Variantes o pasos PCX no compatibles".into());
    }
    let mut out = image(w, h)?;
    let mut end = b.len();
    let mut palette = [[0, 0, 0, 255]; 256];
    if bits == 8 && planes == 1 {
        if end < 897 || b[end - 769] != 12 {
            return Err("Paleta PCX ausente".into());
        }
        end -= 769;
        for i in 0..256 {
            palette[i][..3].copy_from_slice(&b[end + 1 + i * 3..end + 4 + i * 3]);
        }
    } else {
        for i in 0..16 {
            palette[i][..3].copy_from_slice(&b[16 + i * 3..19 + i * 3]);
        }
    }
    if bits == 1 && planes == 1 && palette[0] == palette[1] {
        palette[0] = [0, 0, 0, 255];
        palette[1] = [255; 4];
    }
    let mut pos = 128;
    let mut row = vec![0; stride * planes];
    for y in 0..h {
        let mut dest = 0;
        while dest < row.len() {
            if pos >= end {
                return Err("PCX incompleto".into());
            }
            let mut v = b[pos];
            pos += 1;
            let mut count = 1;
            if v & 192 == 192 {
                count = (v & 63) as usize;
                if count == 0 || pos >= end {
                    return Err("RLE PCX inválido".into());
                }
                v = b[pos];
                pos += 1;
            }
            if count > row.len() - dest {
                return Err("RLE PCX fuera de fila".into());
            }
            row[dest..dest + count].fill(v);
            dest += count;
        }
        for x in 0..w {
            let p = if bits == 8 && planes == 3 {
                [row[x], row[stride + x], row[2 * stride + x], 255]
            } else {
                let index = if bits == 8 {
                    row[x] as usize
                } else {
                    (0..planes).fold(0, |i, plane| {
                        i | ((((row[plane * stride + x / 8] >> (7 - x % 8)) & 1) as usize) << plane)
                    })
                };
                palette[index]
            };
            out.put_pixel(x as u32, y as u32, Rgba(p));
        }
    }
    Ok(out)
}
fn text(b: &[u8]) -> Result<String, String> {
    if b.len() > 4 * 1024 * 1024 {
        return Err("Imagen X supera 4 MiB".into());
    }
    Ok(b.iter().map(|n| *n as char).collect())
}
fn remove_comments(s: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    let mut quote = false;
    let mut escaped = false;
    while let Some(c) = chars.next() {
        if quote {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quote = false;
            }
            continue;
        }
        if c == '"' {
            quote = true;
            out.push(c);
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut prev = '\0';
            loop {
                let n = chars.next().ok_or("Comentario X incompleto")?;
                if prev == '*' && n == '/' {
                    break;
                }
                prev = n;
            }
            out.push(' ');
        } else if c == '/' && chars.peek() == Some(&'/') {
            for n in chars.by_ref() {
                if n == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}
fn number(s: &str) -> Result<usize, String> {
    s.parse().map_err(|_| "Número de imagen X inválido".into())
}
pub fn xbm(b: &[u8]) -> Result<RgbaImage, String> {
    let s = remove_comments(&text(b)?)?;
    let mut name = None;
    let mut w = 0;
    let mut defines = HashMap::new();
    for line in s.lines() {
        let t: Vec<_> = line.split_whitespace().collect();
        if t.len() >= 3 && t[0] == "#define" {
            defines.insert(t[1], t[2]);
            if let Some(n) = t[1].strip_suffix("_width") {
                name = Some(n);
                w = number(t[2])?;
            }
        }
    }
    let name = name.ok_or("XBM sin anchura")?;
    let h = number(
        defines
            .get(format!("{name}_height").as_str())
            .ok_or("XBM sin altura")?,
    )?;
    let mut out = image(w, h)?;
    let start = s.find(&format!("{name}_bits")).ok_or("XBM sin datos")?;
    let prefix = s[..start]
        .split_whitespace()
        .last()
        .ok_or("Tipo XBM ausente")?;
    let unit = match prefix {
        "char" => 8,
        "short" => 16,
        _ => return Err("Tipo XBM no compatible".into()),
    };
    let after = &s[start + name.len() + 5..];
    let open = after.find('{').ok_or("XBM sin datos")?;
    let close = after[open + 1..].find('}').ok_or("XBM incompleto")? + open + 1;
    let values: Vec<_> = after[open + 1..close]
        .trim()
        .trim_end_matches(',')
        .split(',')
        .collect();
    let stride = w.div_ceil(unit);
    if values.len() != stride * h {
        return Err("Datos XBM incompletos".into());
    }
    for y in 0..h {
        for column in 0..stride {
            let s = values[y * stride + column].trim();
            let v = if let Some(s) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                usize::from_str_radix(s, 16)
            } else if s.starts_with('0') && s.len() > 1 {
                usize::from_str_radix(s, 8)
            } else {
                s.parse()
            }
            .map_err(|_| "Muestra XBM inválida")?;
            if v >= 1 << unit {
                return Err("Muestra XBM fuera de rango".into());
            }
            for bit in 0..unit {
                let x = column * unit + bit;
                if x < w {
                    out.put_pixel(
                        x as u32,
                        y as u32,
                        Rgba(if v & (1 << bit) != 0 {
                            [0, 0, 0, 255]
                        } else {
                            [255; 4]
                        }),
                    );
                }
            }
        }
    }
    Ok(out)
}
fn named_colors() -> &'static HashMap<String, [u8; 4]> {
    static COLORS: std::sync::OnceLock<HashMap<String, [u8; 4]>> = std::sync::OnceLock::new();
    COLORS.get_or_init(|| {
        let mut out = HashMap::new();
        for l in include_str!("x11-rgb.txt").lines() {
            let mut t = l.split_whitespace();
            if let (Some(r), Some(g), Some(b)) = (t.next(), t.next(), t.next()) {
                if let (Ok(r), Ok(g), Ok(b)) = (r.parse(), g.parse(), b.parse()) {
                    out.insert(t.collect::<String>().to_ascii_lowercase(), [r, g, b, 255]);
                }
            }
        }
        out
    })
}
fn color(s: &str) -> Result<[u8; 4], String> {
    if s.eq_ignore_ascii_case("none") {
        return Ok([0; 4]);
    }
    if let Some(s) = s.strip_prefix('#') {
        if ![3, 6, 9, 12].contains(&s.len()) {
            return Err("Color XPM inválido".into());
        }
        let digits = s.len() / 3;
        let max = (1u32 << (digits * 4)) - 1;
        let mut out = [0, 0, 0, 255];
        for i in 0..3 {
            let v = u32::from_str_radix(
                s.get(i * digits..(i + 1) * digits)
                    .ok_or("Color XPM inválido")?,
                16,
            )
            .map_err(|_| "Color XPM inválido")?;
            out[i] = ((v * 255 + max / 2) / max) as u8;
        }
        Ok(out)
    } else {
        named_colors()
            .get(
                &s.split_whitespace()
                    .collect::<String>()
                    .to_ascii_lowercase(),
            )
            .copied()
            .ok_or("Color XPM desconocido".into())
    }
}
pub fn xpm(b: &[u8]) -> Result<RgbaImage, String> {
    let s = remove_comments(&text(b)?)?;
    let mut chars = s.chars();
    let mut strings = Vec::new();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut value = String::new();
        loop {
            let c = chars.next().ok_or("Cadena XPM incompleta")?;
            if c == '"' {
                break;
            }
            if c == '\\' {
                let n = chars.next().ok_or("Escape XPM incompleto")?;
                if !['\\', '"'].contains(&n) {
                    return Err("Escape XPM no compatible".into());
                }
                value.push(n);
            } else {
                value.push(c);
            }
        }
        strings.push(value);
    }
    let (mut start, header) = strings
        .iter()
        .enumerate()
        .find_map(|(i, s)| {
            let t: Vec<_> = s
                .split_whitespace()
                .take(4)
                .map(str::parse::<usize>)
                .collect();
            if t.len() == 4 && t.iter().all(Result::is_ok) {
                Some((i + 1, t.into_iter().map(Result::unwrap).collect::<Vec<_>>()))
            } else {
                None
            }
        })
        .ok_or("XPM sin cabecera")?;
    let (w, h, colors, cpp) = (header[0], header[1], header[2], header[3]);
    if colors == 0 || colors > 65536 || cpp == 0 || cpp > 8 {
        return Err("Paleta XPM fuera de rango".into());
    }
    let mut out = image(w, h)?;
    if strings.len() - start < colors + h {
        return Err("XPM incompleto".into());
    }
    let mut palette = HashMap::new();
    for _ in 0..colors {
        let line: Vec<_> = strings[start].chars().collect();
        start += 1;
        if line.len() < cpp {
            return Err("Clave XPM incompleta".into());
        }
        let key: Vec<_> = line[..cpp].iter().map(|n| *n as u8).collect();
        let spec: String = line[cpp..].iter().collect();
        let tokens: Vec<_> = spec.split_whitespace().collect();
        let mut chosen = None;
        let mut i = 0;
        while i < tokens.len() {
            let prop = tokens[i];
            i += 1;
            let begin = i;
            while i < tokens.len()
                && !['c', 'g', 'm', 's']
                    .iter()
                    .any(|n| tokens[i] == n.to_string())
                && tokens[i] != "g4"
            {
                i += 1;
            }
            if ["c", "g", "g4", "m"].contains(&prop)
                && begin < i
                && (chosen.is_none() || prop == "c")
            {
                chosen = Some(tokens[begin..i].join(" "));
                if prop == "c" {
                    break;
                }
            }
        }
        let p = color(&chosen.ok_or("Paleta XPM inválida")?)?;
        if palette.insert(key, p).is_some() {
            return Err("Clave XPM duplicada".into());
        }
    }
    for y in 0..h {
        let row: Vec<_> = strings[start + y].chars().map(|n| n as u8).collect();
        if row.len() != w * cpp {
            return Err("Fila XPM inválida".into());
        }
        for x in 0..w {
            let p = palette
                .get(&row[x * cpp..(x + 1) * cpp])
                .ok_or("Índice XPM desconocido")?;
            out.put_pixel(x as u32, y as u32, Rgba(*p));
        }
    }
    Ok(out)
}
