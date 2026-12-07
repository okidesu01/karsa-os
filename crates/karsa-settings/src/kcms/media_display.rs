use crate::kcms::{HitAction, SettingsViewData};
use crate::widgets::PageLayout;
use karsa_ui::{Canvas, FontSystem};

pub fn render_sound(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Output (Speakers / Headphones)" } else { "Perangkat Keluaran (Speaker / Headphone)" },
        d.pal,
    );

    page.info_kv_card(
        canvas,
        fonts,
        &[
            (
                if en { "Active Output Sink" } else { "Perangkat Output Aktif" },
                d.audio_state.sink_name.clone(),
            ),
            (
                if en { "Audio Backend" } else { "Server Audio" },
                format!("{} (PipeWire / WirePlumber / ALSA)", d.audio_state.backend),
            ),
        ],
        d.pal,
    );

    let out_status = if d.audio_state.muted {
        format!("{}%  [BISU / MUTED]", d.audio_state.volume_pct)
    } else {
        format!("{}%", d.audio_state.volume_pct)
    };
    page.slider_card(
        canvas,
        fonts,
        if en { "Master Output Volume" } else { "Volume Utama Speaker" },
        &out_status,
        d.audio_state.volume_pct as f32 / 100.0,
        HitAction::AudioOutputSlider,
        Some((
            if d.audio_state.muted { "Unmute" } else { "Mute" },
            d.audio_state.muted,
            HitAction::ToggleAudioMute,
        )),
        d.pal,
    );

    page.section_title(
        canvas,
        fonts,
        if en { "Input (Microphone)" } else { "Perangkat Masukan (Mikrofon)" },
        d.pal,
    );

    page.info_kv_card(
        canvas,
        fonts,
        &[(
            if en { "Active Input Source" } else { "Mikrofon Aktif" },
            format!("{} ({})", d.mic_state.source_name, d.mic_state.backend),
        )],
        d.pal,
    );

    let mic_status = if d.mic_state.muted || !d.cfg.perm_microphone {
        format!("{}%  [NONAKTIF / MUTED]", d.mic_state.volume_pct)
    } else {
        format!("{}%", d.mic_state.volume_pct)
    };
    page.slider_card(
        canvas,
        fonts,
        if en { "Microphone Gain / Volume" } else { "Volume & Sensitivitas Mikrofon" },
        &mic_status,
        d.mic_state.volume_pct as f32 / 100.0,
        HitAction::MicInputSlider,
        Some((
            if d.mic_state.muted { "Unmute" } else { "Mute" },
            d.mic_state.muted,
            HitAction::ToggleMicMute,
        )),
        d.pal,
    );

    page.section_title(
        canvas,
        fonts,
        if en { "System Sounds & App Mixer" } else { "Suara Sistem & Mixer Aplikasi" },
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Notification Sound Chimes" } else { "Efek Suara Notifikasi Sistem" },
        if en {
            "Play subtle sound chime when notifications arrive"
        } else {
            "Putar nada lembut saat notifikasi baru masuk (nonaktif otomatis saat DND)"
        },
        d.cfg.sound_notif_chime,
        HitAction::ToggleNotifChime,
        d.pal,
    );

    page.action_buttons_row(
        canvas,
        fonts,
        &[(
            if en { "↻ Refresh Audio Devices & Streams" } else { "↻ Segarkan Perangkat & Mixer Audio" },
            true,
            HitAction::RefreshAudio,
        )],
        d.pal,
    );

    if d.audio_streams.is_empty() {
        page.info_kv_card(
            canvas,
            fonts,
            &[(
                if en { "Active App Streams" } else { "Aliran Audio Aplikasi" },
                if en {
                    "No active audio playback streams right now.".to_string()
                } else {
                    "Belum ada aplikasi yang sedang memutar suara saat ini.".to_string()
                },
            )],
            d.pal,
        );
    } else {
        let rows: Vec<(&str, String)> = d
            .audio_streams
            .iter()
            .map(|s| ("Aplikasi Audio", format!("{} — {}% (#{})", s.app_name, s.volume_pct, s.id)))
            .collect();
        page.info_kv_card(canvas, fonts, &rows, d.pal);
    }
}

