pub mod kde_sync;
pub mod sysctl;

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutMode {
    Tiling,
    Floating,
}

impl Default for LayoutMode {
    fn default() -> Self {
        Self::Floating
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelPosition {
    Bottom,
    Top,
}

impl Default for PanelPosition {
    fn default() -> Self {
        Self::Bottom
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct KarsaConfig {
    // 1. Mouse & Touchpad
    pub mouse_primary_right: bool,
    pub pointer_speed: f32,
    pub natural_scroll: bool,
    pub tap_to_click: bool,
    pub two_finger_scroll: bool,
    pub touchpad_dwt: bool,
    pub cursor_size: u8,

    // 2. Keyboard
    pub kb_layout: String,
    pub kb_secondary_layout: String,
    pub kb_repeat_delay_ms: u16,
    pub kb_repeat_rate: u8,
    pub osd_caps_num_lock: bool,

    // 3. Sound
    pub mic_volume_pct: u8,
    pub mic_muted: bool,
    pub sound_notif_chime: bool,

    // 4. Display & Monitor
    pub preferred_resolution: String,
    pub ui_scale_pct: u16,
    pub display_orientation: String,
    pub brightness_pct: u8,
    pub night_light: bool,
    pub night_light_strength: u8,

    // 5. Aksesibilitas
    pub high_contrast: bool,
    pub text_scale_pct: u16,
    pub screen_zoom: f32,
    pub sticky_keys: bool,
    pub slow_keys: bool,
    pub visual_bell: bool,
    pub reduce_transparency: bool,
    pub reduce_motion: bool,

    // 6. Bluetooth
    pub bt_auto_accept: bool,

    // 7. Wi-Fi & Internet
    pub airplane_mode: bool,
    pub hotspot_ssid: String,
    pub hotspot_password: String,
    pub hotspot_band: String,
    pub custom_dns: String,

    // 8. Wallpaper & Personalization
    pub theme_preset: String,
    pub wallpaper_style: String,
    pub wallpaper_image_path: String,
    pub mica_transparency: bool,
    pub show_desktop_widgets: bool,

    // 9. Teks & Font
    pub ui_font_name: String,
    pub mono_font_name: String,
    pub font_size_base: u8,
    pub font_antialias: bool,
    pub font_hinting: String,

    // 10. Notifikasi
    pub notifications_enabled: bool,
    pub dnd_mode: bool,
    pub dnd_on_lock: bool,
    pub dnd_on_fullscreen: bool,
    pub show_notif_on_lock: bool,
    pub notif_app_dolphin: bool,
    pub notif_app_kate: bool,
    pub notif_app_konsole: bool,
    pub notif_app_system: bool,

    // 11. Pengelolaan Jendela & Taskbar
    pub default_layout: LayoutMode,
    pub snap_windows: bool,
    pub snap_flyout_hover: bool,
    pub corner_radius: u8,
    pub window_gap: i32,
    pub master_ratio: f32,
    pub focus_follows_mouse: bool,
    pub panel_position: PanelPosition,
    pub panel_floating: bool,
    pub panel_height: i32,
    pub taskbar_alignment: String,

    // 12. Penguncian Layar
    pub lock_wallpaper_style: String,
    pub lock_timeout_mins: u16,
    pub lock_require_password: bool,
    pub lock_show_clock: bool,
    pub lock_show_status: bool,

    // 13. Perizinan Aplikasi
    pub perm_camera: bool,
    pub perm_microphone: bool,
    pub perm_screencapture: bool,
    pub perm_location: bool,
    pub perm_background_apps: bool,

    // 14. Wilayah & Bahasa
    pub display_language: String,
    pub region_format: String,

    // 15. Tanggal & Waktu
    pub ntp_auto_time: bool,
    pub clock_24h: bool,
    pub timezone: String,
    pub extra_calendar: String,

    // 17. Pengelolaan Daya
    pub power_profile: String,
    pub screen_off_mins: u16,
    pub sleep_mins: u16,
    pub lid_close_action: String,
}

impl Default for KarsaConfig {
    fn default() -> Self {
        Self {
            mouse_primary_right: false,
            pointer_speed: 0.0,
            natural_scroll: false,
            tap_to_click: true,
            two_finger_scroll: true,
            touchpad_dwt: true,
            cursor_size: 24,

            kb_layout: "us".to_string(),
            kb_secondary_layout: "id".to_string(),
            kb_repeat_delay_ms: 250,
            kb_repeat_rate: 35,
            osd_caps_num_lock: true,

            mic_volume_pct: 80,
            mic_muted: false,
            sound_notif_chime: true,

            preferred_resolution: "auto".to_string(),
            ui_scale_pct: 100,
            display_orientation: "landscape".to_string(),
            brightness_pct: 100,
            night_light: false,
            night_light_strength: 45,

            high_contrast: false,
            text_scale_pct: 100,
            screen_zoom: 1.0,
            sticky_keys: false,
            slow_keys: false,
            visual_bell: false,
            reduce_transparency: false,
            reduce_motion: false,

            bt_auto_accept: false,

            airplane_mode: false,
            hotspot_ssid: "KarsaOS-Hotspot".to_string(),
            hotspot_password: "karsaos123".to_string(),
            hotspot_band: "bg".to_string(),
            custom_dns: "auto".to_string(),

            theme_preset: "win11_dark".to_string(),
            wallpaper_style: "win11_bloom".to_string(),
            wallpaper_image_path: String::new(),
            mica_transparency: true,
            show_desktop_widgets: false,

            ui_font_name: "DejaVu Sans".to_string(),
            mono_font_name: "DejaVu Sans Mono".to_string(),
            font_size_base: 11,
            font_antialias: true,
            font_hinting: "slight".to_string(),

            notifications_enabled: true,
            dnd_mode: false,
            dnd_on_lock: true,
            dnd_on_fullscreen: true,
            show_notif_on_lock: false,
            notif_app_dolphin: true,
            notif_app_kate: true,
            notif_app_konsole: true,
            notif_app_system: true,

            default_layout: LayoutMode::Floating,
            snap_windows: true,
            snap_flyout_hover: true,
            corner_radius: 10,
            window_gap: 10,
            master_ratio: 0.55,
            focus_follows_mouse: false,
            panel_position: PanelPosition::Bottom,
            panel_floating: false,
            panel_height: 48,
            taskbar_alignment: "center".to_string(),

            lock_wallpaper_style: "win11_bloom".to_string(),
            lock_timeout_mins: 10,
            lock_require_password: true,
            lock_show_clock: true,
            lock_show_status: true,

            perm_camera: true,
            perm_microphone: true,
            perm_screencapture: true,
            perm_location: false,
            perm_background_apps: true,

            display_language: "id".to_string(),
            region_format: "id_ID.UTF-8".to_string(),

            ntp_auto_time: true,
            clock_24h: true,
            timezone: "Asia/Jakarta".to_string(),
            extra_calendar: "jawa".to_string(),

            power_profile: "balanced".to_string(),
            screen_off_mins: 10,
            sleep_mins: 30,
            lid_close_action: "suspend".to_string(),
        }
    }
}

impl KarsaConfig {
    pub fn config_dir() -> PathBuf {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("karsa");
            }
        }
        let home = std::env::var("HOME").unwrap_or_else(|_| "/home/karsa".to_string());
        PathBuf::from(home).join(".config").join("karsa")
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join("theme.toml")
    }

    pub fn is_en(&self) -> bool {
        self.display_language == "en"
    }

    pub fn sanitized(mut self) -> Self {
        self.pointer_speed = self.pointer_speed.clamp(-1.0, 1.0);
        if !matches!(self.cursor_size, 24 | 32 | 40) {
            self.cursor_size = 24;
        }
        if !matches!(self.kb_layout.as_str(), "us" | "id" | "gb" | "de") {
            self.kb_layout = "us".to_string();
        }
        if !matches!(self.kb_secondary_layout.as_str(), "id" | "us" | "none") {
            self.kb_secondary_layout = "id".to_string();
        }
        self.kb_repeat_delay_ms = self.kb_repeat_delay_ms.clamp(150, 600);
        self.kb_repeat_rate = self.kb_repeat_rate.clamp(15, 60);
        self.mic_volume_pct = self.mic_volume_pct.min(100);
        if !matches!(self.ui_scale_pct, 100 | 125 | 150) {
            self.ui_scale_pct = 100;
        }
        if !matches!(
            self.display_orientation.as_str(),
            "landscape" | "portrait" | "inverted"
        ) {
            self.display_orientation = "landscape".to_string();
        }
        self.brightness_pct = self.brightness_pct.clamp(25, 100);
        self.night_light_strength = self.night_light_strength.clamp(10, 100);
        self.text_scale_pct = self.text_scale_pct.clamp(100, 175);
        self.screen_zoom = self.screen_zoom.clamp(1.0, 2.0);
        self.window_gap = self.window_gap.clamp(0, 40);
        self.master_ratio = self.master_ratio.clamp(0.30, 0.70);
        self.corner_radius = self.corner_radius.min(18);
        self.panel_height = self.panel_height.clamp(40, 56);
        if !matches!(self.taskbar_alignment.as_str(), "center" | "left") {
            self.taskbar_alignment = "center".to_string();
        }
        if !matches!(
            self.wallpaper_style.as_str(),
            "win11_bloom"
                | "nusantara"
                | "aurora"
                | "geometric"
                | "horizon"
                | "waves"
                | "solid"
                | "image"
        ) {
            self.wallpaper_style = "win11_bloom".to_string();
        }
        if !matches!(
            self.lock_wallpaper_style.as_str(),
            "win11_bloom" | "nusantara" | "aurora" | "geometric" | "horizon" | "waves" | "solid"
        ) {
            self.lock_wallpaper_style = "win11_bloom".to_string();
        }
        self.font_size_base = self.font_size_base.clamp(9, 16);
        if !matches!(
            self.font_hinting.as_str(),
            "none" | "slight" | "medium" | "full"
        ) {
            self.font_hinting = "slight".to_string();
        }
        if self.ui_font_name.trim().is_empty() {
            self.ui_font_name = "DejaVu Sans".to_string();
        }
        if self.mono_font_name.trim().is_empty() {
            self.mono_font_name = "DejaVu Sans Mono".to_string();
        }
        if !matches!(
            self.power_profile.as_str(),
            "balanced" | "powersaver" | "performance"
        ) {
            self.power_profile = "balanced".to_string();
        }
        if !matches!(
            self.lid_close_action.as_str(),
            "suspend" | "lock" | "nothing"
        ) {
            self.lid_close_action = "suspend".to_string();
        }
        if self.hotspot_band != "a" {
            self.hotspot_band = "bg".to_string();
        }
        if self.hotspot_ssid.trim().is_empty() {
            self.hotspot_ssid = "KarsaOS-Hotspot".to_string();
        }
        if self.hotspot_password.len() < 8 {
            self.hotspot_password = "karsaos123".to_string();
        }
        if !matches!(self.display_language.as_str(), "id" | "en") {
            self.display_language = "id".to_string();
        }
        if !matches!(self.region_format.as_str(), "id_ID.UTF-8" | "en_US.UTF-8") {
            self.region_format = "id_ID.UTF-8".to_string();
        }
        if !matches!(self.extra_calendar.as_str(), "jawa" | "none") {
            self.extra_calendar = "jawa".to_string();
        }
        if self.timezone.trim().is_empty() {
            self.timezone = "Asia/Jakarta".to_string();
        }
        if self.preferred_resolution.trim().is_empty() {
            self.preferred_resolution = "auto".to_string();
        }
        if self.custom_dns.trim().is_empty() {
            self.custom_dns = "auto".to_string();
        }
        self.lock_timeout_mins = self.lock_timeout_mins.min(120);
        self.screen_off_mins = self.screen_off_mins.min(120);
        self.sleep_mins = self.sleep_mins.min(240);
        self
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str::<Self>(&text).unwrap_or_default().sanitized(),
            Err(_) => Self::default(),
        }
    }

    pub fn load_from_home(home: &std::path::Path) -> Self {
        let path = home.join(".config/karsa/theme.toml");
        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str::<Self>(&text).unwrap_or_default().sanitized(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let dir = Self::config_dir();
        fs::create_dir_all(&dir)?;
        let clean = self.clone().sanitized();
        let body = toml::to_string_pretty(&clean)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = dir.join("theme.toml.tmp");
        fs::write(&tmp, body)?;
        fs::rename(tmp, Self::config_path())?;
        let _ = kde_sync::sync_kde_and_shell_configs(&clean);
        Ok(())
    }

    pub fn palette(&self) -> ThemePalette {
        if self.high_contrast {
            ThemePalette::from_preset("high_contrast")
        } else {
            ThemePalette::from_preset(&self.theme_preset)
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub id: &'static str,
    pub label: &'static str,
    pub is_light: bool,
    pub bg_base: [u8; 4],
    pub bg_surface: [u8; 4],
    pub bg_elevated: [u8; 4],
    pub border_subtle: [u8; 4],
    pub fg_primary: [u8; 4],
    pub fg_muted: [u8; 4],
    pub accent: [u8; 4],
    pub accent_glow: [u8; 4],
    pub danger: [u8; 4],
    pub warning: [u8; 4],
    pub success: [u8; 4],
    pub wallpaper_top: [u8; 4],
    pub wallpaper_bottom: [u8; 4],
}

impl ThemePalette {
    pub const ALL_IDS: &'static [&'static str] = &[
        "win11_dark",
        "win11_light",
        "nusantara_emerald",
        "midnight_cyan",
        "solaris_amber",
        "sakura_crimson",
        "nord_frost",
        "breeze_light",
        "high_contrast",
    ];

    pub const WALLPAPER_STYLES: &'static [(&'static str, &'static str)] = &[
        ("win11_bloom", "Windows 11 Bloom"),
        ("nusantara", "Batik Nusantara Modern"),
        ("aurora", "Aurora Mica"),
        ("waves", "Gelombang Sinyal"),
        ("geometric", "Geometrik Karsa"),
        ("horizon", "Horizon Malam"),
        ("solid", "Warna Solid"),
        ("image", "Gambar PNG Kustom"),
    ];

    pub fn from_preset(id: &str) -> Self {
        match id {
            "win11_light" => Self {
                id: "win11_light",
                label: "Windows 11 Light (Mica)",
                is_light: true,
                bg_base: [243, 243, 243, 255],
                bg_surface: [251, 251, 251, 246],
                bg_elevated: [255, 255, 255, 252],
                border_subtle: [216, 220, 228, 255],
                fg_primary: [24, 26, 31, 255],
                fg_muted: [95, 102, 114, 255],
                accent: [0, 103, 192, 255],
                accent_glow: [24, 132, 224, 255],
                danger: [196, 43, 28, 255],
                warning: [188, 107, 10, 255],
                success: [15, 123, 15, 255],
                wallpaper_top: [216, 234, 252, 255],
                wallpaper_bottom: [164, 206, 248, 255],
            },
            "high_contrast" => Self {
                id: "high_contrast",
                label: "Kontras Tinggi (A11y)",
                is_light: false,
                bg_base: [0, 0, 0, 255],
                bg_surface: [10, 10, 10, 255],
                bg_elevated: [22, 22, 22, 255],
                border_subtle: [255, 255, 255, 255],
                fg_primary: [255, 255, 255, 255],
                fg_muted: [255, 240, 128, 255],
                accent: [26, 235, 255, 255],
                accent_glow: [255, 255, 0, 255],
                danger: [255, 96, 96, 255],
                warning: [255, 230, 0, 255],
                success: [64, 255, 128, 255],
                wallpaper_top: [0, 0, 0, 255],
                wallpaper_bottom: [8, 8, 16, 255],
            },
            "nusantara_emerald" => Self {
                id: "nusantara_emerald",
                label: "Nusantara Emerald",
                is_light: false,
                bg_base: [13, 21, 20, 255],
                bg_surface: [20, 32, 30, 245],
                bg_elevated: [28, 46, 42, 250],
                border_subtle: [46, 78, 70, 255],
                fg_primary: [236, 248, 243, 255],
                fg_muted: [150, 182, 172, 255],
                accent: [16, 185, 129, 255],
                accent_glow: [52, 211, 153, 255],
                danger: [239, 68, 68, 255],
                warning: [245, 158, 11, 255],
                success: [34, 197, 94, 255],
                wallpaper_top: [8, 22, 24, 255],
                wallpaper_bottom: [14, 48, 40, 255],
            },
            "solaris_amber" => Self {
                id: "solaris_amber",
                label: "Solaris Amber",
                is_light: false,
                bg_base: [18, 15, 13, 255],
                bg_surface: [29, 24, 20, 245],
                bg_elevated: [43, 35, 29, 250],
                border_subtle: [78, 62, 48, 255],
                fg_primary: [250, 244, 236, 255],
                fg_muted: [184, 165, 146, 255],
                accent: [245, 158, 11, 255],
                accent_glow: [251, 191, 36, 255],
                danger: [239, 68, 68, 255],
                warning: [251, 146, 60, 255],
                success: [74, 222, 128, 255],
                wallpaper_top: [22, 15, 12, 255],
                wallpaper_bottom: [52, 30, 14, 255],
            },
            "sakura_crimson" => Self {
                id: "sakura_crimson",
                label: "Sakura Crimson",
                is_light: false,
                bg_base: [18, 14, 20, 255],
                bg_surface: [28, 22, 32, 245],
                bg_elevated: [41, 31, 47, 250],
                border_subtle: [74, 54, 84, 255],
                fg_primary: [248, 240, 248, 255],
                fg_muted: [176, 152, 184, 255],
                accent: [244, 63, 94, 255],
                accent_glow: [251, 113, 133, 255],
                danger: [220, 38, 38, 255],
                warning: [250, 204, 21, 255],
                success: [52, 211, 153, 255],
                wallpaper_top: [20, 12, 26, 255],
                wallpaper_bottom: [52, 18, 38, 255],
            },
            "breeze_light" => Self {
                id: "breeze_light",
                label: "Breeze Daylight",
                is_light: true,
                bg_base: [239, 242, 247, 255],
                bg_surface: [250, 251, 253, 246],
                bg_elevated: [226, 232, 240, 250],
                border_subtle: [194, 205, 220, 255],
                fg_primary: [28, 36, 48, 255],
                fg_muted: [94, 108, 128, 255],
                accent: [29, 153, 243, 255],
                accent_glow: [56, 189, 248, 255],
                danger: [220, 38, 38, 255],
                warning: [217, 119, 6, 255],
                success: [22, 163, 74, 255],
                wallpaper_top: [214, 232, 248, 255],
                wallpaper_bottom: [168, 204, 238, 255],
            },
            "nord_frost" => Self {
                id: "nord_frost",
                label: "Nord Frost Mica",
                is_light: false,
                bg_base: [40, 46, 58, 255],
                bg_surface: [52, 59, 74, 245],
                bg_elevated: [63, 72, 90, 250],
                border_subtle: [88, 102, 126, 255],
                fg_primary: [236, 239, 244, 255],
                fg_muted: [176, 188, 206, 255],
                accent: [136, 192, 208, 255],
                accent_glow: [143, 188, 187, 255],
                danger: [191, 97, 106, 255],
                warning: [235, 203, 139, 255],
                success: [163, 190, 140, 255],
                wallpaper_top: [34, 40, 52, 255],
                wallpaper_bottom: [60, 80, 106, 255],
            },
            "midnight_cyan" => Self {
                id: "midnight_cyan",
                label: "Midnight Cyan",
                is_light: false,
                bg_base: [11, 15, 23, 255],
                bg_surface: [17, 24, 38, 245],
                bg_elevated: [26, 36, 56, 250],
                border_subtle: [46, 64, 96, 255],
                fg_primary: [236, 242, 252, 255],
                fg_muted: [145, 163, 192, 255],
                accent: [6, 182, 212, 255],
                accent_glow: [56, 189, 248, 255],
                danger: [239, 68, 68, 255],
                warning: [245, 158, 11, 255],
                success: [34, 197, 94, 255],
                wallpaper_top: [9, 14, 28, 255],
                wallpaper_bottom: [14, 38, 62, 255],
            },
            _ => Self {
                id: "win11_dark",
                label: "Windows 11 Dark (Mica)",
                is_light: false,
                bg_base: [26, 28, 34, 255],
                bg_surface: [34, 37, 45, 244],
                bg_elevated: [45, 49, 60, 250],
                border_subtle: [66, 72, 88, 255],
                fg_primary: [245, 247, 250, 255],
                fg_muted: [164, 172, 186, 255],
                accent: [96, 205, 255, 255],
                accent_glow: [0, 120, 212, 255],
                danger: [255, 99, 97, 255],
                warning: [252, 200, 66, 255],
                success: [108, 203, 95, 255],
                wallpaper_top: [10, 18, 42, 255],
                wallpaper_bottom: [14, 48, 98, 255],
            },
        }
    }

    pub fn contrast_on_accent(&self) -> [u8; 4] {
        if self.is_light {
            [255, 255, 255, 255]
        } else {
            [10, 14, 20, 255]
        }
    }
}

pub struct ConfigWatcher {
    path: PathBuf,
    last_check: Instant,
    last_modified: Option<SystemTime>,
}

impl ConfigWatcher {
    pub fn new() -> Self {
        let path = KarsaConfig::config_path();
        let last_modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
        Self {
            path,
            last_check: Instant::now(),
            last_modified,
        }
    }

    pub fn poll(&mut self) -> Option<KarsaConfig> {
        if self.last_check.elapsed() < Duration::from_millis(750) {
            return None;
        }
        self.last_check = Instant::now();
        let modified = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        if modified != self.last_modified && modified.is_some() {
            self.last_modified = modified;
            return Some(KarsaConfig::load());
        }
        None
    }
}

impl Default for ConfigWatcher {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone)]
pub struct NotificationItem {
    pub id: u64,
    pub category: String,
    pub title: String,
    pub body: String,
    pub time_str: String,
}

pub fn notify_log_path() -> PathBuf {
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") {
        if !rt.is_empty() {
            return PathBuf::from(rt).join("karsa-notify.log");
        }
    }
    PathBuf::from("/tmp/karsa-notify.log")
}

