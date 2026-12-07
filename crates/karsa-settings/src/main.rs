mod kcms;
mod widgets;

use crate::kcms::{render_active_kcm, HitAction, KcmId, SettingsViewData, TextFieldId};
use crate::widgets::PageLayout;
use karsa_client::{run_karsa_app, AppAction, KarsaApp, KarsaKeysym, KarsaModifiers, MOUSE_LEFT};
use karsa_core::sysctl::{
    self, read_root_disk_usage, AudioState, AudioStreamInfo, BluetoothState, DiskUsage,
    DisplayProbeInfo, MicState, NetworkOverview, PowerState, SystemAboutInfo, WifiNetwork,
};
use karsa_core::{clear_notifications, push_notification, ConfigWatcher, KarsaConfig};
use karsa_ui::{Canvas, FontKind, FontSystem, Rect};
use std::process::Command;
use std::sync::mpsc;
use std::time::Instant;

enum AsyncUpdate {
    FullProbe {
        net_ov: NetworkOverview,
        bt_state: BluetoothState,
        audio_state: AudioState,
        mic_state: MicState,
        audio_streams: Vec<AudioStreamInfo>,
        power_state: PowerState,
        display_info: DisplayProbeInfo,
        about_info: SystemAboutInfo,
        disk_usage: DiskUsage,
        installed_fonts: Vec<String>,
        wallpaper_images: Vec<String>,
    },
    WifiList(Vec<WifiNetwork>, String),
    Status(String),
}

struct KarsaSettingsApp {
    width: u32,
    height: u32,
    pointer_x: f32,
    pointer_y: f32,

    config: KarsaConfig,
    watcher: ConfigWatcher,
    active_tab: KcmId,
    sidebar_query: String,
    sidebar_scroll: usize,
    content_scroll_y: f32,
    content_total_h: f32,

    focused_field: Option<TextFieldId>,
    kb_test_input: String,
    wifi_password: String,
    selected_wifi: Option<usize>,
    hostname_input: String,
    status_msg: String,

    net_ov: NetworkOverview,
    wifi_list: Vec<WifiNetwork>,
    bt_state: BluetoothState,
    audio_state: AudioState,
    mic_state: MicState,
    audio_streams: Vec<AudioStreamInfo>,
    power_state: PowerState,
    display_info: DisplayProbeInfo,
    about_info: SystemAboutInfo,
    disk_usage: DiskUsage,
    installed_fonts: Vec<String>,
    wallpaper_images: Vec<String>,

    tx: mpsc::Sender<AsyncUpdate>,
    rx: mpsc::Receiver<AsyncUpdate>,
    last_refresh: Instant,
    hits: Vec<(HitAction, Rect)>,
}

impl KarsaSettingsApp {
    fn new(initial_tab: KcmId) -> Self {
        let config = KarsaConfig::load();
        let (tx, rx) = mpsc::channel();
        let about_info = sysctl::get_system_about();
        let hostname_input = about_info.hostname.clone();
        let display_info = sysctl::read_drm_display_modes();
        let disk_usage = read_root_disk_usage();
        let power_state = sysctl::get_power_state(config.brightness_pct);

        let app = Self {
            width: 1020,
            height: 680,
            pointer_x: 0.0,
            pointer_y: 0.0,
            config,
            watcher: ConfigWatcher::new(),
            active_tab: initial_tab,
            sidebar_query: String::new(),
            sidebar_scroll: 0,
            content_scroll_y: 0.0,
            content_total_h: 600.0,
            focused_field: None,
            kb_test_input: String::new(),
            wifi_password: String::new(),
            selected_wifi: None,
            hostname_input,
            status_msg: "Pengaturan Sistem KarsaOS (17 Modul Windows 11 Modern) siap.".to_string(),
            net_ov: NetworkOverview::default(),
            wifi_list: Vec::new(),
            bt_state: BluetoothState::default(),
            audio_state: AudioState::default(),
            mic_state: MicState::default(),
            audio_streams: Vec::new(),
            power_state,
            display_info,
            about_info,
            disk_usage,
            installed_fonts: vec![
                "DejaVu Sans".to_string(),
                "DejaVu Sans Mono".to_string(),
                "Noto Sans".to_string(),
                "Liberation Sans".to_string(),
            ],
            wallpaper_images: Vec::new(),
            tx,
            rx,
            last_refresh: Instant::now(),
            hits: Vec::new(),
        };
        app.spawn_background_probe();
        app
    }

    fn spawn_background_probe(&self) {
        let tx = self.tx.clone();
        let br = self.config.brightness_pct;
        std::thread::spawn(move || {
            let net_ov = sysctl::get_network_overview();
            let bt_state = sysctl::get_bluetooth_state();
            let audio_state = sysctl::get_audio_state();
            let mic_state = sysctl::get_mic_state();
            let audio_streams = sysctl::list_audio_streams();
            let power_state = sysctl::get_power_state(br);
            let display_info = sysctl::read_drm_display_modes();
            let about_info = sysctl::get_system_about();
            let disk_usage = read_root_disk_usage();
            let installed_fonts = sysctl::list_installed_fonts();
            let wallpaper_images = sysctl::list_wallpaper_images();
            let _ = tx.send(AsyncUpdate::FullProbe {
                net_ov,
                bt_state,
                audio_state,
                mic_state,
                audio_streams,
                power_state,
                display_info,
                about_info,
                disk_usage,
                installed_fonts,
                wallpaper_images,
            });
        });
    }

    fn save_config(&mut self, msg: &str) {
        self.config = self.config.clone().sanitized();
        if let Err(e) = self.config.save() {
            self.status_msg = format!("Gagal menyimpan konfigurasi: {e}");
        } else {
            self.status_msg = msg.to_string();
        }
    }

    fn filtered_tabs(&self) -> Vec<KcmId> {
        let q = self.sidebar_query.trim().to_lowercase();
        let en = self.config.is_en();
        KcmId::ALL
            .into_iter()
            .filter(|t| {
                q.is_empty()
                    || t.title(en).to_lowercase().contains(&q)
                    || t.subtitle(en).to_lowercase().contains(&q)
            })
            .collect()
    }

