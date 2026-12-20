//! BiRefNet Lite FP32: immutable layer snapshot -> soft alpha at original size.
use crate::pixels::Pixels;
use image::{imageops::{resize, FilterType}, GrayImage, RgbImage};
use ort::{session::{RunOptions, Session}, value::Tensor};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path, sync::atomic::{AtomicBool, Ordering}};

pub const MODEL_SHA: &str = "5600024376f572a557870a5eb0afb1e5961636bef4e1e22132025467d0f03333";
pub const MODEL_BYTES: u64 = 224_005_088;
const SIDE: usize = 1024;

pub fn check_model(path: &Path) -> Result<(), String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("No se puede abrir BiRefNet Lite: {e}"))?;
    if file.metadata().map_err(|e| e.to_string())?.len() != MODEL_BYTES {
        return Err("El archivo BiRefNet Lite normal está incompleto".into());
    }
    let mut hash = Sha256::new();
    let mut chunk = [0; 65536];
    loop {
        let count = file.read(&mut chunk).map_err(|e| e.to_string())?;
        if count == 0 { break; }
        hash.update(&chunk[..count]);
    }
    if format!("{:x}", hash.finalize()) != MODEL_SHA {
        return Err("El modelo BiRefNet Lite no pasó la verificación SHA-256".into());
    }
    Ok(())
}
fn cancelled(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) { Err("Cancelado".into()) } else { Ok(()) }
}
/// Existing transparency is composited over white only for model input.
fn rgb_over_white(p: u32, shift: u32) -> u8 {
    let a = p >> 24;
    ((((p >> shift) & 255) * a + 255 * (255-a) + 127) / 255) as u8
}
fn input(source: &Pixels, cancel: &AtomicBool) -> Result<Vec<f32>, String> {
    let mut bytes = vec![0; source.width * source.height * 3];
    for y in 0..source.height {
        cancelled(cancel)?;
        for x in 0..source.width {
            let p = source.get(x,y);
            let i = (y*source.width+x)*3;
            bytes[i] = rgb_over_white(p,16);
            bytes[i+1] = rgb_over_white(p,8);
            bytes[i+2] = rgb_over_white(p,0);
        }
    }
    let rgb = RgbImage::from_raw(source.width as u32,source.height as u32,bytes).ok_or("Imagen inválida")?;
    let resized = resize(&rgb,SIDE as u32,SIDE as u32,FilterType::Triangle);
    let n = SIDE*SIDE;
    let mut tensor = vec![0.;3*n];
    let mean = [0.485,0.456,0.406];
    let std = [0.229,0.224,0.225];
    for (i,p) in resized.pixels().enumerate() {
        for c in 0..3 { tensor[c*n+i] = (p[c] as f32 / 255. - mean[c]) / std[c]; }
    }
    Ok(tensor)
}
fn apply_alpha(source: &Pixels, alpha: &GrayImage, cancel: &AtomicBool) -> Result<Pixels,String> {
    let alpha = resize(alpha,source.width as u32,source.height as u32,FilterType::Triangle);
    let mut result = Pixels::new(source.width,source.height,0);
    for y in 0..source.height {
        cancelled(cancel)?;
        for x in 0..source.width {
            let p = source.get(x,y);
            let a = ((p >> 24) * alpha.get_pixel(x as u32,y as u32)[0] as u32 + 127) / 255;
            if a != 0 { result.set(x,y,(a<<24) | (p & 0x00ffffff)); }
        }
    }
    Ok(result)
}
pub fn infer(session: &mut Session, source: Pixels, cancel: &AtomicBool, run: &RunOptions) -> Result<Pixels,String> {
    let input = Tensor::<f32>::from_array(([1,3,SIDE,SIDE],input(&source,cancel)?.into_boxed_slice())).map_err(|e| e.to_string())?;
    cancelled(cancel)?;
    let alpha = {
        let outputs = session.run_with_options(ort::inputs!{"input_image"=>input},run).map_err(|e| format!("BiRefNet Lite: {e}"))?;
        let (shape,logits) = outputs[0].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        if shape.as_ref() != [1,1,SIDE as i64,SIDE as i64] || logits.len() != SIDE*SIDE {
            return Err("Salida BiRefNet Lite incompatible".into());
        }
        let mut alpha = Vec::with_capacity(SIDE*SIDE);
        for &v in logits {
            if !v.is_finite() { return Err("BiRefNet Lite produjo una máscara inválida".into()); }
            alpha.push((255. / (1. + (-v).exp())).round().clamp(0.,255.) as u8);
        }
        GrayImage::from_raw(SIDE as u32,SIDE as u32,alpha).ok_or("Máscara inválida")?
    };
    cancelled(cancel)?;
    apply_alpha(&source,&alpha,cancel)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn soft_alpha_multiplies_existing_transparency_without_changing_rgb() {
        let mut source = Pixels::new(3,1,0);
        source.set(0,0,0x80884422); source.set(1,0,0xffabcdef);
        let alpha = GrayImage::from_raw(3,1,vec![128,255,255]).unwrap();
        let result = apply_alpha(&source,&alpha,&AtomicBool::new(false)).unwrap();
        assert_eq!(result.get(0,0),0x40884422);
        assert_eq!(result.get(1,0),0xffabcdef);
        assert_eq!(result.get(2,0),0);
        assert!(apply_alpha(&source,&alpha,&AtomicBool::new(true)).is_err());
        assert_eq!(rgb_over_white(0,16),255);
    }
    #[test]
    fn preprocessing_matches_imagenet_rgb_normalization() {
        let values = input(&Pixels::new(1,1,0xffff0000),&AtomicBool::new(false)).unwrap();
        assert!((values[0] - (1.-0.485)/0.229).abs() < 0.0001);
        assert!((values[SIDE*SIDE] - (-0.456)/0.224).abs() < 0.0001);
        assert!((values[2*SIDE*SIDE] - (-0.406)/0.225).abs() < 0.0001);
    }
}
