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
        Self::Tiling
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
    pub theme_preset: String,
    pub wallpaper_style: String,
    pub panel_position: PanelPosition,
    pub panel_floating: bool,
    pub panel_height: i32,
    pub show_desktop_widgets: bool,
    pub brightness_pct: u8,
    pub night_light: bool,
    pub power_profile: String,
    pub hotspot_ssid: String,
    pub hotspot_password: String,
    pub hotspot_band: String,
    pub window_gap: i32,
    pub master_ratio: f32,
    pub default_layout: LayoutMode,
    pub natural_scroll: bool,
    pub kb_layout: String,
}

impl Default for KarsaConfig {
    fn default() -> Self {
        Self {
            theme_preset: "midnight_cyan".to_string(),
            wallpaper_style: "geometric".to_string(),
            panel_position: PanelPosition::Bottom,
            panel_floating: true,
            panel_height: 48,
            show_desktop_widgets: true,
            brightness_pct: 100,
            night_light: false,
            power_profile: "balanced".to_string(),
            hotspot_ssid: "KarsaOS-Hotspot".to_string(),
            hotspot_password: "karsaos123".to_string(),
            hotspot_band: "bg".to_string(),
            window_gap: 10,
            master_ratio: 0.55,
            default_layout: LayoutMode::Tiling,
            natural_scroll: false,
            kb_layout: "us".to_string(),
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

    pub fn sanitized(mut self) -> Self {
        self.window_gap = self.window_gap.clamp(0, 40);
        self.master_ratio = self.master_ratio.clamp(0.30, 0.70);
        self.panel_height = self.panel_height.clamp(40, 56);
        self.brightness_pct = self.brightness_pct.clamp(25, 100);
        if !matches!(
            self.wallpaper_style.as_str(),
            "geometric" | "aurora" | "horizon" | "waves"
        ) {
            self.wallpaper_style = "geometric".to_string();
        }
        if !matches!(
            self.power_profile.as_str(),
            "balanced" | "powersaver" | "performance"
        ) {
            self.power_profile = "balanced".to_string();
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
        if self.kb_layout != "id" {
            self.kb_layout = "us".to_string();
        }
        self
    }

    pub fn load() -> Self {
        let path = Self::config_path();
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
        Ok(())
    }

    pub fn palette(&self) -> ThemePalette {
        ThemePalette::from_preset(&self.theme_preset)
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
        "midnight_cyan",
        "nusantara_emerald",
        "solaris_amber",
        "sakura_crimson",
        "breeze_light",
        "nord_frost",
    ];

    pub const WALLPAPER_STYLES: &'static [(&'static str, &'static str)] = &[
        ("geometric", "Geometrik Karsa"),
        ("aurora", "Aurora Plasma"),
        ("horizon", "Horizon Gelap"),
        ("waves", "Gelombang Sinyal"),
    ];

    pub fn from_preset(id: &str) -> Self {
        match id {
            "nusantara_emerald" => Self {
                id: "nusantara_emerald",
                label: "Nusantara Emerald",
                is_light: false,
                bg_base: [10, 18, 17, 255],
                bg_surface: [16, 28, 26, 245],
                bg_elevated: [24, 42, 38, 250],
                border_subtle: [42, 74, 66, 255],
                fg_primary: [232, 246, 240, 255],
                fg_muted: [142, 176, 165, 255],
                accent: [16, 185, 129, 255],
                accent_glow: [52, 211, 153, 255],
                danger: [239, 68, 68, 255],
                warning: [245, 158, 11, 255],
                success: [34, 197, 94, 255],
                wallpaper_top: [8, 20, 22, 255],
                wallpaper_bottom: [14, 46, 38, 255],
            },
            "solaris_amber" => Self {
                id: "solaris_amber",
                label: "Solaris Amber",
                is_light: false,
                bg_base: [17, 14, 12, 255],
                bg_surface: [28, 23, 19, 245],
                bg_elevated: [42, 34, 28, 250],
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
                bg_base: [16, 12, 18, 255],
                bg_surface: [26, 20, 30, 245],
                bg_elevated: [39, 29, 45, 250],
                border_subtle: [74, 52, 84, 255],
                fg_primary: [248, 240, 248, 255],
                fg_muted: [176, 150, 184, 255],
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
                label: "Breeze Plasma Light",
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
                label: "Nord Frost Plasma",
                is_light: false,
                bg_base: [46, 52, 64, 255],
                bg_surface: [59, 66, 82, 245],
                bg_elevated: [67, 76, 94, 250],
                border_subtle: [92, 106, 130, 255],
                fg_primary: [236, 239, 244, 255],
                fg_muted: [176, 188, 206, 255],
                accent: [136, 192, 208, 255],
                accent_glow: [143, 188, 187, 255],
                danger: [191, 97, 106, 255],
                warning: [235, 203, 139, 255],
                success: [163, 190, 140, 255],
                wallpaper_top: [38, 44, 56, 255],
                wallpaper_bottom: [64, 84, 110, 255],
            },
            _ => Self {
                id: "midnight_cyan",
                label: "Breeze Midnight Cyan",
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
        if self.last_check.elapsed() < Duration::from_secs(1) {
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
        let day_names = ["Min", "Sen", "Sel", "Rab", "Kam", "Jum", "Sab"];
        let mon_names = [
            "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
        ];
        let wday = day_names.get(tm.tm_wday as usize).copied().unwrap_or("Sen");
        let mon = mon_names.get(tm.tm_mon as usize).copied().unwrap_or("Jan");
        let date_str = format!("{wday}, {:02} {mon} {}", tm.tm_mday, tm.tm_year + 1900);
        (
            tm.tm_hour as u32,
            tm.tm_min as u32,
            tm.tm_sec as u32,
            date_str,
        )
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

pub fn month_name_id(month: u32) -> &'static str {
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
        let cfg = KarsaConfig {
            theme_preset: "breeze_light".to_string(),
            wallpaper_style: "aurora".to_string(),
            panel_position: PanelPosition::Top,
            panel_floating: false,
            panel_height: 52,
            show_desktop_widgets: false,
            brightness_pct: 80,
            night_light: true,
            power_profile: "performance".to_string(),
            hotspot_ssid: "MyHotspot".to_string(),
            hotspot_password: "secretpassword".to_string(),
            hotspot_band: "a".to_string(),
            window_gap: 14,
            master_ratio: 0.60,
            default_layout: LayoutMode::Floating,
            natural_scroll: true,
            kb_layout: "id".to_string(),
        };
        let toml_str = toml::to_string_pretty(&cfg).unwrap();
        let parsed: KarsaConfig = toml::from_str(&toml_str).unwrap();
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn test_palette_presets() {
        for id in ThemePalette::ALL_IDS {
            let p = ThemePalette::from_preset(id);
            assert_eq!(p.id, *id);
        }
        assert!(ThemePalette::from_preset("breeze_light").is_light);
        let fallback = ThemePalette::from_preset("nonexistent");
        assert_eq!(fallback.id, "midnight_cyan");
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
    fn test_calendar_math() {
        // 2024-02 is a leap year (29 days), starts on Thursday (4)
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(weekday_sun0(2024, 2, 1), 4);
        // 2026-12 has 31 days, Dec 1 2026 is Tuesday (2)
        assert_eq!(days_in_month(2026, 12), 31);
        assert_eq!(weekday_sun0(2026, 12, 1), 2);
    }
}
