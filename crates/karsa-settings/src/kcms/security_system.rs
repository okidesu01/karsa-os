use crate::kcms::{HitAction, SettingsViewData, TextFieldId};
use crate::widgets::PageLayout;
use karsa_core::{
    format_clock_hm, local_date_parts, local_time_hms, month_name_localized, pasaran_jawa_name,
    weekday_name_localized, weekday_sun0,
};
use karsa_ui::{Canvas, FontSystem};

pub fn render_lock_screen(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Session Security & Auto-Lock" } else { "Keamanan Sesi & Penguncian Otomatis" },
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Auto-Lock Idle Timeout" } else { "Kunci Layar Otomatis Saat Diam (Idle)" },
        if en {
            "Automatically lock Wayland session after period of inactivity (or press Win+L)"
        } else {
            "Kunci sesi Wayland secara otomatis setelah tidak ada aktivitas (atau tekan Win+L)"
        },
        &[
            ("Tidak Pernah".to_string(), d.cfg.lock_timeout_mins == 0, HitAction::SetLockTimeout(0)),
            ("1 Menit".to_string(), d.cfg.lock_timeout_mins == 1, HitAction::SetLockTimeout(1)),
            ("5 Menit".to_string(), d.cfg.lock_timeout_mins == 5, HitAction::SetLockTimeout(5)),
            ("10 Menit".to_string(), d.cfg.lock_timeout_mins == 10, HitAction::SetLockTimeout(10)),
            ("15 Menit".to_string(), d.cfg.lock_timeout_mins == 15, HitAction::SetLockTimeout(15)),
            ("30 Menit".to_string(), d.cfg.lock_timeout_mins == 30, HitAction::SetLockTimeout(30)),
        ],
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Require PAM Password to Unlock" } else { "Wajibkan Kata Sandi PAM Saat Membuka Kunci" },
        if en {
            "Verify Linux account password via unix_chkpwd"
        } else {
            "Verifikasi kata sandi akun Linux secara aman melalui PAM unix_chkpwd"
        },
        d.cfg.lock_require_password,
        HitAction::ToggleLockRequirePassword,
        d.pal,
    );

    page.section_title(
        canvas,
        fonts,
        if en { "Lock Screen Appearance" } else { "Tampilan Layar Kunci" },
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Lock Screen Background" } else { "Gaya Latar Layar Kunci" },
        if en { "Visual backdrop when locked" } else { "Pilih desain latar belakang saat layar terkunci" },
        &[
            (
                "Windows 11 Bloom".to_string(),
                d.cfg.lock_wallpaper_style == "win11_bloom",
                HitAction::SetLockWallpaper("win11_bloom"),
            ),
            (
                "Batik Nusantara".to_string(),
                d.cfg.lock_wallpaper_style == "nusantara",
                HitAction::SetLockWallpaper("nusantara"),
            ),
            (
                "Aurora Mica".to_string(),
                d.cfg.lock_wallpaper_style == "aurora",
                HitAction::SetLockWallpaper("aurora"),
            ),
            (
                "Horizon Malam".to_string(),
                d.cfg.lock_wallpaper_style == "horizon",
                HitAction::SetLockWallpaper("horizon"),
            ),
        ],
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Show Large Clock & Date" } else { "Tampilkan Jam Besar & Penanggalan di Layar Kunci" },
        if en {
            "Display Windows 11 hero clock and calendar date"
        } else {
            "Perlihatkan jam digital ukuran besar beserta hari & Pasaran Jawa"
        },
        d.cfg.lock_show_clock,
        HitAction::ToggleLockShowClock,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Show Battery & Network Status" } else { "Tampilkan Status Baterai & Ringkasan di Layar Kunci" },
        if en {
            "Display battery percentage and status summary below unlock box"
        } else {
            "Tampilkan persentase daya baterai dan ringkasan notifikasi pada kartu kunci"
        },
        d.cfg.lock_show_status,
        HitAction::ToggleLockShowStatus,
        d.pal,
    );
}

