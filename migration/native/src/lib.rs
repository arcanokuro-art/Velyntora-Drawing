pub mod adjustments;
pub mod advanced_effects;
pub mod ai;
pub mod background;
pub mod brush;
pub mod codecs;
pub mod curve;
pub mod dimensions;
pub mod document;
pub mod editing;
pub mod effects;
pub mod history;
pub mod image_containers;
pub mod legacy_raster;
pub mod objects;
pub mod openraster;
pub mod pixels;
pub mod pnm;
pub mod project;
pub mod recovery;
pub mod resources;
pub mod selection;
pub mod svg;
pub mod vector;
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
impl Registry {
    fn resident_bytes(&self) -> u64 {
        let mut seen = std::collections::HashSet::new();
        self.docs
            .values()
            .map(|d| d.account_memory(&mut seen))
            .sum::<u64>()
            + ai::account_memory(&mut seen)
            + resources::background()
    }
    fn admit(&self, extra: u64) -> Result<(), String> {
        resources::within(self.resident_bytes(), extra, resources::LIMIT)
    }
}
thread_local! { static LAST_ERROR: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) }; }
fn clear_error() {
    LAST_ERROR.with(|e| e.borrow_mut().clear());
}
fn ffi_admit(r: &Registry, extra: u64) -> bool {
    match r.admit(extra) {
        Ok(()) => true,
        Err(error) => {
            LAST_ERROR.with(|e| *e.borrow_mut() = error);
            false
        }
    }
}
/// Read this thread's detailed native error. Free the returned text with vly_free.
#[no_mangle]
pub extern "C" fn vly_last_error() -> *mut c_char {
    LAST_ERROR.with(|e| {
        CString::new(e.borrow().as_str())
            .unwrap_or_default()
            .into_raw()
    })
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
    if op == "memory_info" {
        return Ok(
            json!({"resident_bytes":r.resident_bytes(),"background_bytes":resources::background(),"budget_bytes":resources::LIMIT}),
        );
    }
    if op == "new" {
        r.admit(resources::MIB)?;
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
    if op == "checkpoint_status" {
        return Ok(
            json!({"done":recovery::status(v["job"].as_u64().ok_or("Falta tarea de recuperación")?)?}),
        );
    }
    if op == "recover" {
        if r.docs.len() >= 8 {
            return Err("Cierra un documento antes de recuperar otro".into());
        }
        let path =
            std::path::Path::new(v["path"].as_str().ok_or("Falta la copia de recuperación")?);
        let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
        r.admit(size.saturating_mul(3).saturating_add(40 * resources::MIB))?;
        let (d, title) = recovery::restore(path)?;
        let h = r.next;
        r.next += 1;
        r.docs.insert(h, d);
        return Ok(json!({"handle":h,"title":title}));
    }
    let h = v["handle"].as_u64().ok_or("Falta documento")?;
    if op == "close" {
        ai::cancel(h);
        r.docs.remove(&h);
        return Ok(json!({}));
    }
    let estimate = resources::operation(r.docs.get(&h).ok_or("Documento cerrado")?, op, &v);
    if estimate > 0 {
        if op == "ai_preflight" || (op == "ai_start" && v["task"] == "background") {
            resources::within(r.resident_bytes(),estimate,resources::BIREFNET_LIMIT)?;
        } else { r.admit(estimate)?; }
    }
    let d = r.docs.get_mut(&h).ok_or("Documento cerrado")?;
    match op {
        "layer_thumbnail" => {
            let index = v["index"].as_u64().unwrap_or(d.state.active as u64) as usize;
            let layer = d.state.layers.get(index).ok_or("Capa inexistente")?;
            let side = v["side"].as_u64().unwrap_or(48).clamp(8, 64) as usize;
            let w = side;
            let h = ((side * d.height) / d.width).clamp(1, side);
            let w = ((h * d.width) / d.height).clamp(1, side).min(w);
            let mut pixels = Vec::with_capacity(w * h);
            for y in 0..h {
                for x in 0..w {
                    pixels.push(layer.pixels.get(x * d.width / w, y * d.height / h));
                }
            }
            return Ok(json!({"width":w,"height":h,"pixels":pixels,"revision":d.revision}));
        }
        "ai_preflight" => { resources::birefnet_check(resources::birefnet_workspace(d))?; return Ok(json!({"ready":true})); },
        "ai_model_check" => return Ok(json!({"valid":background::check_model(std::path::Path::new(v["model"].as_str().unwrap_or(""))).is_ok()})),
        "ai_start" => return Ok(json!({"job":ai::start(h,d,&v)?})),
        "ai_status" => return ai::status(h, v["job"].as_u64().ok_or("Falta tarea")?),
        "ai_cancel" => ai::cancel(h),
        "ai_apply" => ai::apply(h, v["job"].as_u64().ok_or("Falta tarea")?, d)?,
        "advanced_effect" => d.advanced_effect(v["family"].as_str().unwrap_or(""), &v)?,
        "resize_image" => d.resize_image(
            v["width"].as_u64().unwrap_or(0) as usize,
            v["height"].as_u64().unwrap_or(0) as usize,
            v["method"].as_str().unwrap_or("bilinear"),
        )?,
        "resize_canvas" => d.resize_canvas(
            v["width"].as_u64().unwrap_or(0) as usize,
            v["height"].as_u64().unwrap_or(0) as usize,
            v["anchor"].as_u64().unwrap_or(4) as usize,
        )?,
        "crop_selection" => d.crop_selection()?,
        "crop_rect" => d.crop_rect(
            v["left"].as_u64().ok_or("Límite de recorte inválido")? as usize,
            v["top"].as_u64().ok_or("Límite de recorte inválido")? as usize,
            v["right"].as_u64().ok_or("Límite de recorte inválido")? as usize,
            v["bottom"].as_u64().ok_or("Límite de recorte inválido")? as usize,
        )?,
        "effect" => d.effect(
            v["kind"].as_u64().unwrap_or(99) as u32,
            number(&v, "amount", 10.) as i32,
        )?,
        "adjust" => d.adjust(v["kind"].as_str().unwrap_or(""), &v)?,
        "object_info" => return Ok(json!({"object":d.object_info()})),
        "rasterize_object" => d.rasterize_object(),
        "checkpoint" => {
            let job = recovery::start(
                d,
                std::path::PathBuf::from(
                    v["path"].as_str().ok_or("Falta destino de recuperación")?,
                ),
                v["title"].as_str().unwrap_or("Sin título").to_owned(),
            )?;
            return Ok(json!({"job":job}));
        }
        "configure_history" => d.configure_history(
            std::path::PathBuf::from(v["path"].as_str().ok_or("Falta directorio de historial")?),
            v["bytes"].as_u64().unwrap_or(256 * 1024 * 1024),
        )?,
        "history_budget" => {
            d.set_history_budget(v["bytes"].as_u64().unwrap_or(128 * 1024 * 1024) as usize)
        }
        "print_layout" => {
            let w = v["page_width"].as_f64().ok_or("Falta ancho de papel")?;
            let h = v["page_height"].as_f64().ok_or("Falta alto de papel")?;
            let margin = v["margin"].as_f64().unwrap_or(18.);
            if ![w, h, margin].iter().all(|n| n.is_finite())
                || !(72. ..=14400.).contains(&w)
                || !(72. ..=14400.).contains(&h)
                || margin < 0.
                || margin * 2. >= w.min(h)
            {
                return Err("Tamaño de impresión inválido".into());
            }
            d.print_page = Some([w, h, margin]);
            d.encoded_export = None;
        }
        "discard_export" => d.encoded_export = None,
        "info" => {}
        "begin" => d.begin(),
        "end" => d.end(),
        "cancel" => d.cancel(),
        "undo" => d.try_undo()?,
        "redo" => d.try_redo()?,
        "brush_catalogue" => return Ok(d.brush_catalogue()),
        "brush_configure" => d.brush.configure(v["id"].as_u64().unwrap_or(0) as u32)?,
        "tip_stroke" => d.tip_stroke(
            number(&v, "x0", 0.),
            number(&v, "y0", 0.),
            number(&v, "x1", 0.),
            number(&v, "y1", 0.),
            number(&v, "size", 8.),
            v["color"].as_u64().unwrap_or(0xff000000) as u32,
            number(&v, "opacity", 1.),
            number(&v, "pressure", 1.),
        )?,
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
                "Degradado" => {
                    let dx = x1 - x0;
                    let dy = y1 - y0;
                    let len = dx * dx + dy * dy;
                    let mask = d.state.selection.clone();
                    let l = &mut d.state.layers[d.state.active];
                    l.extras = std::sync::Arc::new(vec![]);
                    for y in 0..d.height {
                        for x in 0..d.width {
                            if mask.as_ref().is_some_and(|m| !m.get(x, y)) {
                                continue;
                            }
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
                    let points: Vec<[f32; 2]> =
                        serde_json::from_value(v["points"].clone()).unwrap_or_default();
                    d.draw_shape(
                        v["kind"].as_str().unwrap_or(""),
                        x0,
                        y0,
                        x1,
                        y1,
                        size,
                        color,
                        opacity,
                        &points,
                    )?;
                }
            }
            d.mark_all();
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
        "curve" => d.curve_action(
            v["action"].as_str().unwrap_or(""),
            number(&v, "x", 0.),
            number(&v, "y", 0.),
            number(&v, "radius", 12.),
            number(&v, "value", 0.),
            v["color"].as_u64().unwrap_or(0xff000000) as u32,
            number(&v, "size", 8.),
            number(&v, "opacity", 1.),
        )?,
        "selection" => {
            let points: Vec<[f32; 2]> =
                serde_json::from_value(v["points"].clone()).unwrap_or_default();
            d.select_region(
                v["kind"].as_str().unwrap_or("rectangle"),
                &points,
                v["mode"].as_str().unwrap_or("replace"),
                number(&v, "tolerance", 0.).clamp(0., 255.) as u32,
            )?;
        }
        "selection_outline" => return Ok(json!({"lines":d.selection_outline()})),
        "delete" => d.delete_selected(),
        "copy" => d.copy_selection()?,
        "cut" => {
            d.copy_selection()?;
            d.delete_selected();
        }
        "paste" => d.paste_clipboard(number(&v, "x", 10.) as i32, number(&v, "y", 10.) as i32)?,
        "move_preview" => d.preview_move(
            number(&v, "dx", 0.) as i32,
            number(&v, "dy", 0.) as i32,
            v["pixels"].as_bool().unwrap_or(true),
        )?,
        "move" => d.move_selected(
            number(&v, "dx", 0.) as i32,
            number(&v, "dy", 0.) as i32,
            v["pixels"].as_bool().unwrap_or(true),
        )?,
        "sampled_stroke" => d.sampled_stroke(
            number(&v, "x0", 0.),
            number(&v, "y0", 0.),
            number(&v, "x1", 0.),
            number(&v, "y1", 0.),
            number(&v, "size", 8.),
            v["color"].as_u64().unwrap_or(0xff000000) as u32,
            number(&v, "opacity", 1.),
            v["clone"].as_bool().unwrap_or(false),
            number(&v, "dx", 0.) as i32,
            number(&v, "dy", 0.) as i32,
            number(&v, "tolerance", 0.).clamp(0., 255.) as u32,
        )?,
        "transform" => d.transform_active(v["kind"].as_str().unwrap_or(""))?,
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
    clear_error();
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
    clear_error();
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
    clear_error();
    if data.is_null() || len > 512 * 1024 * 1024 {
        return 0;
    }
    let Ok(mut r) = registry().lock() else {
        return 0;
    };
    if r.docs.len() >= 8 {
        return 0;
    }
    let input = unsafe { std::slice::from_raw_parts(data, len) };
    let is_ora = input.starts_with(b"PK\x03\x04");
    let extra = (len as u64).saturating_mul(2).saturating_add(if is_ora {
        256 * resources::MIB
    } else {
        32 * resources::MIB
    });
    if !ffi_admit(&r, extra) {
        return 0;
    }
    let decoded = if is_ora {
        openraster::decode(input)
    } else {
        project::decode(input)
    };
    let Ok(d) = decoded else { return 0 };
    let h = r.next;
    r.next += 1;
    r.docs.insert(h, d);
    h
}
/// # Safety
/// `out` is null for sizing, otherwise points to `len` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn vly_save(h: u64, out: *mut u8, len: usize) -> usize {
    clear_error();
    let Ok(r) = registry().lock() else {
        return 0;
    };
    let Some(d) = r.docs.get(&h) else {
        return 0;
    };
    let total = project::encoded_size(d);
    if total > 512 * 1024 * 1024 {
        return 0;
    }
    // Size queries never encode. Stream directly into the caller's buffer,
    // avoiding a second full serialized project allocation inside Rust.
    if out.is_null() {
        return total;
    }
    if len < total {
        return 0;
    }
    let output = unsafe { std::slice::from_raw_parts_mut(out, total) };
    if project::write_to(d, &mut std::io::Cursor::new(output)).is_err() {
        return 0;
    }
    total
}
/// # Safety
/// `data` contains exactly width * height * 4 readable RGBA bytes.
#[no_mangle]
pub unsafe extern "C" fn vly_import(h: u64, data: *const u8, len: usize) -> i32 {
    clear_error();
    if data.is_null() {
        return 0;
    }
    let Ok(mut r) = registry().lock() else {
        return 0;
    };
    let Some(doc) = r.docs.get(&h) else { return 0 };
    if !ffi_admit(
        &r,
        resources::tiled(doc.width, doc.height) + 4 * resources::MIB,
    ) {
        return 0;
    }
    let Some(d) = r.docs.get_mut(&h) else {
        return 0;
    };
    if len != d.width * d.height * 4 {
        return 0;
    }
    d.begin();
    let layer = &mut d.state.layers[d.state.active];
    layer.extras = std::sync::Arc::new(vec![]);
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    for (i, c) in bytes.chunks_exact(4).enumerate() {
        let p = ((c[3] as u32) << 24) | ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32;
        layer.pixels.set(i % d.width, i / d.width, p);
    }
    d.mark_all();
    d.end();
    1
}
/// Preview rasterization is bounded to viewport pixels rather than full 6000² frames.
/// # Safety
/// `out` has room for width * height * 4 writable bytes; dimensions <= 2048.
#[no_mangle]
pub unsafe extern "C" fn vly_preview(h: u64, out: *mut u8, width: usize, height: usize) -> u64 {
    clear_error();
    if out.is_null() || width == 0 || height == 0 || width > 2048 || height > 2048 {
        return 0;
    }
    let Ok(mut r) = registry().lock() else {
        return 0;
    };
    let Some(doc) = r.docs.get(&h) else { return 0 };
    let extra = doc.preview_allocation(width, height);
    if extra > 0 && !ffi_admit(&r, extra + resources::MIB) {
        return 0;
    }
    let Some(d) = r.docs.get_mut(&h) else {
        return 0;
    };
    let output = unsafe { std::slice::from_raw_parts_mut(out, width * height * 4) };
    d.preview_rgba(output, width, height);
    d.revision
}

/// Apply an object packet as one undoable edit.
/// # Safety
/// `data` points to `len` readable bytes for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn vly_object_apply(h: u64, data: *const u8, len: usize) -> i32 {
    clear_error();
    if data.is_null() || len > 512 * 1024 * 1024 {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let Ok(mut r) = registry().lock() else {
            return 0;
        };
        let Some(doc) = r.docs.get(&h) else { return 0 };
        if !ffi_admit(
            &r,
            resources::tiled(doc.width, doc.height)
                + (len as u64).saturating_mul(2)
                + 8 * resources::MIB,
        ) {
            return 0;
        }
        let Some(d) = r.docs.get_mut(&h) else {
            return 0;
        };
        let bytes = unsafe { std::slice::from_raw_parts(data, len) };
        i32::from(d.apply_object_packet(bytes).is_ok())
    }))
    .unwrap_or(0)
}
/// Copy the original encoded image or text glyph cache; a null output queries size.
/// # Safety
/// If nonnull, `out` must have `len` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn vly_object_source(
    h: u64,
    index: usize,
    out: *mut u8,
    len: usize,
) -> usize {
    clear_error();
    let Ok(r) = registry().lock() else {
        return 0;
    };
    let Some(d) = r.docs.get(&h) else {
        return 0;
    };
    let Ok(source) = d.object_source(index) else {
        return 0;
    };
    if !out.is_null() && len >= source.len() {
        unsafe {
            std::ptr::copy_nonoverlapping(source.as_ptr(), out, source.len());
        }
    }
    source.len()
}

