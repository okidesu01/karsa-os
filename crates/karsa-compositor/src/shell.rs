use crate::state::{KarsaState, FRAME_BORDER, TITLEBAR_H, TOP_BAR_H};
use karsa_core::{
    cpu_usage_percent, local_time_hms, read_cpu_sample, read_mem_mib, CpuSample, LayoutMode,
    ThemePalette,
};
use karsa_ui::{rgba_to_bgra_argb, Canvas, FontKind, FontSystem, Rect};
use smithay::{
    backend::allocator::Fourcc,
    backend::renderer::{
        element::{
            memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
            Kind,
        },
        pixman::PixmanRenderer,
    },
    reexports::wayland_server::backend::ObjectId,
    utils::{Logical, Point, Transform},
};
use std::collections::HashMap;
use std::process::Command;
use std::time::Instant;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DockAction {
    ToggleCommand,
    LaunchTerm,
    LaunchFiles,
    LaunchSettings,
}

#[derive(Clone, Debug)]
pub enum CommandAction {
    LaunchTerm,
    LaunchFiles,
    LaunchSettings,
    ToggleLayout,
    SwitchTheme(&'static str),
    SwitchWorkspace(usize),
    RunShell(String),
    Logout,
    Reboot,
    PowerOff,
    Noop,
}

#[derive(Clone, Debug)]
pub struct CommandEntry {
    pub title: String,
    pub subtitle: String,
    pub tag: &'static str,
    pub action: CommandAction,
}

#[derive(Clone, Debug)]
pub struct TitlebarHit {
    pub win_id: ObjectId,
    pub bar_rect: Rect,
    pub float_btn: Rect,
    pub max_btn: Rect,
    pub close_btn: Rect,
    pub resize_grip: Rect,
}

pub struct ShellUi {
    pub fonts: FontSystem,
    pub cmd_open: bool,
    pub cmd_query: String,
    pub cmd_selected: usize,
    pub cmd_items: Vec<CommandEntry>,
    pub cmd_modal_rect: Rect,
    pub cmd_row_rects: Vec<Rect>,

    pub top_bar_rect: Rect,
    pub cmd_btn_rect: Rect,
    pub ws_btn_rects: [Rect; 4],
    pub layout_btn_rect: Rect,
    pub power_btn_rect: Rect,

    pub dock_rect: Rect,
    pub dock_items: Vec<(DockAction, Rect)>,

    pub titlebar_hits: Vec<TitlebarHit>,

    wallpaper_cache: Option<(i32, i32, String, MemoryRenderBuffer)>,
    cursor_cache: Option<(String, MemoryRenderBuffer)>,
    frame_buffers: HashMap<ObjectId, (i32, i32, String, bool, bool, MemoryRenderBuffer)>,

    top_canvas: Canvas,
    dock_canvas: Canvas,
    cmd_canvas: Canvas,
    scratch_bgra: Vec<u8>,

    cpu_prev: Option<CpuSample>,
    pub cpu_pct: f32,
    pub mem_used_mib: u64,
    pub mem_total_mib: u64,
    last_telemetry: Instant,
}

impl ShellUi {
    pub fn new() -> Self {
        let cpu_prev = read_cpu_sample();
        let (mem_used_mib, mem_total_mib) = read_mem_mib();
        Self {
            fonts: FontSystem::new(),
            cmd_open: false,
            cmd_query: String::new(),
            cmd_selected: 0,
            cmd_items: Vec::new(),
            cmd_modal_rect: Rect::default(),
            cmd_row_rects: Vec::new(),
            top_bar_rect: Rect::default(),
            cmd_btn_rect: Rect::default(),
            ws_btn_rects: [Rect::default(); 4],
            layout_btn_rect: Rect::default(),
            power_btn_rect: Rect::default(),
            dock_rect: Rect::default(),
            dock_items: Vec::new(),
            titlebar_hits: Vec::new(),
            wallpaper_cache: None,
            cursor_cache: None,
            frame_buffers: HashMap::new(),
            top_canvas: Canvas::new(1280, TOP_BAR_H as u32),
            dock_canvas: Canvas::new(420, 52),
            cmd_canvas: Canvas::new(640, 420),
            scratch_bgra: Vec::new(),
            cpu_prev,
            cpu_pct: 0.0,
            mem_used_mib,
            mem_total_mib,
            last_telemetry: Instant::now(),
        }
    }

