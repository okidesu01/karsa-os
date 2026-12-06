use karsa_client::{run_karsa_app, AppAction, KarsaApp, KarsaKeysym, KarsaModifiers, MOUSE_LEFT};
use karsa_core::{push_notification, ConfigWatcher, KarsaConfig};
use karsa_ui::{Canvas, FontKind, FontSystem, Rect};
use std::fs;
use std::path::PathBuf;

const FONT_SIZE: f32 = 13.5;

struct KarsaEditorApp {
    path: Option<PathBuf>,
    lines: Vec<String>,
    cur_line: usize,
    cur_col: usize,
    scroll_line: usize,
    modified: bool,
    status: String,
    config: KarsaConfig,
    watcher: ConfigWatcher,
    char_w: f32,
    line_h: f32,

    btn_new: Rect,
    btn_save: Rect,
}

impl KarsaEditorApp {
    fn new(path: Option<PathBuf>) -> Self {
        let mut fonts = FontSystem::new();
        let (char_w, line_h) = fonts.mono_advance(FONT_SIZE);
        let mut lines = vec![String::new()];
        let mut status = "Dokumen baru (Ctrl+S untuk menyimpan).".to_string();
        if let Some(ref p) = path {
            if let Ok(txt) = fs::read_to_string(p) {
                lines = txt.lines().map(str::to_string).collect();
                if lines.is_empty() {
                    lines.push(String::new());
                }
                status = format!("Membuka {}", p.display());
            }
        }
        Self {
            path,
            lines,
            cur_line: 0,
            cur_col: 0,
            scroll_line: 0,
            modified: false,
            status,
            config: KarsaConfig::load(),
            watcher: ConfigWatcher::new(),
            char_w,
            line_h: line_h + 2.0,
            btn_new: Rect::default(),
            btn_save: Rect::default(),
        }
    }

    fn save_file(&mut self) {
        let target = self.path.clone().unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/home/karsa".to_string());
            PathBuf::from(home).join("Dokumen").join("catatan-karsa.txt")
        });
        if let Some(parent) = target.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let body = self.lines.join("\n") + "\n";
        match fs::write(&target, body) {
            Ok(_) => {
                self.path = Some(target.clone());
                self.modified = false;
                self.status = format!("Tersimpan: {}", target.display());
                push_notification("editor", "Berkas Tersimpan", &self.status);
            }
            Err(e) => self.status = format!("Gagal menyimpan: {e}"),
        }
    }

    fn byte_index_at_col(line: &str, char_col: usize) -> usize {
        line.char_indices()
            .nth(char_col)
            .map(|(idx, _)| idx)
            .unwrap_or(line.len())
    }
}

impl KarsaApp for KarsaEditorApp {
    fn title(&self) -> String {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Tanpa Judul".to_string());
        format!("Karsa Editor — {name}{}", if self.modified { " *" } else { "" })
    }

    fn app_id(&self) -> String {
        "karsa-editor".to_string()
    }

    fn initial_size(&self) -> (u32, u32) {
        (860, 580)
    }