/// Read an encoded raster into a new retained image document. Hint 4 enables TGA.
/// # Safety
/// `data` contains `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn vly_load_image(data: *const u8, len: usize, hint: i32) -> u64 {
    clear_error();
    if data.is_null() || len > 256 * 1024 * 1024 {
        return 0;
    }
    let Ok(mut r) = registry().lock() else {
        return 0;
    };
    if r.docs.len() >= 8 || !ffi_admit(&r, 320 * resources::MIB + (len as u64) * 2) {
        return 0;
    }
    let input = unsafe { std::slice::from_raw_parts(data, len) };
    let Ok(d) = codecs::open_image(
        input,
        if hint == 4 {
            Some(image::ImageFormat::Tga)
        } else {
            None
        },
    ) else {
        return 0;
    };
    let h = r.next;
    r.next += 1;
    r.docs.insert(h, d);
    h
}
/// Two-phase export: null output encodes once; a successful copy consumes it.
/// # Safety
/// If nonnull, `out` points to `len` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn vly_export(h: u64, kind: u32, out: *mut u8, len: usize) -> usize {
    clear_error();
    let Ok(mut r) = registry().lock() else {
        return 0;
    };
    if out.is_null() {
        let Some(doc) = r.docs.get_mut(&h) else {
            return 0;
        };
        doc.encoded_export = None;
        let extra = resources::tiled(doc.width, doc.height) * 3
            + 64 * resources::MIB
            + if kind == 8 {
                doc.state_resident_bytes() * 2
            } else {
                0
            };
        if !ffi_admit(&r, extra) {
            return 0;
        }
    }
    let Some(d) = r.docs.get_mut(&h) else {
        return 0;
    };
    if out.is_null() {
        d.encoded_export = None;
        let Ok(bytes) = codecs::export(d, kind) else {
            return 0;
        };
        if bytes.len() > 512 * 1024 * 1024 {
            return 0;
        }
        let n = bytes.len();
        d.encoded_export = Some((kind, bytes));
        return n;
    }
    let Some((format, bytes)) = &d.encoded_export else {
        return 0;
    };
    if *format != kind || len < bytes.len() {
        return 0;
    }
    let n = bytes.len();
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, n);
    }
    d.encoded_export = None;
    n
}
/// Isolated active-layer preview; unrelated layers never conceal transparency.
/// # Safety
/// `out` has width * height * 4 writable bytes; each dimension <= 1536.
#[no_mangle]
pub unsafe extern "C" fn vly_active_layer_preview(h:u64,out:*mut u8,width:usize,height:usize)->u64 {
    clear_error();
    if out.is_null() || width==0 || height==0 || width>1536 || height>1536 { return 0; }
    let Ok(r)=registry().lock() else {return 0};
    let Some(d)=r.docs.get(&h) else {return 0};
    let bytes=unsafe {std::slice::from_raw_parts_mut(out,width*height*4)};
    let source=&d.state.layers[d.state.active].pixels;
    for y in 0..height { for x in 0..width {
        let p=source.get(x*d.width/width,y*d.height/height);
        bytes[(y*width+x)*4..(y*width+x)*4+4].copy_from_slice(&pixels::premultiplied_rgba(p));
    }}
    d.revision
}

