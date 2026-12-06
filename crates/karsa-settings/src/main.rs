use karsa_client::{run_karsa_app, AppAction, KarsaApp, KarsaKeysym, KarsaModifiers, MOUSE_LEFT};
use karsa_core::sysctl::{
    self, read_root_disk_usage, AudioState, BluetoothState, NetworkOverview, PowerState,
    WifiNetwork,
};
use karsa_core::{
    cpu_count, cpu_usage_percent, hypervisor_name, kernel_release, os_pretty_name,
    push_notification, read_cpu_sample, read_mem_mib, uptime_formatted, ConfigWatcher, CpuSample,
    KarsaConfig, LayoutMode, PanelPosition, ThemePalette,
};
use karsa_ui::{Canvas, FontKind, FontSystem, Rect};
use std::process::Command;
use std::sync::mpsc;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModuleTab {
    Wifi,
    Hotspot,
    Bluetooth,
    Audio,
    Display,
    Theme,
    PanelWm,
    Power,
    InputTime,
    About,
}

impl ModuleTab {
    fn from_arg(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "wifi" | "network" => Self::Wifi,
            "hotspot" | "ap" => Self::Hotspot,
            "bluetooth" | "bt" => Self::Bluetooth,
            "audio" | "sound" => Self::Audio,
            "display" => Self::Display,
            "theme" | "wallpaper" => Self::Theme,
            "panel" | "wm" => Self::PanelWm,
            "power" => Self::Power,
            "input" | "time" => Self::InputTime,
            "about" | "system" => Self::About,
            _ => Self::Wifi,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextFieldId {
    SidebarSearch,
    WifiPassword,
    HotspotSsid,
    HotspotPassword,
}

#[derive(Clone)]
enum HitAction {
    SelectTab(ModuleTab),
    FocusField(TextFieldId),
    WifiToggle(bool),
    WifiScan,
    WifiSelect(usize),
    WifiConnect,
    WifiDisconnect,
    HotspotBand(&'static str),
    HotspotToggle(bool),
    BtToggle(bool),
    BtDiscoverable(bool),
    BtScan,
    BtPairConnect(usize),
    BtDisconnect(usize),
    BtRemove(usize),
    AudioSetBar(Rect),
    AudioStep(i32),
    AudioMute,
    BrightnessSetBar(Rect),
    NightLightToggle,
    SetTheme(&'static str),
    SetWallpaper(&'static str),
    SetPanelPos(PanelPosition),
    TogglePanelFloating,
    SetPanelHeight(i32),
    ToggleDesktopWidgets,
    SetLayout(LayoutMode),
    SetGap(i32),
    SetRatio(f32),
    SetPowerProfile(&'static str),
    SystemPower(&'static str),
    SetKbLayout(&'static str),
    ToggleNaturalScroll,
    SetTimezone(&'static str),
    RefreshServices,
}

enum AsyncMsg {
    Net(NetworkOverview),
    Wifi(Vec<WifiNetwork>, String),
    Bt(BluetoothState),
    Audio(AudioState),
    Power(PowerState),
    Services(Vec<(&'static str, bool)>),
    Status(String),
}

struct KarsaSettingsApp {
    tab: ModuleTab,
    sidebar_search: String,
    focused_field: Option<TextFieldId>,

    config: KarsaConfig,
    watcher: ConfigWatcher,
    status: String,
    hits: Vec<(HitAction, Rect)>,

    net_ov: NetworkOverview,
    wifi_list: Vec<WifiNetwork>,
    wifi_selected: Option<String>,
    wifi_password: String,
    bt_state: BluetoothState,
    audio_state: AudioState,
    power_state: PowerState,
    services: Vec<(&'static str, bool)>,

    cpu_prev: Option<CpuSample>,
    cpu_pct: f32,
    mem_used: u64,
    mem_total: u64,
    last_stat: Instant,

    tx: mpsc::Sender<AsyncMsg>,
    rx: mpsc::Receiver<AsyncMsg>,
}

impl KarsaSettingsApp {
    fn new(start_tab: ModuleTab) -> Self {
        let (tx, rx) = mpsc::channel();
        let cfg = KarsaConfig::load();
        let cpu_prev = read_cpu_sample();
        let (mem_used, mem_total) = read_mem_mib();
        let app = Self {
            tab: start_tab,
            sidebar_search: String::new(),
            focused_field: None,
            power_state: PowerState {
                battery_pct: None,
                charging: false,
                ac_online: true,
                brightness_pct: cfg.brightness_pct,
                has_hw_backlight: false,
            },
            config: cfg,
            watcher: ConfigWatcher::new(),
            status: "Siap — pengaturan tersinkron langsung ke KarsaDE.".to_string(),
            hits: Vec::new(),
            net_ov: NetworkOverview::default(),
            wifi_list: Vec::new(),
            wifi_selected: None,
            wifi_password: String::new(),
            bt_state: BluetoothState::default(),
            audio_state: AudioState::default(),
            services: vec![
                ("NetworkManager", false),
                ("bluetooth", false),
                ("seatd", false),
                ("open-vm-tools", false),
            ],
            cpu_prev,
            cpu_pct: 0.0,
            mem_used,
            mem_total,
            last_stat: Instant::now(),
            tx,
            rx,
        };
        app.refresh_all_async();
        app
    }

    fn refresh_all_async(&self) {
        let tx = self.tx.clone();
        let b = self.config.brightness_pct;
        std::thread::spawn(move || {
            let _ = tx.send(AsyncMsg::Net(sysctl::get_network_overview()));
            let (nets, msg) = sysctl::scan_wifi_networks(false);
            let _ = tx.send(AsyncMsg::Wifi(nets, msg));
            let _ = tx.send(AsyncMsg::Bt(sysctl::get_bluetooth_state()));
            let _ = tx.send(AsyncMsg::Audio(sysctl::get_audio_state()));
            let _ = tx.send(AsyncMsg::Power(sysctl::get_power_state(b)));
            let svcs = vec![
                ("NetworkManager", sysctl::service_active("NetworkManager")),
                ("bluetooth", sysctl::service_active("bluetooth")),
                ("seatd", sysctl::service_active("seatd")),
                ("open-vm-tools", sysctl::service_active("open-vm-tools")),
            ];
            let _ = tx.send(AsyncMsg::Services(svcs));
        });
    }

    fn save_config(&mut self, msg: &str) {
        match self.config.save() {
            Ok(_) => {
                self.status = msg.to_string();
                push_notification("settings", "Pengaturan Diperbarui", msg);
            }
            Err(e) => self.status = format!("Gagal menyimpan: {e}"),
        }
    }
}

impl KarsaApp for KarsaSettingsApp {
    fn title(&self) -> String {
        "Pengaturan Sistem KarsaDE (Plasma Control Center)".to_string()
    }

    fn app_id(&self) -> String {
        "karsa-settings".to_string()
    }

    fn initial_size(&self) -> (u32, u32) {
        (940, 620)
    }

    fn on_key(
        &mut self,
        keysym: KarsaKeysym,
        utf8: Option<String>,
        _mods: KarsaModifiers,
    ) -> AppAction {
        if let Some(field) = self.focused_field {
            if keysym == KarsaKeysym::Escape {
                self.focused_field = None;
                return AppAction::Redraw;
            }
            if keysym == KarsaKeysym::BackSpace {
                match field {
                    TextFieldId::SidebarSearch => {
                        self.sidebar_search.pop();
                    }
                    TextFieldId::WifiPassword => {
                        self.wifi_password.pop();
                    }
                    TextFieldId::HotspotSsid => {
                        self.config.hotspot_ssid.pop();
                    }
                    TextFieldId::HotspotPassword => {
                        self.config.hotspot_password.pop();
                    }
                }
                return AppAction::Redraw;
            }
            if keysym == KarsaKeysym::Return && field == TextFieldId::WifiPassword {
                if let Some(ssid) = self.wifi_selected.clone() {
                    let pw = self.wifi_password.clone();
                    let tx = self.tx.clone();
                    self.status = format!("Menghubungkan ke '{ssid}'...");
                    std::thread::spawn(move || {
                        let res = sysctl::connect_wifi(&ssid, &pw);
                        match res {
                            Ok(m) => {
                                push_notification("wifi", "Wi-Fi Terhubung", &m);
                                let _ = tx.send(AsyncMsg::Status(m));
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncMsg::Status(e));
                            }
                        }
                        let _ = tx.send(AsyncMsg::Net(sysctl::get_network_overview()));
                        let (nets, msg) = sysctl::scan_wifi_networks(false);
                        let _ = tx.send(AsyncMsg::Wifi(nets, msg));
                    });
                }
                return AppAction::Redraw;
            }
            if let Some(t) = utf8 {
                if !t.is_empty() && t.chars().all(|c| !c.is_control()) {
                    match field {
                        TextFieldId::SidebarSearch => self.sidebar_search.push_str(&t),
                        TextFieldId::WifiPassword => self.wifi_password.push_str(&t),
                        TextFieldId::HotspotSsid => self.config.hotspot_ssid.push_str(&t),
                        TextFieldId::HotspotPassword => self.config.hotspot_password.push_str(&t),
                    }
                    return AppAction::Redraw;
                }
            }
            return AppAction::None;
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
        self.focused_field = None;

        for (act, r) in self.hits.clone() {
            if !r.contains(px, py) {
                continue;
            }
            let tx = self.tx.clone();
            match act {
                HitAction::SelectTab(t) => self.tab = t,
                HitAction::FocusField(f) => self.focused_field = Some(f),
                HitAction::WifiToggle(on) => {
                    self.status = "Mengubah status radio Wi-Fi...".to_string();
                    std::thread::spawn(move || {
                        let msg = sysctl::set_wifi_enabled(on).unwrap_or_else(|e| e);
                        let _ = tx.send(AsyncMsg::Status(msg));
                        let _ = tx.send(AsyncMsg::Net(sysctl::get_network_overview()));
                    });
                }
                HitAction::WifiScan => {
                    self.status = "Memindai jaringan Wi-Fi...".to_string();
                    std::thread::spawn(move || {
                        let (nets, msg) = sysctl::scan_wifi_networks(true);
                        let _ = tx.send(AsyncMsg::Wifi(nets, msg));
                        let _ = tx.send(AsyncMsg::Net(sysctl::get_network_overview()));
                    });
                }
                HitAction::WifiSelect(idx) => {
                    if let Some(n) = self.wifi_list.get(idx) {
                        self.wifi_selected = Some(n.ssid.clone());
                        self.wifi_password.clear();
                        self.focused_field = Some(TextFieldId::WifiPassword);
                    }
                }
                HitAction::WifiConnect => {
                    if let Some(ssid) = self.wifi_selected.clone() {
                        let pw = self.wifi_password.clone();
                        self.status = format!("Menghubungkan ke '{ssid}'...");
                        std::thread::spawn(move || {
                            match sysctl::connect_wifi(&ssid, &pw) {
                                Ok(m) => {
                                    push_notification("wifi", "Wi-Fi", &m);
                                    let _ = tx.send(AsyncMsg::Status(m));
                                }
                                Err(e) => {
                                    let _ = tx.send(AsyncMsg::Status(e));
                                }
                            }
                            let _ = tx.send(AsyncMsg::Net(sysctl::get_network_overview()));
                            let (nets, msg) = sysctl::scan_wifi_networks(false);
                            let _ = tx.send(AsyncMsg::Wifi(nets, msg));
                        });
                    }
                }
                HitAction::WifiDisconnect => {
                    std::thread::spawn(move || {
                        let msg = sysctl::disconnect_wifi().unwrap_or_else(|e| e);
                        let _ = tx.send(AsyncMsg::Status(msg));
                        let _ = tx.send(AsyncMsg::Net(sysctl::get_network_overview()));
                    });
                }
                HitAction::HotspotBand(b) => {
                    self.config.hotspot_band = b.to_string();
                    self.save_config(&format!("Band Hotspot diatur ke {b}"));
                }
                HitAction::HotspotToggle(on) => {
                    let _ = self.config.save();
                    let ssid = self.config.hotspot_ssid.clone();
                    let pw = self.config.hotspot_password.clone();
                    let band = self.config.hotspot_band.clone();
                    self.status = if on {
                        "Mengaktifkan Hotspot Wi-Fi..."
                    } else {
                        "Mematikan Hotspot..."
                    }
                    .to_string();
                    std::thread::spawn(move || {
                        let res = if on {
                            sysctl::start_hotspot(&ssid, &pw, &band)
                        } else {
                            sysctl::stop_hotspot()
                        };
                        match res {
                            Ok(m) => {
                                push_notification("hotspot", "Hotspot Wi-Fi", &m);
                                let _ = tx.send(AsyncMsg::Status(m));
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncMsg::Status(e));
                            }
                        }
                        let _ = tx.send(AsyncMsg::Net(sysctl::get_network_overview()));
                    });
                }
                HitAction::BtToggle(on) => {
                    std::thread::spawn(move || {
                        let msg = sysctl::set_bluetooth_power(on).unwrap_or_else(|e| e);
                        push_notification("bluetooth", "Bluetooth", &msg);
                        let _ = tx.send(AsyncMsg::Status(msg));
                        let _ = tx.send(AsyncMsg::Bt(sysctl::get_bluetooth_state()));
                    });
                }
                HitAction::BtDiscoverable(on) => {
                    std::thread::spawn(move || {
                        let msg = sysctl::set_bluetooth_discoverable(on).unwrap_or_else(|e| e);
                        let _ = tx.send(AsyncMsg::Status(msg));
                        let _ = tx.send(AsyncMsg::Bt(sysctl::get_bluetooth_state()));
                    });
                }
                HitAction::BtScan => {
                    self.status = "Memindai perangkat Bluetooth (4 detik)...".to_string();
                    std::thread::spawn(move || {
                        let msg = sysctl::scan_bluetooth_brief().unwrap_or_else(|e| e);
                        let _ = tx.send(AsyncMsg::Status(msg));
                        let _ = tx.send(AsyncMsg::Bt(sysctl::get_bluetooth_state()));
                    });
                }
                HitAction::BtPairConnect(idx) => {
                    if let Some(dev) = self.bt_state.devices.get(idx).cloned() {
                        std::thread::spawn(move || {
                            let _ = sysctl::bt_action("pair", &dev.mac);
                            let _ = sysctl::bt_action("trust", &dev.mac);
                            let msg = sysctl::bt_action("connect", &dev.mac).unwrap_or_else(|e| e);
                            push_notification("bluetooth", "Bluetooth", &msg);
                            let _ = tx.send(AsyncMsg::Status(msg));
                            let _ = tx.send(AsyncMsg::Bt(sysctl::get_bluetooth_state()));
                        });
                    }
                }
                HitAction::BtDisconnect(idx) => {
                    if let Some(dev) = self.bt_state.devices.get(idx).cloned() {
                        std::thread::spawn(move || {
                            let msg = sysctl::bt_action("disconnect", &dev.mac).unwrap_or_else(|e| e);
                            let _ = tx.send(AsyncMsg::Status(msg));
                            let _ = tx.send(AsyncMsg::Bt(sysctl::get_bluetooth_state()));
                        });
                    }
                }
                HitAction::BtRemove(idx) => {
                    if let Some(dev) = self.bt_state.devices.get(idx).cloned() {
                        std::thread::spawn(move || {
                            let msg = sysctl::bt_action("remove", &dev.mac).unwrap_or_else(|e| e);
                            let _ = tx.send(AsyncMsg::Status(msg));
                            let _ = tx.send(AsyncMsg::Bt(sysctl::get_bluetooth_state()));
                        });
                    }
                }
                HitAction::AudioSetBar(bar) => {
                    let pct = (((px - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0) * 100.0).round() as u8;
                    self.audio_state.volume_pct = pct;
                    std::thread::spawn(move || {
                        let _ = tx.send(AsyncMsg::Audio(sysctl::set_audio_volume(pct)));
                    });
                }
                HitAction::AudioStep(delta) => {
                    let target = (self.audio_state.volume_pct as i32 + delta).clamp(0, 100) as u8;
                    self.audio_state.volume_pct = target;
                    std::thread::spawn(move || {
                        let _ = tx.send(AsyncMsg::Audio(sysctl::set_audio_volume(target)));
                    });
                }
                HitAction::AudioMute => {
                    std::thread::spawn(move || {
                        let _ = tx.send(AsyncMsg::Audio(sysctl::toggle_audio_mute()));
                    });
                }
                HitAction::BrightnessSetBar(bar) => {
                    let ratio = ((px - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
                    self.config.brightness_pct = (25.0 + ratio * 75.0).round() as u8;
                    sysctl::set_hw_brightness(self.config.brightness_pct);
                    self.save_config(&format!("Kecerahan layar: {}%", self.config.brightness_pct));
                }
                HitAction::NightLightToggle => {
                    self.config.night_light = !self.config.night_light;
                    let on = self.config.night_light;
                    self.save_config(if on { "Night Light diaktifkan" } else { "Night Light dimatikan" });
                }
                HitAction::SetTheme(id) => {
                    self.config.theme_preset = id.to_string();
                    self.save_config(&format!("Tema Plasma '{id}' diterapkan"));
                }
                HitAction::SetWallpaper(st) => {
                    self.config.wallpaper_style = st.to_string();
                    self.save_config(&format!("Gaya wallpaper '{st}' diterapkan"));
                }
                HitAction::SetPanelPos(pos) => {
                    self.config.panel_position = pos;
                    self.save_config("Posisi panel diperbarui");
                }
                HitAction::TogglePanelFloating => {
                    self.config.panel_floating = !self.config.panel_floating;
                    self.save_config("Gaya panel floating/docked diperbarui");
                }
                HitAction::SetPanelHeight(h) => {
                    self.config.panel_height = h;
                    self.save_config(&format!("Tinggi panel: {h}px"));
                }
                HitAction::ToggleDesktopWidgets => {
                    self.config.show_desktop_widgets = !self.config.show_desktop_widgets;
                    self.save_config("Widget desktop diperbarui");
                }
                HitAction::SetLayout(m) => {
                    self.config.default_layout = m;
                    self.save_config("Mode default workspace diperbarui");
                }
                HitAction::SetGap(g) => {
                    self.config.window_gap = g;
                    self.save_config(&format!("Jarak antar jendela: {g}px"));
                }
                HitAction::SetRatio(ratio) => {
                    self.config.master_ratio = ratio;
                    self.save_config(&format!("Rasio Master: {:.0}%", ratio * 100.0));
                }
                HitAction::SetPowerProfile(prof) => {
                    self.config.power_profile = prof.to_string();
                    self.save_config(&format!("Profil daya: {prof}"));
                }
                HitAction::SystemPower(act) => {
                    let _ = Command::new("systemctl").arg(act).spawn();
                }
                HitAction::SetKbLayout(kb) => {
                    self.config.kb_layout = kb.to_string();
                    self.save_config(&format!("Layout keyboard: {kb}"));
                }
                HitAction::ToggleNaturalScroll => {
                    self.config.natural_scroll = !self.config.natural_scroll;
                    self.save_config("Preferensi natural scroll diperbarui");
                }
                HitAction::SetTimezone(tz) => {
                    std::thread::spawn(move || {
                        let msg = sysctl::set_timezone(tz).unwrap_or_else(|e| e);
                        let _ = tx.send(AsyncMsg::Status(msg));
                    });
                }
                HitAction::RefreshServices => self.refresh_all_async(),
            }
            return AppAction::Redraw;
        }
        AppAction::Redraw
    }

    fn on_scroll(&mut self, _dx: f64, _dy: f64) -> bool {
        false
    }

    fn on_tick(&mut self) -> bool {
        let mut changed = false;
        while let Ok(msg) = self.rx.try_recv() {
            changed = true;
            match msg {
                AsyncMsg::Net(ov) => self.net_ov = ov,
                AsyncMsg::Wifi(nets, msg) => {
                    self.wifi_list = nets;
                    self.status = msg;
                }
                AsyncMsg::Bt(bt) => self.bt_state = bt,
                AsyncMsg::Audio(aud) => self.audio_state = aud,
                AsyncMsg::Power(pwr) => self.power_state = pwr,
                AsyncMsg::Services(s) => self.services = s,
                AsyncMsg::Status(s) => self.status = s,
            }
        }
        if let Some(new_cfg) = self.watcher.poll() {
            self.config = new_cfg;
            changed = true;
        }
        if self.tab == ModuleTab::About && self.last_stat.elapsed().as_secs() >= 2 {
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

        // Left sidebar (230px)
        let rail_w = 232.0;
        canvas.fill_rect(Rect::new(0.0, 0.0, rail_w, h), pal.bg_surface);
        canvas.draw_line(rail_w, 0.0, rail_w, h, 1.0, pal.border_subtle);

        canvas.draw_icon_settings(Rect::new(14.0, 14.0, 26.0, 26.0), pal.accent, pal.bg_surface);
        canvas.draw_text(fonts, "System Settings", 48.0, 15.0, 15.0, FontKind::Bold, pal.fg_primary);
        canvas.draw_text(fonts, "KarsaDE Plasma 2.0", 48.0, 35.0, 11.0, FontKind::Regular, pal.fg_muted);

        let search_r = Rect::new(12.0, 58.0, rail_w - 24.0, 30.0);
        canvas.fill_rounded_rect(search_r, 7.0, pal.bg_base);
        canvas.stroke_rounded_rect(
            search_r,
            7.0,
            1.1,
            if self.focused_field == Some(TextFieldId::SidebarSearch) { pal.accent } else { pal.border_subtle },
        );
        let stxt = if self.sidebar_search.is_empty() {
            "Cari modul..."
        } else {
            &self.sidebar_search
        };
        canvas.draw_text_clipped(
            fonts,
            stxt,
            search_r.x + 10.0,
            search_r.y + 8.0,
            12.0,
            FontKind::Regular,
            if self.sidebar_search.is_empty() { pal.fg_muted } else { pal.fg_primary },
            Some(search_r.w - 18.0),
        );
        self.hits.push((HitAction::FocusField(TextFieldId::SidebarSearch), search_r));

        let modules = [
            (ModuleTab::Wifi, "📶 Wi-Fi & Jaringan"),
            (ModuleTab::Hotspot, "📡 Hotspot Wi-Fi"),
            (ModuleTab::Bluetooth, "ᛒ  Bluetooth"),
            (ModuleTab::Audio, "🔊 Audio & Suara"),
            (ModuleTab::Display, "☀ Layar & Kecerahan"),
            (ModuleTab::Theme, "🎨 Tema & Wallpaper"),
            (ModuleTab::PanelWm, "⊞ Panel, Widget & WM"),
            (ModuleTab::Power, "⚡ Daya & Keamanan"),
            (ModuleTab::InputTime, "⌨ Input, Waktu & Bahasa"),
            (ModuleTab::About, "ℹ Tentang & Layanan"),
        ];
        let sq = self.sidebar_search.to_lowercase();
        let mut ty = 98.0;
        for (m, lbl) in modules {
            if !sq.is_empty() && !lbl.to_lowercase().contains(&sq) {
                continue;
            }
            let r = Rect::new(12.0, ty, rail_w - 24.0, 34.0);
            let act = self.tab == m;
            canvas.fill_rounded_rect(r, 7.0, if act { pal.accent } else { pal.bg_elevated });
            canvas.draw_text_clipped(
                fonts,
                lbl,
                r.x + 10.0,
                r.y + 9.0,
                12.0,
                FontKind::Bold,
                if act { pal.contrast_on_accent() } else { pal.fg_primary },
                Some(r.w - 16.0),
            );
            self.hits.push((HitAction::SelectTab(m), r));
            ty += 40.0;
        }

        // Main Content Area
        let cx = rail_w + 26.0;
        let cw = (w - cx - 26.0).max(280.0);

        match self.tab {
            ModuleTab::Wifi => {
                canvas.draw_text(fonts, "Wi-Fi & Koneksi Jaringan", cx, 22.0, 20.0, FontKind::Bold, pal.fg_primary);
                let active_desc = if self.net_ov.active_conn.is_empty() {
                    "Belum ada koneksi aktif".to_string()
                } else {
                    format!("Aktif: {} ({}) • IPv4: {}", self.net_ov.active_conn, self.net_ov.active_type, self.net_ov.ipv4)
                };
                canvas.draw_text_clipped(fonts, &active_desc, cx, 50.0, 12.5, FontKind::Mono, pal.accent_glow, Some(cw));

                let b_on = Rect::new(cx, 78.0, 140.0, 34.0);
                let b_scan = Rect::new(cx + 150.0, 78.0, 130.0, 34.0);
                let b_disc = Rect::new(cx + 290.0, 78.0, 140.0, 34.0);

                canvas.fill_rounded_rect(b_on, 8.0, if self.net_ov.wifi_enabled { pal.accent } else { pal.bg_elevated });
                canvas.draw_text(fonts, if self.net_ov.wifi_enabled { "Wi-Fi: AKTIF" } else { "Wi-Fi: MATI" }, b_on.x + 18.0, b_on.y + 10.0, 12.5, FontKind::Bold, if self.net_ov.wifi_enabled { pal.contrast_on_accent() } else { pal.fg_primary });
                self.hits.push((HitAction::WifiToggle(!self.net_ov.wifi_enabled), b_on));

                canvas.fill_rounded_rect(b_scan, 8.0, pal.bg_elevated);
                canvas.draw_text(fonts, "↻ Pindai SSID", b_scan.x + 16.0, b_scan.y + 10.0, 12.5, FontKind::Bold, pal.fg_primary);
                self.hits.push((HitAction::WifiScan, b_scan));

                canvas.fill_rounded_rect(b_disc, 8.0, pal.bg_elevated);
                canvas.draw_text(fonts, "Putus Wi-Fi", b_disc.x + 24.0, b_disc.y + 10.0, 12.5, FontKind::Bold, pal.danger);
                self.hits.push((HitAction::WifiDisconnect, b_disc));

                if self.wifi_list.is_empty() {
                    let note = if !self.net_ov.note.is_empty() {
                        &self.net_ov.note
                    } else {
                        "Tidak ada jaringan Wi-Fi terdeteksi. Jika memakai VMware tanpa USB Wi-Fi, jaringan berjalan lewat Ethernet virtual."
                    };
                    let box_r = Rect::new(cx, 132.0, cw, 74.0);
                    canvas.fill_rounded_rect(box_r, 10.0, pal.bg_surface);
                    canvas.stroke_rounded_rect(box_r, 10.0, 1.0, pal.border_subtle);
                    canvas.draw_text_clipped(fonts, note, box_r.x + 14.0, box_r.y + 24.0, 12.0, FontKind::Regular, pal.fg_muted, Some(cw - 28.0));
                } else {
                    let mut ry = 128.0;
                    for (idx, net) in self.wifi_list.iter().take(7).enumerate() {
                        let rr = Rect::new(cx, ry, cw, 38.0);
                        let sel = self.wifi_selected.as_deref() == Some(net.ssid.as_str());
                        canvas.fill_rounded_rect(rr, 8.0, if sel { pal.bg_elevated } else { pal.bg_surface });
                        if sel {
                            canvas.stroke_rounded_rect(rr, 8.0, 1.2, pal.accent);
                        }
                        canvas.draw_text_clipped(fonts, &format!("{} {}", if net.in_use { "●" } else { "○" }, net.ssid), rr.x + 12.0, rr.y + 10.0, 13.0, FontKind::Bold, if net.in_use { pal.success } else { pal.fg_primary }, Some(cw - 170.0));
                        canvas.draw_text(fonts, &format!("{}% • {}", net.signal, net.security), rr.x + cw - 150.0, rr.y + 11.0, 11.5, FontKind::Mono, pal.fg_muted);
                        self.hits.push((HitAction::WifiSelect(idx), rr));
                        ry += 44.0;
                    }
                }

                if let Some(ref ssid) = self.wifi_selected {
                    let py_box = h - 92.0;
                    canvas.draw_text(fonts, &format!("Kata sandi untuk '{ssid}':"), cx, py_box - 22.0, 12.0, FontKind::Bold, pal.fg_primary);
                    let pw_r = Rect::new(cx, py_box, cw - 130.0, 34.0);
                    canvas.fill_rounded_rect(pw_r, 8.0, pal.bg_surface);
                    canvas.stroke_rounded_rect(pw_r, 8.0, 1.4, pal.accent);
                    let masked: String = "•".repeat(self.wifi_password.chars().count());
                    canvas.draw_text_clipped(fonts, if masked.is_empty() { "Ketik sandi Wi-Fi..." } else { &masked }, pw_r.x + 12.0, pw_r.y + 9.0, 12.5, FontKind::Mono, pal.fg_primary, Some(pw_r.w - 24.0));
                    self.hits.push((HitAction::FocusField(TextFieldId::WifiPassword), pw_r));

                    let btn_c = Rect::new(cx + cw - 118.0, py_box, 118.0, 34.0);
                    canvas.fill_rounded_rect(btn_c, 8.0, pal.accent);
                    canvas.draw_text(fonts, "Hubungkan", btn_c.x + 20.0, btn_c.y + 10.0, 12.5, FontKind::Bold, pal.contrast_on_accent());
                    self.hits.push((HitAction::WifiConnect, btn_c));
                }
            }

            ModuleTab::Hotspot => {
                canvas.draw_text(fonts, "Hotspot Wi-Fi Pribadi (Access Point)", cx, 22.0, 20.0, FontKind::Bold, pal.fg_primary);
                canvas.draw_text(fonts, "Bagikan koneksi internet dari KarsaOS ke HP / perangkat lain via Wi-Fi.", cx, 50.0, 12.5, FontKind::Regular, pal.fg_muted);

                canvas.draw_text(fonts, "Nama Hotspot (SSID):", cx, 92.0, 13.0, FontKind::Bold, pal.fg_primary);
                let ssid_r = Rect::new(cx, 116.0, 340.0, 36.0);
                canvas.fill_rounded_rect(ssid_r, 8.0, pal.bg_surface);
                canvas.stroke_rounded_rect(ssid_r, 8.0, if self.focused_field == Some(TextFieldId::HotspotSsid) { 1.6 } else { 1.0 }, pal.accent);
                canvas.draw_text_clipped(fonts, &self.config.hotspot_ssid, ssid_r.x + 12.0, ssid_r.y + 10.0, 13.0, FontKind::Mono, pal.fg_primary, Some(ssid_r.w - 24.0));
                self.hits.push((HitAction::FocusField(TextFieldId::HotspotSsid), ssid_r));

                canvas.draw_text(fonts, "Kata Sandi (min. 8 karakter):", cx, 170.0, 13.0, FontKind::Bold, pal.fg_primary);
                let pw_r = Rect::new(cx, 194.0, 340.0, 36.0);
                canvas.fill_rounded_rect(pw_r, 8.0, pal.bg_surface);
                canvas.stroke_rounded_rect(pw_r, 8.0, if self.focused_field == Some(TextFieldId::HotspotPassword) { 1.6 } else { 1.0 }, pal.accent);
                canvas.draw_text_clipped(fonts, &self.config.hotspot_password, pw_r.x + 12.0, pw_r.y + 10.0, 13.0, FontKind::Mono, pal.fg_primary, Some(pw_r.w - 24.0));
                self.hits.push((HitAction::FocusField(TextFieldId::HotspotPassword), pw_r));

                canvas.draw_text(fonts, "Frekuensi Band:", cx, 250.0, 13.0, FontKind::Bold, pal.fg_primary);
                for (i, (code, lbl)) in [("bg", "2.4 GHz (bg — Kompatibel)"), ("a", "5 GHz (a — Cepat)")].iter().enumerate() {
                    let br = Rect::new(cx + (i as f32) * 212.0, 274.0, 200.0, 34.0);
                    let act = self.config.hotspot_band == *code;
                    canvas.fill_rounded_rect(br, 8.0, if act { pal.accent } else { pal.bg_elevated });
                    canvas.draw_text(fonts, lbl, br.x + 14.0, br.y + 10.0, 12.0, FontKind::Bold, if act { pal.contrast_on_accent() } else { pal.fg_primary });
                    self.hits.push((HitAction::HotspotBand(code), br));
                }

                let btn_h = Rect::new(cx, 334.0, 240.0, 42.0);
                let active = self.net_ov.hotspot_active;
                canvas.fill_rounded_rect(btn_h, 9.0, if active { pal.danger } else { pal.success });
                canvas.draw_text(fonts, if active { "■ Matikan Hotspot" } else { "▶ Aktifkan Hotspot Sekarang" }, btn_h.x + 18.0, btn_h.y + 13.0, 13.5, FontKind::Bold, if active { [255, 255, 255, 255] } else { [10, 14, 20, 255] });
                self.hits.push((HitAction::HotspotToggle(!active), btn_h));

                let info = if active {
                    format!("Hotspot AKTIF dengan SSID '{}'.", self.net_ov.hotspot_ssid)
                } else if !self.net_ov.wifi_hw_present {
                    "Catatan: Hotspot membutuhkan adapter Wi-Fi fisik (mode AP). Pada VMware, sambungkan USB Wi-Fi passthrough untuk menyiarkan Hotspot.".to_string()
                } else {
                    "Adapter Wi-Fi siap untuk menyiarkan Hotspot.".to_string()
                };
                canvas.draw_text_clipped(fonts, &info, cx, 396.0, 12.0, FontKind::Regular, pal.fg_muted, Some(cw));
            }

            ModuleTab::Bluetooth => {
                canvas.draw_text(fonts, "Perangkat Bluetooth (BlueZ)", cx, 22.0, 20.0, FontKind::Bold, pal.fg_primary);
                let b_pwr = Rect::new(cx, 64.0, 145.0, 34.0);
                let b_disc = Rect::new(cx + 155.0, 64.0, 155.0, 34.0);
                let b_scan = Rect::new(cx + 320.0, 64.0, 130.0, 34.0);

                canvas.fill_rounded_rect(b_pwr, 8.0, if self.bt_state.powered { pal.accent } else { pal.bg_elevated });
                canvas.draw_text(fonts, if self.bt_state.powered { "Bluetooth: ON" } else { "Bluetooth: OFF" }, b_pwr.x + 16.0, b_pwr.y + 10.0, 12.5, FontKind::Bold, if self.bt_state.powered { pal.contrast_on_accent() } else { pal.fg_primary });
                self.hits.push((HitAction::BtToggle(!self.bt_state.powered), b_pwr));

                canvas.fill_rounded_rect(b_disc, 8.0, if self.bt_state.discoverable { pal.success } else { pal.bg_elevated });
                canvas.draw_text(fonts, "Mode Terlihat", b_disc.x + 26.0, b_disc.y + 10.0, 12.5, FontKind::Bold, if self.bt_state.discoverable { [10, 14, 20, 255] } else { pal.fg_primary });
                self.hits.push((HitAction::BtDiscoverable(!self.bt_state.discoverable), b_disc));

                canvas.fill_rounded_rect(b_scan, 8.0, pal.bg_elevated);
                canvas.draw_text(fonts, "↻ Pindai (4d)", b_scan.x + 14.0, b_scan.y + 10.0, 12.5, FontKind::Bold, pal.fg_primary);
                self.hits.push((HitAction::BtScan, b_scan));

                if !self.bt_state.available || self.bt_state.devices.is_empty() {
                    let msg = if !self.bt_state.note.is_empty() {
                        &self.bt_state.note
                    } else {
                        "Belum ada perangkat Bluetooth di sekitar."
                    };
                    let box_r = Rect::new(cx, 118.0, cw, 68.0);
                    canvas.fill_rounded_rect(box_r, 10.0, pal.bg_surface);
                    canvas.draw_text_clipped(fonts, msg, box_r.x + 14.0, box_r.y + 24.0, 12.5, FontKind::Regular, pal.fg_muted, Some(cw - 28.0));
                } else {
                    let mut dy = 116.0;
                    for (idx, dev) in self.bt_state.devices.iter().take(7).enumerate() {
                        let rr = Rect::new(cx, dy, cw, 44.0);
                        canvas.fill_rounded_rect(rr, 8.0, pal.bg_surface);
                        canvas.draw_text_clipped(fonts, &dev.name, rr.x + 12.0, rr.y + 6.0, 13.0, FontKind::Bold, pal.fg_primary, Some(cw - 220.0));
                        canvas.draw_text(fonts, &format!("{} • {}", dev.mac, if dev.connected { "Terhubung" } else if dev.paired { "Paired" } else { "Baru" }), rr.x + 12.0, rr.y + 24.0, 11.0, FontKind::Mono, if dev.connected { pal.success } else { pal.fg_muted });

                        let act_r = Rect::new(rr.x + cw - 178.0, rr.y + 8.0, 92.0, 28.0);
                        canvas.fill_rounded_rect(act_r, 6.0, if dev.connected { pal.danger } else { pal.accent });
                        canvas.draw_text(fonts, if dev.connected { "Putus" } else { "Hubung" }, act_r.x + 18.0, act_r.y + 7.0, 11.5, FontKind::Bold, if dev.connected { [255, 255, 255, 255] } else { pal.contrast_on_accent() });
                        self.hits.push((if dev.connected { HitAction::BtDisconnect(idx) } else { HitAction::BtPairConnect(idx) }, act_r));

                        let rem_r = Rect::new(rr.x + cw - 78.0, rr.y + 8.0, 68.0, 28.0);
                        canvas.fill_rounded_rect(rem_r, 6.0, pal.bg_elevated);
                        canvas.draw_text(fonts, "Hapus", rem_r.x + 14.0, rem_r.y + 7.0, 11.5, FontKind::Bold, pal.fg_muted);
                        self.hits.push((HitAction::BtRemove(idx), rem_r));
                        dy += 50.0;
                    }
                }
            }

            ModuleTab::Audio => {
                canvas.draw_text(fonts, "Audio & Perangkat Suara", cx, 22.0, 20.0, FontKind::Bold, pal.fg_primary);
                canvas.draw_text(fonts, &format!("Backend: {}  •  Sink: {}", self.audio_state.backend, self.audio_state.sink_name), cx, 50.0, 12.5, FontKind::Regular, pal.fg_muted);

                canvas.draw_text(fonts, &format!("Volume Output Utama: {}%", self.audio_state.volume_pct), cx, 96.0, 15.0, FontKind::Bold, pal.fg_primary);
                let bar = Rect::new(cx, 126.0, (cw - 40.0).min(480.0), 26.0);
                canvas.fill_rounded_rect(bar, 13.0, pal.bg_surface);
                let fw = (bar.w * (self.audio_state.volume_pct as f32 / 100.0)).max(12.0);
                canvas.fill_rounded_rect(Rect::new(bar.x, bar.y, fw, bar.h), 13.0, if self.audio_state.muted { pal.fg_muted } else { pal.accent });
                self.hits.push((HitAction::AudioSetBar(bar), bar));

                let b_down = Rect::new(cx, 170.0, 96.0, 36.0);
                let b_up = Rect::new(cx + 106.0, 170.0, 96.0, 36.0);
                let b_mute = Rect::new(cx + 212.0, 170.0, 180.0, 36.0);
                for (r, lbl, act, bg) in [
                    (b_down, "🔉 -10%", HitAction::AudioStep(-10), pal.bg_elevated),
                    (b_up, "🔊 +10%", HitAction::AudioStep(10), pal.bg_elevated),
                    (b_mute, if self.audio_state.muted { "🔇 Unmute" } else { "🔊 Mute" }, HitAction::AudioMute, if self.audio_state.muted { pal.danger } else { pal.bg_elevated }),
                ] {
                    canvas.fill_rounded_rect(r, 8.0, bg);
                    canvas.draw_text(fonts, lbl, r.x + 18.0, r.y + 10.0, 12.5, FontKind::Bold, pal.fg_primary);
                    self.hits.push((act, r));
                }
            }

            ModuleTab::Display => {
                canvas.draw_text(fonts, "Layar, Kecerahan & Night Light", cx, 22.0, 20.0, FontKind::Bold, pal.fg_primary);
                canvas.draw_text(fonts, &format!("Kecerahan Layar: {}% (Hardware Backlight + Software Dim)", self.config.brightness_pct), cx, 78.0, 13.5, FontKind::Bold, pal.fg_primary);
                let bar = Rect::new(cx, 108.0, (cw - 40.0).min(480.0), 26.0);
                canvas.fill_rounded_rect(bar, 13.0, pal.bg_surface);
                let fw = (bar.w * ((self.config.brightness_pct.saturating_sub(25)) as f32 / 75.0)).max(14.0);
                canvas.fill_rounded_rect(Rect::new(bar.x, bar.y, fw, bar.h), 13.0, pal.warning);
                self.hits.push((HitAction::BrightnessSetBar(bar), bar));

                let nl = Rect::new(cx, 156.0, 310.0, 40.0);
                canvas.fill_rounded_rect(nl, 8.0, if self.config.night_light { pal.warning } else { pal.bg_elevated });
                canvas.draw_text(fonts, if self.config.night_light { "🌙 Night Light Hangat: AKTIF" } else { "🌙 Aktifkan Night Light (Filter Biru)" }, nl.x + 16.0, nl.y + 12.0, 13.0, FontKind::Bold, if self.config.night_light { [10, 14, 20, 255] } else { pal.fg_primary });
                self.hits.push((HitAction::NightLightToggle, nl));
            }

            ModuleTab::Theme => {
                canvas.draw_text(fonts, "Tema Plasma & Gaya Wallpaper", cx, 22.0, 20.0, FontKind::Bold, pal.fg_primary);
                let card_w = ((cw - 16.0) * 0.5).max(160.0);
                let card_h = 84.0;
                for (i, &id) in ThemePalette::ALL_IDS.iter().enumerate() {
                    let tp = ThemePalette::from_preset(id);
                    let col = (i % 2) as f32;
                    let row = (i / 2) as f32;
                    let r = Rect::new(cx + col * (card_w + 16.0), 64.0 + row * (card_h + 12.0), card_w, card_h);
                    let act = self.config.theme_preset == id;
                    canvas.fill_rounded_rect(r, 10.0, tp.bg_surface);
                    canvas.stroke_rounded_rect(r, 10.0, if act { 2.2 } else { 1.1 }, if act { tp.accent } else { tp.border_subtle });
                    canvas.fill_circle(r.x + 24.0, r.y + 28.0, 11.0, tp.accent);
                    canvas.fill_circle(r.x + 42.0, r.y + 28.0, 8.0, tp.accent_glow);
                    canvas.draw_text(fonts, tp.label, r.x + 62.0, r.y + 20.0, 13.5, FontKind::Bold, tp.fg_primary);
                    canvas.draw_text(fonts, if act { "● Aktif" } else { "Klik untuk terapkan" }, r.x + 16.0, r.y + 54.0, 11.5, FontKind::Regular, if act { tp.accent_glow } else { tp.fg_muted });
                    self.hits.push((HitAction::SetTheme(id), r));
                }

                canvas.draw_text(fonts, "Gaya Wallpaper Prosedural:", cx, 362.0, 14.0, FontKind::Bold, pal.fg_primary);
                for (i, &(st_id, st_lbl)) in ThemePalette::WALLPAPER_STYLES.iter().enumerate() {
                    let r = Rect::new(cx + (i as f32) * 158.0, 390.0, 148.0, 36.0);
                    let act = self.config.wallpaper_style == st_id;
                    canvas.fill_rounded_rect(r, 8.0, if act { pal.accent } else { pal.bg_elevated });
                    canvas.draw_text(fonts, st_lbl, r.x + 12.0, r.y + 10.0, 11.5, FontKind::Bold, if act { pal.contrast_on_accent() } else { pal.fg_primary });
                    self.hits.push((HitAction::SetWallpaper(st_id), r));
                }
            }

            ModuleTab::PanelWm => {
                canvas.draw_text(fonts, "Panel Plasma, Widget & Window Manager", cx, 22.0, 20.0, FontKind::Bold, pal.fg_primary);
                canvas.draw_text(fonts, "Posisi & Gaya Panel:", cx, 64.0, 13.5, FontKind::Bold, pal.fg_primary);
                for (i, (pos, lbl)) in [(PanelPosition::Bottom, "Panel di Bawah (Plasma)"), (PanelPosition::Top, "Panel di Atas")].iter().enumerate() {
                    let r = Rect::new(cx + (i as f32) * 204.0, 90.0, 192.0, 34.0);
                    let act = self.config.panel_position == *pos;
                    canvas.fill_rounded_rect(r, 8.0, if act { pal.accent } else { pal.bg_elevated });
                    canvas.draw_text(fonts, lbl, r.x + 14.0, r.y + 9.0, 12.0, FontKind::Bold, if act { pal.contrast_on_accent() } else { pal.fg_primary });
                    self.hits.push((HitAction::SetPanelPos(*pos), r));
                }
                let fl_r = Rect::new(cx + 412.0, 90.0, 190.0, 34.0);
                canvas.fill_rounded_rect(fl_r, 8.0, if self.config.panel_floating { pal.accent } else { pal.bg_elevated });
                canvas.draw_text(fonts, if self.config.panel_floating { "Gaya: Floating Pill" } else { "Gaya: Docked Penuh" }, fl_r.x + 16.0, fl_r.y + 9.0, 12.0, FontKind::Bold, if self.config.panel_floating { pal.contrast_on_accent() } else { pal.fg_primary });
                self.hits.push((HitAction::TogglePanelFloating, fl_r));

                canvas.draw_text(fonts, "Tinggi Panel & Widget Desktop:", cx, 142.0, 13.5, FontKind::Bold, pal.fg_primary);
                for (i, h_val) in [40, 48, 56].iter().enumerate() {
                    let r = Rect::new(cx + (i as f32) * 86.0, 168.0, 76.0, 34.0);
                    let act = self.config.panel_height == *h_val;
                    canvas.fill_rounded_rect(r, 8.0, if act { pal.accent } else { pal.bg_elevated });
                    canvas.draw_text(fonts, &format!("{h_val}px"), r.x + 18.0, r.y + 9.0, 12.0, FontKind::Bold, if act { pal.contrast_on_accent() } else { pal.fg_primary });
                    self.hits.push((HitAction::SetPanelHeight(*h_val), r));
                }
                let w_r = Rect::new(cx + 270.0, 168.0, 230.0, 34.0);
                canvas.fill_rounded_rect(w_r, 8.0, if self.config.show_desktop_widgets { pal.accent } else { pal.bg_elevated });
                canvas.draw_text(fonts, if self.config.show_desktop_widgets { "Plasmoid Jam/CPU: AKTIF" } else { "Plasmoid Jam/CPU: MATI" }, w_r.x + 14.0, w_r.y + 9.0, 12.0, FontKind::Bold, if self.config.show_desktop_widgets { pal.contrast_on_accent() } else { pal.fg_primary });
                self.hits.push((HitAction::ToggleDesktopWidgets, w_r));

                canvas.draw_text(fonts, "Tata Letak Hybrid WM:", cx, 224.0, 13.5, FontKind::Bold, pal.fg_primary);
                for (i, (m, lbl)) in [(LayoutMode::Tiling, "⊞ Hybrid Tiling"), (LayoutMode::Floating, "❐ Floating Bebas")].iter().enumerate() {
                    let r = Rect::new(cx + (i as f32) * 184.0, 250.0, 172.0, 34.0);
                    let act = self.config.default_layout == *m;
                    canvas.fill_rounded_rect(r, 8.0, if act { pal.accent } else { pal.bg_elevated });
                    canvas.draw_text(fonts, lbl, r.x + 16.0, r.y + 9.0, 12.0, FontKind::Bold, if act { pal.contrast_on_accent() } else { pal.fg_primary });
                    self.hits.push((HitAction::SetLayout(*m), r));
                }

                canvas.draw_text(fonts, "Window Gap:", cx, 304.0, 13.0, FontKind::Bold, pal.fg_primary);
                for (i, g) in [0, 6, 10, 16, 22].iter().enumerate() {
                    let r = Rect::new(cx + (i as f32) * 76.0, 328.0, 68.0, 32.0);
                    let act = self.config.window_gap == *g;
                    canvas.fill_rounded_rect(r, 7.0, if act { pal.accent } else { pal.bg_elevated });
                    canvas.draw_text(fonts, &format!("{g}px"), r.x + 16.0, r.y + 8.0, 12.0, FontKind::Bold, if act { pal.contrast_on_accent() } else { pal.fg_primary });
                    self.hits.push((HitAction::SetGap(*g), r));
                }

                canvas.draw_text(fonts, "Rasio Master Split:", cx, 378.0, 13.0, FontKind::Bold, pal.fg_primary);
                for (i, ratio) in [0.45_f32, 0.50, 0.55, 0.60].iter().enumerate() {
                    let r = Rect::new(cx + (i as f32) * 88.0, 402.0, 78.0, 32.0);
                    let act = (self.config.master_ratio - *ratio).abs() < 0.02;
                    canvas.fill_rounded_rect(r, 7.0, if act { pal.accent } else { pal.bg_elevated });
                    canvas.draw_text(fonts, &format!("{:.0}%", ratio * 100.0), r.x + 20.0, r.y + 8.0, 12.0, FontKind::Bold, if act { pal.contrast_on_accent() } else { pal.fg_primary });
                    self.hits.push((HitAction::SetRatio(*ratio), r));
                }
            }

            ModuleTab::Power => {
                canvas.draw_text(fonts, "Daya, Baterai & Sesi", cx, 22.0, 20.0, FontKind::Bold, pal.fg_primary);
                let bat = match self.power_state.battery_pct {
                    Some(p) => format!("Baterai Terdeteksi: {p}%{}", if self.power_state.charging { " (Sedang Mengisi)" } else { "" }),
                    None => "Sumber Daya: Adapter AC / Mesin Virtual (Tanpa Baterai)".to_string(),
                };
                canvas.draw_text(fonts, &bat, cx, 56.0, 13.0, FontKind::Regular, pal.accent_glow);

                canvas.draw_text(fonts, "Profil Kinerja Daya:", cx, 96.0, 13.5, FontKind::Bold, pal.fg_primary);
                for (i, (id, lbl)) in [("powersaver", "🍃 Hemat Daya"), ("balanced", "⚖ Seimbang"), ("performance", "🚀 Performa Tinggi")].iter().enumerate() {
                    let r = Rect::new(cx + (i as f32) * 168.0, 124.0, 158.0, 38.0);
                    let act = self.config.power_profile == *id;
                    canvas.fill_rounded_rect(r, 8.0, if act { pal.accent } else { pal.bg_elevated });
                    canvas.draw_text(fonts, lbl, r.x + 14.0, r.y + 11.0, 12.0, FontKind::Bold, if act { pal.contrast_on_accent() } else { pal.fg_primary });
                    self.hits.push((HitAction::SetPowerProfile(id), r));
                }

                canvas.draw_text(fonts, "Kontrol Daya Mesin:", cx, 192.0, 13.5, FontKind::Bold, pal.fg_primary);
                let rb = Rect::new(cx, 220.0, 150.0, 38.0);
                let po = Rect::new(cx + 164.0, 220.0, 170.0, 38.0);
                canvas.fill_rounded_rect(rb, 8.0, pal.bg_elevated);
                canvas.draw_text(fonts, "↻ Reboot Sistem", rb.x + 18.0, rb.y + 11.0, 12.5, FontKind::Bold, pal.fg_primary);
                self.hits.push((HitAction::SystemPower("reboot"), rb));

                canvas.fill_rounded_rect(po, 8.0, pal.danger);
                canvas.draw_text(fonts, "⏻ Matikan (Poweroff)", po.x + 14.0, po.y + 11.0, 12.5, FontKind::Bold, [255, 255, 255, 255]);
                self.hits.push((HitAction::SystemPower("poweroff"), po));
            }

            ModuleTab::InputTime => {
                canvas.draw_text(fonts, "Input, Waktu & Zona Waktu", cx, 22.0, 20.0, FontKind::Bold, pal.fg_primary);
                canvas.draw_text(fonts, "Layout Keyboard:", cx, 68.0, 13.5, FontKind::Bold, pal.fg_primary);
                for (i, (code, lbl)) in [("us", "US (QWERTY Standar)"), ("id", "ID (Indonesia)")].iter().enumerate() {
                    let r = Rect::new(cx + (i as f32) * 204.0, 94.0, 192.0, 36.0);
                    let act = self.config.kb_layout == *code;
                    canvas.fill_rounded_rect(r, 8.0, if act { pal.accent } else { pal.bg_elevated });
                    canvas.draw_text(fonts, lbl, r.x + 14.0, r.y + 10.0, 12.5, FontKind::Bold, if act { pal.contrast_on_accent() } else { pal.fg_primary });
                    self.hits.push((HitAction::SetKbLayout(code), r));
                }

                let ns = Rect::new(cx, 152.0, 260.0, 36.0);
                canvas.fill_rounded_rect(ns, 8.0, if self.config.natural_scroll { pal.accent } else { pal.bg_elevated });
                canvas.draw_text(fonts, if self.config.natural_scroll { "Natural Scroll: AKTIF" } else { "Natural Scroll: MATI (Klasik)" }, ns.x + 16.0, ns.y + 10.0, 12.5, FontKind::Bold, if self.config.natural_scroll { pal.contrast_on_accent() } else { pal.fg_primary });
                self.hits.push((HitAction::ToggleNaturalScroll, ns));

                canvas.draw_text(fonts, "Pilih Zona Waktu (timedatectl):", cx, 214.0, 13.5, FontKind::Bold, pal.fg_primary);
                for (i, (tz, lbl)) in [
                    ("Asia/Jakarta", "WIB (Asia/Jakarta)"),
                    ("Asia/Makassar", "WITA (Asia/Makassar)"),
                    ("Asia/Jayapura", "WIT (Asia/Jayapura)"),
                    ("UTC", "UTC (Global)"),
                ].iter().enumerate() {
                    let r = Rect::new(cx + (i % 2) as f32 * 224.0, 242.0 + (i / 2) as f32 * 44.0, 212.0, 36.0);
                    canvas.fill_rounded_rect(r, 8.0, pal.bg_elevated);
                    canvas.draw_text(fonts, lbl, r.x + 14.0, r.y + 10.0, 12.0, FontKind::Bold, pal.fg_primary);
                    self.hits.push((HitAction::SetTimezone(tz), r));
                }
            }

            ModuleTab::About => {
                canvas.draw_text(fonts, "Tentang KarsaOS & Layanan Sistem", cx, 22.0, 20.0, FontKind::Bold, pal.fg_primary);
                let disk = read_root_disk_usage();
                let card = Rect::new(cx, 56.0, cw, 168.0);
                canvas.fill_rounded_rect(card, 10.0, pal.bg_surface);
                canvas.stroke_rounded_rect(card, 10.0, 1.0, pal.border_subtle);
                let lines = [
                    format!("OS / Basis   : {} (Debian 12 Bookworm)", os_pretty_name()),
                    format!("Desktop      : KarsaDE Plasma 2.0 (100% Rust + Smithay Wayland)"),
                    format!("Kernel / VM  : {}  •  {}", kernel_release(), hypervisor_name()),
                    format!("CPU / Uptime : {} core ({:.1}%)  •  Aktif {}", cpu_count(), self.cpu_pct, uptime_formatted()),
                    format!("RAM / Disk   : {}/{} MiB  •  Disk {:.1}/{:.1} GiB ({:.0}%)", self.mem_used, self.mem_total, disk.used_gib, disk.total_gib, disk.pct),
                ];
                for (i, l) in lines.iter().enumerate() {
                    canvas.draw_text_clipped(fonts, l, card.x + 14.0, card.y + 14.0 + (i as f32) * 28.0, 12.0, FontKind::Mono, if i == 0 { pal.accent_glow } else { pal.fg_primary }, Some(cw - 28.0));
                }

                canvas.draw_text(fonts, "Status Layanan Sistemd:", cx, 242.0, 14.0, FontKind::Bold, pal.fg_primary);
                let ref_btn = Rect::new(cx + cw - 110.0, 236.0, 110.0, 28.0);
                canvas.fill_rounded_rect(ref_btn, 7.0, pal.bg_elevated);
                canvas.draw_text(fonts, "↻ Muat Ulang", ref_btn.x + 12.0, ref_btn.y + 7.0, 11.5, FontKind::Bold, pal.fg_primary);
                self.hits.push((HitAction::RefreshServices, ref_btn));

                for (i, (svc, active)) in self.services.iter().enumerate() {
                    let r = Rect::new(cx + (i % 2) as f32 * 224.0, 272.0 + (i / 2) as f32 * 40.0, 212.0, 32.0);
                    canvas.fill_rounded_rect(r, 7.0, pal.bg_surface);
                    canvas.fill_circle(r.x + 16.0, r.y + 16.0, 4.5, if *active { pal.success } else { pal.danger });
                    canvas.draw_text(fonts, &format!("{svc}: {}", if *active { "Aktif" } else { "Mati" }), r.x + 28.0, r.y + 9.0, 12.0, FontKind::Bold, pal.fg_primary);
                }

                canvas.draw_text(fonts, "Pintasan Utama:", cx, 366.0, 14.0, FontKind::Bold, pal.fg_primary);
                let keys = [
                    "Super / Alt+Spasi : Kickoff Menu   |  Super+Enter : Terminal   |  Super+T : Editor",
                    "Super+E : Berkas   |  Super+I : Pengaturan   |  Ctrl+Shift+Esc : System Monitor",
                    "Super+Spasi : Tile<->Float  |  Super+Shift+L : Lock Screen  |  Klik Kanan : Menu",
                ];
                for (i, k) in keys.iter().enumerate() {
                    canvas.draw_text_clipped(fonts, k, cx, 394.0 + (i as f32) * 24.0, 11.5, FontKind::Mono, pal.fg_muted, Some(cw));
                }
            }
        }

        // Bottom status bar
        canvas.fill_rect(Rect::new(rail_w + 1.0, h - 28.0, w - rail_w, 28.0), pal.bg_surface);
        canvas.draw_text_clipped(fonts, &self.status, rail_w + 16.0, h - 21.0, 11.5, FontKind::Regular, pal.fg_muted, Some(w - rail_w - 28.0));
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let mut tab = ModuleTab::Wifi;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--tab" {
            if let Some(t) = args.next() {
                tab = ModuleTab::from_arg(&t);
            }
        }
    }
    if let Err(e) = run_karsa_app(KarsaSettingsApp::new(tab)) {
        log::error!("karsa-settings error: {e}");
    }
}
