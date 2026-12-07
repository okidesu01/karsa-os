pub mod input_a11y;
pub mod media_display;
pub mod network_bt;
pub mod personalize_wm;
pub mod security_system;

use crate::widgets::PageLayout;
use karsa_core::sysctl::{
    AudioState, AudioStreamInfo, BluetoothState, DiskUsage, DisplayProbeInfo, MicState,
    NetworkOverview, PowerState, SystemAboutInfo, WifiNetwork,
};
use karsa_core::{KarsaConfig, LayoutMode, PanelPosition, ThemePalette};
use karsa_ui::{Canvas, FontSystem, Rect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KcmId {
    MouseTouchpad,
    Keyboard,
    Sound,
    DisplayMonitor,
    Accessibility,
    Bluetooth,
    WifiInternet,
    Wallpaper,
    TextFont,
    Notifications,
    WindowManagement,
    LockScreen,
    AppPermissions,
    RegionLanguage,
    DateTime,
    AboutSystem,
    PowerManagement,
}

impl KcmId {
    pub const ALL: [KcmId; 17] = [
        Self::MouseTouchpad,
        Self::Keyboard,
        Self::Sound,
        Self::DisplayMonitor,
        Self::Accessibility,
        Self::Bluetooth,
        Self::WifiInternet,
        Self::Wallpaper,
        Self::TextFont,
        Self::Notifications,
        Self::WindowManagement,
        Self::LockScreen,
        Self::AppPermissions,
        Self::RegionLanguage,
        Self::DateTime,
        Self::AboutSystem,
        Self::PowerManagement,
    ];

    pub fn from_arg(arg: &str) -> Self {
        match arg.trim().to_lowercase().as_str() {
            "mouse" | "touchpad" | "mouse_touchpad" => Self::MouseTouchpad,
            "keyboard" | "kb" => Self::Keyboard,
            "sound" | "audio" => Self::Sound,
            "display" | "monitor" => Self::DisplayMonitor,
            "a11y" | "aksesibilitas" | "accessibility" => Self::Accessibility,
            "bluetooth" | "bt" => Self::Bluetooth,
            "network" | "wifi" | "internet" | "hotspot" => Self::WifiInternet,
            "wallpaper" | "theme" | "personalize" => Self::Wallpaper,
            "fonts" | "font" | "teks" => Self::TextFont,
            "notifications" | "notifikasi" | "notify" => Self::Notifications,
            "wm" | "window" | "panel" | "jendela" => Self::WindowManagement,
            "lockscreen" | "lock" | "kunci" => Self::LockScreen,
            "permissions" | "privacy" | "izin" => Self::AppPermissions,
            "region" | "language" | "bahasa" => Self::RegionLanguage,
            "datetime" | "time" | "date" | "waktu" => Self::DateTime,
            "about" | "system" | "tentang" => Self::AboutSystem,
            "power" | "daya" | "battery" => Self::PowerManagement,
            _ => Self::MouseTouchpad,
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::MouseTouchpad => "🖱",
            Self::Keyboard => "⌨",
            Self::Sound => "🔊",
            Self::DisplayMonitor => "🖥",
            Self::Accessibility => "♿",
            Self::Bluetooth => "ᛒ",
            Self::WifiInternet => "📶",
            Self::Wallpaper => "🖼",
            Self::TextFont => "Aa",
            Self::Notifications => "🔔",
            Self::WindowManagement => "⊞",
            Self::LockScreen => "🔒",
            Self::AppPermissions => "🛡",
            Self::RegionLanguage => "🌐",
            Self::DateTime => "🕒",
            Self::AboutSystem => "ℹ",
            Self::PowerManagement => "⚡",
        }
    }

    pub fn title(self, en: bool) -> &'static str {
        match (self, en) {
            (Self::MouseTouchpad, false) => "Mouse & Touchpad",
            (Self::MouseTouchpad, true) => "Mouse & Touchpad",
            (Self::Keyboard, _) => "Keyboard",
            (Self::Sound, _) => "Sound",
            (Self::DisplayMonitor, _) => "Display & Monitor",
            (Self::Accessibility, false) => "Aksesibilitas",
            (Self::Accessibility, true) => "Accessibility",
            (Self::Bluetooth, _) => "Bluetooth",
            (Self::WifiInternet, false) => "Wi-Fi & Internet",
            (Self::WifiInternet, true) => "Wi-Fi & Internet",
            (Self::Wallpaper, _) => "Wallpaper",
            (Self::TextFont, false) => "Teks & Font",
            (Self::TextFont, true) => "Text & Fonts",
            (Self::Notifications, false) => "Notifikasi",
            (Self::Notifications, true) => "Notifications",
            (Self::WindowManagement, false) => "Pengelolaan Jendela",
            (Self::WindowManagement, true) => "Window Management",
            (Self::LockScreen, false) => "Penguncian Layar",
            (Self::LockScreen, true) => "Lock Screen",
            (Self::AppPermissions, false) => "Perizinan Aplikasi",
            (Self::AppPermissions, true) => "App Permissions",
            (Self::RegionLanguage, false) => "Wilayah & Bahasa",
            (Self::RegionLanguage, true) => "Region & Language",
            (Self::DateTime, false) => "Tanggal & Waktu",
            (Self::DateTime, true) => "Date & Time",
            (Self::AboutSystem, false) => "Tentang Sistem",
            (Self::AboutSystem, true) => "About System",
            (Self::PowerManagement, false) => "Pengelolaan Daya",
            (Self::PowerManagement, true) => "Power Management",
        }
    }

    pub fn subtitle(self, en: bool) -> &'static str {
        match (self, en) {
            (Self::MouseTouchpad, false) => "Tombol utama, kecepatan kursor, ukuran kursor & gestur touchpad",
            (Self::MouseTouchpad, true) => "Primary button, pointer speed, cursor size & touchpad gestures",
            (Self::Keyboard, false) => "Tata letak XKB US/ID, kecepatan ketik, OSD Caps Lock & pintasan",
            (Self::Keyboard, true) => "XKB keyboard layouts, repeat delay/rate, OSD & shortcuts",
            (Self::Sound, false) => "Speaker output, mikrofon input, mixer PipeWire/ALSA & suara sistem",
            (Self::Sound, true) => "Output speakers, input microphone, PipeWire/ALSA mixer & chimes",
            (Self::DisplayMonitor, false) => "Resolusi layar KMS, skala UI KDE/Wayland, kecerahan & Cahaya Malam",
            (Self::DisplayMonitor, true) => "KMS display resolution, UI scaling, brightness & Night Light",
            (Self::Accessibility, false) => "Kontras tinggi, skala teks, perbesaran layar & bantuan ketik",
            (Self::Accessibility, true) => "High contrast, text scaling, screen zoom & typing assistance",
            (Self::Bluetooth, false) => "Daya adapter BlueZ, visibilitas, pemindaian & pairing perangkat",
            (Self::Bluetooth, true) => "BlueZ adapter power, discoverability, scanning & device pairing",
            (Self::WifiInternet, false) => "Jaringan Wi-Fi, Mobile Hotspot, Mode Pesawat, IPv4 & DNS",
            (Self::WifiInternet, true) => "Wi-Fi networks, Mobile Hotspot, Airplane mode, IPv4 & DNS",
            (Self::Wallpaper, false) => "Windows 11 Bloom, Batik Nusantara, gambar PNG kustom & tema Mica",
            (Self::Wallpaper, true) => "Windows 11 Bloom, Batik Nusantara, custom PNG wallpaper & Mica theme",
            (Self::TextFont, false) => "Font antarmuka & monospace Konsole/Kate, ukuran font & hinting",
            (Self::TextFont, true) => "UI & Konsole/Kate monospace fonts, base font size & hinting",
            (Self::Notifications, false) => "Jangan Ganggu (DND), banner kunci layar & izin per aplikasi",
            (Self::Notifications, true) => "Do Not Disturb, lock screen banners & per-app notification rules",
            (Self::WindowManagement, false) => "Snap Layouts Windows 11, Floating/Tiling, sudut membulat & Taskbar",
            (Self::WindowManagement, true) => "Windows 11 Snap Layouts, Floating/Tiling, rounded corners & Taskbar",
            (Self::LockScreen, false) => "Batas waktu kunci otomatis, sandi PAM, wallpaper kunci & status",
            (Self::LockScreen, true) => "Idle auto-lock timeout, PAM password, lock wallpaper & status",
            (Self::AppPermissions, false) => "Kontrol privasi kamera, mikrofon, tangkapan layar & aplikasi latar",
            (Self::AppPermissions, true) => "Camera, microphone, screen capture & background app privacy",
            (Self::RegionLanguage, false) => "Bahasa tampilan KarsaDE (Indonesia/English) & format regional",
            (Self::RegionLanguage, true) => "KarsaDE display language (Indonesia/English) & regional locale",
            (Self::DateTime, false) => "Sinkronisasi NTP otomatis, format 24-jam, zona waktu & Pasaran Jawa",
            (Self::DateTime, true) => "Automatic NTP time sync, 24-hour clock, timezones & Javanese Pasaran",
            (Self::AboutSystem, false) => "Spesifikasi perangkat keras, edisi KarsaOS Nusantara & ubah hostname",
            (Self::AboutSystem, true) => "Hardware specifications, KarsaOS Nusantara edition & device hostname",
            (Self::PowerManagement, false) => "Mode daya Hemat/Seimbang/Performa, batas mati layar & aksi tutup laptop",
            (Self::PowerManagement, true) => "Power profiles, screen/sleep timeouts & laptop lid close behavior",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextFieldId {
    SidebarSearch,
    KeyboardTestBox,
    WifiPassword,
    HotspotSsid,
    HotspotPassword,
    HostnameInput,
}

#[derive(Clone)]
pub enum HitAction {
    SelectTab(KcmId),
    SidebarScrollDelta(i32),
    FocusField(TextFieldId),

    // 1. Mouse & Touchpad
    SetMousePrimaryRight(bool),
    PointerSpeedSlider(Rect),
    SetCursorSize(u8),
    ToggleTapToClick,
    ToggleTwoFingerScroll,
    ToggleNaturalScroll,
    ToggleTouchpadDwt,

    // 2. Keyboard
    SetKbLayout(&'static str),
    SetKbSecondary(&'static str),
    KbDelaySlider(Rect),
    KbRateSlider(Rect),
    ToggleCapsNumOsd,

    // 3. Sound
    AudioOutputSlider(Rect),
    ToggleAudioMute,
    MicInputSlider(Rect),
    ToggleMicMute,
    ToggleNotifChime,
    RefreshAudio,

    // 4. Display & Monitor
    SetPreferredResolution(String),
    SetUiScale(u16),
    SetOrientation(&'static str),
    BrightnessSlider(Rect),
    ToggleNightLight,
    NightLightStrengthSlider(Rect),

    // 5. Aksesibilitas
    ToggleHighContrast,
    SetTextScale(u16),
    SetScreenZoom(u16), // 100, 125, 150, 175, 200
    ToggleReduceTransparency,
    ToggleReduceMotion,
    ToggleStickyKeys,
    ToggleSlowKeys,
    ToggleVisualBell,

    // 6. Bluetooth
    BtTogglePower(bool),
    BtToggleDiscoverable(bool),
    ToggleBtAutoAccept,
    BtScan,
    BtDeviceConnectToggle(usize),
    BtDeviceRemove(usize),

    // 7. Wi-Fi & Internet
    ToggleAirplaneMode,
    WifiToggle(bool),
    WifiScan,
    WifiSelectSsid(usize),
    WifiConnect,
    WifiDisconnect,
    HotspotSetBand(&'static str),
    HotspotToggle(bool),
    SetCustomDns(&'static str),

    // 8. Wallpaper
    SetThemePreset(&'static str),
    SetWallpaperStyle(&'static str),
    SetWallpaperImage(String),
    ToggleMica,
    ToggleDesktopWidgets,

    // 9. Teks & Font
    SetUiFont(String),
    SetMonoFont(String),
    SetBaseFontSize(u8),
    ToggleFontAntialias,
    SetFontHinting(&'static str),

    // 10. Notifikasi
    ToggleNotificationsMaster,
    ToggleDndMode,
    ToggleDndOnLock,
    ToggleDndOnFullscreen,
    ToggleShowNotifOnLock,
    ToggleNotifApp(&'static str),
    SendTestNotification,
    ClearNotificationHistory,

    // 11. Pengelolaan Jendela
    SetDefaultLayout(LayoutMode),
    ToggleSnapWindows,
    ToggleSnapFlyoutHover,
    SetCornerRadius(u8),
    WindowGapSlider(Rect),
    MasterRatioSlider(Rect),
    ToggleFocusFollowsMouse,
    SetTaskbarAlignment(&'static str),
    SetPanelPosition(PanelPosition),
    TogglePanelFloating,

    // 12. Penguncian Layar
    SetLockTimeout(u16),
    ToggleLockRequirePassword,
    SetLockWallpaper(&'static str),
    ToggleLockShowClock,
    ToggleLockShowStatus,

    // 13. Perizinan Aplikasi
    TogglePermCamera,
    TogglePermMicrophone,
    TogglePermScreencapture,
    TogglePermLocation,
    TogglePermBackgroundApps,

    // 14. Wilayah & Bahasa
    SetDisplayLanguage(&'static str),
    SetRegionFormat(&'static str),

    // 15. Tanggal & Waktu
    ToggleNtpAutoTime,
    ToggleClock24h,
    SetTimezone(&'static str),
    SetExtraCalendar(&'static str),

    // 16. Tentang Sistem
    SaveHostname,
    LaunchMonitorApp,
    LaunchKonsoleApp,
    LaunchDolphinApp,
    LaunchKateApp,

    // 17. Pengelolaan Daya
    SetPowerProfile(&'static str),
    SetScreenOffMins(u16),
    SetSleepMins(u16),
    SetLidCloseAction(&'static str),
    SystemPowerCmd(&'static str),
}

pub struct SettingsViewData<'a> {
    pub cfg: &'a KarsaConfig,
    pub pal: &'a ThemePalette,
    pub focused_field: Option<TextFieldId>,
    pub kb_test_input: &'a str,
    pub wifi_password: &'a str,
    pub selected_wifi: Option<usize>,
    pub hostname_input: &'a str,
    pub net_ov: &'a NetworkOverview,
    pub wifi_list: &'a [WifiNetwork],
    pub bt_state: &'a BluetoothState,
    pub audio_state: &'a AudioState,
    pub mic_state: &'a MicState,
    pub audio_streams: &'a [AudioStreamInfo],
    pub power_state: &'a PowerState,
    pub display_info: &'a DisplayProbeInfo,
    pub about_info: &'a SystemAboutInfo,
    pub disk_usage: DiskUsage,
    pub installed_fonts: &'a [String],
    pub wallpaper_images: &'a [String],
}

pub fn render_active_kcm(
    tab: KcmId,
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    data: &SettingsViewData<'_>,
) {
    match tab {
        KcmId::MouseTouchpad => input_a11y::render_mouse_touchpad(page, canvas, fonts, data),
        KcmId::Keyboard => input_a11y::render_keyboard(page, canvas, fonts, data),
        KcmId::Sound => media_display::render_sound(page, canvas, fonts, data),
        KcmId::DisplayMonitor => media_display::render_display(page, canvas, fonts, data),
        KcmId::Accessibility => input_a11y::render_accessibility(page, canvas, fonts, data),
        KcmId::Bluetooth => network_bt::render_bluetooth(page, canvas, fonts, data),
        KcmId::WifiInternet => network_bt::render_wifi_internet(page, canvas, fonts, data),
        KcmId::Wallpaper => personalize_wm::render_wallpaper(page, canvas, fonts, data),
        KcmId::TextFont => personalize_wm::render_text_font(page, canvas, fonts, data),
        KcmId::Notifications => personalize_wm::render_notifications(page, canvas, fonts, data),
        KcmId::WindowManagement => personalize_wm::render_window_mgmt(page, canvas, fonts, data),
        KcmId::LockScreen => security_system::render_lock_screen(page, canvas, fonts, data),
        KcmId::AppPermissions => security_system::render_permissions(page, canvas, fonts, data),
        KcmId::RegionLanguage => security_system::render_region_language(page, canvas, fonts, data),
        KcmId::DateTime => security_system::render_date_time(page, canvas, fonts, data),
        KcmId::AboutSystem => security_system::render_about_system(page, canvas, fonts, data),
        KcmId::PowerManagement => security_system::render_power_mgmt(page, canvas, fonts, data),
    }
}