    pub fn update_telemetry(&mut self) -> bool {
        if self.last_telemetry.elapsed().as_secs() < 2 {
            return false;
        }
        self.last_telemetry = Instant::now();
        if let Some(curr) = read_cpu_sample() {
            if let Some(prev) = self.cpu_prev {
                self.cpu_pct = cpu_usage_percent(prev, curr);
            }
            self.cpu_prev = Some(curr);
        }
        let (used, total) = read_mem_mib();
        self.mem_used_mib = used;
        self.mem_total_mib = total;
        true
    }

    pub fn toggle_command_center(&mut self) {
        self.cmd_open = !self.cmd_open;
        if self.cmd_open {
            self.cmd_query.clear();
            self.cmd_selected = 0;
            self.refresh_command_items();
        }
    }

    pub fn refresh_command_items(&mut self) {
        let q = self.cmd_query.trim();
        let mut items = Vec::new();

        if let Some(expr) = q.strip_prefix('=') {
            let trimmed = expr.trim();
            let result = eval_calc(trimmed)
                .map(|v| format!("Hasil: {v}"))
                .unwrap_or_else(|| "Ketik ekspresi matematika, mis. = 1024 * 16".to_string());
            items.push(CommandEntry {
                title: format!("Kalkulator: {trimmed}"),
                subtitle: result,
                tag: "HITUNG",
                action: CommandAction::Noop,
            });
            self.cmd_items = items;
            self.cmd_selected = 0;
            return;
        }

        if let Some(sh) = q.strip_prefix('!') {
            let cmd = sh.trim();
            items.push(CommandEntry {
                title: format!("Jalankan Perintah: {cmd}"),
                subtitle: "Eksekusi langsung di shell latar belakang".to_string(),
                tag: "SHELL",
                action: CommandAction::RunShell(cmd.to_string()),
            });
        }

        let catalog = vec![
            CommandEntry {
                title: "Karsa Terminal".to_string(),
                subtitle: "Emulator terminal Rust PTY (Super+Enter)".to_string(),
                tag: "APP",
                action: CommandAction::LaunchTerm,
            },
            CommandEntry {
                title: "Karsa Berkas (File Manager)".to_string(),
                subtitle: "Jelajahi file & folder sistem (Super+E)".to_string(),
                tag: "APP",
                action: CommandAction::LaunchFiles,
            },
            CommandEntry {
                title: "Karsa Pengaturan (Control Panel)".to_string(),
                subtitle: "Tema, tata letak hybrid, input & info VMware (Super+I)".to_string(),
                tag: "APP",
                action: CommandAction::LaunchSettings,
            },
            CommandEntry {
                title: "Ganti Mode Tiling / Floating".to_string(),
                subtitle: "Ubah tata letak workspace aktif (Super+Spasi)".to_string(),
                tag: "WM",
                action: CommandAction::ToggleLayout,
            },
            CommandEntry {
                title: "Tema: Midnight Cyan".to_string(),
                subtitle: "Palet biru gelap futuristik (Default)".to_string(),
                tag: "TEMA",
                action: CommandAction::SwitchTheme("midnight_cyan"),
            },
            CommandEntry {
                title: "Tema: Nusantara Emerald".to_string(),
                subtitle: "Palet hijau zamrud elegan".to_string(),
                tag: "TEMA",
                action: CommandAction::SwitchTheme("nusantara_emerald"),
            },
            CommandEntry {
                title: "Tema: Solaris Amber".to_string(),
                subtitle: "Palet emas hangat kontras tinggi".to_string(),
                tag: "TEMA",
                action: CommandAction::SwitchTheme("solaris_amber"),
            },
            CommandEntry {
                title: "Tema: Sakura Crimson".to_string(),
                subtitle: "Palet merah muda & ungu gelap".to_string(),
                tag: "TEMA",
                action: CommandAction::SwitchTheme("sakura_crimson"),
            },
            CommandEntry {
                title: "Pindah ke Workspace 1 (Karsa)".to_string(),
                subtitle: "Pintasan Super+1".to_string(),
                tag: "WS",
                action: CommandAction::SwitchWorkspace(0),
            },
            CommandEntry {
                title: "Pindah ke Workspace 2 (Kode)".to_string(),
                subtitle: "Pintasan Super+2".to_string(),
                tag: "WS",
                action: CommandAction::SwitchWorkspace(1),
            },
            CommandEntry {
                title: "Keluar Sesi (Kembali ke Layar Login)".to_string(),
                subtitle: "Akhiri KarsaDE dan kembali ke karsa-dm (Super+Shift+E)".to_string(),
                tag: "SESI",
                action: CommandAction::Logout,
            },
            CommandEntry {
                title: "Reboot Sistem".to_string(),
                subtitle: "Muat ulang mesin virtual / komputer".to_string(),
                tag: "DAYA",
                action: CommandAction::Reboot,
            },
            CommandEntry {
                title: "Matikan Sistem (Power Off)".to_string(),
                subtitle: "Matikan Debian / VMware dengan aman".to_string(),
                tag: "DAYA",
                action: CommandAction::PowerOff,
            },
        ];

        let ql = q.to_lowercase();
        for entry in catalog {
            if ql.is_empty()
                || entry.title.to_lowercase().contains(&ql)
                || entry.subtitle.to_lowercase().contains(&ql)
                || entry.tag.to_lowercase().contains(&ql)
            {
                items.push(entry);
            }
        }
        self.cmd_items = items;
        if self.cmd_selected >= self.cmd_items.len() {
            self.cmd_selected = 0;
        }
    }

