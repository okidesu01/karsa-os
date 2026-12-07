use crate::kcms::{HitAction, SettingsViewData};
use crate::widgets::PageLayout;
use karsa_core::{LayoutMode, PanelPosition, ThemePalette};
use karsa_ui::{Canvas, FontKind, FontSystem, Rect};

pub fn render_wallpaper(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Desktop Preview & Theme Mode" } else { "Pratinjau Desktop & Tema Warna" },
        d.pal,
    );

    // Live Windows 11 Mini-Desktop Preview Card
    let prev_h = 112.0;
    let r = Rect::new(page.x, page.cursor_y, page.w, prev_h);
    if r.y + r.h >= page.viewport_top && r.y <= page.viewport_bottom {
        canvas.draw_win11_card(r, d.pal, page.mica);
        let screen_r = Rect::new(r.x + 18.0, r.y + 12.0, 184.0, 88.0);
        canvas.fill_linear_gradient(screen_r, d.pal.wallpaper_top, d.pal.wallpaper_bottom);
        canvas.fill_circle(
            screen_r.x + 92.0,
            screen_r.y + 40.0,
            24.0,
            [d.pal.accent[0], d.pal.accent[1], d.pal.accent[2], 140],
        );
        // Mini taskbar in preview
        canvas.fill_rect(
            Rect::new(screen_r.x, screen_r.y + screen_r.h - 12.0, screen_r.w, 12.0),
            d.pal.bg_surface,
        );
        canvas.fill_rounded_rect(
            Rect::new(screen_r.x + 76.0, screen_r.y + screen_r.h - 9.0, 32.0, 6.0),
            2.0,
            d.pal.accent,
        );
        canvas.stroke_rounded_rect(screen_r, 6.0, 1.5, d.pal.accent);

        canvas.draw_text(
            fonts,
            &format!("Tema Aktif: {}", d.pal.label),
            r.x + 220.0,
            r.y + 20.0,
            14.5,
            FontKind::Bold,
            d.pal.fg_primary,
        );
        canvas.draw_text(
            fonts,
            &format!("Gaya Wallpaper: {}", d.cfg.wallpaper_style),
            r.x + 220.0,
            r.y + 44.0,
            12.5,
            FontKind::Regular,
            d.pal.accent,
        );
        canvas.draw_text_clipped(
            fonts,
            "Tersinkron otomatis ke Dolphin, Kate, dan Konsole melalui ~/.config/kdeglobals",
            r.x + 220.0,
            r.y + 68.0,
            11.5,
            FontKind::Regular,
            d.pal.fg_muted,
            Some((r.w - 236.0).max(80.0)),
        );
    }
    page.cursor_y += prev_h + 8.0;

    let theme_choices: Vec<(String, bool, HitAction)> = ThemePalette::ALL_IDS
        .iter()
        .filter(|id| **id != "high_contrast")
        .map(|id| {
            let p = ThemePalette::from_preset(id);
            (
                p.label.to_string(),
                d.cfg.theme_preset == *id && !d.cfg.high_contrast,
                HitAction::SetThemePreset(id),
            )
        })
        .collect();
    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Windows 11 Color Presets" } else { "Preset Tema & Warna Aksen" },
        if en {
            "Switch between Dark Mica, Light Mica, and Nusantara palettes"
        } else {
            "Pilih mode gelap/terang Mica Windows 11 atau palet khas Nusantara"
        },
        &theme_choices,
        d.pal,
    );

    let wp_choices: Vec<(String, bool, HitAction)> = ThemePalette::WALLPAPER_STYLES
        .iter()
        .map(|(id, label)| {
            (
                (*label).to_string(),
                d.cfg.wallpaper_style == *id,
                HitAction::SetWallpaperStyle(id),
            )
        })
        .collect();
    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Background Wallpaper Style" } else { "Gaya Latar Belakang (Wallpaper)" },
        if en {
            "Procedural vector art or custom PNG image"
        } else {
            "Pilih Windows 11 Bloom, Batik Nusantara, gradien vektor, atau berkas PNG"
        },
        &wp_choices,
        d.pal,
    );

    if !d.wallpaper_images.is_empty() {
        let img_choices: Vec<(String, bool, HitAction)> = d
            .wallpaper_images
            .iter()
            .map(|p| {
                let fname = std::path::Path::new(p)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(p.as_str())
                    .to_string();
                (
                    fname,
                    d.cfg.wallpaper_style == "image" && d.cfg.wallpaper_image_path == *p,
                    HitAction::SetWallpaperImage(p.clone()),
                )
            })
            .collect();
        page.choice_pills_card(
            canvas,
            fonts,
            "Galeri Gambar PNG (~/Pictures & /usr/share/backgrounds)",
            "Klik berkas PNG untuk dijadikan wallpaper desktop (termasuk hasil tombol Print)",
            &img_choices,
            d.pal,
        );
    }

    page.toggle_card(
        canvas,
        fonts,
        if en { "Mica / Acrylic Transparency Effects" } else { "Efek Transparansi Mica & Acrylic" },
        if en {
            "Translucent frosted surfaces on Taskbar, Start Menu, and Settings"
        } else {
            "Permukaan kaca buram modern pada Taskbar, Start Menu, dan flyout"
        },
        d.cfg.mica_transparency,
        HitAction::ToggleMica,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Desktop Telemetry Widget" } else { "Widget Telemetri CPU/RAM di Pojok Desktop" },
        if en {
            "Show floating clock, CPU & RAM card on the desktop background"
        } else {
            "Tampilkan kartu ringkas jam, beban CPU, dan RAM di sudut kanan atas desktop"
        },
        d.cfg.show_desktop_widgets,
        HitAction::ToggleDesktopWidgets,
        d.pal,
    );
}

