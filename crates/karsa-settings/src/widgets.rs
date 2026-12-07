use crate::kcms::HitAction;
use karsa_core::ThemePalette;
use karsa_ui::{Canvas, FontKind, FontSystem, Rect};

pub struct PageLayout {
    pub x: f32,
    pub w: f32,
    pub viewport_top: f32,
    pub viewport_bottom: f32,
    pub cursor_y: f32,
    pub start_y: f32,
    pub mica: bool,
    pub hits: Vec<(HitAction, Rect)>,
}

impl PageLayout {
    pub fn new(
        x: f32,
        w: f32,
        viewport_top: f32,
        viewport_bottom: f32,
        scroll_y: f32,
        mica: bool,
    ) -> Self {
        let start_y = viewport_top + 6.0 - scroll_y;
        Self {
            x,
            w,
            viewport_top,
            viewport_bottom,
            cursor_y: start_y,
            start_y,
            mica,
            hits: Vec::new(),
        }
    }

    pub fn total_content_height(&self) -> f32 {
        (self.cursor_y - self.start_y + 24.0).max(0.0)
    }

    fn visible(&self, y: f32, h: f32) -> bool {
        y + h >= self.viewport_top && y <= self.viewport_bottom
    }

    fn push_hit(&mut self, act: HitAction, r: Rect) {
        let cy0 = r.y.max(self.viewport_top);
        let cy1 = (r.y + r.h).min(self.viewport_bottom);
        if cy1 > cy0 {
            self.hits
                .push((act, Rect::new(r.x, cy0, r.w, cy1 - cy0)));
        }
    }

