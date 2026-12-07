use crate::shell::{eval_calc, PopupHit, ShellUi};
use crate::state::{KarsaState, SnapZone};
use karsa_core::{
    format_clock_hm, local_calendar_month, local_date_parts, local_time_hms, month_name_localized,
    pasaran_jawa_name, push_notification, sysctl, weekday_name_localized, weekday_sun0,
    KarsaConfig, PanelPosition,
};
use karsa_ui::{FontKind, Rect};
use smithay::reexports::wayland_server::backend::ObjectId;
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActivePopup {
    None,
    StartMenu,
    QuickSettings,
    NetworkApplet,
    BluetoothApplet,
    NotifyCalendar,
    SnapFlyout,
    TaskView,
    DesktopContextMenu { x: i32, y: i32 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StartTab {
    Disematkan,
    Semua,
    Pengaturan,
    Sistem,
}

#[derive(Clone, Debug)]
pub enum StartAction {
    LaunchTerminal,
    LaunchFileManager,
    LaunchTextEditor,
    LaunchMonitor,
    LaunchSettings(Option<&'static str>),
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
pub struct StartItem {
    pub title: String,
    pub subtitle: String,
    pub tag: &'static str,
    pub action: StartAction,
}

pub fn popup_origin_aligned(
    screen_w: i32,
    screen_h: i32,
    panel_pos: PanelPosition,
    panel_h: i32,
    panel_floating: bool,
    pw: i32,
    ph: i32,
    mode: &'static str, // "center", "left", "right"
) -> (f32, f32) {
    let margin = if panel_floating { 12 } else { 8 };
    let x = match mode {
        "center" => ((screen_w - pw) / 2).max(8) as f32,
        "left" => margin as f32,
        _ => (screen_w - pw - margin).max(8) as f32,
    };
    let y = match panel_pos {
        PanelPosition::Bottom => (screen_h - panel_h - margin - ph - 8).max(8) as f32,
        PanelPosition::Top => (panel_h + margin + 8) as f32,
    };
    (x, y)
}

pub fn build_start_items(tab: StartTab, query: &str) -> Vec<StartItem> {
    let q = query.trim();
    if let Some(expr) = q.strip_prefix('=') {
        let trimmed = expr.trim();
        let res = eval_calc(trimmed)
            .map(|v| format!("Hasil: {v}"))
            .unwrap_or_else(|| "Ketik rumus, mis. = 1024 * 8".to_string());
        return vec![StartItem {
            title: format!("Kalkulator Cepat: {trimmed}"),
            subtitle: res,
            tag: "HITUNG",
            action: StartAction::Noop,
        }];
    }
    let mut out = Vec::new();
    if let Some(sh) = q.strip_prefix('!') {
        let cmd = sh.trim();
        out.push(StartItem {
            title: format!("Jalankan Fish / Shell: {cmd}"),
            subtitle: "Eksekusi perintah shell secara langsung".to_string(),
            tag: "FISH",
            action: StartAction::RunShell(cmd.to_string()),
        });
    }

    let mut catalog: Vec<(StartTab, StartItem)> = vec![
        (
            StartTab::Disematkan,
            StartItem {
                title: "Konsole (Fish Shell)".to_string(),
                subtitle: "Terminal modern KDE dengan Fish Shell interaktif (Win+Enter)".to_string(),
                tag: "APP",
                action: StartAction::LaunchTerminal,
            },
        ),
        (
            StartTab::Disematkan,
            StartItem {
                title: "Dolphin File Manager".to_string(),
                subtitle: "Manajer berkas KDE lengkap dengan tab & pratinjau (Win+E)".to_string(),
                tag: "APP",
                action: StartAction::LaunchFileManager,
            },
        ),
        (
            StartTab::Disematkan,
            StartItem {
                title: "Kate Text Editor".to_string(),
                subtitle: "Editor kode & teks multi-tab dengan highlight sintaks (Win+K)".to_string(),
                tag: "APP",
                action: StartAction::LaunchTextEditor,
            },
        ),
        (
            StartTab::Disematkan,
            StartItem {
                title: "Pengaturan Sistem (17 Modul)".to_string(),
                subtitle: "Pusat kontrol Windows 11 Modern lengkap (Win+I)".to_string(),
                tag: "SET",
                action: StartAction::LaunchSettings(None),
            },
        ),
        (
            StartTab::Disematkan,
            StartItem {
                title: "Monitor Sistem (Task Manager)".to_string(),
                subtitle: "Grafik CPU, RAM, Disk & pengelola proses (Ctrl+Shift+Esc)".to_string(),
                tag: "SYS",
                action: StartAction::LaunchMonitor,
            },
        ),
    ];

    let kcm_entries: &[(&str, &str, &str)] = &[
        ("mouse", "1. Mouse & Touchpad", "Tombol utama, kecepatan kursor, tap-to-click, natural scroll"),
        ("keyboard", "2. Keyboard", "Layout US/ID, kecepatan ulang tombol, pintasan Windows 11"),
        ("sound", "3. Sound (Audio)", "Volume output, mikrofon input, mixer PipeWire/ALSA"),
        ("display", "4. Display & Monitor", "Resolusi layar KMS, skala UI, kecerahan & Cahaya Malam"),
        ("a11y", "5. Aksesibilitas", "Kontras tinggi, ukuran teks, sticky keys, kurangi transparansi"),
        ("bluetooth", "6. Bluetooth", "Daya Bluetooth, pindai perangkat, pairing & koneksi"),
        ("network", "7. Wi-Fi & Internet", "Pindai SSID Wi-Fi, Mobile Hotspot, Mode Pesawat & DNS"),
        ("wallpaper", "8. Wallpaper & Tema", "Windows 11 Bloom, Batik Nusantara, PNG kustom & Mica"),
        ("fonts", "9. Teks & Font", "Font antarmuka & monospace Konsole/Kate, ukuran & hinting"),
        ("notifications", "10. Notifikasi", "Jangan Ganggu (DND), izin banner per aplikasi"),
        ("wm", "11. Pengelolaan Jendela", "Snap Layouts, Floating/Tiling, sudut membulat & Taskbar"),
        ("lockscreen", "12. Penguncian Layar", "Timeout kunci otomatis, wallpaper kunci & status jam"),
        ("permissions", "13. Perizinan Aplikasi", "Kontrol privasi kamera, mikrofon, rekam layar & lokasi"),
        ("region", "14. Wilayah & Bahasa", "Bahasa Indonesia / English & format regional lokal"),
        ("datetime", "15. Tanggal & Waktu", "Sinkronisasi NTP, WIB/WITA/WIT, 24-jam & Pasaran Jawa"),
        ("about", "16. Tentang Sistem", "Spesifikasi CPU/RAM/GPU, versi KarsaOS & ubah hostname"),
        ("power", "17. Pengelolaan Daya", "Profil daya Hemat/Seimbang/Performa, layar mati & tidur"),
    ];

    for (slug, title, desc) in kcm_entries {
        catalog.push((
            StartTab::Pengaturan,
            StartItem {
                title: (*title).to_string(),
                subtitle: (*desc).to_string(),
                tag: "KCM",
                action: StartAction::LaunchSettings(Some(slug)),
            },
        ));
    }

    catalog.extend([
        (
            StartTab::Sistem,
            StartItem {
                title: "Tema Windows 11 Dark (Mica)".to_string(),
                subtitle: "Aktifkan mode gelap Windows 11 & sinkronkan ke KDE".to_string(),
                tag: "TEMA",
                action: StartAction::SwitchTheme("win11_dark"),
            },
        ),
        (
            StartTab::Sistem,
            StartItem {
                title: "Tema Windows 11 Light (Mica)".to_string(),
                subtitle: "Aktifkan mode terang Windows 11 & sinkronkan ke KDE".to_string(),
                tag: "TEMA",
                action: StartAction::SwitchTheme("win11_light"),
            },
        ),
        (
            StartTab::Sistem,
            StartItem {
                title: "Toggle Mode Floating / Hybrid Tiling".to_string(),
                subtitle: "Ubah tata letak jendela desktop aktif (Win+T)".to_string(),
                tag: "WM",
                action: StartAction::ToggleLayout,
            },
        ),
        (
            StartTab::Sistem,
            StartItem {
                title: "Kunci Layar (Win+L)".to_string(),
                subtitle: "Kunci sesi KarsaDE dengan autentikasi PAM".to_string(),
                tag: "SESI",
                action: StartAction::LockScreen,
            },
        ),
    ]);

    let ql = q.to_lowercase();
    for (cat, item) in catalog {
        if !ql.is_empty() {
            if item.title.to_lowercase().contains(&ql)
                || item.subtitle.to_lowercase().contains(&ql)
                || item.tag.to_lowercase().contains(&ql)
            {
                out.push(item);
            }
        } else if tab == StartTab::Semua || tab == cat {
            out.push(item);
        }
    }
    out
}

pub fn execute_start_action(state: &mut KarsaState, action: StartAction) {
    state.shell.active_popup = ActivePopup::None;
    match action {
        StartAction::LaunchTerminal => state.spawn_terminal(),
        StartAction::LaunchFileManager => state.spawn_file_manager(),
        StartAction::LaunchTextEditor => state.spawn_text_editor(),
        StartAction::LaunchMonitor => state.spawn_monitor(),
        StartAction::LaunchSettings(tab) => state.spawn_settings(tab),
        StartAction::ToggleLayout => state.toggle_workspace_layout(),
        StartAction::SwitchTheme(preset) => {
            state.config.theme_preset = preset.to_string();
            state.config.high_contrast = false;
            let _ = state.config.save();
            push_notification(
                "theme",
                "Tema Diperbarui",
                &format!("Tema aktif: {preset} (tersinkron ke Dolphin/Kate/Konsole)"),
            );
        }
        StartAction::RunShell(cmd) => {
            if !cmd.is_empty() {
                let shell_bin = if std::path::Path::new("/usr/bin/fish").exists() {
                    "/usr/bin/fish"
                } else {
                    "/bin/sh"
                };
                let _ = Command::new(shell_bin).args(["-c", &cmd]).spawn();
                push_notification("shell", "Perintah Dijalankan", &cmd);
            }
        }
        StartAction::LockScreen => {
            state.locked = true;
            state.lock_password.clear();
            state.lock_error = None;
        }
        StartAction::Logout => {
            state.should_quit = true;
        }
        StartAction::Reboot => {
            let _ = Command::new("/bin/systemctl").arg("reboot").spawn();
        }
        StartAction::PowerOff => {
            let _ = Command::new("/bin/systemctl").arg("poweroff").spawn();
        }
        StartAction::Noop => {}
    }
    state.needs_redraw = true;
}

#[allow(clippy::too_many_arguments)]
pub fn render_active_popup(
    ui: &mut ShellUi,
    screen_w: i32,
    screen_h: i32,
    cfg: &KarsaConfig,
    active_ws: usize,
    ws_counts: [usize; 4],
    tasks: &[(ObjectId, String, String, bool, bool)],
) -> Option<(f32, f32, u32, u32)> {
    let pal = cfg.palette();
    ui.popup_hits.clear();

    match ui.active_popup.clone() {
        ActivePopup::None => None,

        ActivePopup::StartMenu => {
            let pw = 580.min(screen_w - 16);
            let ph = 532.min(screen_h - cfg.panel_height - 24);
            let align = if cfg.taskbar_alignment == "left" {
                "left"
            } else {
                "center"
            };
            let (px, py) = popup_origin_aligned(
                screen_w,
                screen_h,
                cfg.panel_position,
                cfg.panel_height,
                cfg.panel_floating,
                pw,
                ph,
                align,
            );
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);

            ui.start_items = build_start_items(ui.start_tab, &ui.start_query);
            if ui.start_selected >= ui.start_items.len() {
                ui.start_selected = 0;
            }

            let c = &mut ui.popup_canvas;
            let full = Rect::new(0.0, 0.0, pw as f32, ph as f32);
            let mut bg = pal.bg_surface;
            bg[3] = if cfg.mica_transparency && !cfg.reduce_transparency {
                242
            } else {
                255
            };
            c.fill_rounded_rect(full, 12.0, bg);
            c.stroke_rounded_rect(full, 12.0, 1.4, pal.border_subtle);

            // Top Search Pill (Windows 11 Start Search)
            let sbox = Rect::new(24.0, 20.0, pw as f32 - 48.0, 38.0);
            c.fill_rounded_rect(sbox, 19.0, pal.bg_base);
            c.stroke_rounded_rect(sbox, 19.0, 1.4, pal.accent);
            c.draw_icon_search(
                Rect::new(sbox.x + 13.0, sbox.y + 10.0, 18.0, 18.0),
                pal.fg_primary,
                pal.accent,
            );
            let stxt = if ui.start_query.is_empty() {
                "Cari aplikasi, 17 pengaturan, '= 24*7', atau '! fish'...".to_string()
            } else {
                format!("{}|", ui.start_query)
            };
            c.draw_text_clipped(
                &mut ui.fonts,
                &stxt,
                sbox.x + 40.0,
                sbox.y + 11.0,
                13.0,
                if ui.start_query.is_empty() {
                    FontKind::Regular
                } else {
                    FontKind::Bold
                },
                if ui.start_query.is_empty() {
                    pal.fg_muted
                } else {
                    pal.fg_primary
                },
                Some(sbox.w - 54.0),
            );

            // Category Pills
            let tabs = [
                (StartTab::Disematkan, "Disematkan"),
                (StartTab::Pengaturan, "17 Pengaturan"),
                (StartTab::Semua, "Semua Aplikasi"),
                (StartTab::Sistem, "Sistem & Tema"),
            ];
            let tab_w = (pw as f32 - 48.0 - 24.0) / 4.0;
            for (idx, (t, lbl)) in tabs.iter().enumerate() {
                let tr = Rect::new(24.0 + (idx as f32) * (tab_w + 8.0), 70.0, tab_w, 30.0);
                let active = ui.start_tab == *t && ui.start_query.is_empty();
                c.fill_rounded_rect(
                    tr,
                    8.0,
                    if active { pal.accent } else { pal.bg_elevated },
                );
                let lw = ui.fonts.measure_text(lbl, 12.0, FontKind::Bold);
                c.draw_text(
                    &mut ui.fonts,
                    lbl,
                    tr.x + (tr.w - lw) * 0.5,
                    tr.y + 8.0,
                    12.0,
                    FontKind::Bold,
                    if active {
                        pal.contrast_on_accent()
                    } else {
                        pal.fg_primary
                    },
                );
                ui.popup_hits.push((
                    PopupHit::StartSelectTab(*t),
                    Rect::new(px + tr.x, py + tr.y, tr.w, tr.h),
                ));
            }

            // Item rows (Windows 11 list / cards)
            let max_rows = ((ph - 180) / 50).max(3) as usize;
            let scroll_start = if ui.start_selected >= max_rows {
                ui.start_selected + 1 - max_rows
            } else {
                0
            };
            for (vis_idx, (real_idx, item)) in ui
                .start_items
                .iter()
                .enumerate()
                .skip(scroll_start)
                .take(max_rows)
                .enumerate()
            {
                let ry = 112.0 + (vis_idx as f32) * 50.0;
                let rr = Rect::new(24.0, ry, pw as f32 - 48.0, 44.0);
                let sel = real_idx == ui.start_selected;
                c.fill_rounded_rect(
                    rr,
                    8.0,
                    if sel { pal.bg_elevated } else { pal.bg_base },
                );
                if sel {
                    c.stroke_rounded_rect(rr, 8.0, 1.4, pal.accent);
                    c.fill_rounded_rect(
                        Rect::new(rr.x + 3.0, rr.y + 10.0, 3.5, rr.h - 20.0),
                        2.0,
                        pal.accent,
                    );
                }

                // Icon badge
                let ir = Rect::new(rr.x + 12.0, rr.y + 9.0, 26.0, 26.0);
                match item.action {
                    StartAction::LaunchTerminal => {
                        c.draw_icon_konsole(ir, pal.accent, pal.fg_primary)
                    }
                    StartAction::LaunchFileManager => c.draw_icon_dolphin(ir, pal.accent),
                    StartAction::LaunchTextEditor => {
                        c.draw_icon_kate(ir, pal.accent, pal.fg_primary)
                    }
                    StartAction::LaunchMonitor => {
                        c.draw_icon_monitor(ir, pal.accent, pal.fg_primary)
                    }
                    StartAction::LaunchSettings(_) => {
                        c.draw_icon_settings(ir, pal.accent, pal.bg_surface)
                    }
                    _ => c.draw_icon_win11_start(ir, pal.accent, pal.accent_glow),
                }

                c.draw_text_clipped(
                    &mut ui.fonts,
                    &item.title,
                    rr.x + 48.0,
                    rr.y + 6.0,
                    13.0,
                    FontKind::Bold,
                    pal.fg_primary,
                    Some(rr.w - 110.0),
                );
                c.draw_text_clipped(
                    &mut ui.fonts,
                    &item.subtitle,
                    rr.x + 48.0,
                    rr.y + 24.0,
                    11.0,
                    FontKind::Regular,
                    pal.fg_muted,
                    Some(rr.w - 110.0),
                );

                let tag_r = Rect::new(rr.x + rr.w - 54.0, rr.y + 12.0, 44.0, 20.0);
                c.fill_rounded_rect(tag_r, 5.0, pal.bg_surface);
                let tw = ui.fonts.measure_text(item.tag, 10.0, FontKind::Bold);
                c.draw_text(
                    &mut ui.fonts,
                    item.tag,
                    tag_r.x + (tag_r.w - tw) * 0.5,
                    tag_r.y + 4.5,
                    10.0,
                    FontKind::Bold,
                    pal.accent,
                );

                ui.popup_hits.push((
                    PopupHit::StartRunIdx(real_idx),
                    Rect::new(px + rr.x, py + rr.y, rr.w, rr.h),
                ));
            }

            // Bottom Windows 11 Start Footer Bar (User Profile + Session Power Buttons)
            let fy = ph as f32 - 54.0;
            c.fill_rect(
                Rect::new(0.0, fy - 6.0, pw as f32, 1.0),
                pal.border_subtle,
            );
            let user_name = std::env::var("USER").unwrap_or_else(|_| "karsa".to_string());
            c.fill_circle(38.0, fy + 18.0, 14.0, pal.bg_elevated);
            c.stroke_circle(38.0, fy + 18.0, 14.0, 1.4, pal.accent);
            c.draw_text(
                &mut ui.fonts,
                "K",
                33.5,
                fy + 11.0,
                13.0,
                FontKind::Bold,
                pal.accent,
            );
            c.draw_text(
                &mut ui.fonts,
                &format!("{user_name}  •  KarsaOS Nusantara"),
                60.0,
                fy + 11.0,
                12.5,
                FontKind::Bold,
                pal.fg_primary,
            );

            let actions = [
                ("🔒 Kunci", StartAction::LockScreen, pal.bg_elevated, pal.fg_primary),
                ("⇥ Keluar", StartAction::Logout, pal.bg_elevated, pal.fg_primary),
                ("↻ Reboot", StartAction::Reboot, pal.bg_elevated, pal.warning),
                ("⏻ Daya", StartAction::PowerOff, pal.danger, [255, 255, 255, 255]),
            ];
            let mut bx = pw as f32 - 24.0;
            for (lbl, act, bg_c, fg_c) in actions.into_iter().rev() {
                let bw = 74.0;
                bx -= bw;
                let br = Rect::new(bx, fy + 3.0, bw, 30.0);
                c.fill_rounded_rect(br, 7.0, bg_c);
                let lw = ui.fonts.measure_text(lbl, 11.5, FontKind::Bold);
                c.draw_text(
                    &mut ui.fonts,
                    lbl,
                    br.x + (br.w - lw) * 0.5,
                    br.y + 8.0,
                    11.5,
                    FontKind::Bold,
                    fg_c,
                );
                ui.popup_hits.push((
                    PopupHit::StartExec(act),
                    Rect::new(px + br.x, py + br.y, br.w, br.h),
                ));
                bx -= 6.0;
            }

            Some((px, py, pw as u32, ph as u32))
        }

        ActivePopup::QuickSettings => {
            let pw = 360;
            let ph = 414;
            let (px, py) = popup_origin_aligned(
                screen_w,
                screen_h,
                cfg.panel_position,
                cfg.panel_height,
                cfg.panel_floating,
                pw,
                ph,
                "right",
            );
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;
            let full = Rect::new(0.0, 0.0, pw as f32, ph as f32);
            c.draw_win11_card(full, &pal, cfg.mica_transparency && !cfg.reduce_transparency);

            // 2x3 Windows 11 Quick Action Tiles
            let tw = 104.0f32;
            let th = 62.0f32;
            let gx0 = 16.0f32;
            let gy0 = 16.0f32;
            let gap = 8.0f32;

            let wifi_on = ui.net_ov.wifi_enabled && !cfg.airplane_mode;
            let bt_on = ui.bt_state.powered && !cfg.airplane_mode;
            let tiles: [(&str, bool, PopupHit, Option<PopupHit>); 6] = [
                (
                    "Wi-Fi",
                    wifi_on,
                    PopupHit::WifiToggle(!wifi_on),
                    Some(PopupHit::OpenSubPopup(ActivePopup::NetworkApplet)),
                ),
                (
                    "Bluetooth",
                    bt_on,
                    PopupHit::BtTogglePower(!bt_on),
                    Some(PopupHit::OpenSubPopup(ActivePopup::BluetoothApplet)),
                ),
                (
                    "Pesawat",
                    cfg.airplane_mode,
                    PopupHit::AirplaneToggle(!cfg.airplane_mode),
                    None,
                ),
                (
                    "Hotspot",
                    ui.net_ov.hotspot_active,
                    PopupHit::HotspotToggle(!ui.net_ov.hotspot_active),
                    None,
                ),
                (
                    "Cahaya Malam",
                    cfg.night_light,
                    PopupHit::NightLightToggle,
                    None,
                ),
                ("Jangan Ganggu", cfg.dnd_mode, PopupHit::DndToggle, None),
            ];

            for (idx, (lbl, active, main_hit, sub_hit)) in tiles.iter().enumerate() {
                let col = (idx % 3) as f32;
                let row = (idx / 3) as f32;
                let tr = Rect::new(gx0 + col * (tw + gap), gy0 + row * (th + 24.0), tw, th);
                let fill = if *active { pal.accent } else { pal.bg_elevated };
                let fg = if *active {
                    pal.contrast_on_accent()
                } else {
                    pal.fg_primary
                };
                c.fill_rounded_rect(tr, 8.0, fill);
                if !*active {
                    c.stroke_rounded_rect(tr, 8.0, 1.0, pal.border_subtle);
                }

                if let Some(sub) = sub_hit {
                    // Split tile: left toggles, right '>' opens detail list
                    let left_r = Rect::new(tr.x, tr.y, tr.w - 28.0, tr.h);
                    let right_r = Rect::new(tr.x + tr.w - 28.0, tr.y, 28.0, tr.h);
                    c.draw_line(
                        right_r.x,
                        tr.y + 10.0,
                        right_r.x,
                        tr.y + tr.h - 10.0,
                        1.0,
                        pal.border_subtle,
                    );
                    c.draw_text(
                        &mut ui.fonts,
                        ">",
                        right_r.x + 10.0,
                        right_r.y + 22.0,
                        14.0,
                        FontKind::Bold,
                        fg,
                    );
                    ui.popup_hits.push((
                        main_hit.clone(),
                        Rect::new(px + left_r.x, py + left_r.y, left_r.w, left_r.h),
                    ));
                    ui.popup_hits.push((
                        sub.clone(),
                        Rect::new(px + right_r.x, py + right_r.y, right_r.w, right_r.h),
                    ));
                } else {
                    ui.popup_hits.push((
                        main_hit.clone(),
                        Rect::new(px + tr.x, py + tr.y, tr.w, tr.h),
                    ));
                }

                // Tile icon centered
                let ir = Rect::new(
                    tr.x + (if sub_hit.is_some() { 26.0 } else { 41.0 }),
                    tr.y + 19.0,
                    22.0,
                    22.0,
                );
                match idx {
                    0 => c.draw_icon_wifi(ir, 3, true, fg, fg),
                    1 => c.draw_icon_bluetooth(ir, true, fg, fg),
                    2 => c.draw_icon_airplane(ir, true, fg, fg),
                    3 => c.draw_icon_hotspot(ir, true, fg, fg),
                    4 => c.fill_circle(ir.x + 11.0, ir.y + 11.0, 7.0, fg),
                    _ => c.draw_icon_bell(ir, false, fg, fg),
                }

                let lw = ui.fonts.measure_text(lbl, 11.0, FontKind::Bold);
                c.draw_text(
                    &mut ui.fonts,
                    lbl,
                    tr.x + (tr.w - lw) * 0.5,
                    tr.y + th + 5.0,
                    11.0,
                    FontKind::Bold,
                    pal.fg_primary,
                );
            }

            // Volume Slider Row
            let vol_y = 204.0;
            let mute_r = Rect::new(16.0, vol_y, 32.0, 32.0);
            c.fill_rounded_rect(mute_r, 6.0, pal.bg_elevated);
            c.draw_icon_volume(
                mute_r.inset(6.0),
                ui.audio_state.volume_pct,
                ui.audio_state.muted,
                pal.accent,
                pal.fg_muted,
            );
            ui.popup_hits.push((
                PopupHit::AudioMuteToggle,
                Rect::new(px + mute_r.x, py + mute_r.y, mute_r.w, mute_r.h),
            ));
            let vol_sl = Rect::new(58.0, vol_y + 4.0, 236.0, 24.0);
            c.draw_win11_slider(vol_sl, ui.audio_state.volume_pct as f32 / 100.0, &pal);
            ui.popup_hits.push((
                PopupHit::AudioSlider(Rect::new(px + vol_sl.x, py + vol_sl.y, vol_sl.w, vol_sl.h)),
                Rect::new(px + vol_sl.x, py + vol_sl.y, vol_sl.w, vol_sl.h),
            ));
            c.draw_text(
                &mut ui.fonts,
                &format!("{:>3}%", ui.audio_state.volume_pct),
                304.0,
                vol_y + 9.0,
                12.0,
                FontKind::Bold,
                pal.fg_primary,
            );

            // Brightness Slider Row
            let br_y = 252.0;
            let br_icon = Rect::new(16.0, br_y, 32.0, 32.0);
            c.fill_rounded_rect(br_icon, 6.0, pal.bg_elevated);
            c.fill_circle(br_icon.x + 16.0, br_icon.y + 16.0, 6.5, pal.warning);
            let br_sl = Rect::new(58.0, br_y + 4.0, 236.0, 24.0);
            let br_ratio = (cfg.brightness_pct.saturating_sub(25)) as f32 / 75.0;
            c.draw_win11_slider(br_sl, br_ratio, &pal);
            ui.popup_hits.push((
                PopupHit::BrightnessSlider(Rect::new(
                    px + br_sl.x,
                    py + br_sl.y,
                    br_sl.w,
                    br_sl.h,
                )),
                Rect::new(px + br_sl.x, py + br_sl.y, br_sl.w, br_sl.h),
            ));
            c.draw_text(
                &mut ui.fonts,
                &format!("{:>3}%", cfg.brightness_pct),
                304.0,
                br_y + 9.0,
                12.0,
                FontKind::Bold,
                pal.fg_primary,
            );

            // Power profile quick selector
            let pp_y = 304.0;
            for (i, (id, lbl)) in [
                ("powersaver", "Hemat Daya"),
                ("balanced", "Seimbang"),
                ("performance", "Performa"),
            ]
            .iter()
            .enumerate()
            {
                let pr = Rect::new(16.0 + (i as f32) * 112.0, pp_y, 104.0, 32.0);
                let act = cfg.power_profile == *id;
                c.fill_rounded_rect(pr, 7.0, if act { pal.accent } else { pal.bg_elevated });
                let lw = ui.fonts.measure_text(lbl, 11.5, FontKind::Bold);
                c.draw_text(
                    &mut ui.fonts,
                    lbl,
                    pr.x + (pr.w - lw) * 0.5,
                    pr.y + 9.0,
                    11.5,
                    FontKind::Bold,
                    if act {
                        pal.contrast_on_accent()
                    } else {
                        pal.fg_primary
                    },
                );
                ui.popup_hits.push((
                    PopupHit::PowerProfile(id),
                    Rect::new(px + pr.x, py + pr.y, pr.w, pr.h),
                ));
            }

            // Bottom footer: Battery / Connection info + All Settings button
            c.fill_rect(Rect::new(0.0, 354.0, pw as f32, 1.0), pal.border_subtle);
            let bat_pct = ui.power_state.battery_pct.unwrap_or(100);
            c.draw_icon_battery(
                Rect::new(16.0, 370.0, 22.0, 22.0),
                bat_pct,
                pal.success,
                pal.fg_primary,
            );
            let conn_str = if !ui.net_ov.active_conn.is_empty() {
                format!("{bat_pct}%  •  {}", ui.net_ov.active_conn)
            } else {
                format!("{bat_pct}%  •  AC Online")
            };
            c.draw_text_clipped(
                &mut ui.fonts,
                &conn_str,
                44.0,
                374.0,
                12.0,
                FontKind::Bold,
                pal.fg_muted,
                Some(190.0),
            );

            let gear_btn = Rect::new(244.0, 366.0, 100.0, 32.0);
            c.fill_rounded_rect(gear_btn, 7.0, pal.bg_elevated);
            c.stroke_rounded_rect(gear_btn, 7.0, 1.0, pal.border_subtle);
            c.draw_text(
                &mut ui.fonts,
                "⚙ Pengaturan",
                gear_btn.x + 10.0,
                gear_btn.y + 9.0,
                11.5,
                FontKind::Bold,
                pal.accent,
            );
            ui.popup_hits.push((
                PopupHit::OpenSettingsTab("network"),
                Rect::new(px + gear_btn.x, py + gear_btn.y, gear_btn.w, gear_btn.h),
            ));

            Some((px, py, pw as u32, ph as u32))
        }

        ActivePopup::NetworkApplet => {
            let pw = 364;
            let ph = 424;
            let (px, py) = popup_origin_aligned(
                screen_w,
                screen_h,
                cfg.panel_position,
                cfg.panel_height,
                cfg.panel_floating,
                pw,
                ph,
                "right",
            );
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;
            let full = Rect::new(0.0, 0.0, pw as f32, ph as f32);
            c.draw_win11_card(full, &pal, true);

            let back_r = Rect::new(14.0, 14.0, 30.0, 28.0);
            c.fill_rounded_rect(back_r, 6.0, pal.bg_elevated);
            c.draw_text(
                &mut ui.fonts,
                "←",
                back_r.x + 8.0,
                back_r.y + 5.0,
                14.0,
                FontKind::Bold,
                pal.fg_primary,
            );
            ui.popup_hits.push((
                PopupHit::OpenSubPopup(ActivePopup::QuickSettings),
                Rect::new(px + back_r.x, py + back_r.y, back_r.w, back_r.h),
            ));

            c.draw_text(
                &mut ui.fonts,
                "Wi-Fi & Hotspot",
                52.0,
                19.0,
                15.0,
                FontKind::Bold,
                pal.fg_primary,
            );

            let wifi_tog = Rect::new(pw as f32 - 58.0, 17.0, 44.0, 22.0);
            c.draw_win11_toggle(wifi_tog, ui.net_ov.wifi_enabled, &pal);
            ui.popup_hits.push((
                PopupHit::WifiToggle(!ui.net_ov.wifi_enabled),
                Rect::new(px + wifi_tog.x, py + wifi_tog.y, wifi_tog.w, wifi_tog.h),
            ));

            let info = if !ui.net_ov.active_conn.is_empty() {
                format!(
                    "Terhubung: {} ({})",
                    ui.net_ov.active_conn,
                    if ui.net_ov.ipv4.is_empty() {
                        "DHCP"
                    } else {
                        &ui.net_ov.ipv4
                    }
                )
            } else if !ui.net_ov.note.is_empty() {
                ui.net_ov.note.clone()
            } else {
                "Belum ada jaringan aktif.".to_string()
            };
            c.draw_text_clipped(
                &mut ui.fonts,
                &info,
                16.0,
                52.0,
                11.5,
                FontKind::Regular,
                pal.fg_muted,
                Some(pw as f32 - 32.0),
            );

            let scan_btn = Rect::new(16.0, 76.0, 160.0, 30.0);
            c.fill_rounded_rect(scan_btn, 7.0, pal.bg_elevated);
            c.draw_text(
                &mut ui.fonts,
                "↻ Pindai Wi-Fi",
                scan_btn.x + 28.0,
                scan_btn.y + 8.0,
                12.0,
                FontKind::Bold,
                pal.accent,
            );
            ui.popup_hits.push((
                PopupHit::WifiScan,
                Rect::new(px + scan_btn.x, py + scan_btn.y, scan_btn.w, scan_btn.h),
            ));

            let set_btn = Rect::new(188.0, 76.0, 160.0, 30.0);
            c.fill_rounded_rect(set_btn, 7.0, pal.bg_elevated);
            c.draw_text(
                &mut ui.fonts,
                "⚙ Pengaturan Wi-Fi",
                set_btn.x + 18.0,
                set_btn.y + 8.0,
                12.0,
                FontKind::Bold,
                pal.fg_primary,
            );
            ui.popup_hits.push((
                PopupHit::OpenSettingsTab("network"),
                Rect::new(px + set_btn.x, py + set_btn.y, set_btn.w, set_btn.h),
            ));

            for (idx, net) in ui.wifi_list.iter().take(5).enumerate() {
                let ry = 118.0 + (idx as f32) * 44.0;
                let rr = Rect::new(16.0, ry, pw as f32 - 32.0, 38.0);
                let is_sel = ui.wifi_selected_ssid.as_deref() == Some(net.ssid.as_str());
                c.fill_rounded_rect(
                    rr,
                    7.0,
                    if is_sel || net.in_use {
                        pal.bg_elevated
                    } else {
                        pal.bg_base
                    },
                );
                if is_sel || net.in_use {
                    c.stroke_rounded_rect(
                        rr,
                        7.0,
                        1.3,
                        if net.in_use { pal.success } else { pal.accent },
                    );
                }
                c.draw_text_clipped(
                    &mut ui.fonts,
                    &format!("{}{}", if net.in_use { "● " } else { "" }, net.ssid),
                    rr.x + 12.0,
                    rr.y + 11.0,
                    12.5,
                    FontKind::Bold,
                    pal.fg_primary,
                    Some(210.0),
                );
                c.draw_text(
                    &mut ui.fonts,
                    &format!("{}%", net.signal),
                    rr.x + rr.w - 48.0,
                    rr.y + 12.0,
                    11.5,
                    FontKind::Mono,
                    pal.accent,
                );
                ui.popup_hits.push((
                    PopupHit::WifiSelectSsid(idx),
                    Rect::new(px + rr.x, py + rr.y, rr.w, rr.h),
                ));
            }

            if let Some(ssid) = &ui.wifi_selected_ssid {
                let pbox = Rect::new(16.0, 344.0, 232.0, 34.0);
                c.fill_rounded_rect(pbox, 7.0, pal.bg_base);
                c.stroke_rounded_rect(pbox, 7.0, 1.4, pal.accent);
                let masked = "•".repeat(ui.wifi_password_input.chars().count());
                let txt = if masked.is_empty() {
                    format!("Sandi '{ssid}'...")
                } else {
                    masked
                };
                c.draw_text_clipped(
                    &mut ui.fonts,
                    &txt,
                    pbox.x + 10.0,
                    pbox.y + 10.0,
                    12.0,
                    FontKind::Regular,
                    pal.fg_primary,
                    Some(pbox.w - 20.0),
                );
                let cbtn = Rect::new(256.0, 344.0, 92.0, 34.0);
                c.fill_rounded_rect(cbtn, 7.0, pal.accent);
                c.draw_text(
                    &mut ui.fonts,
                    "Sambung",
                    cbtn.x + 16.0,
                    cbtn.y + 10.0,
                    12.0,
                    FontKind::Bold,
                    pal.contrast_on_accent(),
                );
                ui.popup_hits.push((
                    PopupHit::WifiConnectSelected,
                    Rect::new(px + cbtn.x, py + cbtn.y, cbtn.w, cbtn.h),
                ));
            }

            c.draw_text_clipped(
                &mut ui.fonts,
                &ui.wifi_status,
                16.0,
                392.0,
                11.0,
                FontKind::Regular,
                pal.fg_muted,
                Some(pw as f32 - 32.0),
            );
            Some((px, py, pw as u32, ph as u32))
        }

        ActivePopup::BluetoothApplet => {
            let pw = 352;
            let ph = 350;
            let (px, py) = popup_origin_aligned(
                screen_w,
                screen_h,
                cfg.panel_position,
                cfg.panel_height,
                cfg.panel_floating,
                pw,
                ph,
                "right",
            );
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;
            let full = Rect::new(0.0, 0.0, pw as f32, ph as f32);
            c.draw_win11_card(full, &pal, true);

            let back_r = Rect::new(14.0, 14.0, 30.0, 28.0);
            c.fill_rounded_rect(back_r, 6.0, pal.bg_elevated);
            c.draw_text(
                &mut ui.fonts,
                "←",
                back_r.x + 8.0,
                back_r.y + 5.0,
                14.0,
                FontKind::Bold,
                pal.fg_primary,
            );
            ui.popup_hits.push((
                PopupHit::OpenSubPopup(ActivePopup::QuickSettings),
                Rect::new(px + back_r.x, py + back_r.y, back_r.w, back_r.h),
            ));

            c.draw_text(
                &mut ui.fonts,
                "Perangkat Bluetooth",
                52.0,
                19.0,
                15.0,
                FontKind::Bold,
                pal.fg_primary,
            );
            let bt_tog = Rect::new(pw as f32 - 58.0, 17.0, 44.0, 22.0);
            c.draw_win11_toggle(bt_tog, ui.bt_state.powered, &pal);
            ui.popup_hits.push((
                PopupHit::BtTogglePower(!ui.bt_state.powered),
                Rect::new(px + bt_tog.x, py + bt_tog.y, bt_tog.w, bt_tog.h),
            ));

            let scan_r = Rect::new(16.0, 56.0, 152.0, 30.0);
            c.fill_rounded_rect(scan_r, 7.0, pal.bg_elevated);
            c.draw_text(
                &mut ui.fonts,
                "↻ Pindai (4 dtk)",
                scan_r.x + 22.0,
                scan_r.y + 8.0,
                12.0,
                FontKind::Bold,
                pal.accent,
            );
            ui.popup_hits.push((
                PopupHit::BtScan,
                Rect::new(px + scan_r.x, py + scan_r.y, scan_r.w, scan_r.h),
            ));

            let set_r = Rect::new(180.0, 56.0, 156.0, 30.0);
            c.fill_rounded_rect(set_r, 7.0, pal.bg_elevated);
            c.draw_text(
                &mut ui.fonts,
                "⚙ Pengaturan BT",
                set_r.x + 20.0,
                set_r.y + 8.0,
                12.0,
                FontKind::Bold,
                pal.fg_primary,
            );
            ui.popup_hits.push((
                PopupHit::OpenSettingsTab("bluetooth"),
                Rect::new(px + set_r.x, py + set_r.y, set_r.w, set_r.h),
            ));

            if ui.bt_state.devices.is_empty() {
                let note = if !ui.bt_state.note.is_empty() {
                    ui.bt_state.note.as_str()
                } else {
                    "Belum ada perangkat Bluetooth terdeteksi."
                };
                c.draw_text_clipped(
                    &mut ui.fonts,
                    note,
                    16.0,
                    112.0,
                    12.0,
                    FontKind::Regular,
                    pal.fg_muted,
                    Some(pw as f32 - 32.0),
                );
            } else {
                for (idx, dev) in ui.bt_state.devices.iter().take(5).enumerate() {
                    let ry = 98.0 + (idx as f32) * 46.0;
                    let rr = Rect::new(16.0, ry, pw as f32 - 32.0, 40.0);
                    c.fill_rounded_rect(rr, 7.0, pal.bg_base);
                    if dev.connected {
                        c.stroke_rounded_rect(rr, 7.0, 1.3, pal.success);
                    }
                    c.draw_text_clipped(
                        &mut ui.fonts,
                        &dev.name,
                        rr.x + 12.0,
                        rr.y + 12.0,
                        12.5,
                        FontKind::Bold,
                        pal.fg_primary,
                        Some(200.0),
                    );
                    let st = if dev.connected {
                        "Putus"
                    } else {
                        "Sambung"
                    };
                    c.draw_text(
                        &mut ui.fonts,
                        st,
                        rr.x + rr.w - 70.0,
                        rr.y + 12.0,
                        11.5,
                        FontKind::Bold,
                        pal.accent,
                    );
                    ui.popup_hits.push((
                        PopupHit::BtToggleDevice(idx),
                        Rect::new(px + rr.x, py + rr.y, rr.w, rr.h),
                    ));
                }
            }

            Some((px, py, pw as u32, ph as u32))
        }

        ActivePopup::NotifyCalendar => {
            ui.unread_notify_count = 0;
            let pw = 360;
            let ph = 516.min(screen_h - cfg.panel_height - 20);
            let (px, py) = popup_origin_aligned(
                screen_w,
                screen_h,
                cfg.panel_position,
                cfg.panel_height,
                cfg.panel_floating,
                pw,
                ph,
                "right",
            );
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;

            let mica = cfg.mica_transparency && !cfg.reduce_transparency;
            // Top Card: Windows 11 Notification Center
            let ncard = Rect::new(0.0, 0.0, pw as f32, 212.0);
            c.draw_win11_card(ncard, &pal, mica);
            c.draw_text(
                &mut ui.fonts,
                "Notifikasi",
                16.0,
                14.0,
                14.5,
                FontKind::Bold,
                pal.fg_primary,
            );

            let dnd_btn = Rect::new(178.0, 11.0, 76.0, 24.0);
            c.fill_rounded_rect(
                dnd_btn,
                6.0,
                if cfg.dnd_mode {
                    pal.accent
                } else {
                    pal.bg_elevated
                },
            );
            c.draw_text(
                &mut ui.fonts,
                if cfg.dnd_mode { "DND Aktif" } else { "DND Mati" },
                dnd_btn.x + 9.0,
                dnd_btn.y + 6.0,
                10.5,
                FontKind::Bold,
                if cfg.dnd_mode {
                    pal.contrast_on_accent()
                } else {
                    pal.fg_muted
                },
            );
            ui.popup_hits.push((
                PopupHit::DndToggle,
                Rect::new(px + dnd_btn.x, py + dnd_btn.y, dnd_btn.w, dnd_btn.h),
            ));

            let clr_btn = Rect::new(262.0, 11.0, 82.0, 24.0);
            c.fill_rounded_rect(clr_btn, 6.0, pal.bg_elevated);
            c.draw_text(
                &mut ui.fonts,
                "Bersihkan",
                clr_btn.x + 12.0,
                clr_btn.y + 6.0,
                10.5,
                FontKind::Bold,
                pal.danger,
            );
            ui.popup_hits.push((
                PopupHit::ClearNotifications,
                Rect::new(px + clr_btn.x, py + clr_btn.y, clr_btn.w, clr_btn.h),
            ));

            if ui.notifications.is_empty() {
                c.draw_text(
                    &mut ui.fonts,
                    "Tidak ada notifikasi baru",
                    92.0,
                    108.0,
                    12.5,
                    FontKind::Regular,
                    pal.fg_muted,
                );
            } else {
                for (idx, item) in ui.notifications.iter().rev().take(3).enumerate() {
                    let ry = 44.0 + (idx as f32) * 52.0;
                    let rr = Rect::new(14.0, ry, pw as f32 - 28.0, 46.0);
                    c.fill_rounded_rect(rr, 7.0, pal.bg_base);
                    c.draw_text_clipped(
                        &mut ui.fonts,
                        &item.title,
                        rr.x + 10.0,
                        rr.y + 6.0,
                        12.0,
                        FontKind::Bold,
                        pal.fg_primary,
                        Some(rr.w - 64.0),
                    );
                    c.draw_text(
                        &mut ui.fonts,
                        &item.time_str,
                        rr.x + rr.w - 46.0,
                        rr.y + 7.0,
                        10.5,
                        FontKind::Mono,
                        pal.accent,
                    );
                    c.draw_text_clipped(
                        &mut ui.fonts,
                        &item.body,
                        rr.x + 10.0,
                        rr.y + 24.0,
                        11.0,
                        FontKind::Regular,
                        pal.fg_muted,
                        Some(rr.w - 20.0),
                    );
                }
            }

            // Bottom Card: Windows 11 Calendar + Pasaran Jawa
            let cy0 = 222.0;
            let ccard = Rect::new(0.0, cy0, pw as f32, ph as f32 - cy0);
            c.draw_win11_card(ccard, &pal, mica);

            let (hr, min, _, _) = local_time_hms();
            let (ty, tm, td) = local_date_parts();
            let wday = weekday_sun0(ty, tm, td);
            let pasaran = if cfg.extra_calendar == "jawa" {
                format!(" {}", pasaran_jawa_name(ty, tm, td))
            } else {
                String::new()
            };
            let header_date = format!(
                "{}{}, {} {} {}",
                weekday_name_localized(wday, &cfg.display_language),
                pasaran,
                td,
                month_name_localized(tm, &cfg.display_language),
                ty
            );
            c.draw_text(
                &mut ui.fonts,
                &header_date,
                16.0,
                cy0 + 14.0,
                13.0,
                FontKind::Bold,
                pal.accent,
            );
            let clk = format_clock_hm(hr, min, cfg.clock_24h);
            let clkw = ui.fonts.measure_text(&clk, 13.0, FontKind::Bold);
            c.draw_text(
                &mut ui.fonts,
                &clk,
                pw as f32 - clkw - 16.0,
                cy0 + 14.0,
                13.0,
                FontKind::Bold,
                pal.fg_primary,
            );

            let (cy, cm, dim, first, today) = local_calendar_month(ui.cal_year, ui.cal_month);
            let mtitle = format!("{} {cy}", month_name_localized(cm, &cfg.display_language));
            c.draw_text(
                &mut ui.fonts,
                &mtitle,
                16.0,
                cy0 + 44.0,
                13.5,
                FontKind::Bold,
                pal.fg_primary,
            );

            let prev_r = Rect::new(pw as f32 - 74.0, cy0 + 40.0, 26.0, 24.0);
            let next_r = Rect::new(pw as f32 - 42.0, cy0 + 40.0, 26.0, 24.0);
            c.fill_rounded_rect(prev_r, 6.0, pal.bg_elevated);
            c.fill_rounded_rect(next_r, 6.0, pal.bg_elevated);
            c.draw_text(
                &mut ui.fonts,
                "▲",
                prev_r.x + 7.5,
                prev_r.y + 5.0,
                11.0,
                FontKind::Bold,
                pal.fg_primary,
            );
            c.draw_text(
                &mut ui.fonts,
                "▼",
                next_r.x + 7.5,
                next_r.y + 5.0,
                11.0,
                FontKind::Bold,
                pal.fg_primary,
            );
            ui.popup_hits.push((
                PopupHit::CalMonthDelta(-1),
                Rect::new(px + prev_r.x, py + prev_r.y, prev_r.w, prev_r.h),
            ));
            ui.popup_hits.push((
                PopupHit::CalMonthDelta(1),
                Rect::new(px + next_r.x, py + next_r.y, next_r.w, next_r.h),
            ));

            let cell_w = 46.5;
            let start_x = 18.0;
            let day_hdrs = if cfg.is_en() {
                ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]
            } else {
                ["Mg", "Sn", "Sl", "Rb", "Km", "Jm", "Sb"]
            };
            for (i, d) in day_hdrs.iter().enumerate() {
                c.draw_text(
                    &mut ui.fonts,
                    d,
                    start_x + (i as f32) * cell_w + 9.0,
                    cy0 + 74.0,
                    11.0,
                    FontKind::Bold,
                    pal.fg_muted,
                );
            }
            for day in 1..=dim {
                let slot = first + day - 1;
                let col = (slot % 7) as f32;
                let row = (slot / 7) as f32;
                let dr = Rect::new(start_x + col * cell_w + 2.0, cy0 + 96.0 + row * 31.0, 34.0, 27.0);
                let is_today = day == today;
                if is_today {
                    c.fill_circle(dr.x + 17.0, dr.y + 13.5, 14.0, pal.accent);
                }
                let ds = format!("{day}");
                let dw = ui.fonts.measure_text(&ds, 12.0, FontKind::Bold);
                c.draw_text(
                    &mut ui.fonts,
                    &ds,
                    dr.x + (34.0 - dw) * 0.5,
                    dr.y + 7.0,
                    12.0,
                    FontKind::Bold,
                    if is_today {
                        pal.contrast_on_accent()
                    } else {
                        pal.fg_primary
                    },
                );
            }

            Some((px, py, pw as u32, ph as u32))
        }

        ActivePopup::SnapFlyout => {
            let pw = 356;
            let ph = 204;
            let px = ((screen_w - pw) / 2).max(8) as f32;
            let py = (if cfg.panel_position == PanelPosition::Top {
                cfg.panel_height + 16
            } else {
                36
            }) as f32;
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;
            c.draw_win11_card(Rect::new(0.0, 0.0, pw as f32, ph as f32), &pal, true);
            c.draw_text(
                &mut ui.fonts,
                "Snap Layouts (Win+Z) — Pilih Zona Jendela Aktif",
                16.0,
                13.0,
                12.5,
                FontKind::Bold,
                pal.fg_primary,
            );

            // 4 Windows 11 Snap Layout Cards (2x2 grid of groups)
            // Group 1: 50 | 50
            let g1 = Rect::new(16.0, 42.0, 154.0, 68.0);
            let z_l = Rect::new(g1.x, g1.y, 74.0, g1.h);
            let z_r = Rect::new(g1.x + 80.0, g1.y, 74.0, g1.h);
            // Group 2: 67 | 33
            let g2 = Rect::new(186.0, 42.0, 154.0, 68.0);
            let z_23 = Rect::new(g2.x, g2.y, 98.0, g2.h);
            let z_13 = Rect::new(g2.x + 104.0, g2.y, 50.0, g2.h);
            // Group 3: 3 columns
            let g3 = Rect::new(16.0, 122.0, 154.0, 68.0);
            let z_c1 = Rect::new(g3.x, g3.y, 48.0, g3.h);
            let z_c2 = Rect::new(g3.x + 53.0, g3.y, 48.0, g3.h);
            let z_c3 = Rect::new(g3.x + 106.0, g3.y, 48.0, g3.h);
            // Group 4: 4 quadrants
            let g4 = Rect::new(186.0, 122.0, 154.0, 68.0);
            let z_tl = Rect::new(g4.x, g4.y, 74.0, 31.0);
            let z_tr = Rect::new(g4.x + 80.0, g4.y, 74.0, 31.0);
            let z_bl = Rect::new(g4.x, g4.y + 37.0, 74.0, 31.0);
            let z_br = Rect::new(g4.x + 80.0, g4.y + 37.0, 74.0, 31.0);

            for (zr, zone) in [
                (z_l, SnapZone::LeftHalf),
                (z_r, SnapZone::RightHalf),
                (z_23, SnapZone::LeftTwoThirds),
                (z_13, SnapZone::RightOneThird),
                (z_c1, SnapZone::ColLeft),
                (z_c2, SnapZone::ColCenter),
                (z_c3, SnapZone::ColRight),
                (z_tl, SnapZone::TopLeft),
                (z_tr, SnapZone::TopRight),
                (z_bl, SnapZone::BottomLeft),
                (z_br, SnapZone::BottomRight),
            ] {
                c.fill_rounded_rect(zr, 5.0, pal.bg_elevated);
                c.stroke_rounded_rect(zr, 5.0, 1.3, pal.accent);
                ui.popup_hits.push((
                    PopupHit::SnapActiveWindow(zone),
                    Rect::new(px + zr.x, py + zr.y, zr.w, zr.h),
                ));
            }

            Some((px, py, pw as u32, ph as u32))
        }

        ActivePopup::TaskView => {
            let pw = 620.min(screen_w - 24);
            let ph = 370.min(screen_h - cfg.panel_height - 24);
            let (px, py) = popup_origin_aligned(
                screen_w,
                screen_h,
                cfg.panel_position,
                cfg.panel_height,
                cfg.panel_floating,
                pw,
                ph,
                "center",
            );
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;
            c.draw_win11_card(Rect::new(0.0, 0.0, pw as f32, ph as f32), &pal, true);

            c.draw_text(
                &mut ui.fonts,
                "Task View (Win+Tab) — Desktop Virtual & Jendela Terbuka",
                20.0,
                16.0,
                14.0,
                FontKind::Bold,
                pal.fg_primary,
            );

            // 4 Virtual Desktop Cards
            let dw = (pw as f32 - 40.0 - 30.0) / 4.0;
            for ws in 0..4usize {
                let dr = Rect::new(20.0 + (ws as f32) * (dw + 10.0), 48.0, dw, 66.0);
                let is_cur = ws == active_ws;
                c.fill_rounded_rect(
                    dr,
                    8.0,
                    if is_cur { pal.bg_elevated } else { pal.bg_base },
                );
                c.stroke_rounded_rect(
                    dr,
                    8.0,
                    if is_cur { 2.0 } else { 1.0 },
                    if is_cur { pal.accent } else { pal.border_subtle },
                );
                c.draw_text(
                    &mut ui.fonts,
                    &format!("Desktop {}", ws + 1),
                    dr.x + 12.0,
                    dr.y + 12.0,
                    12.5,
                    FontKind::Bold,
                    if is_cur { pal.accent } else { pal.fg_primary },
                );
                c.draw_text(
                    &mut ui.fonts,
                    &format!("{} jendela", ws_counts[ws]),
                    dr.x + 12.0,
                    dr.y + 36.0,
                    11.0,
                    FontKind::Regular,
                    pal.fg_muted,
                );
                ui.popup_hits.push((
                    PopupHit::SwitchWorkspace(ws),
                    Rect::new(px + dr.x, py + dr.y, dr.w, dr.h),
                ));
            }

            if tasks.is_empty() {
                c.draw_text(
                    &mut ui.fonts,
                    "Belum ada jendela terbuka di Desktop ini. Buka Konsole, Dolphin, atau Kate.",
                    20.0,
                    180.0,
                    12.5,
                    FontKind::Regular,
                    pal.fg_muted,
                );
            } else {
                for (idx, (wid, title, app_id, focused, minimized)) in
                    tasks.iter().take(5).enumerate()
                {
                    let ry = 132.0 + (idx as f32) * 44.0;
                    let rr = Rect::new(20.0, ry, pw as f32 - 40.0, 38.0);
                    c.fill_rounded_rect(
                        rr,
                        7.0,
                        if *focused { pal.bg_elevated } else { pal.bg_base },
                    );
                    if *focused {
                        c.stroke_rounded_rect(rr, 7.0, 1.3, pal.accent);
                    }
                    let state_tag = if *minimized {
                        " [Diminimalkan]"
                    } else if *focused {
                        " [Aktif]"
                    } else {
                        ""
                    };
                    c.draw_text_clipped(
                        &mut ui.fonts,
                        &format!("{title}{state_tag}  ({app_id})"),
                        rr.x + 14.0,
                        rr.y + 11.0,
                        12.5,
                        FontKind::Bold,
                        pal.fg_primary,
                        Some(rr.w - 80.0),
                    );
                    let cls_r = Rect::new(rr.x + rr.w - 44.0, rr.y + 7.0, 34.0, 24.0);
                    c.fill_rounded_rect(cls_r, 5.0, pal.danger);
                    c.draw_text(
                        &mut ui.fonts,
                        "✕",
                        cls_r.x + 11.0,
                        cls_r.y + 5.0,
                        12.0,
                        FontKind::Bold,
                        [255, 255, 255, 255],
                    );
                    let focus_r = Rect::new(rr.x, rr.y, rr.w - 50.0, rr.h);
                    ui.popup_hits.push((
                        PopupHit::FocusTaskWindow(wid.clone()),
                        Rect::new(px + focus_r.x, py + focus_r.y, focus_r.w, focus_r.h),
                    ));
                    ui.popup_hits.push((
                        PopupHit::CloseTaskWindow(wid.clone()),
                        Rect::new(px + cls_r.x, py + cls_r.y, cls_r.w, cls_r.h),
                    ));
                }
            }

            Some((px, py, pw as u32, ph as u32))
        }

        ActivePopup::DesktopContextMenu { x, y } => {
            let pw = 258;
            let ph = 248;
            let px = x.clamp(8, (screen_w - pw - 8).max(8)) as f32;
            let py = y.clamp(8, (screen_h - ph - cfg.panel_height - 16).max(8)) as f32;
            ui.popup_rect = Rect::new(px, py, pw as f32, ph as f32);
            ui.popup_canvas.resize(pw as u32, ph as u32);
            ui.popup_canvas.clear([0, 0, 0, 0]);
            let c = &mut ui.popup_canvas;
            let full = Rect::new(0.0, 0.0, pw as f32, ph as f32);
            c.draw_win11_card(full, &pal, true);

            let items = [
                (">_  Buka Terminal (Konsole Fish)", StartAction::LaunchTerminal),
                ("📁  Buka File Manager (Dolphin)", StartAction::LaunchFileManager),
                ("✎  Buka Text Editor (Kate)", StartAction::LaunchTextEditor),
                (
                    "🖼  Personalisasi & Wallpaper",
                    StartAction::LaunchSettings(Some("wallpaper")),
                ),
                (
                    "🖥  Pengaturan Layar & Monitor",
                    StartAction::LaunchSettings(Some("display")),
                ),
                (
                    "⚙  Pengaturan Sistem (17 Modul)",
                    StartAction::LaunchSettings(None),
                ),
                ("🔒  Kunci Layar (Win+L)", StartAction::LockScreen),
            ];
            for (i, (lbl, act)) in items.iter().enumerate() {
                let rr = Rect::new(8.0, 8.0 + (i as f32) * 33.0, pw as f32 - 16.0, 29.0);
                c.fill_rounded_rect(rr, 6.0, pal.bg_elevated);
                c.draw_text(
                    &mut ui.fonts,
                    lbl,
                    rr.x + 10.0,
                    rr.y + 7.5,
                    12.0,
                    FontKind::Bold,
                    pal.fg_primary,
                );
                ui.popup_hits.push((
                    PopupHit::StartExec(act.clone()),
                    Rect::new(px + rr.x, py + rr.y, rr.w, rr.h),
                ));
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

pub fn refresh_tray_async(
    tx: std::sync::mpsc::Sender<crate::state::AsyncShellUpdate>,
    cfg_brightness: u8,
) {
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
