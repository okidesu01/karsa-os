use std::ffi::CString;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Default)]
pub struct NetworkOverview {
    pub nm_running: bool,
    pub wifi_hw_present: bool,
    pub wifi_enabled: bool,
    pub active_conn: String,
    pub active_type: String,
    pub ipv4: String,
    pub ssid: String,
    pub hotspot_active: bool,
    pub hotspot_ssid: String,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct WifiNetwork {
    pub in_use: bool,
    pub ssid: String,
    pub signal: u8,
    pub security: String,
}

#[derive(Debug, Clone)]
pub struct BtDevice {
    pub mac: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
}

#[derive(Debug, Clone, Default)]
pub struct BluetoothState {
    pub available: bool,
    pub powered: bool,
    pub discoverable: bool,
    pub controller: String,
    pub devices: Vec<BtDevice>,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct AudioState {
    pub volume_pct: u8,
    pub muted: bool,
    pub sink_name: String,
    pub backend: String,
}

impl Default for AudioState {
    fn default() -> Self {
        Self {
            volume_pct: 75,
            muted: false,
            sink_name: "Default Output".to_string(),
            backend: "none".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PowerState {
    pub battery_pct: Option<u8>,
    pub charging: bool,
    pub ac_online: bool,
    pub brightness_pct: u8,
    pub has_hw_backlight: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DiskUsage {
    pub used_gib: f32,
    pub total_gib: f32,
    pub pct: f32,
}

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub state: String,
    pub rss_mib: f32,
}

fn run_cmd(prog: &str, args: &[&str]) -> Option<(bool, String, String)> {
    let out = Command::new(prog).args(args).output().ok()?;
    Some((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    ))
}

fn split_nmcli_escaped(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                cur.push(next);
            }
        } else if c == ':' {
            fields.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    fields.push(cur);
    fields
}

pub fn get_network_overview() -> NetworkOverview {
    let mut ov = NetworkOverview::default();
    let Some((ok, _, _)) = run_cmd("nmcli", &["general", "status"]) else {
        ov.note = "nmcli belum terpasang.".to_string();
        return ov;
    };
    ov.nm_running = ok;
    if !ok {
        ov.note = "NetworkManager belum berjalan.".to_string();
        return ov;
    }

    if let Some((true, out, _)) = run_cmd("nmcli", &["radio", "wifi"]) {
        ov.wifi_enabled = out.trim().eq_ignore_ascii_case("enabled");
    }

    if let Some((true, out, _)) =
        run_cmd("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device"])
    {
        for line in out.lines() {
            let f = split_nmcli_escaped(line);
            if f.len() >= 4 {
                let dev = &f[0];
                let typ = &f[1];
                let state = &f[2];
                let conn = &f[3];
                if typ == "wifi" {
                    ov.wifi_hw_present = true;
                }
                if state == "connected" && ov.active_conn.is_empty() && typ != "loopback" {
                    ov.active_conn = conn.clone();
                    ov.active_type = typ.clone();
                    if typ == "wifi" {
                        ov.ssid = conn.clone();
                    }
                    if let Some((true, ip_out, _)) =
                        run_cmd("nmcli", &["-g", "IP4.ADDRESS", "device", "show", dev])
                    {
                        ov.ipv4 = ip_out
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split('/')
                            .next()
                            .unwrap_or("")
                            .to_string();
                    }
                }
            }
        }
    }

    if let Some((true, out, _)) =
        run_cmd("nmcli", &["-t", "-f", "NAME,TYPE,DEVICE", "connection", "show", "--active"])
    {
        for line in out.lines() {
            let f = split_nmcli_escaped(line);
            if f.len() >= 2 && (f[0] == "Hotspot" || f[0].starts_with("KarsaHotspot")) {
                ov.hotspot_active = true;
                if let Some((true, ssid_out, _)) =
                    run_cmd("nmcli", &["-g", "802-11-wireless.ssid", "connection", "show", &f[0]])
                {
                    let s = ssid_out.trim();
                    if !s.is_empty() {
                        ov.hotspot_ssid = s.to_string();
                    }
                }
            }
        }
    }

    if !ov.wifi_hw_present {
        ov.note = "Adapter Wi-Fi fisik tidak terdeteksi (VM memakai Ethernet virtual)."
            .to_string();
    }
    ov
}

pub fn scan_wifi_networks(rescan: bool) -> (Vec<WifiNetwork>, String) {
    let args: &[&str] = if rescan {
        &["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "device", "wifi", "list", "--rescan", "yes"]
    } else {
        &["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "device", "wifi", "list"]
    };
    let Some((ok, out, err)) = run_cmd("nmcli", args) else {
        return (Vec::new(), "nmcli tidak ditemukan.".to_string());
    };
    if !ok {
        return (Vec::new(), err.trim().to_string());
    }
    let mut nets = Vec::new();
    for line in out.lines() {
        let f = split_nmcli_escaped(line);
        if f.len() >= 4 {
            let ssid = f[1].trim().to_string();
            if ssid.is_empty() {
                continue;
            }
            nets.push(WifiNetwork {
                in_use: f[0].trim() == "*",
                ssid,
                signal: f[2].trim().parse::<u8>().unwrap_or(0),
                security: if f[3].trim().is_empty() {
                    "Terbuka".to_string()
                } else {
                    f[3].trim().to_string()
                },
            });
        }
    }
    nets.sort_by(|a, b| b.in_use.cmp(&a.in_use).then_with(|| b.signal.cmp(&a.signal)));
    nets.dedup_by(|a, b| a.ssid == b.ssid);
    let msg = if nets.is_empty() {
        "Tidak ada jaringan Wi-Fi ditemukan.".to_string()
    } else {
        format!("Ditemukan {} jaringan Wi-Fi.", nets.len())
    };
    (nets, msg)
}

pub fn set_wifi_enabled(on: bool) -> Result<String, String> {
    let val = if on { "on" } else { "off" };
    match run_cmd("nmcli", &["radio", "wifi", val]) {
        Some((true, _, _)) => Ok(if on {
            "Wi-Fi diaktifkan.".to_string()
        } else {
            "Wi-Fi dimatikan.".to_string()
        }),
        Some((false, _, err)) => Err(err.trim().to_string()),
        None => Err("nmcli tidak tersedia.".to_string()),
    }
}

pub fn connect_wifi(ssid: &str, password: &str) -> Result<String, String> {
    let mut args = vec!["device", "wifi", "connect", ssid];
    if !password.is_empty() {
        args.push("password");
        args.push(password);
    }
    match run_cmd("nmcli", &args) {
        Some((true, _, _)) => Ok(format!("Terhubung ke Wi-Fi '{ssid}'.")),
        Some((false, out, err)) => {
            let msg = if err.trim().is_empty() { out } else { err };
            Err(msg.trim().to_string())
        }
        None => Err("nmcli tidak tersedia.".to_string()),
    }
}

pub fn disconnect_wifi() -> Result<String, String> {
    if let Some((true, out, _)) = run_cmd("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE", "device"]) {
        for line in out.lines() {
            let f = split_nmcli_escaped(line);
            if f.len() >= 3 && f[1] == "wifi" && f[2] == "connected" {
                if let Some((ok, _, err)) = run_cmd("nmcli", &["device", "disconnect", &f[0]]) {
                    if ok {
                        return Ok(format!("Koneksi Wi-Fi pada {} diputus.", f[0]));
                    }
                    return Err(err.trim().to_string());
                }
            }
        }
    }
    Err("Tidak ada perangkat Wi-Fi yang sedang terhubung.".to_string())
}

pub fn start_hotspot(ssid: &str, password: &str, band: &str) -> Result<String, String> {
    let mut wifi_if = None;
    if let Some((true, out, _)) = run_cmd("nmcli", &["-t", "-f", "DEVICE,TYPE", "device"]) {
        for line in out.lines() {
            let f = split_nmcli_escaped(line);
            if f.len() >= 2 && f[1] == "wifi" {
                wifi_if = Some(f[0].clone());
                break;
            }
        }
    }
    let Some(ifname) = wifi_if else {
        return Err("Gagal membuat Hotspot: adapter Wi-Fi (AP mode) tidak ditemukan di VM/PC.".to_string());
    };
    if password.len() < 8 {
        return Err("Kata sandi Hotspot minimal 8 karakter.".to_string());
    }
    let _ = run_cmd("nmcli", &["connection", "delete", "KarsaHotspot"]);
    let args = [
        "device",
        "wifi",
        "hotspot",
        "ifname",
        &ifname,
        "con-name",
        "KarsaHotspot",
        "ssid",
        ssid,
        "band",
        band,
        "password",
        password,
    ];
    match run_cmd("nmcli", &args) {
        Some((true, _, _)) => Ok(format!("Hotspot '{ssid}' aktif di {ifname}.")),
        Some((false, out, err)) => {
            let msg = if err.trim().is_empty() { out } else { err };
            Err(msg.trim().to_string())
        }
        None => Err("nmcli tidak tersedia.".to_string()),
    }
}

pub fn stop_hotspot() -> Result<String, String> {
    for name in ["KarsaHotspot", "Hotspot"] {
        if let Some((true, _, _)) = run_cmd("nmcli", &["connection", "down", name]) {
            return Ok(format!("Hotspot '{name}' dimatikan."));
        }
    }
    Err("Tidak ada Hotspot aktif.".to_string())
}

pub fn get_bluetooth_state() -> BluetoothState {
    let mut st = BluetoothState::default();
    let Some((ok, show_out, _)) = run_cmd("bluetoothctl", &["show"]) else {
        st.note = "bluetoothctl (bluez) belum terpasang.".to_string();
        return st;
    };
    if !ok || show_out.contains("No default controller") {
        st.note = "Adapter Bluetooth tidak terdeteksi pada sistem/VM.".to_string();
        return st;
    }
    st.available = true;
    for line in show_out.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Name:") {
            st.controller = rest.trim().to_string();
        } else if let Some(rest) = trimmed.strip_prefix("Powered:") {
            st.powered = rest.trim() == "yes";
        } else if let Some(rest) = trimmed.strip_prefix("Discoverable:") {
            st.discoverable = rest.trim() == "yes";
        }
    }