pub fn render_text_font(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "System & KDE Application Fonts" } else { "Font Antarmuka & Terminal KDE" },
        d.pal,
    );

    let ui_font_choices: Vec<(String, bool, HitAction)> = d
        .installed_fonts
        .iter()
        .take(8)
        .map(|f| {
            (
                f.clone(),
                d.cfg.ui_font_name == *f,
                HitAction::SetUiFont(f.clone()),
            )
        })
        .collect();
    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Interface Font (Sans-Serif)" } else { "Font Antarmuka Utama (Dolphin & Sistem)" },
        if en {
            "Written to ~/.config/kdeglobals & ~/.config/fontconfig/fonts.conf"
        } else {
            "Diterapkan ke Dolphin, dialog Qt5 KDE, dan Fontconfig sistem"
        },
        &ui_font_choices,
        d.pal,
    );

    let mono_candidates = [
        "DejaVu Sans Mono",
        "Liberation Mono",
        "Noto Sans Mono",
        "Fira Code",
    ];
    let mono_choices: Vec<(String, bool, HitAction)> = mono_candidates
        .iter()
        .map(|f| {
            (
                (*f).to_string(),
                d.cfg.mono_font_name == *f,
                HitAction::SetMonoFont((*f).to_string()),
            )
        })
        .collect();
    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Monospace Font (Konsole Fish & Kate)" } else { "Font Monospace (Konsole Fish & Kate Editor)" },
        if en {
            "Automatically updates Karsa.profile for Konsole + Fish Shell and Kate"
        } else {
            "Memperbarui profil terminal Konsole (Fish Shell) dan editor kode Kate secara otomatis"
        },
        &mono_choices,
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Base Font Size" } else { "Ukuran Font Dasar (Point)" },
        if en { "Default application text point size" } else { "Ukuran standar huruf dalam satuan pt" },
        &[
            ("9 pt".to_string(), d.cfg.font_size_base == 9, HitAction::SetBaseFontSize(9)),
            ("10 pt".to_string(), d.cfg.font_size_base == 10, HitAction::SetBaseFontSize(10)),
            ("11 pt (Standar)".to_string(), d.cfg.font_size_base == 11, HitAction::SetBaseFontSize(11)),
            ("12 pt".to_string(), d.cfg.font_size_base == 12, HitAction::SetBaseFontSize(12)),
            ("14 pt (Besar)".to_string(), d.cfg.font_size_base == 14, HitAction::SetBaseFontSize(14)),
        ],
        d.pal,
    );

    page.section_title(
        canvas,
        fonts,
        if en { "Font Rendering & Hinting" } else { "Perenderan Huruf & Subpiksel" },
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Subpixel Anti-Aliasing (RGB)" } else { "Penghalusan Tepi Huruf (RGB Anti-Aliasing)" },
        if en {
            "Smooth font edges on LCD/OLED monitors"
        } else {
            "Haluskan tepian karakter pada monitor LCD/OLED modern"
        },
        d.cfg.font_antialias,
        HitAction::ToggleFontAntialias,
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Font Hinting Level" } else { "Tingkat Ketajaman Hinting" },
        if en { "Controls glyph alignment to pixel grid" } else { "Atur penajaman kisi piksel Fontconfig" },
        &[
            ("Mati (None)".to_string(), d.cfg.font_hinting == "none", HitAction::SetFontHinting("none")),
            ("Halus (Slight)".to_string(), d.cfg.font_hinting == "slight", HitAction::SetFontHinting("slight")),
            ("Sedang (Medium)".to_string(), d.cfg.font_hinting == "medium", HitAction::SetFontHinting("medium")),
            ("Penuh (Full)".to_string(), d.cfg.font_hinting == "full", HitAction::SetFontHinting("full")),
        ],
        d.pal,
    );

    page.info_kv_card(
        canvas,
        fonts,
        &[
            ("Contoh Huruf UI", "KarsaOS 1.0 Nusantara — Cepat, Modern & Aman (0123456789)".to_string()),
            ("Contoh Kode/Fish", "karsa@nusantara ~> cargo build --release && ls -la".to_string()),
        ],
        d.pal,
    );
}