pub fn push_notification(category: &str, title: &str, body: &str) {
    let (h, m, _, _) = local_time_hms();
    let time_str = format!("{h:02}:{m:02}");
    let clean = |s: &str| s.replace(['\n', '\r', '|'], " ");
    let line = format!(
        "{}|{}|{}|{}\n",
        time_str,
        clean(category),
        clean(title),
        clean(body)
    );
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(notify_log_path())
    {
        let _ = f.write_all(line.as_bytes());
    }
}

pub fn read_notifications_since(last_line: usize) -> (usize, Vec<NotificationItem>) {
    let Ok(text) = fs::read_to_string(notify_log_path()) else {
        return (last_line, Vec::new());
    };
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= last_line {
        return (lines.len(), Vec::new());
    }
    let mut out = Vec::new();
    for (idx, line) in lines.iter().enumerate().skip(last_line) {
        let parts: Vec<&str> = line.splitn(4, '|').collect();
        if parts.len() == 4 {
            out.push(NotificationItem {
                id: idx as u64 + 1,
                time_str: parts[0].to_string(),
                category: parts[1].to_string(),
                title: parts[2].to_string(),
                body: parts[3].to_string(),
            });
        }
    }
    (lines.len(), out)
}

pub fn clear_notifications() {
    let _ = fs::write(notify_log_path(), "");
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CpuSample {
    pub idle: u64,
    pub total: u64,
}

pub fn read_cpu_sample() -> Option<CpuSample> {
    let content = fs::read_to_string("/proc/stat").ok()?;
    parse_cpu_sample(&content)
}

pub fn parse_cpu_sample(proc_stat: &str) -> Option<CpuSample> {
    let line = proc_stat.lines().find(|l| l.starts_with("cpu "))?;
    let mut nums = line
        .split_whitespace()
        .skip(1)
        .filter_map(|s| s.parse::<u64>().ok());
    let user = nums.next()?;
    let nice = nums.next()?;
    let system = nums.next()?;
    let idle = nums.next()?;
    let iowait = nums.next().unwrap_or(0);
    let irq = nums.next().unwrap_or(0);
    let softirq = nums.next().unwrap_or(0);
    let steal = nums.next().unwrap_or(0);
    let idle_all = idle + iowait;
    let total = user + nice + system + idle_all + irq + softirq + steal;
    Some(CpuSample {
        idle: idle_all,
        total,
    })
}

pub fn cpu_usage_percent(prev: CpuSample, curr: CpuSample) -> f32 {
    let dt = curr.total.saturating_sub(prev.total);
    let di = curr.idle.saturating_sub(prev.idle);
    if dt == 0 {
        return 0.0;
    }
    ((dt.saturating_sub(di)) as f32 / dt as f32) * 100.0
}

pub fn read_mem_mib() -> (u64, u64) {
    match fs::read_to_string("/proc/meminfo") {
        Ok(s) => parse_meminfo_mib(&s),
        Err(_) => (0, 0),
    }
}

pub fn parse_meminfo_mib(meminfo: &str) -> (u64, u64) {
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    for line in meminfo.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
        }
    }
    let used_kb = total_kb.saturating_sub(avail_kb);
    (used_kb / 1024, total_kb / 1024)
}