    pub fn section_title(&mut self, canvas: &mut Canvas, fonts: &mut FontSystem, title: &str, pal: &ThemePalette) {
        let y = self.cursor_y + 4.0;
        if self.visible(y, 24.0) && y >= self.viewport_top - 4.0 {
            canvas.draw_text(
                fonts,
                title,
                self.x,
                y,
                13.0,
                FontKind::Bold,
                pal.accent,
            );
        }
        self.cursor_y += 28.0;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn toggle_card(
        &mut self,
        canvas: &mut Canvas,
        fonts: &mut FontSystem,
        title: &str,
        subtitle: &str,
        on: bool,
        action: HitAction,
        pal: &ThemePalette,
    ) {
        let h = 62.0;
        let r = Rect::new(self.x, self.cursor_y, self.w, h);
        if self.visible(r.y, r.h) {
            canvas.draw_win11_card(r, pal, self.mica);
            canvas.draw_text_clipped(
                fonts,
                title,
                r.x + 18.0,
                r.y + 12.0,
                13.5,
                FontKind::Bold,
                pal.fg_primary,
                Some(r.w - 110.0),
            );
            canvas.draw_text_clipped(
                fonts,
                subtitle,
                r.x + 18.0,
                r.y + 34.0,
                11.5,
                FontKind::Regular,
                pal.fg_muted,
                Some(r.w - 110.0),
            );
            let tog = Rect::new(r.x + r.w - 64.0, r.y + 20.0, 44.0, 22.0);
            canvas.draw_win11_toggle(tog, on, pal);
            self.push_hit(action, r);
        }
        self.cursor_y += h + 8.0;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn slider_card<F: FnOnce(Rect) -> HitAction>(
        &mut self,
        canvas: &mut Canvas,
        fonts: &mut FontSystem,
        title: &str,
        value_label: &str,
        ratio_0_1: f32,
        make_action: F,
        extra_btn: Option<(&str, bool, HitAction)>,
        pal: &ThemePalette,
    ) {
        let h = 64.0;
        let r = Rect::new(self.x, self.cursor_y, self.w, h);
        if self.visible(r.y, r.h) {
            canvas.draw_win11_card(r, pal, self.mica);
            canvas.draw_text_clipped(
                fonts,
                title,
                r.x + 18.0,
                r.y + 11.0,
                13.5,
                FontKind::Bold,
                pal.fg_primary,
                Some(r.w * 0.44),
            );
            canvas.draw_text(
                fonts,
                value_label,
                r.x + 18.0,
                r.y + 34.0,
                12.0,
                FontKind::Mono,
                pal.accent,
            );

            let right_reserve = if extra_btn.is_some() { 112.0 } else { 24.0 };
            let sl_w = (r.w * 0.46 - right_reserve * 0.4).clamp(140.0, 280.0);
            let sl = Rect::new(r.x + r.w - sl_w - right_reserve, r.y + 20.0, sl_w, 24.0);
            canvas.draw_win11_slider(sl, ratio_0_1, pal);
            self.push_hit(make_action(sl), sl);

            if let Some((blbl, active, bact)) = extra_btn {
                let br = Rect::new(r.x + r.w - 96.0, r.y + 17.0, 80.0, 30.0);
                canvas.fill_rounded_rect(
                    br,
                    7.0,
                    if active { pal.accent } else { pal.bg_elevated },
                );
                let bw = fonts.measure_text(blbl, 11.5, FontKind::Bold);
                canvas.draw_text(
                    fonts,
                    blbl,
                    br.x + (br.w - bw) * 0.5,
                    br.y + 8.0,
                    11.5,
                    FontKind::Bold,
                    if active {
                        pal.contrast_on_accent()
                    } else {
                        pal.fg_primary
                    },
                );
                self.push_hit(bact, br);
            }
        }
        self.cursor_y += h + 8.0;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn choice_pills_card(
        &mut self,
        canvas: &mut Canvas,
        fonts: &mut FontSystem,
        title: &str,
        subtitle: &str,
        choices: &[(String, bool, HitAction)],
        pal: &ThemePalette,
    ) {
        let per_row = 4usize.min(choices.len().max(1));
        let rows = choices.len().div_ceil(per_row).max(1);
        let h = 58.0 + (rows as f32) * 38.0;
        let r = Rect::new(self.x, self.cursor_y, self.w, h);
        if self.visible(r.y, r.h) {
            canvas.draw_win11_card(r, pal, self.mica);
            canvas.draw_text_clipped(
                fonts,
                title,
                r.x + 18.0,
                r.y + 11.0,
                13.5,
                FontKind::Bold,
                pal.fg_primary,
                Some(r.w - 36.0),
            );
            canvas.draw_text_clipped(
                fonts,
                subtitle,
                r.x + 18.0,
                r.y + 31.0,
                11.5,
                FontKind::Regular,
                pal.fg_muted,
                Some(r.w - 36.0),
            );

            let gap = 8.0f32;
            let pill_w = ((r.w - 36.0 - gap * (per_row as f32 - 1.0)) / per_row as f32).max(70.0);
            for (idx, (lbl, active, act)) in choices.iter().enumerate() {
                let col = (idx % per_row) as f32;
                let row = (idx / per_row) as f32;
                let pr = Rect::new(
                    r.x + 18.0 + col * (pill_w + gap),
                    r.y + 52.0 + row * 36.0,
                    pill_w,
                    30.0,
                );
                canvas.fill_rounded_rect(
                    pr,
                    7.0,
                    if *active { pal.accent } else { pal.bg_elevated },
                );
                if !*active {
                    canvas.stroke_rounded_rect(pr, 7.0, 1.0, pal.border_subtle);
                }
                let lw = fonts.measure_text(lbl, 11.5, FontKind::Bold);
                let tx = (pr.x + (pr.w - lw) * 0.5).max(pr.x + 6.0);
                canvas.draw_text_clipped(
                    fonts,
                    lbl,
                    tx,
                    pr.y + 8.0,
                    11.5,
                    FontKind::Bold,
                    if *active {
                        pal.contrast_on_accent()
                    } else {
                        pal.fg_primary
                    },
                    Some(pr.w - 12.0),
                );
                self.push_hit(act.clone(), pr);
            }
        }
        self.cursor_y += h + 8.0;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_input_card(
        &mut self,
        canvas: &mut Canvas,
        fonts: &mut FontSystem,
        title: &str,
        display_value: &str,
        placeholder: &str,
        focused: bool,
        focus_action: HitAction,
        submit_btn: Option<(&str, HitAction)>,
        pal: &ThemePalette,
    ) {
        let h = 64.0;
        let r = Rect::new(self.x, self.cursor_y, self.w, h);
        if self.visible(r.y, r.h) {
            canvas.draw_win11_card(r, pal, self.mica);
            canvas.draw_text(
                fonts,
                title,
                r.x + 18.0,
                r.y + 23.0,
                13.0,
                FontKind::Bold,
                pal.fg_primary,
            );

            let btn_reserve = if submit_btn.is_some() { 118.0 } else { 0.0 };
            let box_w = (r.w * 0.52 - btn_reserve * 0.5).clamp(160.0, 340.0);
            let ibox = Rect::new(r.x + r.w - box_w - btn_reserve - 18.0, r.y + 14.0, box_w, 36.0);
            canvas.fill_rounded_rect(ibox, 7.0, pal.bg_base);
            canvas.stroke_rounded_rect(
                ibox,
                7.0,
                if focused { 1.8 } else { 1.0 },
                if focused { pal.accent } else { pal.border_subtle },
            );
            let txt = if display_value.is_empty() && !focused {
                placeholder.to_string()
            } else if focused {
                format!("{display_value}|")
            } else {
                display_value.to_string()
            };
            canvas.draw_text_clipped(
                fonts,
                &txt,
                ibox.x + 12.0,
                ibox.y + 10.5,
                12.5,
                FontKind::Regular,
                if display_value.is_empty() && !focused {
                    pal.fg_muted
                } else {
                    pal.fg_primary
                },
                Some(ibox.w - 24.0),
            );
            self.push_hit(focus_action, ibox);

            if let Some((blbl, bact)) = submit_btn {
                let br = Rect::new(r.x + r.w - 126.0, r.y + 14.0, 108.0, 36.0);
                canvas.fill_rounded_rect(br, 7.0, pal.accent);
                let bw = fonts.measure_text(blbl, 12.0, FontKind::Bold);
                canvas.draw_text(
                    fonts,
                    blbl,
                    br.x + (br.w - bw) * 0.5,
                    br.y + 11.0,
                    12.0,
                    FontKind::Bold,
                    pal.contrast_on_accent(),
                );
                self.push_hit(bact, br);
            }
        }
        self.cursor_y += h + 8.0;
    }

    pub fn info_kv_card(
        &mut self,
        canvas: &mut Canvas,
        fonts: &mut FontSystem,
        rows: &[(&str, String)],
        pal: &ThemePalette,
    ) {
        let h = 18.0 + (rows.len() as f32) * 26.0;
        let r = Rect::new(self.x, self.cursor_y, self.w, h);
        if self.visible(r.y, r.h) {
            canvas.draw_win11_card(r, pal, self.mica);
            for (idx, (k, v)) in rows.iter().enumerate() {
                let ry = r.y + 12.0 + (idx as f32) * 26.0;
                canvas.draw_text(
                    fonts,
                    k,
                    r.x + 18.0,
                    ry,
                    12.5,
                    FontKind::Bold,
                    pal.fg_muted,
                );
                canvas.draw_text_clipped(
                    fonts,
                    v,
                    r.x + 210.0,
                    ry,
                    12.5,
                    FontKind::Bold,
                    pal.fg_primary,
                    Some((r.w - 228.0).max(80.0)),
                );
            }
        }
        self.cursor_y += h + 8.0;
    }

    pub fn action_buttons_row(
        &mut self,
        canvas: &mut Canvas,
        fonts: &mut FontSystem,
        buttons: &[(&str, bool, HitAction)],
        pal: &ThemePalette,
    ) {
        let h = 38.0;
        let y = self.cursor_y;
        if self.visible(y, h) {
            let gap = 10.0f32;
            let n = buttons.len().max(1) as f32;
            let bw = ((self.w - gap * (n - 1.0)) / n).min(210.0);
            for (i, (lbl, accent_style, act)) in buttons.iter().enumerate() {
                let br = Rect::new(self.x + (i as f32) * (bw + gap), y, bw, 34.0);
                canvas.fill_rounded_rect(
                    br,
                    7.0,
                    if *accent_style {
                        pal.accent
                    } else {
                        pal.bg_elevated
                    },
                );
                if !*accent_style {
                    canvas.stroke_rounded_rect(br, 7.0, 1.0, pal.border_subtle);
                }
                let lw = fonts.measure_text(lbl, 12.0, FontKind::Bold);
                canvas.draw_text_clipped(
                    fonts,
                    lbl,
                    (br.x + (br.w - lw) * 0.5).max(br.x + 8.0),
                    br.y + 9.5,
                    12.0,
                    FontKind::Bold,
                    if *accent_style {
                        pal.contrast_on_accent()
                    } else {
                        pal.fg_primary
                    },
                    Some(br.w - 16.0),
                );
                self.push_hit(act.clone(), br);
            }
        }
        self.cursor_y += h + 8.0;
    }
}