    fn handle_hit(&mut self, hit: HitAction, click_x: f32) {
        match hit {
            HitAction::SelectTab(tab) => {
                self.active_tab = tab;
                self.content_scroll_y = 0.0;
                self.focused_field = None;
            }
            HitAction::SidebarScrollDelta(delta) => {
                let total = self.filtered_tabs().len();
                let next = (self.sidebar_scroll as i32 + delta).clamp(0, total.saturating_sub(5) as i32);
                self.sidebar_scroll = next as usize;
            }
            HitAction::FocusField(f) => {
                self.focused_field = Some(f);
            }

            // 1. Mouse & Touchpad
            HitAction::SetMousePrimaryRight(r) => {
                self.config.mouse_primary_right = r;
                self.save_config("Tombol utama mouse diperbarui & disinkronkan ke KDE.");
            }
            HitAction::PointerSpeedSlider(bar) => {
                let ratio = ((click_x - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
                self.config.pointer_speed = ((ratio * 2.0 - 1.0) * 20.0).round() / 20.0;
                self.save_config(&format!(
                    "Kecepatan kursor diatur ke {:+.2}.",
                    self.config.pointer_speed
                ));
            }
            HitAction::SetCursorSize(sz) => {
                self.config.cursor_size = sz;
                self.save_config(&format!("Ukuran kursor diatur ke {sz} px."));
            }
            HitAction::ToggleTapToClick => {
                self.config.tap_to_click = !self.config.tap_to_click;
                self.save_config("Pengaturan Tap-to-Click touchpad disimpan.");
            }
            HitAction::ToggleTwoFingerScroll => {
                self.config.two_finger_scroll = !self.config.two_finger_scroll;
                self.save_config("Pengaturan gulir dua jari touchpad disimpan.");
            }
            HitAction::ToggleNaturalScroll => {
                self.config.natural_scroll = !self.config.natural_scroll;
                self.save_config("Arah gulir alami (Natural Scroll) diperbarui.");
            }
            HitAction::ToggleTouchpadDwt => {
                self.config.touchpad_dwt = !self.config.touchpad_dwt;
                self.save_config("Palm Rejection (DWT) saat mengetik diperbarui.");
            }

            // 2. Keyboard
            HitAction::SetKbLayout(l) => {
                self.config.kb_layout = l.to_string();
                self.save_config(&format!("Tata letak keyboard aktif: {}", l.to_uppercase()));
            }
            HitAction::SetKbSecondary(l) => {
                self.config.kb_secondary_layout = l.to_string();
                self.save_config(&format!("Tata letak kedua (Win+Spasi): {l}"));
            }
            HitAction::KbDelaySlider(bar) => {
                let ratio = ((click_x - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
                self.config.kb_repeat_delay_ms = (150.0 + ratio * 450.0).round() as u16;
                self.save_config(&format!(
                    "Jeda ulang tombol: {} ms.",
                    self.config.kb_repeat_delay_ms
                ));
            }
            HitAction::KbRateSlider(bar) => {
                let ratio = ((click_x - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
                self.config.kb_repeat_rate = (15.0 + ratio * 45.0).round() as u8;
                self.save_config(&format!(
                    "Kecepatan ulang tombol: {}/dtk.",
                    self.config.kb_repeat_rate
                ));
            }
            HitAction::ToggleCapsNumOsd => {
                self.config.osd_caps_num_lock = !self.config.osd_caps_num_lock;
                self.save_config("Indikator layar Caps Lock / Num Lock diperbarui.");
            }

            // 3. Sound
            HitAction::AudioOutputSlider(bar) => {
                let ratio = ((click_x - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
                let pct = (ratio * 100.0).round() as u8;
                self.audio_state = sysctl::set_audio_volume(pct);
                self.status_msg = format!("Volume speaker diatur ke {}%.", self.audio_state.volume_pct);
            }
            HitAction::ToggleAudioMute => {
                self.audio_state = sysctl::toggle_audio_mute();
                self.status_msg = if self.audio_state.muted {
                    "Speaker dibisukan (Muted).".to_string()
                } else {
                    "Suara speaker diaktifkan kembali.".to_string()
                };
            }
            HitAction::MicInputSlider(bar) => {
                let ratio = ((click_x - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
                let pct = (ratio * 100.0).round() as u8;
                self.config.mic_volume_pct = pct;
                self.mic_state = sysctl::set_mic_volume(pct);
                self.save_config(&format!("Volume mikrofon diatur ke {pct}%."));
            }
            HitAction::ToggleMicMute => {
                self.mic_state = sysctl::toggle_mic_mute();
                self.config.mic_muted = self.mic_state.muted;
                self.save_config("Status bisu mikrofon diperbarui.");
            }
            HitAction::ToggleNotifChime => {
                self.config.sound_notif_chime = !self.config.sound_notif_chime;
                self.save_config("Efek suara notifikasi sistem diperbarui.");
            }
            HitAction::RefreshAudio => {
                self.status_msg = "Menyegarkan perangkat audio & aliran aplikasi...".to_string();
                self.spawn_background_probe();
            }

            // 4. Display & Monitor
            HitAction::SetPreferredResolution(res) => {
                self.config.preferred_resolution = res.clone();
                self.save_config(&format!(
                    "Preferensi resolusi layar KMS diatur ke '{res}'."
                ));
                self.spawn_background_probe();
            }
            HitAction::SetUiScale(sc) => {
                self.config.ui_scale_pct = sc;
                self.save_config(&format!(
                    "Skala antarmuka diatur ke {sc}% (disinkronkan ke KDE)."
                ));
            }
            HitAction::SetOrientation(or) => {
                self.config.display_orientation = or.to_string();
                self.save_config(&format!("Orientasi tampilan diatur ke '{or}'."));
            }
            HitAction::BrightnessSlider(bar) => {
                let ratio = ((click_x - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
                let pct = (25.0 + ratio * 75.0).round().clamp(25.0, 100.0) as u8;
                self.config.brightness_pct = pct;
                sysctl::set_hw_brightness(pct);
                self.save_config(&format!("Kecerahan layar diatur ke {pct}%."));
            }
            HitAction::ToggleNightLight => {
                self.config.night_light = !self.config.night_light;
                self.save_config("Filter Cahaya Malam diperbarui.");
            }
            HitAction::NightLightStrengthSlider(bar) => {
                let ratio = ((click_x - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
                self.config.night_light_strength = (10.0 + ratio * 90.0).round() as u8;
                self.config.night_light = true;
                self.save_config(&format!(
                    "Intensitas Cahaya Malam: {}%.",
                    self.config.night_light_strength
                ));
            }

            // 5. Aksesibilitas
            HitAction::ToggleHighContrast => {
                self.config.high_contrast = !self.config.high_contrast;
                self.save_config("Mode Tema Kontras Tinggi diperbarui & disinkronkan ke KDE.");
            }
            HitAction::SetTextScale(pct) => {
                self.config.text_scale_pct = pct;
                self.save_config(&format!("Skala ukuran teks diatur ke {pct}%."));
            }
            HitAction::SetScreenZoom(zpct) => {
                self.config.screen_zoom = zpct as f32 / 100.0;
                self.save_config(&format!(
                    "Perbesaran layar diatur ke {:.2}x.",
                    self.config.screen_zoom
                ));
            }
            HitAction::ToggleReduceTransparency => {
                self.config.reduce_transparency = !self.config.reduce_transparency;
                self.save_config("Opsi kurangi transparansi Mica diperbarui.");
            }
            HitAction::ToggleReduceMotion => {
                self.config.reduce_motion = !self.config.reduce_motion;
                self.save_config("Opsi kurangi efek animasi diperbarui.");
            }
            HitAction::ToggleStickyKeys => {
                self.config.sticky_keys = !self.config.sticky_keys;
                self.save_config("Preferensi Sticky Keys disimpan.");
            }
            HitAction::ToggleSlowKeys => {
                self.config.slow_keys = !self.config.slow_keys;
                self.save_config("Preferensi Slow Keys disimpan.");
            }
            HitAction::ToggleVisualBell => {
                self.config.visual_bell = !self.config.visual_bell;
                self.save_config("Peringatan Visual (Visual Bell) diperbarui.");
            }

            // 6. Bluetooth
            HitAction::BtTogglePower(on) => {
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let msg = sysctl::set_bluetooth_power(on).unwrap_or_else(|e| e);
                    let _ = tx.send(AsyncUpdate::Status(msg));
                });
                self.spawn_background_probe();
            }
            HitAction::BtToggleDiscoverable(on) => {
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let msg = sysctl::set_bluetooth_discoverable(on).unwrap_or_else(|e| e);
                    let _ = tx.send(AsyncUpdate::Status(msg));
                });
                self.spawn_background_probe();
            }
            HitAction::ToggleBtAutoAccept => {
                self.config.bt_auto_accept = !self.config.bt_auto_accept;
                self.save_config("Opsi koneksi ulang perangkat Bluetooth terpercaya disimpan.");
            }
            HitAction::BtScan => {
                self.status_msg = "Memindai perangkat Bluetooth sekitar (4 detik)...".to_string();
                let tx = self.tx.clone();
                let br = self.config.brightness_pct;
                std::thread::spawn(move || {
                    let msg = sysctl::scan_bluetooth_brief().unwrap_or_else(|e| e);
                    let _ = tx.send(AsyncUpdate::Status(msg));
                    let bt_state = sysctl::get_bluetooth_state();
                    let _ = tx.send(AsyncUpdate::FullProbe {
                        net_ov: sysctl::get_network_overview(),
                        bt_state,
                        audio_state: sysctl::get_audio_state(),
                        mic_state: sysctl::get_mic_state(),
                        audio_streams: sysctl::list_audio_streams(),
                        power_state: sysctl::get_power_state(br),
                        display_info: sysctl::read_drm_display_modes(),
                        about_info: sysctl::get_system_about(),
                        disk_usage: read_root_disk_usage(),
                        installed_fonts: sysctl::list_installed_fonts(),
                        wallpaper_images: sysctl::list_wallpaper_images(),
                    });
                });
            }
            HitAction::BtDeviceConnectToggle(idx) => {
                if let Some(dev) = self.bt_state.devices.get(idx).cloned() {
                    let tx = self.tx.clone();
                    std::thread::spawn(move || {
                        if !dev.paired && !dev.connected {
                            let _ = sysctl::bt_action("pair", &dev.mac);
                        }
                        let cmd = if dev.connected {
                            "disconnect"
                        } else {
                            "connect"
                        };
                        let msg = sysctl::bt_action(cmd, &dev.mac).unwrap_or_else(|e| e);
                        let _ = tx.send(AsyncUpdate::Status(msg));
                    });
                    self.spawn_background_probe();
                }
            }
            HitAction::BtDeviceRemove(idx) => {
                if let Some(dev) = self.bt_state.devices.get(idx).cloned() {
                    let tx = self.tx.clone();
                    std::thread::spawn(move || {
                        let msg = sysctl::bt_action("remove", &dev.mac).unwrap_or_else(|e| e);
                        let _ = tx.send(AsyncUpdate::Status(msg));
                    });
                    self.spawn_background_probe();
                }
            }

            // 7. Wi-Fi & Internet
            HitAction::ToggleAirplaneMode => {
                let next = !self.config.airplane_mode;
                self.config.airplane_mode = next;
                self.save_config("Status Mode Pesawat diperbarui.");
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let msg = sysctl::set_airplane_mode(next).unwrap_or_else(|e| e);
                    let _ = tx.send(AsyncUpdate::Status(msg));
                });
                self.spawn_background_probe();
            }
            HitAction::WifiToggle(on) => {
                if on {
                    self.config.airplane_mode = false;
                    let _ = self.config.save();
                }
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let msg = sysctl::set_wifi_enabled(on).unwrap_or_else(|e| e);
                    let _ = tx.send(AsyncUpdate::Status(msg));
                });
                self.spawn_background_probe();
            }
            HitAction::WifiScan => {
                self.status_msg = "Memindai jaringan Wi-Fi sekitar...".to_string();
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let (nets, msg) = sysctl::scan_wifi_networks(true);
                    let _ = tx.send(AsyncUpdate::WifiList(nets, msg));
                });
            }
            HitAction::WifiSelectSsid(idx) => {
                self.selected_wifi = Some(idx);
                self.focused_field = Some(TextFieldId::WifiPassword);
            }
            HitAction::WifiConnect => {
                if let Some(net) = self
                    .selected_wifi
                    .and_then(|i| self.wifi_list.get(i))
                    .cloned()
                {
                    let pw = self.wifi_password.clone();
                    let tx = self.tx.clone();
                    self.status_msg = format!("Menyambungkan ke '{}'...", net.ssid);
                    std::thread::spawn(move || {
                        let msg = sysctl::connect_wifi(&net.ssid, &pw).unwrap_or_else(|e| e);
                        let _ = tx.send(AsyncUpdate::Status(msg));
                    });
                    self.spawn_background_probe();
                } else {
                    self.status_msg = "Pilih salah satu SSID Wi-Fi terlebih dahulu.".to_string();
                }
            }
            HitAction::WifiDisconnect => {
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let msg = sysctl::disconnect_wifi().unwrap_or_else(|e| e);
                    let _ = tx.send(AsyncUpdate::Status(msg));
                });
                self.spawn_background_probe();
            }
            HitAction::HotspotSetBand(band) => {
                self.config.hotspot_band = band.to_string();
                self.save_config(&format!("Pita frekuensi Hotspot diatur ke '{band}'."));
            }
            HitAction::HotspotToggle(on) => {
                let _ = self.config.save();
                let ssid = self.config.hotspot_ssid.clone();
                let pw = self.config.hotspot_password.clone();
                let band = self.config.hotspot_band.clone();
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let res = if on {
                        sysctl::start_hotspot(&ssid, &pw, &band)
                    } else {
                        sysctl::stop_hotspot()
                    };
                    let _ = tx.send(AsyncUpdate::Status(res.unwrap_or_else(|e| e)));
                });
                self.spawn_background_probe();
            }
            HitAction::SetCustomDns(dns) => {
                self.config.custom_dns = dns.to_string();
                self.save_config(&format!("Preferensi server DNS diatur ke '{dns}'."));
                let tx = self.tx.clone();
                let dns_s = dns.to_string();
                std::thread::spawn(move || {
                    let msg = sysctl::apply_custom_dns(&dns_s).unwrap_or_else(|e| e);
                    let _ = tx.send(AsyncUpdate::Status(msg));
                });
            }

            // 8. Wallpaper
            HitAction::SetThemePreset(preset) => {
                self.config.theme_preset = preset.to_string();
                self.config.high_contrast = false;
                self.save_config(&format!(
                    "Tema '{}' diterapkan ke KarsaDE & aplikasi KDE.",
                    preset
                ));
            }
            HitAction::SetWallpaperStyle(st) => {
                self.config.wallpaper_style = st.to_string();
                self.save_config(&format!("Gaya wallpaper diubah ke '{st}'."));
            }
            HitAction::SetWallpaperImage(path) => {
                self.config.wallpaper_style = "image".to_string();
                self.config.wallpaper_image_path = path.clone();
                self.save_config(&format!("Wallpaper gambar PNG ditetapkan: {path}"));
            }
            HitAction::ToggleMica => {
                self.config.mica_transparency = !self.config.mica_transparency;
                self.save_config("Efek transparansi Mica diperbarui.");
            }
            HitAction::ToggleDesktopWidgets => {
                self.config.show_desktop_widgets = !self.config.show_desktop_widgets;
                self.save_config("Widget telemetri desktop diperbarui.");
            }

            // 9. Teks & Font
            HitAction::SetUiFont(f) => {
                self.config.ui_font_name = f.clone();
                self.save_config(&format!(
                    "Font antarmuka diatur ke '{f}' (tersinkron ke KDE & Fontconfig)."
                ));
            }
            HitAction::SetMonoFont(f) => {
                self.config.mono_font_name = f.clone();
                self.save_config(&format!(
                    "Font monospace Konsole Fish & Kate diatur ke '{f}'."
                ));
            }
            HitAction::SetBaseFontSize(pt) => {
                self.config.font_size_base = pt;
                self.save_config(&format!("Ukuran dasar huruf diatur ke {pt} pt."));
            }
            HitAction::ToggleFontAntialias => {
                self.config.font_antialias = !self.config.font_antialias;
                self.save_config("Anti-aliasing huruf Fontconfig diperbarui.");
            }
            HitAction::SetFontHinting(h) => {
                self.config.font_hinting = h.to_string();
                self.save_config(&format!("Tingkat hinting huruf diatur ke '{h}'."));
            }

            // 10. Notifikasi
            HitAction::ToggleNotificationsMaster => {
                self.config.notifications_enabled = !self.config.notifications_enabled;
                self.save_config("Pengaturan utama notifikasi diperbarui.");
            }
            HitAction::ToggleDndMode => {
                self.config.dnd_mode = !self.config.dnd_mode;
                self.save_config("Mode Jangan Ganggu (DND) diperbarui.");
            }
            HitAction::ToggleDndOnLock => {
                self.config.dnd_on_lock = !self.config.dnd_on_lock;
                self.save_config("Aturan DND saat layar terkunci disimpan.");
            }
            HitAction::ToggleDndOnFullscreen => {
                self.config.dnd_on_fullscreen = !self.config.dnd_on_fullscreen;
                self.save_config("Aturan DND saat aplikasi layar penuh disimpan.");
            }
            HitAction::ToggleShowNotifOnLock => {
                self.config.show_notif_on_lock = !self.config.show_notif_on_lock;
                self.save_config("Visibilitas notifikasi di layar kunci disimpan.");
            }
            HitAction::ToggleNotifApp(app) => {
                match app {
                    "dolphin" => self.config.notif_app_dolphin = !self.config.notif_app_dolphin,
                    "kate" => self.config.notif_app_kate = !self.config.notif_app_kate,
                    "konsole" => self.config.notif_app_konsole = !self.config.notif_app_konsole,
                    _ => self.config.notif_app_system = !self.config.notif_app_system,
                }
                self.save_config(&format!("Izin notifikasi untuk '{app}' diperbarui."));
            }
            HitAction::SendTestNotification => {
                push_notification(
                    "system",
                    "Uji Notifikasi KarsaDE",
                    "Notifikasi Windows 11 Modern berfungsi dengan baik!",
                );
                self.status_msg = "Notifikasi uji berhasil dikirim ke Pusat Notifikasi.".to_string();
            }
            HitAction::ClearNotificationHistory => {
                clear_notifications();
                self.status_msg = "Riwayat notifikasi telah dibersihkan.".to_string();
            }

            // 11. Pengelolaan Jendela
            HitAction::SetDefaultLayout(mode) => {
                self.config.default_layout = mode;
                self.save_config("Mode tata letak jendela default diperbarui.");
            }
            HitAction::ToggleSnapWindows => {
                self.config.snap_windows = !self.config.snap_windows;
                self.save_config("Snap jendela otomatis ke tepi layar diperbarui.");
            }
            HitAction::ToggleSnapFlyoutHover => {
                self.config.snap_flyout_hover = !self.config.snap_flyout_hover;
                self.save_config("Menu Snap Layouts (Win+Z) diperbarui.");
            }
            HitAction::SetCornerRadius(rad) => {
                self.config.corner_radius = rad;
                self.save_config(&format!("Radius sudut jendela diatur ke {rad} px."));
            }
            HitAction::WindowGapSlider(bar) => {
                let ratio = ((click_x - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
                self.config.window_gap = (ratio * 32.0).round() as i32;
                self.save_config(&format!(
                    "Jarak antar jendela diatur ke {} px.",
                    self.config.window_gap
                ));
            }
            HitAction::MasterRatioSlider(bar) => {
                let ratio = ((click_x - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
                self.config.master_ratio = ((0.30 + ratio * 0.40) * 100.0).round() / 100.0;
                self.save_config(&format!(
                    "Rasio lebar jendela utama: {:.0}%.",
                    self.config.master_ratio * 100.0
                ));
            }
            HitAction::ToggleFocusFollowsMouse => {
                self.config.focus_follows_mouse = !self.config.focus_follows_mouse;
                self.save_config("Fokus mengikuti kursor mouse diperbarui.");
            }
            HitAction::SetTaskbarAlignment(al) => {
                self.config.taskbar_alignment = al.to_string();
                self.save_config(&format!("Perataan ikon Taskbar diatur ke '{al}'."));
            }
            HitAction::SetPanelPosition(pos) => {
                self.config.panel_position = pos;
                self.save_config("Posisi Taskbar diperbarui.");
            }
            HitAction::TogglePanelFloating => {
                self.config.panel_floating = !self.config.panel_floating;
                self.save_config("Gaya Taskbar mengambang diperbarui.");
            }

            // 12. Penguncian Layar
            HitAction::SetLockTimeout(mins) => {
                self.config.lock_timeout_mins = mins;
                self.save_config(&format!("Timeout kunci layar otomatis: {mins} menit."));
            }
            HitAction::ToggleLockRequirePassword => {
                self.config.lock_require_password = !self.config.lock_require_password;
                self.save_config("Kebijakan kata sandi PAM layar kunci diperbarui.");
            }
            HitAction::SetLockWallpaper(st) => {
                self.config.lock_wallpaper_style = st.to_string();
                self.save_config(&format!("Gaya latar layar kunci: '{st}'."));
            }
            HitAction::ToggleLockShowClock => {
                self.config.lock_show_clock = !self.config.lock_show_clock;
                self.save_config("Tampilan jam besar layar kunci diperbarui.");
            }
            HitAction::ToggleLockShowStatus => {
                self.config.lock_show_status = !self.config.lock_show_status;
                self.save_config("Tampilan status baterai layar kunci diperbarui.");
            }

            // 13. Perizinan Aplikasi
            HitAction::TogglePermCamera => {
                self.config.perm_camera = !self.config.perm_camera;
                self.save_config("Izin akses kamera aplikasi diperbarui.");
            }
            HitAction::TogglePermMicrophone => {
                self.config.perm_microphone = !self.config.perm_microphone;
                if !self.config.perm_microphone && !self.mic_state.muted {
                    self.mic_state = sysctl::toggle_mic_mute();
                }
                self.save_config("Izin akses mikrofon aplikasi diperbarui.");
            }
            HitAction::TogglePermScreencapture => {
                self.config.perm_screencapture = !self.config.perm_screencapture;
                self.save_config("Izin tangkapan layar Wayland Portal diperbarui.");
            }
            HitAction::TogglePermLocation => {
                self.config.perm_location = !self.config.perm_location;
                self.save_config("Izin layanan lokasi diperbarui.");
            }
            HitAction::TogglePermBackgroundApps => {
                self.config.perm_background_apps = !self.config.perm_background_apps;
                self.save_config("Izin aplikasi latar belakang diperbarui.");
            }

            // 14. Wilayah & Bahasa
            HitAction::SetDisplayLanguage(lang) => {
                self.config.display_language = lang.to_string();
                self.save_config(if lang == "en" {
                    "Display language switched to English."
                } else {
                    "Bahasa antarmuka diubah ke Bahasa Indonesia."
                });
            }
            HitAction::SetRegionFormat(loc) => {
                self.config.region_format = loc.to_string();
                self.save_config(&format!("Format regional ditetapkan ke '{loc}'."));
            }

            // 15. Tanggal & Waktu
            HitAction::ToggleNtpAutoTime => {
                let next = !self.config.ntp_auto_time;
                self.config.ntp_auto_time = next;
                self.save_config("Pengaturan sinkronisasi waktu NTP disimpan.");
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let msg = sysctl::set_ntp_enabled(next).unwrap_or_else(|e| e);
                    let _ = tx.send(AsyncUpdate::Status(msg));
                });
            }
            HitAction::ToggleClock24h => {
                self.config.clock_24h = !self.config.clock_24h;
                self.save_config("Format jam 24-jam / 12-jam diperbarui.");
            }
            HitAction::SetTimezone(tz) => {
                self.config.timezone = tz.to_string();
                self.save_config(&format!("Zona waktu disimpan ke '{tz}'."));
                let tx = self.tx.clone();
                let tz_s = tz.to_string();
                std::thread::spawn(move || {
                    let msg = sysctl::set_timezone(&tz_s).unwrap_or_else(|e| e);
                    let _ = tx.send(AsyncUpdate::Status(msg));
                });
            }
            HitAction::SetExtraCalendar(cal) => {
                self.config.extra_calendar = cal.to_string();
                self.save_config("Kalender tambahan Nusantara (Pasaran Jawa) diperbarui.");
            }

            // 16. Tentang Sistem
            HitAction::SaveHostname => {
                let target = self.hostname_input.clone();
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let msg = sysctl::set_system_hostname(&target).unwrap_or_else(|e| e);
                    let _ = tx.send(AsyncUpdate::Status(msg));
                });
                self.spawn_background_probe();
            }
            HitAction::LaunchMonitorApp => {
                let _ = Command::new("/usr/local/bin/karsa-monitor").spawn();
            }
            HitAction::LaunchKonsoleApp => {
                let _ = Command::new("/usr/bin/konsole").spawn();
            }
            HitAction::LaunchDolphinApp => {
                let _ = Command::new("/usr/bin/dolphin").spawn();
            }
            HitAction::LaunchKateApp => {
                let _ = Command::new("/usr/bin/kate").spawn();
            }

            // 17. Pengelolaan Daya
            HitAction::SetPowerProfile(p) => {
                self.config.power_profile = p.to_string();
                self.save_config(&format!("Profil daya diubah ke '{p}'."));
                let tx = self.tx.clone();
                let ps = p.to_string();
                std::thread::spawn(move || {
                    let msg = sysctl::apply_power_profile(&ps).unwrap_or_else(|e| e);
                    let _ = tx.send(AsyncUpdate::Status(msg));
                });
            }
            HitAction::SetScreenOffMins(m) => {
                self.config.screen_off_mins = m;
                self.save_config(&format!("Batas mati layar otomatis: {m} menit."));
            }
            HitAction::SetSleepMins(m) => {
                self.config.sleep_mins = m;
                self.save_config(&format!("Batas tidur perangkat otomatis: {m} menit."));
            }
            HitAction::SetLidCloseAction(act) => {
                self.config.lid_close_action = act.to_string();
                self.save_config(&format!("Aksi penutup laptop diatur ke '{act}'."));
            }
            HitAction::SystemPowerCmd(cmd) => {
                let _ = Command::new("/bin/systemctl").arg(cmd).spawn();
            }
        }
    }
}