pub fn uptime_formatted() -> String {
    let secs = fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|n| n.parse::<f64>().ok()))
        .unwrap_or(0.0) as u64;
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}j {m:02}m {s:02}d")
    } else {
        format!("{m}m {s:02}d")
    }
}

pub fn os_pretty_name() -> String {
    if let Ok(content) = fs::read_to_string("/etc/os-release") {
        for line in content.lines() {
            if let Some(val) = line.strip_prefix("PRETTY_NAME=") {
                return val.trim_matches('"').to_string();
            }
        }
    }
    "KarsaOS 1.0 (Nusantara)".to_string()
}

pub fn kernel_release() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "unknown".to_string())
}

pub fn hypervisor_name() -> String {
    let product = fs::read_to_string("/sys/class/dmi/id/product_name")
        .unwrap_or_default()
        .trim()
        .to_string();
    let vendor = fs::read_to_string("/sys/class/dmi/id/sys_vendor")
        .unwrap_or_default()
        .trim()
        .to_string();
    if !product.is_empty() {
        if !vendor.is_empty() && !product.to_lowercase().contains(&vendor.to_lowercase()) {
            format!("{vendor} ({product})")
        } else {
            product
        }
    } else if !vendor.is_empty() {
        vendor
    } else {
        "Perangkat Fisik / Virtual".to_string()
    }
}