/// Preview a completed, unapplied MI-GAN result, bounded to viewport pixels.
/// # Safety
/// `out` has width * height * 4 writable bytes; each dimension <= 1536.
#[no_mangle]
pub unsafe extern "C" fn vly_ai_preview(h: u64, out: *mut u8, width: usize, height: usize) -> u64 {
    clear_error();
    if out.is_null() || width == 0 || height == 0 || width > 1536 || height > 1536 {
        return 0;
    }
    let Ok(r) = registry().lock() else { return 0 };
    let Some(d) = r.docs.get(&h) else { return 0 };
    if ai::preview(
        h,
        d,
        unsafe { std::slice::from_raw_parts_mut(out, width * height * 4) },
        width,
        height,
    ) {
        d.revision
    } else {
        0
    }
}

#[cfg(test)]
mod resource_registry_tests {
    use super::*;
    #[test]
    fn shared_tiles_are_counted_once_across_live_documents() {
        let mut first = Document::new(128, 128).unwrap();
        first.state.layers[0].pixels.set(0, 0, 0xff000000);
        let mut second = Document::new(128, 128).unwrap();
        second.state.layers = first.state.layers.clone();
        let mut seen = std::collections::HashSet::new();
        let one = first.account_memory(&mut seen);
        let shared = second.account_memory(&mut seen);
        assert!(one > 16384);
        assert!(shared < 4096);
        let mut r = Registry {
            next: 3,
            docs: HashMap::new(),
        };
        r.docs.insert(1, first);
        r.docs.insert(2, second);
        assert!(resources::within(r.resident_bytes(), 0, 8192).is_err());
        assert_eq!(r.docs[&1].pixel(0, 0), 0xff000000);
    }
    #[test]
    fn ffi_save_sizes_without_allocating_and_streams_identical_bytes() {
        let empty = Registry {
            next: 1,
            docs: HashMap::new(),
        };
        assert!(!ffi_admit(&empty, resources::LIMIT + 1));
        let message = vly_last_error();
        assert!(unsafe { CStr::from_ptr(message) }
            .to_str()
            .unwrap()
            .contains("memoria"));
        unsafe { vly_free(message) };
        let request = CString::new(r#"{"op":"new","width":16,"height":12}"#).unwrap();
        let response = unsafe { vly_call(request.as_ptr()) };
        let data: Value =
            serde_json::from_str(unsafe { CStr::from_ptr(response) }.to_str().unwrap()).unwrap();
        unsafe { vly_free(response) };
        let h = data["data"]["handle"].as_u64().unwrap();
        let message = vly_last_error();
        assert!(unsafe { CStr::from_ptr(message) }.to_bytes().is_empty());
        unsafe { vly_free(message) };
        let n = unsafe { vly_save(h, std::ptr::null_mut(), 0) };
        let mut bytes = vec![0; n];
        assert_eq!(unsafe { vly_save(h, bytes.as_mut_ptr(), n - 1) }, 0);
        assert_eq!(unsafe { vly_save(h, bytes.as_mut_ptr(), n) }, n);
        let d = project::decode(&bytes).unwrap();
        assert_eq!((d.width, d.height), (16, 12));
        assert_eq!(project::encode(&d), bytes);
        call(json!({"op":"close","handle":h})).unwrap();
    }
}
