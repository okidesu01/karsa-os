use crate::kcms::{HitAction, SettingsViewData, TextFieldId};
use crate::widgets::PageLayout;
use karsa_ui::{Canvas, FontSystem};

pub fn render_mouse_touchpad(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Mouse" } else { "Mouse & Kursor" },
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Primary Mouse Button" } else { "Tombol Utama Mouse" },
        if en {
            "Synced live to libinput & KDE apps (Dolphin, Kate, Konsole)"
        } else {
            "Tersinkron langsung ke libinput & aplikasi KDE (Dolphin, Kate, Konsole)"
        },
        &[
            (
                (if en { "Left (Standard)" } else { "Kiri (Standar)" }).to_string(),
                !d.cfg.mouse_primary_right,
                HitAction::SetMousePrimaryRight(false),
            ),
            (
                (if en { "Right (Left-Handed)" } else { "Kanan (Kidal)" }).to_string(),
                d.cfg.mouse_primary_right,
                HitAction::SetMousePrimaryRight(true),
            ),
        ],
        d.pal,
    );

    let speed_ratio = ((d.cfg.pointer_speed + 1.0) * 0.5).clamp(0.0, 1.0);
    page.slider_card(
        canvas,
        fonts,
        if en { "Pointer Acceleration Speed" } else { "Kecepatan Akselerasi Kursor" },
        &format!("{:+.2}  (libinput -1.00 .. +1.00)", d.cfg.pointer_speed),
        speed_ratio,
        HitAction::PointerSpeedSlider,
        None,
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Pointer Size" } else { "Ukuran Kursor" },
        if en {
            "Adjust desktop cursor size for visibility"
        } else {
            "Sesuaikan ukuran panah kursor di layar KarsaDE"
        },
        &[
            (
                "Normal (24 px)".to_string(),
                d.cfg.cursor_size == 24,
                HitAction::SetCursorSize(24),
            ),
            (
                "Sedang (32 px)".to_string(),
                d.cfg.cursor_size == 32,
                HitAction::SetCursorSize(32),
            ),
            (
                "Besar (40 px)".to_string(),
                d.cfg.cursor_size == 40,
                HitAction::SetCursorSize(40),
            ),
        ],
        d.pal,
    );

    page.section_title(canvas, fonts, "Touchpad", d.pal);

    page.toggle_card(
        canvas,
        fonts,
        if en { "Tap to Click" } else { "Ketuk untuk Klik (Tap-to-Click)" },
        if en {
            "Single-finger tap on touchpad acts as primary click"
        } else {
            "Ketukan satu jari pada permukaan touchpad berfungsi sebagai klik kiri"
        },
        d.cfg.tap_to_click,
        HitAction::ToggleTapToClick,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Two-Finger Scrolling" } else { "Gulir Dua Jari (Two-Finger Scroll)" },
        if en {
            "Drag two fingers vertically or horizontally to scroll content"
        } else {
            "Geser dua jari secara vertikal atau horizontal untuk menggulir halaman"
        },
        d.cfg.two_finger_scroll,
        HitAction::ToggleTwoFingerScroll,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Natural Scrolling" } else { "Arah Gulir Alami (Natural Scroll)" },
        if en {
            "Content moves in the same direction as your fingers"
        } else {
            "Konten bergerak searah dengan sapuan jari seperti layar sentuh"
        },
        d.cfg.natural_scroll,
        HitAction::ToggleNaturalScroll,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en {
            "Disable Touchpad While Typing (DWT)"
        } else {
            "Nonaktifkan Touchpad Saat Mengetik (Palm Rejection)"
        },
        if en {
            "Prevents accidental cursor jumps while typing on keyboard"
        } else {
            "Mencegah kursor berpindah tidak sengaja saat telapak tangan menyentuh touchpad"
        },
        d.cfg.touchpad_dwt,
        HitAction::ToggleTouchpadDwt,
        d.pal,
    );
}

