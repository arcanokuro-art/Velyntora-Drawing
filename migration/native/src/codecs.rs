//! Raster codecs and single-page PDF export. All formats use full document pixels.
use crate::{document::Document, objects::ObjectRequest, pixels::composite};
use image::{ExtendedColorType, ImageDecoder, ImageEncoder, ImageFormat};
use std::io::{Cursor, Write};
pub fn decode_image(source: &[u8], hint: Option<ImageFormat>) -> Result<image::RgbaImage, String> {
    decode_image_at(source, hint, 0)
}
pub(crate) fn decode_image_at(
    source: &[u8],
    hint: Option<ImageFormat>,
    depth: usize,
) -> Result<image::RgbaImage, String> {
    if depth > 8 {
        return Err("Contenedor de imagen demasiado anidado".into());
    }
    if source.len() > 256 * 1024 * 1024 {
        return Err("Imagen de origen demasiado grande".into());
    }
    if source.first() == Some(&10)
        && source.get(2) == Some(&1)
        && source.get(3).is_some_and(|n| [1, 8].contains(n))
        && hint != Some(ImageFormat::Tga)
    {
        return crate::legacy_raster::pcx(source);
    }
    if source.starts_with(b"icns")
        || (source.starts_with(b"RIFF") && source.get(8..12) == Some(b"ACON"))
        || source.starts_with(&[0, 0, 2, 0])
    {
        if source.len() > 64 * 1024 * 1024 {
            return Err("Contenedor supera 64 MiB".into());
        }
        if source.starts_with(b"icns") {
            return crate::image_containers::icns(source, depth);
        }
        if source.starts_with(b"RIFF") {
            return crate::image_containers::ani(source, depth);
        }
        let mut ico = source.to_vec();
        ico[2] = 1;
        return decode_image_at(&ico, Some(ImageFormat::Ico), depth + 1);
    }
    if source.len() >= 3
        && source[0] == b'P'
        && (b'1'..=b'6').contains(&source[1])
        && source[2].is_ascii_whitespace()
    {
        return crate::pnm::decode(source);
    }
    let known = image::guess_format(source).ok();
    let head = &source[..source.len().min(4096)];
    if known.is_none() {
        let text = String::from_utf8_lossy(head);
        if text.contains("<svg") {
            return crate::svg::decode(source);
        }
        if text.contains("#define") && text.contains("_width") {
            return crate::legacy_raster::xbm(source);
        }
        if text.contains("XPM")
            || (text.contains("static") && text.contains("char") && text.contains('{'))
        {
            return crate::legacy_raster::xpm(source);
        }
    }
    if source.len() >= 8
        && [
            b"idat", b"ftyp", b"moov", b"wide", b"free", b"skip", b"mdat", b"pnot",
        ]
        .iter()
        .any(|tag| source.get(4..8) == Some(tag.as_slice()))
    {
        if source.len() > 64 * 1024 * 1024 {
            return Err("Contenedor supera 64 MiB".into());
        }
        return crate::image_containers::quicktime(source, depth);
    }
    let format = known.or(hint).unwrap_or(ImageFormat::Tga);
    let (w, h) = image::ImageReader::with_format(Cursor::new(source), format)
        .into_dimensions()
        .map_err(|e| e.to_string())?;
    if w == 0 || h == 0 || w > 6000 || h > 6000 {
        return Err("La imagen supera el límite de 6000 píxeles por lado".into());
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(source), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(6000);
    limits.max_image_height = Some(6000);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    let mut decoded = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    decoded.apply_orientation(orientation);
    Ok(decoded.into_rgba8())
}
pub fn open_image(source: &[u8], hint: Option<ImageFormat>) -> Result<Document, String> {
    let image = decode_image(source, hint)?;
    let w = image.width() as usize;
    let h = image.height() as usize;
    let mut d = Document::new(w, h)?;
    d.apply_object(
        ObjectRequest {
            transform: [
                0.,
                0.,
                w as f32,
                h as f32,
                w as f32 / 2.,
                h as f32 / 2.,
                w as f32,
                h as f32,
                0.,
            ],
            source_width: w,
            source_height: h,
            new_layer: false,
            name: None,
            text: None,
        },
        source,
        image.as_raw(),
    )?;
    d.state.layers[0].name = "Imagen".into();
    Ok(d)
}
pub(crate) fn flattened(d: &Document) -> Vec<u8> {
    let mut out = Vec::with_capacity(d.width * d.height * 4);
    let layers: Vec<_> = d
        .state
        .layers
        .iter()
        .filter(|l| l.visible && !l.pixels.transparent())
        .collect();
    for y in 0..d.height {
        for x in 0..d.width {
            let p = layers.iter().fold(0, |p, l| {
                composite(l.pixels.get(x, y), p, l.opacity, l.mode)
            });
            out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8, (p >> 24) as u8]);
        }
    }
    out
}
fn compress(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).map_err(|e| e.to_string())?;
    encoder.finish().map_err(|e| e.to_string())
}
fn pdf(d: &Document, rgba: &[u8], page: Option<[f64; 3]>) -> Result<Vec<u8>, String> {
    let [pw, ph, margin] = page.unwrap_or([d.width as f64, d.height as f64, 0.]);
    let scale = ((pw - 2. * margin) / d.width as f64).min((ph - 2. * margin) / d.height as f64);
    let iw = d.width as f64 * scale;
    let ih = d.height as f64 * scale;
    let tx = (pw - iw) / 2.;
    let ty = (ph - ih) / 2.;
    let mut rgb = Vec::with_capacity(d.width * d.height * 3);
    let mut alpha = Vec::with_capacity(d.width * d.height);
    for p in rgba.chunks_exact(4) {
        rgb.extend_from_slice(&p[..3]);
        alpha.push(p[3]);
    }
    let rgb = compress(&rgb)?;
    let alpha = compress(&alpha)?;
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = vec![0usize];
    fn object(out: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &[u8]) {
        offsets.push(out.len());
        writeln!(out, "{} 0 obj", offsets.len() - 1).unwrap();
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    fn stream(header: String, bytes: &[u8]) -> Vec<u8> {
        let mut out = format!("<< {header} /Length {} >>\nstream\n", bytes.len()).into_bytes();
        out.extend_from_slice(bytes);
        out.extend_from_slice(b"\nendstream");
        out
    }
    object(&mut out, &mut offsets, b"<< /Type /Catalog /Pages 2 0 R >>");
    object(
        &mut out,
        &mut offsets,
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    );
    object(&mut out,&mut offsets,format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /XObject << /Im0 5 0 R >> >> /Contents 4 0 R >>",pw,ph).as_bytes());
    object(
        &mut out,
        &mut offsets,
        &stream(
            String::new(),
            format!("q {iw} 0 0 {ih} {tx} {ty} cm /Im0 Do Q").as_bytes(),
        ),
    );
    object(&mut out,&mut offsets,&stream(format!("/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /SMask 6 0 R",d.width,d.height),&rgb));
    object(&mut out,&mut offsets,&stream(format!("/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode",d.width,d.height),&alpha));
    let start = out.len();
    write!(out, "xref\n0 {}\n0000000000 65535 f \n", offsets.len()).unwrap();
    for offset in offsets.iter().skip(1) {
        writeln!(out, "{offset:010} 00000 n ").unwrap();
    }
    write!(
        out,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n",
        offsets.len()
    )
    .unwrap();
    Ok(out)
}
pub fn export(d: &Document, kind: u32) -> Result<Vec<u8>, String> {
    if kind == 8 {
        return crate::openraster::encode(d);
    }
    if kind > 11 {
        return Err("Formato de exportación inválido".into());
    }
    let rgba = flattened(d);
    let (w, h) = (d.width as u32, d.height as u32);
    let mut out = Vec::new();
    match kind {
        0 => image::codecs::png::PngEncoder::new(&mut out).write_image(
            &rgba,
            w,
            h,
            ExtendedColorType::Rgba8,
        ),
        9 => {
            let mut rgba = rgba;
            for p in rgba.chunks_exact_mut(4) {
                p[3] = if p[3] >= 128 { 255 } else { 0 };
            }
            image::codecs::gif::GifEncoder::new_with_speed(&mut out, 10).encode(
                &rgba,
                w,
                h,
                ExtendedColorType::Rgba8,
            )
        }
        10 => {
            let mut rgb = Vec::with_capacity(d.width * d.height * 3);
            for p in rgba.chunks_exact(4) {
                let a = p[3] as u32;
                for c in &p[..3] {
                    rgb.push(((*c as u32 * a + 255 * (255 - a) + 127) / 255) as u8);
                }
            }
            image::codecs::pnm::PnmEncoder::new(&mut out)
                .with_subtype(image::codecs::pnm::PnmSubtype::Pixmap(
                    image::codecs::pnm::SampleEncoding::Binary,
                ))
                .encode(rgb.as_slice(), w, h, ExtendedColorType::Rgb8)
        }
        1 => {
            let mut rgb = Vec::with_capacity(d.width * d.height * 3);
            for p in rgba.chunks_exact(4) {
                let a = p[3] as u32;
                for c in &p[..3] {
                    rgb.push(((*c as u32 * a + 255 * (255 - a) + 127) / 255) as u8);
                }
            }
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 95).encode(
                &rgb,
                w,
                h,
                ExtendedColorType::Rgb8,
            )
        }
        2 => image::codecs::webp::WebPEncoder::new_lossless(&mut out).write_image(
            &rgba,
            w,
            h,
            ExtendedColorType::Rgba8,
        ),
        3 => image::codecs::bmp::BmpEncoder::new(&mut out).encode(
            &rgba,
            w,
            h,
            ExtendedColorType::Rgba8,
        ),
        4 => image::codecs::tga::TgaEncoder::new(&mut out).encode(
            &rgba,
            w,
            h,
            ExtendedColorType::Rgba8,
        ),
        5 => {
            let source = image::RgbaImage::from_raw(w, h, rgba).ok_or("Imagen inválida")?;
            let scale = (256.0 / w.max(h) as f64).min(1.);
            let iw = (w as f64 * scale).round().max(1.) as u32;
            let ih = (h as f64 * scale).round().max(1.) as u32;
            let icon =
                image::imageops::resize(&source, iw, ih, image::imageops::FilterType::Lanczos3);
            image::codecs::ico::IcoEncoder::new(&mut out).write_image(
                icon.as_raw(),
                iw,
                ih,
                ExtendedColorType::Rgba8,
            )
        }
        6 => return pdf(d, &rgba, None),
        11 => {
            return pdf(
                d,
                &rgba,
                Some(d.print_page.unwrap_or([595.28, 841.89, 18.])),
            )
        }
        _ => {
            let mut stream = Cursor::new(Vec::new());
            image::codecs::tiff::TiffEncoder::new(&mut stream)
                .write_image(&rgba, w, h, ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string())?;
            return Ok(stream.into_inner());
        }
    }
    .map_err(|e| e.to_string())?;
    Ok(out)
}
