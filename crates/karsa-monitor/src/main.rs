use karsa_client::{run_karsa_app, AppAction, KarsaApp, KarsaKeysym, KarsaModifiers, MOUSE_LEFT};
use karsa_core::sysctl::{kill_process, list_top_processes, read_root_disk_usage, DiskUsage, ProcessInfo};
use karsa_core::{
    cpu_count, cpu_usage_percent, kernel_release, push_notification, read_cpu_sample,
    read_mem_mib, uptime_formatted, ConfigWatcher, CpuSample, KarsaConfig,
};
use karsa_ui::{Canvas, FontKind, FontSystem, Rect};
use std::collections::VecDeque;
use std::time::Instant;

struct KarsaMonitorApp {
    config: KarsaConfig,
    watcher: ConfigWatcher,
    cpu_prev: Option<CpuSample>,
    cpu_history: VecDeque<f32>,
    ram_history: VecDeque<f32>,
    mem_used: u64,
    mem_total: u64,
    disk: DiskUsage,
    procs: Vec<ProcessInfo>,
    selected_pid: Option<u32>,
    filter: String,
    filter_focused: bool,
    status: String,
    last_refresh: Instant,
    tick_count: u8,

    btn_refresh: Rect,
    btn_kill: Rect,
    filter_rect: Rect,
    row_hits: Vec<(u32, Rect)>,
}

impl KarsaMonitorApp {
    fn new() -> Self {
        let mut app = Self {
            config: KarsaConfig::load(),
            watcher: ConfigWatcher::new(),
            cpu_prev: read_cpu_sample(),
            cpu_history: VecDeque::from(vec![0.0; 56]),
            ram_history: VecDeque::from(vec![0.0; 56]),
            mem_used: 0,
            mem_total: 1,
            disk: read_root_disk_usage(),
            procs: Vec::new(),
            selected_pid: None,
            filter: String::new(),
            filter_focused: false,
            status: "Pemantau sistem aktif (refresh 1 detik).".to_string(),
            last_refresh: Instant::now(),
            tick_count: 0,
            btn_refresh: Rect::default(),
            btn_kill: Rect::default(),
            filter_rect: Rect::default(),
            row_hits: Vec::new(),
        };
        app.sample_now();
        app
    }

    fn sample_now(&mut self) {
        if let Some(curr) = read_cpu_sample() {
            let pct = self
                .cpu_prev
                .map(|p| cpu_usage_percent(p, curr))
                .unwrap_or(0.0);
            self.cpu_prev = Some(curr);
            if self.cpu_history.len() >= 56 {
                self.cpu_history.pop_front();
            }
            self.cpu_history.push_back(pct);
        }
        let (u, t) = read_mem_mib();
        self.mem_used = u;
        self.mem_total = t.max(1);
        let rpct = (u as f32 / self.mem_total as f32) * 100.0;
        if self.ram_history.len() >= 56 {
            self.ram_history.pop_front();
        }
        self.ram_history.push_back(rpct);
        self.disk = read_root_disk_usage();
        self.procs = list_top_processes(18, &self.filter);
        self.last_refresh = Instant::now();
    }
}

impl KarsaApp for KarsaMonitorApp {
    fn title(&self) -> String {
        "Karsa Monitor — Pemantau Sistem & Proses".to_string()
    }

    fn app_id(&self) -> String {
        "karsa-monitor".to_string()
    }

    fn initial_size(&self) -> (u32, u32) {
        (880, 580)
    }