pub fn render_keyboard(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Keyboard Layouts (XKB)" } else { "Tata Letak Papan Ketik (XKB)" },
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Primary Keyboard Layout" } else { "Tata Letak Utama" },
        if en {
            "Press Win+Space or click the taskbar pill to switch layouts anytime"
        } else {
            "Tekan Win+Spasi atau klik indikator US/ID di Taskbar untuk berganti cepat"
        },
        &[
            (
                "US (QWERTY)".to_string(),
                d.cfg.kb_layout == "us",
                HitAction::SetKbLayout("us"),
            ),
            (
                "Indonesia (ID)".to_string(),
                d.cfg.kb_layout == "id",
                HitAction::SetKbLayout("id"),
            ),
            (
                "English UK (GB)".to_string(),
                d.cfg.kb_layout == "gb",
                HitAction::SetKbLayout("gb"),
            ),
            (
                "Deutsch (DE)".to_string(),
                d.cfg.kb_layout == "de",
                HitAction::SetKbLayout("de"),
            ),
        ],
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Secondary Layout (Win+Space)" } else { "Tata Letak Kedua (Win+Spasi)" },
        if en {
            "Alternate layout toggled via Win+Space"
        } else {
            "Tata letak cadangan saat menekan pintasan Win+Spasi"
        },
        &[
            (
                "Indonesia (ID)".to_string(),
                d.cfg.kb_secondary_layout == "id",
                HitAction::SetKbSecondary("id"),
            ),
            (
                "US (QWERTY)".to_string(),
                d.cfg.kb_secondary_layout == "us",
                HitAction::SetKbSecondary("us"),
            ),
            (
                "Nonaktif".to_string(),
                d.cfg.kb_secondary_layout == "none",
                HitAction::SetKbSecondary("none"),
            ),
        ],
        d.pal,
    );

    page.section_title(
        canvas,
        fonts,
        if en { "Typing Repeat & Indicators" } else { "Kecepatan Ketik & Indikator" },
        d.pal,
    );

    let delay_ratio = ((d.cfg.kb_repeat_delay_ms.saturating_sub(150)) as f32 / 450.0).clamp(0.0, 1.0);
    page.slider_card(
        canvas,
        fonts,
        if en { "Repeat Delay" } else { "Jeda Sebelum Ulang Tombol (Repeat Delay)" },
        &format!("{} ms  (150 .. 600 ms)", d.cfg.kb_repeat_delay_ms),
        delay_ratio,
        HitAction::KbDelaySlider,
        None,
        d.pal,
    );

    let rate_ratio = ((d.cfg.kb_repeat_rate.saturating_sub(15)) as f32 / 45.0).clamp(0.0, 1.0);
    page.slider_card(
        canvas,
        fonts,
        if en { "Repeat Rate" } else { "Kecepatan Ulang Karakter (Repeat Rate)" },
        &format!("{} karakter/dtk  (15 .. 60)", d.cfg.kb_repeat_rate),
        rate_ratio,
        HitAction::KbRateSlider,
        None,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Caps Lock & Num Lock OSD" } else { "Notifikasi Layar Caps Lock & Num Lock" },
        if en {
            "Show visual banner when Caps Lock or Num Lock is pressed"
        } else {
            "Tampilkan indikator visual di layar saat Caps Lock atau Num Lock ditekan"
        },
        d.cfg.osd_caps_num_lock,
        HitAction::ToggleCapsNumOsd,
        d.pal,
    );

    page.text_input_card(
        canvas,
        fonts,
        if en { "Test Typing Area" } else { "Kotak Uji Ketik" },
        d.kb_test_input,
        if en { "Click here & hold a key..." } else { "Klik di sini lalu tahan tombol untuk menguji..." },
        d.focused_field == Some(TextFieldId::KeyboardTestBox),
        HitAction::FocusField(TextFieldId::KeyboardTestBox),
        None,
        d.pal,
    );

    page.section_title(
        canvas,
        fonts,
        if en { "Windows 11 Desktop Shortcuts" } else { "Pintasan Keyboard Windows 11 KarsaDE" },
        d.pal,
    );

    page.info_kv_card(
        canvas,
        fonts,
        &[
            ("Super (Win) / Alt+Space", "Buka Start Menu & Pencarian Cepat".to_string()),
            ("Win + Enter", "Buka Terminal Konsole (Fish Shell)".to_string()),
            ("Win + E", "Buka Dolphin File Manager".to_string()),
            ("Win + K", "Buka Kate Text Editor".to_string()),
            ("Win + I", "Buka Pengaturan Sistem (17 Modul)".to_string()),
            ("Win + Z / Win + Panah", "Snap Layouts & Snap Jendela Kiri/Kanan/Penuh".to_string()),
            ("Win + Tab / Win + 1..4", "Task View & Pindah Desktop Virtual 1..4".to_string()),
            ("Win + A / Win + N", "Quick Settings & Pusat Notifikasi + Kalender".to_string()),
            ("Win + L / Print", "Kunci Layar PAM & Simpan Screenshot PNG".to_string()),
        ],
        d.pal,
    );
}