impl KarsaApp for KarsaSettingsApp {
    fn title(&self) -> String {
        if self.config.is_en() {
            "System Settings — KarsaOS".to_string()
        } else {
            "Pengaturan Sistem — KarsaOS".to_string()
        }
    }

    fn app_id(&self) -> String {
        "org.karsa.settings".to_string()
    }

    fn initial_size(&self) -> (u32, u32) {
        (1020, 680)
    }

    fn on_resize(&mut self, w: u32, h: u32) {
        self.width = w.max(640);
        self.height = h.max(460);
    }

    fn on_key(
        &mut self,
        keysym: KarsaKeysym,
        utf8: Option<String>,
        _modifiers: KarsaModifiers,
    ) -> AppAction {
        if keysym == KarsaKeysym::Escape {
            if self.focused_field.is_some() {
                self.focused_field = None;
                return AppAction::Redraw;
            }
            return AppAction::Quit;
        }

        if let Some(field) = self.focused_field {
            if keysym == KarsaKeysym::Return || keysym == KarsaKeysym::KP_Enter {
                match field {
                    TextFieldId::WifiPassword => self.handle_hit(HitAction::WifiConnect, 0.0),
                    TextFieldId::HostnameInput => self.handle_hit(HitAction::SaveHostname, 0.0),
                    TextFieldId::HotspotSsid | TextFieldId::HotspotPassword => {
                        self.save_config("Konfigurasi Mobile Hotspot disimpan.");
                    }
                    _ => {}
                }
                self.focused_field = None;
                return AppAction::Redraw;
            }

            let target: &mut String = match field {
                TextFieldId::SidebarSearch => &mut self.sidebar_query,
                TextFieldId::KeyboardTestBox => &mut self.kb_test_input,
                TextFieldId::WifiPassword => &mut self.wifi_password,
                TextFieldId::HotspotSsid => &mut self.config.hotspot_ssid,
                TextFieldId::HotspotPassword => &mut self.config.hotspot_password,
                TextFieldId::HostnameInput => &mut self.hostname_input,
            };

            if keysym == KarsaKeysym::BackSpace {
                target.pop();
                if matches!(
                    field,
                    TextFieldId::HotspotSsid | TextFieldId::HotspotPassword
                ) {
                    let _ = self.config.save();
                }
                if field == TextFieldId::SidebarSearch {
                    self.sidebar_scroll = 0;
                }
                return AppAction::Redraw;
            }

            if let Some(txt) = utf8 {
                for ch in txt.chars() {
                    if !ch.is_control() && target.len() < 64 {
                        target.push(ch);
                    }
                }
                if field == TextFieldId::SidebarSearch {
                    self.sidebar_scroll = 0;
                }
                return AppAction::Redraw;
            }
            return AppAction::None;
        }

        match keysym {
            KarsaKeysym::Page_Down => {
                let max_s = (self.content_total_h - (self.height as f32 - 140.0)).max(0.0);
                self.content_scroll_y = (self.content_scroll_y + 180.0).min(max_s);
                AppAction::Redraw
            }
            KarsaKeysym::Page_Up => {
                self.content_scroll_y = (self.content_scroll_y - 180.0).max(0.0);
                AppAction::Redraw
            }
            KarsaKeysym::Down => {
                let max_s = (self.content_total_h - (self.height as f32 - 140.0)).max(0.0);
                self.content_scroll_y = (self.content_scroll_y + 48.0).min(max_s);
                AppAction::Redraw
            }
            KarsaKeysym::Up => {
                self.content_scroll_y = (self.content_scroll_y - 48.0).max(0.0);
                AppAction::Redraw
            }
            _ => AppAction::None,
        }
    }