pub fn render_display(
    page: &mut PageLayout,
    canvas: &mut Canvas,
    fonts: &mut FontSystem,
    d: &SettingsViewData<'_>,
) {
    let en = d.cfg.is_en();
    page.section_title(
        canvas,
        fonts,
        if en { "Monitor & Resolution (DRM/KMS)" } else { "Layar & Resolusi Monitor (DRM/KMS)" },
        d.pal,
    );

    page.info_kv_card(
        canvas,
        fonts,
        &[
            (
                if en { "Connected Output" } else { "Konektor Layar" },
                d.display_info.connector.clone(),
            ),
            (
                if en { "Active KMS Mode" } else { "Resolusi KMS Aktif" },
                format!("{} @ 60 Hz", d.display_info.current_mode),
            ),
            (
                if en { "Requested Mode" } else { "Preferensi Resolusi" },
                d.cfg.preferred_resolution.clone(),
            ),
        ],
        d.pal,
    );

    let mut res_choices = Vec::new();
    res_choices.push((
        "Auto (Preferred)".to_string(),
        d.cfg.preferred_resolution == "auto",
        HitAction::SetPreferredResolution("auto".to_string()),
    ));
    for m in d.display_info.modes.iter().take(7) {
        res_choices.push((
            m.clone(),
            d.cfg.preferred_resolution == *m,
            HitAction::SetPreferredResolution(m.clone()),
        ));
    }
    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Display Resolution" } else { "Pilih Resolusi Layar" },
        if en {
            "Applied live via DRM/KMS modesetting on VMware / bare-metal GPUs"
        } else {
            "Diterapkan langsung ke konektor DRM/KMS (mendukung auto-resize VMware vmwgfx)"
        },
        &res_choices,
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Scale & Layout" } else { "Skala Antarmuka (UI Scaling)" },
        if en {
            "Applies QT_SCALE_FACTOR for Dolphin, Kate & Konsole alongside KarsaDE"
        } else {
            "Menyesuaikan skala tampilan aplikasi KDE (Dolphin, Kate, Konsole) & teks sistem"
        },
        &[
            (
                "100% (Disarankan)".to_string(),
                d.cfg.ui_scale_pct == 100,
                HitAction::SetUiScale(100),
            ),
            (
                "125% (Menengah)".to_string(),
                d.cfg.ui_scale_pct == 125,
                HitAction::SetUiScale(125),
            ),
            (
                "150% (HiDPI)".to_string(),
                d.cfg.ui_scale_pct == 150,
                HitAction::SetUiScale(150),
            ),
        ],
        d.pal,
    );

    page.choice_pills_card(
        canvas,
        fonts,
        if en { "Display Orientation" } else { "Orientasi Tampilan" },
        if en { "Screen rotation mode" } else { "Orientasi rotasi bidang layar" },
        &[
            (
                "Lanskap (Normal)".to_string(),
                d.cfg.display_orientation == "landscape",
                HitAction::SetOrientation("landscape"),
            ),
            (
                "Potret (90°)".to_string(),
                d.cfg.display_orientation == "portrait",
                HitAction::SetOrientation("portrait"),
            ),
            (
                "Lanskap Terbalik".to_string(),
                d.cfg.display_orientation == "inverted",
                HitAction::SetOrientation("inverted"),
            ),
        ],
        d.pal,
    );

    page.section_title(
        canvas,
        fonts,
        if en { "Brightness & Night Light" } else { "Kecerahan & Cahaya Malam (Night Light)" },
        d.pal,
    );

    let br_ratio = ((d.cfg.brightness_pct.saturating_sub(25)) as f32 / 75.0).clamp(0.0, 1.0);
    let hw_note = if d.power_state.has_hw_backlight {
        "Hardware Backlight + Software Dimmer"
    } else {
        "Software KMS Dimmer (VMware/Desktop)"
    };
    page.slider_card(
        canvas,
        fonts,
        if en { "Screen Brightness" } else { "Tingkat Kecerahan Layar" },
        &format!("{}%  ({hw_note})", d.cfg.brightness_pct),
        br_ratio,
        HitAction::BrightnessSlider,
        None,
        d.pal,
    );

    page.toggle_card(
        canvas,
        fonts,
        if en { "Night Light (Eye Comfort)" } else { "Cahaya Malam (Pelindung Mata)" },
        if en {
            "Reduce blue light emission with warm amber display filter"
        } else {
            "Kurangi pancaran sinar biru dengan filter warna hangat agar mata tidak lelah"
        },
        d.cfg.night_light,
        HitAction::ToggleNightLight,
        d.pal,
    );

    let nl_ratio = ((d.cfg.night_light_strength.saturating_sub(10)) as f32 / 90.0).clamp(0.0, 1.0);
    page.slider_card(
        canvas,
        fonts,
        if en { "Night Light Warmth Strength" } else { "Intensitas Kehangatan Cahaya Malam" },
        &format!("{}%  (10% .. 100%)", d.cfg.night_light_strength),
        nl_ratio,
        HitAction::NightLightStrengthSlider,
        None,
        d.pal,
    );
}
