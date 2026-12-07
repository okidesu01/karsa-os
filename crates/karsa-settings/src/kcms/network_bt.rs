use crate::kcms::{HitAction, SettingsViewData, TextFieldId};
use crate::widgets::PageLayout;
use karsa_ui::{Canvas, FontSystem};

pub fn render_bluetooth(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Bluetooth Adapter (BlueZ)" } else { "Adapter Bluetooth (BlueZ)" },
        d.pal,
    );

    let ctrl_label = if d.bt_state.available {
        format!("{} (Tersedia)", d.bt_state.controller)
    } else if !d.bt_state.note.is_empty() {
        d.bt_state.note.clone()
    } else {
        "Adapter Bluetooth belum terdeteksi di VM/PC".to_string()
    };
    page.info_kv_card(
        canvas,
        fonts,
        &[
            (if en { "Controller" } else { "Pengontrol" }, ctrl_label),
            (
                if en { "Power Status" } else { "Status Daya" },
                if d.bt_state.powered {
                    "Aktif (On)".to_string()
                } else {
                    "Nonaktif (Off)".to_string()
                },
            ),
        ],
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        "Bluetooth",
        if en {
            "Turn on Bluetooth radio to connect audio, mouse, or phone devices"
        } else {
            "Nyalakan radio Bluetooth untuk menyambungkan TWS, mouse, keyboard, atau ponsel"
        },
        d.bt_state.powered,
        HitAction::BtTogglePower(!d.bt_state.powered),
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Discoverable Mode" } else { "Mode Terlihat oleh Perangkat Lain (Discoverable)" },
        if en {
            "Allow nearby devices to find this PC while pairing"
        } else {
            "Izinkan perangkat Bluetooth di sekitar menemukan komputer ini saat pairing"
        },
        d.bt_state.discoverable,
        HitAction::BtToggleDiscoverable(!d.bt_state.discoverable),
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Auto-Accept Trusted Reconnections" } else { "Terima Koneksi Ulang Perangkat Terpercaya" },
        if en {
            "Automatically reconnect previously paired devices"
        } else {
            "Sambungkan ulang otomatis perangkat yang sudah pernah dipasangkan (paired)"
        },
        d.cfg.bt_auto_accept,
        HitAction::ToggleBtAutoAccept,
        d.pal,
    );

    page.action_buttons_row(
        canvas,
        fonts,
        &[(
            if en { "↻ Scan Nearby Bluetooth Devices (4s)" } else { "↻ Pindai Perangkat Bluetooth Sekitar (4 dtk)" },
            true,
            HitAction::BtScan,
        )],
        d.pal,
    );

    page.section_title(
        canvas,
        fonts,
        if en { "Paired & Discovered Devices" } else { "Daftar Perangkat Bluetooth" },
        d.pal,
    );

    if d.bt_state.devices.is_empty() {
        page.info_kv_card(
            canvas,
            fonts,
            &[(
                if en { "Devices" } else { "Perangkat" },
                if en {
                    "No Bluetooth devices found yet. Click Scan above.".to_string()
                } else {
                    "Belum ada perangkat terdeteksi. Klik tombol Pindai di atas.".to_string()
                },
            )],
            d.pal,
        );
    } else {
        for (idx, dev) in d.bt_state.devices.iter().enumerate() {
            let status_s = if dev.connected {
                "Terhubung"
            } else if dev.paired {
                "Terpasang (Paired)"
            } else {
                "Baru Ditemukan"
            };
            page.choice_pills_card(
                canvas,
                fonts,
                &format!("{}  ({})", dev.name, dev.mac),
                &format!("Status: {status_s}"),
                &[
                    (
                        (if dev.connected {
                            "Putuskan Koneksi"
                        } else {
                            "Pasangkan & Sambung"
                        })
                        .to_string(),
                        dev.connected,
                        HitAction::BtDeviceConnectToggle(idx),
                    ),
                    (
                        "Lupakan Perangkat".to_string(),
                        false,
                        HitAction::BtDeviceRemove(idx),
                    ),
                ],
                d.pal,
            );
        }
    }
}