    fn on_pointer_move(&mut self, x: f64, y: f64) -> bool {
        self.pointer_x = x as f32;
        self.pointer_y = y as f32;
        false
    }

    fn on_pointer_button(&mut self, x: f64, y: f64, button: u32, pressed: bool) -> AppAction {
        if button != MOUSE_LEFT || !pressed {
            return AppAction::None;
        }
        let px = x as f32;
        self.pointer_x = px;
        self.pointer_y = y as f32;

        let matched = self
            .hits
            .iter()
            .rev()
            .find(|(_, r)| r.contains(px, y as f32))
            .map(|(h, _)| h.clone());

        if let Some(hit) = matched {
            if !matches!(hit, HitAction::FocusField(_)) {
                self.focused_field = None;
            }
            self.handle_hit(hit, px);
            return AppAction::Redraw;
        }
        self.focused_field = None;
        AppAction::Redraw
    }

    fn on_scroll(&mut self, _dx: f64, dy: f64) -> bool {
        if self.pointer_x < 276.0 {
            let step = if dy > 0.0 { 1 } else { -1 };
            let total = self.filtered_tabs().len();
            let next =
                (self.sidebar_scroll as i32 + step).clamp(0, total.saturating_sub(5) as i32);
            self.sidebar_scroll = next as usize;
        } else {
            let max_s = (self.content_total_h - (self.height as f32 - 140.0)).max(0.0);
            self.content_scroll_y = (self.content_scroll_y + (dy as f32) * 32.0).clamp(0.0, max_s);
        }
        true
    }

