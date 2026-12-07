use crate::popups::{
    initial_calendar, render_active_popup, ActivePopup, StartAction, StartItem, StartTab,
};
use crate::state::{SnapZone, FRAME_BORDER, TITLEBAR_H};
use karsa_core::sysctl::{AudioState, BluetoothState, NetworkOverview, PowerState, WifiNetwork};
use karsa_core::{
    cpu_usage_percent, format_clock_hm, local_date_parts, local_time_hms, month_name_localized,
    pasaran_jawa_name, read_cpu_sample, read_mem_mib, read_notifications_since,
    weekday_name_localized, weekday_sun0, CpuSample, KarsaConfig, LayoutMode, NotificationItem,
    PanelPosition, ThemePalette,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinnedAppKind {
    Konsole,
    Dolphin,
    Kate,
    Settings,
    Monitor,
}

impl PinnedAppKind {
    pub fn matches_window(self, app_id: &str, title: &str) -> bool {
        let a = app_id.to_lowercase();
        let t = title.to_lowercase();
        match self {
            Self::Konsole => a.contains("konsole") || t.contains("konsole") || t.contains("fish"),
            Self::Dolphin => a.contains("dolphin") || t.contains("dolphin"),
            Self::Kate => a.contains("kate") || a.contains("kwrite") || t.contains("kate"),
            Self::Settings => a.contains("karsa-settings") || t.contains("pengaturan sistem"),
            Self::Monitor => a.contains("karsa-monitor") || t.contains("karsa monitor"),
        }
    }
}

#[derive(Clone, Debug)]
pub enum PanelHit {
    ToggleStartMenu,
    OpenSearch,
    ToggleTaskView,
    PinnedOrRunning(PinnedAppKind, Option<ObjectId>),
    TaskWindow(ObjectId),
    ToggleKbLayout,
    ToggleSnapFlyout,
    ToggleQuickSettings,
    ToggleNotifyCalendar,
    ShowDesktop,
}

#[derive(Clone, Debug)]
pub enum PopupHit {
    StartSelectTab(StartTab),
    StartRunIdx(usize),
    StartExec(StartAction),
    OpenSubPopup(ActivePopup),
    WifiToggle(bool),
    HotspotToggle(bool),
    AirplaneToggle(bool),
    WifiScan,
    WifiSelectSsid(usize),
    WifiConnectSelected,
    BtTogglePower(bool),
    BtScan,
    BtToggleDevice(usize),
    AudioSlider(Rect),
    AudioMuteToggle,
    BrightnessSlider(Rect),
    NightLightToggle,
    DndToggle,
    PowerProfile(&'static str),
    ClearNotifications,
    CalMonthDelta(i32),
    OpenSettingsTab(&'static str),
    SnapActiveWindow(SnapZone),
    SwitchWorkspace(usize),
    FocusTaskWindow(ObjectId),
    CloseTaskWindow(ObjectId),
}

#[derive(Clone, Debug)]
pub struct TitlebarHit {
    pub win_id: ObjectId,
    pub bar_rect: Rect,
    pub snap_btn: Rect,
    pub min_btn: Rect,
    pub max_btn: Rect,
    pub close_btn: Rect,
    pub resize_grip: Rect,
}

pub struct ShellUi {
    pub fonts: FontSystem,
    pub active_popup: ActivePopup,
    pub start_tab: StartTab,
    pub start_query: String,
    pub start_selected: usize,
    pub start_items: Vec<StartItem>,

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

    wallpaper_cache: Option<(i32, i32, String, String, String, MemoryRenderBuffer)>,
    cursor_cache: Option<(String, u8, MemoryRenderBuffer)>,
    panel_cache: Option<(String, MemoryRenderBuffer)>,
    frame_buffers: HashMap<ObjectId, (i32, i32, String, String, bool, u8, MemoryRenderBuffer)>,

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
            start_tab: StartTab::Disematkan,
            start_query: String::new(),
            start_selected: 0,
            start_items: Vec::new(),
            net_ov: NetworkOverview::default(),
            wifi_list: Vec::new(),
            wifi_status: "Klik '↻ Pindai Wi-Fi' untuk mencari jaringan.".to_string(),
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
            panel_cache: None,
            frame_buffers: HashMap::new(),
            panel_canvas: Canvas::new(1280, 48),
            widget_canvas: Canvas::new(260, 128),
            popup_canvas: Canvas::new(580, 532),
            toast_canvas: Canvas::new(330, 170),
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
        self.push_toast_with_dnd(category, title, body, false, true);
    }

    pub fn push_toast_with_dnd(
        &mut self,
        category: &str,
        title: &str,
        body: &str,
        suppress_banner: bool,
        enabled: bool,
    ) {
        if !enabled {
            return;
        }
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
        if !suppress_banner {
            self.active_toasts.push((item, Instant::now()));
            if self.active_toasts.len() > 3 {
                self.active_toasts.remove(0);
            }
        }
    }

    pub fn update_telemetry(&mut self, cfg: &KarsaConfig) -> bool {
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
                let app_ok = match it.category.as_str() {
                    "dolphin" => cfg.notif_app_dolphin,
                    "kate" => cfg.notif_app_kate,
                    "konsole" | "shell" => cfg.notif_app_konsole,
                    _ => cfg.notif_app_system,
                };
                if cfg.notifications_enabled && app_ok {
                    self.notifications.push(it.clone());
                    self.unread_notify_count += 1;
                    if !cfg.dnd_mode {
                        self.active_toasts.push((it, Instant::now()));
                    }
                }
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
            if matches!(target, ActivePopup::NotifyCalendar) {
                self.unread_notify_count = 0;
            }
            if matches!(target, ActivePopup::StartMenu) {
                self.start_query.clear();
                self.start_selected = 0;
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
        cfg: &KarsaConfig,
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        let need_rebuild = match &self.wallpaper_cache {
            Some((cw, ch, id, st, img, _)) => {
                *cw != w
                    || *ch != h
                    || id != pal.id
                    || st != &cfg.wallpaper_style
                    || img != &cfg.wallpaper_image_path
            }
            None => true,
        };
        if need_rebuild {
            let mut canvas = Canvas::new(w.max(1) as u32, h.max(1) as u32);
            canvas.draw_wallpaper_with_image(pal, &cfg.wallpaper_style, &cfg.wallpaper_image_path);
            let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &canvas);
            self.wallpaper_cache = Some((
                w,
                h,
                pal.id.to_string(),
                cfg.wallpaper_style.clone(),
                cfg.wallpaper_image_path.clone(),
                buf,
            ));
        }
        let (_, _, _, _, _, buf) = self.wallpaper_cache.as_ref()?;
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
        self.widget_canvas.draw_win11_card(r, pal, true);

        let (hr, min, _, date_str) = local_time_hms();
        let clk = format_clock_hm(hr, min, cfg.clock_24h);
        self.widget_canvas.draw_text(
            &mut self.fonts,
            &clk,
            16.0,
            12.0,
            24.0,
            FontKind::Bold,
            pal.accent,
        );
        self.widget_canvas.draw_text_clipped(
            &mut self.fonts,
            &date_str,
            16.0,
            42.0,
            11.0,
            FontKind::Regular,
            pal.fg_muted,
            Some(226.0),
        );

        self.widget_canvas.draw_text(
            &mut self.fonts,
            &format!("CPU {:>2.0}%", self.cpu_pct),
            16.0,
            66.0,
            11.5,
            FontKind::Mono,
            pal.fg_primary,
        );
        let cpu_bar = Rect::new(98.0, 68.0, 142.0, 9.0);
        self.widget_canvas.fill_rounded_rect(cpu_bar, 4.5, pal.bg_base);
        self.widget_canvas.fill_rounded_rect(
            Rect::new(
                cpu_bar.x,
                cpu_bar.y,
                (cpu_bar.w * (self.cpu_pct / 100.0)).max(6.0),
                9.0,
            ),
            4.5,
            pal.accent,
        );

        let ram_pct = if self.mem_total_mib > 0 {
            self.mem_used_mib as f32 / self.mem_total_mib as f32
        } else {
            0.0
        };
        self.widget_canvas.draw_text(
            &mut self.fonts,
            &format!("RAM {}M", self.mem_used_mib),
            16.0,
            90.0,
            11.5,
            FontKind::Mono,
            pal.fg_primary,
        );
        let ram_bar = Rect::new(98.0, 92.0, 142.0, 9.0);
        self.widget_canvas.fill_rounded_rect(ram_bar, 4.5, pal.bg_base);
        self.widget_canvas.fill_rounded_rect(
            Rect::new(ram_bar.x, ram_bar.y, (ram_bar.w * ram_pct).max(6.0), 9.0),
            4.5,
            pal.success,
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
        cursor_size: u8,
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        let csize = cursor_size.clamp(24, 48);
        let need_rebuild = match &self.cursor_cache {
            Some((id, sz, _)) => id != pal.id || *sz != csize,
            None => true,
        };
        if need_rebuild {
            let dim = (csize as u32) + 8;
            let mut canvas = Canvas::new(dim, dim);
            canvas.clear([0, 0, 0, 0]);
            canvas.draw_cursor_sized(1.0, 1.0, csize, pal.accent);
            let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &canvas);
            self.cursor_cache = Some((pal.id.to_string(), csize, buf));
        }
        let (_, _, buf) = self.cursor_cache.as_ref()?;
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
    pub fn win11_taskbar_element(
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

        let (hr, min, _, _) = local_time_hms();
        let (yr, mo, dy) = local_date_parts();
        let time_s = format_clock_hm(hr, min, cfg.clock_24h);
        let date_s = format!("{dy:02}/{mo:02}/{yr}");

        let fingerprint = format!(
            "{}x{}|{}|{}|{}|{:?}|{:?}|{}|{}|{}|{}|{}|{}|{}|{:?}|{}",
            pw,
            ph,
            pal.id,
            time_s,
            date_s,
            active_ws,
            ws_layout,
            cfg.taskbar_alignment,
            cfg.kb_layout,
            cfg.airplane_mode,
            self.net_ov.wifi_enabled,
            self.net_ov.active_conn,
            self.audio_state.volume_pct,
            self.audio_state.muted,
            self.active_popup,
            tasks
                .iter()
                .map(|(id, t, a, f, m)| format!("{:?}:{}:{}:{}:{}", id, t, a, f, m))
                .collect::<Vec<_>>()
                .join(";")
        );

        let need_rebuild = match &self.panel_cache {
            Some((fp, _)) => fp != &fingerprint,
            None => true,
        };

        if need_rebuild {
            self.panel_hits.clear();
            self.panel_canvas.resize(pw, ph);
            self.panel_canvas.clear([0, 0, 0, 0]);
            let local = Rect::new(0.0, 0.0, pw as f32, ph as f32);
            let rad = if cfg.panel_floating { 10.0 } else { 0.0 };
            let mut bar_col = pal.bg_surface;
            bar_col[3] = if cfg.mica_transparency && !cfg.reduce_transparency {
                238
            } else {
                255
            };
            self.panel_canvas.fill_rounded_rect(local, rad, bar_col);
            if cfg.panel_floating {
                self.panel_canvas
                    .stroke_rounded_rect(local, rad, 1.2, pal.border_subtle);
            } else {
                let border_y = if cfg.panel_position == PanelPosition::Bottom {
                    0.5
                } else {
                    ph as f32 - 1.0
                };
                self.panel_canvas.draw_line(
                    0.0,
                    border_y,
                    pw as f32,
                    border_y,
                    1.0,
                    pal.border_subtle,
                );
            }

            let cy = ((ph as f32 - 38.0) * 0.5).max(3.0);

            // --- Right System Tray ---
            let mut rx = pw as f32 - 4.0;

            // 1. Far-right Show Desktop sliver
            let sd_r = Rect::new(rx - 10.0, 4.0, 8.0, ph as f32 - 8.0);
            self.panel_canvas
                .draw_line(sd_r.x + 3.0, 10.0, sd_r.x + 3.0, ph as f32 - 10.0, 1.5, pal.border_subtle);
            self.panel_hits.push((
                PanelHit::ShowDesktop,
                Rect::new(px + sd_r.x, py + sd_r.y, sd_r.w, sd_r.h),
            ));
            rx -= 14.0;

            // 2. Clock + Date + Notification Dot (Windows 11 2-line right-aligned stack)
            let clk_w = 96.0;
            let clk_r = Rect::new(rx - clk_w, cy + 1.0, clk_w, 36.0);
            let clk_act = matches!(self.active_popup, ActivePopup::NotifyCalendar);
            if clk_act {
                self.panel_canvas
                    .fill_rounded_rect(clk_r, 6.0, pal.bg_elevated);
            }
            let tw = self.fonts.measure_text(&time_s, 12.0, FontKind::Bold);
            self.panel_canvas.draw_text(
                &mut self.fonts,
                &time_s,
                clk_r.x + clk_w - tw - 22.0,
                clk_r.y + 3.0,
                12.0,
                FontKind::Bold,
                pal.fg_primary,
            );
            let dw = self.fonts.measure_text(&date_s, 10.5, FontKind::Regular);
            self.panel_canvas.draw_text(
                &mut self.fonts,
                &date_s,
                clk_r.x + clk_w - dw - 22.0,
                clk_r.y + 19.0,
                10.5,
                FontKind::Regular,
                pal.fg_muted,
            );
            self.panel_canvas.draw_icon_bell(
                Rect::new(clk_r.x + clk_w - 18.0, clk_r.y + 9.0, 15.0, 16.0),
                self.unread_notify_count > 0,
                pal.accent,
                if cfg.dnd_mode {
                    pal.warning
                } else {
                    pal.fg_primary
                },
            );
            self.panel_hits.push((
                PanelHit::ToggleNotifyCalendar,
                Rect::new(px + clk_r.x, py + clk_r.y, clk_r.w, clk_r.h),
            ));
            rx -= clk_w + 4.0;

            // 3. Unified Quick Settings Pill (Wi-Fi/Airplane + Volume + Battery)
            let qs_w = 82.0;
            let qs_r = Rect::new(rx - qs_w, cy + 3.0, qs_w, 32.0);
            let qs_act = matches!(
                self.active_popup,
                ActivePopup::QuickSettings
                    | ActivePopup::NetworkApplet
                    | ActivePopup::BluetoothApplet
            );
            self.panel_canvas.fill_rounded_rect(
                qs_r,
                7.0,
                if qs_act {
                    pal.bg_elevated
                } else {
                    [pal.bg_elevated[0], pal.bg_elevated[1], pal.bg_elevated[2], 140]
                },
            );
            if cfg.airplane_mode {
                self.panel_canvas.draw_icon_airplane(
                    Rect::new(qs_r.x + 7.0, qs_r.y + 7.0, 18.0, 18.0),
                    true,
                    pal.warning,
                    pal.fg_muted,
                );
            } else {
                self.panel_canvas.draw_icon_wifi(
                    Rect::new(qs_r.x + 7.0, qs_r.y + 7.0, 18.0, 18.0),
                    if !self.net_ov.active_conn.is_empty() { 3 } else { 1 },
                    self.net_ov.wifi_enabled || !self.net_ov.active_conn.is_empty(),
                    pal.fg_primary,
                    pal.fg_muted,
                );
            }
            self.panel_canvas.draw_icon_volume(
                Rect::new(qs_r.x + 31.0, qs_r.y + 7.0, 18.0, 18.0),
                self.audio_state.volume_pct,
                self.audio_state.muted,
                pal.fg_primary,
                pal.fg_muted,
            );
            self.panel_canvas.draw_icon_battery(
                Rect::new(qs_r.x + 55.0, qs_r.y + 7.0, 20.0, 18.0),
                self.power_state.battery_pct.unwrap_or(100),
                pal.success,
                pal.fg_primary,
            );
            self.panel_hits.push((
                PanelHit::ToggleQuickSettings,
                Rect::new(px + qs_r.x, py + qs_r.y, qs_r.w, qs_r.h),
            ));
            rx -= qs_w + 4.0;

            // 4. Keyboard Layout Pill (US / ID)
            let kb_r = Rect::new(rx - 36.0, cy + 5.0, 36.0, 28.0);
            self.panel_canvas
                .fill_rounded_rect(kb_r, 6.0, pal.bg_elevated);
            let kb_lbl = cfg.kb_layout.to_uppercase();
            let kbw = self.fonts.measure_text(&kb_lbl, 11.0, FontKind::Bold);
            self.panel_canvas.draw_text(
                &mut self.fonts,
                &kb_lbl,
                kb_r.x + (kb_r.w - kbw) * 0.5,
                kb_r.y + 7.5,
                11.0,
                FontKind::Bold,
                pal.fg_primary,
            );
            self.panel_hits.push((
                PanelHit::ToggleKbLayout,
                Rect::new(px + kb_r.x, py + kb_r.y, kb_r.w, kb_r.h),
            ));
            rx -= 40.0;

            // 5. Snap Layouts quick trigger pill
            let snap_r = Rect::new(rx - 32.0, cy + 5.0, 32.0, 28.0);
            self.panel_canvas.fill_rounded_rect(
                snap_r,
                6.0,
                if matches!(self.active_popup, ActivePopup::SnapFlyout) {
                    pal.accent
                } else {
                    pal.bg_elevated
                },
            );
            self.panel_canvas.draw_text(
                &mut self.fonts,
                "⊞",
                snap_r.x + 9.0,
                snap_r.y + 6.5,
                13.0,
                FontKind::Bold,
                if matches!(self.active_popup, ActivePopup::SnapFlyout) {
                    pal.contrast_on_accent()
                } else {
                    pal.accent
                },
            );
            self.panel_hits.push((
                PanelHit::ToggleSnapFlyout,
                Rect::new(px + snap_r.x, py + snap_r.y, snap_r.w, snap_r.h),
            ));
            rx -= 38.0;

            // --- Match Running Windows to Pinned Apps ---
            let pinned_defs = [
                PinnedAppKind::Konsole,
                PinnedAppKind::Dolphin,
                PinnedAppKind::Kate,
                PinnedAppKind::Settings,
                PinnedAppKind::Monitor,
            ];
            let mut matched_ids: Vec<ObjectId> = Vec::new();
            let mut pinned_state: Vec<(PinnedAppKind, Option<(ObjectId, bool, bool)>)> =
                Vec::with_capacity(5);

            for kind in pinned_defs {
                let found = tasks
                    .iter()
                    .find(|(id, title, app_id, _, _)| {
                        !matched_ids.contains(id) && kind.matches_window(app_id, title)
                    })
                    .map(|(id, _, _, foc, min)| {
                        matched_ids.push(id.clone());
                        (id.clone(), *foc, *min)
                    });
                pinned_state.push((kind, found));
            }

            let extra_windows: Vec<_> = tasks
                .iter()
                .filter(|(id, _, _, _, _)| !matched_ids.contains(id))
                .collect();

            let search_w = if pw >= 1040 { 112.0 } else { 38.0 };
            let icon_slot = 42.0; // 38px button + 4px gap
            let extra_slot = 114.0;
            let dock_total_w = 38.0
                + 4.0
                + search_w
                + 4.0
                + 38.0
                + 8.0
                + (pinned_state.len() as f32) * icon_slot
                + (extra_windows.len().min(3) as f32) * extra_slot;

            let dock_x0 = if cfg.taskbar_alignment == "left" {
                12.0
            } else {
                // Left Desktop Badge when centered
                let ws_badge = Rect::new(12.0, cy + 5.0, 108.0, 28.0);
                self.panel_canvas
                    .fill_rounded_rect(ws_badge, 7.0, pal.bg_elevated);
                let mode_tag = match ws_layout {
                    LayoutMode::Floating => "Float",
                    LayoutMode::Tiling => "Tile",
                };
                self.panel_canvas.draw_text(
                    &mut self.fonts,
                    &format!("D{} • {mode_tag}", active_ws + 1),
                    ws_badge.x + 13.0,
                    ws_badge.y + 7.5,
                    11.5,
                    FontKind::Bold,
                    pal.fg_muted,
                );
                self.panel_hits.push((
                    PanelHit::ToggleTaskView,
                    Rect::new(px + ws_badge.x, py + ws_badge.y, ws_badge.w, ws_badge.h),
                ));

                ((pw as f32 - dock_total_w) * 0.5)
                    .max(132.0)
                    .min((rx - dock_total_w - 8.0).max(12.0))
            };

            let mut dx = dock_x0;

            // A. Windows 11 Start Button
            let start_r = Rect::new(dx, cy, 38.0, 38.0);
            let start_act = matches!(self.active_popup, ActivePopup::StartMenu);
            if start_act {
                self.panel_canvas
                    .fill_rounded_rect(start_r, 7.0, pal.bg_elevated);
            }
            self.panel_canvas.draw_icon_win11_start(
                Rect::new(start_r.x + 7.0, start_r.y + 7.0, 24.0, 24.0),
                pal.accent,
                pal.accent_glow,
            );
            self.panel_hits.push((
                PanelHit::ToggleStartMenu,
                Rect::new(px + start_r.x, py + start_r.y, start_r.w, start_r.h),
            ));
            dx += 42.0;

            // B. Search Pill
            let srch_r = Rect::new(dx, cy + 2.0, search_w, 34.0);
            self.panel_canvas
                .fill_rounded_rect(srch_r, 17.0, pal.bg_base);
            self.panel_canvas
                .stroke_rounded_rect(srch_r, 17.0, 1.0, pal.border_subtle);
            self.panel_canvas.draw_icon_search(
                Rect::new(srch_r.x + 10.0, srch_r.y + 8.0, 18.0, 18.0),
                pal.fg_primary,
                pal.accent,
            );
            if search_w > 50.0 {
                self.panel_canvas.draw_text(
                    &mut self.fonts,
                    if cfg.is_en() { "Search" } else { "Cari" },
                    srch_r.x + 34.0,
                    srch_r.y + 10.0,
                    12.0,
                    FontKind::Regular,
                    pal.fg_muted,
                );
            }
            self.panel_hits.push((
                PanelHit::OpenSearch,
                Rect::new(px + srch_r.x, py + srch_r.y, srch_r.w, srch_r.h),
            ));
            dx += search_w + 4.0;

            // C. Task View Button
            let tv_r = Rect::new(dx, cy, 38.0, 38.0);
            if matches!(self.active_popup, ActivePopup::TaskView) {
                self.panel_canvas
                    .fill_rounded_rect(tv_r, 7.0, pal.bg_elevated);
            }
            self.panel_canvas.draw_icon_taskview(
                Rect::new(tv_r.x + 8.0, tv_r.y + 8.0, 22.0, 22.0),
                pal.fg_primary,
                pal.accent,
            );
            self.panel_hits.push((
                PanelHit::ToggleTaskView,
                Rect::new(px + tv_r.x, py + tv_r.y, tv_r.w, tv_r.h),
            ));
            dx += 44.0;

            // Subtle vertical separator
            self.panel_canvas.draw_line(
                dx - 3.0,
                cy + 7.0,
                dx - 3.0,
                cy + 31.0,
                1.0,
                pal.border_subtle,
            );

            // D. Pinned Apps with Windows 11 Running / Active Bottom Indicator Pill
            for (kind, running) in pinned_state {
                let ar = Rect::new(dx, cy, 38.0, 38.0);
                let is_focused = running.as_ref().map(|(_, f, _)| *f).unwrap_or(false);
                let is_running = running.is_some();
                if is_focused {
                    self.panel_canvas
                        .fill_rounded_rect(ar, 7.0, pal.bg_elevated);
                }
                let ir = Rect::new(ar.x + 8.0, ar.y + 7.0, 22.0, 22.0);
                match kind {
                    PinnedAppKind::Konsole => {
                        self.panel_canvas
                            .draw_icon_konsole(ir, pal.accent, pal.fg_primary)
                    }
                    PinnedAppKind::Dolphin => {
                        self.panel_canvas.draw_icon_dolphin(ir, [252, 200, 66, 255])
                    }
                    PinnedAppKind::Kate => {
                        self.panel_canvas
                            .draw_icon_kate(ir, pal.accent_glow, pal.fg_primary)
                    }
                    PinnedAppKind::Settings => {
                        self.panel_canvas
                            .draw_icon_settings(ir, pal.accent, pal.bg_surface)
                    }
                    PinnedAppKind::Monitor => {
                        self.panel_canvas
                            .draw_icon_monitor(ir, pal.success, pal.fg_primary)
                    }
                }

                if is_running {
                    let pill_w = if is_focused { 16.0 } else { 6.0 };
                    let pill_col = if is_focused { pal.accent } else { pal.fg_muted };
                    self.panel_canvas.fill_rounded_rect(
                        Rect::new(ar.x + (38.0 - pill_w) * 0.5, ar.y + 33.0, pill_w, 3.0),
                        1.5,
                        pill_col,
                    );
                }

                self.panel_hits.push((
                    PanelHit::PinnedOrRunning(kind, running.map(|(id, _, _)| id)),
                    Rect::new(px + ar.x, py + ar.y, ar.w, ar.h),
                ));
                dx += icon_slot;
            }

            // E. Unpinned Extra Running Windows
            for (wid, title, _, focused, minimized) in extra_windows.into_iter().take(3) {
                if dx + 108.0 > rx - 6.0 {
                    break;
                }
                let tr = Rect::new(dx, cy + 2.0, 108.0, 34.0);
                self.panel_canvas.fill_rounded_rect(
                    tr,
                    7.0,
                    if *focused { pal.bg_elevated } else { pal.bg_base },
                );
                self.panel_canvas.draw_text_clipped(
                    &mut self.fonts,
                    title,
                    tr.x + 10.0,
                    tr.y + 9.0,
                    11.5,
                    if *focused {
                        FontKind::Bold
                    } else {
                        FontKind::Regular
                    },
                    if *minimized {
                        pal.fg_muted
                    } else {
                        pal.fg_primary
                    },
                    Some(88.0),
                );
                let pill_w = if *focused { 24.0 } else { 8.0 };
                self.panel_canvas.fill_rounded_rect(
                    Rect::new(tr.x + (108.0 - pill_w) * 0.5, tr.y + 30.0, pill_w, 3.0),
                    1.5,
                    if *focused { pal.accent } else { pal.fg_muted },
                );
                self.panel_hits.push((
                    PanelHit::TaskWindow(wid.clone()),
                    Rect::new(px + tr.x, py + tr.y, tr.w, tr.h),
                ));
                dx += extra_slot;
            }

            let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &self.panel_canvas);
            self.panel_cache = Some((fingerprint, buf));
        }

        let (_, buf) = self.panel_cache.as_ref()?;
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            Point::from((px as f64, py as f64)),
            buf,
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
        active_ws: usize,
        ws_counts: [usize; 4],
        tasks: &[(ObjectId, String, String, bool, bool)],
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        let (px, py, _, _) =
            render_active_popup(self, screen_w, screen_h, cfg, active_ws, ws_counts, tasks)?;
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
        if self.active_toasts.is_empty() || cfg.dnd_mode || !cfg.notifications_enabled {
            return None;
        }
        let tw = 328u32;
        let count = self.active_toasts.len().min(3);
        let th = (count as u32) * 62;
        let tx = (screen_w as i32 - tw as i32 - 16).max(8) as f32;
        let ty = match cfg.panel_position {
            PanelPosition::Bottom => {
                (screen_h - cfg.panel_height - th as i32 - 20).max(16) as f32
            }
            PanelPosition::Top => (cfg.panel_height + 16) as f32,
        };

        self.toast_canvas.resize(tw, th);
        self.toast_canvas.clear([0, 0, 0, 0]);
        for (i, (item, _)) in self.active_toasts.iter().rev().take(3).enumerate() {
            let r = Rect::new(0.0, (i as f32) * 62.0, tw as f32, 56.0);
            self.toast_canvas.draw_win11_card(r, pal, true);
            self.toast_canvas.fill_rounded_rect(
                Rect::new(r.x + 4.0, r.y + 10.0, 3.5, r.h - 20.0),
                2.0,
                pal.accent,
            );
            self.toast_canvas.draw_text_clipped(
                &mut self.fonts,
                &item.title,
                r.x + 16.0,
                r.y + 9.0,
                12.5,
                FontKind::Bold,
                pal.fg_primary,
                Some(tw as f32 - 72.0),
            );
            self.toast_canvas.draw_text(
                &mut self.fonts,
                &item.time_str,
                tw as f32 - 48.0,
                r.y + 10.0,
                11.0,
                FontKind::Mono,
                pal.accent,
            );
            self.toast_canvas.draw_text_clipped(
                &mut self.fonts,
                &item.body,
                r.x + 16.0,
                r.y + 30.0,
                11.5,
                FontKind::Regular,
                pal.fg_muted,
                Some(tw as f32 - 28.0),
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

    #[allow(clippy::too_many_arguments)]
    pub fn lock_screen_element(
        &mut self,
        renderer: &mut PixmanRenderer,
        w: i32,
        h: i32,
        cfg: &KarsaConfig,
        password: &str,
        error: Option<&str>,
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        let uw = w.max(320) as u32;
        let uh = h.max(240) as u32;
        self.lock_canvas.resize(uw, uh);
        self.lock_canvas
            .draw_wallpaper_styled(pal, &cfg.lock_wallpaper_style);
        self.lock_canvas
            .fill_rect(Rect::new(0.0, 0.0, uw as f32, uh as f32), [6, 10, 18, 120]);

        if cfg.lock_show_clock {
            let (hr, min, _, _) = local_time_hms();
            let t_str = format_clock_hm(hr, min, cfg.clock_24h);
            let tw = self.fonts.measure_text(&t_str, 58.0, FontKind::Bold);
            self.lock_canvas.draw_text(
                &mut self.fonts,
                &t_str,
                (uw as f32 - tw) * 0.5,
                uh as f32 * 0.14,
                58.0,
                FontKind::Bold,
                [248, 250, 252, 255],
            );
            let (yr, mo, dy) = local_date_parts();
            let wday = weekday_sun0(yr, mo, dy);
            let pas = if cfg.extra_calendar == "jawa" {
                format!(" {}", pasaran_jawa_name(yr, mo, dy))
            } else {
                String::new()
            };
            let d_str = format!(
                "{}{}, {} {} {}",
                weekday_name_localized(wday, &cfg.display_language),
                pas,
                dy,
                month_name_localized(mo, &cfg.display_language),
                yr
            );
            let dw = self.fonts.measure_text(&d_str, 16.0, FontKind::Bold);
            self.lock_canvas.draw_text(
                &mut self.fonts,
                &d_str,
                (uw as f32 - dw) * 0.5,
                uh as f32 * 0.14 + 68.0,
                16.0,
                FontKind::Bold,
                [226, 232, 240, 240],
            );
        }

        let card = Rect::new((uw as f32 - 380.0) * 0.5, uh as f32 * 0.44, 380.0, 210.0);
        self.lock_canvas.draw_win11_card(card, pal, true);
        self.lock_canvas.draw_icon_lock(
            Rect::new(card.x + 174.0, card.y + 18.0, 32.0, 32.0),
            pal.accent,
        );

        let uname = std::env::var("USER").unwrap_or_else(|_| "karsa".to_string());
        let utitle = format!("{uname}  •  Terkunci");
        let utw = self.fonts.measure_text(&utitle, 15.0, FontKind::Bold);
        self.lock_canvas.draw_text(
            &mut self.fonts,
            &utitle,
            card.x + (card.w - utw) * 0.5,
            card.y + 60.0,
            15.0,
            FontKind::Bold,
            pal.fg_primary,
        );

        let pbox = Rect::new(card.x + 28.0, card.y + 98.0, card.w - 56.0, 42.0);
        self.lock_canvas.fill_rounded_rect(pbox, 7.0, pal.bg_base);
        self.lock_canvas
            .stroke_rounded_rect(pbox, 7.0, 1.5, pal.accent);
        let masked = "•".repeat(password.chars().count());
        let ptxt = if !cfg.lock_require_password {
            "Tekan Enter untuk membuka kunci..."
        } else if masked.is_empty() {
            "Masukkan kata sandi lalu tekan Enter..."
        } else {
            &masked
        };
        self.lock_canvas.draw_text_clipped(
            &mut self.fonts,
            ptxt,
            pbox.x + 14.0,
            pbox.y + 12.0,
            13.5,
            FontKind::Regular,
            if masked.is_empty() {
                pal.fg_muted
            } else {
                pal.fg_primary
            },
            Some(pbox.w - 28.0),
        );

        if let Some(err) = error {
            self.lock_canvas.draw_text(
                &mut self.fonts,
                err,
                card.x + 28.0,
                card.y + 156.0,
                12.5,
                FontKind::Bold,
                pal.danger,
            );
        } else if cfg.lock_show_status {
            let bat = self.power_state.battery_pct.unwrap_or(100);
            let st = format!(
                "Baterai {bat}%  •  Notifikasi: {}",
                if cfg.show_notif_on_lock {
                    self.unread_notify_count
                } else {
                    0
                }
            );
            let stw = self.fonts.measure_text(&st, 12.0, FontKind::Regular);
            self.lock_canvas.draw_text(
                &mut self.fonts,
                &st,
                card.x + (card.w - stw) * 0.5,
                card.y + 158.0,
                12.0,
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
        app_id: &str,
        focused: bool,
        corner_radius: u8,
        pal: &ThemePalette,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        let cw = client_size.0.max(120);
        let ch = client_size.1.max(80);
        let frame_x = client_loc.x - FRAME_BORDER;
        let frame_y = client_loc.y - TITLEBAR_H;
        let frame_w = cw + 2 * FRAME_BORDER;
        let frame_h = ch + TITLEBAR_H + FRAME_BORDER;

        // Windows 11 right-aligned caption buttons: Snap (⊞), Minimize (─), Maximize (□), Close (✕)
        let close_btn = Rect::new((frame_x + frame_w - 40) as f32, frame_y as f32 + 4.0, 34.0, 24.0);
        let max_btn = Rect::new((frame_x + frame_w - 78) as f32, frame_y as f32 + 4.0, 32.0, 24.0);
        let min_btn = Rect::new((frame_x + frame_w - 114) as f32, frame_y as f32 + 4.0, 32.0, 24.0);
        let snap_btn = Rect::new((frame_x + frame_w - 150) as f32, frame_y as f32 + 4.0, 32.0, 24.0);
        let bar_rect = Rect::new(
            frame_x as f32,
            frame_y as f32,
            (frame_w - 154).max(40) as f32,
            TITLEBAR_H as f32,
        );
        let resize_grip = Rect::new(
            (frame_x + frame_w - 20) as f32,
            (frame_y + frame_h - 20) as f32,
            24.0,
            24.0,
        );

        self.titlebar_hits.push(TitlebarHit {
            win_id: win_id.clone(),
            bar_rect,
            snap_btn,
            min_btn,
            max_btn,
            close_btn,
            resize_grip,
        });

        let need_rebuild = match self.frame_buffers.get(win_id) {
            Some((fw, fh, id, ttl, foc, rad, _)) => {
                *fw != frame_w
                    || *fh != frame_h
                    || id != pal.id
                    || ttl != title
                    || *foc != focused
                    || *rad != corner_radius
            }
            None => true,
        };

        if need_rebuild {
            let mut canvas = Canvas::new(frame_w as u32, frame_h as u32);
            canvas.clear([0, 0, 0, 0]);
            let full = Rect::new(0.0, 0.0, frame_w as f32, frame_h as f32);
            let border_col = if focused {
                pal.accent
            } else {
                pal.border_subtle
            };
            let header_col = if focused {
                pal.bg_elevated
            } else {
                pal.bg_surface
            };
            let r_px = corner_radius as f32;

            // Fill titlebar + outer border while leaving client area transparent!
            canvas.fill_rounded_rect(
                Rect::new(0.0, 0.0, frame_w as f32, (TITLEBAR_H + 6) as f32),
                r_px,
                header_col,
            );
            // Clear exact client sub-rectangle so Wayland surface underneath/above isn't occluded
            let client_local = Rect::new(
                FRAME_BORDER as f32,
                TITLEBAR_H as f32,
                cw as f32,
                ch as f32,
            );
            // Zero alpha inside client hole
            {
                let pw_u = frame_w as usize;
                let data = canvas.data_mut();
                let x0 = (FRAME_BORDER as usize).min(pw_u);
                let x1 = ((FRAME_BORDER + cw) as usize).min(pw_u);
                let y0 = (TITLEBAR_H as usize).min(frame_h as usize);
                let y1 = ((TITLEBAR_H + ch) as usize).min(frame_h as usize);
                for yy in y0..y1 {
                    let row = yy * pw_u * 4;
                    data[row + x0 * 4..row + x1 * 4].fill(0);
                }
            }
            let _ = client_local;
            canvas.stroke_rounded_rect(full, r_px, 1.8, border_col);

            // Small app icon in titlebar left
            let ir = Rect::new(10.0, 7.0, 18.0, 18.0);
            if PinnedAppKind::Konsole.matches_window(app_id, title) {
                canvas.draw_icon_konsole(ir, pal.accent, pal.fg_primary);
            } else if PinnedAppKind::Dolphin.matches_window(app_id, title) {
                canvas.draw_icon_dolphin(ir, [252, 200, 66, 255]);
            } else if PinnedAppKind::Kate.matches_window(app_id, title) {
                canvas.draw_icon_kate(ir, pal.accent_glow, pal.fg_primary);
            } else if PinnedAppKind::Settings.matches_window(app_id, title) {
                canvas.draw_icon_settings(ir, pal.accent, header_col);
            } else if PinnedAppKind::Monitor.matches_window(app_id, title) {
                canvas.draw_icon_monitor(ir, pal.success, pal.fg_primary);
            } else {
                canvas.draw_icon_win11_start(ir, pal.accent, pal.accent_glow);
            }

            canvas.draw_text_clipped(
                &mut self.fonts,
                title,
                34.0,
                8.5,
                12.5,
                FontKind::Bold,
                if focused {
                    pal.fg_primary
                } else {
                    pal.fg_muted
                },
                Some((frame_w - 192).max(40) as f32),
            );

            // Snap Layouts Button (⊞)
            let l_snap = Rect::new((frame_w - 150) as f32, 4.0, 32.0, 24.0);
            canvas.fill_rounded_rect(l_snap, 5.0, pal.bg_base);
            canvas.draw_text(
                &mut self.fonts,
                "⊞",
                l_snap.x + 10.0,
                l_snap.y + 4.5,
                12.0,
                FontKind::Bold,
                pal.accent,
            );

            // Minimize Button (─)
            let l_min = Rect::new((frame_w - 114) as f32, 4.0, 32.0, 24.0);
            canvas.fill_rounded_rect(l_min, 5.0, pal.bg_base);
            canvas.draw_line(
                l_min.x + 10.0,
                l_min.y + 13.0,
                l_min.x + 22.0,
                l_min.y + 13.0,
                1.6,
                pal.fg_primary,
            );

            // Maximize Button (□)
            let l_max = Rect::new((frame_w - 78) as f32, 4.0, 32.0, 24.0);
            canvas.fill_rounded_rect(l_max, 5.0, pal.bg_base);
            canvas.stroke_rounded_rect(
                Rect::new(l_max.x + 10.0, l_max.y + 6.5, 11.0, 11.0),
                2.0,
                1.5,
                pal.fg_primary,
            );

            // Close Button (✕ Windows 11 Red Pill)
            let l_cls = Rect::new((frame_w - 40) as f32, 4.0, 34.0, 24.0);
            canvas.fill_rounded_rect(l_cls, 5.0, pal.danger);
            canvas.draw_line(
                l_cls.x + 12.5,
                l_cls.y + 7.5,
                l_cls.x + 21.5,
                l_cls.y + 16.5,
                1.8,
                [255, 255, 255, 255],
            );
            canvas.draw_line(
                l_cls.x + 21.5,
                l_cls.y + 7.5,
                l_cls.x + 12.5,
                l_cls.y + 16.5,
                1.8,
                [255, 255, 255, 255],
            );

            let buf = Self::canvas_to_mem_buffer(&mut self.scratch_bgra, &canvas);
            self.frame_buffers.insert(
                win_id.clone(),
                (
                    frame_w,
                    frame_h,
                    pal.id.to_string(),
                    title.to_string(),
                    focused,
                    corner_radius,
                    buf,
                ),
            );
        }

        let (_, _, _, _, _, _, buf) = self.frame_buffers.get(win_id)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_eval_calc() {
        assert_eq!(eval_calc("1024 * 8"), Some(8192.0));
        assert_eq!(eval_calc("(12 + 8) / 4"), Some(5.0));
        assert_eq!(eval_calc("10 / 0"), None);
    }

    #[test]
    fn test_pinned_app_matching() {
        assert!(PinnedAppKind::Konsole.matches_window("org.kde.konsole", "karsa : fish"));
        assert!(PinnedAppKind::Dolphin.matches_window("org.kde.dolphin", "Home — Dolphin"));
        assert!(PinnedAppKind::Kate.matches_window("org.kde.kate", "main.rs — Kate"));
        assert!(PinnedAppKind::Settings.matches_window("org.karsa.settings", "Pengaturan Sistem"));
    }
}
