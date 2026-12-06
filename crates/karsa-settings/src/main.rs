use karsa_client::{run_karsa_app, AppAction, KarsaApp, KarsaKeysym, KarsaModifiers, MOUSE_LEFT};
use karsa_core::{
    cpu_count, cpu_usage_percent, hypervisor_name, kernel_release, os_pretty_name,
    read_cpu_sample, read_mem_mib, uptime_formatted, ConfigWatcher, CpuSample, KarsaConfig,
    LayoutMode, ThemePalette,
};
use karsa_ui::{Canvas, FontKind, FontSystem, Rect};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Theme,
    Layout,
    Input,
    System,
}

#[derive(Clone)]
enum HitAction {
    SelectTab(SettingsTab),
    SetTheme(&'static str),
    SetLayout(LayoutMode),
    SetGap(i32),
    SetRatio(f32),
    SetKbLayout(&'static str),
    ToggleNaturalScroll,
}

struct KarsaSettingsApp {
    tab: SettingsTab,
    config: KarsaConfig,
    watcher: ConfigWatcher,
    status: String,
    hits: Vec<(HitAction, Rect)>,
    cpu_prev: Option<CpuSample>,
    cpu_pct: f32,
    mem_used: u64,
    mem_total: u64,
    last_stat: Instant,
}

impl KarsaSettingsApp {
    fn new() -> Self {
        let cpu_prev = read_cpu_sample();
        let (mem_used, mem_total) = read_mem_mib();
        Self {
            tab: SettingsTab::Theme,
            config: KarsaConfig::load(),
            watcher: ConfigWatcher::new(),
            status: "Konfigurasi sinkron otomatis ke ~/.config/karsa/theme.toml".to_string(),
            hits: Vec::new(),
            cpu_prev,
            cpu_pct: 0.0,
            mem_used,
            mem_total,
            last_stat: Instant::now(),
        }
    }

    fn save_config(&mut self, msg: &str) {
        match self.config.save() {
            Ok(_) => self.status = msg.to_string(),
            Err(e) => self.status = format!("Gagal menyimpan: {e}"),
        }
    }
}

impl KarsaApp for KarsaSettingsApp {
    fn title(&self) -> String {
        "Karsa Pengaturan — Control Panel".to_string()
    }

    fn app_id(&self) -> String {
        "karsa-settings".to_string()
    }

    fn initial_size(&self) -> (u32, u32) {
        (860, 560)
    }

    fn on_key(&mut self, keysym: KarsaKeysym, _utf8: Option<String>, _mods: KarsaModifiers) -> AppAction {
        match keysym {
            KarsaKeysym::_1 => {
                self.tab = SettingsTab::Theme;
                AppAction::Redraw
            }
            KarsaKeysym::_2 => {
                self.tab = SettingsTab::Layout;
                AppAction::Redraw
            }
            KarsaKeysym::_3 => {
                self.tab = SettingsTab::Input;
                AppAction::Redraw
            }
            KarsaKeysym::_4 => {
                self.tab = SettingsTab::System;
                AppAction::Redraw
            }
            _ => AppAction::None,
        }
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

        for (act, r) in self.hits.clone() {
            if r.contains(px, py) {
                match act {
                    HitAction::SelectTab(t) => self.tab = t,
                    HitAction::SetTheme(id) => {
                        self.config.theme_preset = id.to_string();
                        self.save_config(&format!("Tema diubah ke '{id}' (Live applied)"));
                    }
                    HitAction::SetLayout(m) => {
                        self.config.default_layout = m;
                        self.save_config("Tata letak default diperbarui");
                    }
                    HitAction::SetGap(g) => {
                        self.config.window_gap = g;
                        self.save_config(&format!("Jarak antar jendela: {g}px"));
                    }
                    HitAction::SetRatio(ratio) => {
                        self.config.master_ratio = ratio;
                        self.save_config(&format!("Rasio Master: {:.0}%", ratio * 100.0));
                    }
                    HitAction::SetKbLayout(kb) => {
                        self.config.kb_layout = kb.to_string();
                        self.save_config(&format!("Layout keyboard: {kb}"));
                    }
                    HitAction::ToggleNaturalScroll => {
                        self.config.natural_scroll = !self.config.natural_scroll;
                        self.save_config("Preferensi scroll diperbarui");
                    }
                }
                return AppAction::Redraw;
            }
        }
        AppAction::None
    }

    fn on_scroll(&mut self, _dx: f64, _dy: f64) -> bool {
        false
    }

    fn on_tick(&mut self) -> bool {
        let mut changed = false;
        if let Some(new_cfg) = self.watcher.poll() {
            self.config = new_cfg;
            changed = true;
        }
        if self.tab == SettingsTab::System && self.last_stat.elapsed().as_secs() >= 2 {
            self.last_stat = Instant::now();
            if let Some(curr) = read_cpu_sample() {
                if let Some(prev) = self.cpu_prev {
                    self.cpu_pct = cpu_usage_percent(prev, curr);
                }
                self.cpu_prev = Some(curr);
            }
            let (u, t) = read_mem_mib();
            self.mem_used = u;
            self.mem_total = t;
            changed = true;
        }
        changed
    }

    fn render(&mut self, canvas: &mut Canvas, fonts: &mut FontSystem) {
        let pal = self.config.palette();
        let w = canvas.width() as f32;
        let h = canvas.height() as f32;
        canvas.clear(pal.bg_base);
        self.hits.clear();

        // Left navigation rail
        let rail_w = 205.0;
        canvas.fill_rect(Rect::new(0.0, 0.0, rail_w, h), pal.bg_surface);
        canvas.draw_line(rail_w, 0.0, rail_w, h, 1.0, pal.border_subtle);

        canvas.draw_icon_settings(Rect::new(16.0, 16.0, 26.0, 26.0), pal.accent, pal.bg_surface);
        canvas.draw_text(fonts, "Pengaturan", 50.0, 18.0, 16.0, FontKind::Bold, pal.fg_primary);
        canvas.draw_text(fonts, "KarsaDE 1.0", 50.0, 38.0, 11.5, FontKind::Regular, pal.fg_muted);

        let tabs = [
            (SettingsTab::Theme, "1. Tema & Estetika"),
            (SettingsTab::Layout, "2. Tata Letak WM"),
            (SettingsTab::Input, "3. Input & Perangkat"),
            (SettingsTab::System, "4. Sistem & Pintasan"),
        ];
        for (i, (t, lbl)) in tabs.iter().enumerate() {
            let r = Rect::new(12.0, 74.0 + (i as f32) * 44.0, rail_w - 24.0, 36.0);
            let active = self.tab == *t;
            canvas.fill_rounded_rect(r, 8.0, if active { pal.accent } else { pal.bg_elevated });
            canvas.draw_text(
                fonts,
                lbl,
                r.x + 12.0,
                r.y + 10.0,
                13.0,
                FontKind::Bold,
                if active { [10, 14, 20, 255] } else { pal.fg_primary },
            );
            self.hits.push((HitAction::SelectTab(*t), r));
        }

        // Main content panel
        let cx = rail_w + 26.0;
        let cw = (w - cx - 26.0).max(260.0);

        match self.tab {
            SettingsTab::Theme => {
                canvas.draw_text(fonts, "Tema & Estetika Desktop", cx, 24.0, 20.0, FontKind::Bold, pal.fg_primary);
                canvas.draw_text(
                    fonts,
                    "Klik tema untuk langsung menerapkan ke KarsaDE & semua aplikasi Rust.",
                    cx,
                    52.0,
                    12.5,
                    FontKind::Regular,
                    pal.fg_muted,
                );

                let card_w = ((cw - 16.0) * 0.5).max(160.0);
                let card_h = 116.0;
                for (i, &id) in ThemePalette::ALL_IDS.iter().enumerate() {
                    let tp = ThemePalette::from_preset(id);
                    let col = (i % 2) as f32;
                    let row = (i / 2) as f32;
                    let r = Rect::new(cx + col * (card_w + 16.0), 90.0 + row * (card_h + 16.0), card_w, card_h);
                    let active = self.config.theme_preset == id;

                    canvas.fill_rounded_rect(r, 12.0, tp.bg_surface);
                    canvas.stroke_rounded_rect(
                        r,
                        12.0,
                        if active { 2.4 } else { 1.2 },
                        if active { tp.accent } else { tp.border_subtle },
                    );
                    canvas.fill_circle(r.x + 28.0, r.y + 34.0, 14.0, tp.accent);
                    canvas.fill_circle(r.x + 50.0, r.y + 34.0, 10.0, tp.accent_glow);
                    canvas.draw_text(fonts, tp.label, r.x + 18.0, r.y + 62.0, 15.0, FontKind::Bold, tp.fg_primary);
                    canvas.draw_text(
                        fonts,
                        if active { "● Aktif sekarang" } else { "Klik untuk terapkan" },
                        r.x + 18.0,
                        r.y + 86.0,
                        12.0,
                        FontKind::Regular,
                        if active { tp.accent_glow } else { tp.fg_muted },
                    );
                    self.hits.push((HitAction::SetTheme(id), r));
                }
            }
            SettingsTab::Layout => {
                canvas.draw_text(fonts, "Tata Letak Hybrid Window Manager", cx, 24.0, 20.0, FontKind::Bold, pal.fg_primary);
                canvas.draw_text(
                    fonts,
                    "Atur perilaku tiling otomatis vs jendela mengambang (floating).",
                    cx,
                    52.0,
                    12.5,
                    FontKind::Regular,
                    pal.fg_muted,
                );

                // Default mode
                canvas.draw_text(fonts, "Mode Awal Workspace:", cx, 92.0, 14.0, FontKind::Bold, pal.fg_primary);
                let tile_r = Rect::new(cx, 118.0, 170.0, 38.0);
                let float_r = Rect::new(cx + 184.0, 118.0, 170.0, 38.0);
                for (r, mode, lbl) in [
                    (tile_r, LayoutMode::Tiling, "⊞ Hybrid Tiling"),
                    (float_r, LayoutMode::Floating, "❐ Floating Bebas"),
                ] {
                    let act = self.config.default_layout == mode;
                    canvas.fill_rounded_rect(r, 8.0, if act { pal.accent } else { pal.bg_elevated });
                    canvas.draw_text(
                        fonts,
                        lbl,
                        r.x + 16.0,
                        r.y + 11.0,
                        13.0,
                        FontKind::Bold,
                        if act { [10, 14, 20, 255] } else { pal.fg_primary },
                    );
                    self.hits.push((HitAction::SetLayout(mode), r));
                }

                // Window gap
                canvas.draw_text(fonts, "Jarak Antar Jendela (Window Gap):", cx, 182.0, 14.0, FontKind::Bold, pal.fg_primary);
                for (i, g) in [0, 6, 10, 16, 22].iter().enumerate() {
                    let r = Rect::new(cx + (i as f32) * 82.0, 208.0, 72.0, 36.0);
                    let act = self.config.window_gap == *g;
                    canvas.fill_rounded_rect(r, 8.0, if act { pal.accent } else { pal.bg_elevated });
                    canvas.draw_text(
                        fonts,
                        &format!("{g} px"),
                        r.x + 16.0,
                        r.y + 10.0,
                        13.0,
                        FontKind::Bold,
                        if act { [10, 14, 20, 255] } else { pal.fg_primary },
                    );
                    self.hits.push((HitAction::SetGap(*g), r));
                }

                // Master ratio
                canvas.draw_text(fonts, "Rasio Area Master (Tiling):", cx, 272.0, 14.0, FontKind::Bold, pal.fg_primary);
                for (i, ratio) in [0.45_f32, 0.50, 0.55, 0.60].iter().enumerate() {
                    let r = Rect::new(cx + (i as f32) * 96.0, 298.0, 84.0, 36.0);
                    let act = (self.config.master_ratio - *ratio).abs() < 0.02;
                    canvas.fill_rounded_rect(r, 8.0, if act { pal.accent } else { pal.bg_elevated });
                    canvas.draw_text(
                        fonts,
                        &format!("{:.0}%", ratio * 100.0),
                        r.x + 24.0,
                        r.y + 10.0,
                        13.0,
                        FontKind::Bold,
                        if act { [10, 14, 20, 255] } else { pal.fg_primary },
                    );
                    self.hits.push((HitAction::SetRatio(*ratio), r));
                }
            }
            SettingsTab::Input => {
                canvas.draw_text(fonts, "Input & Perangkat", cx, 24.0, 20.0, FontKind::Bold, pal.fg_primary);
                canvas.draw_text(fonts, "Pengaturan keyboard & pointer libinput (VMware tablet-ready).", cx, 52.0, 12.5, FontKind::Regular, pal.fg_muted);

                canvas.draw_text(fonts, "Layout Keyboard:", cx, 92.0, 14.0, FontKind::Bold, pal.fg_primary);
                for (i, (code, lbl)) in [("us", "US (QWERTY Standar)"), ("id", "ID (Indonesia)")].iter().enumerate() {
                    let r = Rect::new(cx + (i as f32) * 204.0, 118.0, 190.0, 38.0);
                    let act = self.config.kb_layout == *code;
                    canvas.fill_rounded_rect(r, 8.0, if act { pal.accent } else { pal.bg_elevated });
                    canvas.draw_text(
                        fonts,
                        lbl,
                        r.x + 14.0,
                        r.y + 11.0,
                        13.0,
                        FontKind::Bold,
                        if act { [10, 14, 20, 255] } else { pal.fg_primary },
                    );
                    self.hits.push((HitAction::SetKbLayout(code), r));
                }

                canvas.draw_text(fonts, "Arah Scroll Mouse / Trackpad:", cx, 184.0, 14.0, FontKind::Bold, pal.fg_primary);
                let ns_r = Rect::new(cx, 210.0, 240.0, 38.0);
                canvas.fill_rounded_rect(ns_r, 8.0, if self.config.natural_scroll { pal.accent } else { pal.bg_elevated });
                canvas.draw_text(
                    fonts,
                    if self.config.natural_scroll { "Natural Scroll: AKTIF" } else { "Natural Scroll: MATI (Klasik)" },
                    ns_r.x + 14.0,
                    ns_r.y + 11.0,
                    13.0,
                    FontKind::Bold,
                    if self.config.natural_scroll { [10, 14, 20, 255] } else { pal.fg_primary },
                );
                self.hits.push((HitAction::ToggleNaturalScroll, ns_r));
            }
            SettingsTab::System => {
                canvas.draw_text(fonts, "Informasi Sistem & VMware", cx, 24.0, 20.0, FontKind::Bold, pal.fg_primary);

                let card = Rect::new(cx, 60.0, cw, 184.0);
                canvas.fill_rounded_rect(card, 10.0, pal.bg_surface);
                canvas.stroke_rounded_rect(card, 10.0, 1.0, pal.border_subtle);

                let lines = [
                    format!("Distro        : {} (Basis Debian 12 Bookworm)", os_pretty_name()),
                    format!("Desktop       : KarsaDE 1.0 (Wayland Smithay + Rust Murni)"),
                    format!("Kernel Linux  : {}", kernel_release()),
                    format!("Mesin/VM      : {}", hypervisor_name()),
                    format!("CPU / Uptime  : {} core ({:.1}%)  •  Aktif {}", cpu_count(), self.cpu_pct, uptime_formatted()),
                    format!("Memori (RAM)  : {} MiB terpakai / {} MiB total", self.mem_used, self.mem_total),
                ];
                for (i, l) in lines.iter().enumerate() {
                    canvas.draw_text_clipped(
                        fonts,
                        l,
                        card.x + 16.0,
                        card.y + 14.0 + (i as f32) * 26.0,
                        12.5,
                        FontKind::Mono,
                        if i == 0 { pal.accent_glow } else { pal.fg_primary },
                        Some(card.w - 32.0),
                    );
                }

                // Shortcuts cheat sheet
                canvas.draw_text(fonts, "Daftar Pintasan KarsaDE:", cx, 260.0, 15.0, FontKind::Bold, pal.fg_primary);
                let shortcuts = [
                    ("Super / Alt+Spasi", "Buka Command Center (cari app, '=hitung', '!shell')"),
                    ("Super + Enter", "Buka Karsa Terminal  (Super+Shift+Enter: Swap Master)"),
                    ("Super + E  /  Super + I", "Buka Karsa Berkas  /  Karsa Pengaturan"),
                    ("Super + Spasi / Super + F", "Ganti Tiling<->Floating  /  Float Jendela Aktif"),
                    ("Super + H / L  |  J / K", "Ubah Rasio Master  |  Pindah Fokus Jendela"),
                    ("Super + 1..4  |  Super + Q", "Pindah Workspace 1..4  |  Tutup Jendela"),
                ];
                for (i, (k, desc)) in shortcuts.iter().enumerate() {
                    let y = 290.0 + (i as f32) * 32.0;
                    canvas.draw_text(fonts, k, cx, y, 12.0, FontKind::Bold, pal.accent_glow);
                    canvas.draw_text_clipped(fonts, desc, cx + 195.0, y, 12.0, FontKind::Regular, pal.fg_muted, Some(cw - 195.0));
                }
            }
        }

        // Bottom status bar
        canvas.fill_rect(Rect::new(rail_w + 1.0, h - 28.0, w - rail_w, 28.0), pal.bg_surface);
        canvas.draw_text_clipped(
            fonts,
            &self.status,
            rail_w + 16.0,
            h - 21.0,
            11.5,
            FontKind::Regular,
            pal.fg_muted,
            Some(w - rail_w - 28.0),
        );
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    if let Err(e) = run_karsa_app(KarsaSettingsApp::new()) {
        log::error!("karsa-settings error: {e}");
    }
}