    pub fn execute_command_entry(state: &mut KarsaState, action: CommandAction) {
        state.shell.cmd_open = false;
        match action {
            CommandAction::LaunchTerm => state.spawn_app("/usr/local/bin/karsa-term", &[]),
            CommandAction::LaunchFiles => state.spawn_app("/usr/local/bin/karsa-files", &[]),
            CommandAction::LaunchSettings => state.spawn_app("/usr/local/bin/karsa-settings", &[]),
            CommandAction::ToggleLayout => state.toggle_workspace_layout(),
            CommandAction::SwitchTheme(id) => {
                state.config.theme_preset = id.to_string();
                let _ = state.config.save();
                state.needs_redraw = true;
            }
            CommandAction::SwitchWorkspace(ws) => state.switch_workspace(ws),
            CommandAction::RunShell(cmd_str) => {
                if !cmd_str.is_empty() {
                    let _ = Command::new("/bin/bash").arg("-c").arg(cmd_str).spawn();
                }
            }
            CommandAction::Logout => {
                state.should_quit = true;
            }
            CommandAction::Reboot => {
                let _ = Command::new("systemctl").arg("reboot").spawn();
            }
            CommandAction::PowerOff => {
                let _ = Command::new("systemctl").arg("poweroff").spawn();
            }
            CommandAction::Noop => {}
        }
    }

    fn canvas_to_mem_buffer(scratch_bgra: &mut Vec<u8>, canvas: &Canvas) -> MemoryRenderBuffer {
        let w = canvas.width() as i32;
        let h = canvas.height() as i32;
        let needed = (w as usize) * (h as usize) * 4;
        if scratch_bgra.len() < needed {
            scratch_bgra.resize(needed, 0);
        }
        rgba_to_bgra_argb(canvas.data(), &mut scratch_bgra[..needed]);
        MemoryRenderBuffer::from_slice(
            &scratch_bgra[..needed],
            Fourcc::Argb8888,
            (w, h),
            1,
            Transform::Normal,
            None,
        )
    }