pub fn render_permissions(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "App Privacy & Hardware Permissions" } else { "Privasi & Izin Akses Perangkat Aplikasi" },
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Camera Access" } else { "Akses Kamera (V4L2 / PipeWire Camera)" },
        if en {
            "Allow desktop and portal apps to access webcam video"
        } else {
            "Izinkan aplikasi menggunakan perangkat kamera/webcam melalui portal sistem"
        },
        d.cfg.perm_camera,
        HitAction::TogglePermCamera,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Microphone Access" } else { "Akses Mikrofon (PipeWire / ALSA Capture)" },
        if en {
            "Allow apps to record audio; turning off automatically mutes microphone"
        } else {
            "Izinkan perekaman suara; mematikan izin ini otomatis membisukan mikrofon perangkat"
        },
        d.cfg.perm_microphone,
        HitAction::TogglePermMicrophone,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Screen Capture & Sharing" } else { "Perekaman & Tangkapan Layar (Wayland Portal)" },
        if en {
            "Allow xdg-desktop-portal screen sharing and screenshot tools"
        } else {
            "Izinkan aplikasi berbagi layar atau menangkap tampilan Wayland"
        },
        d.cfg.perm_screencapture,
        HitAction::TogglePermScreencapture,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Location Services" } else { "Layanan Lokasi Geografis" },
        if en {
            "Allow applications to estimate regional location"
        } else {
            "Izinkan aplikasi meminta perkiraan lokasi wilayah perangkat"
        },
        d.cfg.perm_location,
        HitAction::TogglePermLocation,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Background Apps" } else { "Aplikasi Berjalan di Latar Belakang" },
        if en {
            "Allow helper daemons and tray tools to stay active when minimized"
        } else {
            "Izinkan layanan pendamping tetap berjalan saat jendelanya diminimalkan"
        },
        d.cfg.perm_background_apps,
        HitAction::TogglePermBackgroundApps,
        d.pal,
    );

    page.section_title(
        canvas,
        fonts,
        if en { "Default Core Desktop Applications" } else { "Aplikasi Inti Bawaan KarsaOS" },
        d.pal,
    );

    page.info_kv_card(
        canvas,
        fonts,
        &[
            ("Terminal Default", "KDE Konsole + Fish Shell (/usr/bin/fish) — Win+Enter".to_string()),
            ("File Manager Default", "KDE Dolphin (/usr/bin/dolphin) — Win+E".to_string()),
            ("Text Editor Default", "KDE Kate (/usr/bin/kate) — Win+K".to_string()),
            ("Integrasi Wayland", "qtwayland5 + Breeze Theme + xdg-desktop-portal".to_string()),
        ],
        d.pal,
    );
}

pub fn render_region_language(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Language & Regional Format" } else { "Bahasa Tampilan & Format Wilayah" },
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Windows / KarsaDE Display Language" } else { "Bahasa Antarmuka KarsaDE" },
        if en {
            "Applies immediately across Settings, Calendar, and Taskbar"
        } else {
            "Berlaku seketika pada seluruh halaman Pengaturan, Kalender, dan Taskbar"
        },
        &[
            (
                "Bahasa Indonesia".to_string(),
                d.cfg.display_language == "id",
                HitAction::SetDisplayLanguage("id"),
            ),
            (
                "English (International)".to_string(),
                d.cfg.display_language == "en",
                HitAction::SetDisplayLanguage("en"),
            ),
        ],
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Regional Locale Format (LANG / LC_ALL)" } else { "Format Regional angka, tanggal & mata uang (Locale)" },
        if en {
            "Exported to KDE apps (Dolphin, Kate, Konsole) on Wayland session start"
        } else {
            "Digunakan oleh Dolphin, Kate, dan Fish Shell untuk format tanggal & angka lokal"
        },
        &[
            (
                "Indonesia (id_ID.UTF-8)".to_string(),
                d.cfg.region_format == "id_ID.UTF-8",
                HitAction::SetRegionFormat("id_ID.UTF-8"),
            ),
            (
                "United States (en_US.UTF-8)".to_string(),
                d.cfg.region_format == "en_US.UTF-8",
                HitAction::SetRegionFormat("en_US.UTF-8"),
            ),
        ],
        d.pal,
    );

    let (yr, mo, dy) = local_date_parts();
    let sample_date = format!(
        "{}, {} {} {}",
        weekday_name_localized(weekday_sun0(yr, mo, dy), &d.cfg.display_language),
        dy,
        month_name_localized(mo, &d.cfg.display_language),
        yr
    );
    let sample_currency = if d.cfg.region_format == "id_ID.UTF-8" {
        "Rp 1.500.000,00"
    } else {
        "$1,500.00"
    };
    page.info_kv_card(
        canvas,
        fonts,
        &[
            (if en { "Date Example" } else { "Contoh Tanggal" }, sample_date),
            (if en { "Currency Example" } else { "Contoh Mata Uang" }, sample_currency.to_string()),
        ],
        d.pal,
    );
}

