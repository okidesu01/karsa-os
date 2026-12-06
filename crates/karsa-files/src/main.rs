use karsa_client::{run_karsa_app, AppAction, KarsaApp, KarsaKeysym, KarsaModifiers, MOUSE_LEFT};
use karsa_core::{ConfigWatcher, KarsaConfig};
use karsa_ui::{Canvas, FontKind, FontSystem, Rect};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

#[derive(Clone)]
struct FileEntry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    size: u64,
    mode_str: String,
}

struct KarsaFilesApp {
    cwd: PathBuf,
    entries: Vec<FileEntry>,
    filtered: Vec<usize>,
    selected: usize,
    scroll: usize,
    show_hidden: bool,
    filter: String,
    filter_focused: bool,
    preview_lines: Vec<String>,
    preview_title: String,
    status_msg: String,
    last_click_idx: Option<usize>,
    last_click_time: Instant,
    config: KarsaConfig,
    watcher: ConfigWatcher,
    win_w: u32,
    win_h: u32,

    // Interactive hitboxes
    bookmark_rects: Vec<(PathBuf, Rect)>,
    btn_up: Rect,
    btn_mkdir: Rect,
    btn_mkfile: Rect,
    btn_term: Rect,
    btn_hidden: Rect,
    btn_delete: Rect,
    filter_rect: Rect,
    row_rects: Vec<(usize, Rect)>,
}

impl KarsaFilesApp {
    fn new(start_dir: PathBuf) -> Self {
        let mut app = Self {
            cwd: start_dir,
            entries: Vec::new(),
            filtered: Vec::new(),
            selected: 0,
            scroll: 0,
            show_hidden: false,
            filter: String::new(),
            filter_focused: false,
            preview_lines: Vec::new(),
            preview_title: String::new(),
            status_msg: String::from("Siap."),
            last_click_idx: None,
            last_click_time: Instant::now(),
            config: KarsaConfig::load(),
            watcher: ConfigWatcher::new(),
            win_w: 920,
            win_h: 580,
            bookmark_rects: Vec::new(),
            btn_up: Rect::default(),
            btn_mkdir: Rect::default(),
            btn_mkfile: Rect::default(),
            btn_term: Rect::default(),
            btn_hidden: Rect::default(),
            btn_delete: Rect::default(),
            filter_rect: Rect::default(),
            row_rects: Vec::new(),
        };
        app.reload_dir();
        app
    }

    fn reload_dir(&mut self) {
        self.entries.clear();
        let Ok(rd) = fs::read_dir(&self.cwd) else {
            self.status_msg = format!("Tidak dapat membuka {}", self.cwd.display());
            return;
        };
        for item in rd.flatten() {
            let name = item.file_name().to_string_lossy().to_string();
            if !self.show_hidden && name.starts_with('.') {
                continue;
            }
            let path = item.path();
            let meta = fs::symlink_metadata(&path).ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let mode = meta
                .as_ref()
                .map(|m| format!("{:03o}", m.permissions().mode() & 0o777))
                .unwrap_or_else(|| "---".to_string());
            self.entries.push(FileEntry {
                name,
                path,
                is_dir,
                size,
                mode_str: mode,
            });
        }
        self.entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        self.apply_filter();
    }

    fn apply_filter(&mut self) {
        let q = self.filter.to_lowercase();
        self.filtered = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| q.is_empty() || e.name.to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect();
        if self.selected >= self.filtered.len() {
            self.selected = 0;
        }
        self.scroll = 0;
        self.update_preview();
    }