pub fn render_notifications(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Notification Banners & Focus" } else { "Pusat Notifikasi & Fokus" },
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Notifications" } else { "Aktifkan Notifikasi Sistem & Aplikasi" },
        if en {
            "Receive alerts from apps and system events (Win+N)"
        } else {
            "Tampilkan pemberitahuan dari aplikasi dan sistem di Pusat Notifikasi (Win+N)"
        },
        d.cfg.notifications_enabled,
        HitAction::ToggleNotificationsMaster,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Do Not Disturb (DND)" } else { "Jangan Ganggu (Do Not Disturb)" },
        if en {
            "Silence popup toast banners and send notifications quietly to center"
        } else {
            "Sembunyikan sembulan toast di pojok layar agar tidak mengganggu konsentrasi"
        },
        d.cfg.dnd_mode,
        HitAction::ToggleDndMode,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Auto DND When Screen Locked" } else { "Otomatis Jangan Ganggu Saat Layar Terkunci" },
        if en {
            "Suppress popup banners while session is locked"
        } else {
            "Tahan kemunculan banner saat sesi sedang dalam keadaan terkunci"
        },
        d.cfg.dnd_on_lock,
        HitAction::ToggleDndOnLock,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Auto DND When Fullscreen" } else { "Otomatis Jangan Ganggu Saat Aplikasi Layar Penuh" },
        if en {
            "Silence banners while presenting or watching video"
        } else {
            "Redam sembulan notifikasi ketika sedang membuka aplikasi layar penuh"
        },
        d.cfg.dnd_on_fullscreen,
        HitAction::ToggleDndOnFullscreen,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Show Notification Count on Lock Screen" } else { "Tampilkan Jumlah Notifikasi di Layar Kunci" },
        if en {
            "Display unread badge counter on lock screen card"
        } else {
            "Perlihatkan ringkasan jumlah pesan belum dibaca saat layar terkunci"
        },
        d.cfg.show_notif_on_lock,
        HitAction::ToggleShowNotifOnLock,
        d.pal,
    );

    page.section_title(
        canvas,
        fonts,
        if en { "Notifications from Apps" } else { "Izin Notifikasi per Aplikasi" },
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        "Dolphin File Manager",
        "Pemberitahuan salin/pindah berkas, mount diska & operasi I/O",
        d.cfg.notif_app_dolphin,
        HitAction::ToggleNotifApp("dolphin"),
        d.pal,
    );
    page.toggle_card(
        canvas,
        fonts,
        "Kate Text Editor",
        "Pemberitahuan simpan dokumen & peringatan perubahan berkas eksternal",
        d.cfg.notif_app_kate,
        HitAction::ToggleNotifApp("kate"),
        d.pal,
    );
    page.toggle_card(
        canvas,
        fonts,
        "Konsole (Fish Shell)",
        "Pemberitahuan selesainya proses kompilasi panjang & aktivitas terminal",
        d.cfg.notif_app_konsole,
        HitAction::ToggleNotifApp("konsole"),
        d.pal,
    );
    page.toggle_card(
        canvas,
        fonts,
        "Sistem KarsaDE (Jaringan, Baterai & Screenshot)",
        "Status Wi-Fi, Bluetooth, profil daya, dan tangkapan layar PNG",
        d.cfg.notif_app_system,
        HitAction::ToggleNotifApp("system"),
        d.pal,
    );

    page.action_buttons_row(
        canvas,
        fonts,
        &[
            ("🔔 Uji Kirim Notifikasi", true, HitAction::SendTestNotification),
            ("🗑 Bersihkan Riwayat Notifikasi", false, HitAction::ClearNotificationHistory),
        ],
        d.pal,
    );
}