pub fn cpu_count() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
}

pub fn local_time_hms() -> (u32, u32, u32, String) {
    unsafe {
        let now = libc_time_now();
        let mut tm = std::mem::zeroed::<Tm>();
        localtime_r(&now, &mut tm);
        let days = ["Min", "Sen", "Sel", "Rab", "Kam", "Jum", "Sab"];
        let months = [
            "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
        ];
        let d_name = days.get(tm.tm_wday as usize).copied().unwrap_or("Hari");
        let m_name = months.get(tm.tm_mon as usize).copied().unwrap_or("Bln");
        let date_str = format!("{} {:02} {} {}", d_name, tm.tm_mday, m_name, tm.tm_year + 1900);
        (
            tm.tm_hour as u32,
            tm.tm_min as u32,
            tm.tm_sec as u32,
            date_str,
        )
    }
}

pub fn format_clock_hm(hour: u32, min: u32, clock_24h: bool) -> String {
    if clock_24h {
        format!("{hour:02}:{min:02}")
    } else {
        let suffix = if hour >= 12 { "PM" } else { "AM" };
        let h12 = match hour % 12 {
            0 => 12,
            v => v,
        };
        format!("{h12}:{min:02} {suffix}")
    }
}

pub fn local_date_parts() -> (i32, u32, u32) {
    unsafe {
        let now = libc_time_now();
        let mut tm = std::mem::zeroed::<Tm>();
        localtime_r(&now, &mut tm);
        (
            tm.tm_year + 1900,
            (tm.tm_mon + 1).max(1) as u32,
            tm.tm_mday.max(1) as u32,
        )
    }
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Sakamoto's algorithm: returns 0 = Sunday, 1 = Monday, ..., 6 = Saturday.
pub fn weekday_sun0(year: i32, month: u32, day: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let mut y = year;
    if month < 3 {
        y -= 1;
    }
    let m_idx = (month.clamp(1, 12) - 1) as usize;
    let w = (y + y / 4 - y / 100 + y / 400 + T[m_idx] + day as i32) % 7;
    w.rem_euclid(7) as u32
}

/// Howard Hinnant civil-to-days algorithm (days relative to 1970-01-01).
pub fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let mut y = year as i64;
    let m = month.clamp(1, 12) as i64;
    let d = day.clamp(1, 31) as i64;
    if m <= 2 {
        y -= 1;
    }
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Javanese 5-day Pasaran cycle (Legi, Pahing, Pon, Wage, Kliwon).
/// Anchored so 1945-08-17 = Jumat Legi and 1970-01-01 = Kamis Wage.
pub fn pasaran_jawa_name(year: i32, month: u32, day: u32) -> &'static str {
    const PASARAN: [&str; 5] = ["Legi", "Pahing", "Pon", "Wage", "Kliwon"];
    let idx = (days_from_civil(year, month, day) + 3).rem_euclid(5) as usize;
    PASARAN[idx]
}