    fn update_preview(&mut self) {
        self.preview_lines.clear();
        let Some(&entry_idx) = self.filtered.get(self.selected) else {
            self.preview_title = "Pratinjau".to_string();
            self.preview_lines.push("Folder kosong.".to_string());
            return;
        };
        let entry = &self.entries[entry_idx];
        self.preview_title = entry.name.clone();
        if entry.is_dir {
            let count = fs::read_dir(&entry.path).map(|r| r.count()).unwrap_or(0);
            self.preview_lines.push(format!("Tipe: Direktori"));
            self.preview_lines.push(format!("Izin: {}", entry.mode_str));
            self.preview_lines.push(format!("Jumlah item: {count}"));
            self.preview_lines.push(String::new());
            self.preview_lines.push("Klik 2x atau tekan Enter".to_string());
            self.preview_lines.push("untuk masuk ke folder.".to_string());
        } else {
            self.preview_lines.push(format!("Tipe: Berkas ({})", format_size(entry.size)));
            self.preview_lines.push(format!("Izin: {}", entry.mode_str));
            self.preview_lines.push("────────────────────────".to_string());
            if entry.size > 512 * 1024 {
                self.preview_lines.push("(Berkas terlalu besar untuk pratinjau)".to_string());
            } else if let Ok(bytes) = fs::read(&entry.path) {
                match String::from_utf8(bytes) {
                    Ok(text) => {
                        for line in text.lines().take(34) {
                            self.preview_lines.push(line.replace('\t', "  "));
                        }
                    }
                    Err(_) => {
                        self.preview_lines.push("(Berkas biner / non-UTF8)".to_string());
                    }
                }
            }
        }
    }

    fn open_selected(&mut self) {
        let Some(&entry_idx) = self.filtered.get(self.selected) else {
            return;
        };
        let entry = self.entries[entry_idx].clone();
        if entry.is_dir {
            self.cwd = entry.path;
            self.filter.clear();
            self.reload_dir();
            self.status_msg = format!("Membuka {}", self.cwd.display());
        } else {
            let path_str = entry.path.to_string_lossy().to_string();
            let _ = Command::new("/usr/local/bin/karsa-term")
                .args(["-e", "nano", &path_str])
                .spawn();
            self.status_msg = format!("Membuka {} di editor nano", entry.name);
        }
    }

    fn go_up(&mut self) {
        if let Some(parent) = self.cwd.parent() {
            self.cwd = parent.to_path_buf();
            self.filter.clear();
            self.reload_dir();
        }
    }

    fn create_new_folder(&mut self) {
        let mut idx = 1;
        loop {
            let name = if idx == 1 {
                "FolderBaru".to_string()
            } else {
                format!("FolderBaru_{idx}")
            };
            let target = self.cwd.join(&name);
            if !target.exists() {
                if fs::create_dir(&target).is_ok() {
                    self.status_msg = format!("Folder '{name}' dibuat");
                    self.reload_dir();
                }
                break;
            }
            idx += 1;
        }
    }

    fn create_new_file(&mut self) {
        let mut idx = 1;
        loop {
            let name = if idx == 1 {
                "catatan.txt".to_string()
            } else {
                format!("catatan_{idx}.txt")
            };
            let target = self.cwd.join(&name);
            if !target.exists() {
                if fs::write(&target, "# Catatan KarsaOS\n").is_ok() {
                    self.status_msg = format!("Berkas '{name}' dibuat");
                    self.reload_dir();
                }
                break;
            }
            idx += 1;
        }
    }

    fn delete_selected(&mut self) {
        let Some(&entry_idx) = self.filtered.get(self.selected) else {
            return;
        };
        let entry = self.entries[entry_idx].clone();
        let res = if entry.is_dir {
            fs::remove_dir_all(&entry.path)
        } else {
            fs::remove_file(&entry.path)
        };
        match res {
            Ok(_) => {
                self.status_msg = format!("Terhapus: {}", entry.name);
                self.reload_dir();
            }
            Err(e) => {
                self.status_msg = format!("Gagal hapus: {e}");
            }
        }
    }
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

impl KarsaApp for KarsaFilesApp {
    fn title(&self) -> String {
        format!("Karsa Berkas — {}", self.cwd.display())
    }

    fn app_id(&self) -> String {
        "karsa-files".to_string()
    }

    fn initial_size(&self) -> (u32, u32) {
        (920, 580)
    }

    fn on_resize(&mut self, w: u32, h: u32) {
        self.win_w = w;
        self.win_h = h;
    }