pub fn render_date_time(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Current Date & Time" } else { "Waktu & Penanggalan Saat Ini" },
        d.pal,
    );

    let (hr, mn, sc, _) = local_time_hms();
    let (yr, mo, dy) = local_date_parts();
    let wday = weekday_sun0(yr, mo, dy);
    let pasaran = pasaran_jawa_name(yr, mo, dy);
    page.info_kv_card(
        canvas,
        fonts,
        &[
            (
                if en { "Local Clock" } else { "Jam Sistem" },
                format!("{}  ({sc:02} dtk)", format_clock_hm(hr, mn, d.cfg.clock_24h)),
            ),
            (
                if en { "Calendar Date" } else { "Tanggal & Pasaran" },
                format!(
                    "{} {}, {} {} {}",
                    weekday_name_localized(wday, &d.cfg.display_language),
                    pasaran,
                    dy,
                    month_name_localized(mo, &d.cfg.display_language),
                    yr
                ),
            ),
            (
                if en { "Active Timezone" } else { "Zona Waktu Aktif" },
                d.cfg.timezone.clone(),
            ),
        ],
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Set Time Automatically (NTP)" } else { "Atur Waktu Otomatis via Internet (NTP)" },
        if en {
            "Synchronize system clock via systemd-timesyncd / timedatectl"
        } else {
            "Sinkronkan jam sistem secara akurat melalui layanan systemd-timesyncd"
        },
        d.cfg.ntp_auto_time,
        HitAction::ToggleNtpAutoTime,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "24-Hour Clock Format" } else { "Format Waktu 24-Jam" },
        if en {
            "Display 14:30 instead of 2:30 PM on Taskbar and Lock Screen"
        } else {
            "Tampilkan pukul 14:30 (24-jam) atau 2:30 PM (12-jam) di Taskbar & Layar Kunci"
        },
        d.cfg.clock_24h,
        HitAction::ToggleClock24h,
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Time Zone" } else { "Zona Waktu Nusantara & Dunia" },
        if en {
            "Applied directly via timedatectl set-timezone"
        } else {
            "Diterapkan langsung ke sistem Linux melalui timedatectl"
        },
        &[
            (
                "WIB (Asia/Jakarta)".to_string(),
                d.cfg.timezone == "Asia/Jakarta",
                HitAction::SetTimezone("Asia/Jakarta"),
            ),
            (
                "WITA (Asia/Makassar)".to_string(),
                d.cfg.timezone == "Asia/Makassar",
                HitAction::SetTimezone("Asia/Makassar"),
            ),
            (
                "WIT (Asia/Jayapura)".to_string(),
                d.cfg.timezone == "Asia/Jayapura",
                HitAction::SetTimezone("Asia/Jayapura"),
            ),
            (
                "Asia/Singapore".to_string(),
                d.cfg.timezone == "Asia/Singapore",
                HitAction::SetTimezone("Asia/Singapore"),
            ),
            (
                "UTC".to_string(),
                d.cfg.timezone == "UTC",
                HitAction::SetTimezone("UTC"),
            ),
        ],
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Additional Calendar in Flyout" } else { "Kalender Tambahan Nusantara" },
        if en {
            "Display 5-day Javanese Pasaran cycle (Legi, Pahing, Pon, Wage, Kliwon)"
        } else {
            "Tampilkan siklus hari Pasaran Jawa (Legi, Pahing, Pon, Wage, Kliwon) di Kalender"
        },
        &[
            (
                "Pasaran Jawa (Aktif)".to_string(),
                d.cfg.extra_calendar == "jawa",
                HitAction::SetExtraCalendar("jawa"),
            ),
            (
                "Tidak Ada".to_string(),
                d.cfg.extra_calendar == "none",
                HitAction::SetExtraCalendar("none"),
            ),
        ],
        d.pal,
    );
}