pub fn month_name_id(month: u32) -> &'static str {
    month_name_localized(month, "id")
}

pub fn month_name_localized(month: u32, lang: &str) -> &'static str {
    if lang == "en" {
        match month {
            1 => "January",
            2 => "February",
            3 => "March",
            4 => "April",
            5 => "May",
            6 => "June",
            7 => "July",
            8 => "August",
            9 => "September",
            10 => "October",
            11 => "November",
            12 => "December",
            _ => "Month",
        }
    } else {
        match month {
            1 => "Januari",
            2 => "Februari",
            3 => "Maret",
            4 => "April",
            5 => "Mei",
            6 => "Juni",
            7 => "Juli",
            8 => "Agustus",
            9 => "September",
            10 => "Oktober",
            11 => "November",
            12 => "Desember",
            _ => "Bulan",
        }
    }
}

pub fn weekday_name_localized(wday_sun0: u32, lang: &str) -> &'static str {
    if lang == "en" {
        match wday_sun0 % 7 {
            0 => "Sunday",
            1 => "Monday",
            2 => "Tuesday",
            3 => "Wednesday",
            4 => "Thursday",
            5 => "Friday",
            _ => "Saturday",
        }
    } else {
        match wday_sun0 % 7 {
            0 => "Minggu",
            1 => "Senin",
            2 => "Selasa",
            3 => "Rabu",
            4 => "Kamis",
            5 => "Jumat",
            _ => "Sabtu",
        }
    }
}

