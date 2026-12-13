use crate::{document::Document, pixels::composite};
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};
impl Document {
    pub(crate) fn paint_vector(
        &mut self,
        path: &Path,
        color: u32,
        opacity: f32,
        width: Option<f32>,
    ) -> Result<(), String> {
        if !opacity.is_finite() || width.is_some_and(|v| !v.is_finite() || v <= 0. || v > 300.) {
            return Err("Trazo vectorial inválido".into());
        }
        let bounds = path.bounds();
        let padding = width.unwrap_or(0.) * 2. + 2.;
        let left = (bounds.left() - padding)
            .floor()
            .clamp(0., self.width as f32) as usize;
        let top = (bounds.top() - padding)
            .floor()
            .clamp(0., self.height as f32) as usize;
        let right = (bounds.right() + padding)
            .ceil()
            .clamp(0., self.width as f32) as usize;
        let bottom = (bounds.bottom() + padding)
            .ceil()
            .clamp(0., self.height as f32) as usize;
        if right <= left || bottom <= top {
            return Ok(());
        }
        let mut paint = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        paint.set_color_rgba8(
            (color >> 16) as u8,
            (color >> 8) as u8,
            color as u8,
            ((color >> 24) as f32 * opacity.clamp(0., 1.)).round() as u8,
        );
        let stroke = Stroke {
            width: width.unwrap_or(1.),
            line_cap: LineCap::Square,
            line_join: LineJoin::Miter,
            ..Stroke::default()
        };
        let selection = self.state.selection.clone();
        let pixels = self.raster();
        // Scan in strips to avoid allocating a full-size temporary bitmap for a 6000² path.
        for y0 in (top..bottom).step_by(128) {
            let h = (bottom - y0).min(128);
            let mut image = Pixmap::new((right - left) as u32, h as u32)
                .ok_or("No hay memoria para renderizar la figura")?;
            let transform = Transform::from_translate(-(left as f32), -(y0 as f32));
            if width.is_some() {
                image.stroke_path(path, &paint, &stroke, transform, None);
            } else {
                image.fill_path(path, &paint, FillRule::Winding, transform, None);
            }
            for (i, p) in image.data().chunks_exact(4).enumerate() {
                let a = p[3] as u32;
                if a == 0 {
                    continue;
                }
                let x = left + i % (right - left);
                let y = y0 + i / (right - left);
                if selection.as_ref().is_some_and(|m| !m.get(x, y)) {
                    continue;
                }
                let source = (a << 24) | (color & 0xffffff);
                pixels.set(x, y, composite(source, pixels.get(x, y), 1., 0));
            }
        }
        self.mark_region((left, top, right, bottom));
        self.revision += 1;
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw_shape(
        &mut self,
        kind: &str,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        size: f32,
        color: u32,
        opacity: f32,
        points: &[[f32; 2]],
    ) -> Result<(), String> {
        if ![x0, y0, x1, y1, size, opacity]
            .iter()
            .all(|v| v.is_finite())
            || size <= 0.
            || size > 300.
            || points.iter().flatten().any(|v| !v.is_finite())
            || points.len() > 65536
        {
            return Err("Figura inválida".into());
        }
        let filled = kind.contains("rellen");
        let kind = kind.replace(" relleno", "").replace(" rellena", "");
        let mut path = PathBuilder::new();
        let l = x0.min(x1);
        let r = x0.max(x1);
        let t = y0.min(y1);
        let b = y0.max(y1);
        match kind.as_str() {
            "Línea" => {
                path.move_to(x0, y0);
                path.line_to(x1, y1);
            }
            "Rectángulo" => {
                if let Some(rect) = Rect::from_ltrb(l, t, r, b) {
                    path.push_rect(rect);
                } else {
                    return Ok(());
                }
            }
            "Elipse" => {
                if let Some(rect) = Rect::from_ltrb(l, t, r, b) {
                    path.push_oval(rect);
                } else {
                    return Ok(());
                }
            }
            "Triángulo" => {
                path.move_to((l + r) / 2., t);
                path.line_to(r, b);
                path.line_to(l, b);
                path.close();
            }
            "Rectángulo redondeado" => {
                let radius = ((r - l).min(b - t) / 4.).max(0.);
                let k = radius * 0.5522848;
                path.move_to(l + radius, t);
                path.line_to(r - radius, t);
                path.cubic_to(r - radius + k, t, r, t + radius - k, r, t + radius);
                path.line_to(r, b - radius);
                path.cubic_to(r, b - radius + k, r - radius + k, b, r - radius, b);
                path.line_to(l + radius, b);
                path.cubic_to(l + radius - k, b, l, b - radius + k, l, b - radius);
                path.line_to(l, t + radius);
                path.cubic_to(l, t + radius - k, l + radius - k, t, l + radius, t);
                path.close();
            }
            "Forma libre" => {
                if points.len() < 2 {
                    return Ok(());
                }
                path.move_to(points[0][0], points[0][1]);
                for p in &points[1..] {
                    path.line_to(p[0], p[1]);
                }
                path.close();
            }
            _ => return Err("Figura no reconocida".into()),
        }
        if let Some(path) = path.finish() {
            self.begin();
            match self.paint_vector(
                &path,
                color,
                opacity,
                if filled { None } else { Some(size) },
            ) {
                Ok(()) => self.end(),
                Err(e) => {
                    self.cancel();
                    return Err(e);
                }
            }
        }
        Ok(())
    }
}
