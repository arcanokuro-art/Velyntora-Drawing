//! Conservative admission for native-owned state and operation scratch space.
//! This is an engine budget, not a promise about OS/Flutter/driver allocations.
use crate::document::Document;
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
pub const MIB: u64 = 1024 * 1024;
pub const LIMIT: u64 = if cfg!(any(target_os = "android", target_os = "ios")) {
    512 * MIB
} else {
    1024 * MIB
};
// Only the opt-in FP32 background remover may reserve this larger workspace.
// Normal editor operations retain LIMIT and only one inference job may run.
pub const BIREFNET_LIMIT: u64 = 8 * 1024 * MIB;
static BACKGROUND: AtomicU64 = AtomicU64::new(0);
pub fn background() -> u64 {
    BACKGROUND.load(Ordering::Acquire)
}
pub fn within(resident: u64, additional: u64, limit: u64) -> Result<(), String> {
    if resident.saturating_add(additional) > limit {
        Err(format!("La operación supera el presupuesto de memoria del motor ({} MiB). Guarda el proyecto y reduce el tamaño o las capas antes de continuar.",limit/MIB))
    } else {
        Ok(())
    }
}
/// OS-reported physical/process headroom, not swap capacity.
pub fn available_memory() -> Option<u64> {
    #[cfg(any(target_os="linux",target_os="android"))]
    {
        let info=std::fs::read_to_string("/proc/meminfo").ok()?;
        let mut available=info.lines().find_map(|line| line.strip_prefix("MemAvailable:").and_then(|v|v.split_whitespace().next()).and_then(|v|v.parse::<u64>().ok()))?.saturating_mul(1024);
        // Respect a container's smaller limit when one is advertised.
        if let (Ok(max),Ok(current))=(std::fs::read_to_string("/sys/fs/cgroup/memory.max"),std::fs::read_to_string("/sys/fs/cgroup/memory.current")) {
            if let (Ok(max),Ok(current))=(max.trim().parse::<u64>(),current.trim().parse::<u64>()) { available=available.min(max.saturating_sub(current)); }
        }
        Some(available)
    }
    #[cfg(target_os="windows")]
    {
        #[repr(C)] struct Status { length:u32,load:u32,total:u64,available:u64,page_total:u64,page_available:u64,virtual_total:u64,virtual_available:u64,extended:u64 }
        #[link(name="kernel32")]
        extern "system" { #[link_name="GlobalMemoryStatusEx"] fn memory_status(status:*mut Status)->i32; }
        let mut status=Status {length:std::mem::size_of::<Status>() as u32,load:0,total:0,available:0,page_total:0,page_available:0,virtual_total:0,virtual_available:0,extended:0};
        if unsafe {memory_status(&mut status)}==0 {None} else {Some(status.available)}
    }
    #[cfg(target_os="ios")]
    {
        extern "C" { fn os_proc_available_memory()->usize; }
        Some(unsafe {os_proc_available_memory()} as u64)
    }
    #[cfg(target_os="macos")]
    {
        extern "C" {
            fn mach_host_self()->u32;
            fn host_page_size(host:u32,size:*mut usize)->i32;
            fn host_statistics64(host:u32,flavor:i32,info:*mut i32,count:*mut u32)->i32;
        }
        static HOST:std::sync::OnceLock<u32>=std::sync::OnceLock::new();
        let host=*HOST.get_or_init(||unsafe {mach_host_self()});
        let mut page=0usize;let mut info=[0i32;256];let mut count=256;
        if unsafe {host_page_size(host,&mut page)}!=0 || unsafe {host_statistics64(host,4,info.as_mut_ptr(),&mut count)}!=0 || count<4 { return None; }
        // HOST_VM_INFO64 begins with free, active, inactive, wired page counts.
        Some((info[0] as u32 as u64 + info[2] as u32 as u64).saturating_mul(page as u64))
    }
    #[cfg(not(any(target_os="linux",target_os="android",target_os="windows",target_os="macos",target_os="ios")))]
    { None }
}
pub fn birefnet_check(bytes:u64) -> Result<(),String> {
    if cfg!(target_pointer_width="32") { return Err("BiRefNet Lite normal requiere un sistema de 64 bits".into()); }
    let required=bytes.saturating_add(512*MIB);
    let available=available_memory().ok_or("No se pudo comprobar la memoria disponible para BiRefNet Lite normal")?;
    if available<required {
        return Err(format!("La versión normal de Quitar fondo necesita al menos {:.1} GiB de memoria disponible; ahora hay {:.1} GiB. Cierra otras aplicaciones antes de intentarlo.",required as f64/(1024.*MIB as f64),available as f64/(1024.*MIB as f64)));
    }
    Ok(())
}
pub struct Reservation(u64);
impl Reservation {
    pub fn new(bytes: u64) -> Result<Self, String> {
        Self::reserve(bytes,LIMIT)
    }
    pub fn birefnet(bytes: u64) -> Result<Self, String> {
        birefnet_check(bytes)?;
        Self::reserve(bytes,BIREFNET_LIMIT)
    }
    fn reserve(bytes:u64, limit:u64) -> Result<Self,String> {
        let mut old = background();
        loop {
            within(old, bytes, limit)?;
            match BACKGROUND.compare_exchange_weak(
                old,
                old + bytes,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Ok(Self(bytes)),
                Err(actual) => old = actual,
            }
        }
    }
}
impl Drop for Reservation {
    fn drop(&mut self) {
        BACKGROUND.fetch_sub(self.0, Ordering::AcqRel);
    }
}
pub fn tiled(w: usize, h: usize) -> u64 {
    (w.div_ceil(64) as u64)
        .saturating_mul(h.div_ceil(64) as u64)
        .saturating_mul(64 * 64 * 4 + 96)
}
fn num(v: &Value, key: &str, default: f64) -> f64 {
    v[key].as_f64().filter(|x| x.is_finite()).unwrap_or(default)
}
pub fn operation(d: &Document, op: &str, v: &Value) -> u64 {
    let w = d.width;
    let h = d.height;
    let n = (w as u64) * (h as u64);
    let full = tiled(w, h);
    match op {
        "info" | "pick" | "object_info" | "brush_catalogue" | "brush_configure" | "begin"
        | "end" | "cancel" | "close" | "discard_export" | "rasterize_object" | "ai_cancel"
        | "ai_status" | "ai_model_check" | "print_layout" | "configure_history" | "history_budget" => 0,
        "selection" if v["kind"] == "none" => 0,
        "curve" if v["action"] == "cancel" || v["action"] == "abort" => 0,
        "undo" | "redo" => {
            let raw = d.restore_bytes(op);
            if raw == 0 {
                0
            } else {
                raw + 4 * MIB
            }
        }
        "stroke" | "tip_stroke" | "sampled_stroke" => {
            // Cover active pixels, grouped-opacity coverage and sampled/COW scratch.
            let r = num(v, "size", 8.).clamp(0., 600.) * 2. + 4.;
            let x0 = num(v, "x0", 0.);
            let x1 = num(v, "x1", 0.);
            let y0 = num(v, "y0", 0.);
            let y1 = num(v, "y1", 0.);
            let left = (x0.min(x1) - r).floor().clamp(0., w as f64) as usize;
            let right = (x0.max(x1) + r).ceil().clamp(0., w as f64) as usize;
            let top = (y0.min(y1) - r).floor().clamp(0., h as f64) as usize;
            let bottom = (y0.max(y1) + r).ceil().clamp(0., h as f64) as usize;
            let tw = right.div_ceil(64).saturating_sub(left / 64);
            let th = bottom.div_ceil(64).saturating_sub(top / 64);
            (tw as u64) * (th as u64) * (64 * 64 * 4 + 96) * 3 + 4 * MIB
        }
        "resize_image" | "resize_canvas" | "crop_selection" | "crop_rect" => {
            let (nw, nh) = if op == "crop_selection" {
                d.state
                    .selection
                    .as_ref()
                    .and_then(|s| s.bounds())
                    .map(|b| (b[2] - b[0], b[3] - b[1]))
                    .unwrap_or((w, h))
            } else if op == "crop_rect" {
                (
                    v["right"].as_u64().unwrap_or(0).saturating_sub(v["left"].as_u64().unwrap_or(0)).min(6000) as usize,
                    v["bottom"].as_u64().unwrap_or(0).saturating_sub(v["top"].as_u64().unwrap_or(0)).min(6000) as usize,
                )
            } else {
                (
                    v["width"].as_u64().unwrap_or(0).min(6000) as usize,
                    v["height"].as_u64().unwrap_or(0).min(6000) as usize,
                )
            };
            tiled(nw, nh) * (d.state.layers.len() as u64) + ((nw * nh) as u64).div_ceil(8) + 4 * MIB
        }
        "selection_outline" => 8 * MIB,
        "selection" if v["kind"] != "wand" => n.div_ceil(8) * 3 + 4 * MIB,
        "selection" | "bucket" => full + n * 16 + 4 * MIB,
        "advanced_effect" => full * 2 + n * 4 + (w as u64) * 201 * 32 + 4 * MIB,
        "ai_preflight" => birefnet_workspace(d),
        "ai_start" if v["task"] == "background" => birefnet_workspace(d),
        "ai_start" => ai_workspace(d),
        "ai_apply" => 4 * MIB, // The result already belongs to the global accounting.
        "checkpoint" => d.state_resident_bytes() + 40 * MIB,
        "layer" if v["action"] != "merge_down" => 0,
        "curve" => full * 2 + 40 * MIB,
        // Active-layer editing and its raster/object/selection intermediates.
        _ => full * 2 + n.div_ceil(8) * 3 + 8 * MIB,
    }
}
pub fn birefnet_workspace(d: &Document) -> u64 {
    // FP32 weights, fixed 1024 input/intermediates, original RGB and result tiles.
    6144 * MIB + (d.width*d.height*3) as u64 + tiled(d.width,d.height)
}
pub fn ai_workspace(d: &Document) -> u64 {
    tiled(d.width, d.height) + 256 * MIB
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn available_memory_uses_current_platform() {
        let available=available_memory().expect("platform memory API must be available");
        assert!(available>0 && available<u64::MAX/2);
        // An impossible allocation is refused before creating a session.
        assert!(birefnet_check(u64::MAX).is_err());
    }
    #[test]
    fn rejects_before_allocation_without_integer_wrap() {
        assert!(within(u64::MAX, 1, LIMIT).is_err());
        assert!(within(10, 20, 30).is_ok());
        assert!(within(10, 21, 30).is_err());
    }
    #[test]
    fn small_strokes_do_not_reserve_a_full_large_canvas() {
        let d = Document::new(6000, 6000).unwrap();
        let small = operation(
            &d,
            "stroke",
            &json!({"x0":10,"y0":10,"x1":12,"y1":12,"size":8}),
        );
        assert!(small < 8 * MIB);
        assert!(operation(&d, "bucket", &json!({})) > 512 * MIB);
        assert_eq!(operation(&d, "cancel", &json!({})), 0);
    }
    #[test]
    fn reservations_return_their_capacity_on_drop() {
        let old = background();
        {
            let _r = Reservation::new(12345).unwrap();
            assert!(background() >= old + 12345);
        }
        assert_eq!(background(), old);
    }
}