/// Returns `(year, month, days_in_month, first_weekday_sun0, today_day_or_0)`.
pub fn local_calendar_month(year: i32, month: u32) -> (i32, u32, u32, u32, u32) {
    let m = month.clamp(1, 12);
    let dim = days_in_month(year, m);
    let first = weekday_sun0(year, m, 1);
    let (ty, tm, td) = local_date_parts();
    let today = if ty == year && tm == m { td } else { 0 };
    (year, m, dim, first, today)
}

#[repr(C)]
struct Tm {
    tm_sec: i32,
    tm_min: i32,
    tm_hour: i32,
    tm_mday: i32,
    tm_mon: i32,
    tm_year: i32,
    tm_wday: i32,
    tm_yday: i32,
    tm_isdst: i32,
    tm_gmtoff: i64,
    tm_zone: *const i8,
}

extern "C" {
    fn time(tloc: *mut i64) -> i64;
    fn localtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm;
}

unsafe fn libc_time_now() -> i64 {
    time(std::ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_roundtrip() {
        let mut cfg = KarsaConfig::default();
        cfg.theme_preset = "win11_light".to_string();
        cfg.wallpaper_style = "nusantara".to_string();
        cfg.pointer_speed = 0.25;
        cfg.mouse_primary_right = true;
        cfg.kb_layout = "id".to_string();
        cfg.ui_scale_pct = 125;
        cfg.corner_radius = 12;
        cfg.clock_24h = false;
        let toml_str = toml::to_string_pretty(&cfg).unwrap();
        let parsed: KarsaConfig = toml::from_str::<KarsaConfig>(&toml_str)
            .unwrap()
            .sanitized();
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn test_palette_presets() {
        for id in ThemePalette::ALL_IDS {
            let p = ThemePalette::from_preset(id);
            assert_eq!(p.id, *id);
        }
        assert!(ThemePalette::from_preset("win11_light").is_light);
        assert!(ThemePalette::from_preset("breeze_light").is_light);
        let fallback = ThemePalette::from_preset("nonexistent");
        assert_eq!(fallback.id, "win11_dark");

        let mut hc_cfg = KarsaConfig::default();
        hc_cfg.high_contrast = true;
        assert_eq!(hc_cfg.palette().id, "high_contrast");
    }

    #[test]
    fn test_parse_meminfo_and_cpu() {
        let mem =
            "MemTotal:       4096000 kB\nMemFree:        1000000 kB\nMemAvailable:   2048000 kB\n";
        assert_eq!(parse_meminfo_mib(mem), (2000, 4000));

        let stat1 = "cpu  100 0 50 850 0 0 0 0 0 0\n";
        let stat2 = "cpu  150 0 100 900 0 0 0 0 0 0\n";
        let s1 = parse_cpu_sample(stat1).unwrap();
        let s2 = parse_cpu_sample(stat2).unwrap();
        let pct = cpu_usage_percent(s1, s2);
        assert!((pct - 66.6666).abs() < 0.2);
    }

    #[test]
    fn test_calendar_and_pasaran_jawa() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(weekday_sun0(2024, 2, 1), 4);
        assert_eq!(days_in_month(2026, 12), 31);
        assert_eq!(weekday_sun0(2026, 12, 1), 2);

        // Proklamasi RI: 17 Agustus 1945 = Jumat (5) Legi
        assert_eq!(weekday_sun0(1945, 8, 17), 5);
        assert_eq!(pasaran_jawa_name(1945, 8, 17), "Legi");
        // Unix Epoch: 1 Januari 1970 = Kamis (4) Wage
        assert_eq!(weekday_sun0(1970, 1, 1), 4);
        assert_eq!(pasaran_jawa_name(1970, 1, 1), "Wage");

        assert_eq!(format_clock_hm(14, 5, true), "14:05");
        assert_eq!(format_clock_hm(14, 5, false), "2:05 PM");
        assert_eq!(format_clock_hm(0, 30, false), "12:30 AM");
    }

    #[test]
    fn test_kde_sync_in_temp_home() {
        let tmp_home = std::env::temp_dir().join("karsa_kde_sync_test");
        let _ = fs::remove_dir_all(&tmp_home);
        let mut cfg = KarsaConfig::default();
        cfg.mouse_primary_right = true;
        kde_sync::sync_kde_and_shell_configs_in_home(&cfg, &tmp_home).unwrap();
        let kdeglobals = fs::read_to_string(tmp_home.join(".config/kdeglobals")).unwrap();
        assert!(kdeglobals.contains("widgetStyle=Breeze"));
        assert!(kdeglobals.contains("XLbInptLeftHanded=true"));
        let profile =
            fs::read_to_string(tmp_home.join(".local/share/konsole/Karsa.profile")).unwrap();
        assert!(profile.contains("Name=Karsa Fish"));
        let _ = fs::remove_dir_all(&tmp_home);
    }
}
