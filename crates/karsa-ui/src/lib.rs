use fontdue::{Font, FontSettings, Metrics};
use karsa_core::ThemePalette;
use std::collections::HashMap;
use std::path::Path;
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, PixmapPaint, Point,
    SpreadMode, Stroke, Transform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontKind {
    Regular,
    Bold,
    Mono,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }

    pub fn inset(&self, d: f32) -> Self {
        Self {
            x: self.x + d,
            y: self.y + d,
            w: (self.w - 2.0 * d).max(0.0),
            h: (self.h - 2.0 * d).max(0.0),
        }
    }
}

pub struct FontSystem {
    regular: Font,
    bold: Font,
    mono: Font,
    cache: HashMap<(FontKind, u16, char), (Metrics, Vec<u8>)>,
}

impl FontSystem {
    pub fn new() -> Self {
        let regular_bytes = include_bytes!("../assets/DejaVuSans.ttf");
        let bold_bytes = include_bytes!("../assets/DejaVuSans-Bold.ttf");
        let mono_bytes = include_bytes!("../assets/DejaVuSansMono.ttf");
        Self {
            regular: Font::from_bytes(regular_bytes as &[u8], FontSettings::default())
                .expect("valid DejaVuSans.ttf"),
            bold: Font::from_bytes(bold_bytes as &[u8], FontSettings::default())
                .expect("valid DejaVuSans-Bold.ttf"),
            mono: Font::from_bytes(mono_bytes as &[u8], FontSettings::default())
                .expect("valid DejaVuSansMono.ttf"),
            cache: HashMap::with_capacity(1024),
        }
    }

    fn font(&self, kind: FontKind) -> &Font {
        match kind {
            FontKind::Regular => &self.regular,
            FontKind::Bold => &self.bold,
            FontKind::Mono => &self.mono,
        }
    }

    fn rasterize(&mut self, kind: FontKind, px_q: u16, ch: char) -> &(Metrics, Vec<u8>) {
        let key = (kind, px_q, ch);
        if !self.cache.contains_key(&key) {
            let (metrics, bitmap) = self.font(kind).rasterize(ch, px_q as f32 / 2.0);
            if self.cache.len() > 8192 {
                self.cache.clear();
            }
            self.cache.insert(key, (metrics, bitmap));
        }
        &self.cache[&key]
    }

    pub fn measure_text(&mut self, text: &str, size: f32, kind: FontKind) -> f32 {
        let px_q = ((size * 2.0).round() as u16).max(8);
        let mut w = 0.0f32;
        for ch in text.chars() {
            let (m, _) = self.rasterize(kind, px_q, ch);
            w += m.advance_width;
        }
        w
    }

    pub fn mono_advance(&mut self, size: f32) -> (f32, f32) {
        let px_q = ((size * 2.0).round() as u16).max(8);
        let (m, _) = self.rasterize(FontKind::Mono, px_q, 'M');
        let line_h = (size * 1.32).ceil();
        (m.advance_width.max(1.0), line_h)
    }
}