    fn on_tick(&mut self) -> bool {
        let mut changed = false;
        while let Ok(msg) = self.rx.try_recv() {
            changed = true;
            match msg {
                AsyncUpdate::FullProbe {
                    net_ov,
                    bt_state,
                    audio_state,
                    mic_state,
                    audio_streams,
                    power_state,
                    display_info,
                    about_info,
                    disk_usage,
                    installed_fonts,
                    wallpaper_images,
                } => {
                    self.net_ov = net_ov;
                    self.bt_state = bt_state;
                    self.audio_state = audio_state;
                    self.mic_state = mic_state;
                    self.audio_streams = audio_streams;
                    self.power_state = power_state;
                    self.display_info = display_info;
                    self.about_info = about_info;
                    self.disk_usage = disk_usage;
                    self.installed_fonts = installed_fonts;
                    self.wallpaper_images = wallpaper_images;
                }
                AsyncUpdate::WifiList(nets, st) => {
                    self.wifi_list = nets;
                    self.status_msg = st;
                }
                AsyncUpdate::Status(st) => {
                    self.status_msg = st;
                }
            }
        }
        if let Some(new_cfg) = self.watcher.poll() {
            if new_cfg != self.config {
                self.config = new_cfg;
                changed = true;
            }
        }
        if self.last_refresh.elapsed().as_secs() >= 8 {
            self.last_refresh = Instant::now();
            self.spawn_background_probe();
        }
        changed
    }