pub fn render_about_system(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Device Specifications" } else { "Spesifikasi Perangkat Keras" },
        d.pal,
    );

    page.text_input_card(
        canvas,
        fonts,
        if en { "Device Name (Hostname)" } else { "Nama Perangkat (Hostname)" },
        d.hostname_input,
        &d.about_info.hostname,
        d.focused_field == Some(TextFieldId::HostnameInput),
        HitAction::FocusField(TextFieldId::HostnameInput),
        Some(("Ubah Nama", HitAction::SaveHostname)),
        d.pal,
    );

    page.info_kv_card(
        canvas,
        fonts,
        &[
            (
                "Prosesor (CPU)",
                format!("{} ({} thread)", d.about_info.cpu_model, d.about_info.cpu_cores),
            ),
            (
                "Memori RAM",
                format!(
                    "{:.1} GiB ({} MiB terpasang)",
                    d.about_info.ram_total_mib as f32 / 1024.0,
                    d.about_info.ram_total_mib
                ),
            ),
            (
                "Penyimpanan Root (/)",
                format!(
                    "{:.1} GiB terpakai dari {:.1} GiB ({:.0}%)",
                    d.disk_usage.used_gib, d.disk_usage.total_gib, d.disk_usage.pct
                ),
            ),
            ("Grafis / KMS", d.about_info.gpu_driver.clone()),
            ("Waktu Aktif (Uptime)", d.about_info.uptime_str.clone()),
        ],
        d.pal,
    );

    page.section_title(
        canvas,
        fonts,
        if en { "KarsaOS & Desktop Specifications" } else { "Spesifikasi KarsaOS & Lingkungan Desktop" },
        d.pal,
    );

    page.info_kv_card(
        canvas,
        fonts,
        &[
            ("Edisi Sistem Operasi", d.about_info.os_name.clone()),
            ("Basis Distribusi", d.about_info.os_codename.clone()),
            ("Lingkungan Desktop", d.about_info.desktop_version.clone()),
            ("Protokol Tampilan", d.about_info.wayland_session.clone()),
            ("Versi Kernel Linux", d.about_info.kernel.clone()),
            ("Aplikasi Inti", "Konsole (Fish Shell)  •  Dolphin  •  Kate".to_string()),
        ],
        d.pal,
    );

    page.action_buttons_row(
        canvas,
        fonts,
        &[
            ("📈 Monitor Sistem", true, HitAction::LaunchMonitorApp),
            (">_ Konsole (Fish)", false, HitAction::LaunchKonsoleApp),
            ("📁 Dolphin", false, HitAction::LaunchDolphinApp),
            ("✎ Kate", false, HitAction::LaunchKateApp),
        ],
        d.pal,
    );
}