    fn on_key(&mut self, keysym: KarsaKeysym, utf8: Option<String>, _mods: KarsaModifiers) -> AppAction {
        if self.filter_focused {
            if keysym == KarsaKeysym::Escape {
                self.filter_focused = false;
                self.filter.clear();
                self.sample_now();
                return AppAction::Redraw;
            }
            if keysym == KarsaKeysym::BackSpace {
                self.filter.pop();
                self.sample_now();
                return AppAction::Redraw;
            }
            if keysym == KarsaKeysym::Return {
                self.filter_focused = false;
                return AppAction::Redraw;
            }
            if let Some(t) = utf8 {
                if !t.is_empty() && t.chars().all(|c| !c.is_control()) {
                    self.filter.push_str(&t);
                    self.sample_now();
                    return AppAction::Redraw;
                }
            }
        } else if keysym == KarsaKeysym::slash {
            self.filter_focused = true;
            return AppAction::Redraw;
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

        if self.btn_refresh.contains(px, py) {
            self.sample_now();
            self.status = "Data CPU, RAM & proses diperbarui.".to_string();
            return AppAction::Redraw;
        }
        if self.btn_kill.contains(px, py) {
            if let Some(pid) = self.selected_pid {
                match kill_process(pid) {
                    Ok(_) => {
                        self.status = format!("Sinyal SIGTERM dikirim ke PID {pid}.");
                        push_notification("monitor", "Proses Dihentikan", &self.status);
                        self.sample_now();
                    }
                    Err(e) => self.status = e,
                }
            } else {
                self.status = "Pilih salah satu baris proses terlebih dahulu.".to_string();
            }
            return AppAction::Redraw;
        }
        for (pid, r) in &self.row_hits {
            if r.contains(px, py) {
                self.selected_pid = Some(*pid);
                self.status = format!("Proses PID {pid} dipilih.");
                return AppAction::Redraw;
            }
        }
        AppAction::Redraw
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
        self.tick_count = (self.tick_count + 1) % 4;
        if self.tick_count == 0 || self.last_refresh.elapsed().as_secs() >= 1 {
            self.sample_now();
            changed = true;
        }
        changed
    }

    fn render(&mut self, canvas: &mut Canvas, fonts: &mut FontSystem) {
        let pal = self.config.palette();
        let w = canvas.width() as f32;
        let h = canvas.height() as f32;
        canvas.clear(pal.bg_base);
        self.row_hits.clear();

        // Top summary header
        canvas.fill_rect(Rect::new(0.0, 0.0, w, 46.0), pal.bg_surface);
        canvas.draw_icon_monitor(Rect::new(14.0, 10.0, 26.0, 26.0), pal.accent, pal.fg_primary);
        canvas.draw_text(fonts, "Karsa System Monitor", 48.0, 14.0, 16.0, FontKind::Bold, pal.fg_primary);
        let hdr_info = format!("{} core • Kernel {} • Aktif {}", cpu_count(), kernel_release(), uptime_formatted());
        let hw = fonts.measure_text(&hdr_info, 11.5, FontKind::Mono);
        canvas.draw_text(fonts, &hdr_info, (w - hw - 16.0).max(260.0), 17.0, 11.5, FontKind::Mono, pal.fg_muted);

        // 3 Telemetry Cards (CPU Chart, RAM Chart, Disk Card)
        let card_gap = 12.0;
        let card_w = ((w - 28.0 - 2.0 * card_gap) / 3.0).max(160.0);
        let card_y = 58.0;
        let card_h = 132.0;

        let cpu_now = *self.cpu_history.back().unwrap_or(&0.0);
        let ram_now = *self.ram_history.back().unwrap_or(&0.0);

        // Card 1: CPU
        let c1 = Rect::new(14.0, card_y, card_w, card_h);
        canvas.fill_rounded_rect(c1, 10.0, pal.bg_surface);
        canvas.stroke_rounded_rect(c1, 10.0, 1.0, pal.border_subtle);
        canvas.draw_text(fonts, &format!("CPU  {cpu_now:.1}%"), c1.x + 12.0, c1.y + 10.0, 14.0, FontKind::Bold, pal.accent_glow);
        let gx = c1.x + 12.0;
        let gy = c1.y + 38.0;
        let gw = c1.w - 24.0;
        let gh = c1.h - 50.0;
        canvas.fill_rect(Rect::new(gx, gy, gw, gh), pal.bg_base);
        let bw = gw / self.cpu_history.len().max(1) as f32;
        for (i, &v) in self.cpu_history.iter().enumerate() {
            let bh = ((v / 100.0) * gh).max(2.0);
            canvas.fill_rect(Rect::new(gx + (i as f32) * bw, gy + gh - bh, (bw - 1.0).max(1.0), bh), pal.accent);
        }

        // Card 2: RAM
        let c2 = Rect::new(14.0 + card_w + card_gap, card_y, card_w, card_h);
        canvas.fill_rounded_rect(c2, 10.0, pal.bg_surface);
        canvas.stroke_rounded_rect(c2, 10.0, 1.0, pal.border_subtle);
        canvas.draw_text(fonts, &format!("RAM  {}/{} MiB ({ram_now:.0}%)", self.mem_used, self.mem_total), c2.x + 12.0, c2.y + 10.0, 13.0, FontKind::Bold, pal.success);
        let gx2 = c2.x + 12.0;
        canvas.fill_rect(Rect::new(gx2, gy, gw, gh), pal.bg_base);
        for (i, &v) in self.ram_history.iter().enumerate() {
            let bh = ((v / 100.0) * gh).max(2.0);
            canvas.fill_rect(Rect::new(gx2 + (i as f32) * bw, gy + gh - bh, (bw - 1.0).max(1.0), bh), pal.success);
        }

        // Card 3: Disk
        let c3 = Rect::new(14.0 + 2.0 * (card_w + card_gap), card_y, card_w, card_h);
        canvas.fill_rounded_rect(c3, 10.0, pal.bg_surface);
        canvas.stroke_rounded_rect(c3, 10.0, 1.0, pal.border_subtle);
        canvas.draw_text(fonts, &format!("Penyimpanan (/)  {:.0}%", self.disk.pct), c3.x + 12.0, c3.y + 10.0, 13.5, FontKind::Bold, pal.warning);
        canvas.draw_text(fonts, &format!("{:.1} GiB / {:.1} GiB", self.disk.used_gib, self.disk.total_gib), c3.x + 12.0, c3.y + 42.0, 12.5, FontKind::Mono, pal.fg_primary);
        let dbar = Rect::new(c3.x + 12.0, c3.y + 74.0, c3.w - 24.0, 18.0);
        canvas.fill_rounded_rect(dbar, 9.0, pal.bg_base);
        canvas.fill_rounded_rect(Rect::new(dbar.x, dbar.y, (dbar.w * (self.disk.pct / 100.0)).max(8.0), 18.0), 9.0, pal.warning);

        // Process toolbar
        let ty = card_y + card_h + 14.0;
        canvas.draw_text(fonts, "Proses Berjalan (urut RAM):", 14.0, ty + 7.0, 14.0, FontKind::Bold, pal.fg_primary);

        self.filter_rect = Rect::new(w - 430.0, ty, 190.0, 30.0);
        canvas.fill_rounded_rect(self.filter_rect, 7.0, pal.bg_surface);
        canvas.stroke_rounded_rect(self.filter_rect, 7.0, 1.1, if self.filter_focused { pal.accent } else { pal.border_subtle });
        let ft = if self.filter.is_empty() { "Filter nama/PID (/)..." } else { &self.filter };
        canvas.draw_text_clipped(fonts, ft, self.filter_rect.x + 10.0, self.filter_rect.y + 8.0, 11.5, FontKind::Regular, if self.filter.is_empty() { pal.fg_muted } else { pal.fg_primary }, Some(170.0));

        self.btn_refresh = Rect::new(w - 230.0, ty, 98.0, 30.0);
        canvas.fill_rounded_rect(self.btn_refresh, 7.0, pal.bg_elevated);
        canvas.draw_text(fonts, "↻ Segarkan", self.btn_refresh.x + 12.0, self.btn_refresh.y + 8.0, 11.5, FontKind::Bold, pal.fg_primary);

        self.btn_kill = Rect::new(w - 124.0, ty, 110.0, 30.0);
        canvas.fill_rounded_rect(self.btn_kill, 7.0, pal.danger);
        canvas.draw_text(fonts, "■ Hentikan", self.btn_kill.x + 14.0, self.btn_kill.y + 8.0, 11.5, FontKind::Bold, [255, 255, 255, 255]);

        // Table header
        let tbl_y = ty + 40.0;
        canvas.fill_rect(Rect::new(14.0, tbl_y, w - 28.0, 26.0), pal.bg_surface);
        canvas.draw_text(fonts, "PID", 26.0, tbl_y + 6.0, 11.5, FontKind::Bold, pal.fg_muted);
        canvas.draw_text(fonts, "Nama Proses", 110.0, tbl_y + 6.0, 11.5, FontKind::Bold, pal.fg_muted);
        canvas.draw_text(fonts, "Status", w - 210.0, tbl_y + 6.0, 11.5, FontKind::Bold, pal.fg_muted);
        canvas.draw_text(fonts, "Memori RSS", w - 120.0, tbl_y + 6.0, 11.5, FontKind::Bold, pal.fg_muted);

        let mut ry = tbl_y + 30.0;
        let max_y = h - 32.0;
        for p in &self.procs {
            if ry + 26.0 > max_y {
                break;
            }
            let rr = Rect::new(14.0, ry, w - 28.0, 25.0);
            let sel = self.selected_pid == Some(p.pid);
            if sel {
                canvas.fill_rounded_rect(rr, 5.0, pal.bg_elevated);
                canvas.stroke_rounded_rect(rr, 5.0, 1.0, pal.accent);
            }
            canvas.draw_text(fonts, &format!("{}", p.pid), 26.0, ry + 5.0, 11.5, FontKind::Mono, pal.accent_glow);
            canvas.draw_text_clipped(fonts, &p.name, 110.0, ry + 5.0, 12.0, FontKind::Bold, pal.fg_primary, Some(w - 340.0));
            canvas.draw_text(fonts, &p.state, w - 200.0, ry + 5.0, 11.5, FontKind::Mono, pal.fg_muted);
            canvas.draw_text(fonts, &format!("{:.1} MiB", p.rss_mib), w - 120.0, ry + 5.0, 11.5, FontKind::Mono, pal.fg_primary);
            self.row_hits.push((p.pid, rr));
            ry += 27.0;
        }

        canvas.fill_rect(Rect::new(0.0, h - 28.0, w, 28.0), pal.bg_surface);
        canvas.draw_text_clipped(fonts, &self.status, 14.0, h - 21.0, 11.5, FontKind::Regular, pal.fg_muted, Some(w - 28.0));
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    if let Err(e) = run_karsa_app(KarsaMonitorApp::new()) {
        log::error!("karsa-monitor error: {e}");
    }
}