    fn render(&mut self, canvas: &mut Canvas, fonts: &mut FontSystem) {
        let w = canvas.width() as f32;
        let h = canvas.height() as f32;
        self.width = canvas.width();
        self.height = canvas.height();
        self.hits.clear();

        let pal = self.config.palette();
        let en = self.config.is_en();
        let mica = self.config.mica_transparency && !self.config.reduce_transparency;

        canvas.clear(pal.bg_base);

        // --- 1. Right Content Pane (rendered first so header & footer cleanly mask scrolled edges) ---
        let sidebar_w = 276.0f32;
        let header_h = 78.0f32;
        let footer_h = 34.0f32;
        let content_x = sidebar_w + 24.0;
        let content_w = (w - content_x - 28.0).max(300.0);
        let viewport_top = header_h;
        let viewport_bottom = h - footer_h;

        let mut page = PageLayout::new(
            content_x,
            content_w,
            viewport_top,
            viewport_bottom,
            self.content_scroll_y,
            mica,
        );
        {
            let view = SettingsViewData {
                cfg: &self.config,
                pal: &pal,
                focused_field: self.focused_field,
                kb_test_input: &self.kb_test_input,
                wifi_password: &self.wifi_password,
                selected_wifi: self.selected_wifi,
                hostname_input: &self.hostname_input,
                net_ov: &self.net_ov,
                wifi_list: &self.wifi_list,
                bt_state: &self.bt_state,
                audio_state: &self.audio_state,
                mic_state: &self.mic_state,
                audio_streams: &self.audio_streams,
                power_state: &self.power_state,
                display_info: &self.display_info,
                about_info: &self.about_info,
                disk_usage: self.disk_usage,
                installed_fonts: &self.installed_fonts,
                wallpaper_images: &self.wallpaper_images,
            };
            render_active_kcm(self.active_tab, &mut page, canvas, fonts, &view);
        }
        self.content_total_h = page.total_content_height();
        self.hits.extend(page.hits);

        // Mask top header & bottom status bar over any partially scrolled card
        canvas.fill_rect(Rect::new(sidebar_w, 0.0, w - sidebar_w, header_h), pal.bg_base);
        canvas.fill_rect(
            Rect::new(sidebar_w, viewport_bottom, w - sidebar_w, footer_h),
            pal.bg_surface,
        );

        // Right Content Header Breadcrumb (Windows 11 Settings large title + subtitle)
        canvas.draw_text(
            fonts,
            self.active_tab.title(en),
            content_x,
            18.0,
            23.0,
            FontKind::Bold,
            pal.fg_primary,
        );
        canvas.draw_text_clipped(
            fonts,
            self.active_tab.subtitle(en),
            content_x,
            48.0,
            12.0,
            FontKind::Regular,
            pal.fg_muted,
            Some(content_w - 20.0),
        );
        canvas.draw_line(
            content_x,
            header_h - 1.0,
            w - 24.0,
            header_h - 1.0,
            1.0,
            pal.border_subtle,
        );

        // Right Scrollbar Track & Thumb
        let view_h = (viewport_bottom - viewport_top).max(100.0);
        if self.content_total_h > view_h {
            let track_x = w - 12.0;
            let thumb_h = ((view_h / self.content_total_h) * view_h).clamp(28.0, view_h);
            let max_s = (self.content_total_h - view_h).max(1.0);
            let thumb_y =
                viewport_top + (self.content_scroll_y / max_s).clamp(0.0, 1.0) * (view_h - thumb_h);
            canvas.fill_rounded_rect(
                Rect::new(track_x, thumb_y, 5.0, thumb_h),
                2.5,
                pal.border_subtle,
            );
        }

        // --- 2. Left Windows 11 Navigation Rail ---
        canvas.fill_rect(Rect::new(0.0, 0.0, sidebar_w, h), pal.bg_surface);
        canvas.draw_line(sidebar_w, 0.0, sidebar_w, h, 1.0, pal.border_subtle);

        // User Profile Card at top-left
        let user_name = std::env::var("USER").unwrap_or_else(|_| "karsa".to_string());
        canvas.fill_circle(34.0, 32.0, 18.0, pal.bg_elevated);
        canvas.stroke_circle(34.0, 32.0, 18.0, 1.6, pal.accent);
        canvas.draw_text(
            fonts,
            "K",
            28.5,
            23.0,
            15.0,
            FontKind::Bold,
            pal.accent,
        );
        canvas.draw_text(
            fonts,
            &user_name,
            60.0,
            17.0,
            14.0,
            FontKind::Bold,
            pal.fg_primary,
        );
        canvas.draw_text(
            fonts,
            "KarsaOS Nusantara • Lokal",
            60.0,
            35.0,
            11.0,
            FontKind::Regular,
            pal.fg_muted,
        );

        // Sidebar Search Input Pill
        let sbox = Rect::new(14.0, 62.0, sidebar_w - 28.0, 34.0);
        let s_foc = self.focused_field == Some(TextFieldId::SidebarSearch);
        canvas.fill_rounded_rect(sbox, 7.0, pal.bg_base);
        canvas.stroke_rounded_rect(
            sbox,
            7.0,
            if s_foc { 1.6 } else { 1.0 },
            if s_foc { pal.accent } else { pal.border_subtle },
        );
        canvas.draw_icon_search(
            Rect::new(sbox.x + 10.0, sbox.y + 8.0, 16.0, 16.0),
            pal.fg_muted,
            pal.accent,
        );
        let stxt = if self.sidebar_query.is_empty() && !s_foc {
            if en {
                "Find a setting (17)..."
            } else {
                "Cari pengaturan (17)..."
            }
            .to_string()
        } else if s_foc {
            format!("{}|", self.sidebar_query)
        } else {
            self.sidebar_query.clone()
        };
        canvas.draw_text_clipped(
            fonts,
            &stxt,
            sbox.x + 32.0,
            sbox.y + 9.5,
            12.0,
            FontKind::Regular,
            if self.sidebar_query.is_empty() && !s_foc {
                pal.fg_muted
            } else {
                pal.fg_primary
            },
            Some(sbox.w - 42.0),
        );
        self.hits
            .push((HitAction::FocusField(TextFieldId::SidebarSearch), sbox));

        // 17 Module Navigation List
        let tabs = self.filtered_tabs();
        let list_top = 106.0f32;
        let list_bot = h - footer_h - 32.0;
        let row_h = 33.0f32;
        let max_vis = ((list_bot - list_top) / row_h).max(4.0) as usize;
        if self.sidebar_scroll > tabs.len().saturating_sub(max_vis) {
            self.sidebar_scroll = tabs.len().saturating_sub(max_vis);
        }

        for (vis_i, tab) in tabs
            .iter()
            .skip(self.sidebar_scroll)
            .take(max_vis)
            .enumerate()
        {
            let ry = list_top + (vis_i as f32) * row_h;
            let rr = Rect::new(10.0, ry, sidebar_w - 20.0, 30.0);
            let is_act = *tab == self.active_tab;
            if is_act {
                canvas.fill_rounded_rect(rr, 6.0, pal.bg_elevated);
                canvas.fill_rounded_rect(
                    Rect::new(rr.x + 2.0, rr.y + 7.0, 3.5, 16.0),
                    1.8,
                    pal.accent,
                );
            }
            canvas.draw_text(
                fonts,
                tab.badge(),
                rr.x + 12.0,
                rr.y + 7.5,
                12.5,
                FontKind::Bold,
                if is_act { pal.accent } else { pal.fg_muted },
            );
            canvas.draw_text_clipped(
                fonts,
                tab.title(en),
                rr.x + 36.0,
                rr.y + 7.5,
                12.5,
                if is_act {
                    FontKind::Bold
                } else {
                    FontKind::Regular
                },
                if is_act { pal.fg_primary } else { pal.fg_muted },
                Some(rr.w - 44.0),
            );
            self.hits.push((HitAction::SelectTab(*tab), rr));
        }

        // Sidebar scroll buttons when > max_vis items
        if tabs.len() > max_vis {
            let up_r = Rect::new(14.0, h - footer_h - 28.0, 118.0, 24.0);
            let dn_r = Rect::new(144.0, h - footer_h - 28.0, 118.0, 24.0);
            canvas.fill_rounded_rect(up_r, 5.0, pal.bg_elevated);
            canvas.fill_rounded_rect(dn_r, 5.0, pal.bg_elevated);
            canvas.draw_text(
                fonts,
                "▲ Atas",
                up_r.x + 36.0,
                up_r.y + 5.5,
                11.0,
                FontKind::Bold,
                pal.fg_primary,
            );
            canvas.draw_text(
                fonts,
                "▼ Bawah ({}/17)".replace("{}", &format!("{}", (self.sidebar_scroll + max_vis).min(tabs.len()))).as_str(),
                dn_r.x + 14.0,
                dn_r.y + 5.5,
                11.0,
                FontKind::Bold,
                pal.accent,
            );
            self.hits.push((HitAction::SidebarScrollDelta(-3), up_r));
            self.hits.push((HitAction::SidebarScrollDelta(3), dn_r));
        }

        // --- 3. Bottom Status Footer ---
        canvas.draw_line(0.0, viewport_bottom, w, viewport_bottom, 1.0, pal.border_subtle);
        canvas.draw_text_clipped(
            fonts,
            &format!("●  {}", self.status_msg),
            16.0,
            viewport_bottom + 9.5,
            11.5,
            FontKind::Bold,
            pal.accent,
            Some(w - 32.0),
        );
    }
}

