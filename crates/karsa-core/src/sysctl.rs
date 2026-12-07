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
pub struct MicState {
    pub volume_pct: u8,
    pub muted: bool,
    pub source_name: String,
    pub backend: String,
}

impl Default for MicState {
    fn default() -> Self {
        Self {
            volume_pct: 80,
            muted: false,
            source_name: "Default Microphone".to_string(),
            backend: "none".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AudioStreamInfo {
    pub id: String,
    pub app_name: String,
    pub volume_pct: u8,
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

#[derive(Debug, Clone)]
pub struct DisplayProbeInfo {
    pub connector: String,
    pub current_mode: String,
    pub modes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SystemAboutInfo {
    pub os_name: String,
    pub os_codename: String,
    pub desktop_version: String,
    pub wayland_session: String,
    pub kernel: String,
    pub hostname: String,
    pub cpu_model: String,
    pub cpu_cores: usize,
    pub ram_total_mib: u64,
    pub gpu_driver: String,
    pub uptime_str: String,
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
        ov.note =
            "Adapter Wi-Fi fisik tidak terdeteksi (VM memakai Ethernet virtual).".to_string();
    }
    ov
}

pub fn scan_wifi_networks(rescan: bool) -> (Vec<WifiNetwork>, String) {
    let args: &[&str] = if rescan {
        &[
            "-t",
            "-f",
            "IN-USE,SSID,SIGNAL,SECURITY",
            "device",
            "wifi",
            "list",
            "--rescan",
            "yes",
        ]
    } else {
        &[
            "-t",
            "-f",
            "IN-USE,SSID,SIGNAL,SECURITY",
            "device",
            "wifi",
            "list",
        ]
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

pub fn set_airplane_mode(on: bool) -> Result<String, String> {
    if on {
        let _ = run_cmd("rfkill", &["block", "all"]);
        let _ = set_wifi_enabled(false);
        let _ = set_bluetooth_power(false);
        Ok("Mode Pesawat aktif (Wi-Fi & Bluetooth dimatikan).".to_string())
    } else {
        let _ = run_cmd("rfkill", &["unblock", "all"]);
        let _ = set_wifi_enabled(true);
        Ok("Mode Pesawat nonaktif.".to_string())
    }
}

pub fn apply_custom_dns(dns_mode: &str) -> Result<String, String> {
    let ov = get_network_overview();
    if ov.active_conn.is_empty() {
        return Ok(format!(
            "Preferensi DNS '{}' disimpan untuk koneksi berikutnya.",
            dns_mode
        ));
    }
    let (ips, auto_flag) = match dns_mode {
        "cloudflare" => ("1.1.1.1 1.0.0.1", "yes"),
        "google" => ("8.8.8.8 8.8.4.4", "yes"),
        "quad9" => ("9.9.9.9 149.112.112.112", "yes"),
        _ => ("", "no"),
    };
    let _ = run_cmd(
        "nmcli",
        &["connection", "modify", &ov.active_conn, "ipv4.dns", ips],
    );
    let _ = run_cmd(
        "nmcli",
        &[
            "connection",
            "modify",
            &ov.active_conn,
            "ipv4.ignore-auto-dns",
            auto_flag,
        ],
    );
    let _ = run_cmd("nmcli", &["connection", "up", &ov.active_conn]);
    Ok(format!(
        "DNS '{}' diterapkan pada koneksi '{}'.",
        dns_mode, ov.active_conn
    ))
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
        return Err(
            "Gagal membuat Hotspot: adapter Wi-Fi (AP mode) tidak ditemukan di VM/PC.".to_string(),
        );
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
    if let Some((true, out, _)) = run_cmd("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]) {
        let muted = out.contains("MUTED");
        let vol_f = out
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(0.75);
        return AudioState {
            volume_pct: (vol_f * 100.0).round().clamp(0.0, 100.0) as u8,
            muted,
            sink_name: "PipeWire Default Output".to_string(),
            backend: "wpctl".to_string(),
        };
    }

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

pub fn get_mic_state() -> MicState {
    if let Some((true, out, _)) = run_cmd("wpctl", &["get-volume", "@DEFAULT_AUDIO_SOURCE@"]) {
        let muted = out.contains("MUTED");
        let vol_f = out
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(0.80);
        return MicState {
            volume_pct: (vol_f * 100.0).round().clamp(0.0, 100.0) as u8,
            muted,
            source_name: "PipeWire Default Microphone".to_string(),
            backend: "wpctl".to_string(),
        };
    }

    if let Some((true, out, _)) = run_cmd("pactl", &["get-source-volume", "@DEFAULT_SOURCE@"]) {
        let pct = out
            .split('%')
            .next()
            .and_then(|left| left.split_whitespace().last())
            .and_then(|n| n.parse::<u8>().ok())
            .unwrap_or(80)
            .min(100);
        let muted = run_cmd("pactl", &["get-source-mute", "@DEFAULT_SOURCE@"])
            .map(|(_, m, _)| m.contains("yes"))
            .unwrap_or(false);
        return MicState {
            volume_pct: pct,
            muted,
            source_name: "PulseAudio / PipeWire Mic".to_string(),
            backend: "pactl".to_string(),
        };
    }

    if let Some((true, out, _)) = run_cmd("amixer", &["sget", "Capture"]) {
        let pct = out
            .split('[')
            .find_map(|seg| seg.split("%]").next().and_then(|v| v.parse::<u8>().ok()))
            .unwrap_or(80)
            .min(100);
        let muted = out.contains("[off]");
        return MicState {
            volume_pct: pct,
            muted,
            source_name: "ALSA Capture".to_string(),
            backend: "amixer".to_string(),
        };
    }

    MicState::default()
}

pub fn set_mic_volume(pct: u8) -> MicState {
    let clamped = pct.min(100);
    let arg_wp = format!("{:.2}", clamped as f32 / 100.0);
    if run_cmd("wpctl", &["set-volume", "@DEFAULT_AUDIO_SOURCE@", &arg_wp])
        .map(|(ok, _, _)| ok)
        .unwrap_or(false)
    {
        return get_mic_state();
    }
    let arg_pa = format!("{clamped}%");
    if run_cmd("pactl", &["set-source-volume", "@DEFAULT_SOURCE@", &arg_pa])
        .map(|(ok, _, _)| ok)
        .unwrap_or(false)
    {
        return get_mic_state();
    }
    let _ = run_cmd("amixer", &["sset", "Capture", &arg_pa]);
    get_mic_state()
}

pub fn toggle_mic_mute() -> MicState {
    if run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
        .map(|(ok, _, _)| ok)
        .unwrap_or(false)
    {
        return get_mic_state();
    }
    if run_cmd("pactl", &["set-source-mute", "@DEFAULT_SOURCE@", "toggle"])
        .map(|(ok, _, _)| ok)
        .unwrap_or(false)
    {
        return get_mic_state();
    }
    let _ = run_cmd("amixer", &["sset", "Capture", "toggle"]);
    get_mic_state()
}

pub fn list_audio_streams() -> Vec<AudioStreamInfo> {
    let mut streams = Vec::new();
    if let Some((true, out, _)) = run_cmd("pactl", &["list", "sink-inputs"]) {
        let mut cur_id = String::new();
        let mut cur_vol = 100u8;
        let mut cur_app = String::new();
        for line in out.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("Sink Input #") {
                if !cur_id.is_empty() && !cur_app.is_empty() {
                    streams.push(AudioStreamInfo {
                        id: cur_id.clone(),
                        app_name: cur_app.clone(),
                        volume_pct: cur_vol,
                    });
                }
                cur_id = rest.trim().to_string();
                cur_vol = 100;
                cur_app.clear();
            } else if t.starts_with("Volume:") {
                if let Some(p) = t
                    .split('%')
                    .next()
                    .and_then(|l| l.split_whitespace().last())
                    .and_then(|n| n.parse::<u8>().ok())
                {
                    cur_vol = p.min(100);
                }
            } else if let Some(rest) = t.strip_prefix("application.name = ") {
                cur_app = rest.trim_matches('"').to_string();
            }
        }
        if !cur_id.is_empty() && !cur_app.is_empty() {
            streams.push(AudioStreamInfo {
                id: cur_id,
                app_name: cur_app,
                volume_pct: cur_vol,
            });
        }
    }
    streams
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

pub fn apply_power_profile(profile: &str) -> Result<String, String> {
    let ppd = match profile {
        "powersaver" => "power-saver",
        "performance" => "performance",
        _ => "balanced",
    };
    if let Some((true, _, _)) = run_cmd("powerprofilesctl", &["set", ppd]) {
        return Ok(format!("Profil daya '{ppd}' diterapkan."));
    }
    Ok(format!("Preferensi profil daya '{profile}' disimpan."))
}

pub fn set_hw_brightness(pct: u8) {
    let clamped = pct.clamp(10, 100);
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

pub fn get_current_timezone() -> String {
    if let Ok(tz) = fs::read_to_string("/etc/timezone") {
        let t = tz.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    if let Ok(link) = fs::read_link("/etc/localtime") {
        let s = link.to_string_lossy();
        if let Some((_, tz)) = s.split_once("zoneinfo/") {
            return tz.to_string();
        }
    }
    "Asia/Jakarta".to_string()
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

pub fn get_ntp_enabled() -> bool {
    if let Some((true, out, _)) =
        run_cmd("timedatectl", &["show", "-p", "NTP", "--value"])
    {
        return out.trim().eq_ignore_ascii_case("yes");
    }
    true
}

pub fn set_ntp_enabled(on: bool) -> Result<String, String> {
    let arg = if on { "true" } else { "false" };
    if let Some((true, _, _)) = run_cmd("sudo", &["-n", "timedatectl", "set-ntp", arg]) {
        return Ok(format!("Sinkronisasi waktu NTP: {arg}."));
    }
    if let Some((true, _, _)) = run_cmd("timedatectl", &["set-ntp", arg]) {
        return Ok(format!("Sinkronisasi waktu NTP: {arg}."));
    }
    Err("Gagal mengubah status NTP via timedatectl.".to_string())
}

pub fn set_system_hostname(new_host: &str) -> Result<String, String> {
    let clean: String = new_host
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    if clean.len() < 2 {
        return Err("Nama host minimal 2 karakter alfanumerik.".to_string());
    }
    if let Some((true, _, _)) =
        run_cmd("sudo", &["-n", "hostnamectl", "set-hostname", &clean])
    {
        return Ok(format!("Nama perangkat diubah menjadi '{clean}'."));
    }
    if let Some((true, _, _)) = run_cmd("hostnamectl", &["set-hostname", &clean]) {
        return Ok(format!("Nama perangkat diubah menjadi '{clean}'."));
    }
    Err("Gagal mengubah hostname (butuh hostnamectl / hak akses).".to_string())
}

pub fn service_active(unit: &str) -> bool {
    run_cmd("systemctl", &["is-active", "--quiet", unit])
        .map(|(ok, _, _)| ok)
        .unwrap_or(false)
}

/// Verifies the user's Linux PAM/shadow password strictly via `/sbin/unix_chkpwd`
/// or `/usr/sbin/unix_chkpwd`. Never falls back to a hardcoded password.
pub fn verify_password_unix_chkpwd(username: &str, password: &str) -> bool {
    let chkpwd_path = ["/sbin/unix_chkpwd", "/usr/sbin/unix_chkpwd"]
        .into_iter()
        .find(|p| Path::new(p).exists());

    let Some(bin) = chkpwd_path else {
        log::error!("unix_chkpwd tidak ditemukan di /sbin atau /usr/sbin");
        return false;
    };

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

    false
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

pub fn get_system_about() -> SystemAboutInfo {
    let hostname = fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "karsa-pc".to_string());

    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "Linux 6.1 (Debian Bookworm)".to_string());

    let mut cpu_model = "x86_64 Processor".to_string();
    let mut cpu_cores = 0usize;
    if let Ok(cpuinfo) = fs::read_to_string("/proc/cpuinfo") {
        for line in cpuinfo.lines() {
            if line.starts_with("processor") {
                cpu_cores += 1;
            } else if cpu_model == "x86_64 Processor" {
                if let Some((_, val)) = line.split_once(':') {
                    if line.starts_with("model name") {
                        cpu_model = val.trim().to_string();
                    }
                }
            }
        }
    }
    if cpu_cores == 0 {
        cpu_cores = 1;
    }

    let (_, ram_total_mib) = crate::read_mem_mib();

    let mut gpu_driver = "DRM/KMS (Software Pixman)".to_string();
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("card") && !name.contains('-') {
                let drv_link = entry.path().join("device/driver");
                if let Ok(target) = fs::read_link(drv_link) {
                    if let Some(drv) = target.file_name().and_then(|f| f.to_str()) {
                        gpu_driver = format!("{drv} ({name} KMS)");
                        break;
                    }
                }
            }
        }
    }

    let uptime_secs = fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .unwrap_or(0.0) as u64;
    let hrs = uptime_secs / 3600;
    let mins = (uptime_secs % 3600) / 60;
    let uptime_str = format!("{hrs} jam {mins} menit");

    let mut os_name = "KarsaOS 1.0 (\"Nusantara\")".to_string();
    let mut os_codename = "Debian 12 (Bookworm) amd64".to_string();
    if let Ok(os_rel) = fs::read_to_string("/etc/os-release") {
        for line in os_rel.lines() {
            if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
                let clean = v.trim_matches('"');
                if !clean.is_empty() {
                    os_name = clean.to_string();
                }
            } else if let Some(v) = line.strip_prefix("VERSION=") {
                let clean = v.trim_matches('"');
                if !clean.is_empty() {
                    os_codename = clean.to_string();
                }
            }
        }
    }

    let wayland_session = std::env::var("WAYLAND_DISPLAY")
        .map(|d| format!("Wayland ({d}) — Smithay 0.7"))
        .unwrap_or_else(|_| "Wayland (KarsaDE Compositor)".to_string());

    SystemAboutInfo {
        os_name,
        os_codename,
        desktop_version: "KarsaDE 2.5 (Windows 11 Modern Edition — Rust)".to_string(),
        wayland_session,
        kernel,
        hostname,
        cpu_model,
        cpu_cores,
        ram_total_mib,
        gpu_driver,
        uptime_str,
    }
}

pub fn list_installed_fonts() -> Vec<String> {
    let mut fonts = vec![
        "DejaVu Sans".to_string(),
        "DejaVu Sans Mono".to_string(),
        "Noto Sans".to_string(),
        "Liberation Sans".to_string(),
    ];
    if let Some((true, out, _)) = run_cmd("fc-list", &[":", "family"]) {
        for line in out.lines().take(60) {
            if let Some(first) = line.split(',').next() {
                let f = first.trim();
                if !f.is_empty() && !fonts.iter().any(|x| x == f) {
                    fonts.push(f.to_string());
                }
            }
        }
    }
    fonts.truncate(12);
    fonts
}

pub fn list_wallpaper_images() -> Vec<String> {
    let mut imgs = Vec::new();
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home/karsa".to_string());
    let dirs = [
        format!("{home}/Pictures"),
        format!("{home}/Gambar"),
        "/usr/share/backgrounds".to_string(),
        "/usr/share/wallpapers".to_string(),
    ];
    for d in dirs {
        if let Ok(entries) = fs::read_dir(&d) {
            for e in entries.flatten() {
                let p = e.path();
                let is_png = p
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("png"))
                    .unwrap_or(false);
                if is_png {
                    imgs.push(p.to_string_lossy().to_string());
                }
            }
        }
    }
    imgs.sort();
    imgs.truncate(10);
    imgs
}

pub fn read_drm_display_modes() -> DisplayProbeInfo {
    let mut paths = Vec::new();
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") {
        if !rt.is_empty() {
            paths.push(format!("{rt}/karsa-displays.txt"));
        }
    }
    paths.push("/tmp/karsa-displays.txt".to_string());

    for p in paths {
        if let Ok(txt) = fs::read_to_string(&p) {
            let mut connector = "Virtual-1".to_string();
            let mut current_mode = "1280x800".to_string();
            let mut modes = Vec::new();
            for line in txt.lines() {
                if let Some(v) = line.strip_prefix("connector=") {
                    connector = v.trim().to_string();
                } else if let Some(v) = line.strip_prefix("current=") {
                    current_mode = v.trim().to_string();
                } else if let Some(v) = line.strip_prefix("modes=") {
                    for m in v.split(',') {
                        let mt = m.trim();
                        if !mt.is_empty() && !modes.iter().any(|x| x == mt) {
                            modes.push(mt.to_string());
                        }
                    }
                }
            }
            if modes.is_empty() {
                modes.push(current_mode.clone());
            }
            return DisplayProbeInfo {
                connector,
                current_mode,
                modes,
            };
        }
    }

    DisplayProbeInfo {
        connector: "Virtual-1 (KMS)".to_string(),
        current_mode: "1280x800".to_string(),
        modes: vec![
            "1920x1080".to_string(),
            "1600x900".to_string(),
            "1366x768".to_string(),
            "1280x800".to_string(),
            "1280x720".to_string(),
            "1024x768".to_string(),
        ],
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
