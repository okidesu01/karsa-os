use serde::{Deserialize, Serialize};
use std::fs;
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct KarsaConfig {
    pub theme_preset: String,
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
    ];

    pub fn from_preset(id: &str) -> Self {
        match id {
            "nusantara_emerald" => Self {
                id: "nusantara_emerald",
                label: "Nusantara Emerald",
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
            _ => Self {
                id: "midnight_cyan",
                label: "Midnight Cyan",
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
    let mut nums = line.split_whitespace().skip(1).filter_map(|s| s.parse::<u64>().ok());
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
        (tm.tm_hour as u32, tm.tm_min as u32, tm.tm_sec as u32, date_str)
    }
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
            theme_preset: "nusantara_emerald".to_string(),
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
        let fallback = ThemePalette::from_preset("nonexistent");
        assert_eq!(fallback.id, "midnight_cyan");
    }

    #[test]
    fn test_parse_meminfo_and_cpu() {
        let mem = "MemTotal:       4096000 kB\nMemFree:        1000000 kB\nMemAvailable:   2048000 kB\n";
        assert_eq!(parse_meminfo_mib(mem), (2000, 4000));

        let stat1 = "cpu  100 0 50 850 0 0 0 0 0 0\n";
        let stat2 = "cpu  150 0 100 900 0 0 0 0 0 0\n";
        let s1 = parse_cpu_sample(stat1).unwrap();
        let s2 = parse_cpu_sample(stat2).unwrap();
        let pct = cpu_usage_percent(s1, s2);
        assert!((pct - 66.6666).abs() < 0.2);
    }
}
