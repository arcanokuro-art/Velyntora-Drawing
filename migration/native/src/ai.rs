//! Offline MI-GAN and background removal. Inference owns COW snapshots, never a live document pointer.
use crate::{
    document::Document,
    pixels::{composite, premultiplied_rgba, Pixels},
    selection::Selection,
};
use ort::{
    session::{RunOptions, Session},
    value::Tensor,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, OnceLock,
    },
};
pub const MODEL_SHA: &str = "6f1f3530a1a2324b19752018ce756088b07973cda8d7d890034ace5c8a48c40b";
struct Job {
    id: u64,
    handle: u64,
    revision: u64,
    active: usize,
    width: usize,
    height: usize,
    cancel: Arc<AtomicBool>,
    run: Option<Arc<RunOptions>>,
    done: bool,
    error: Option<String>,
    result: Option<Pixels>,
    background: bool,
}
fn jobs() -> &'static Mutex<Option<Job>> {
    static J: OnceLock<Mutex<Option<Job>>> = OnceLock::new();
    J.get_or_init(|| Mutex::new(None))
}
fn check_model(path: &Path) -> Result<(), String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("No se puede abrir MI-GAN: {e}"))?;
    if f.metadata().map_err(|e| e.to_string())?.len() != 28_079_181 {
        return Err("Tamaño de modelo MI-GAN inválido".into());
    }
    let mut h = Sha256::new();
    let mut b = [0; 65536];
    loop {
        let n = f.read(&mut b).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
    }
    if format!("{:x}", h.finalize()) != MODEL_SHA {
        return Err("El modelo MI-GAN no pasó la verificación SHA-256".into());
    }
    Ok(())
}
fn runtime(_path: &str) -> Result<(), String> {
    static INIT: OnceLock<Result<(), String>> = OnceLock::new();
    INIT.get_or_init(|| {
        #[cfg(not(target_os = "ios"))]
        {
            ort::init_from(_path)
                .map_err(|e| e.to_string())?
                .with_name("Velyntora MI-GAN")
                .commit();
        }
        #[cfg(target_os = "ios")]
        unsafe {
            extern "C" {
                fn OrtGetApiBase() -> *const ort::sys::OrtApiBase;
            }
            let base = OrtGetApiBase();
            if base.is_null() {
                return Err("ONNX Runtime no disponible".into());
            }
            let api = ((*base).GetApi)(ort::sys::ORT_API_VERSION);
            if api.is_null() {
                return Err("ONNX Runtime incompatible".into());
            }
            ort::set_api(std::ptr::read(api));
            ort::init().with_name("Velyntora MI-GAN").commit();
        }
        Ok(())
    })
    .clone()
}
/// Fixed-size input admission bounds RGB/mask/output allocations. Large documents
/// use a context crop around the removal region, without resampling their pixels.
pub fn mask(d: &Document, strokes: &Value) -> Result<Selection, String> {
    let strokes = strokes.as_array().ok_or("Faltan trazos de máscara")?;
    if strokes.len() > 4096 {
        return Err("Demasiados trazos de máscara".into());
    }
    let mut m = Selection::empty(d.width, d.height);
    let mut points = 0;
    let mut work = 0usize;
    for stroke in strokes {
        let size = stroke["size"].as_f64().unwrap_or(32.) as f32;
        if !size.is_finite() || !(1. ..=512.).contains(&size) {
            return Err("Tamaño de máscara inválido".into());
        }
        let ps = stroke["points"].as_array().ok_or("Trazo inválido")?;
        points += ps.len();
        if points > 65536 {
            return Err("Demasiados puntos de máscara".into());
        }
        let mut previous = None;
        for p in ps {
            let x = p[0].as_f64().ok_or("Punto inválido")? as f32;
            let y = p[1].as_f64().ok_or("Punto inválido")? as f32;
            if !x.is_finite() || !y.is_finite() || x.abs() > 12000. || y.abs() > 12000. {
                return Err("Punto de máscara inválido".into());
            }
            let (ax, ay) = previous.unwrap_or((x, y));
            let dx = x - ax;
            let dy = y - ay;
            let r = size / 2.;
            let len = dx * dx + dy * dy;
            let bx0 = ((ax.min(x) - r).floor().max(0.) as usize).min(d.width);
            let bx1 = ((ax.max(x) + r).ceil().max(0.) as usize).min(d.width);
            let by0 = ((ay.min(y) - r).floor().max(0.) as usize).min(d.height);
            let by1 = ((ay.max(y) + r).ceil().max(0.) as usize).min(d.height);
            work = work.saturating_add((bx1 - bx0) * (by1 - by0));
            if work > 64_000_000 {
                return Err("La máscara tiene demasiados trazos superpuestos. Procesa una zona más pequeña.".into());
            }
            for py in ((ay.min(y) - r).floor().max(0.) as usize)
                ..((ay.max(y) + r).ceil().max(0.) as usize).min(d.height)
            {
                for px in ((ax.min(x) - r).floor().max(0.) as usize)
                    ..((ax.max(x) + r).ceil().max(0.) as usize).min(d.width)
                {
                    let xx = px as f32 + 0.5;
                    let yy = py as f32 + 0.5;
                    let t = if len > 0. {
                        ((xx - ax) * dx + (yy - ay) * dy) / len
                    } else {
                        0.
                    }
                    .clamp(0., 1.);
                    if (xx - ax - t * dx).powi(2) + (yy - ay - t * dy).powi(2) <= r * r
                        && d.state.selection.as_ref().is_none_or(|s| s.get(px, py))
                    {
                        m.set(px, py, true)
                    }
                }
            }
            previous = Some((x, y));
        }
    }
    if m.bounds().is_none() {
        return Err("Marca la zona que quieres eliminar dentro de la selección".into());
    }
    Ok(m)
}
fn region(m: &Selection) -> Result<[usize; 4], String> {
    let [x0, y0, x1, y1] = m.bounds().ok_or("Máscara vacía")?;
    // At least 128 px of context on every available side, minimum 512 crop.
    let pad = 128usize.max((512usize.saturating_sub((x1 - x0).min(y1 - y0))) / 2);
    let b = [
        x0.saturating_sub(pad),
        y0.saturating_sub(pad),
        (x1 + pad).min(m.width),
        (y1 + pad).min(m.height),
    ];
    if (b[2] - b[0]) * (b[3] - b[1]) > 4_000_000 {
        return Err("La zona marcada y su contexto superan cuatro millones de píxeles. Trabaja por zonas más pequeñas.".into());
    }
    Ok(b)
}
pub fn start(handle: u64, d: &Document, v: &Value) -> Result<u64, String> {
    let mut slot = jobs().lock().map_err(|_| "IA no disponible")?;
    if slot.as_ref().is_some_and(|j| !j.done) {
        return Err("Espera a que termine de liberarse la tarea anterior".into());
    }
    let background = v["task"] == "background";
    let (m,bounds) = if background {
        if !d.state.layers[d.state.active].visible {
            return Err("Muestra la capa seleccionada antes de quitar su fondo".into());
        }
        if d.state.layers[d.state.active].pixels.transparent() {
            return Err("La capa está vacía. Abre o selecciona una imagen".into());
        }
        (None,[0,0,d.width,d.height])
    } else {
        let m = mask(d,&v["strokes"])?;
        let bounds = region(&m)?;
        (Some(m),bounds)
    };
    let reservation = if background {
        crate::resources::Reservation::birefnet(crate::resources::birefnet_workspace(d))?
    } else { crate::resources::Reservation::new(crate::resources::ai_workspace(d))? };
    let source = d.state.layers[d.state.active].pixels.clone();
    let model = v["model"].as_str().ok_or("Falta modelo MI-GAN")?.to_owned();
    let lib = v["runtime"].as_str().unwrap_or("").to_owned();
    static ID: AtomicU64 = AtomicU64::new(1);
    let id = ID.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    *slot = Some(Job {
        id,
        handle,
        revision: d.revision,
        active: d.state.active,
        width: d.width,
        height: d.height,
        cancel: cancel.clone(),
        run: None,
        done: false,
        error: None,
        result: None,
        background,
    });
    let spawned = std::thread::Builder::new()
        .name("velyntora-ai".into())
        .spawn(move || {
            let _reservation = reservation;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                infer(id, source, m, bounds, &model, &lib, &cancel, background)
            }))
            .unwrap_or_else(|_| Err("El motor de IA interrumpió la tarea".into()));
            drop(_reservation);
            if let Ok(mut slot) = jobs().lock() {
                if let Some(j) = slot.as_mut().filter(|j| j.id == id) {
                    j.done = true;
                    j.run = None;
                    if !cancel.load(Ordering::Relaxed) {
                        match result {
                            Ok(p) => j.result = Some(p),
                            Err(e) => j.error = Some(e),
                        }
                    }
                }
            }
        });
    if let Err(e) = spawned {
        *slot = None;
        return Err(e.to_string());
    }
    Ok(id)
}
fn infer(
    id: u64,
    source: Pixels,
    m: Option<Selection>,
    b: [usize; 4],
    model: &str,
    lib: &str,
    cancel: &AtomicBool,
    background: bool,
) -> Result<Pixels, String> {
    if background { crate::background::check_model(Path::new(model))?; }
    else { check_model(Path::new(model))?; }
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelado".into());
    }
    runtime(lib)?;
    let mut session = Session::builder()
        .and_then(|s| s.with_intra_threads(2))
        .and_then(|s| s.with_inter_threads(1))
        .and_then(|s| s.with_memory_pattern(false))
        .and_then(|s| {
            s.with_execution_providers([ort::ep::CPU::default()
                .with_arena_allocator(false)
                .build()])
        })
        .and_then(|s| s.with_config_entry("session.intra_op.allow_spinning", "0"))
        .and_then(|s| s.with_config_entry("session.disable_prepacking", if background {"1"} else {"0"}))
        .and_then(|s| s.commit_from_file(model))
        .map_err(|e| format!("{}: {e}",if background {"BiRefNet Lite"} else {"MI-GAN"}))?;
    let run = Arc::new(RunOptions::new().map_err(|e| e.to_string())?);
    {
        let mut slot = jobs().lock().map_err(|_| "IA no disponible")?;
        let j = slot
            .as_mut()
            .filter(|j| j.id == id)
            .ok_or("Tarea descartada")?;
        j.run = Some(run.clone());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelado".into());
    }
    if background { return crate::background::infer(&mut session,source,cancel,&run); }
    let m = m.ok_or("Falta máscara MI-GAN")?;
    let w = b[2] - b[0];
    let h = b[3] - b[1];
    let n = w * h;
    let mut rgb = vec![0u8; n * 3];
    let mut mask = vec![255u8; n];
    let mut removed = 0;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let p = source.get(x + b[0], y + b[1]);
            rgb[i] = (p >> 16) as u8;
            rgb[n + i] = (p >> 8) as u8;
            rgb[2 * n + i] = p as u8;
            if m.get(x + b[0], y + b[1]) {
                mask[i] = 0;
                removed += 1
            }
        }
    }
    if removed == n {
        return Err("Conserva parte del fondo alrededor de la zona marcada".into());
    }
    let image = Tensor::<u8>::from_array(([1, 3, h, w], rgb.into_boxed_slice()))
        .map_err(|e| e.to_string())?;
    let mask = Tensor::<u8>::from_array(([1, 1, h, w], mask.into_boxed_slice()))
        .map_err(|e| e.to_string())?;
    let outputs = session
        .run_with_options(ort::inputs! {"image"=>image,"mask"=>mask}, &run)
        .map_err(|e| format!("MI-GAN: {e}"))?;
    let (shape, out) = outputs[0]
        .try_extract_tensor::<u8>()
        .map_err(|e| e.to_string())?;
    if shape.as_ref() != [1, 3, h as i64, w as i64] || out.len() != 3 * n {
        return Err("Salida MI-GAN incompatible".into());
    }
    let mut result = source;
    for y in 0..h {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelado".into());
        }
        for x in 0..w {
            let xx = x + b[0];
            let yy = y + b[1];
            if m.get(xx, yy) {
                let i = y * w + x;
                let alpha = result.get(xx, yy) & 0xff000000;
                result.set(
                    xx,
                    yy,
                    alpha
                        | ((out[i] as u32) << 16)
                        | ((out[n + i] as u32) << 8)
                        | out[2 * n + i] as u32,
                )
            }
        }
    }
    Ok(result)
}
pub fn status(handle: u64, id: u64) -> Result<Value, String> {
    let slot = jobs().lock().map_err(|_| "IA no disponible")?;
    let j = slot
        .as_ref()
        .filter(|j| j.id == id && j.handle == handle)
        .ok_or("Tarea de IA no disponible")?;
    Ok(
        json!({"done":j.done,"ready":j.result.is_some(),"cancelled":j.cancel.load(Ordering::Relaxed),"error":j.error}),
    )
}
pub fn cancel(handle: u64) {
    if let Ok(mut slot) = jobs().lock() {
        if let Some(j) = slot.as_mut().filter(|j| j.handle == handle) {
            j.cancel.store(true, Ordering::Relaxed);
            j.result = None;
            if let Some(run) = &j.run {
                let _ = run.terminate();
            }
            if j.done {
                *slot = None
            }
        }
    }
}
fn same(j: &Job, d: &Document) -> bool {
    j.revision == d.revision
        && j.active == d.state.active
        && j.width == d.width
        && j.height == d.height
}
pub fn apply(handle: u64, id: u64, d: &mut Document) -> Result<(), String> {
    let mut slot = jobs().lock().map_err(|_| "IA no disponible")?;
    let j = slot
        .as_mut()
        .filter(|j| j.id == id && j.handle == handle)
        .ok_or("Tarea de IA no disponible")?;
    if !same(j, d) {
        return Err("El documento cambió. Genera de nuevo el resultado.".into());
    }
    let pixels = j
        .result
        .take()
        .ok_or("La IA todavía no tiene un resultado")?;
    d.begin();
    d.state.layers[d.state.active].pixels = pixels;
    d.state.layers[d.state.active].extras = Arc::new(vec![]);
    d.mark_all();
    d.end();
    *slot = None;
    Ok(())
}
pub fn preview(handle: u64, d: &Document, out: &mut [u8], w: usize, h: usize) -> bool {
    let Ok(slot) = jobs().lock() else {
        return false;
    };
    let Some(j) = slot.as_ref().filter(|j| j.handle == handle && same(j, d)) else {
        return false;
    };
    let Some(p) = &j.result else { return false };
    for y in 0..h {
        for x in 0..w {
            let xx = x * d.width / w;
            let yy = y * d.height / h;
            if j.background {
                out[(y*w+x)*4..(y*w+x)*4+4].copy_from_slice(&premultiplied_rgba(p.get(xx,yy)));
                continue;
            }
            let mut pixel = 0;
            for (i, l) in d.state.layers.iter().enumerate() {
                if l.visible {
                    pixel = composite(
                        if i == j.active {
                            p.get(xx, yy)
                        } else {
                            l.pixels.get(xx, yy)
                        },
                        pixel,
                        l.opacity,
                        l.mode,
                    )
                }
            }
            out[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&premultiplied_rgba(pixel));
        }
    }
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masks_clip_to_selection_and_reject_invalid() {
        let mut d = Document::new(40, 30).unwrap();
        d.state.selection =
            Some(Selection::shape(40, 30, "rectangle", &[[0., 0.], [10., 30.]]).unwrap());
        let m = mask(&d, &json!([{"size":12,"points":[[9,10],[20,10]]}])).unwrap();
        assert!(m.get(9, 10));
        assert!(!m.get(10, 10));
        assert!(mask(&d, &json!([{"size":0,"points":[[0,0]]}])).is_err());
        assert!(mask(&d, &json!([])).is_err());
    }
    #[test]
    fn bounds_limit_workspace() {
        let mut m = Selection::empty(6000, 6000);
        m.set(3000, 3000, true);
        let b = region(&m).unwrap();
        assert!((b[2] - b[0]) * (b[3] - b[1]) <= 4_000_000);
        m.set(0, 0, true);
        m.set(5999, 5999, true);
        assert!(region(&m).is_err());
    }
}

pub(crate) fn account_memory(seen: &mut std::collections::HashSet<usize>) -> u64 {
    jobs()
        .lock()
        .ok()
        .and_then(|j| {
            j.as_ref()
                .and_then(|j| j.result.as_ref().map(|p| p.account(seen) as u64))
        })
        .unwrap_or(0)
}