    fn on_key(&mut self, keysym: KarsaKeysym, utf8: Option<String>, _mods: KarsaModifiers) -> AppAction {
        if self.filter_focused {
            if keysym == KarsaKeysym::Escape {
                self.filter_focused = false;
                self.filter.clear();
                self.apply_filter();
                return AppAction::Redraw;
            }
            if keysym == KarsaKeysym::BackSpace {
                self.filter.pop();
                self.apply_filter();
                return AppAction::Redraw;
            }
            if keysym == KarsaKeysym::Return {
                self.filter_focused = false;
                return AppAction::Redraw;
            }
            if let Some(t) = utf8 {
                if !t.is_empty() && t.chars().all(|c| !c.is_control()) {
                    self.filter.push_str(&t);
                    self.apply_filter();
                    return AppAction::Redraw;
                }
            }
            return AppAction::None;
        }

        match keysym {
            KarsaKeysym::Up => {
                if self.selected > 0 {
                    self.selected -= 1;
                    if self.selected < self.scroll {
                        self.scroll = self.selected;
                    }
                    self.update_preview();
                    return AppAction::Redraw;
                }
            }
            KarsaKeysym::Down => {
                if self.selected + 1 < self.filtered.len() {
                    self.selected += 1;
                    self.update_preview();
                    return AppAction::Redraw;
                }
            }
            KarsaKeysym::Return | KarsaKeysym::KP_Enter => {
                self.open_selected();
                return AppAction::Redraw;
            }
            KarsaKeysym::BackSpace => {
                self.go_up();
                return AppAction::Redraw;
            }
            KarsaKeysym::slash => {
                self.filter_focused = true;
                return AppAction::Redraw;
            }
            _ => {}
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

        self.filter_focused = self.filter_rect.contains(px, py);

        if self.btn_up.contains(px, py) {
            self.go_up();
            return AppAction::Redraw;
        }
        if self.btn_mkdir.contains(px, py) {
            self.create_new_folder();
            return AppAction::Redraw;
        }
        if self.btn_mkfile.contains(px, py) {
            self.create_new_file();
            return AppAction::Redraw;
        }
        if self.btn_term.contains(px, py) {
            let cwd_str = self.cwd.to_string_lossy().to_string();
            let _ = Command::new("/usr/local/bin/karsa-term")
                .args(["--cwd", &cwd_str])
                .spawn();
            self.status_msg = "Membuka Karsa Terminal di folder ini".to_string();
            return AppAction::Redraw;
        }
        if self.btn_hidden.contains(px, py) {
            self.show_hidden = !self.show_hidden;
            self.reload_dir();
            return AppAction::Redraw;
        }
        if self.btn_delete.contains(px, py) {
            self.delete_selected();
            return AppAction::Redraw;
        }

        for (path, rect) in self.bookmark_rects.clone() {
            if rect.contains(px, py) {
                if path.exists() {
                    self.cwd = path;
                    self.filter.clear();
                    self.reload_dir();
                }
                return AppAction::Redraw;
            }
        }

        for (vis_idx, rect) in self.row_rects.clone() {
            if rect.contains(px, py) {
                let is_double = self.last_click_idx == Some(vis_idx)
                    && self.last_click_time.elapsed().as_millis() < 420;
                self.selected = vis_idx;
                self.last_click_idx = Some(vis_idx);
                self.last_click_time = Instant::now();
                self.update_preview();
                if is_double {
                    self.open_selected();
                }
                return AppAction::Redraw;
            }
        }

        AppAction::Redraw
    }

    fn on_scroll(&mut self, _dx: f64, dy: f64) -> bool {
        if dy > 0.0 {
            if self.scroll + 2 < self.filtered.len() {
                self.scroll += 2;
                return true;
            }
        } else if dy < 0.0 && self.scroll > 0 {
            self.scroll = self.scroll.saturating_sub(2);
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
        let toolbar = Rect::new(0.0, 0.0, w, 46.0);
        canvas.fill_rect(toolbar, pal.bg_surface);
        canvas.draw_line(0.0, 45.0, w, 45.0, 1.0, pal.border_subtle);

        self.btn_up = Rect::new(10.0, 8.0, 68.0, 30.0);
        self.btn_mkdir = Rect::new(84.0, 8.0, 86.0, 30.0);
        self.btn_mkfile = Rect::new(176.0, 8.0, 74.0, 30.0);
        self.btn_term = Rect::new(256.0, 8.0, 92.0, 30.0);
        self.btn_hidden = Rect::new(354.0, 8.0, 102.0, 30.0);
        self.btn_delete = Rect::new(462.0, 8.0, 72.0, 30.0);

        let hidden_lbl = if self.show_hidden { "👁 Sembunyi" } else { "👁 Tersembunyi" };
        let btns = [
            (self.btn_up, "↑ Naik", pal.bg_elevated, pal.fg_primary),
            (self.btn_mkdir, "+ Folder", pal.bg_elevated, pal.fg_primary),
            (self.btn_mkfile, "+ Berkas", pal.bg_elevated, pal.fg_primary),
            (self.btn_term, ">_ Terminal", pal.bg_elevated, pal.accent_glow),
            (self.btn_hidden, hidden_lbl, pal.bg_elevated, pal.fg_muted),
            (self.btn_delete, "🗑 Hapus", pal.bg_elevated, pal.danger),
        ];
        for (r, lbl, bg, fg) in btns {
            canvas.fill_rounded_rect(r, 7.0, bg);
            canvas.stroke_rounded_rect(r, 7.0, 1.0, pal.border_subtle);
            canvas.draw_text(fonts, lbl, r.x + 8.0, r.y + 8.0, 11.5, FontKind::Bold, fg);
        }

        // Filter box
        let filter_x = 544.0;
        let filter_w = (w - filter_x - 12.0).max(110.0);
        self.filter_rect = Rect::new(filter_x, 8.0, filter_w, 30.0);
        canvas.fill_rounded_rect(self.filter_rect, 7.0, pal.bg_base);
        canvas.stroke_rounded_rect(
            self.filter_rect,
            7.0,
            1.2,
            if self.filter_focused { pal.accent } else { pal.border_subtle },
        );
        let ft = if self.filter.is_empty() {
            "Filter (tekan /)..."
        } else {
            &self.filter
        };
        canvas.draw_text_clipped(
            fonts,
            ft,
            self.filter_rect.x + 10.0,
            self.filter_rect.y + 8.0,
            12.0,
            FontKind::Regular,
            if self.filter.is_empty() { pal.fg_muted } else { pal.fg_primary },
            Some(filter_w - 18.0),
        );

        // Path breadcrumb bar
        let path_bar = Rect::new(0.0, 46.0, w, 30.0);
        canvas.fill_rect(path_bar, [pal.bg_surface[0], pal.bg_surface[1], pal.bg_surface[2], 180]);
        canvas.draw_text_clipped(
            fonts,
            &format!("Lokasi:  {}", self.cwd.display()),
            14.0,
            53.0,
            12.5,
            FontKind::Mono,
            pal.accent_glow,
            Some(w - 28.0),
        );

        let body_y = 78.0;
        let body_h = (h - body_y - 28.0).max(100.0);
        let sidebar_w = 172.0;
        let preview_w = 270.0_f32.min(w * 0.32);
        let list_x = sidebar_w + 1.0;
        let list_w = (w - sidebar_w - preview_w - 2.0).max(200.0);

        // 1. Left Sidebar Bookmarks
        canvas.fill_rect(Rect::new(0.0, body_y, sidebar_w, body_h), pal.bg_surface);
        canvas.draw_line(sidebar_w, body_y, sidebar_w, body_y + body_h, 1.0, pal.border_subtle);
        let home = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/home/karsa".to_string()));
        let bookmarks = [
            ("🏠 Beranda", home.clone()),
            ("📄 Dokumen", home.join("Dokumen")),
            ("⬇ Unduhan", home.join("Unduhan")),
            ("⚙ Konfigurasi", home.join(".config/karsa")),
            ("🖴 Sistem (/)", PathBuf::from("/")),
            ("🔌 Media (/mnt)", PathBuf::from("/mnt")),
        ];
        self.bookmark_rects.clear();
        for (i, (lbl, p)) in bookmarks.iter().enumerate() {
            let r = Rect::new(8.0, body_y + 10.0 + (i as f32) * 34.0, sidebar_w - 16.0, 28.0);
            let active = self.cwd == *p;
            canvas.fill_rounded_rect(
                r,
                7.0,
                if active { pal.accent } else { pal.bg_elevated },
            );
            canvas.draw_text(
                fonts,
                lbl,
                r.x + 10.0,
                r.y + 7.0,
                12.0,
                FontKind::Bold,
                if active { [10, 14, 20, 255] } else { pal.fg_primary },
            );
            self.bookmark_rects.push((p.clone(), r));
        }

        // 2. Center File List
        self.row_rects.clear();
        let row_h = 30.0;
        let max_rows = (body_h / row_h).floor() as usize;
        for (slot, vis_idx) in (self.scroll..self.filtered.len()).take(max_rows).enumerate() {
            let entry = &self.entries[self.filtered[vis_idx]];
            let ry = body_y + 6.0 + (slot as f32) * row_h;
            let row_r = Rect::new(list_x + 8.0, ry, list_w - 16.0, row_h - 3.0);
            self.row_rects.push((vis_idx, row_r));

            let selected = vis_idx == self.selected;
            if selected {
                canvas.fill_rounded_rect(row_r, 6.0, pal.bg_elevated);
                canvas.stroke_rounded_rect(row_r, 6.0, 1.0, pal.accent);
            }

            let icon_r = Rect::new(row_r.x + 8.0, row_r.y + 5.0, 16.0, 16.0);
            if entry.is_dir {
                canvas.draw_icon_folder(icon_r, pal.warning);
            } else {
                canvas.draw_icon_file(icon_r, pal.fg_muted, pal.accent);
            }

            canvas.draw_text_clipped(
                fonts,
                &entry.name,
                row_r.x + 32.0,
                row_r.y + 6.0,
                12.5,
                if entry.is_dir { FontKind::Bold } else { FontKind::Regular },
                pal.fg_primary,
                Some(row_r.w - 116.0),
            );

            let meta_lbl = if entry.is_dir {
                "Folder".to_string()
            } else {
                format_size(entry.size)
            };
            let mw = fonts.measure_text(&meta_lbl, 11.5, FontKind::Mono);
            canvas.draw_text(
                fonts,
                &meta_lbl,
                row_r.x + row_r.w - mw - 10.0,
                row_r.y + 7.0,
                11.5,
                FontKind::Mono,
                pal.fg_muted,
            );
        }

        // 3. Right Preview Pane
        let px = list_x + list_w;
        canvas.fill_rect(Rect::new(px, body_y, preview_w, body_h), pal.bg_surface);
        canvas.draw_line(px, body_y, px, body_y + body_h, 1.0, pal.border_subtle);
        canvas.draw_text_clipped(
            fonts,
            &self.preview_title,
            px + 12.0,
            body_y + 10.0,
            13.5,
            FontKind::Bold,
            pal.accent_glow,
            Some(preview_w - 24.0),
        );
        for (i, line) in self.preview_lines.iter().enumerate() {
            let ly = body_y + 36.0 + (i as f32) * 16.0;
            if ly + 16.0 > body_y + body_h {
                break;
            }
            canvas.draw_text_clipped(
                fonts,
                line,
                px + 12.0,
                ly,
                11.0,
                FontKind::Mono,
                pal.fg_muted,
                Some(preview_w - 24.0),
            );
        }

        // Status bar
        canvas.fill_rect(Rect::new(0.0, h - 28.0, w, 28.0), pal.bg_surface);
        canvas.draw_line(0.0, h - 28.0, w, h - 28.0, 1.0, pal.border_subtle);
        canvas.draw_text_clipped(
            fonts,
            &format!("{} item  •  {}", self.filtered.len(), self.status_msg),
            12.0,
            h - 21.0,
            11.5,
            FontKind::Regular,
            pal.fg_muted,
            Some(w - 24.0),
        );
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let start_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/home/karsa".to_string()))
        });
    if let Err(e) = run_karsa_app(KarsaFilesApp::new(start_dir)) {
        log::error!("karsa-files error: {e}");
    }
}