    pub fn wallpaper_element(
        &mut self,
        renderer: &mut PixmanRenderer,
        w: i32,
        h: i32,
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        let need_rebuild = match &self.wallpaper_cache {
            Some((cw, ch, id, _)) => *cw != w || *ch != h || id != pal.id,
            None => true,
        };
        if need_rebuild {
            let mut canvas = Canvas::new(w.max(1) as u32, h.max(1) as u32);
            canvas.draw_wallpaper(pal);
            let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &canvas);
            self.wallpaper_cache = Some((w, h, pal.id.to_string(), buf));
        }
        let (_, _, _, buf) = self.wallpaper_cache.as_ref()?;
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            Point::from((0.0, 0.0)),
            buf,
            None,
            None,
            None,
            Kind::Unspecified,
        )
        .ok()
    }

    pub fn cursor_element(
        &mut self,
        renderer: &mut PixmanRenderer,
        pos: Point<f64, Logical>,
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        let need_rebuild = match &self.cursor_cache {
            Some((id, _)) => id != pal.id,
            None => true,
        };
        if need_rebuild {
            let mut canvas = Canvas::new(24, 24);
            canvas.clear([0, 0, 0, 0]);
            canvas.draw_cursor(1.0, 1.0, pal.accent);
            let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &canvas);
            self.cursor_cache = Some((pal.id.to_string(), buf));
        }
        let (_, buf) = self.cursor_cache.as_ref()?;
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            Point::from((pos.x - 1.0, pos.y - 1.0)),
            buf,
            None,
            None,
            None,
            Kind::Cursor,
        )
        .ok()
    }

    pub fn top_bar_element(
        &mut self,
        renderer: &mut PixmanRenderer,
        screen_w: i32,
        active_ws: usize,
        ws_counts: [usize; 4],
        ws_names: [&str; 4],
        layout: LayoutMode,
        focused_title: &str,
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        let w = screen_w.max(320) as u32;
        let h = TOP_BAR_H as u32;
        self.top_canvas.resize(w, h);
        self.top_canvas.clear([0, 0, 0, 0]);

        self.top_bar_rect = Rect::new(0.0, 0.0, w as f32, h as f32);
        self.top_canvas.fill_rect(
            self.top_bar_rect,
            [pal.bg_surface[0], pal.bg_surface[1], pal.bg_surface[2], 235],
        );
        self.top_canvas.draw_line(
            0.0,
            h as f32 - 1.0,
            w as f32,
            h as f32 - 1.0,
            1.0,
            pal.border_subtle,
        );

        // Command button
        self.cmd_btn_rect = Rect::new(8.0, 5.0, 90.0, 26.0);
        let cmd_bg = if self.cmd_open { pal.accent } else { pal.bg_elevated };
        let cmd_fg = if self.cmd_open { [10, 14, 20, 255] } else { pal.fg_primary };
        self.top_canvas.fill_rounded_rect(self.cmd_btn_rect, 7.0, cmd_bg);
        self.top_canvas.draw_icon_karsa(
            Rect::new(14.0, 9.0, 18.0, 18.0),
            if self.cmd_open { [10, 14, 20, 255] } else { pal.accent },
            pal.accent_glow,
        );
        self.top_canvas.draw_text(
            &mut self.fonts,
            "Karsa",
            37.0,
            9.0,
            13.0,
            FontKind::Bold,
            cmd_fg,
        );

        // Workspaces 1..4
        let mut wx = 106.0;
        for i in 0..4 {
            let label = ws_names[i];
            let bw = self.fonts.measure_text(label, 12.0, FontKind::Bold) + 22.0;
            let r = Rect::new(wx, 5.0, bw, 26.0);
            self.ws_btn_rects[i] = r;
            let is_active = i == active_ws;
            let bg = if is_active { pal.accent } else { pal.bg_elevated };
            let fg = if is_active { [10, 14, 20, 255] } else { pal.fg_muted };
            self.top_canvas.fill_rounded_rect(r, 7.0, bg);
            self.top_canvas
                .draw_text(&mut self.fonts, label, r.x + 8.0, r.y + 5.0, 12.0, FontKind::Bold, fg);
            if ws_counts[i] > 0 {
                let dot_col = if is_active { [10, 14, 20, 255] } else { pal.accent_glow };
                self.top_canvas.fill_circle(r.x + r.w - 7.0, r.y + 13.0, 2.5, dot_col);
            }
            wx += bw + 6.0;
        }

        // Layout Mode Pill
        let mode_label = match layout {
            LayoutMode::Tiling => "⊞ Tile",
            LayoutMode::Floating => "❐ Float",
        };
        let mw = self.fonts.measure_text(mode_label, 12.0, FontKind::Bold) + 18.0;
        self.layout_btn_rect = Rect::new(wx + 4.0, 5.0, mw, 26.0);
        self.top_canvas
            .fill_rounded_rect(self.layout_btn_rect, 7.0, pal.bg_elevated);
        self.top_canvas
            .stroke_rounded_rect(self.layout_btn_rect, 7.0, 1.0, pal.accent);
        self.top_canvas.draw_text(
            &mut self.fonts,
            mode_label,
            self.layout_btn_rect.x + 9.0,
            self.layout_btn_rect.y + 5.0,
            12.0,
            FontKind::Bold,
            pal.accent_glow,
        );

        // Right-side telemetry & Power button
        let (hr, min, _, date_str) = local_time_hms();
        let clock_str = format!("{date_str}  {hr:02}:{min:02}");
        let sys_str = format!(
            "CPU {:>2.0}%  •  RAM {}/{}M",
            self.cpu_pct, self.mem_used_mib, self.mem_total_mib
        );

        self.power_btn_rect = Rect::new(w as f32 - 84.0, 5.0, 76.0, 26.0);
        self.top_canvas
            .fill_rounded_rect(self.power_btn_rect, 7.0, pal.bg_elevated);
        self.top_canvas
            .stroke_rounded_rect(self.power_btn_rect, 7.0, 1.0, pal.danger);
        self.top_canvas.draw_text(
            &mut self.fonts,
            "⏻ Sesi",
            self.power_btn_rect.x + 11.0,
            self.power_btn_rect.y + 5.0,
            12.0,
            FontKind::Bold,
            pal.danger,
        );

        let clock_w = self.fonts.measure_text(&clock_str, 12.5, FontKind::Bold);
        let clock_x = self.power_btn_rect.x - clock_w - 14.0;
        self.top_canvas.draw_text(
            &mut self.fonts,
            &clock_str,
            clock_x,
            10.0,
            12.5,
            FontKind::Bold,
            pal.fg_primary,
        );

        let sys_w = self.fonts.measure_text(&sys_str, 11.5, FontKind::Mono);
        let sys_x = clock_x - sys_w - 18.0;
        if sys_x > self.layout_btn_rect.x + self.layout_btn_rect.w + 20.0 {
            self.top_canvas.fill_rounded_rect(
                Rect::new(sys_x - 8.0, 6.0, sys_w + 16.0, 24.0),
                6.0,
                pal.bg_base,
            );
            self.top_canvas.draw_text(
                &mut self.fonts,
                &sys_str,
                sys_x,
                10.5,
                11.5,
                FontKind::Mono,
                pal.fg_muted,
            );
        }

        // Focused window title in remaining center gap
        let center_start = self.layout_btn_rect.x + self.layout_btn_rect.w + 16.0;
        let center_end = sys_x - 20.0;
        if center_end - center_start > 100.0 && !focused_title.is_empty() {
            self.top_canvas.draw_text_clipped(
                &mut self.fonts,
                focused_title,
                center_start,
                10.0,
                12.5,
                FontKind::Regular,
                pal.fg_muted,
                Some(center_end - center_start),
            );
        }

        let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &self.top_canvas);
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            Point::from((0.0, 0.0)),
            &buf,
            None,
            None,
            None,
            Kind::Unspecified,
        )
        .ok()
    }

    pub fn dock_element(
        &mut self,
        renderer: &mut PixmanRenderer,
        screen_w: i32,
        screen_h: i32,
        running_app_ids: &[String],
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        let dock_w = 432u32;
        let dock_h = 52u32;
        let dx = ((screen_w as f32 - dock_w as f32) * 0.5).max(8.0);
        let dy = (screen_h as f32 - dock_h as f32 - 8.0).max(40.0);
        self.dock_rect = Rect::new(dx, dy, dock_w as f32, dock_h as f32);

        self.dock_canvas.resize(dock_w, dock_h);
        self.dock_canvas.clear([0, 0, 0, 0]);

        let local_bg = Rect::new(0.0, 0.0, dock_w as f32, dock_h as f32);
        self.dock_canvas.fill_rounded_rect(
            local_bg,
            14.0,
            [pal.bg_surface[0], pal.bg_surface[1], pal.bg_surface[2], 235],
        );
        self.dock_canvas
            .stroke_rounded_rect(local_bg, 14.0, 1.2, pal.border_subtle);

        let entries = [
            (DockAction::ToggleCommand, "Command", ""),
            (DockAction::LaunchTerm, "Terminal", "karsa-term"),
            (DockAction::LaunchFiles, "Berkas", "karsa-files"),
            (DockAction::LaunchSettings, "Pengaturan", "karsa-settings"),
        ];

        self.dock_items.clear();
        let item_w = 98.0;
        let gap = 8.0;
        let start_x = 12.0;

        for (idx, (act, label, app_id)) in entries.iter().enumerate() {
            let ix = start_x + (idx as f32) * (item_w + gap);
            let local_r = Rect::new(ix, 6.0, item_w, 40.0);
            let screen_r = Rect::new(dx + ix, dy + 6.0, item_w, 40.0);
            self.dock_items.push((act.clone(), screen_r));

            let is_running = !app_id.is_empty() && running_app_ids.iter().any(|a| a == app_id);
            let is_cmd_active = *act == DockAction::ToggleCommand && self.cmd_open;
            let bg = if is_cmd_active || is_running {
                pal.bg_elevated
            } else {
                [pal.bg_base[0], pal.bg_base[1], pal.bg_base[2], 180]
            };
            self.dock_canvas.fill_rounded_rect(local_r, 9.0, bg);
            if is_cmd_active {
                self.dock_canvas.stroke_rounded_rect(local_r, 9.0, 1.2, pal.accent);
            }

            let icon_r = Rect::new(ix + 7.0, 13.0, 22.0, 22.0);
            match act {
                DockAction::ToggleCommand => {
                    self.dock_canvas.draw_icon_karsa(icon_r, pal.accent, pal.accent_glow)
                }
                DockAction::LaunchTerm => {
                    self.dock_canvas.draw_icon_terminal(icon_r, pal.accent, pal.fg_primary)
                }
                DockAction::LaunchFiles => {
                    self.dock_canvas.draw_icon_folder(icon_r, pal.warning)
                }
                DockAction::LaunchSettings => {
                    self.dock_canvas.draw_icon_settings(icon_r, pal.accent_glow, pal.bg_base)
                }
            }

            self.dock_canvas.draw_text(
                &mut self.fonts,
                label,
                ix + 33.0,
                16.0,
                11.5,
                FontKind::Bold,
                pal.fg_primary,
            );

            if is_running {
                self.dock_canvas
                    .fill_circle(ix + item_w * 0.5, 44.0, 2.2, pal.accent_glow);
            }
        }

        let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &self.dock_canvas);
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            Point::from((dx as f64, dy as f64)),
            &buf,
            None,
            None,
            None,
            Kind::Unspecified,
        )
        .ok()
    }

    pub fn command_center_element(
        &mut self,
        renderer: &mut PixmanRenderer,
        screen_w: i32,
        screen_h: i32,
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        if !self.cmd_open {
            return None;
        }
        let mw = 640u32.min(screen_w.max(360) as u32 - 32);
        let mh = 430u32.min(screen_h.max(300) as u32 - 80);
        let mx = ((screen_w as f32 - mw as f32) * 0.5).max(16.0);
        let my = ((screen_h as f32 - mh as f32) * 0.42).max(46.0);
        self.cmd_modal_rect = Rect::new(mx, my, mw as f32, mh as f32);

        self.cmd_canvas.resize(mw, mh);
        self.cmd_canvas.clear([0, 0, 0, 0]);

        let local = Rect::new(0.0, 0.0, mw as f32, mh as f32);
        self.cmd_canvas.fill_rounded_rect(local, 14.0, pal.bg_surface);
        self.cmd_canvas.stroke_rounded_rect(local, 14.0, 1.8, pal.accent);

        // Header + Search input
        self.cmd_canvas.draw_text(
            &mut self.fonts,
            "✦  Karsa Command Center",
            18.0,
            14.0,
            15.0,
            FontKind::Bold,
            pal.accent_glow,
        );
        self.cmd_canvas.draw_text(
            &mut self.fonts,
            "Ketik nama app/aksi, '=' hitung, '!' shell",
            mw as f32 - 275.0,
            16.0,
            11.5,
            FontKind::Regular,
            pal.fg_muted,
        );

        let search_r = Rect::new(16.0, 44.0, mw as f32 - 32.0, 40.0);
        self.cmd_canvas.fill_rounded_rect(search_r, 9.0, pal.bg_base);
        self.cmd_canvas.stroke_rounded_rect(search_r, 9.0, 1.5, pal.accent);
        let q_display = if self.cmd_query.is_empty() {
            "Cari aplikasi, ganti tema, pindah workspace..."
        } else {
            &self.cmd_query
        };
        let q_col = if self.cmd_query.is_empty() {
            pal.fg_muted
        } else {
            pal.fg_primary
        };
        self.cmd_canvas.draw_text_clipped(
            &mut self.fonts,
            q_display,
            search_r.x + 14.0,
            search_r.y + 11.0,
            14.5,
            FontKind::Regular,
            q_col,
            Some(search_r.w - 28.0),
        );

        // Results
        self.cmd_row_rects.clear();
        let row_h = 46.0;
        let max_rows = ((mh as f32 - 106.0) / (row_h + 4.0)).floor() as usize;
        for (idx, item) in self.cmd_items.iter().take(max_rows).enumerate() {
            let ry = 96.0 + (idx as f32) * (row_h + 4.0);
            let local_r = Rect::new(16.0, ry, mw as f32 - 32.0, row_h);
            self.cmd_row_rects
                .push(Rect::new(mx + 16.0, my + ry, mw as f32 - 32.0, row_h));

            let selected = idx == self.cmd_selected;
            let bg = if selected { pal.bg_elevated } else { pal.bg_base };
            self.cmd_canvas.fill_rounded_rect(local_r, 8.0, bg);
            if selected {
                self.cmd_canvas.stroke_rounded_rect(local_r, 8.0, 1.2, pal.accent);
            }

            let tag_r = Rect::new(local_r.x + 10.0, local_r.y + 11.0, 56.0, 24.0);
            self.cmd_canvas.fill_rounded_rect(
                tag_r,
                5.0,
                if selected { pal.accent } else { pal.bg_surface },
            );
            self.cmd_canvas.draw_text(
                &mut self.fonts,
                item.tag,
                tag_r.x + 8.0,
                tag_r.y + 5.0,
                11.0,
                FontKind::Bold,
                if selected { [10, 14, 20, 255] } else { pal.accent_glow },
            );

            self.cmd_canvas.draw_text_clipped(
                &mut self.fonts,
                &item.title,
                local_r.x + 78.0,
                local_r.y + 7.0,
                13.5,
                FontKind::Bold,
                pal.fg_primary,
                Some(local_r.w - 92.0),
            );
            self.cmd_canvas.draw_text_clipped(
                &mut self.fonts,
                &item.subtitle,
                local_r.x + 78.0,
                local_r.y + 25.0,
                11.5,
                FontKind::Regular,
                pal.fg_muted,
                Some(local_r.w - 92.0),
            );
        }

        let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &self.cmd_canvas);
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            Point::from((mx as f64, my as f64)),
            &buf,
            None,
            None,
            None,
            Kind::Unspecified,
        )
        .ok()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn window_frame_element(
        &mut self,
        renderer: &mut PixmanRenderer,
        win_id: &ObjectId,
        client_loc: Point<i32, Logical>,
        client_size: (i32, i32),
        title: &str,
        focused: bool,
        floating: bool,
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        let cw = client_size.0.max(80);
        let ch = client_size.1.max(60);
        let frame_x = client_loc.x - FRAME_BORDER;
        let frame_y = client_loc.y - TITLEBAR_H;
        let frame_w = cw + 2 * FRAME_BORDER;
        let frame_h = ch + TITLEBAR_H + FRAME_BORDER;

        // Record interactive hitboxes in screen coordinates
        let close_btn = Rect::new(
            (frame_x + frame_w - 28) as f32,
            (frame_y + 4) as f32,
            22.0,
            20.0,
        );
        let max_btn = Rect::new(
            (frame_x + frame_w - 54) as f32,
            (frame_y + 4) as f32,
            22.0,
            20.0,
        );
        let float_btn = Rect::new(
            (frame_x + frame_w - 82) as f32,
            (frame_y + 4) as f32,
            24.0,
            20.0,
        );
        let resize_grip = Rect::new(
            (frame_x + frame_w - 16) as f32,
            (frame_y + frame_h - 16) as f32,
            16.0,
            16.0,
        );
        self.titlebar_hits.push(TitlebarHit {
            win_id: win_id.clone(),
            bar_rect: Rect::new(frame_x as f32, frame_y as f32, frame_w as f32, TITLEBAR_H as f32),
            float_btn,
            max_btn,
            close_btn,
            resize_grip,
        });

        let need_rebuild = match self.frame_buffers.get(win_id) {
            Some((bw, bh, tid, bfoc, bflt, _)) => {
                *bw != frame_w || *bh != frame_h || tid != pal.id || *bfoc != focused || *bflt != floating
            }
            None => true,
        };

        if need_rebuild {
            let mut canvas = Canvas::new(frame_w as u32, frame_h as u32);
            canvas.clear([0, 0, 0, 0]);

            let full = Rect::new(0.0, 0.0, frame_w as f32, frame_h as f32);
            let border_col = if focused { pal.accent } else { pal.border_subtle };
            let header_col = if focused { pal.bg_elevated } else { pal.bg_surface };

            canvas.fill_rounded_rect(full, 8.0, header_col);
            canvas.stroke_rounded_rect(full, 8.0, 2.0, border_col);

            // Title text
            let badge = if floating { "❐" } else { "⊞" };
            let header_text = format!("{badge}  {title}");
            canvas.draw_text_clipped(
                &mut self.fonts,
                &header_text,
                10.0,
                6.0,
                12.5,
                FontKind::Bold,
                if focused { pal.fg_primary } else { pal.fg_muted },
                Some((frame_w - 102).max(40) as f32),
            );

            // Window action buttons
            let local_float = Rect::new((frame_w - 82) as f32, 4.0, 24.0, 20.0);
            canvas.fill_rounded_rect(local_float, 5.0, pal.bg_base);
            canvas.draw_text(
                &mut self.fonts,
                if floating { "⊞" } else { "❐" },
                local_float.x + 6.0,
                local_float.y + 3.0,
                11.5,
                FontKind::Bold,
                pal.accent_glow,
            );

            let local_max = Rect::new((frame_w - 54) as f32, 4.0, 22.0, 20.0);
            canvas.fill_rounded_rect(local_max, 5.0, pal.bg_base);
            canvas.draw_text(
                &mut self.fonts,
                "□",
                local_max.x + 5.0,
                local_max.y + 2.5,
                12.0,
                FontKind::Bold,
                pal.fg_primary,
            );

            let local_close = Rect::new((frame_w - 28) as f32, 4.0, 22.0, 20.0);
            canvas.fill_rounded_rect(local_close, 5.0, pal.danger);
            canvas.draw_text(
                &mut self.fonts,
                "×",
                local_close.x + 6.0,
                local_close.y + 1.5,
                14.0,
                FontKind::Bold,
                [255, 255, 255, 255],
            );

            let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &canvas);
            self.frame_buffers.insert(
                win_id.clone(),
                (frame_w, frame_h, pal.id.to_string(), focused, floating, buf),
            );
        }

        let (_, _, _, _, _, buf) = self.frame_buffers.get(win_id)?;
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            Point::from((frame_x as f64, frame_y as f64)),
            buf,
            None,
            None,
            None,
            Kind::Unspecified,
        )
        .ok()
    }

    pub fn prune_frame_caches(&mut self, active_ids: &[ObjectId]) {
        self.frame_buffers.retain(|k, _| active_ids.contains(k));
    }
}

