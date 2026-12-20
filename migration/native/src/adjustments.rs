//! Colour adjustments ported from engine/core/effects/ColorAdjustments.cpp.
use crate::document::Document;
use serde_json::Value;
fn byte(v: f64) -> u32 {
    v.round().clamp(0., 255.) as u32
}
fn parameter(v: &Value, key: &str, default: f64, min: f64, max: f64) -> Result<f64, String> {
    let n = v[key].as_f64().unwrap_or(default);
    if !n.is_finite() || n < min || n > max {
        return Err(format!("Parámetro inválido: {key}"));
    }
    Ok(n)
}
fn levels(black: f64, white: f64, gamma: f64, out_black: f64, out_white: f64) -> [u32; 256] {
    std::array::from_fn(|i| {
        byte(
            out_black
                + (out_white - out_black)
                    * ((i as f64 - black) / (white - black))
                        .clamp(0., 1.)
                        .powf(100. / gamma),
        )
    })
}
fn curve_map(value: &Value) -> Result<[u32; 256], String> {
    let values = value
        .as_array()
        .filter(|v| v.len() == 256)
        .ok_or("La curva requiere 256 valores")?;
    let mut map = [0; 256];
    for (i, n) in values.iter().enumerate() {
        map[i] = n
            .as_u64()
            .filter(|n| *n <= 255)
            .ok_or("Valor de curva inválido")? as u32;
    }
    Ok(map)
}
impl Document {
    pub fn adjust(&mut self, kind: &str, v: &Value) -> Result<(), String> {
        let brightness = parameter(v, "brightness", 0., -100., 100.)?;
        let contrast = parameter(v, "contrast", 0., -100., 100.)?;
        let hue = parameter(v, "hue", 0., -180., 180.)?;
        let saturation = parameter(v, "saturation", 100., 0., 200.)?;
        let lightness = parameter(v, "lightness", 0., -100., 100.)?;
        let bands = parameter(v, "bands", 8., 2., 256.)? as u32;
        let channel = parameter(v, "channel", 0., 0., 4.)? as usize;
        let mut maps = [[0u32; 256]; 3];
        for map in &mut maps {
            for (i, n) in map.iter_mut().enumerate() {
                *n = i as u32;
            }
        }
        let mut luminosity = std::array::from_fn::<_, 256, _>(|i| i as u32);
        match kind {
            "grayscale" | "invert" | "sepia" | "hsl" => {}
            "brightness" => {
                let c = contrast * 2.55;
                let f = 259. * (c + 255.) / (255. * (259. - c));
                let map =
                    std::array::from_fn(|i| byte(f * (i as f64 - 128.) + 128. + brightness * 2.55));
                maps = [map; 3];
            }
            "posterize" => {
                let map = std::array::from_fn(|i| {
                    let band = (i as u32 * (bands - 1) + 127) / 255;
                    (band * 255 + (bands - 1) / 2) / (bands - 1)
                });
                maps = [map; 3];
            }
            "levels" => {
                let black = parameter(v, "black", 0., 0., 254.)?;
                let white = parameter(v, "white", 255., 1., 255.)?;
                let gamma = parameter(v, "gamma", 100., 10., 300.)?;
                let ob = parameter(v, "outputBlack", 0., 0., 255.)?;
                let ow = parameter(v, "outputWhite", 255., 0., 255.)?;
                if black >= white || ob > ow {
                    return Err("Niveles inválidos".into());
                }
                let map = levels(black, white, gamma, ob, ow);
                if channel == 0 || channel == 4 {
                    maps = [map; 3];
                } else {
                    maps[channel - 1] = map;
                }
            }
            "curve" => {
                let map = curve_map(&v["values"])?;
                if channel == 0 || channel == 4 {
                    maps = [map; 3];
                } else {
                    maps[channel - 1] = map;
                }
            }
            "curves" => {
                let tables = v["tables"]
                    .as_array()
                    .filter(|v| v.len() == 5)
                    .ok_or("Se requieren cinco curvas")?;
                let master = curve_map(&tables[0])?;
                for c in 0..3 {
                    let channel = curve_map(&tables[c + 1])?;
                    maps[c] = std::array::from_fn(|i| channel[master[i] as usize]);
                }
                luminosity = curve_map(&tables[4])?;
                if maps
                    .iter()
                    .chain(std::iter::once(&luminosity))
                    .all(|map| map.iter().enumerate().all(|(i, n)| *n == i as u32))
                {
                    return Ok(());
                }
            }
            "auto_levels" => {
                let clip = parameter(v, "clip", 5., 0., 50.)? as u64;
                let mut hist = [[0u64; 256]; 3];
                let mut count = 0;
                let src = &self.state.layers[self.state.active].pixels;
                for y in 0..self.height {
                    for x in 0..self.width {
                        let p = src.get(x, y);
                        if p >> 24 == 0
                            || self.state.selection.as_ref().is_some_and(|s| !s.get(x, y))
                        {
                            continue;
                        }
                        count += 1;
                        for (c, h) in hist.iter_mut().enumerate() {
                            h[((p >> (16 - c * 8)) & 255) as usize] += 1;
                        }
                    }
                }
                if count == 0 {
                    return Ok(());
                }
                for (c, h) in hist.iter().enumerate() {
                    let cut = count * clip / 1000;
                    let mut acc = 0;
                    let low = h
                        .iter()
                        .position(|n| {
                            acc += n;
                            acc > cut
                        })
                        .unwrap_or(0);
                    acc = 0;
                    let high = h
                        .iter()
                        .rposition(|n| {
                            acc += n;
                            acc > cut
                        })
                        .unwrap_or(255);
                    if low < high {
                        maps[c] = levels(low as f64, high as f64, 100., 0., 255.);
                    }
                }
            }
            _ => return Err("Ajuste desconocido".into()),
        }
        self.begin();
        let mask = self.state.selection.clone();
        let w = self.width;
        let h = self.height;
        let pixels = self.raster();
        for y in 0..h {
            for x in 0..w {
                if mask.as_ref().is_some_and(|s| !s.get(x, y)) {
                    continue;
                }
                let p = pixels.get(x, y);
                if p >> 24 == 0 {
                    continue;
                }
                let mut rgb = [(p >> 16) & 255, (p >> 8) & 255, p & 255];
                let [r, g, b] = rgb;
                match kind {
                    "grayscale" => rgb = [(299 * r + 587 * g + 114 * b + 500) / 1000; 3],
                    "invert" => rgb = [255 - r, 255 - g, 255 - b],
                    "sepia" => {
                        rgb = [
                            ((393 * r + 769 * g + 189 * b + 500) / 1000).min(255),
                            ((349 * r + 686 * g + 168 * b + 500) / 1000).min(255),
                            ((272 * r + 534 * g + 131 * b + 500) / 1000).min(255),
                        ]
                    }
                    "hsl" => {
                        let r = r as f64 / 255.;
                        let g = g as f64 / 255.;
                        let b = b as f64 / 255.;
                        let low = r.min(g).min(b);
                        let high = r.max(g).max(b);
                        let delta = high - low;
                        let mut l = (high + low) / 2.;
                        let (mut s, mut h) = (0., 0.);
                        if delta > 0. {
                            s = delta / (1. - (2. * l - 1.).abs());
                            h = if high == r {
                                60. * ((g - b) / delta % 6.)
                            } else if high == g {
                                60. * ((b - r) / delta + 2.)
                            } else {
                                60. * ((r - g) / delta + 4.)
                            };
                        }
                        h = (h + hue + 720.) % 360.;
                        s = (s * saturation / 100.).clamp(0., 1.);
                        l = if lightness >= 0. {
                            l + (1. - l) * lightness / 100.
                        } else {
                            l * (1. + lightness / 100.)
                        };
                        let chroma = (1. - (2. * l - 1.).abs()) * s;
                        let q = chroma * (1. - ((h / 60.) % 2. - 1.).abs());
                        let m = l - chroma / 2.;
                        let values = if h < 60. {
                            [chroma, q, 0.]
                        } else if h < 120. {
                            [q, chroma, 0.]
                        } else if h < 180. {
                            [0., chroma, q]
                        } else if h < 240. {
                            [0., q, chroma]
                        } else if h < 300. {
                            [q, 0., chroma]
                        } else {
                            [chroma, 0., q]
                        };
                        rgb = values.map(|n| byte((n + m) * 255.));
                    }
                    "curve" if channel == 4 => {
                        let old = (299 * r + 587 * g + 114 * b + 500) / 1000;
                        let val = maps[0][old as usize];
                        rgb = if old == 0 {
                            [val; 3]
                        } else {
                            rgb.map(|n| ((n * val + old / 2) / old).min(255))
                        };
                    }
                    _ => {
                        for (c, n) in rgb.iter_mut().enumerate() {
                            *n = maps[c][*n as usize];
                        }
                    }
                }
                if kind == "curves" {
                    let old = (299 * rgb[0] + 587 * rgb[1] + 114 * rgb[2] + 500) / 1000;
                    let val = luminosity[old as usize];
                    if val != old {
                        rgb = if old == 0 {
                            [val; 3]
                        } else {
                            rgb.map(|n| ((n * val + old / 2) / old).min(255))
                        };
                    }
                }
                pixels.set(
                    x,
                    y,
                    (p & 0xff000000) | (rgb[0] << 16) | (rgb[1] << 8) | rgb[2],
                );
            }
        }
        self.mark_all();
        self.end();
        Ok(())
    }
}