pub fn render_wifi_internet(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Network Status (NetworkManager)" } else { "Status Jaringan & Internet (NetworkManager)" },
        d.pal,
    );

    let conn_name = if d.net_ov.active_conn.is_empty() {
        "Tidak terhubung".to_string()
    } else {
        format!("{} ({})", d.net_ov.active_conn, d.net_ov.active_type)
    };
    let ipv4_str = if d.net_ov.ipv4.is_empty() {
        "-".to_string()
    } else {
        d.net_ov.ipv4.clone()
    };
    page.info_kv_card(
        canvas,
        fonts,
        &[
            (if en { "Active Connection" } else { "Koneksi Aktif" }, conn_name),
            ("Alamat IPv4", ipv4_str),
            (
                "Catatan Perangkat",
                if d.net_ov.note.is_empty() {
                    "NetworkManager aktif & siap".to_string()
                } else {
                    d.net_ov.note.clone()
                },
            ),
        ],
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Airplane Mode" } else { "Mode Pesawat (Airplane Mode)" },
        if en {
            "Disable all wireless radios (Wi-Fi & Bluetooth)"
        } else {
            "Matikan seluruh komunikasi nirkabel (Wi-Fi & Bluetooth) sekaligus via rfkill"
        },
        d.cfg.airplane_mode,
        HitAction::ToggleAirplaneMode,
        d.pal,
    );

    page.section_title(canvas, fonts, "Wi-Fi", d.pal);

    page.toggle_card(
        canvas,
        fonts,
        if en { "Wi-Fi Adapter" } else { "Radio Wi-Fi" },
        if en {
            "Scan and connect to wireless access points"
        } else {
            "Aktifkan pemindaian dan koneksi ke jaringan nirkabel SSID sekitar"
        },
        d.net_ov.wifi_enabled,
        HitAction::WifiToggle(!d.net_ov.wifi_enabled),
        d.pal,
    );

    page.action_buttons_row(
        canvas,
        fonts,
        &[
            (
                if en { "↻ Scan Wi-Fi Networks" } else { "↻ Pindai Jaringan Wi-Fi" },
                true,
                HitAction::WifiScan,
            ),
            (
                if en { "✕ Disconnect Active Wi-Fi" } else { "✕ Putuskan Wi-Fi Aktif" },
                false,
                HitAction::WifiDisconnect,
            ),
        ],
        d.pal,
    );

    if !d.wifi_list.is_empty() {
        let wifi_choices: Vec<(String, bool, HitAction)> = d
            .wifi_list
            .iter()
            .take(8)
            .enumerate()
            .map(|(i, net)| {
                let tag = if net.in_use { "● " } else { "" };
                (
                    format!("{tag}{} ({}%)", net.ssid, net.signal),
                    d.selected_wifi == Some(i) || net.in_use,
                    HitAction::WifiSelectSsid(i),
                )
            })
            .collect();
        page.choice_pills_card(
            canvas,
            fonts,
            if en { "Available Wi-Fi Networks" } else { "Jaringan Wi-Fi Tersedia (Klik untuk Pilih)" },
            if en {
                "Select an SSID below, enter WPA password if locked, then click Connect"
            } else {
                "Pilih SSID di bawah, isi kata sandi WPA2/WPA3 bila terkunci, lalu klik Sambungkan"
            },
            &wifi_choices,
            d.pal,
        );
    }

    let masked_pw = "•".repeat(d.wifi_password.chars().count());
    let sel_ssid_title = d
        .selected_wifi
        .and_then(|i| d.wifi_list.get(i))
        .map(|n| format!("Sandi Wi-Fi '{}'", n.ssid))
        .unwrap_or_else(|| "Kata Sandi Wi-Fi".to_string());
    page.text_input_card(
        canvas,
        fonts,
        &sel_ssid_title,
        &masked_pw,
        "Kosongkan jika jaringan terbuka...",
        d.focused_field == Some(TextFieldId::WifiPassword),
        HitAction::FocusField(TextFieldId::WifiPassword),
        Some(("Sambungkan", HitAction::WifiConnect)),
        d.pal,
    );

    page.section_title(canvas, fonts, "Mobile Hotspot", d.pal);

    page.toggle_card(
        canvas,
        fonts,
        "Mobile Hotspot (Access Point)",
        &format!(
            "Bagikan koneksi internet PC melalui Wi-Fi '{}' (Band {})",
            d.cfg.hotspot_ssid,
            if d.cfg.hotspot_band == "a" { "5 GHz" } else { "2.4 GHz" }
        ),
        d.net_ov.hotspot_active,
        HitAction::HotspotToggle(!d.net_ov.hotspot_active),
        d.pal,
    );

    page.text_input_card(
        canvas,
        fonts,
        "Nama Hotspot (SSID)",
        &d.cfg.hotspot_ssid,
        "KarsaOS-Hotspot",
        d.focused_field == Some(TextFieldId::HotspotSsid),
        HitAction::FocusField(TextFieldId::HotspotSsid),
        None,
        d.pal,
    );

    page.text_input_card(
        canvas,
        fonts,
        "Sandi Hotspot (Min. 8 Karakter)",
        &d.cfg.hotspot_password,
        "karsaos123",
        d.focused_field == Some(TextFieldId::HotspotPassword),
        HitAction::FocusField(TextFieldId::HotspotPassword),
        None,
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        "Pita Frekuensi Hotspot",
        "Pilih 2.4 GHz untuk jangkauan luas atau 5 GHz untuk kecepatan tinggi",
        &[
            (
                "2.4 GHz (802.11b/g/n)".to_string(),
                d.cfg.hotspot_band != "a",
                HitAction::HotspotSetBand("bg"),
            ),
            (
                "5 GHz (802.11a/ac)".to_string(),
                d.cfg.hotspot_band == "a",
                HitAction::HotspotSetBand("a"),
            ),
        ],
        d.pal,
    );

    page.section_title(canvas, fonts, "DNS & Resolusi Nama Domain", d.pal);

    page.choice_pills_card(
        canvas,
        fonts,
        "Server DNS Pilihan",
        "Diterapkan ke profil koneksi aktif di NetworkManager",
        &[
            (
                "Otomatis (DHCP)".to_string(),
                d.cfg.custom_dns == "auto",
                HitAction::SetCustomDns("auto"),
            ),
            (
                "Cloudflare (1.1.1.1)".to_string(),
                d.cfg.custom_dns == "cloudflare",
                HitAction::SetCustomDns("cloudflare"),
            ),
            (
                "Google (8.8.8.8)".to_string(),
                d.cfg.custom_dns == "google",
                HitAction::SetCustomDns("google"),
            ),
            (
                "Quad9 (9.9.9.9)".to_string(),
                d.cfg.custom_dns == "quad9",
                HitAction::SetCustomDns("quad9"),
            ),
        ],
        d.pal,
    );
}