impl Default for FontSystem {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Canvas {
    pixmap: Pixmap,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            pixmap: Pixmap::new(w, h).expect("pixmap allocation"),
        }
    }

    pub fn from_bgra_xrgb(width: u32, height: u32, bgra: &[u8], stride_bytes: usize) -> Self {
        let mut c = Self::new(width, height);
        let w = width as usize;
        let h = height as usize;
        let dst = c.pixmap.data_mut();
        for y in 0..h {
            let s_off = y * stride_bytes;
            let d_off = y * w * 4;
            if s_off + w * 4 > bgra.len() {
                break;
            }
            for x in 0..w {
                let si = s_off + x * 4;
                let di = d_off + x * 4;
                dst[di] = bgra[si + 2];
                dst[di + 1] = bgra[si + 1];
                dst[di + 2] = bgra[si];
                dst[di + 3] = 255;
            }
        }
        c
    }

    pub fn save_png(&self, path: &Path) -> Result<(), String> {
        self.pixmap
            .save_png(path)
            .map_err(|e| format!("Gagal menyimpan PNG: {e}"))
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.pixmap.width() != w || self.pixmap.height() != h {
            self.pixmap = Pixmap::new(w, h).expect("pixmap resize");
        }
    }

    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }

    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }

    pub fn data(&self) -> &[u8] {
        self.pixmap.data()
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        self.pixmap.data_mut()
    }

    pub fn clear(&mut self, color: [u8; 4]) {
        self.pixmap
            .fill(Color::from_rgba8(color[0], color[1], color[2], color[3]));
    }

    pub fn fill_rect(&mut self, r: Rect, color: [u8; 4]) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        if let Some(rect) = tiny_skia::Rect::from_xywh(r.x, r.y, r.w, r.h) {
            let mut paint = Paint::default();
            paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
            paint.anti_alias = false;
            self.pixmap
                .fill_rect(rect, &paint, Transform::identity(), None);
        }
    }

    pub fn fill_rounded_rect(&mut self, r: Rect, radius: f32, color: [u8; 4]) {
        if let Some(path) = rounded_rect_path(r, radius) {
            let mut paint = Paint::default();
            paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
            paint.anti_alias = true;
            self.pixmap
                .fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn stroke_rounded_rect(&mut self, r: Rect, radius: f32, width: f32, color: [u8; 4]) {
        if let Some(path) = rounded_rect_path(r, radius) {
            let mut paint = Paint::default();
            paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
            paint.anti_alias = true;
            let mut stroke = Stroke::default();
            stroke.width = width;
            self.pixmap
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: [u8; 4]) {
        if radius <= 0.0 {
            return;
        }
        let mut pb = PathBuilder::new();
        pb.push_circle(cx, cy, radius);
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
            paint.anti_alias = true;
            self.pixmap
                .fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn stroke_circle(&mut self, cx: f32, cy: f32, radius: f32, width: f32, color: [u8; 4]) {
        if radius <= 0.0 {
            return;
        }
        let mut pb = PathBuilder::new();
        pb.push_circle(cx, cy, radius);
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
            paint.anti_alias = true;
            let mut stroke = Stroke::default();
            stroke.width = width;
            self.pixmap
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    pub fn draw_line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: [u8; 4]) {
        let mut pb = PathBuilder::new();
        pb.move_to(x1, y1);
        pb.line_to(x2, y2);
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
            paint.anti_alias = true;
            let mut stroke = Stroke::default();
            stroke.width = width;
            self.pixmap
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    pub fn fill_linear_gradient(&mut self, r: Rect, top: [u8; 4], bottom: [u8; 4]) {
        let Some(rect) = tiny_skia::Rect::from_xywh(r.x, r.y, r.w, r.h) else {
            return;
        };
        let stops = vec![
            GradientStop::new(0.0, Color::from_rgba8(top[0], top[1], top[2], top[3])),
            GradientStop::new(
                1.0,
                Color::from_rgba8(bottom[0], bottom[1], bottom[2], bottom[3]),
            ),
        ];
        if let Some(shader) = LinearGradient::new(
            Point::from_xy(r.x, r.y),
            Point::from_xy(r.x + r.w * 0.45, r.y + r.h),
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            let mut paint = Paint::default();
            paint.shader = shader;
            self.pixmap
                .fill_rect(rect, &paint, Transform::identity(), None);
        }
    }

    pub fn draw_wallpaper(&mut self, pal: &ThemePalette) {
        self.draw_wallpaper_styled(pal, "win11_bloom");
    }

    pub fn draw_wallpaper_styled(&mut self, pal: &ThemePalette, style: &str) {
        self.draw_wallpaper_with_image(pal, style, "");
    }

    pub fn draw_wallpaper_with_image(
        &mut self,
        pal: &ThemePalette,
        style: &str,
        image_path: &str,
    ) {
        let w = self.width() as f32;
        let h = self.height() as f32;

        if style == "image" && !image_path.trim().is_empty() {
            if let Ok(img) = Pixmap::load_png(image_path.trim()) {
                let sx = (w / img.width().max(1) as f32).max(h / img.height().max(1) as f32);
                let tx = (w - img.width() as f32 * sx) * 0.5;
                let ty = (h - img.height() as f32 * sx) * 0.5;
                let mut p = PixmapPaint::default();
                p.quality = tiny_skia::FilterQuality::Bilinear;
                self.pixmap.draw_pixmap(
                    0,
                    0,
                    img.as_ref(),
                    &p,
                    Transform::from_scale(sx, sx).post_translate(tx, ty),
                    None,
                );
                return;
            }
        }

        if style == "solid" {
            self.clear(pal.bg_base);
            return;
        }

        self.fill_linear_gradient(
            Rect::new(0.0, 0.0, w, h),
            pal.wallpaper_top,
            pal.wallpaper_bottom,
        );

        match style {
            "win11_bloom" => {
                // Iconic Windows 11 Bloom sculptural layered silk petals
                let cx = w * 0.50;
                let cy = h * 0.49;
                let base_r = h.min(w) * 0.34;
                let petal_outer = if pal.is_light {
                    [26, 118, 226, 95]
                } else {
                    [18, 92, 214, 125]
                };
                let petal_mid = [pal.accent_glow[0], pal.accent_glow[1], pal.accent_glow[2], 115];
                let petal_inner = [pal.accent[0], pal.accent[1], pal.accent[2], 95];
                let highlight = if pal.is_light {
                    [255, 255, 255, 110]
                } else {
                    [125, 218, 255, 70]
                };

                // Soft ambient radial halo
                self.fill_circle(cx, cy, base_r * 1.38, [petal_outer[0], petal_outer[1], petal_outer[2], 38]);

                // 6 sculptural folded bloom lobes
                let offsets: [(f32, f32, f32, [u8; 4]); 6] = [
                    (-0.42, -0.24, 0.78, petal_outer),
                    (0.44, -0.22, 0.76, petal_outer),
                    (-0.48, 0.24, 0.72, petal_mid),
                    (0.48, 0.24, 0.72, petal_mid),
                    (0.0, -0.44, 0.68, petal_inner),
                    (0.0, 0.36, 0.64, petal_inner),
                ];
                for (ox, oy, rad_k, col) in offsets {
                    let px = cx + base_r * ox;
                    let py = cy + base_r * oy;
                    let pr = base_r * rad_k;
                    self.fill_circle(px, py, pr, col);
                    self.stroke_circle(px, py, pr, 1.8, highlight);
                }
                // Center silk fold core
                self.fill_circle(cx, cy - base_r * 0.04, base_r * 0.42, highlight);
                self.fill_circle(
                    cx,
                    cy + base_r * 0.06,
                    base_r * 0.30,
                    [pal.accent_glow[0], pal.accent_glow[1], pal.accent_glow[2], 150],
                );
            }
            "nusantara" => {
                // Modern Indonesian Batik Kawung geometric emblem
                let step = 96.0f32;
                let motif_col = [pal.accent[0], pal.accent[1], pal.accent[2], 24];
                let dot_col = [pal.accent_glow[0], pal.accent_glow[1], pal.accent_glow[2], 36];
                let mut y = step * 0.5;
                while y < h + step {
                    let mut x = step * 0.5;
                    while x < w + step {
                        self.stroke_circle(x, y, step * 0.42, 1.3, motif_col);
                        self.fill_circle(x, y, 2.5, dot_col);
                        x += step;
                    }
                    y += step;
                }
                self.fill_circle(
                    w * 0.50,
                    h * 0.48,
                    h * 0.30,
                    [pal.accent[0], pal.accent[1], pal.accent[2], 32],
                );
            }
            "aurora" => {
                let c1 = [pal.accent[0], pal.accent[1], pal.accent[2], 44];
                let c2 = [pal.accent_glow[0], pal.accent_glow[1], pal.accent_glow[2], 34];
                let c3 = [pal.success[0], pal.success[1], pal.success[2], 26];
                self.fill_circle(w * 0.25, h * 0.28, (h * 0.42).max(180.0), c1);
                self.fill_circle(w * 0.62, h * 0.36, (h * 0.46).max(200.0), c2);
                self.fill_circle(w * 0.78, h * 0.72, (h * 0.38).max(160.0), c3);
                for i in 0..5 {
                    let y = h * (0.22 + i as f32 * 0.14);
                    self.draw_line(0.0, y, w, y - h * 0.12, 2.2, c2);
                }
            }
            "horizon" => {
                let glow = [pal.accent[0], pal.accent[1], pal.accent[2], 36];
                let rim = [pal.accent_glow[0], pal.accent_glow[1], pal.accent_glow[2], 70];
                let hy = h * 0.62;
                self.fill_circle(w * 0.50, hy, (h * 0.26).max(120.0), glow);
                self.fill_rect(
                    Rect::new(0.0, hy, w, h - hy),
                    [pal.bg_base[0], pal.bg_base[1], pal.bg_base[2], 190],
                );
                self.draw_line(0.0, hy, w, hy, 2.0, rim);
            }
            "waves" => {
                let w1 = [pal.accent[0], pal.accent[1], pal.accent[2], 32];
                let w2 = [pal.accent_glow[0], pal.accent_glow[1], pal.accent_glow[2], 26];
                for i in 0..8 {
                    let y0 = h * (0.18 + i as f32 * 0.10);
                    let mut pb = PathBuilder::new();
                    pb.move_to(0.0, y0);
                    pb.cubic_to(
                        w * 0.30,
                        y0 - 65.0,
                        w * 0.70,
                        y0 + 65.0,
                        w,
                        y0 - 10.0,
                    );
                    if let Some(path) = pb.finish() {
                        let mut paint = Paint::default();
                        let col = if i % 2 == 0 { w1 } else { w2 };
                        paint.set_color_rgba8(col[0], col[1], col[2], col[3]);
                        paint.anti_alias = true;
                        let mut stroke = Stroke::default();
                        stroke.width = 2.4;
                        self.pixmap
                            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                    }
                }
            }
            _ => {
                let glow_soft = [pal.accent[0], pal.accent[1], pal.accent[2], 22];
                let glow_faint = [pal.accent_glow[0], pal.accent_glow[1], pal.accent_glow[2], 14];
                self.fill_circle(w * 0.82, h * 0.24, (h * 0.36).max(160.0), glow_faint);
                self.fill_circle(w * 0.16, h * 0.78, (h * 0.30).max(140.0), glow_faint);
                self.stroke_circle(w * 0.50, h * 0.50, (h * 0.38).max(180.0), 1.5, glow_soft);
                self.stroke_circle(w * 0.50, h * 0.50, (h * 0.26).max(120.0), 1.0, glow_soft);

                let grid_col = [pal.fg_muted[0], pal.fg_muted[1], pal.fg_muted[2], 12];
                let step = 72.0;
                let mut gx = step;
                while gx < w {
                    self.draw_line(gx, 0.0, gx, h, 1.0, grid_col);
                    gx += step;
                }
                let mut gy = step;
                while gy < h {
                    self.draw_line(0.0, gy, w, gy, 1.0, grid_col);
                    gy += step;
                }
            }
        }
    }

    pub fn draw_win11_card(&mut self, r: Rect, pal: &ThemePalette, mica: bool) {
        let mut fill = pal.bg_surface;
        fill[3] = if mica { 236 } else { 255 };
        self.fill_rounded_rect(r, 8.0, fill);
        self.stroke_rounded_rect(r, 8.0, 1.0, pal.border_subtle);
    }

    pub fn draw_win11_toggle(&mut self, r: Rect, on: bool, pal: &ThemePalette) {
        let rad = r.h * 0.5;
        if on {
            self.fill_rounded_rect(r, rad, pal.accent);
            let knob_r = (r.h * 0.32).max(4.0);
            let cx = r.x + r.w - rad;
            let cy = r.y + rad;
            self.fill_circle(cx, cy, knob_r, pal.contrast_on_accent());
        } else {
            self.fill_rounded_rect(r, rad, pal.bg_base);
            self.stroke_rounded_rect(r, rad, 1.4, pal.fg_muted);
            let knob_r = (r.h * 0.28).max(3.5);
            let cx = r.x + rad;
            let cy = r.y + rad;
            self.fill_circle(cx, cy, knob_r, pal.fg_muted);
        }
    }

    pub fn draw_win11_slider(&mut self, r: Rect, ratio_0_1: f32, pal: &ThemePalette) {
        let t = ratio_0_1.clamp(0.0, 1.0);
        let cy = r.y + r.h * 0.5;
        let track = Rect::new(r.x, cy - 2.5, r.w, 5.0);
        self.fill_rounded_rect(track, 2.5, pal.bg_base);
        self.stroke_rounded_rect(track, 2.5, 1.0, pal.border_subtle);
        let fill_w = (r.w * t).max(4.0);
        self.fill_rounded_rect(Rect::new(r.x, cy - 2.5, fill_w, 5.0), 2.5, pal.accent);
        let kx = (r.x + r.w * t).clamp(r.x + 7.0, r.x + r.w - 7.0);
        self.fill_circle(kx, cy, 8.0, pal.bg_elevated);
        self.stroke_circle(kx, cy, 8.0, 1.4, pal.border_subtle);
        self.fill_circle(kx, cy, 4.2, pal.accent);
    }

    pub fn draw_text(
        &mut self,
        fonts: &mut FontSystem,
        text: &str,
        x: f32,
        y: f32,
        size: f32,
        kind: FontKind,
        color: [u8; 4],
    ) -> f32 {
        self.draw_text_clipped(fonts, text, x, y, size, kind, color, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_clipped(
        &mut self,
        fonts: &mut FontSystem,
        text: &str,
        x: f32,
        y: f32,
        size: f32,
        kind: FontKind,
        color: [u8; 4],
        max_width: Option<f32>,
    ) -> f32 {
        let px_q = ((size * 2.0).round() as u16).max(8);
        let baseline = y + size * 0.85;
        let mut pen_x = x;
        let limit_x = max_width.map(|mw| x + mw).unwrap_or(f32::INFINITY);

        let buf_w = self.pixmap.width() as i32;
        let buf_h = self.pixmap.height() as i32;

        for ch in text.chars() {
            let (metrics, bitmap) = {
                let (m, b) = fonts.rasterize(kind, px_q, ch);
                (*m, b.clone())
            };

            if pen_x + metrics.advance_width > limit_x {
                break;
            }

            if metrics.width > 0 && metrics.height > 0 {
                let gx0 = (pen_x + metrics.xmin as f32).round() as i32;
                let gy0 = (baseline - metrics.height as f32 - metrics.ymin as f32).round() as i32;
                let pixels = self.pixmap.data_mut();
                let src_a_global = color[3] as u32;

                for row in 0..metrics.height {
                    let py = gy0 + row as i32;
                    if py < 0 || py >= buf_h {
                        continue;
                    }
                    let row_off = (py as usize) * (buf_w as usize);
                    let bm_off = row * metrics.width;
                    for col in 0..metrics.width {
                        let px = gx0 + col as i32;
                        if px < 0 || px >= buf_w {
                            continue;
                        }
                        let cov = bitmap[bm_off + col] as u32;
                        if cov == 0 {
                            continue;
                        }
                        let alpha = (cov * src_a_global + 127) / 255;
                        if alpha == 0 {
                            continue;
                        }
                        let idx = (row_off + px as usize) * 4;
                        let inv_a = 255 - alpha;
                        // tiny-skia Pixmap stores premultiplied RGBA
                        let sr = (color[0] as u32 * alpha + 127) / 255;
                        let sg = (color[1] as u32 * alpha + 127) / 255;
                        let sb = (color[2] as u32 * alpha + 127) / 255;

                        let dr = pixels[idx] as u32;
                        let dg = pixels[idx + 1] as u32;
                        let db = pixels[idx + 2] as u32;
                        let da = pixels[idx + 3] as u32;

                        pixels[idx] = (sr + (dr * inv_a + 127) / 255).min(255) as u8;
                        pixels[idx + 1] = (sg + (dg * inv_a + 127) / 255).min(255) as u8;
                        pixels[idx + 2] = (sb + (db * inv_a + 127) / 255).min(255) as u8;
                        pixels[idx + 3] = (alpha + (da * inv_a + 127) / 255).min(255) as u8;
                    }
                }
            }

            pen_x += metrics.advance_width;
        }

        pen_x - x
    }

    pub fn draw_icon_win11_start(&mut self, r: Rect, accent: [u8; 4], glow: [u8; 4]) {
        let gap = (r.w * 0.10).max(1.8);
        let pad = r.w * 0.10;
        let sq = ((r.w - 2.0 * pad - gap) * 0.5).max(3.0);
        let x0 = r.x + pad;
        let y0 = r.y + pad;
        self.fill_rounded_rect(Rect::new(x0, y0, sq, sq), 2.2, accent);
        self.fill_rounded_rect(Rect::new(x0 + sq + gap, y0, sq, sq), 2.2, accent);
        self.fill_rounded_rect(Rect::new(x0, y0 + sq + gap, sq, sq), 2.2, glow);
        self.fill_rounded_rect(Rect::new(x0 + sq + gap, y0 + sq + gap, sq, sq), 2.2, glow);
    }

    pub fn draw_icon_search(&mut self, r: Rect, fg: [u8; 4], accent: [u8; 4]) {
        let cx = r.x + r.w * 0.44;
        let cy = r.y + r.h * 0.44;
        let rad = r.w.min(r.h) * 0.28;
        self.stroke_circle(cx, cy, rad, 2.0, accent);
        self.draw_line(
            cx + rad * 0.72,
            cy + rad * 0.72,
            r.x + r.w * 0.84,
            r.y + r.h * 0.84,
            2.2,
            fg,
        );
    }

    pub fn draw_icon_taskview(&mut self, r: Rect, fg: [u8; 4], accent: [u8; 4]) {
        let back = Rect::new(r.x + r.w * 0.28, r.y + r.h * 0.14, r.w * 0.56, r.h * 0.52);
        self.stroke_rounded_rect(back, 3.0, 1.6, fg);
        let front = Rect::new(r.x + r.w * 0.12, r.y + r.h * 0.34, r.w * 0.58, r.h * 0.52);
        self.fill_rounded_rect(front, 3.5, accent);
    }

    pub fn draw_icon_konsole(&mut self, r: Rect, accent: [u8; 4], fg: [u8; 4]) {
        self.draw_icon_terminal(r, accent, fg);
        // Fish tail / shell spark dot in top-right corner
        self.fill_circle(r.x + r.w * 0.78, r.y + r.h * 0.26, 2.2, [52, 211, 153, 255]);
    }

    pub fn draw_icon_dolphin(&mut self, r: Rect, accent: [u8; 4]) {
        let tab = Rect::new(r.x + 1.0, r.y + r.h * 0.14, r.w * 0.42, r.h * 0.22);
        self.fill_rounded_rect(tab, 3.5, accent);
        // Subtle white document peeking inside folder
        self.fill_rounded_rect(
            Rect::new(r.x + r.w * 0.14, r.y + r.h * 0.22, r.w * 0.72, r.h * 0.22),
            2.0,
            [245, 248, 252, 240],
        );
        let body = Rect::new(r.x + 1.0, r.y + r.h * 0.30, r.w - 2.0, r.h * 0.58);
        self.fill_rounded_rect(body, 4.5, accent);
    }

    pub fn draw_icon_kate(&mut self, r: Rect, accent: [u8; 4], fg: [u8; 4]) {
        let sheet = Rect::new(r.x + r.w * 0.14, r.y + r.h * 0.08, r.w * 0.72, r.h * 0.84);
        self.fill_rounded_rect(sheet, 4.0, [30, 38, 54, 255]);
        self.stroke_rounded_rect(sheet, 4.0, 1.5, accent);
        self.draw_line(
            sheet.x + 4.0,
            sheet.y + sheet.h * 0.32,
            sheet.x + sheet.w - 5.0,
            sheet.y + sheet.h * 0.32,
            1.8,
            accent,
        );
        self.draw_line(
            sheet.x + 4.0,
            sheet.y + sheet.h * 0.54,
            sheet.x + sheet.w * 0.76,
            sheet.y + sheet.h * 0.54,
            1.8,
            fg,
        );
        self.draw_line(
            sheet.x + 4.0,
            sheet.y + sheet.h * 0.74,
            sheet.x + sheet.w * 0.56,
            sheet.y + sheet.h * 0.74,
            1.8,
            [252, 200, 66, 255],
        );
    }

    pub fn draw_icon_terminal(&mut self, r: Rect, accent: [u8; 4], fg: [u8; 4]) {
        self.fill_rounded_rect(r, 5.5, [20, 25, 34, 255]);
        self.stroke_rounded_rect(r, 5.5, 1.5, accent);
        let pad = r.w * 0.24;
        let cx = r.x + pad;
        let cy = r.y + r.h * 0.36;
        self.draw_line(cx, cy, cx + r.w * 0.18, cy + r.h * 0.14, 2.0, accent);
        self.draw_line(
            cx + r.w * 0.18,
            cy + r.h * 0.14,
            cx,
            cy + r.h * 0.28,
            2.0,
            accent,
        );
        self.draw_line(
            cx + r.w * 0.26,
            cy + r.h * 0.28,
            cx + r.w * 0.50,
            cy + r.h * 0.28,
            2.0,
            fg,
        );
    }

    pub fn draw_icon_folder(&mut self, r: Rect, color: [u8; 4]) {
        self.draw_icon_dolphin(r, color);
    }

    pub fn draw_icon_file(&mut self, r: Rect, color: [u8; 4], accent: [u8; 4]) {
        let body = Rect::new(r.x + r.w * 0.14, r.y + r.h * 0.08, r.w * 0.72, r.h * 0.84);
        self.fill_rounded_rect(body, 3.0, color);
        self.draw_line(
            body.x + 4.0,
            body.y + body.h * 0.38,
            body.x + body.w - 4.0,
            body.y + body.h * 0.38,
            1.5,
            accent,
        );
        self.draw_line(
            body.x + 4.0,
            body.y + body.h * 0.62,
            body.x + body.w * 0.70,
            body.y + body.h * 0.62,
            1.5,
            accent,
        );
    }

    pub fn draw_icon_settings(&mut self, r: Rect, accent: [u8; 4], bg: [u8; 4]) {
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        let rad = r.w.min(r.h) * 0.34;
        self.stroke_circle(cx, cy, rad, 3.2, accent);
        self.fill_circle(cx, cy, rad * 0.38, bg);
        self.stroke_circle(cx, cy, rad * 0.42, 1.8, accent);
    }

    pub fn draw_icon_karsa(&mut self, r: Rect, accent: [u8; 4], glow: [u8; 4]) {
        self.draw_icon_win11_start(r, accent, glow);
    }

    pub fn draw_icon_airplane(
        &mut self,
        r: Rect,
        active: bool,
        accent: [u8; 4],
        muted: [u8; 4],
    ) {
        let col = if active { accent } else { muted };
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        self.draw_line(cx, r.y + r.h * 0.16, cx, r.y + r.h * 0.84, 2.2, col);
        self.draw_line(r.x + r.w * 0.16, cy + 1.5, cx, cy - 2.5, 2.0, col);
        self.draw_line(cx, cy - 2.5, r.x + r.w * 0.84, cy + 1.5, 2.0, col);
        self.draw_line(
            r.x + r.w * 0.34,
            r.y + r.h * 0.80,
            r.x + r.w * 0.66,
            r.y + r.h * 0.80,
            1.8,
            col,
        );
    }

    pub fn draw_icon_wifi(
        &mut self,
        r: Rect,
        strength_0_4: u8,
        enabled: bool,
        accent: [u8; 4],
        muted: [u8; 4],
    ) {
        let cx = r.x + r.w * 0.5;
        let by = r.y + r.h * 0.80;
        let dot_col = if enabled && strength_0_4 > 0 {
            accent
        } else {
            muted
        };
        self.fill_circle(cx, by, (r.w * 0.10).max(1.8), dot_col);
        for bar in 1..=3u8 {
            let col = if enabled && strength_0_4 >= bar {
                accent
            } else {
                muted
            };
            let span = r.w * (0.16 * bar as f32);
            let dy = by - r.h * (0.18 * bar as f32);
            self.draw_line(cx - span, dy + 2.0, cx, dy - 1.5, 1.8, col);
            self.draw_line(cx, dy - 1.5, cx + span, dy + 2.0, 1.8, col);
        }
        if !enabled {
            self.draw_line(
                r.x + 2.0,
                r.y + 2.0,
                r.x + r.w - 2.0,
                r.y + r.h - 2.0,
                1.8,
                [239, 68, 68, 255],
            );
        }
    }

    pub fn draw_icon_hotspot(&mut self, r: Rect, active: bool, accent: [u8; 4], muted: [u8; 4]) {
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.45;
        let col = if active { accent } else { muted };
        self.fill_circle(cx, cy, 2.5, col);
        self.stroke_circle(cx, cy, r.w * 0.28, 1.6, col);
        self.stroke_circle(cx, cy, r.w * 0.44, 1.4, col);
        self.draw_line(cx, cy + 2.0, cx, r.y + r.h * 0.90, 2.0, col);
    }

    pub fn draw_icon_bluetooth(&mut self, r: Rect, powered: bool, accent: [u8; 4], muted: [u8; 4]) {
        let col = if powered { accent } else { muted };
        let cx = r.x + r.w * 0.46;
        let top = r.y + r.h * 0.14;
        let mid = r.y + r.h * 0.50;
        let bot = r.y + r.h * 0.86;
        let dx = r.w * 0.28;
        self.draw_line(cx, top, cx, bot, 1.8, col);
        self.draw_line(cx, top, cx + dx, (top + mid) * 0.5, 1.6, col);
        self.draw_line(
            cx + dx,
            (top + mid) * 0.5,
            cx - dx * 0.65,
            mid + r.h * 0.15,
            1.6,
            col,
        );
        self.draw_line(cx, bot, cx + dx, (mid + bot) * 0.5, 1.6, col);
        self.draw_line(
            cx + dx,
            (mid + bot) * 0.5,
            cx - dx * 0.65,
            mid - r.h * 0.15,
            1.6,
            col,
        );
    }

    pub fn draw_icon_volume(
        &mut self,
        r: Rect,
        pct: u8,
        muted: bool,
        accent: [u8; 4],
        muted_col: [u8; 4],
    ) {
        let col = if muted { muted_col } else { accent };
        let bx = r.x + r.w * 0.14;
        let cy = r.y + r.h * 0.50;
        self.fill_rect(Rect::new(bx, cy - r.h * 0.16, r.w * 0.20, r.h * 0.32), col);
        self.fill_rect(
            Rect::new(bx + r.w * 0.18, cy - r.h * 0.28, r.w * 0.14, r.h * 0.56),
            col,
        );
        if muted {
            self.draw_line(
                r.x + r.w * 0.58,
                cy - 4.0,
                r.x + r.w * 0.88,
                cy + 4.0,
                1.8,
                [239, 68, 68, 255],
            );
            self.draw_line(
                r.x + r.w * 0.88,
                cy - 4.0,
                r.x + r.w * 0.58,
                cy + 4.0,
                1.8,
                [239, 68, 68, 255],
            );
        } else {
            if pct > 10 {
                self.draw_line(r.x + r.w * 0.62, cy - 3.0, r.x + r.w * 0.68, cy, 1.7, col);
                self.draw_line(r.x + r.w * 0.68, cy, r.x + r.w * 0.62, cy + 3.0, 1.7, col);
            }
            if pct > 50 {
                self.draw_line(r.x + r.w * 0.76, cy - 5.5, r.x + r.w * 0.84, cy, 1.7, col);
                self.draw_line(r.x + r.w * 0.84, cy, r.x + r.w * 0.76, cy + 5.5, 1.7, col);
            }
        }
    }

    pub fn draw_icon_battery(&mut self, r: Rect, pct: u8, accent: [u8; 4], fg: [u8; 4]) {
        let body = Rect::new(r.x + 1.0, r.y + r.h * 0.24, r.w * 0.82, r.h * 0.52);
        self.stroke_rounded_rect(body, 2.5, 1.5, fg);
        self.fill_rect(
            Rect::new(
                body.x + body.w,
                r.y + r.h * 0.38,
                (r.w * 0.12).max(2.0),
                r.h * 0.24,
            ),
            fg,
        );
        let fill_w = ((body.w - 4.0) * (pct.min(100) as f32 / 100.0)).max(2.0);
        let fill_col = if pct < 20 {
            [239, 68, 68, 255]
        } else {
            accent
        };
        self.fill_rect(
            Rect::new(body.x + 2.0, body.y + 2.0, fill_w, body.h - 4.0),
            fill_col,
        );
    }

    pub fn draw_icon_bell(&mut self, r: Rect, has_unread: bool, accent: [u8; 4], fg: [u8; 4]) {
        let cx = r.x + r.w * 0.50;
        let dome = Rect::new(r.x + r.w * 0.24, r.y + r.h * 0.18, r.w * 0.52, r.h * 0.50);
        self.fill_rounded_rect(dome, 5.0, fg);
        self.fill_rect(
            Rect::new(r.x + r.w * 0.16, r.y + r.h * 0.62, r.w * 0.68, r.h * 0.12),
            fg,
        );
        self.fill_circle(cx, r.y + r.h * 0.80, 2.0, fg);
        if has_unread {
            self.fill_circle(r.x + r.w * 0.78, r.y + r.h * 0.24, 3.2, accent);
        }
    }

    pub fn draw_icon_monitor(&mut self, r: Rect, accent: [u8; 4], fg: [u8; 4]) {
        self.fill_rounded_rect(r, 5.0, [20, 28, 42, 255]);
        self.stroke_rounded_rect(r, 5.0, 1.4, accent);
        let y0 = r.y + r.h * 0.62;
        self.draw_line(r.x + 3.0, y0, r.x + r.w * 0.34, y0, 1.6, fg);
        self.draw_line(
            r.x + r.w * 0.34,
            y0,
            r.x + r.w * 0.48,
            r.y + r.h * 0.24,
            1.8,
            accent,
        );
        self.draw_line(
            r.x + r.w * 0.48,
            r.y + r.h * 0.24,
            r.x + r.w * 0.64,
            r.y + r.h * 0.74,
            1.8,
            accent,
        );
        self.draw_line(
            r.x + r.w * 0.64,
            r.y + r.h * 0.74,
            r.x + r.w - 3.0,
            y0 - 2.0,
            1.6,
            fg,
        );
    }

    pub fn draw_icon_editor(&mut self, r: Rect, accent: [u8; 4], fg: [u8; 4]) {
        self.draw_icon_kate(r, accent, fg);
    }

    pub fn draw_icon_lock(&mut self, r: Rect, accent: [u8; 4]) {
        let shackle = Rect::new(r.x + r.w * 0.28, r.y + r.h * 0.12, r.w * 0.44, r.h * 0.38);
        self.stroke_rounded_rect(shackle, 5.0, 2.0, accent);
        let body = Rect::new(r.x + r.w * 0.18, r.y + r.h * 0.42, r.w * 0.64, r.h * 0.46);
        self.fill_rounded_rect(body, 4.0, accent);
    }

    pub fn draw_cursor(&mut self, x: f32, y: f32, accent: [u8; 4]) {
        self.draw_cursor_sized(x, y, 24, accent);
    }

    pub fn draw_cursor_sized(&mut self, x: f32, y: f32, size_px: u8, accent: [u8; 4]) {
        let k = (size_px.clamp(20, 48) as f32) / 24.0;
        let mut pb = PathBuilder::new();
        pb.move_to(x, y);
        pb.line_to(x, y + 18.0 * k);
        pb.line_to(x + 4.5 * k, y + 13.5 * k);
        pb.line_to(x + 8.5 * k, y + 21.0 * k);
        pb.line_to(x + 11.2 * k, y + 19.6 * k);
        pb.line_to(x + 7.2 * k, y + 12.2 * k);
        pb.line_to(x + 13.5 * k, y + 12.2 * k);
        pb.close();
        if let Some(path) = pb.finish() {
            let mut fill = Paint::default();
            fill.set_color_rgba8(248, 250, 252, 255);
            fill.anti_alias = true;
            self.pixmap
                .fill_path(&path, &fill, FillRule::Winding, Transform::identity(), None);

            let mut stroke = Paint::default();
            stroke.set_color_rgba8(accent[0], accent[1], accent[2], 255);
            stroke.anti_alias = true;
            let mut st = Stroke::default();
            st.width = 1.6 * k.sqrt();
            self.pixmap
                .stroke_path(&path, &stroke, &st, Transform::identity(), None);
        }
    }
}

fn rounded_rect_path(r: Rect, radius: f32) -> Option<tiny_skia::Path> {
    if r.w <= 0.0 || r.h <= 0.0 {
        return None;
    }
    let rad = radius.min(r.w * 0.5).min(r.h * 0.5).max(0.0);
    if rad <= 0.5 {
        let mut pb = PathBuilder::new();
        if let Some(rect) = tiny_skia::Rect::from_xywh(r.x, r.y, r.w, r.h) {
            pb.push_rect(rect);
            return pb.finish();
        }
        return None;
    }
    let k = 0.55228475 * rad;
    let x0 = r.x;
    let y0 = r.y;
    let x1 = r.x + r.w;
    let y1 = r.y + r.h;

    let mut pb = PathBuilder::new();
    pb.move_to(x0 + rad, y0);
    pb.line_to(x1 - rad, y0);
    pb.cubic_to(x1 - rad + k, y0, x1, y0 + rad - k, x1, y0 + rad);
    pb.line_to(x1, y1 - rad);
    pb.cubic_to(x1, y1 - rad + k, x1 - rad + k, y1, x1 - rad, y1);
    pb.line_to(x0 + rad, y1);
    pb.cubic_to(x0 + rad - k, y1, x0, y1 - rad + k, x0, y1 - rad);
    pb.line_to(x0, y0 + rad);
    pb.cubic_to(x0, y0 + rad - k, x0 + rad - k, y0, x0 + rad, y0);
    pb.close();
    pb.finish()
}

/// Convert premultiplied RGBA (`tiny_skia::Pixmap`) to little-endian `Xrgb8888` (`[B, G, R, 0xFF]`).
pub fn rgba_to_bgra_xrgb(src_rgba: &[u8], dst_bgra: &mut [u8]) {
    for (src, dst) in src_rgba.chunks_exact(4).zip(dst_bgra.chunks_exact_mut(4)) {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = 255;
    }
}

/// Convert premultiplied RGBA (`tiny_skia::Pixmap`) to little-endian `Argb8888` (`[B, G, R, A]`).
pub fn rgba_to_bgra_argb(src_rgba: &[u8], dst_bgra: &mut [u8]) {
    for (src, dst) in src_rgba.chunks_exact(4).zip(dst_bgra.chunks_exact_mut(4)) {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = src[3];
    }
}

pub fn blend_rgba(base: [u8; 4], overlay: [u8; 4]) -> [u8; 4] {
    let a = overlay[3] as u32;
    let inv = 255 - a;
    [
        ((overlay[0] as u32 * a + base[0] as u32 * inv) / 255) as u8,
        ((overlay[1] as u32 * a + base[1] as u32 * inv) / 255) as u8,
        ((overlay[2] as u32 * a + base[2] as u32 * inv) / 255) as u8,
        255,
    ]
}

pub fn apply_bgra_display_filter(bgra: &mut [u8], brightness_pct: u8, night_light: bool) {
    apply_bgra_display_filter_ext(bgra, brightness_pct, night_light, 45);
}

/// Apply software brightness dimming and variable warm Night Light tint (`10..=100`) to a BGRA buffer.
pub fn apply_bgra_display_filter_ext(
    bgra: &mut [u8],
    brightness_pct: u8,
    night_light: bool,
    night_light_strength: u8,
) {
    let pct = brightness_pct.clamp(25, 100);
    if pct == 100 && !night_light {
        return;
    }
    let scale = (pct as u32 * 256) / 100;
    let strength = night_light_strength.clamp(10, 100) as u32;
    let b_drop = (strength * 96) / 100; // up to -96/256 blue
    let g_drop = (strength * 38) / 100; // up to -38/256 green
    let b_scale = if night_light {
        (scale * (256 - b_drop)) / 256
    } else {
        scale
    };
    let g_scale = if night_light {
        (scale * (256 - g_drop)) / 256
    } else {
        scale
    };
    let r_scale = scale;

    for px in bgra.chunks_exact_mut(4) {
        px[0] = ((px[0] as u32 * b_scale) >> 8).min(255) as u8;
        px[1] = ((px[1] as u32 * g_scale) >> 8).min(255) as u8;
        px[2] = ((px[2] as u32 * r_scale) >> 8).min(255) as u8;
    }
}