pub fn render_window_mgmt(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Multitasking & Snap Layouts" } else { "Multitasking & Snap Layouts Windows 11" },
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Default Window Layout Mode" } else { "Mode Tata Letak Jendela Default" },
        if en {
            "Windows 11 Floating Modern by default, or automatic Master-Stack Tiling (Win+T)"
        } else {
            "Gaya jendela mengambang modern ala Windows 11 atau penataan ubin otomatis (Win+T)"
        },
        &[
            (
                "Floating Modern (Windows 11)".to_string(),
                d.cfg.default_layout == LayoutMode::Floating,
                HitAction::SetDefaultLayout(LayoutMode::Floating),
            ),
            (
                "Hybrid Tiling (Master-Stack)".to_string(),
                d.cfg.default_layout == LayoutMode::Tiling,
                HitAction::SetDefaultLayout(LayoutMode::Tiling),
            ),
        ],
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Snap Windows (Edge Drag & Win+Arrows)" } else { "Snap Jendela ke Tepi Layar (Edge Drag & Win+Panah)" },
        if en {
            "Drag a window to left/right/top screen edge to snap 50% or maximize"
        } else {
            "Tarik bilah judul ke tepi kiri/kanan layar untuk membagi 50:50 atau ke atas untuk penuh"
        },
        d.cfg.snap_windows,
        HitAction::ToggleSnapWindows,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Snap Layouts Flyout (Win+Z & Caption Button)" } else { "Menu Snap Layouts (Win+Z & Tombol ⊞ di Jendela)" },
        if en {
            "Show 50|50, 67|33, 3-column, and 2x2 grid picker"
        } else {
            "Aktifkan pemilih kisi 50|50, 67|33, 3-kolom, dan 4-kuadran di bilah jendela"
        },
        d.cfg.snap_flyout_hover,
        HitAction::ToggleSnapFlyoutHover,
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Window Corner Radius" } else { "Kelengkungan Sudut Jendela" },
        if en { "Rounded window frame corners" } else { "Radius sudut membulat bingkai jendela" },
        &[
            ("Tajam (0 px)".to_string(), d.cfg.corner_radius == 0, HitAction::SetCornerRadius(0)),
            ("Ringan (6 px)".to_string(), d.cfg.corner_radius == 6, HitAction::SetCornerRadius(6)),
            ("Windows 11 (10 px)".to_string(), d.cfg.corner_radius == 10, HitAction::SetCornerRadius(10)),
            ("Ekstra (14 px)".to_string(), d.cfg.corner_radius == 14, HitAction::SetCornerRadius(14)),
        ],
        d.pal,
    );

    page.slider_card(
        canvas,
        fonts,
        if en { "Snap & Tiling Window Gap" } else { "Jarak Antar Jendela (Window Gap)" },
        &format!("{} px  (0 .. 32 px)", d.cfg.window_gap),
        (d.cfg.window_gap as f32 / 32.0).clamp(0.0, 1.0),
        HitAction::WindowGapSlider,
        None,
        d.pal,
    );

    page.slider_card(
        canvas,
        fonts,
        if en { "Tiling Master Split Ratio" } else { "Rasio Lebar Jendela Utama (Mode Tiling)" },
        &format!("{:.0}%", d.cfg.master_ratio * 100.0),
        ((d.cfg.master_ratio - 0.30) / 0.40).clamp(0.0, 1.0),
        HitAction::MasterRatioSlider,
        None,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Focus Follows Mouse" } else { "Fokus Jendela Mengikuti Kursor Mouse" },
        if en {
            "Automatically activate window under pointer without clicking"
        } else {
            "Aktifkan fokus jendela secara otomatis saat kursor melintas di atasnya"
        },
        d.cfg.focus_follows_mouse,
        HitAction::ToggleFocusFollowsMouse,
        d.pal,
    );

    page.section_title(canvas, fonts, "Taskbar Windows 11", d.pal);

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Taskbar Alignment" } else { "Perataan Ikon Taskbar" },
        if en {
            "Center Start & pinned apps like Windows 11, or align left"
        } else {
            "Pusatkan tombol Start & ikon aplikasi di tengah ala Windows 11 atau rata kiri"
        },
        &[
            (
                "Tengah (Windows 11 Modern)".to_string(),
                d.cfg.taskbar_alignment == "center",
                HitAction::SetTaskbarAlignment("center"),
            ),
            (
                "Kiri (Klasik)".to_string(),
                d.cfg.taskbar_alignment == "left",
                HitAction::SetTaskbarAlignment("left"),
            ),
        ],
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Taskbar Screen Edge" } else { "Posisi Taskbar di Layar" },
        if en { "Dock taskbar at bottom or top" } else { "Letakkan bilah tugas di bagian bawah atau atas layar" },
        &[
            (
                "Bawah (Standar)".to_string(),
                d.cfg.panel_position == PanelPosition::Bottom,
                HitAction::SetPanelPosition(PanelPosition::Bottom),
            ),
            (
                "Atas".to_string(),
                d.cfg.panel_position == PanelPosition::Top,
                HitAction::SetPanelPosition(PanelPosition::Top),
            ),
        ],
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Floating Dock Style" } else { "Gaya Taskbar Mengambang (Floating Margin)" },
        if en {
            "Detach taskbar slightly from screen edges with rounded corners"
        } else {
            "Beri jarak mengambang di tepi Taskbar dengan sudut membulat penuh"
        },
        d.cfg.panel_floating,
        HitAction::TogglePanelFloating,
        d.pal,
    );
}
