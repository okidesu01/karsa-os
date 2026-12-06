use crate::shell::{eval_calc, PopupHit, ShellUi};
use crate::state::KarsaState;
use karsa_core::{
    local_calendar_month, local_date_parts, local_time_hms, month_name_id, push_notification,
    sysctl, KarsaConfig, PanelPosition,
};
use karsa_ui::{FontKind, Rect};
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActivePopup {
    None,
    KickoffMenu,
    NetworkApplet,
    BluetoothApplet,
    AudioApplet,
    PowerApplet,
    NotificationCenter,
    CalendarPopup,
    DesktopContextMenu { x: i32, y: i32 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KickoffTab {
    Favorit,
    Semua,
    Sistem,
    Pengaturan,
}

#[derive(Clone, Debug)]
pub enum KickoffAction {
    LaunchBin(&'static str, &'static [&'static str]),
    ToggleLayout,
    SwitchTheme(&'static str),
    RunShell(String),
    LockScreen,
    Logout,
    Reboot,
    PowerOff,
    Noop,
}

#[derive(Clone, Debug)]
pub struct KickoffItem {
    pub title: String,
    pub subtitle: String,
    pub tag: &'static str,
    pub action: KickoffAction,
}

pub fn popup_origin(
    screen_w: i32,
    screen_h: i32,
    panel_pos: PanelPosition,
    panel_h: i32,
    panel_floating: bool,
    pw: i32,
    ph: i32,
    align_left: bool,
) -> (f32, f32) {
    let margin = if panel_floating { 12 } else { 6 };
    let x = if align_left {
        margin as f32
    } else {
        (screen_w - pw - margin).max(8) as f32
    };
    let y = match panel_pos {
        PanelPosition::Bottom => (screen_h - panel_h - margin - ph - 6).max(8) as f32,
        PanelPosition::Top => (panel_h + margin + 6) as f32,
    };
    (x, y)
}

pub fn build_kickoff_items(tab: KickoffTab, query: &str) -> Vec<KickoffItem> {
    let q = query.trim();
    if let Some(expr) = q.strip_prefix('=') {
        let trimmed = expr.trim();
        let res = eval_calc(trimmed)
            .map(|v| format!("Hasil: {v}"))
            .unwrap_or_else(|| "Ketik rumus, mis. = 1024 * 8".to_string());
        return vec![KickoffItem {
            title: format!("Kalkulator: {trimmed}"),
            subtitle: res,
            tag: "HITUNG",
            action: KickoffAction::Noop,
        }];
    }
    let mut out = Vec::new();
    if let Some(sh) = q.strip_prefix('!') {
        let cmd = sh.trim();
        out.push(KickoffItem {
            title: format!("Jalankan Shell: {cmd}"),
            subtitle: "Eksekusi perintah bash secara langsung".to_string(),
            tag: "SHELL",
            action: KickoffAction::RunShell(cmd.to_string()),
        });
    }

    let all_items = vec![
        (
            KickoffTab::Favorit,
            KickoffItem {
                title: "Karsa Terminal".to_string(),
                subtitle: "Emulator terminal PTY Rust (Super+Enter)".to_string(),
                tag: "APP",
                action: KickoffAction::LaunchBin("/usr/local/bin/karsa-term", &[]),
            },
        ),
        (
            KickoffTab::Favorit,
            KickoffItem {
                title: "Karsa Berkas (File Manager)".to_string(),
                subtitle: "Pengelola file & pratinjau dokumen (Super+E)".to_string(),
                tag: "APP",
                action: KickoffAction::LaunchBin("/usr/local/bin/karsa-files", &[]),
            },
        ),
        (
            KickoffTab::Favorit,
            KickoffItem {
                title: "Karsa Editor (Teks & Kode)".to_string(),
                subtitle: "Editor teks ringan bergaya Kate (Super+T)".to_string(),
                tag: "APP",
                action: KickoffAction::LaunchBin("/usr/local/bin/karsa-editor", &[]),
            },
        ),
        (
            KickoffTab::Sistem,
            KickoffItem {
                title: "Karsa Monitor (System Monitor)".to_string(),
                subtitle: "Grafik CPU/RAM real-time & manajemen proses (Ctrl+Shift+Esc)".to_string(),
                tag: "SYS",
                action: KickoffAction::LaunchBin("/usr/local/bin/karsa-monitor", &[]),
            },
        ),
        (
            KickoffTab::Favorit,
            KickoffItem {
                title: "Pengaturan Sistem Lengkap".to_string(),
                subtitle: "Pusat kontrol 10 modul ala KDE System Settings (Super+I)".to_string(),
                tag: "SET",
                action: KickoffAction::LaunchBin("/usr/local/bin/karsa-settings", &[]),
            },
        ),
        (
            KickoffTab::Pengaturan,
            KickoffItem {
                title: "Pengaturan Wi-Fi & Jaringan".to_string(),
                subtitle: "Pindai SSID, koneksi & status IP".to_string(),
                tag: "NET",
                action: KickoffAction::LaunchBin("/usr/local/bin/karsa-settings", &["--tab", "wifi"]),
            },
        ),
        (
            KickoffTab::Pengaturan,
            KickoffItem {
                title: "Hotspot Wi-Fi Pribadi".to_string(),
                subtitle: "Bagikan koneksi melalui Access Point (nmcli)".to_string(),
                tag: "AP",
                action: KickoffAction::LaunchBin(
                    "/usr/local/bin/karsa-settings",
                    &["--tab", "hotspot"],
                ),
            },
        ),
        (
            KickoffTab::Pengaturan,
            KickoffItem {
                title: "Pengaturan Bluetooth".to_string(),
                subtitle: "Pasangkan & hubungkan perangkat Bluetooth (bluez)".to_string(),
                tag: "BT",
                action: KickoffAction::LaunchBin(
                    "/usr/local/bin/karsa-settings",
                    &["--tab", "bluetooth"],
                ),
            },
        ),
        (
            KickoffTab::Pengaturan,
            KickoffItem {
                title: "Pengaturan Audio & Suara".to_string(),
                subtitle: "Volume master PipeWire / PulseAudio / ALSA".to_string(),
                tag: "AUD",
                action: KickoffAction::LaunchBin(
                    "/usr/local/bin/karsa-settings",
                    &["--tab", "audio"],
                ),
            },
        ),
        (
            KickoffTab::Pengaturan,
            KickoffItem {
                title: "Tema Plasma & Wallpaper".to_string(),
                subtitle: "Breeze Light, Midnight Cyan, Nusantara, Nord Frost".to_string(),
                tag: "TEMA",
                action: KickoffAction::LaunchBin(
                    "/usr/local/bin/karsa-settings",
                    &["--tab", "theme"],
                ),
            },
        ),
        (
            KickoffTab::Sistem,
            KickoffItem {
                title: "Konfigurasi Panel, Widget & WM".to_string(),
                subtitle: "Posisi panel Bawah/Atas, Floating/Dock, Hybrid Tiling".to_string(),
                tag: "WM",
                action: KickoffAction::LaunchBin(
                    "/usr/local/bin/karsa-settings",
                    &["--tab", "panel"],
                ),
            },
        ),
        (
            KickoffTab::Sistem,
            KickoffItem {
                title: "Ganti Mode Tiling / Floating Sekarang".to_string(),
                subtitle: "Toggle tata letak workspace aktif (Super+Spasi)".to_string(),
                tag: "WM",
                action: KickoffAction::ToggleLayout,
            },
        ),
        (
            KickoffTab::Pengaturan,
            KickoffItem {
                title: "Tema Cepat: Breeze Plasma Light".to_string(),
                subtitle: "Terapkan mode terang KDE Breeze secara instan".to_string(),
                tag: "TEMA",
                action: KickoffAction::SwitchTheme("breeze_light"),
            },
        ),
        (
            KickoffTab::Pengaturan,
            KickoffItem {
                title: "Tema Cepat: Breeze Midnight Cyan".to_string(),
                subtitle: "Terapkan mode gelap cyan default KarsaDE".to_string(),
                tag: "TEMA",
                action: KickoffAction::SwitchTheme("midnight_cyan"),
            },
        ),
    ];

    let ql = q.to_lowercase();
    for (item_tab, item) in all_items {
        let tab_ok = !ql.is_empty()
            || tab == KickoffTab::Semua
            || (tab == KickoffTab::Favorit && item_tab == KickoffTab::Favorit)
            || item_tab == tab;
        if !tab_ok {
            continue;
        }
        if ql.is_empty()
            || item.title.to_lowercase().contains(&ql)
            || item.subtitle.to_lowercase().contains(&ql)
            || item.tag.to_lowercase().contains(&ql)
        {
            out.push(item);
        }
    }
    out
}

pub fn execute_kickoff_action(state: &mut KarsaState, action: KickoffAction) {
    state.shell.active_popup = ActivePopup::None;
    match action {
        KickoffAction::LaunchBin(bin, args) => state.spawn_app(bin, args),
        KickoffAction::ToggleLayout => state.toggle_workspace_layout(),
        KickoffAction::SwitchTheme(id) => {
            state.config.theme_preset = id.to_string();
            let _ = state.config.save();
            push_notification("tema", "Tema Diperbarui", &format!("Tema '{id}' aktif."));
            state.needs_redraw = true;
        }
        KickoffAction::RunShell(cmd) => {
            if !cmd.is_empty() {
                let _ = Command::new("/bin/bash").arg("-c").arg(cmd).spawn();
            }
        }
        KickoffAction::LockScreen => {
            state.locked = true;
            state.lock_password.clear();
            state.lock_error = None;
            state.needs_redraw = true;
        }
        KickoffAction::Logout => state.should_quit = true,
        KickoffAction::Reboot => {
            let _ = Command::new("systemctl").arg("reboot").spawn();
        }
        KickoffAction::PowerOff => {
            let _ = Command::new("systemctl").arg("poweroff").spawn();
        }
        KickoffAction::Noop => {}
    }
}

pub fn render_active_popup(
    ui: &mut ShellUi,
    screen_w: i32,
    screen_h: i32,
    cfg: &KarsaConfig,
) -> Option<(f32, f32, u32, u32)> {
    let pal = cfg.palette();
    ui.popup_hits.clear();

    match ui.active_popup.clone() {
        ActivePopup::None => None,
        ActivePopup::KickoffMenu => {
            let pw = 560.min(screen_w - 24).max(360);
            let ph = 470.min(screen_h - cfg.panel_height - 32).max(320);
            let (px, py) = popup_origin(
                screen_w,
                screen_h,
                cfg.panel_position,
                cfg.panel_height,
                cfg.panel_floating,
                pw,
                ph,
                true,
            );
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;
            let full = Rect::new(0.0, 0.0, pw as f32, ph as f32);
            c.fill_rounded_rect(full, 12.0, pal.bg_surface);
            c.stroke_rounded_rect(full, 12.0, 1.6, pal.accent);

            // Header search bar
            c.draw_icon_karsa(Rect::new(14.0, 14.0, 24.0, 24.0), pal.accent, pal.accent_glow);
            c.draw_text(
                &mut ui.fonts,
                "Karsa Plasma Kickoff",
                46.0,
                16.0,
                14.5,
                FontKind::Bold,
                pal.fg_primary,
            );
            let search_r = Rect::new(14.0, 48.0, pw as f32 - 28.0, 36.0);
            c.fill_rounded_rect(search_r, 8.0, pal.bg_base);
            c.stroke_rounded_rect(search_r, 8.0, 1.4, pal.accent);
            let qt = if ui.kickoff_query.is_empty() {
                "Cari app, Wi-Fi, tema, '=' kalkulator, '!' shell..."
            } else {
                &ui.kickoff_query
            };
            c.draw_text_clipped(
                &mut ui.fonts,
                qt,
                search_r.x + 12.0,
                search_r.y + 9.0,
                13.0,
                FontKind::Regular,
                if ui.kickoff_query.is_empty() { pal.fg_muted } else { pal.fg_primary },
                Some(search_r.w - 24.0),
            );

            // Left category rail
            let rail_w = 148.0;
            let body_y = 94.0;
            let body_h = ph as f32 - body_y - 52.0;
            c.draw_line(rail_w, body_y, rail_w, body_y + body_h, 1.0, pal.border_subtle);
            let cats = [
                (KickoffTab::Favorit, "★ Favorit"),
                (KickoffTab::Semua, "⊞ Semua App"),
                (KickoffTab::Sistem, "⚙ Sistem"),
                (KickoffTab::Pengaturan, "✦ Pengaturan"),
            ];
            for (i, (t, lbl)) in cats.iter().enumerate() {
                let lr = Rect::new(12.0, body_y + 4.0 + (i as f32) * 38.0, rail_w - 22.0, 32.0);
                let act = ui.kickoff_tab == *t;
                c.fill_rounded_rect(lr, 7.0, if act { pal.accent } else { pal.bg_elevated });
                c.draw_text(
                    &mut ui.fonts,
                    lbl,
                    lr.x + 10.0,
                    lr.y + 8.0,
                    12.0,
                    FontKind::Bold,
                    if act { pal.contrast_on_accent() } else { pal.fg_primary },
                );
                ui.popup_hits.push((
                    PopupHit::KickoffSelectTab(*t),
                    Rect::new(px + lr.x, py + lr.y, lr.w, lr.h),
                ));
            }

            // Right item list
            let list_x = rail_w + 10.0;
            let list_w = pw as f32 - list_x - 14.0;
            let row_h = 44.0;
            let max_rows = (body_h / (row_h + 4.0)).floor() as usize;
            ui.kickoff_items = build_kickoff_items(ui.kickoff_tab, &ui.kickoff_query);
            if ui.kickoff_selected >= ui.kickoff_items.len() {
                ui.kickoff_selected = 0;
            }
            for (idx, item) in ui.kickoff_items.iter().take(max_rows).enumerate() {
                let ry = body_y + 2.0 + (idx as f32) * (row_h + 4.0);
                let rr = Rect::new(list_x, ry, list_w, row_h);
                let sel = idx == ui.kickoff_selected;
                c.fill_rounded_rect(rr, 8.0, if sel { pal.bg_elevated } else { pal.bg_base });
                if sel {
                    c.stroke_rounded_rect(rr, 8.0, 1.1, pal.accent);
                }
                let tag_r = Rect::new(rr.x + 8.0, rr.y + 10.0, 48.0, 24.0);
                c.fill_rounded_rect(tag_r, 5.0, if sel { pal.accent } else { pal.bg_surface });
                c.draw_text(
                    &mut ui.fonts,
                    item.tag,
                    tag_r.x + 7.0,
                    tag_r.y + 5.0,
                    10.5,
                    FontKind::Bold,
                    if sel { pal.contrast_on_accent() } else { pal.accent_glow },
                );
                c.draw_text_clipped(
                    &mut ui.fonts,
                    &item.title,
                    rr.x + 64.0,
                    rr.y + 6.0,
                    12.5,
                    FontKind::Bold,
                    pal.fg_primary,
                    Some(rr.w - 72.0),
                );
                c.draw_text_clipped(
                    &mut ui.fonts,
                    &item.subtitle,
                    rr.x + 64.0,
                    rr.y + 24.0,
                    11.0,
                    FontKind::Regular,
                    pal.fg_muted,
                    Some(rr.w - 72.0),
                );
                ui.popup_hits.push((
                    PopupHit::KickoffRunIdx(idx),
                    Rect::new(px + rr.x, py + rr.y, rr.w, rr.h),
                ));
            }

            // Footer power/session bar
            let fy = ph as f32 - 44.0;
            c.draw_line(12.0, fy - 4.0, pw as f32 - 12.0, fy - 4.0, 1.0, pal.border_subtle);
            c.draw_text(
                &mut ui.fonts,
                "karsa@karsa-os",
                14.0,
                fy + 10.0,
                12.0,
                FontKind::Bold,
                pal.fg_muted,
            );
            let sess_btns = [
                ("Kunci", KickoffAction::LockScreen, pal.accent_glow),
                ("Logout", KickoffAction::Logout, pal.warning),
                ("Reboot", KickoffAction::Reboot, pal.fg_primary),
                ("Matikan", KickoffAction::PowerOff, pal.danger),
            ];
            let mut sx = pw as f32 - 14.0;
            for (lbl, act, col) in sess_btns.iter().rev() {
                let bw = ui.fonts.measure_text(lbl, 11.5, FontKind::Bold) + 18.0;
                sx -= bw;
                let br = Rect::new(sx, fy + 4.0, bw, 28.0);
                c.fill_rounded_rect(br, 6.0, pal.bg_elevated);
                c.draw_text(&mut ui.fonts, lbl, br.x + 9.0, br.y + 7.0, 11.5, FontKind::Bold, *col);
                ui.popup_hits.push((
                    PopupHit::KickoffExec(act.clone()),
                    Rect::new(px + br.x, py + br.y, br.w, br.h),
                ));
                sx -= 6.0;
            }
            Some((px, py, pw as u32, ph as u32))
        }

        ActivePopup::NetworkApplet => {
            let pw = 370;
            let ph = 420;
            let (px, py) = popup_origin(
                screen_w,
                screen_h,
                cfg.panel_position,
                cfg.panel_height,
                cfg.panel_floating,
                pw,
                ph,
                false,
            );
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;
            let full = Rect::new(0.0, 0.0, pw as f32, ph as f32);
            c.fill_rounded_rect(full, 12.0, pal.bg_surface);
            c.stroke_rounded_rect(full, 12.0, 1.5, pal.accent);

            c.draw_icon_wifi(Rect::new(14.0, 14.0, 22.0, 22.0), 3, ui.net_ov.wifi_enabled, pal.accent, pal.fg_muted);
            c.draw_text(&mut ui.fonts, "Jaringan, Wi-Fi & Hotspot", 44.0, 16.0, 14.5, FontKind::Bold, pal.fg_primary);

            // Active connection summary
            let conn_str = if ui.net_ov.active_conn.is_empty() {
                "Status: Tidak terhubung".to_string()
            } else {
                format!("Aktif: {} ({}) • {}", ui.net_ov.active_conn, ui.net_ov.active_type, ui.net_ov.ipv4)
            };
            c.draw_text_clipped(&mut ui.fonts, &conn_str, 14.0, 44.0, 11.5, FontKind::Mono, pal.accent_glow, Some(pw as f32 - 28.0));

            // 3 Quick Toggles: Wi-Fi ON/OFF, Hotspot ON/OFF, Pindai
            let r_wifi = Rect::new(14.0, 70.0, 106.0, 32.0);
            let r_hot = Rect::new(126.0, 70.0, 132.0, 32.0);
            let r_scan = Rect::new(264.0, 70.0, 92.0, 32.0);

            c.fill_rounded_rect(r_wifi, 7.0, if ui.net_ov.wifi_enabled { pal.accent } else { pal.bg_elevated });
            c.draw_text(
                &mut ui.fonts,
                if ui.net_ov.wifi_enabled { "Wi-Fi: ON" } else { "Wi-Fi: OFF" },
                r_wifi.x + 16.0,
                r_wifi.y + 9.0,
                12.0,
                FontKind::Bold,
                if ui.net_ov.wifi_enabled { pal.contrast_on_accent() } else { pal.fg_primary },
            );
            ui.popup_hits.push((PopupHit::WifiToggle(!ui.net_ov.wifi_enabled), Rect::new(px + r_wifi.x, py + r_wifi.y, r_wifi.w, r_wifi.h)));

            c.fill_rounded_rect(r_hot, 7.0, if ui.net_ov.hotspot_active { pal.success } else { pal.bg_elevated });
            c.draw_text(
                &mut ui.fonts,
                if ui.net_ov.hotspot_active { "Hotspot: ON" } else { "Hotspot: OFF" },
                r_hot.x + 14.0,
                r_hot.y + 9.0,
                12.0,
                FontKind::Bold,
                if ui.net_ov.hotspot_active { [10, 14, 20, 255] } else { pal.fg_primary },
            );
            ui.popup_hits.push((PopupHit::HotspotToggle(!ui.net_ov.hotspot_active), Rect::new(px + r_hot.x, py + r_hot.y, r_hot.w, r_hot.h)));

            c.fill_rounded_rect(r_scan, 7.0, pal.bg_elevated);
            c.stroke_rounded_rect(r_scan, 7.0, 1.0, pal.border_subtle);
            c.draw_text(&mut ui.fonts, "↻ Pindai", r_scan.x + 16.0, r_scan.y + 9.0, 12.0, FontKind::Bold, pal.fg_primary);
            ui.popup_hits.push((PopupHit::WifiScan, Rect::new(px + r_scan.x, py + r_scan.y, r_scan.w, r_scan.h)));

            // Wi-Fi list
            let mut ly = 114.0;
            if ui.wifi_list.is_empty() {
                let msg = if !ui.net_ov.note.is_empty() { &ui.net_ov.note } else { &ui.wifi_status };
                c.draw_text_clipped(&mut ui.fonts, msg, 14.0, ly + 8.0, 12.0, FontKind::Regular, pal.fg_muted, Some(pw as f32 - 28.0));
            } else {
                for (idx, net) in ui.wifi_list.iter().take(5).enumerate() {
                    let row = Rect::new(14.0, ly, pw as f32 - 28.0, 38.0);
                    let selected = ui.wifi_selected_ssid.as_deref() == Some(net.ssid.as_str());
                    c.fill_rounded_rect(row, 7.0, if selected { pal.bg_elevated } else { pal.bg_base });
                    if selected {
                        c.stroke_rounded_rect(row, 7.0, 1.1, pal.accent);
                    }
                    c.draw_text_clipped(
                        &mut ui.fonts,
                        &format!("{} {}", if net.in_use { "●" } else { "○" }, net.ssid),
                        row.x + 10.0,
                        row.y + 6.0,
                        12.5,
                        FontKind::Bold,
                        if net.in_use { pal.success } else { pal.fg_primary },
                        Some(row.w - 90.0),
                    );
                    c.draw_text(
                        &mut ui.fonts,
                        &format!("{}% • {}", net.signal, net.security),
                        row.x + 22.0,
                        row.y + 21.0,
                        10.5,
                        FontKind::Regular,
                        pal.fg_muted,
                    );
                    ui.popup_hits.push((PopupHit::WifiSelectSsid(idx), Rect::new(px + row.x, py + row.y, row.w, row.h)));
                    ly += 42.0;
                }
            }

            // Password input + Connect if SSID selected
            if let Some(ref ssid) = ui.wifi_selected_ssid {
                let py_box = ph as f32 - 90.0;
                let pw_r = Rect::new(14.0, py_box, pw as f32 - 122.0, 32.0);
                c.fill_rounded_rect(pw_r, 7.0, pal.bg_base);
                c.stroke_rounded_rect(pw_r, 7.0, 1.2, pal.accent);
                let masked: String = "•".repeat(ui.wifi_password_input.chars().count());
                let ptxt = if masked.is_empty() {
                    format!("Sandi '{ssid}'...")
                } else {
                    masked
                };
                c.draw_text_clipped(
                    &mut ui.fonts,
                    &ptxt,
                    pw_r.x + 10.0,
                    pw_r.y + 8.0,
                    12.0,
                    FontKind::Mono,
                    if ui.wifi_password_input.is_empty() { pal.fg_muted } else { pal.fg_primary },
                    Some(pw_r.w - 16.0),
                );
                let conn_r = Rect::new(pw as f32 - 102.0, py_box, 88.0, 32.0);
                c.fill_rounded_rect(conn_r, 7.0, pal.accent);
                c.draw_text(&mut ui.fonts, "Hubung", conn_r.x + 16.0, conn_r.y + 9.0, 12.0, FontKind::Bold, pal.contrast_on_accent());
                ui.popup_hits.push((PopupHit::WifiConnectSelected, Rect::new(px + conn_r.x, py + conn_r.y, conn_r.w, conn_r.h)));
            }

            // Bottom open Settings
            let btn_open = Rect::new(14.0, ph as f32 - 44.0, pw as f32 - 28.0, 32.0);
            c.fill_rounded_rect(btn_open, 7.0, pal.bg_elevated);
            c.draw_text(&mut ui.fonts, "⚙ Buka Pengaturan Wi-Fi & Hotspot Lengkap...", btn_open.x + 14.0, btn_open.y + 9.0, 12.0, FontKind::Bold, pal.accent_glow);
            ui.popup_hits.push((PopupHit::OpenSettingsTab("wifi"), Rect::new(px + btn_open.x, py + btn_open.y, btn_open.w, btn_open.h)));
            Some((px, py, pw as u32, ph as u32))
        }

        ActivePopup::BluetoothApplet => {
            let pw = 350;
            let ph = 370;
            let (px, py) = popup_origin(
                screen_w,
                screen_h,
                cfg.panel_position,
                cfg.panel_height,
                cfg.panel_floating,
                pw,
                ph,
                false,
            );
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;
            let full = Rect::new(0.0, 0.0, pw as f32, ph as f32);
            c.fill_rounded_rect(full, 12.0, pal.bg_surface);
            c.stroke_rounded_rect(full, 12.0, 1.5, pal.accent);

            c.draw_icon_bluetooth(Rect::new(14.0, 14.0, 22.0, 22.0), ui.bt_state.powered, pal.accent, pal.fg_muted);
            c.draw_text(&mut ui.fonts, "Bluetooth", 42.0, 16.0, 15.0, FontKind::Bold, pal.fg_primary);

            let r_pwr = Rect::new(14.0, 48.0, 108.0, 32.0);
            let r_disc = Rect::new(128.0, 48.0, 118.0, 32.0);
            let r_scan = Rect::new(252.0, 48.0, 84.0, 32.0);

            c.fill_rounded_rect(r_pwr, 7.0, if ui.bt_state.powered { pal.accent } else { pal.bg_elevated });
            c.draw_text(&mut ui.fonts, if ui.bt_state.powered { "Daya: ON" } else { "Daya: OFF" }, r_pwr.x + 18.0, r_pwr.y + 9.0, 12.0, FontKind::Bold, if ui.bt_state.powered { pal.contrast_on_accent() } else { pal.fg_primary });
            ui.popup_hits.push((PopupHit::BtTogglePower(!ui.bt_state.powered), Rect::new(px + r_pwr.x, py + r_pwr.y, r_pwr.w, r_pwr.h)));

            c.fill_rounded_rect(r_disc, 7.0, if ui.bt_state.discoverable { pal.success } else { pal.bg_elevated });
            c.draw_text(&mut ui.fonts, "Terlihat", r_disc.x + 30.0, r_disc.y + 9.0, 12.0, FontKind::Bold, if ui.bt_state.discoverable { [10, 14, 20, 255] } else { pal.fg_primary });
            ui.popup_hits.push((PopupHit::BtToggleDiscoverable(!ui.bt_state.discoverable), Rect::new(px + r_disc.x, py + r_disc.y, r_disc.w, r_disc.h)));

            c.fill_rounded_rect(r_scan, 7.0, pal.bg_elevated);
            c.draw_text(&mut ui.fonts, "↻ Pindai", r_scan.x + 14.0, r_scan.y + 9.0, 12.0, FontKind::Bold, pal.fg_primary);
            ui.popup_hits.push((PopupHit::BtScan, Rect::new(px + r_scan.x, py + r_scan.y, r_scan.w, r_scan.h)));

            if !ui.bt_state.available || ui.bt_state.devices.is_empty() {
                let msg = if !ui.bt_state.note.is_empty() {
                    ui.bt_state.note.clone()
                } else {
                    "Belum ada perangkat Bluetooth ditemukan.".to_string()
                };
                c.draw_text_clipped(&mut ui.fonts, &msg, 14.0, 100.0, 12.0, FontKind::Regular, pal.fg_muted, Some(pw as f32 - 28.0));
            } else {
                let mut dy = 92.0;
                for (idx, dev) in ui.bt_state.devices.iter().take(5).enumerate() {
                    let row = Rect::new(14.0, dy, pw as f32 - 28.0, 40.0);
                    c.fill_rounded_rect(row, 7.0, pal.bg_base);
                    c.draw_text_clipped(&mut ui.fonts, &dev.name, row.x + 10.0, row.y + 6.0, 12.5, FontKind::Bold, pal.fg_primary, Some(row.w - 98.0));
                    c.draw_text(
                        &mut ui.fonts,
                        if dev.connected { "Terhubung" } else if dev.paired { "Dipasangkan" } else { &dev.mac },
                        row.x + 10.0,
                        row.y + 22.0,
                        10.5,
                        FontKind::Regular,
                        if dev.connected { pal.success } else { pal.fg_muted },
                    );
                    let act_r = Rect::new(row.x + row.w - 84.0, row.y + 6.0, 76.0, 28.0);
                    c.fill_rounded_rect(act_r, 6.0, if dev.connected { pal.danger } else { pal.accent });
                    c.draw_text(
                        &mut ui.fonts,
                        if dev.connected { "Putus" } else { "Hubung" },
                        act_r.x + 14.0,
                        act_r.y + 7.0,
                        11.5,
                        FontKind::Bold,
                        if dev.connected { [255, 255, 255, 255] } else { pal.contrast_on_accent() },
                    );
                    ui.popup_hits.push((PopupHit::BtToggleDevice(idx), Rect::new(px + act_r.x, py + act_r.y, act_r.w, act_r.h)));
                    dy += 44.0;
                }
            }

            let btn_open = Rect::new(14.0, ph as f32 - 44.0, pw as f32 - 28.0, 32.0);
            c.fill_rounded_rect(btn_open, 7.0, pal.bg_elevated);
            c.draw_text(&mut ui.fonts, "⚙ Buka Pengaturan Bluetooth Lengkap...", btn_open.x + 16.0, btn_open.y + 9.0, 12.0, FontKind::Bold, pal.accent_glow);
            ui.popup_hits.push((PopupHit::OpenSettingsTab("bluetooth"), Rect::new(px + btn_open.x, py + btn_open.y, btn_open.w, btn_open.h)));
            Some((px, py, pw as u32, ph as u32))
        }

        ActivePopup::AudioApplet => {
            let pw = 320;
            let ph = 195;
            let (px, py) = popup_origin(
                screen_w,
                screen_h,
                cfg.panel_position,
                cfg.panel_height,
                cfg.panel_floating,
                pw,
                ph,
                false,
            );
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;
            let full = Rect::new(0.0, 0.0, pw as f32, ph as f32);
            c.fill_rounded_rect(full, 12.0, pal.bg_surface);
            c.stroke_rounded_rect(full, 12.0, 1.5, pal.accent);

            c.draw_icon_volume(Rect::new(14.0, 14.0, 22.0, 22.0), ui.audio_state.volume_pct, ui.audio_state.muted, pal.accent, pal.fg_muted);
            c.draw_text(&mut ui.fonts, &format!("Audio • {}%", ui.audio_state.volume_pct), 44.0, 16.0, 15.0, FontKind::Bold, pal.fg_primary);
            c.draw_text_clipped(&mut ui.fonts, &format!("{} ({})", ui.audio_state.sink_name, ui.audio_state.backend), 14.0, 44.0, 11.5, FontKind::Regular, pal.fg_muted, Some(pw as f32 - 28.0));

            // Clickable volume bar
            let bar = Rect::new(14.0, 74.0, pw as f32 - 28.0, 22.0);
            c.fill_rounded_rect(bar, 11.0, pal.bg_base);
            let fill_w = (bar.w * (ui.audio_state.volume_pct as f32 / 100.0)).max(8.0);
            c.fill_rounded_rect(Rect::new(bar.x, bar.y, fill_w, bar.h), 11.0, if ui.audio_state.muted { pal.fg_muted } else { pal.accent });
            ui.popup_hits.push((PopupHit::AudioSlider(Rect::new(px + bar.x, py + bar.y, bar.w, bar.h)), Rect::new(px + bar.x, py + bar.y, bar.w, bar.h)));

            let mute_r = Rect::new(14.0, 110.0, pw as f32 - 28.0, 30.0);
            c.fill_rounded_rect(mute_r, 7.0, if ui.audio_state.muted { pal.danger } else { pal.bg_elevated });
            c.draw_text(
                &mut ui.fonts,
                if ui.audio_state.muted { "🔇 Sedang Dibisukan (Klik untuk Bunyikan)" } else { "🔊 Bisukan Audio (Mute)" },
                mute_r.x + 14.0,
                mute_r.y + 8.0,
                11.5,
                FontKind::Bold,
                if ui.audio_state.muted { [255, 255, 255, 255] } else { pal.fg_primary },
            );
            ui.popup_hits.push((PopupHit::AudioMuteToggle, Rect::new(px + mute_r.x, py + mute_r.y, mute_r.w, mute_r.h)));

            let btn_open = Rect::new(14.0, ph as f32 - 42.0, pw as f32 - 28.0, 30.0);
            c.fill_rounded_rect(btn_open, 7.0, pal.bg_elevated);
            c.draw_text(&mut ui.fonts, "⚙ Buka Pengaturan Audio Lengkap...", btn_open.x + 14.0, btn_open.y + 8.0, 11.5, FontKind::Bold, pal.accent_glow);
            ui.popup_hits.push((PopupHit::OpenSettingsTab("audio"), Rect::new(px + btn_open.x, py + btn_open.y, btn_open.w, btn_open.h)));
            Some((px, py, pw as u32, ph as u32))
        }

        ActivePopup::PowerApplet => {
            let pw = 320;
            let ph = 270;
            let (px, py) = popup_origin(
                screen_w,
                screen_h,
                cfg.panel_position,
                cfg.panel_height,
                cfg.panel_floating,
                pw,
                ph,
                false,
            );
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;
            let full = Rect::new(0.0, 0.0, pw as f32, ph as f32);
            c.fill_rounded_rect(full, 12.0, pal.bg_surface);
            c.stroke_rounded_rect(full, 12.0, 1.5, pal.accent);

            let bat_txt = match ui.power_state.battery_pct {
                Some(p) => format!("Baterai: {p}%{}", if ui.power_state.charging { " (Mengisi)" } else { "" }),
                None => "Sumber Daya: AC / VMware".to_string(),
            };
            c.draw_text(&mut ui.fonts, "Daya & Kecerahan Layar", 14.0, 14.0, 14.5, FontKind::Bold, pal.fg_primary);
            c.draw_text(&mut ui.fonts, &bat_txt, 14.0, 38.0, 11.5, FontKind::Regular, pal.accent_glow);

            c.draw_text(&mut ui.fonts, &format!("Kecerahan: {}%", cfg.brightness_pct), 14.0, 62.0, 12.0, FontKind::Bold, pal.fg_primary);
            let b_bar = Rect::new(14.0, 84.0, pw as f32 - 28.0, 20.0);
            c.fill_rounded_rect(b_bar, 10.0, pal.bg_base);
            let fw = (b_bar.w * ((cfg.brightness_pct.saturating_sub(25)) as f32 / 75.0)).max(12.0);
            c.fill_rounded_rect(Rect::new(b_bar.x, b_bar.y, fw, b_bar.h), 10.0, pal.warning);
            ui.popup_hits.push((PopupHit::BrightnessSlider(Rect::new(px + b_bar.x, py + b_bar.y, b_bar.w, b_bar.h)), Rect::new(px + b_bar.x, py + b_bar.y, b_bar.w, b_bar.h)));

            let nl_r = Rect::new(14.0, 116.0, pw as f32 - 28.0, 30.0);
            c.fill_rounded_rect(nl_r, 7.0, if cfg.night_light { pal.warning } else { pal.bg_elevated });
            c.draw_text(
                &mut ui.fonts,
                if cfg.night_light { "🌙 Night Light (Cahaya Hangat): AKTIF" } else { "🌙 Night Light (Filter Biru): MATI" },
                nl_r.x + 12.0,
                nl_r.y + 8.0,
                11.5,
                FontKind::Bold,
                if cfg.night_light { [10, 14, 20, 255] } else { pal.fg_primary },
            );
            ui.popup_hits.push((PopupHit::NightLightToggle, Rect::new(px + nl_r.x, py + nl_r.y, nl_r.w, nl_r.h)));

            c.draw_text(&mut ui.fonts, "Profil Daya:", 14.0, 156.0, 11.5, FontKind::Bold, pal.fg_muted);
            for (i, (id, lbl)) in [("powersaver", "Hemat"), ("balanced", "Seimbang"), ("performance", "Performa")].iter().enumerate() {
                let pr = Rect::new(14.0 + (i as f32) * 98.0, 176.0, 92.0, 30.0);
                let act = cfg.power_profile == *id;
                c.fill_rounded_rect(pr, 7.0, if act { pal.accent } else { pal.bg_elevated });
                c.draw_text(&mut ui.fonts, lbl, pr.x + 14.0, pr.y + 8.0, 11.5, FontKind::Bold, if act { pal.contrast_on_accent() } else { pal.fg_primary });
                ui.popup_hits.push((PopupHit::PowerProfile(id), Rect::new(px + pr.x, py + pr.y, pr.w, pr.h)));
            }

            let act_btns = [
                ("Kunci", KickoffAction::LockScreen, pal.accent_glow),
                ("Logout", KickoffAction::Logout, pal.warning),
                ("Reboot", KickoffAction::Reboot, pal.fg_primary),
                ("Matikan", KickoffAction::PowerOff, pal.danger),
            ];
            for (i, (lbl, act, col)) in act_btns.iter().enumerate() {
                let br = Rect::new(14.0 + (i as f32) * 74.0, ph as f32 - 44.0, 68.0, 30.0);
                c.fill_rounded_rect(br, 7.0, pal.bg_elevated);
                c.draw_text(&mut ui.fonts, lbl, br.x + 10.0, br.y + 8.0, 11.0, FontKind::Bold, *col);
                ui.popup_hits.push((PopupHit::KickoffExec(act.clone()), Rect::new(px + br.x, py + br.y, br.w, br.h)));
            }
            Some((px, py, pw as u32, ph as u32))
        }

        ActivePopup::NotificationCenter => {
            let pw = 350;
            let ph = 370;
            let (px, py) = popup_origin(
                screen_w,
                screen_h,
                cfg.panel_position,
                cfg.panel_height,
                cfg.panel_floating,
                pw,
                ph,
                false,
            );
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;
            let full = Rect::new(0.0, 0.0, pw as f32, ph as f32);
            c.fill_rounded_rect(full, 12.0, pal.bg_surface);
            c.stroke_rounded_rect(full, 12.0, 1.5, pal.accent);

            c.draw_text(&mut ui.fonts, "Pusat Notifikasi", 14.0, 14.0, 15.0, FontKind::Bold, pal.fg_primary);
            let clr = Rect::new(pw as f32 - 110.0, 10.0, 96.0, 28.0);
            c.fill_rounded_rect(clr, 7.0, pal.bg_elevated);
            c.draw_text(&mut ui.fonts, "Bersihkan", clr.x + 14.0, clr.y + 7.0, 11.5, FontKind::Bold, pal.danger);
            ui.popup_hits.push((PopupHit::ClearNotifications, Rect::new(px + clr.x, py + clr.y, clr.w, clr.h)));

            if ui.notifications.is_empty() {
                c.draw_text(&mut ui.fonts, "Belum ada notifikasi baru.", 14.0, 70.0, 12.5, FontKind::Regular, pal.fg_muted);
            } else {
                let mut ny = 52.0;
                for item in ui.notifications.iter().rev().take(6) {
                    let row = Rect::new(14.0, ny, pw as f32 - 28.0, 48.0);
                    c.fill_rounded_rect(row, 8.0, pal.bg_base);
                    c.draw_text_clipped(&mut ui.fonts, &item.title, row.x + 10.0, row.y + 6.0, 12.0, FontKind::Bold, pal.accent_glow, Some(row.w - 64.0));
                    c.draw_text(&mut ui.fonts, &item.time_str, row.x + row.w - 46.0, row.y + 6.0, 10.5, FontKind::Mono, pal.fg_muted);
                    c.draw_text_clipped(&mut ui.fonts, &item.body, row.x + 10.0, row.y + 24.0, 11.0, FontKind::Regular, pal.fg_primary, Some(row.w - 20.0));
                    ny += 52.0;
                }
            }
            Some((px, py, pw as u32, ph as u32))
        }

        ActivePopup::CalendarPopup => {
            let pw = 310;
            let ph = 310;
            let (px, py) = popup_origin(
                screen_w,
                screen_h,
                cfg.panel_position,
                cfg.panel_height,
                cfg.panel_floating,
                pw,
                ph,
                false,
            );
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;
            let full = Rect::new(0.0, 0.0, pw as f32, ph as f32);
            c.fill_rounded_rect(full, 12.0, pal.bg_surface);
            c.stroke_rounded_rect(full, 12.0, 1.5, pal.accent);

            let (hr, min, sec, date_str) = local_time_hms();
            c.draw_text(&mut ui.fonts, &format!("{hr:02}:{min:02}:{sec:02}"), 16.0, 14.0, 22.0, FontKind::Bold, pal.accent_glow);
            c.draw_text(&mut ui.fonts, &date_str, 16.0, 42.0, 12.0, FontKind::Regular, pal.fg_muted);

            let (cy, cm, dim, first, today) = local_calendar_month(ui.cal_year, ui.cal_month);
            let prev_r = Rect::new(16.0, 70.0, 28.0, 26.0);
            let next_r = Rect::new(pw as f32 - 44.0, 70.0, 28.0, 26.0);
            c.fill_rounded_rect(prev_r, 6.0, pal.bg_elevated);
            c.fill_rounded_rect(next_r, 6.0, pal.bg_elevated);
            c.draw_text(&mut ui.fonts, "<", prev_r.x + 9.0, prev_r.y + 5.0, 13.0, FontKind::Bold, pal.fg_primary);
            c.draw_text(&mut ui.fonts, ">", next_r.x + 9.0, next_r.y + 5.0, 13.0, FontKind::Bold, pal.fg_primary);
            ui.popup_hits.push((PopupHit::CalMonthDelta(-1), Rect::new(px + prev_r.x, py + prev_r.y, prev_r.w, prev_r.h)));
            ui.popup_hits.push((PopupHit::CalMonthDelta(1), Rect::new(px + next_r.x, py + next_r.y, next_r.w, next_r.h)));

            let mtitle = format!("{} {cy}", month_name_id(cm));
            let mtw = ui.fonts.measure_text(&mtitle, 13.5, FontKind::Bold);
            c.draw_text(&mut ui.fonts, &mtitle, (pw as f32 - mtw) * 0.5, 74.0, 13.5, FontKind::Bold, pal.fg_primary);

            let cell_w = 39.0;
            let start_x = 18.0;
            for (i, d) in ["Min", "Sen", "Sel", "Rab", "Kam", "Jum", "Sab"].iter().enumerate() {
                c.draw_text(&mut ui.fonts, d, start_x + (i as f32) * cell_w + 6.0, 106.0, 11.0, FontKind::Bold, pal.fg_muted);
            }
            for day in 1..=dim {
                let slot = first + day - 1;
                let col = (slot % 7) as f32;
                let row = (slot / 7) as f32;
                let dr = Rect::new(start_x + col * cell_w, 128.0 + row * 28.0, 34.0, 24.0);
                let is_today = day == today;
                if is_today {
                    c.fill_rounded_rect(dr, 6.0, pal.accent);
                }
                c.draw_text(
                    &mut ui.fonts,
                    &format!("{day:2}"),
                    dr.x + 8.0,
                    dr.y + 5.0,
                    11.5,
                    FontKind::Bold,
                    if is_today { pal.contrast_on_accent() } else { pal.fg_primary },
                );
            }
            Some((px, py, pw as u32, ph as u32))
        }

        ActivePopup::DesktopContextMenu { x, y } => {
            let pw = 232;
            let ph = 248;
            let px = x.clamp(8, (screen_w - pw - 8).max(8)) as f32;
            let py = y.clamp(8, (screen_h - ph - cfg.panel_height - 16).max(8)) as f32;
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;
            let full = Rect::new(0.0, 0.0, pw as f32, ph as f32);
            c.fill_rounded_rect(full, 10.0, pal.bg_surface);
            c.stroke_rounded_rect(full, 10.0, 1.4, pal.accent);

            let items = [
                (">_ Buka Karsa Terminal", KickoffAction::LaunchBin("/usr/local/bin/karsa-term", &[])),
                ("📁 Buka Karsa Berkas", KickoffAction::LaunchBin("/usr/local/bin/karsa-files", &[])),
                ("✎ Buka Karsa Editor", KickoffAction::LaunchBin("/usr/local/bin/karsa-editor", &[])),
                ("🎨 Tema & Wallpaper...", KickoffAction::LaunchBin("/usr/local/bin/karsa-settings", &["--tab", "theme"])),
                ("⊞ Konfigurasi Panel & WM...", KickoffAction::LaunchBin("/usr/local/bin/karsa-settings", &["--tab", "panel"])),
                ("❐ Toggle Tiling / Floating", KickoffAction::ToggleLayout),
                ("🔒 Kunci Layar (Lock)", KickoffAction::LockScreen),
            ];
            for (i, (lbl, act)) in items.iter().enumerate() {
                let rr = Rect::new(8.0, 8.0 + (i as f32) * 33.0, pw as f32 - 16.0, 29.0);
                c.fill_rounded_rect(rr, 6.0, pal.bg_elevated);
                c.draw_text(&mut ui.fonts, lbl, rr.x + 10.0, rr.y + 7.0, 12.0, FontKind::Bold, pal.fg_primary);
                ui.popup_hits.push((PopupHit::KickoffExec(act.clone()), Rect::new(px + rr.x, py + rr.y, rr.w, rr.h)));
            }
            Some((px, py, pw as u32, ph as u32))
        }
    }
}

pub fn initial_calendar() -> (i32, u32) {
    let (y, m, _) = local_date_parts();
    (y, m)
}

pub fn step_calendar(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta;
    let ny = total.div_euclid(12);
    let nm = (total.rem_euclid(12) + 1) as u32;
    (ny, nm)
}

pub fn refresh_tray_async(tx: std::sync::mpsc::Sender<crate::state::AsyncShellUpdate>, cfg_brightness: u8) {
    std::thread::spawn(move || {
        let net = sysctl::get_network_overview();
        let _ = tx.send(crate::state::AsyncShellUpdate::NetworkOverview(net));
        let bt = sysctl::get_bluetooth_state();
        let _ = tx.send(crate::state::AsyncShellUpdate::Bluetooth(bt));
        let aud = sysctl::get_audio_state();
        let _ = tx.send(crate::state::AsyncShellUpdate::Audio(aud));
        let pwr = sysctl::get_power_state(cfg_brightness);
        let _ = tx.send(crate::state::AsyncShellUpdate::Power(pwr));
    });
}
