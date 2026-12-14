//! OpenRaster raster stacks. Never extracts archive paths to the filesystem.
//! Uses the original Java mode mapping; nested groups are rejected explicitly.
use crate::{
    codecs,
    document::{Document, Layer},
    pixels::Pixels,
};
use image::{ExtendedColorType, ImageEncoder};
use std::{
    collections::HashSet,
    io::{Cursor, Read, Write},
    sync::Arc,
};
use zip::{write::FileOptions, CompressionMethod, ZipArchive, ZipWriter};
const LIMIT: usize = 256 * 1024 * 1024;
const MODES: [&str; 16] = [
    "svg:src-over",
    "svg:multiply",
    "svg:color-burn",
    "svg:color-dodge",
    "svg:overlay",
    "svg:difference",
    "svg:lighten",
    "svg:darken",
    "svg:screen",
    "velyntora:xor",
    "svg:hard-light",
    "svg:soft-light",
    "svg:color",
    "svg:luminosity",
    "svg:hue",
    "svg:saturation",
];
fn entry(zip: &mut ZipArchive<Cursor<&[u8]>>, name: &str, max: usize) -> Result<Vec<u8>, String> {
    let file = zip
        .by_name(name)
        .map_err(|_| format!("Falta {name} en OpenRaster"))?;
    if file.size() > max as u64 {
        return Err("Entrada OpenRaster demasiado grande".into());
    }
    let mut bytes = Vec::new();
    file.take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > max {
        return Err("Entrada OpenRaster demasiado grande".into());
    }
    Ok(bytes)
}
fn integer(node: roxmltree::Node<'_, '_>, key: &str, default: i32) -> Result<i32, String> {
    node.attribute(key).map_or(Ok(default), |v| {
        v.parse().map_err(|_| format!("Valor inválido: {key}"))
    })
}
fn opacity(node: roxmltree::Node<'_, '_>) -> Result<f32, String> {
    let value: f32 = node
        .attribute("opacity")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "Opacidad inválida")?;
    if !value.is_finite() || !(0. ..=1.).contains(&value) {
        return Err("Opacidad inválida".into());
    }
    Ok(value)
}
fn visible(node: roxmltree::Node<'_, '_>) -> Result<bool, String> {
    match node.attribute("visibility").unwrap_or("visible") {
        "visible" => Ok(true),
        "hidden" => Ok(false),
        _ => Err("Visibilidad inválida".into()),
    }
}
pub fn decode(bytes: &[u8]) -> Result<Document, String> {
    if bytes.len() > LIMIT {
        return Err("OpenRaster supera 256 MiB".into());
    }
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    if zip.len() > 256 {
        return Err("Demasiadas entradas OpenRaster".into());
    }
    let mut names = HashSet::new();
    for i in 0..zip.len() {
        let f = zip.by_index(i).map_err(|e| e.to_string())?;
        if f.enclosed_name().is_none()
            || f.name().contains('\\')
            || !names.insert(f.name().to_owned())
        {
            return Err("Ruta duplicada o inválida en OpenRaster".into());
        }
    }
    if entry(&mut zip, "mimetype", 64)? != b"image/openraster" {
        return Err("No es un proyecto OpenRaster".into());
    }
    let xml = entry(&mut zip, "stack.xml", 1024 * 1024)?;
    let text = std::str::from_utf8(&xml).map_err(|_| "XML OpenRaster no es UTF-8")?;
    let tree = roxmltree::Document::parse_with_options(
        text.trim_start_matches('\u{feff}'),
        roxmltree::ParsingOptions {
            nodes_limit: 512,
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())?;
    let root = tree.root_element();
    if root.tag_name().name() != "image" {
        return Err("Falta imagen OpenRaster".into());
    }
    let (w, h) = (integer(root, "w", 0)?, integer(root, "h", 0)?);
    let mut d = Document::new(w as usize, h as usize)?;
    let roots: Vec<_> = root.children().filter(|n| n.is_element()).collect();
    if roots.len() != 1 || roots[0].tag_name().name() != "stack" {
        return Err("Estructura OpenRaster no compatible".into());
    }
    let stack = roots[0];
    if opacity(stack)? != 1.
        || !visible(stack)?
        || stack.attribute("composite-op").unwrap_or(MODES[0]) != MODES[0]
        || integer(stack, "x", 0)? != 0
        || integer(stack, "y", 0)? != 0
    {
        return Err("Propiedades del grupo raíz OpenRaster no compatibles".into());
    }
    let nodes: Vec<_> = stack.children().filter(|n| n.is_element()).collect();
    if nodes.is_empty() || nodes.len() > 32 {
        return Err("OpenRaster requiere entre 1 y 32 capas".into());
    }
    // Conservative bound includes full canvas tile storage, even for offset layers.
    let layer_bytes = (w as usize).div_ceil(64) * (h as usize).div_ceil(64) * 64 * 64 * 4;
    if layer_bytes.saturating_mul(nodes.len()) > LIMIT {
        return Err("Las capas OpenRaster superan el límite de memoria de 256 MiB".into());
    }
    d.state.layers.clear();
    let mut active = None;
    for node in nodes.into_iter().rev() {
        if node.tag_name().name() != "layer" || node.children().any(|n| n.is_element()) {
            return Err("Los grupos y capas no rasterizadas OpenRaster aún no se admiten".into());
        }
        let mode = node.attribute("composite-op").unwrap_or(MODES[0]);
        let mode = MODES
            .iter()
            .position(|m| *m == mode)
            .ok_or("Modo OpenRaster no compatible")? as u32;
        let source = node.attribute("src").ok_or("Falta imagen de capa")?;
        let name = node.attribute("name").unwrap_or("Capa");
        if name.len() > 16384
            || name
                .chars()
                .any(|c| c.is_control() && !['\n', '\r', '\t'].contains(&c))
        {
            return Err("Nombre de capa no compatible".into());
        }
        let (x, y) = (integer(node, "x", 0)? as i64, integer(node, "y", 0)? as i64);
        let encoded = entry(&mut zip, source, LIMIT)?;
        if !encoded.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("La capa OpenRaster debe ser PNG".into());
        }
        let image = codecs::decode_image(&encoded, Some(image::ImageFormat::Png))?;
        let mut pixels = Pixels::new(w as usize, h as usize, 0);
        for (ix, iy, p) in image.enumerate_pixels() {
            let (dx, dy) = (x + ix as i64, y + iy as i64);
            if dx >= 0 && dy >= 0 && dx < w as i64 && dy < h as i64 {
                let [r, g, b, a] = p.0;
                if a != 0 {
                    pixels.set(
                        dx as usize,
                        dy as usize,
                        ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32,
                    );
                }
            }
        }
        match node.attribute("selected").unwrap_or("false") {
            "true" => {
                if active.is_some() {
                    return Err("Más de una capa activa OpenRaster".into());
                }
                active = Some(d.state.layers.len());
            }
            "false" => {}
            _ => return Err("Capa activa OpenRaster inválida".into()),
        }
        d.state.layers.push(Layer {
            name: name.into(),
            pixels,
            visible: visible(node)?,
            opacity: opacity(node)?,
            mode,
            extras: Arc::new(vec![]),
        });
    }
    d.state.active = active.unwrap_or(d.state.layers.len() - 1);
    Ok(d)
}
fn escaped(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
        .replace('\n', "&#10;")
        .replace('\r', "&#13;")
        .replace('\t', "&#9;")
}
fn png(rgba: &[u8], w: usize, h: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(rgba, w as u32, h as u32, ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}
fn write(
    zip: &mut ZipWriter<Cursor<Vec<u8>>>,
    name: &str,
    bytes: &[u8],
    total: &mut usize,
) -> Result<(), String> {
    *total = total
        .checked_add(bytes.len())
        .ok_or("OpenRaster demasiado grande")?;
    if *total > LIMIT {
        return Err("OpenRaster supera 256 MiB".into());
    }
    zip.start_file(
        name,
        FileOptions::default().compression_method(CompressionMethod::Stored),
    )
    .map_err(|e| e.to_string())?;
    zip.write_all(bytes).map_err(|e| e.to_string())
}
pub fn encode(d: &Document) -> Result<Vec<u8>, String> {
    if d.state.layers.is_empty()
        || d.state.layers.len() > 32
        || d.width.div_ceil(64) * d.height.div_ceil(64) * 64 * 64 * 4 * d.state.layers.len() > LIMIT
    {
        return Err("Las capas OpenRaster superan los límites de 32 capas o 256 MiB".into());
    }
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut total = 0;
    write(&mut zip, "mimetype", b"image/openraster", &mut total)?;
    let mut xml=format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><image version=\"0.0.6\" w=\"{}\" h=\"{}\"><stack>",d.width,d.height);
    for (i, l) in d.state.layers.iter().enumerate().rev() {
        if l.mode > 15
            || l.name
                .chars()
                .any(|c| c.is_control() && !['\n', '\r', '\t'].contains(&c))
        {
            return Err("Metadatos de capa no compatibles con OpenRaster".into());
        }
        let path = format!("data/layer{i}.png");
        let mut rgba = Vec::with_capacity(d.width * d.height * 4);
        for y in 0..d.height {
            for x in 0..d.width {
                let p = l.pixels.get(x, y);
                rgba.extend_from_slice(&[
                    (p >> 16) as u8,
                    (p >> 8) as u8,
                    p as u8,
                    (p >> 24) as u8,
                ]);
            }
        }
        let bytes = png(&rgba, d.width, d.height)?;
        drop(rgba);
        write(&mut zip, &path, &bytes, &mut total)?;
        xml.push_str(&format!("<layer name=\"{}\" src=\"{path}\" opacity=\"{}\" visibility=\"{}\" composite-op=\"{}\" x=\"0\" y=\"0\" selected=\"{}\"/>",escaped(&l.name),l.opacity,if l.visible {"visible"}else{"hidden"},MODES[l.mode as usize],i==d.state.active));
    }
    xml.push_str("</stack></image>");
    write(&mut zip, "stack.xml", xml.as_bytes(), &mut total)?;
    let rgba = codecs::flattened(d);
    write(
        &mut zip,
        "mergedimage.png",
        &png(&rgba, d.width, d.height)?,
        &mut total,
    )?;
    let image = image::RgbaImage::from_raw(d.width as u32, d.height as u32, rgba)
        .ok_or("Vista inválida")?;
    let scale = (256. / d.width.max(d.height) as f64).min(1.);
    let thumb = image::imageops::resize(
        &image,
        (d.width as f64 * scale).round().max(1.) as u32,
        (d.height as f64 * scale).round().max(1.) as u32,
        image::imageops::FilterType::Triangle,
    );
    write(
        &mut zip,
        "Thumbnails/thumbnail.png",
        &png(
            thumb.as_raw(),
            thumb.width() as usize,
            thumb.height() as usize,
        )?,
        &mut total,
    )?;
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}
