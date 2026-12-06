use crate::popups::{
    initial_calendar, render_active_popup, ActivePopup, KickoffAction, KickoffItem, KickoffTab,
};
use crate::state::{FRAME_BORDER, TITLEBAR_H};
use karsa_core::sysctl::{AudioState, BluetoothState, NetworkOverview, PowerState, WifiNetwork};
use karsa_core::{
    cpu_usage_percent, local_time_hms, read_cpu_sample, read_mem_mib, read_notifications_since,
    CpuSample, KarsaConfig, LayoutMode, NotificationItem, PanelPosition, ThemePalette,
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
use std::time::Instant;

#[derive(Clone, Debug)]
pub enum PanelHit {
    ToggleKickoff,
    Launch(&'static str),
    TaskWindow(ObjectId),
    Workspace(usize),
    ToggleLayout,
    OpenNet,
    OpenBt,
    OpenAudio,
    OpenPower,
    OpenNotify,
    OpenCalendar,
    ShowDesktop,
}

#[derive(Clone, Debug)]
pub enum PopupHit {
    KickoffSelectTab(KickoffTab),
    KickoffRunIdx(usize),
    KickoffExec(KickoffAction),
    WifiToggle(bool),
    HotspotToggle(bool),
    WifiScan,
    WifiSelectSsid(usize),
    WifiConnectSelected,
    BtTogglePower(bool),
    BtToggleDiscoverable(bool),
    BtScan,
    BtToggleDevice(usize),
    AudioSlider(Rect),
    AudioMuteToggle,
    BrightnessSlider(Rect),
    NightLightToggle,
    PowerProfile(&'static str),
    ClearNotifications,
    CalMonthDelta(i32),
    OpenSettingsTab(&'static str),
}

#[derive(Clone, Debug)]
pub struct TitlebarHit {
    pub win_id: ObjectId,
    pub bar_rect: Rect,
    pub min_btn: Rect,
    pub float_btn: Rect,
    pub max_btn: Rect,
    pub close_btn: Rect,
    pub resize_grip: Rect,
}

pub struct ShellUi {
    pub fonts: FontSystem,
    pub active_popup: ActivePopup,
    pub kickoff_tab: KickoffTab,
    pub kickoff_query: String,
    pub kickoff_selected: usize,
    pub kickoff_items: Vec<KickoffItem>,

    pub net_ov: NetworkOverview,
    pub wifi_list: Vec<WifiNetwork>,
    pub wifi_status: String,
    pub wifi_selected_ssid: Option<String>,
    pub wifi_password_input: String,
    pub bt_state: BluetoothState,
    pub audio_state: AudioState,
    pub power_state: PowerState,

    pub notifications: Vec<NotificationItem>,
    pub unread_notify_count: usize,
    pub active_toasts: Vec<(NotificationItem, Instant)>,
    notify_log_cursor: usize,

    pub cal_year: i32,
    pub cal_month: u32,

    pub panel_rect: Rect,
    pub panel_hits: Vec<(PanelHit, Rect)>,
    pub popup_rect: Rect,
    pub popup_hits: Vec<(PopupHit, Rect)>,
    pub titlebar_hits: Vec<TitlebarHit>,

    wallpaper_cache: Option<(i32, i32, String, String, MemoryRenderBuffer)>,
    cursor_cache: Option<(String, MemoryRenderBuffer)>,
    frame_buffers: HashMap<ObjectId, (i32, i32, String, bool, bool, MemoryRenderBuffer)>,

    panel_canvas: Canvas,
    widget_canvas: Canvas,
    pub popup_canvas: Canvas,
    toast_canvas: Canvas,
    lock_canvas: Canvas,
    scratch_bgra: Vec<u8>,

    cpu_prev: Option<CpuSample>,
    pub cpu_pct: f32,
    pub mem_used_mib: u64,
    pub mem_total_mib: u64,
    last_telemetry: Instant,
}

impl ShellUi {
    pub fn new(brightness_pct: u8) -> Self {
        let cpu_prev = read_cpu_sample();
        let (mem_used_mib, mem_total_mib) = read_mem_mib();
        let (cal_year, cal_month) = initial_calendar();
        let (cursor, existing_notifs) = read_notifications_since(0);
        Self {
            fonts: FontSystem::new(),
            active_popup: ActivePopup::None,
            kickoff_tab: KickoffTab::Favorit,
            kickoff_query: String::new(),
            kickoff_selected: 0,
            kickoff_items: Vec::new(),
            net_ov: NetworkOverview::default(),
            wifi_list: Vec::new(),
            wifi_status: "Klik '↻ Pindai' untuk mencari jaringan Wi-Fi.".to_string(),
            wifi_selected_ssid: None,
            wifi_password_input: String::new(),
            bt_state: BluetoothState::default(),
            audio_state: AudioState::default(),
            power_state: PowerState {
                battery_pct: None,
                charging: false,
                ac_online: true,
                brightness_pct,
                has_hw_backlight: false,
            },
            notifications: existing_notifs,
            unread_notify_count: 0,
            active_toasts: Vec::new(),
            notify_log_cursor: cursor,
            cal_year,
            cal_month,
            panel_rect: Rect::default(),
            panel_hits: Vec::new(),
            popup_rect: Rect::default(),
            popup_hits: Vec::new(),
            titlebar_hits: Vec::new(),
            wallpaper_cache: None,
            cursor_cache: None,
            frame_buffers: HashMap::new(),
            panel_canvas: Canvas::new(1280, 48),
            widget_canvas: Canvas::new(260, 128),
            popup_canvas: Canvas::new(560, 470),
            toast_canvas: Canvas::new(320, 160),
            lock_canvas: Canvas::new(1280, 800),
            scratch_bgra: Vec::new(),
            cpu_prev,
            cpu_pct: 0.0,
            mem_used_mib,
            mem_total_mib,
            last_telemetry: Instant::now(),
        }
    }

    pub fn push_toast(&mut self, category: &str, title: &str, body: &str) {
        let (h, m, _, _) = local_time_hms();
        let item = NotificationItem {
            id: self.notifications.len() as u64 + 1,
            category: category.to_string(),
            title: title.to_string(),
            body: body.to_string(),
            time_str: format!("{h:02}:{m:02}"),
        };
        self.notifications.push(item.clone());
        if self.notifications.len() > 30 {
            self.notifications.remove(0);
        }
        self.unread_notify_count += 1;
        self.active_toasts.push((item, Instant::now()));
        if self.active_toasts.len() > 3 {
            self.active_toasts.remove(0);
        }
    }

    pub fn update_telemetry(&mut self) -> bool {
        let mut changed = false;
        let before_toasts = self.active_toasts.len();
        self.active_toasts
            .retain(|(_, ts)| ts.elapsed().as_secs_f32() < 4.5);
        if self.active_toasts.len() != before_toasts {
            changed = true;
        }

        let (new_cursor, new_items) = read_notifications_since(self.notify_log_cursor);
        if new_cursor != self.notify_log_cursor {
            self.notify_log_cursor = new_cursor;
            for it in new_items {
                self.notifications.push(it.clone());
                self.unread_notify_count += 1;
                self.active_toasts.push((it, Instant::now()));
            }
            if self.active_toasts.len() > 3 {
                let excess = self.active_toasts.len() - 3;
                self.active_toasts.drain(0..excess);
            }
            changed = true;
        }

        if self.last_telemetry.elapsed().as_secs() >= 2 {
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
            changed = true;
        }
        changed
    }

    pub fn toggle_popup(&mut self, target: ActivePopup) {
        if self.active_popup == target {
            self.active_popup = ActivePopup::None;
        } else {
            if matches!(target, ActivePopup::NotificationCenter) {
                self.unread_notify_count = 0;
            }
            if matches!(target, ActivePopup::KickoffMenu) {
                self.kickoff_query.clear();
                self.kickoff_selected = 0;
            }
            self.active_popup = target;
        }
    }

    pub fn canvas_to_mem_buffer(scratch_bgra: &mut Vec<u8>, canvas: &Canvas) -> MemoryRenderBuffer {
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
        style: &str,
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        let need_rebuild = match &self.wallpaper_cache {
            Some((cw, ch, id, st, _)) => *cw != w || *ch != h || id != pal.id || st != style,
            None => true,
        };
        if need_rebuild {
            let mut canvas = Canvas::new(w.max(1) as u32, h.max(1) as u32);
            canvas.draw_wallpaper_styled(pal, style);
            let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &canvas);
            self.wallpaper_cache = Some((w, h, pal.id.to_string(), style.to_string(), buf));
        }
        let (_, _, _, _, buf) = self.wallpaper_cache.as_ref()?;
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

    pub fn desktop_widget_element(
        &mut self,
        renderer: &mut PixmanRenderer,
        screen_w: i32,
        cfg: &KarsaConfig,
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        if !cfg.show_desktop_widgets {
            return None;
        }
        let ww = 258u32;
        let wh = 128u32;
        let wx = (screen_w as f32 - ww as f32 - 20.0).max(16.0);
        let wy = if cfg.panel_position == PanelPosition::Top {
            (cfg.panel_height + 24) as f32
        } else {
            20.0
        };

        self.widget_canvas.resize(ww, wh);
        self.widget_canvas.clear([0, 0, 0, 0]);
        let r = Rect::new(0.0, 0.0, ww as f32, wh as f32);
        self.widget_canvas.fill_rounded_rect(
            r,
            14.0,
            [pal.bg_surface[0], pal.bg_surface[1], pal.bg_surface[2], 195],
        );
        self.widget_canvas
            .stroke_rounded_rect(r, 14.0, 1.2, pal.border_subtle);

        let (hr, min, _, date_str) = local_time_hms();
        self.widget_canvas.draw_text(
            &mut self.fonts,
            &format!("{hr:02}:{min:02}"),
            16.0,
            12.0,
            26.0,
            FontKind::Bold,
            pal.accent_glow,
        );
        self.widget_canvas.draw_text(
            &mut self.fonts,
            &date_str,
            106.0,
            22.0,
            12.0,
            FontKind::Regular,
            pal.fg_muted,
        );

        // CPU bar
        self.widget_canvas.draw_text(
            &mut self.fonts,
            &format!("CPU  {:>2.0}%", self.cpu_pct),
            16.0,
            54.0,
            11.5,
            FontKind::Mono,
            pal.fg_primary,
        );
        let cpu_bar = Rect::new(98.0, 56.0, 144.0, 10.0);
        self.widget_canvas.fill_rounded_rect(cpu_bar, 5.0, pal.bg_base);
        self.widget_canvas.fill_rounded_rect(
            Rect::new(cpu_bar.x, cpu_bar.y, (cpu_bar.w * (self.cpu_pct / 100.0)).max(6.0), 10.0),
            5.0,
            pal.accent,
        );

        // RAM bar
        let ram_pct = if self.mem_total_mib > 0 {
            self.mem_used_mib as f32 / self.mem_total_mib as f32
        } else {
            0.0
        };
        self.widget_canvas.draw_text(
            &mut self.fonts,
            &format!("RAM  {}M", self.mem_used_mib),
            16.0,
            76.0,
            11.5,
            FontKind::Mono,
            pal.fg_primary,
        );
        let ram_bar = Rect::new(98.0, 78.0, 144.0, 10.0);
        self.widget_canvas.fill_rounded_rect(ram_bar, 5.0, pal.bg_base);
        self.widget_canvas.fill_rounded_rect(
            Rect::new(ram_bar.x, ram_bar.y, (ram_bar.w * ram_pct).max(6.0), 10.0),
            5.0,
            pal.success,
        );

        let net_txt = if !self.net_ov.active_conn.is_empty() {
            format!("Jaringan: {}", self.net_ov.active_conn)
        } else {
            "KarsaDE Plasma • Siap".to_string()
        };
        self.widget_canvas.draw_text_clipped(
            &mut self.fonts,
            &net_txt,
            16.0,
            100.0,
            11.0,
            FontKind::Regular,
            pal.fg_muted,
            Some(ww as f32 - 32.0),
        );

        let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &self.widget_canvas);
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            Point::from((wx as f64, wy as f64)),
            &buf,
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

    #[allow(clippy::too_many_arguments)]
    pub fn plasma_panel_element(
        &mut self,
        renderer: &mut PixmanRenderer,
        screen_w: i32,
        screen_h: i32,
        cfg: &KarsaConfig,
        active_ws: usize,
        ws_layout: LayoutMode,
        tasks: &[(ObjectId, String, String, bool, bool)],
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        let margin = if cfg.panel_floating { 8 } else { 0 };
        let pw = (screen_w - 2 * margin).max(360) as u32;
        let ph = cfg.panel_height.clamp(40, 56) as u32;
        let px = margin as f32;
        let py = match cfg.panel_position {
            PanelPosition::Bottom => (screen_h - ph as i32 - margin).max(0) as f32,
            PanelPosition::Top => margin as f32,
        };
        self.panel_rect = Rect::new(px, py, pw as f32, ph as f32);
        self.panel_hits.clear();

        self.panel_canvas.resize(pw, ph);
        self.panel_canvas.clear([0, 0, 0, 0]);
        let local = Rect::new(0.0, 0.0, pw as f32, ph as f32);
        let radius = if cfg.panel_floating { 12.0 } else { 0.0 };
        self.panel_canvas.fill_rounded_rect(
            local,
            radius,
            [pal.bg_surface[0], pal.bg_surface[1], pal.bg_surface[2], 238],
        );
        self.panel_canvas
            .stroke_rounded_rect(local, radius, 1.1, pal.border_subtle);

        let cy = (ph as f32 - 32.0) * 0.5;

        // 1. Kickoff Button
        let kick_r = Rect::new(8.0, cy, 38.0, 32.0);
        let kick_act = matches!(self.active_popup, ActivePopup::KickoffMenu);
        self.panel_canvas.fill_rounded_rect(
            kick_r,
            8.0,
            if kick_act { pal.accent } else { pal.bg_elevated },
        );
        self.panel_canvas.draw_icon_karsa(
            Rect::new(kick_r.x + 8.0, kick_r.y + 5.0, 22.0, 22.0),
            if kick_act { pal.contrast_on_accent() } else { pal.accent },
            pal.accent_glow,
        );
        self.panel_hits.push((
            PanelHit::ToggleKickoff,
            Rect::new(px + kick_r.x, py + kick_r.y, kick_r.w, kick_r.h),
        ));

        // 2. Pinned Quick Launchers (Terminal, Berkas, Editor, Monitor, Pengaturan)
        let mut x = 54.0;
        let pinned = [
            ("/usr/local/bin/karsa-term", 0),
            ("/usr/local/bin/karsa-files", 1),
            ("/usr/local/bin/karsa-editor", 2),
            ("/usr/local/bin/karsa-monitor", 3),
            ("/usr/local/bin/karsa-settings", 4),
        ];
        for (bin, kind) in pinned {
            let lr = Rect::new(x, cy, 32.0, 32.0);
            self.panel_canvas.fill_rounded_rect(lr, 7.0, pal.bg_elevated);
            let ir = Rect::new(lr.x + 5.0, lr.y + 5.0, 22.0, 22.0);
            match kind {
                0 => self.panel_canvas.draw_icon_terminal(ir, pal.accent, pal.fg_primary),
                1 => self.panel_canvas.draw_icon_folder(ir, pal.warning),
                2 => self.panel_canvas.draw_icon_editor(ir, pal.accent_glow, pal.fg_primary),
                3 => self.panel_canvas.draw_icon_monitor(ir, pal.success, pal.fg_primary),
                _ => self.panel_canvas.draw_icon_settings(ir, pal.accent_glow, pal.bg_elevated),
            }
            self.panel_hits.push((
                PanelHit::Launch(bin),
                Rect::new(px + lr.x, py + lr.y, lr.w, lr.h),
            ));
            x += 36.0;
        }

        // Divider
        self.panel_canvas
            .draw_line(x + 2.0, cy + 4.0, x + 2.0, cy + 28.0, 1.0, pal.border_subtle);
        x += 8.0;

        // 3. Right-side System Tray + Pager + Clock + Show Desktop (reserve from right edge)
        let mut rx = pw as f32 - 8.0;

        // Show Desktop pill
        let sd_r = Rect::new(rx - 14.0, cy + 2.0, 14.0, 28.0);
        self.panel_canvas.fill_rounded_rect(sd_r, 4.0, pal.bg_elevated);
        self.panel_canvas
            .draw_line(sd_r.x + 4.0, sd_r.y + 6.0, sd_r.x + 4.0, sd_r.y + 22.0, 2.0, pal.accent);
        self.panel_hits.push((
            PanelHit::ShowDesktop,
            Rect::new(px + sd_r.x, py + sd_r.y, sd_r.w, sd_r.h),
        ));
        rx -= 20.0;

        // Clock & Date button
        let (hr, min, _, date_str) = local_time_hms();
        let time_s = format!("{hr:02}:{min:02}");
        let clk_w = 88.0;
        let clk_r = Rect::new(rx - clk_w, cy, clk_w, 32.0);
        let clk_act = matches!(self.active_popup, ActivePopup::CalendarPopup);
        self.panel_canvas.fill_rounded_rect(
            clk_r,
            7.0,
            if clk_act { pal.bg_elevated } else { [0, 0, 0, 0] },
        );
        self.panel_canvas.draw_text(
            &mut self.fonts,
            &time_s,
            clk_r.x + 22.0,
            clk_r.y + 3.0,
            13.0,
            FontKind::Bold,
            pal.fg_primary,
        );
        self.panel_canvas.draw_text_clipped(
            &mut self.fonts,
            &date_str,
            clk_r.x + 6.0,
            clk_r.y + 18.0,
            9.5,
            FontKind::Regular,
            pal.fg_muted,
            Some(clk_w - 8.0),
        );
        self.panel_hits.push((
            PanelHit::OpenCalendar,
            Rect::new(px + clk_r.x, py + clk_r.y, clk_r.w, clk_r.h),
        ));
        rx -= clk_w + 6.0;

        // Tray Icons: Bell, Power, Audio, Bluetooth, Wi-Fi
        let tray_w = 152.0;
        let tray_r = Rect::new(rx - tray_w, cy + 2.0, tray_w, 28.0);
        self.panel_canvas.fill_rounded_rect(tray_r, 8.0, pal.bg_base);
        self.panel_canvas
            .stroke_rounded_rect(tray_r, 8.0, 1.0, pal.border_subtle);

        let tray_slots = [
            (PanelHit::OpenNet, 0),
            (PanelHit::OpenBt, 1),
            (PanelHit::OpenAudio, 2),
            (PanelHit::OpenPower, 3),
            (PanelHit::OpenNotify, 4),
        ];
        for (idx, (hit, kind)) in tray_slots.iter().enumerate() {
            let tx = tray_r.x + 6.0 + (idx as f32) * 29.0;
            let tr = Rect::new(tx, tray_r.y + 2.0, 24.0, 24.0);
            let ir = Rect::new(tx + 3.0, tray_r.y + 3.0, 18.0, 18.0);
            match kind {
                0 => self.panel_canvas.draw_icon_wifi(
                    ir,
                    if !self.net_ov.active_conn.is_empty() { 3 } else { 1 },
                    self.net_ov.wifi_enabled || !self.net_ov.active_conn.is_empty(),
                    pal.accent_glow,
                    pal.fg_muted,
                ),
                1 => self.panel_canvas.draw_icon_bluetooth(
                    ir,
                    self.bt_state.powered,
                    pal.accent_glow,
                    pal.fg_muted,
                ),
                2 => self.panel_canvas.draw_icon_volume(
                    ir,
                    self.audio_state.volume_pct,
                    self.audio_state.muted,
                    pal.fg_primary,
                    pal.fg_muted,
                ),
                3 => self.panel_canvas.draw_icon_battery(
                    ir,
                    self.power_state.battery_pct.unwrap_or(100),
                    pal.success,
                    pal.fg_primary,
                ),
                _ => self.panel_canvas.draw_icon_bell(
                    ir,
                    self.unread_notify_count > 0,
                    pal.accent,
                    pal.fg_primary,
                ),
            }
            self.panel_hits.push((
                hit.clone(),
                Rect::new(px + tr.x, py + tr.y, tr.w, tr.h),
            ));
        }
        rx -= tray_w + 8.0;

        // WM Layout toggle pill
        let mode_lbl = match ws_layout {
            LayoutMode::Tiling => "⊞ Tile",
            LayoutMode::Floating => "❐ Float",
        };
        let mw = 64.0;
        let mr = Rect::new(rx - mw, cy + 2.0, mw, 28.0);
        self.panel_canvas.fill_rounded_rect(mr, 7.0, pal.bg_elevated);
        self.panel_canvas.stroke_rounded_rect(mr, 7.0, 1.0, pal.accent);
        self.panel_canvas.draw_text(
            &mut self.fonts,
            mode_lbl,
            mr.x + 8.0,
            mr.y + 7.0,
            11.0,
            FontKind::Bold,
            pal.accent_glow,
        );
        self.panel_hits.push((
            PanelHit::ToggleLayout,
            Rect::new(px + mr.x, py + mr.y, mr.w, mr.h),
        ));
        rx -= mw + 6.0;

        // Compact Workspace Pager [1][2][3][4]
        let pager_w = 100.0;
        let pager_x = rx - pager_w;
        for i in 0..4 {
            let wr = Rect::new(pager_x + (i as f32) * 24.0, cy + 3.0, 22.0, 26.0);
            let act = i == active_ws;
            self.panel_canvas
                .fill_rounded_rect(wr, 5.0, if act { pal.accent } else { pal.bg_elevated });
            self.panel_canvas.draw_text(
                &mut self.fonts,
                &format!("{}", i + 1),
                wr.x + 7.0,
                wr.y + 6.0,
                11.5,
                FontKind::Bold,
                if act { pal.contrast_on_accent() } else { pal.fg_muted },
            );
            self.panel_hits.push((
                PanelHit::Workspace(i),
                Rect::new(px + wr.x, py + wr.y, wr.w, wr.h),
            ));
        }
        rx = pager_x - 8.0;

        // 4. Center Task Manager (running windows on active workspace)
        let avail_task_w = (rx - x).max(0.0);
        if !tasks.is_empty() && avail_task_w > 70.0 {
            let max_each = 165.0_f32;
            let each_w = ((avail_task_w - (tasks.len() as f32 - 1.0) * 6.0) / tasks.len() as f32)
                .min(max_each)
                .max(54.0);
            let mut tx = x;
            for (wid, title, _app_id, focused, minimized) in tasks {
                if tx + each_w > rx {
                    break;
                }
                let tr = Rect::new(tx, cy + 1.0, each_w, 30.0);
                let bg = if *focused && !*minimized {
                    pal.bg_elevated
                } else {
                    pal.bg_base
                };
                self.panel_canvas.fill_rounded_rect(tr, 7.0, bg);
                if *focused && !*minimized {
                    self.panel_canvas.fill_rect(
                        Rect::new(tr.x + 8.0, tr.y + tr.h - 2.5, tr.w - 16.0, 2.5),
                        pal.accent_glow,
                    );
                }
                self.panel_canvas.draw_text_clipped(
                    &mut self.fonts,
                    title,
                    tr.x + 8.0,
                    tr.y + 8.0,
                    11.5,
                    if *focused { FontKind::Bold } else { FontKind::Regular },
                    if *minimized { pal.fg_muted } else { pal.fg_primary },
                    Some(tr.w - 16.0),
                );
                self.panel_hits.push((
                    PanelHit::TaskWindow(wid.clone()),
                    Rect::new(px + tr.x, py + tr.y, tr.w, tr.h),
                ));
                tx += each_w + 6.0;
            }
        }

        let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &self.panel_canvas);
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            Point::from((px as f64, py as f64)),
            &buf,
            None,
            None,
            None,
            Kind::Unspecified,
        )
        .ok()
    }

    pub fn popup_element(
        &mut self,
        renderer: &mut PixmanRenderer,
        screen_w: i32,
        screen_h: i32,
        cfg: &KarsaConfig,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        let (px, py, _pw, _ph) = render_active_popup(self, screen_w, screen_h, cfg)?;
        let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &self.popup_canvas);
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            Point::from((px as f64, py as f64)),
            &buf,
            None,
            None,
            None,
            Kind::Unspecified,
        )
        .ok()
    }

    pub fn toast_element(
        &mut self,
        renderer: &mut PixmanRenderer,
        screen_w: i32,
        screen_h: i32,
        cfg: &KarsaConfig,
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        if self.active_toasts.is_empty() || !matches!(self.active_popup, ActivePopup::None) {
            return None;
        }
        let n = self.active_toasts.len();
        let tw = 310u32;
        let th = (n as u32) * 58 + 4;
        let tx = (screen_w as f32 - tw as f32 - 14.0).max(8.0);
        let ty = match cfg.panel_position {
            PanelPosition::Bottom => (screen_h - cfg.panel_height - th as i32 - 20).max(16) as f32,
            PanelPosition::Top => (cfg.panel_height + 20) as f32,
        };

        self.toast_canvas.resize(tw, th);
        self.toast_canvas.clear([0, 0, 0, 0]);
        for (i, (item, _)) in self.active_toasts.iter().enumerate() {
            let r = Rect::new(0.0, (i as f32) * 58.0, tw as f32, 52.0);
            self.toast_canvas.fill_rounded_rect(r, 10.0, pal.bg_surface);
            self.toast_canvas.stroke_rounded_rect(r, 10.0, 1.3, pal.accent);
            self.toast_canvas.draw_text_clipped(
                &mut self.fonts,
                &item.title,
                12.0,
                r.y + 8.0,
                12.0,
                FontKind::Bold,
                pal.accent_glow,
                Some(tw as f32 - 24.0),
            );
            self.toast_canvas.draw_text_clipped(
                &mut self.fonts,
                &item.body,
                12.0,
                r.y + 27.0,
                11.0,
                FontKind::Regular,
                pal.fg_primary,
                Some(tw as f32 - 24.0),
            );
        }
        let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &self.toast_canvas);
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            Point::from((tx as f64, ty as f64)),
            &buf,
            None,
            None,
            None,
            Kind::Unspecified,
        )
        .ok()
    }

    pub fn lock_screen_element(
        &mut self,
        renderer: &mut PixmanRenderer,
        w: i32,
        h: i32,
        password: &str,
        error: Option<&str>,
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        self.lock_canvas.resize(w.max(320) as u32, h.max(240) as u32);
        self.lock_canvas.draw_wallpaper_styled(pal, "aurora");
        self.lock_canvas.fill_rect(
            Rect::new(0.0, 0.0, w as f32, h as f32),
            [8, 12, 20, 160],
        );

        let (hr, min, _, date_str) = local_time_hms();
        let tstr = format!("{hr:02}:{min:02}");
        let tw = self.fonts.measure_text(&tstr, 46.0, FontKind::Bold);
        self.lock_canvas.draw_text(
            &mut self.fonts,
            &tstr,
            (w as f32 - tw) * 0.5,
            h as f32 * 0.20,
            46.0,
            FontKind::Bold,
            pal.fg_primary,
        );
        let dw = self.fonts.measure_text(&date_str, 15.0, FontKind::Regular);
        self.lock_canvas.draw_text(
            &mut self.fonts,
            &date_str,
            (w as f32 - dw) * 0.5,
            h as f32 * 0.20 + 58.0,
            15.0,
            FontKind::Regular,
            pal.accent_glow,
        );

        let card = Rect::new((w as f32 - 360.0) * 0.5, h as f32 * 0.44, 360.0, 170.0);
        self.lock_canvas.fill_rounded_rect(card, 14.0, pal.bg_surface);
        self.lock_canvas.stroke_rounded_rect(card, 14.0, 1.5, pal.accent);
        self.lock_canvas.draw_icon_lock(Rect::new(card.x + 20.0, card.y + 18.0, 26.0, 26.0), pal.accent);
        self.lock_canvas.draw_text(
            &mut self.fonts,
            "Layar Terkunci (karsa)",
            card.x + 56.0,
            card.y + 22.0,
            15.0,
            FontKind::Bold,
            pal.fg_primary,
        );
        let pbox = Rect::new(card.x + 20.0, card.y + 64.0, card.w - 40.0, 40.0);
        self.lock_canvas.fill_rounded_rect(pbox, 8.0, pal.bg_base);
        self.lock_canvas.stroke_rounded_rect(pbox, 8.0, 1.4, pal.accent);
        let masked: String = "•".repeat(password.chars().count());
        let ptxt = if masked.is_empty() {
            "Masukkan kata sandi + Enter..."
        } else {
            &masked
        };
        self.lock_canvas.draw_text_clipped(
            &mut self.fonts,
            ptxt,
            pbox.x + 12.0,
            pbox.y + 11.0,
            13.5,
            FontKind::Mono,
            if masked.is_empty() { pal.fg_muted } else { pal.fg_primary },
            Some(pbox.w - 24.0),
        );
        if let Some(err) = error {
            self.lock_canvas.draw_text(
                &mut self.fonts,
                err,
                card.x + 20.0,
                card.y + 122.0,
                12.0,
                FontKind::Bold,
                pal.danger,
            );
        } else {
            self.lock_canvas.draw_text(
                &mut self.fonts,
                "Tekan Enter untuk membuka KarsaDE",
                card.x + 20.0,
                card.y + 122.0,
                11.5,
                FontKind::Regular,
                pal.fg_muted,
            );
        }

        let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &self.lock_canvas);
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

        // 4-button Plasma titlebar: Minimize [_], Float/Tile [❐/⊞], Max [□], Close [×]
        let close_btn = Rect::new((frame_x + frame_w - 28) as f32, (frame_y + 4) as f32, 22.0, 20.0);
        let max_btn = Rect::new((frame_x + frame_w - 54) as f32, (frame_y + 4) as f32, 22.0, 20.0);
        let float_btn = Rect::new((frame_x + frame_w - 82) as f32, (frame_y + 4) as f32, 24.0, 20.0);
        let min_btn = Rect::new((frame_x + frame_w - 108) as f32, (frame_y + 4) as f32, 22.0, 20.0);
        let resize_grip = Rect::new((frame_x + frame_w - 16) as f32, (frame_y + frame_h - 16) as f32, 16.0, 16.0);
        self.titlebar_hits.push(TitlebarHit {
            win_id: win_id.clone(),
            bar_rect: Rect::new(frame_x as f32, frame_y as f32, frame_w as f32, TITLEBAR_H as f32),
            min_btn,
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

            let badge = if floating { "❐" } else { "⊞" };
            canvas.draw_text_clipped(
                &mut self.fonts,
                &format!("{badge}  {title}"),
                10.0,
                6.0,
                12.5,
                FontKind::Bold,
                if focused { pal.fg_primary } else { pal.fg_muted },
                Some((frame_w - 128).max(40) as f32),
            );

            let l_min = Rect::new((frame_w - 108) as f32, 4.0, 22.0, 20.0);
            canvas.fill_rounded_rect(l_min, 5.0, pal.bg_base);
            canvas.draw_text(&mut self.fonts, "_", l_min.x + 7.0, l_min.y + 1.0, 12.0, FontKind::Bold, pal.fg_primary);

            let l_flt = Rect::new((frame_w - 82) as f32, 4.0, 24.0, 20.0);
            canvas.fill_rounded_rect(l_flt, 5.0, pal.bg_base);
            canvas.draw_text(&mut self.fonts, if floating { "⊞" } else { "❐" }, l_flt.x + 6.0, l_flt.y + 3.0, 11.5, FontKind::Bold, pal.accent_glow);

            let l_max = Rect::new((frame_w - 54) as f32, 4.0, 22.0, 20.0);
            canvas.fill_rounded_rect(l_max, 5.0, pal.bg_base);
            canvas.draw_text(&mut self.fonts, "□", l_max.x + 5.0, l_max.y + 2.5, 12.0, FontKind::Bold, pal.fg_primary);

            let l_cls = Rect::new((frame_w - 28) as f32, 4.0, 22.0, 20.0);
            canvas.fill_rounded_rect(l_cls, 5.0, pal.danger);
            canvas.draw_text(&mut self.fonts, "×", l_cls.x + 6.0, l_cls.y + 1.5, 14.0, FontKind::Bold, [255, 255, 255, 255]);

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