    let paired_macs: Vec<String> = run_cmd("bluetoothctl", &["devices", "Paired"])
        .map(|(_, o, _)| {
            o.lines()
                .filter_map(|l| l.split_whitespace().nth(1).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    let conn_macs: Vec<String> = run_cmd("bluetoothctl", &["devices", "Connected"])
        .map(|(_, o, _)| {
            o.lines()
                .filter_map(|l| l.split_whitespace().nth(1).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    if let Some((true, dev_out, _)) = run_cmd("bluetoothctl", &["devices"]) {
        for line in dev_out.lines() {
            if let Some(rest) = line.strip_prefix("Device ") {
                if let Some((mac, name)) = rest.split_once(' ') {
                    let mac_s = mac.trim().to_string();
                    st.devices.push(BtDevice {
                        paired: paired_macs.contains(&mac_s),
                        connected: conn_macs.contains(&mac_s),
                        mac: mac_s,
                        name: name.trim().to_string(),
                    });
                }
            }
        }
    }
    st
}

pub fn set_bluetooth_power(on: bool) -> Result<String, String> {
    let val = if on { "on" } else { "off" };
    match run_cmd("bluetoothctl", &["power", val]) {
        Some((true, _, _)) => Ok(if on {
            "Bluetooth dinyalakan.".to_string()
        } else {
            "Bluetooth dimatikan.".to_string()
        }),
        Some((false, out, err)) => Err(format!("{out} {err}").trim().to_string()),
        None => Err("bluetoothctl tidak tersedia.".to_string()),
    }
}

pub fn set_bluetooth_discoverable(on: bool) -> Result<String, String> {
    let val = if on { "on" } else { "off" };
    match run_cmd("bluetoothctl", &["discoverable", val]) {
        Some((true, _, _)) => Ok(if on {
            "Mode terlihat (Discoverable) aktif.".to_string()
        } else {
            "Mode terlihat dimatikan.".to_string()
        }),
        Some((false, out, err)) => Err(format!("{out} {err}").trim().to_string()),
        None => Err("bluetoothctl tidak tersedia.".to_string()),
    }
}

pub fn scan_bluetooth_brief() -> Result<String, String> {
    match run_cmd("bluetoothctl", &["--timeout", "4", "scan", "on"]) {
        Some((true, _, _)) => Ok("Pemindaian Bluetooth selesai.".to_string()),
        Some((false, out, err)) => Err(format!("{out} {err}").trim().to_string()),
        None => Err("bluetoothctl tidak tersedia.".to_string()),
    }
}

pub fn bt_action(cmd: &str, mac: &str) -> Result<String, String> {
    match run_cmd("bluetoothctl", &[cmd, mac]) {
        Some((true, _, _)) => Ok(format!("Perintah Bluetooth '{cmd}' pada {mac} berhasil.")),
        Some((false, out, err)) => Err(format!("{out} {err}").trim().to_string()),
        None => Err("bluetoothctl tidak tersedia.".to_string()),
    }
}

pub fn get_audio_state() -> AudioState {
    // 1. Try PipeWire wpctl
    if let Some((true, out, _)) = run_cmd("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]) {
        // Output like: "Volume: 0.75" or "Volume: 0.75 [MUTED]"
        let muted = out.contains("MUTED");
        let vol_f = out
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(0.75);
        return AudioState {
            volume_pct: (vol_f * 100.0).round().clamp(0.0, 100.0) as u8,
            muted,
            sink_name: "PipeWire Default Sink".to_string(),
            backend: "wpctl".to_string(),
        };
    }

    // 2. Try pactl
    if let Some((true, out, _)) = run_cmd("pactl", &["get-sink-volume", "@DEFAULT_SINK@"]) {
        let pct = out
            .split('%')
            .next()
            .and_then(|left| left.split_whitespace().last())
            .and_then(|n| n.parse::<u8>().ok())
            .unwrap_or(75)
            .min(100);
        let muted = run_cmd("pactl", &["get-sink-mute", "@DEFAULT_SINK@"])
            .map(|(_, m, _)| m.contains("yes"))
            .unwrap_or(false);
        return AudioState {
            volume_pct: pct,
            muted,
            sink_name: "PulseAudio / PipeWire Sink".to_string(),
            backend: "pactl".to_string(),
        };
    }

    // 3. Fallback ALSA amixer
    if let Some((true, out, _)) = run_cmd("amixer", &["sget", "Master"]) {
        let pct = out
            .split('[')
            .find_map(|seg| seg.split("%]").next().and_then(|v| v.parse::<u8>().ok()))
            .unwrap_or(75)
            .min(100);
        let muted = out.contains("[off]");
        return AudioState {
            volume_pct: pct,
            muted,
            sink_name: "ALSA Master".to_string(),
            backend: "amixer".to_string(),
        };
    }

    AudioState::default()
}

pub fn set_audio_volume(pct: u8) -> AudioState {
    let clamped = pct.min(100);
    let arg_wp = format!("{:.2}", clamped as f32 / 100.0);
    if run_cmd("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &arg_wp])
        .map(|(ok, _, _)| ok)
        .unwrap_or(false)
    {
        return get_audio_state();
    }
    let arg_pa = format!("{clamped}%");
    if run_cmd("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &arg_pa])
        .map(|(ok, _, _)| ok)
        .unwrap_or(false)
    {
        return get_audio_state();
    }
    let _ = run_cmd("amixer", &["sset", "Master", &arg_pa]);
    get_audio_state()
}

pub fn toggle_audio_mute() -> AudioState {
    if run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
        .map(|(ok, _, _)| ok)
        .unwrap_or(false)
    {
        return get_audio_state();
    }
    if run_cmd("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "toggle"])
        .map(|(ok, _, _)| ok)
        .unwrap_or(false)
    {
        return get_audio_state();
    }
    let _ = run_cmd("amixer", &["sset", "Master", "toggle"]);
    get_audio_state()
}

pub fn get_power_state(cfg_brightness: u8) -> PowerState {
    let mut battery_pct = None;
    let mut charging = false;
    let mut ac_online = true;

    if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
        for entry in entries.flatten() {
            let path = entry.path();
            let typ = fs::read_to_string(path.join("type")).unwrap_or_default();
            if typ.trim() == "Battery" {
                if let Ok(cap) = fs::read_to_string(path.join("capacity")) {
                    if let Ok(v) = cap.trim().parse::<u8>() {
                        battery_pct = Some(v.min(100));
                    }
                }
                let st = fs::read_to_string(path.join("status")).unwrap_or_default();
                charging = st.trim().eq_ignore_ascii_case("Charging");
            } else if typ.trim() == "Mains" {
                let on = fs::read_to_string(path.join("online")).unwrap_or_default();
                ac_online = on.trim() == "1";
            }
        }
    }

    let has_hw_backlight = fs::read_dir("/sys/class/backlight")
        .map(|mut d| d.next().is_some())
        .unwrap_or(false);

    PowerState {
        battery_pct,
        charging,
        ac_online,
        brightness_pct: cfg_brightness,
        has_hw_backlight,
    }
}

pub fn set_hw_brightness(pct: u8) {
    let clamped = pct.clamp(25, 100);
    if let Ok(entries) = fs::read_dir("/sys/class/backlight") {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(max_s) = fs::read_to_string(p.join("max_brightness")) {
                if let Ok(max_v) = max_s.trim().parse::<u64>() {
                    let target = ((max_v * clamped as u64) / 100).max(1);
                    let _ = fs::write(p.join("brightness"), target.to_string());
                }
            }
        }
    }
}

pub fn set_timezone(tz: &str) -> Result<String, String> {
    if let Some((true, _, _)) = run_cmd("sudo", &["-n", "timedatectl", "set-timezone", tz]) {
        return Ok(format!("Zona waktu diatur ke {tz}."));
    }
    if let Some((true, _, _)) = run_cmd("timedatectl", &["set-timezone", tz]) {
        return Ok(format!("Zona waktu diatur ke {tz}."));
    }
    Err(format!("Gagal mengatur zona waktu ke {tz}."))
}

pub fn service_active(unit: &str) -> bool {
    run_cmd("systemctl", &["is-active", "--quiet", unit])
        .map(|(ok, _, _)| ok)
        .unwrap_or(false)
}

pub fn verify_password_unix_chkpwd(username: &str, password: &str) -> bool {
    let chkpwd_path = ["/sbin/unix_chkpwd", "/usr/sbin/unix_chkpwd"]
        .into_iter()
        .find(|p| Path::new(p).exists());

    if let Some(bin) = chkpwd_path {
        if let Ok(mut child) = Command::new(bin)
            .args([username, "nullok"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(password.as_bytes());
                let _ = stdin.write_all(b"\0");
            }
            if let Ok(status) = child.wait() {
                return status.success();
            }
        }
    }

    // Fallback when running as live default user without unix_chkpwd helper
    password == "karsa"
}

pub fn read_root_disk_usage() -> DiskUsage {
    let Ok(c_path) = CString::new("/") else {
        return DiskUsage::default();
    };
    unsafe {
        let mut st: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c_path.as_ptr(), &mut st) != 0 {
            return DiskUsage::default();
        }
        let frsize = st.f_frsize as f64;
        let total = (st.f_blocks as f64) * frsize;
        let avail = (st.f_bavail as f64) * frsize;
        let used = (total - avail).max(0.0);
        let gib = 1024.0 * 1024.0 * 1024.0;
        let pct = if total > 0.0 {
            ((used / total) * 100.0) as f32
        } else {
            0.0
        };
        DiskUsage {
            used_gib: (used / gib) as f32,
            total_gib: (total / gib) as f32,
            pct,
        }
    }
}

pub fn list_top_processes(limit: usize, filter: &str) -> Vec<ProcessInfo> {
    let mut procs = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return procs;
    };
    let fl = filter.trim().to_lowercase();
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let Some(pid_str) = fname.to_str() else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        let Ok(status) = fs::read_to_string(entry.path().join("status")) else {
            continue;
        };
        let mut name = String::new();
        let mut state = String::from("?");
        let mut rss_kb = 0u64;
        for line in status.lines() {
            if let Some(v) = line.strip_prefix("Name:") {
                name = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("State:") {
                state = v.trim().chars().next().unwrap_or('?').to_string();
            } else if let Some(v) = line.strip_prefix("VmRSS:") {
                rss_kb = v
                    .split_whitespace()
                    .next()
                    .and_then(|n| n.parse::<u64>().ok())
                    .unwrap_or(0);
            }
        }
        if name.is_empty() {
            continue;
        }
        if !fl.is_empty() && !name.to_lowercase().contains(&fl) && !pid_str.contains(&fl) {
            continue;
        }
        procs.push(ProcessInfo {
            pid,
            name,
            state,
            rss_mib: rss_kb as f32 / 1024.0,
        });
    }
    procs.sort_by(|a, b| {
        b.rss_mib
            .partial_cmp(&a.rss_mib)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    procs.truncate(limit);
    procs
}

pub fn kill_process(pid: u32) -> Result<(), String> {
    if pid <= 1 {
        return Err("Tidak diizinkan menghentikan proses sistem inti (PID <= 1).".to_string());
    }
    let res = unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
    if res == 0 {
        Ok(())
    } else {
        Err(format!(
            "Gagal menghentikan PID {pid}: {}",
            std::io::Error::last_os_error()
        ))
    }
}
