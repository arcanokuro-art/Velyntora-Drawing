pub mod document;
pub mod pixels;
pub mod project;
use document::Document;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    ffi::{c_char, CStr, CString},
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{Mutex, OnceLock},
};
struct Registry {
    next: u64,
    docs: HashMap<u64, Document>,
}
fn registry() -> &'static Mutex<Registry> {
    static R: OnceLock<Mutex<Registry>> = OnceLock::new();
    R.get_or_init(|| {
        Mutex::new(Registry {
            next: 1,
            docs: HashMap::new(),
        })
    })
}
fn number(v: &Value, k: &str, default: f32) -> f32 {
    v[k].as_f64().map(|v| v as f32).unwrap_or(default)
}
fn call(v: Value) -> Result<Value, String> {
    let mut r = registry().lock().map_err(|_| "Motor no disponible")?;
    let op = v["op"].as_str().ok_or("Falta operación")?;
    if op == "new" {
        if r.docs.len() >= 8 {
            return Err("Cierra un documento antes de crear otro".into());
        }
        let d = Document::new(
            number(&v, "width", 1200.) as usize,
            number(&v, "height", 900.) as usize,
        )?;
        let h = r.next;
        r.next += 1;
        r.docs.insert(h, d);
        return Ok(json!({"handle":h}));
    }
    let h = v["handle"].as_u64().ok_or("Falta documento")?;
    if op == "close" {
        r.docs.remove(&h);
        return Ok(json!({}));
    }
    let d = r.docs.get_mut(&h).ok_or("Documento cerrado")?;
    match op {
        "info" => {}
        "begin" => d.begin(),
        "end" => d.end(),
        "cancel" => d.cancel(),
        "undo" => d.undo(),
        "redo" => d.redo(),
        "stroke" => d.stroke(
            number(&v, "x0", 0.),
            number(&v, "y0", 0.),
            number(&v, "x1", 0.),
            number(&v, "y1", 0.),
            number(&v, "size", 8.),
            v["color"].as_u64().unwrap_or(0xff000000) as u32,
            number(&v, "opacity", 1.),
            v["eraser"].as_bool().unwrap_or(false),
            v["hard"].as_bool().unwrap_or(false),
        )?,
        "shape" => {
            let x0 = number(&v, "x0", 0.);
            let y0 = number(&v, "y0", 0.);
            let x1 = number(&v, "x1", 0.);
            let y1 = number(&v, "y1", 0.);
            let size = number(&v, "size", 8.);
            let color = v["color"].as_u64().unwrap_or(0xff000000) as u32;
            let opacity = number(&v, "opacity", 1.);
            if ![x0, y0, x1, y1, size, opacity]
                .iter()
                .all(|n| n.is_finite())
            {
                return Err("Geometría inválida".into());
            }
            d.begin();
            match v["kind"].as_str().unwrap_or("") {
                "Línea" => d.stroke(x0, y0, x1, y1, size, color, opacity, false, false)?,
                "Rectángulo" => {
                    for (a, b, c, e) in [
                        (x0, y0, x1, y0),
                        (x1, y0, x1, y1),
                        (x1, y1, x0, y1),
                        (x0, y1, x0, y0),
                    ] {
                        d.stroke(a, b, c, e, size, color, opacity, false, false)?;
                    }
                }
                "Elipse" => {
                    let cx = (x0 + x1) / 2.;
                    let cy = (y0 + y1) / 2.;
                    let rx = (x1 - x0).abs() / 2.;
                    let ry = (y1 - y0).abs() / 2.;
                    let count = ((rx + ry) * 2.).clamp(24., 4096.) as usize;
                    let mut old = (cx + rx, cy);
                    for i in 1..=count {
                        let a = i as f32 / count as f32 * std::f32::consts::TAU;
                        let p = (cx + rx * a.cos(), cy + ry * a.sin());
                        d.stroke(old.0, old.1, p.0, p.1, size, color, opacity, false, false)?;
                        old = p;
                    }
                }
                "Degradado" => {
                    let dx = x1 - x0;
                    let dy = y1 - y0;
                    let len = dx * dx + dy * dy;
                    let l = &mut d.state.layers[d.state.active];
                    l.extras.clear();
                    for y in 0..d.height {
                        for x in 0..d.width {
                            let t = if len > 0. {
                                ((x as f32 - x0) * dx + (y as f32 - y0) * dy) / len
                            } else {
                                0.
                            }
                            .clamp(0., 1.);
                            let old = l.pixels.get(x, y);
                            l.pixels.set(
                                x,
                                y,
                                crate::pixels::composite(color, old, opacity * (1. - t), 0),
                            );
                        }
                    }
                }
                _ => {
                    d.cancel();
                    return Err("Figura todavía no migrada".into());
                }
            }
            d.end();
        }
        "bucket" => {
            d.begin();
            d.bucket(
                number(&v, "x", 0.) as usize,
                number(&v, "y", 0.) as usize,
                v["color"].as_u64().unwrap_or(0xff000000) as u32,
                number(&v, "tolerance", 0.).clamp(0., 255.) as u32,
            )?;
            d.end();
        }
        "pick" => {
            return Ok(
                json!({"color":d.pixel(number(&v,"x",0.) as usize,number(&v,"y",0.) as usize)}),
            )
        }
        "layer" => d.layer_command(
            v["action"].as_str().unwrap_or(""),
            v["index"].as_u64().unwrap_or(d.state.active as u64) as usize,
            &v["value"],
        )?,
        _ => return Err("Operación todavía no migrada".into()),
    }
    Ok(d.info())
}
/// Requests and returned strings are UTF-8. Caller owns input; free response once.
/// # Safety
/// `request` must point to a valid NUL-terminated UTF-8 C string for this call.
#[no_mangle]
pub unsafe extern "C" fn vly_call(request: *const c_char) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        if request.is_null() {
            return Err("Solicitud vacía".to_string());
        }
        let s = unsafe { CStr::from_ptr(request) }
            .to_str()
            .map_err(|_| "UTF-8 inválido")?;
        let v = serde_json::from_str(s).map_err(|_| "JSON inválido")?;
        call(v)
    }));
    let value = match result {
        Ok(Ok(data)) => json!({"ok":true,"data":data}),
        Ok(Err(e)) => json!({"ok":false,"error":e}),
        Err(_) => json!({"ok":false,"error":"Error interno del motor"}),
    };
    CString::new(value.to_string())
        .expect("JSON contains no NUL")
        .into_raw()
}
/// # Safety
/// `p` must be a response returned by vly_call, not freed previously.
#[no_mangle]
pub unsafe extern "C" fn vly_free(p: *mut c_char) {
    if !p.is_null() {
        drop(unsafe { CString::from_raw(p) });
    }
}
/// # Safety
/// `out` must have capacity for `len` writable bytes. Exact RGBA size is required.
#[no_mangle]
pub unsafe extern "C" fn vly_render(h: u64, out: *mut u8, len: usize) -> u64 {
    if out.is_null() {
        return 0;
    }
    let Ok(r) = registry().lock() else {
        return 0;
    };
    let Some(d) = r.docs.get(&h) else {
        return 0;
    };
    if len != d.width * d.height * 4 {
        return 0;
    }
    d.rgba(unsafe { std::slice::from_raw_parts_mut(out, len) });
    d.revision
}
/// # Safety
/// Input must contain `len` readable bytes. It is borrowed only during this call.
#[no_mangle]
pub unsafe extern "C" fn vly_load(data: *const u8, len: usize) -> u64 {
    if data.is_null() || len > 512 * 1024 * 1024 {
        return 0;
    }
    let Ok(d) = project::decode(unsafe { std::slice::from_raw_parts(data, len) }) else {
        return 0;
    };
    let Ok(mut r) = registry().lock() else {
        return 0;
    };
    if r.docs.len() >= 8 {
        return 0;
    }
    let h = r.next;
    r.next += 1;
    r.docs.insert(h, d);
    h
}
/// # Safety
/// `out` is null for sizing, otherwise points to `len` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn vly_save(h: u64, out: *mut u8, len: usize) -> usize {
    let Ok(r) = registry().lock() else {
        return 0;
    };
    let Some(d) = r.docs.get(&h) else {
        return 0;
    };
    let raster = d.width * d.height * 4;
    let total = 24usize.saturating_add(
        d.state
            .layers
            .iter()
            .map(|l| {
                raster
                    .saturating_add(l.name.len())
                    .saturating_add(l.extras.len())
                    .saturating_add(24)
            })
            .sum::<usize>(),
    );
    if total > 512 * 1024 * 1024 {
        return 0;
    }
    let data = project::encode(d);
    if !out.is_null() && len >= data.len() {
        unsafe {
            std::ptr::copy_nonoverlapping(data.as_ptr(), out, data.len());
        }
    }
    data.len()
}
/// # Safety
/// `data` contains exactly width * height * 4 readable RGBA bytes.
#[no_mangle]
pub unsafe extern "C" fn vly_import(h: u64, data: *const u8, len: usize) -> i32 {
    if data.is_null() {
        return 0;
    }
    let Ok(mut r) = registry().lock() else {
        return 0;
    };
    let Some(d) = r.docs.get_mut(&h) else {
        return 0;
    };
    if len != d.width * d.height * 4 {
        return 0;
    }
    d.begin();
    let layer = &mut d.state.layers[d.state.active];
    layer.extras.clear();
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    for (i, c) in bytes.chunks_exact(4).enumerate() {
        let p = ((c[3] as u32) << 24) | ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32;
        layer.pixels.set(i % d.width, i / d.width, p);
    }
    d.end();
    1
}
/// Preview rasterization is bounded to viewport pixels rather than full 6000² frames.
/// # Safety
/// `out` has room for width * height * 4 writable bytes; dimensions <= 2048.
#[no_mangle]
pub unsafe extern "C" fn vly_preview(h: u64, out: *mut u8, width: usize, height: usize) -> u64 {
    if out.is_null() || width == 0 || height == 0 || width > 2048 || height > 2048 {
        return 0;
    }
    let Ok(r) = registry().lock() else {
        return 0;
    };
    let Some(d) = r.docs.get(&h) else {
        return 0;
    };
    let output = unsafe { std::slice::from_raw_parts_mut(out, width * height * 4) };
    for (i, p) in output.chunks_exact_mut(4).enumerate() {
        let x = (i % width) * d.width / width;
        let y = (i / width) * d.height / height;
        let c = d.pixel(x, y);
        p.copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8]);
    }
    d.revision
}
