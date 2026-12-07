use crate::KarsaConfig;
use std::fs;
use std::path::{Path, PathBuf};

fn rgb_csv(c: [u8; 4]) -> String {
    format!("{},{},{}", c[0], c[1], c[2])
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Synchronizes KarsaDE's theme, font, mouse handedness, and Fish terminal profile
/// into standard KDE/Qt5 (`kdeglobals`), Konsole (`Karsa.profile` + `konsolerc`),
/// and Fontconfig (`fonts.conf`) files so Dolphin, Kate, and Konsole seamlessly
/// match the Windows 11 Modern KarsaDE appearance on Wayland.
pub fn sync_kde_and_shell_configs(cfg: &KarsaConfig) -> std::io::Result<()> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home/karsa".to_string());
    sync_kde_and_shell_configs_in_home(cfg, Path::new(&home))
}

pub fn sync_kde_and_shell_configs_in_home(cfg: &KarsaConfig, home: &Path) -> std::io::Result<()> {
    let config_dir: PathBuf = home.join(".config");
    let local_share: PathBuf = home.join(".local").join("share");
    let konsole_dir = local_share.join("konsole");
    let fontconfig_dir = config_dir.join("fontconfig");
    let fish_dir = config_dir.join("fish");

    fs::create_dir_all(&config_dir)?;
    fs::create_dir_all(&konsole_dir)?;
    fs::create_dir_all(&fontconfig_dir)?;
    fs::create_dir_all(&fish_dir)?;

    let pal = cfg.palette();
    let icon_theme = if pal.is_light { "breeze" } else { "breeze-dark" };
    let color_scheme_name = if cfg.high_contrast {
        "KarsaHighContrast"
    } else if pal.is_light {
        "BreezeLight"
    } else {
        "BreezeDark"
    };

    let font_pt = ((cfg.font_size_base as u32 * cfg.text_scale_pct as u32) / 100).clamp(9, 24);
    let small_pt = font_pt.saturating_sub(2).max(8);
    let ui_font = if cfg.ui_font_name.trim().is_empty() {
        "DejaVu Sans"
    } else {
        cfg.ui_font_name.trim()
    };
    let mono_font = if cfg.mono_font_name.trim().is_empty() {
        "DejaVu Sans Mono"
    } else {
        cfg.mono_font_name.trim()
    };

    let bg_base = rgb_csv(pal.bg_base);
    let bg_surface = rgb_csv(pal.bg_surface);
    let bg_elevated = rgb_csv(pal.bg_elevated);
    let fg_primary = rgb_csv(pal.fg_primary);
    let fg_muted = rgb_csv(pal.fg_muted);
    let accent = rgb_csv(pal.accent);
    let accent_glow = rgb_csv(pal.accent_glow);
    let on_accent = rgb_csv(pal.contrast_on_accent());
    let danger = rgb_csv(pal.danger);
    let warning = rgb_csv(pal.warning);
    let success = rgb_csv(pal.success);

    let kdeglobals = format!(
        "[ColorEffects:Disabled]\n\
Color=56,56,56\n\
ColorAmount=0\n\
ColorEffect=0\n\
ContrastAmount=0.65\n\
ContrastEffect=1\n\
IntensityAmount=0.1\n\
IntensityEffect=2\n\
\n\
[Colors:Button]\n\
BackgroundAlternate={bg_surface}\n\
BackgroundNormal={bg_elevated}\n\
DecorationFocus={accent}\n\
DecorationHover={accent_glow}\n\
ForegroundActive={accent}\n\
ForegroundInactive={fg_muted}\n\
ForegroundLink={accent}\n\
ForegroundNegative={danger}\n\
ForegroundNeutral={warning}\n\
ForegroundNormal={fg_primary}\n\
ForegroundPositive={success}\n\
ForegroundVisited={accent_glow}\n\
\n\
[Colors:Selection]\n\
BackgroundAlternate={accent}\n\
BackgroundNormal={accent}\n\
DecorationFocus={accent}\n\
DecorationHover={accent_glow}\n\
ForegroundActive={on_accent}\n\
ForegroundInactive={on_accent}\n\
ForegroundLink={on_accent}\n\
ForegroundNegative={danger}\n\
ForegroundNeutral={warning}\n\
ForegroundNormal={on_accent}\n\
ForegroundPositive={success}\n\
ForegroundVisited={on_accent}\n\
\n\
[Colors:Tooltip]\n\
BackgroundAlternate={bg_surface}\n\
BackgroundNormal={bg_elevated}\n\
DecorationFocus={accent}\n\
DecorationHover={accent_glow}\n\
ForegroundActive={accent}\n\
ForegroundInactive={fg_muted}\n\
ForegroundLink={accent}\n\
ForegroundNegative={danger}\n\
ForegroundNeutral={warning}\n\
ForegroundNormal={fg_primary}\n\
ForegroundPositive={success}\n\
ForegroundVisited={accent_glow}\n\
\n\
[Colors:View]\n\
BackgroundAlternate={bg_surface}\n\
BackgroundNormal={bg_base}\n\
DecorationFocus={accent}\n\
DecorationHover={accent_glow}\n\
ForegroundActive={accent}\n\
ForegroundInactive={fg_muted}\n\
ForegroundLink={accent}\n\
ForegroundNegative={danger}\n\
ForegroundNeutral={warning}\n\
ForegroundNormal={fg_primary}\n\
ForegroundPositive={success}\n\
ForegroundVisited={accent_glow}\n\
\n\
[Colors:Window]\n\
BackgroundAlternate={bg_base}\n\
BackgroundNormal={bg_surface}\n\
DecorationFocus={accent}\n\
DecorationHover={accent_glow}\n\
ForegroundActive={accent}\n\
ForegroundInactive={fg_muted}\n\
ForegroundLink={accent}\n\
ForegroundNegative={danger}\n\
ForegroundNeutral={warning}\n\
ForegroundNormal={fg_primary}\n\
ForegroundPositive={success}\n\
ForegroundVisited={accent_glow}\n\
\n\
[General]\n\
ColorScheme={color_scheme_name}\n\
Name=KarsaDE Windows 11\n\
fixed={mono_font},{font_pt},-1,5,50,0,0,0,0,0\n\
font={ui_font},{font_pt},-1,5,50,0,0,0,0,0\n\
menuFont={ui_font},{font_pt},-1,5,50,0,0,0,0,0\n\
smallestReadableFont={ui_font},{small_pt},-1,5,50,0,0,0,0,0\n\
toolBarFont={ui_font},{font_pt},-1,5,50,0,0,0,0,0\n\
widgetStyle=Breeze\n\
\n\
[Icons]\n\
Theme={icon_theme}\n\
\n\
[KDE]\n\
LookAndFeelPackage=org.kde.breezedark.desktop\n\
SingleClick=false\n\
widgetStyle=Breeze\n\
\n\
[Mouse]\n\
XLbInptLeftHanded={left_handed}\n",
        left_handed = if cfg.mouse_primary_right { "true" } else { "false" }
    );
    fs::write(config_dir.join("kdeglobals"), kdeglobals)?;

    let konsole_scheme = if pal.is_light {
        "BlackOnWhite"
    } else {
        "Breeze"
    };
    let fish_bin = if Path::new("/usr/bin/fish").exists() {
        "/usr/bin/fish"
    } else {
        "/bin/bash"
    };
    let konsole_profile = format!(
        "[Appearance]\n\
ColorScheme={konsole_scheme}\n\
Font={mono_font},{font_pt},-1,5,50,0,0,0,0,0\n\
LineSpacing=1\n\
\n\
[Cursor Options]\n\
CursorShape=0\n\
UseCustomCursorColor=false\n\
\n\
[General]\n\
Command={fish_bin}\n\
Name=Karsa Fish\n\
Parent=FALLBACK/\n\
TerminalMargin=8\n\
\n\
[Scrolling]\n\
HistoryMode=1\n\
HistorySize=10000\n"
    );
    fs::write(konsole_dir.join("Karsa.profile"), konsole_profile)?;

    let konsolerc = "[Desktop Entry]\n\
DefaultProfile=Karsa.profile\n\
\n\
[KonsoleWindow]\n\
RememberWindowSize=true\n\
ShowMenuBarByDefault=false\n\
\n\
[TabBar]\n\
TabBarPosition=Top\n\
TabBarVisibility=ShowTabBarWhenNeeded\n";
    let konsolerc_path = config_dir.join("konsolerc");
    if !konsolerc_path.exists() {
        fs::write(konsolerc_path, konsolerc)?;
    }

    let fish_cfg_path = fish_dir.join("config.fish");
    if !fish_cfg_path.exists() {
        let fish_cfg = "# KarsaOS 1.0 (\"Nusantara\") — Konsole + Fish Shell\n\
if status is-interactive\n\
    set -g fish_greeting \"Selamat datang di KarsaOS 1.0 (Nusantara) — KarsaDE Windows 11 Modern\"\n\
end\n";
        fs::write(fish_cfg_path, fish_cfg)?;
    }

    let hint_style = match cfg.font_hinting.as_str() {
        "none" => "hintnone",
        "medium" => "hintmedium",
        "full" => "hintfull",
        _ => "hintslight",
    };
    let antialias = if cfg.font_antialias { "true" } else { "false" };
    let hinting_on = if cfg.font_hinting == "none" {
        "false"
    } else {
        "true"
    };
    let fonts_conf = format!(
        "<?xml version=\"1.0\"?>\n\
<!DOCTYPE fontconfig SYSTEM \"urn:fontconfig:fonts.dtd\">\n\
<fontconfig>\n\
  <match target=\"font\">\n\
    <edit name=\"antialias\" mode=\"assign\"><bool>{antialias}</bool></edit>\n\
    <edit name=\"hinting\" mode=\"assign\"><bool>{hinting_on}</bool></edit>\n\
    <edit name=\"hintstyle\" mode=\"assign\"><const>{hint_style}</const></edit>\n\
    <edit name=\"rgba\" mode=\"assign\"><const>rgb</const></edit>\n\
  </match>\n\
  <alias>\n\
    <family>sans-serif</family>\n\
    <prefer><family>{ui_xml}</family></prefer>\n\
  </alias>\n\
  <alias>\n\
    <family>monospace</family>\n\
    <prefer><family>{mono_xml}</family></prefer>\n\
  </alias>\n\
</fontconfig>\n",
        ui_xml = xml_escape(ui_font),
        mono_xml = xml_escape(mono_font),
    );
    fs::write(fontconfig_dir.join("fonts.conf"), fonts_conf)?;

    Ok(())
}
