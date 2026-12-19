//! Static vector SVG rasterization; no file/network image resolution or active content.
use image::RgbaImage;
pub fn decode(source: &[u8]) -> Result<RgbaImage, String> {
    if source.len() > 4 * 1024 * 1024 {
        return Err("SVG supera 4 MiB".into());
    }
    let text = std::str::from_utf8(source).map_err(|_| "SVG no es UTF-8")?;
    let xml = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 20_000,
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())?;
    if xml.root_element().tag_name().name() != "svg" {
        return Err("Falta raíz SVG".into());
    }
    for node in xml.descendants().filter(|n| n.is_element()) {
        if [
            "filter",
            "script",
            "foreignObject",
            "image",
            "animate",
            "animateMotion",
            "animateTransform",
            "set",
        ]
        .contains(&node.tag_name().name())
        {
            return Err("SVG estático: filtros, imágenes incrustadas/externas y animación aún no compatibles".into());
        }
        for attr in node.attributes() {
            if attr.name() == "href" && !attr.value().starts_with('#') {
                return Err("SVG con recurso externo no compatible".into());
            }
        }
    }
    static FONTS: std::sync::OnceLock<resvg::usvg::FontdbResolver> = std::sync::OnceLock::new();
    let fonts = FONTS.get_or_init(resvg::usvg::FontdbResolver::system);
    let options = resvg::usvg::Options {
        max_depth: 128,
        default_size: resvg::usvg::Size::from_wh(512., 512.).unwrap(),
        ..Default::default()
    };
    let resolvers = resvg::usvg::Resolvers {
        font: fonts,
        image_href: resvg::usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
    };
    let tree =
        resvg::usvg::Tree::from_data(source, &options, &resolvers).map_err(|e| e.to_string())?;
    let (w, h) = (
        tree.size().width().ceil() as u32,
        tree.size().height().ceil() as u32,
    );
    if w == 0 || h == 0 || w > 6000 || h > 6000 || w as u64 * h as u64 > 4_000_000 {
        return Err("SVG supera 6000 píxeles por lado o 4 millones de píxeles".into());
    }
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h).ok_or("No se pudo reservar SVG")?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::default(),
        &mut pixmap.as_mut(),
    );
    let mut rgba = pixmap.take();
    for p in rgba.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a == 0 {
            p[..3].fill(0);
        } else {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    RgbaImage::from_raw(w, h, rgba).ok_or("Imagen SVG inválida".into())
}