pub fn eval_calc(expr: &str) -> Option<f64> {
    let tokens = tokenize_calc(expr)?;
    let mut pos = 0;
    let val = parse_expr(&tokens, &mut pos)?;
    if pos == tokens.len() && val.is_finite() {
        Some(val)
    } else {
        None
    }
}

#[derive(Clone, Debug)]
enum Tok {
    Num(f64),
    Op(char),
}

fn tokenize_calc(s: &str) -> Option<Vec<Tok>> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < bytes.len() && ((bytes[i] as char).is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let n: f64 = s[start..i].parse().ok()?;
            out.push(Tok::Num(n));
        } else if matches!(c, '+' | '-' | '*' | '/' | '(' | ')') {
            out.push(Tok::Op(c));
            i += 1;
        } else {
            return None;
        }
    }
    Some(out)
}

fn parse_expr(toks: &[Tok], pos: &mut usize) -> Option<f64> {
    let mut lhs = parse_term(toks, pos)?;
    while let Some(Tok::Op(op @ ('+' | '-'))) = toks.get(*pos) {
        *pos += 1;
        let rhs = parse_term(toks, pos)?;
        lhs = if *op == '+' { lhs + rhs } else { lhs - rhs };
    }
    Some(lhs)
}

fn parse_term(toks: &[Tok], pos: &mut usize) -> Option<f64> {
    let mut lhs = parse_factor(toks, pos)?;
    while let Some(Tok::Op(op @ ('*' | '/'))) = toks.get(*pos) {
        *pos += 1;
        let rhs = parse_factor(toks, pos)?;
        lhs = if *op == '*' {
            lhs * rhs
        } else if rhs == 0.0 {
            return None;
        } else {
            lhs / rhs
        };
    }
    Some(lhs)
}

fn parse_factor(toks: &[Tok], pos: &mut usize) -> Option<f64> {
    match toks.get(*pos) {
        Some(Tok::Op('-')) => {
            *pos += 1;
            Some(-parse_factor(toks, pos)?)
        }
        Some(Tok::Op('(')) => {
            *pos += 1;
            let v = parse_expr(toks, pos)?;
            if matches!(toks.get(*pos), Some(Tok::Op(')'))) {
                *pos += 1;
                Some(v)
            } else {
                None
            }
        }
        Some(Tok::Num(n)) => {
            *pos += 1;
            Some(*n)
        }
        _ => None,
    }
}