    fn on_key(&mut self, keysym: KarsaKeysym, utf8: Option<String>, mods: KarsaModifiers) -> AppAction {
        if mods.ctrl && (keysym == KarsaKeysym::s || keysym == KarsaKeysym::S) {
            self.save_file();
            return AppAction::Redraw;
        }
        if mods.ctrl && (keysym == KarsaKeysym::n || keysym == KarsaKeysym::N) {
            self.path = None;
            self.lines = vec![String::new()];
            self.cur_line = 0;
            self.cur_col = 0;
            self.scroll_line = 0;
            self.modified = false;
            self.status = "Dokumen baru dibuat.".to_string();
            return AppAction::Redraw;
        }

        match keysym {
            KarsaKeysym::Up => {
                if self.cur_line > 0 {
                    self.cur_line -= 1;
                    self.cur_col = self.cur_col.min(self.lines[self.cur_line].chars().count());
                    if self.cur_line < self.scroll_line {
                        self.scroll_line = self.cur_line;
                    }
                    return AppAction::Redraw;
                }
            }
            KarsaKeysym::Down => {
                if self.cur_line + 1 < self.lines.len() {
                    self.cur_line += 1;
                    self.cur_col = self.cur_col.min(self.lines[self.cur_line].chars().count());
                    return AppAction::Redraw;
                }
            }
            KarsaKeysym::Left => {
                if self.cur_col > 0 {
                    self.cur_col -= 1;
                    return AppAction::Redraw;
                } else if self.cur_line > 0 {
                    self.cur_line -= 1;
                    self.cur_col = self.lines[self.cur_line].chars().count();
                    return AppAction::Redraw;
                }
            }
            KarsaKeysym::Right => {
                let len = self.lines[self.cur_line].chars().count();
                if self.cur_col < len {
                    self.cur_col += 1;
                    return AppAction::Redraw;
                } else if self.cur_line + 1 < self.lines.len() {
                    self.cur_line += 1;
                    self.cur_col = 0;
                    return AppAction::Redraw;
                }
            }
            KarsaKeysym::Home => {
                self.cur_col = 0;
                return AppAction::Redraw;
            }
            KarsaKeysym::End => {
                self.cur_col = self.lines[self.cur_line].chars().count();
                return AppAction::Redraw;
            }
            KarsaKeysym::Return | KarsaKeysym::KP_Enter => {
                let bi = Self::byte_index_at_col(&self.lines[self.cur_line], self.cur_col);
                let tail = self.lines[self.cur_line].split_off(bi);
                self.cur_line += 1;
                self.lines.insert(self.cur_line, tail);
                self.cur_col = 0;
                self.modified = true;
                return AppAction::Redraw;
            }
            KarsaKeysym::BackSpace => {
                if self.cur_col > 0 {
                    let b_end = Self::byte_index_at_col(&self.lines[self.cur_line], self.cur_col);
                    let b_start = Self::byte_index_at_col(&self.lines[self.cur_line], self.cur_col - 1);
                    self.lines[self.cur_line].replace_range(b_start..b_end, "");
                    self.cur_col -= 1;
                    self.modified = true;
                    return AppAction::Redraw;
                } else if self.cur_line > 0 {
                    let cur = self.lines.remove(self.cur_line);
                    self.cur_line -= 1;
                    self.cur_col = self.lines[self.cur_line].chars().count();
                    self.lines[self.cur_line].push_str(&cur);
                    self.modified = true;
                    return AppAction::Redraw;
                }
            }
            KarsaKeysym::Tab => {
                let bi = Self::byte_index_at_col(&self.lines[self.cur_line], self.cur_col);
                self.lines[self.cur_line].insert_str(bi, "    ");
                self.cur_col += 4;
                self.modified = true;
                return AppAction::Redraw;
            }
            _ => {}
        }

        if let Some(t) = utf8 {
            if !t.is_empty() && t.chars().all(|c| !c.is_control()) {
                let bi = Self::byte_index_at_col(&self.lines[self.cur_line], self.cur_col);
                self.lines[self.cur_line].insert_str(bi, &t);
                self.cur_col += t.chars().count();
                self.modified = true;
                return AppAction::Redraw;
            }
        }
        AppAction::None
    }

    fn on_pointer_move(&mut self, _x: f64, _y: f64) -> bool {
        false
    }

    fn on_pointer_button(&mut self, x: f64, y: f64, button: u32, pressed: bool) -> AppAction {
        if !pressed || button != MOUSE_LEFT {
            return AppAction::None;
        }
        let px = x as f32;
        let py = y as f32;
        if self.btn_new.contains(px, py) {
            self.path = None;
            self.lines = vec![String::new()];
            self.cur_line = 0;
            self.cur_col = 0;
            self.scroll_line = 0;
            self.modified = false;
            self.status = "Dokumen baru.".to_string();
            return AppAction::Redraw;
        }
        if self.btn_save.contains(px, py) {
            self.save_file();
            return AppAction::Redraw;
        }
        if py > 48.0 {
            let clicked_row = ((py - 52.0) / self.line_h).floor().max(0.0) as usize + self.scroll_line;
            if clicked_row < self.lines.len() {
                self.cur_line = clicked_row;
                let col = ((px - 62.0) / self.char_w).round().max(0.0) as usize;
                self.cur_col = col.min(self.lines[self.cur_line].chars().count());
                return AppAction::Redraw;
            }
        }
        AppAction::None
    }

    fn on_scroll(&mut self, _dx: f64, dy: f64) -> bool {
        if dy > 0.0 && self.scroll_line + 3 < self.lines.len() {
            self.scroll_line += 3;
            return true;
        } else if dy < 0.0 && self.scroll_line > 0 {
            self.scroll_line = self.scroll_line.saturating_sub(3);
            return true;
        }
        false
    }