pub fn render_accessibility(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Vision & Contrast" } else { "Penglihatan & Kontras Visual" },
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "High Contrast Theme" } else { "Tema Kontras Tinggi (High Contrast)" },
        if en {
            "Pure black background with vivid yellow/cyan borders across KarsaDE & KDE"
        } else {
            "Latar hitam pekat dengan garis tepi kontras tinggi di KarsaDE & aplikasi KDE"
        },
        d.cfg.high_contrast,
        HitAction::ToggleHighContrast,
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Text Scaling" } else { "Skala Ukuran Teks" },
        if en {
            "Magnify UI & KDE application font sizes"
        } else {
            "Perbesar ukuran huruf antarmuka sistem & aplikasi Dolphin/Kate/Konsole"
        },
        &[
            ("100%".to_string(), d.cfg.text_scale_pct == 100, HitAction::SetTextScale(100)),
            ("125%".to_string(), d.cfg.text_scale_pct == 125, HitAction::SetTextScale(125)),
            ("150%".to_string(), d.cfg.text_scale_pct == 150, HitAction::SetTextScale(150)),
            ("175%".to_string(), d.cfg.text_scale_pct == 175, HitAction::SetTextScale(175)),
        ],
        d.pal,
    );

    let zoom_pct = (d.cfg.screen_zoom * 100.0).round() as u16;
    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Magnifier / Screen Zoom" } else { "Perbesaran Layar (Magnifier)" },
        if en {
            "Preferred screen zoom factor"
        } else {
            "Faktor perbesaran tampilan bagi pembaca jarak jauh"
        },
        &[
            ("1.0x".to_string(), zoom_pct <= 105, HitAction::SetScreenZoom(100)),
            ("1.25x".to_string(), (120..135).contains(&zoom_pct), HitAction::SetScreenZoom(125)),
            ("1.5x".to_string(), (140..165).contains(&zoom_pct), HitAction::SetScreenZoom(150)),
            ("2.0x".to_string(), zoom_pct >= 180, HitAction::SetScreenZoom(200)),
        ],
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Reduce Transparency" } else { "Kurangi Transparansi (Solid Mica)" },
        if en {
            "Render taskbar and flyouts completely opaque for readability"
        } else {
            "Matikan efek tembus pandang Mica pada Taskbar & popup agar teks makin tegas"
        },
        d.cfg.reduce_transparency,
        HitAction::ToggleReduceTransparency,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Reduce Motion" } else { "Kurangi Efek Animasi" },
        if en {
            "Minimize transitions and motion effects"
        } else {
            "Minimalkan gerakan transisi antarmuka untuk kenyamanan visual"
        },
        d.cfg.reduce_motion,
        HitAction::ToggleReduceMotion,
        d.pal,
    );

    page.section_title(
        canvas,
        fonts,
        if en { "Hearing & Interaction" } else { "Pendengaran & Bantuan Interaksi" },
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Visual Alerts (Flash Notification)" } else { "Peringatan Visual (Visual Bell)" },
        if en {
            "Show visual banner cue alongside audio alerts"
        } else {
            "Tampilkan isyarat visual saat terjadi bunyi peringatan sistem/terminal"
        },
        d.cfg.visual_bell,
        HitAction::ToggleVisualBell,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Sticky Keys" } else { "Tombol Lekat (Sticky Keys)" },
        if en {
            "Press modifier keys (Ctrl, Alt, Win) one at a time instead of holding"
        } else {
            "Tekan tombol kombo (Ctrl, Alt, Win) secara berurutan tanpa harus menahan"
        },
        d.cfg.sticky_keys,
        HitAction::ToggleStickyKeys,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Slow Keys (Filter Keys)" } else { "Tombol Perlahan (Slow Keys)" },
        if en {
            "Ignore brief accidental keystrokes"
        } else {
            "Abaikan sentuhan tombol singkat yang tidak disengaja"
        },
        d.cfg.slow_keys,
        HitAction::ToggleSlowKeys,
        d.pal,
    );
}