pub fn render_power_mgmt(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Battery & Power Status" } else { "Status Daya & Baterai" },
        d.pal,
    );

    let bat_txt = match d.power_state.battery_pct {
        Some(pct) => format!(
            "{pct}% ({})",
            if d.power_state.charging {
                "Sedang Mengisi Daya"
            } else {
                "Menggunakan Baterai"
            }
        ),
        None => "Daya Listrik AC Langsung (Desktop / VMware VM)".to_string(),
    };
    page.info_kv_card(
        canvas,
        fonts,
        &[
            ("Sumber Daya", bat_txt),
            (
                "Adaptor AC",
                if d.power_state.ac_online {
                    "Terhubung (Online)".to_string()
                } else {
                    "Tidak Terhubung".to_string()
                },
            ),
        ],
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Power Mode" } else { "Mode Kinerja & Penghematan Daya" },
        if en {
            "Balance energy efficiency and CPU responsiveness"
        } else {
            "Sesuaikan keseimbangan konsumsi daya baterai dan performa prosesor"
        },
        &[
            (
                "Hemat Daya".to_string(),
                d.cfg.power_profile == "powersaver",
                HitAction::SetPowerProfile("powersaver"),
            ),
            (
                "Seimbang (Disarankan)".to_string(),
                d.cfg.power_profile == "balanced",
                HitAction::SetPowerProfile("balanced"),
            ),
            (
                "Performa Tinggi".to_string(),
                d.cfg.power_profile == "performance",
                HitAction::SetPowerProfile("performance"),
            ),
        ],
        d.pal,
    );

    page.section_title(
        canvas,
        fonts,
        if en { "Screen, Sleep & Lid Controls" } else { "Batas Waktu Layar, Tidur & Penutup Laptop" },
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Turn Off Screen After" } else { "Redupkan / Matikan Layar Setelah" },
        if en { "Idle duration before dimming screen" } else { "Waktu tunggu sebelum layar dipadamkan" },
        &[
            ("Tidak Pernah".to_string(), d.cfg.screen_off_mins == 0, HitAction::SetScreenOffMins(0)),
            ("5 Menit".to_string(), d.cfg.screen_off_mins == 5, HitAction::SetScreenOffMins(5)),
            ("10 Menit".to_string(), d.cfg.screen_off_mins == 10, HitAction::SetScreenOffMins(10)),
            ("15 Menit".to_string(), d.cfg.screen_off_mins == 15, HitAction::SetScreenOffMins(15)),
            ("30 Menit".to_string(), d.cfg.screen_off_mins == 30, HitAction::SetScreenOffMins(30)),
        ],
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Put Device to Sleep After" } else { "Tidurkan Perangkat (Suspend) Setelah" },
        if en { "Idle duration before system suspend" } else { "Waktu tunggu sebelum sistem masuk mode tidur hemat energi" },
        &[
            ("Tidak Pernah".to_string(), d.cfg.sleep_mins == 0, HitAction::SetSleepMins(0)),
            ("15 Menit".to_string(), d.cfg.sleep_mins == 15, HitAction::SetSleepMins(15)),
            ("30 Menit".to_string(), d.cfg.sleep_mins == 30, HitAction::SetSleepMins(30)),
            ("60 Menit".to_string(), d.cfg.sleep_mins == 60, HitAction::SetSleepMins(60)),
        ],
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "When Laptop Lid is Closed" } else { "Aksi Saat Penutup Layar Laptop Ditutup" },
        if en { "Laptop lid switch action" } else { "Tindakan sistem ketika layar laptop ditutup" },
        &[
            (
                "Tidur (Suspend)".to_string(),
                d.cfg.lid_close_action == "suspend",
                HitAction::SetLidCloseAction("suspend"),
            ),
            (
                "Kunci Layar Saja".to_string(),
                d.cfg.lid_close_action == "lock",
                HitAction::SetLidCloseAction("lock"),
            ),
            (
                "Tetap Menyala".to_string(),
                d.cfg.lid_close_action == "nothing",
                HitAction::SetLidCloseAction("nothing"),
            ),
        ],
        d.pal,
    );

    page.section_title(
        canvas,
        fonts,
        if en { "Session Power Actions" } else { "Tindakan Daya Sistem" },
        d.pal,
    );

    page.action_buttons_row(
        canvas,
        fonts,
        &[
            ("☾ Tidur (Suspend)", false, HitAction::SystemPowerCmd("suspend")),
            ("↻ Mulai Ulang (Reboot)", false, HitAction::SystemPowerCmd("reboot")),
            ("⏻ Matikan Daya (Power Off)", true, HitAction::SystemPowerCmd("poweroff")),
        ],
        d.pal,
    );
}