    fn on_tick(&mut self) -> bool {
        if let Some(new_cfg) = self.watcher.poll() {
            self.config = new_cfg;
            return true;
        }
        false
    }

    fn render(&mut self, canvas: &mut Canvas, fonts: &mut FontSystem) {
        let pal = self.config.palette();
        let w = canvas.width() as f32;
        let h = canvas.height() as f32;
        canvas.clear(pal.bg_base);

        // Top toolbar
        canvas.fill_rect(Rect::new(0.0, 0.0, w, 44.0), pal.bg_surface);
        canvas.draw_line(0.0, 43.0, w, 43.0, 1.0, pal.border_subtle);
        canvas.draw_icon_editor(Rect::new(12.0, 10.0, 24.0, 24.0), pal.accent, pal.fg_primary);
        canvas.draw_text(fonts, "Karsa Editor", 44.0, 13.0, 15.0, FontKind::Bold, pal.fg_primary);

        self.btn_new = Rect::new(170.0, 8.0, 84.0, 28.0);
        self.btn_save = Rect::new(262.0, 8.0, 106.0, 28.0);
        canvas.fill_rounded_rect(self.btn_new, 7.0, pal.bg_elevated);
        canvas.draw_text(fonts, "+ Baru", self.btn_new.x + 18.0, self.btn_new.y + 7.0, 12.0, FontKind::Bold, pal.fg_primary);

        canvas.fill_rounded_rect(self.btn_save, 7.0, pal.accent);
        canvas.draw_text(fonts, "💾 Simpan", self.btn_save.x + 16.0, self.btn_save.y + 7.0, 12.0, FontKind::Bold, pal.contrast_on_accent());

        let path_lbl = self
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "Tanpa Nama".to_string());
        canvas.draw_text_clipped(fonts, &path_lbl, 384.0, 14.0, 12.0, FontKind::Mono, pal.fg_muted, Some(w - 400.0));

        // Gutter
        let gutter_w = 52.0;
        let body_h = h - 44.0 - 28.0;
        canvas.fill_rect(Rect::new(0.0, 44.0, gutter_w, body_h), pal.bg_surface);
        canvas.draw_line(gutter_w, 44.0, gutter_w, 44.0 + body_h, 1.0, pal.border_subtle);

        let visible_rows = (body_h / self.line_h).floor() as usize;
        for slot in 0..visible_rows {
            let lidx = self.scroll_line + slot;
            if lidx >= self.lines.len() {
                break;
            }
            let ly = 52.0 + (slot as f32) * self.line_h;
            if lidx == self.cur_line {
                canvas.fill_rect(Rect::new(gutter_w + 1.0, ly - 1.0, w - gutter_w - 1.0, self.line_h), pal.bg_elevated);
            }
            canvas.draw_text(
                fonts,
                &format!("{:>4}", lidx + 1),
                6.0,
                ly,
                12.0,
                FontKind::Mono,
                if lidx == self.cur_line { pal.accent_glow } else { pal.fg_muted },
            );

            let line_str = &self.lines[lidx];
            let t = line_str.trim_start();
            let col = if t.starts_with('#') || t.starts_with("//") {
                pal.success
            } else if t.starts_with('[') && t.ends_with(']') {
                pal.accent_glow
            } else {
                pal.fg_primary
            };
            canvas.draw_text_clipped(fonts, line_str, 62.0, ly, FONT_SIZE, FontKind::Mono, col, Some(w - 74.0));

            if lidx == self.cur_line {
                let cx = 62.0 + (self.cur_col as f32) * self.char_w;
                canvas.fill_rect(Rect::new(cx, ly, 2.0, self.line_h - 2.0), pal.accent_glow);
            }
        }

        // Status bar
        canvas.fill_rect(Rect::new(0.0, h - 28.0, w, 28.0), pal.bg_surface);
        canvas.draw_line(0.0, h - 28.0, w, h - 28.0, 1.0, pal.border_subtle);
        let pos_lbl = format!("Baris {}, Kolom {}  •  {}", self.cur_line + 1, self.cur_col + 1, self.status);
        canvas.draw_text_clipped(fonts, &pos_lbl, 14.0, h - 21.0, 11.5, FontKind::Regular, pal.fg_muted, Some(w - 28.0));
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let path = std::env::args().nth(1).map(PathBuf::from);
    if let Err(e) = run_karsa_app(KarsaEditorApp::new(path)) {
        log::error!("karsa-editor error: {e}");
    }
}