fn parse_initial_tab() -> KcmId {
    let args: Vec<String> = std::env::args().collect();
    for i in 0..args.len() {
        if args[i] == "--tab" {
            if let Some(val) = args.get(i + 1) {
                return KcmId::from_arg(val);
            }
        }
    }
    KcmId::MouseTouchpad
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let tab = parse_initial_tab();
    run_karsa_app(KarsaSettingsApp::new(tab))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_17_kcm_modules_registered() {
        assert_eq!(KcmId::ALL.len(), 17);
        assert_eq!(KcmId::from_arg("mouse"), KcmId::MouseTouchpad);
        assert_eq!(KcmId::from_arg("keyboard"), KcmId::Keyboard);
        assert_eq!(KcmId::from_arg("sound"), KcmId::Sound);
        assert_eq!(KcmId::from_arg("display"), KcmId::DisplayMonitor);
        assert_eq!(KcmId::from_arg("a11y"), KcmId::Accessibility);
        assert_eq!(KcmId::from_arg("bluetooth"), KcmId::Bluetooth);
        assert_eq!(KcmId::from_arg("network"), KcmId::WifiInternet);
        assert_eq!(KcmId::from_arg("wallpaper"), KcmId::Wallpaper);
        assert_eq!(KcmId::from_arg("fonts"), KcmId::TextFont);
        assert_eq!(KcmId::from_arg("notifications"), KcmId::Notifications);
        assert_eq!(KcmId::from_arg("wm"), KcmId::WindowManagement);
        assert_eq!(KcmId::from_arg("lockscreen"), KcmId::LockScreen);
        assert_eq!(KcmId::from_arg("permissions"), KcmId::AppPermissions);
        assert_eq!(KcmId::from_arg("region"), KcmId::RegionLanguage);
        assert_eq!(KcmId::from_arg("datetime"), KcmId::DateTime);
        assert_eq!(KcmId::from_arg("about"), KcmId::AboutSystem);
        assert_eq!(KcmId::from_arg("power"), KcmId::PowerManagement);

        for kcm in KcmId::ALL {
            assert!(!kcm.title(false).is_empty());
            assert!(!kcm.title(true).is_empty());
            assert!(!kcm.subtitle(false).is_empty());
        }
    }
}
