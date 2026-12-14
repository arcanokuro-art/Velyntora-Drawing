//! P1–P6 with exact binary boundaries, including CRLF. No pixel bytes are skipped.
use image::{Rgba, RgbaImage};
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}
impl Reader<'_> {
    fn skip(&mut self) {
        loop {
            while self
                .bytes
                .get(self.pos)
                .is_some_and(u8::is_ascii_whitespace)
            {
                self.pos += 1;
            }
            if self.bytes.get(self.pos) == Some(&b'#') {
                while self
                    .bytes
                    .get(self.pos)
                    .is_some_and(|n| *n != b'\n' && *n != b'\r')
                {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }
    fn number(&mut self) -> Result<u32, String> {
        self.skip();
        let begin = self.pos;
        let mut value = 0u32;
        while let Some(n) = self.bytes.get(self.pos).filter(|n| n.is_ascii_digit()) {
            value = value
                .checked_mul(10)
                .and_then(|v| v.checked_add((n - b'0') as u32))
                .ok_or("Número PNM fuera de rango")?;
            self.pos += 1;
        }
        if self.pos == begin
            || self
                .bytes
                .get(self.pos)
                .is_some_and(|n| !n.is_ascii_whitespace() && *n != b'#')
        {
            return Err("Número PNM inválido".into());
        }
        Ok(value)
    }
    fn binary_start(&mut self) -> Result<(), String> {
        let byte = *self.bytes.get(self.pos).ok_or("PNM sin datos")?;
        if !byte.is_ascii_whitespace() {
            return Err("PNM sin separador binario".into());
        }
        self.pos += 1;
        if byte == b'\r' && self.bytes.get(self.pos) == Some(&b'\n') {
            self.pos += 1;
        }
        Ok(())
    }
}
pub fn decode(b: &[u8]) -> Result<RgbaImage, String> {
    if b.len() < 3 || b[0] != b'P' || !(b'1'..=b'6').contains(&b[1]) || !b[2].is_ascii_whitespace()
    {
        return Err("PNM no compatible".into());
    }
    let kind = b[1] - b'0';
    let mut r = Reader { bytes: b, pos: 2 };
    let w = r.number()?;
    let h = r.number()?;
    if w == 0 || h == 0 || w > 6000 || h > 6000 {
        return Err("Dimensiones PNM fuera de rango".into());
    }
    let max = if kind == 1 || kind == 4 {
        1
    } else {
        r.number()?
    };
    if max == 0 || max > 65535 {
        return Err("Máximo PNM fuera de rango".into());
    }
    let channels = if kind == 3 || kind == 6 { 3 } else { 1 };
    let samples = w as usize * h as usize * channels;
    let bytes_per = if max > 255 { 2 } else { 1 };
    if kind >= 4 {
        r.binary_start()?;
        let needed = if kind == 4 {
            (w as usize).div_ceil(8) * h as usize
        } else {
            samples * bytes_per
        };
        if b.len() - r.pos != needed {
            return Err("Longitud binaria PNM inválida".into());
        }
    }
    let mut out = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let mut rgb = [0u8; 3];
            for c in 0..channels {
                let v = if kind <= 3 {
                    r.number()?
                } else if kind == 4 {
                    ((b[r.pos + (y as usize * (w as usize).div_ceil(8)) + x as usize / 8]
                        >> (7 - x % 8))
                        & 1) as u32
                } else {
                    let v = if bytes_per == 1 {
                        b[r.pos] as u32
                    } else {
                        u16::from_be_bytes([b[r.pos], b[r.pos + 1]]) as u32
                    };
                    r.pos += bytes_per;
                    v
                };
                if v > max {
                    return Err("Muestra PNM fuera de rango".into());
                }
                rgb[c] = if kind == 1 || kind == 4 {
                    if v == 0 {
                        255
                    } else {
                        0
                    }
                } else {
                    ((v * 255 + max / 2) / max) as u8
                };
            }
            if channels == 1 {
                rgb = [rgb[0]; 3];
            }
            out.put_pixel(x, y, Rgba([rgb[0], rgb[1], rgb[2], 255]));
        }
    }
    if kind <= 3 {
        r.skip();
        if r.pos != b.len() {
            return Err("Datos PNM sobrantes".into());
        }
    }
    Ok(out)
}
