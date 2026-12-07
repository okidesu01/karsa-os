use input::event::keyboard::{KeyState, KeyboardEventTrait};
use input::event::pointer::{ButtonState, PointerEvent};
use input::event::{Event as InputEvent, KeyboardEvent};
use input::{Libinput, LibinputInterface};
use karsa_core::{
    format_clock_hm, kde_sync, local_date_parts, local_time_hms, month_name_localized,
    os_pretty_name, pasaran_jawa_name, weekday_name_localized, weekday_sun0, KarsaConfig,
};
use karsa_drm::DrmOutputScanout;
use karsa_ui::{Canvas, FontKind, FontSystem, Rect};
use std::ffi::{CStr, CString};
use std::fs::{self, File, OpenOptions};
use std::os::fd::OwnedFd;
use std::os::unix::fs::{chown, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use xkbcommon::xkb;

const BTN_LEFT: u32 = 0x110;

#[link(name = "crypt")]
extern "C" {
    fn crypt(phrase: *const libc::c_char, setting: *const libc::c_char) -> *const libc::c_char;
}

struct DmInputInterface;

impl LibinputInterface for DmInputInterface {
    fn open_restricted(&mut self, path: &Path, flags: i32) -> Result<OwnedFd, i32> {
        OpenOptions::new()
            .custom_flags(flags)
            .read(
                (flags & libc::O_ACCMODE) == libc::O_RDONLY
                    || (flags & libc::O_ACCMODE) == libc::O_RDWR,
            )
            .write(
                (flags & libc::O_ACCMODE) == libc::O_WRONLY
                    || (flags & libc::O_ACCMODE) == libc::O_RDWR,
            )
            .open(path)
            .map(OwnedFd::from)
            .map_err(|e| e.raw_os_error().unwrap_or(libc::EACCES))
    }

    fn close_restricted(&mut self, fd: OwnedFd) {
        let _ = File::from(fd);
    }
}

#[derive(Clone, Debug)]
struct UserAccount {
    username: String,
    uid: u32,
    gid: u32,
    home: String,
    shell: String,
}

fn discover_users() -> Vec<UserAccount> {
    let mut users = Vec::new();
    if let Ok(passwd) = fs::read_to_string("/etc/passwd") {
        for line in passwd.lines() {
            let parts: Vec<&str> = line.split(':').collect();
            if parts.len() >= 7 {
                let uid: u32 = parts[2].parse().unwrap_or(99999);
                let gid: u32 = parts[3].parse().unwrap_or(99999);
                let shell = parts[6];
                if (1000..60000).contains(&uid)
                    && !shell.ends_with("nologin")
                    && !shell.ends_with("/false")
                {
                    users.push(UserAccount {
                        username: parts[0].to_string(),
                        uid,
                        gid,
                        home: parts[5].to_string(),
                        shell: shell.to_string(),
                    });
                }
            }
        }
    }
    if users.is_empty() {
        let default_shell = if Path::new("/usr/bin/fish").exists() {
            "/usr/bin/fish"
        } else {
            "/bin/bash"
        };
        users.push(UserAccount {
            username: "karsa".to_string(),
            uid: 1000,
            gid: 1000,
            home: "/home/karsa".to_string(),
            shell: default_shell.to_string(),
        });
    }
    users.sort_by_key(|u| if u.username == "karsa" { 0 } else { 1 });
    users
}

fn load_user_config(user: &UserAccount) -> KarsaConfig {
    KarsaConfig::load_from_home(Path::new(&user.home))
}

fn verify_shadow_password(username: &str, password: &str) -> bool {
    let Ok(shadow) = fs::read_to_string("/etc/shadow") else {
        return false;
    };
    for line in shadow.lines() {
        let parts: Vec<&str> = line.split(':').collect();
        if parts.len() >= 2 && parts[0] == username {
            let stored = parts[1];
            if stored.is_empty() {
                return password.is_empty();
            }
            if stored.starts_with('!') || stored.starts_with('*') {
                return false;
            }
            let Ok(c_pass) = CString::new(password) else {
                return false;
            };
            let Ok(c_salt) = CString::new(stored) else {
                return false;
            };
            unsafe {
                let res = crypt(c_pass.as_ptr(), c_salt.as_ptr());
                if res.is_null() {
                    return false;
                }
                let hashed = CStr::from_ptr(res).to_string_lossy();
                if hashed.len() != stored.len() {
                    return false;
                }
                let mut diff = 0u8;
                for (a, b) in hashed.bytes().zip(stored.bytes()) {
                    diff |= a ^ b;
                }
                return diff == 0;
            }
        }
    }
    false
}

struct DmUiState {
    users: Vec<UserAccount>,
    selected_user: usize,
    password: String,
    error_msg: Option<String>,
    cursor_x: f32,
    cursor_y: f32,
    screen_w: u32,
    screen_h: u32,
    fonts: FontSystem,
    canvas: Canvas,
}

impl DmUiState {
    fn layout(&self) -> (Rect, Rect, Rect, Rect, Rect) {
        let w = self.screen_w as f32;
        let h = self.screen_h as f32;
        let card = Rect::new((w - 400.0) * 0.5, (h - 320.0) * 0.5 + 34.0, 400.0, 316.0);
        let pass_box = Rect::new(card.x + 32.0, card.y + 174.0, card.w - 64.0, 42.0);
        let login_btn = Rect::new(card.x + 32.0, card.y + 230.0, card.w - 64.0, 42.0);
        let reboot_btn = Rect::new(w - 230.0, h - 52.0, 98.0, 34.0);
        let power_btn = Rect::new(w - 120.0, h - 52.0, 98.0, 34.0);
        (card, pass_box, login_btn, reboot_btn, power_btn)
    }

    fn user_btn_rect(&self) -> Rect {
        let (card, _, _, _, _) = self.layout();
        Rect::new(card.x + 32.0, card.y + 112.0, card.w - 64.0, 40.0)
    }

    fn render(&mut self) {
        let active_user = self.users.get(self.selected_user).cloned();
        let cfg = active_user
            .as_ref()
            .map(load_user_config)
            .unwrap_or_default();
        let pal = cfg.palette();
        self.canvas.resize(self.screen_w, self.screen_h);
        self.canvas
            .draw_wallpaper_with_image(&pal, &cfg.wallpaper_style, &cfg.wallpaper_image_path);

        let w = self.screen_w as f32;
        let h = self.screen_h as f32;

        // Subtle Windows 11 Sign-In Backdrop Veil
        self.canvas.fill_rect(
            Rect::new(0.0, 0.0, w, h),
            if pal.is_light {
                [236, 242, 250, 90]
            } else {
                [8, 12, 22, 115]
            },
        );

        // Windows 11 Hero Clock & Date above Sign-In Card
        let (hr, min, _, _) = local_time_hms();
        let clock_txt = format_clock_hm(hr, min, cfg.clock_24h);
        let cw = self.fonts.measure_text(&clock_txt, 54.0, FontKind::Bold);
        let (card, pass_box, login_btn, reboot_btn, power_btn) = self.layout();
        let clock_y = (card.y - 118.0).max(18.0);
        self.canvas.draw_text(
            &mut self.fonts,
            &clock_txt,
            (w - cw) * 0.5,
            clock_y,
            54.0,
            FontKind::Bold,
            [248, 250, 252, 255],
        );

        let (yr, mo, dy) = local_date_parts();
        let wday = weekday_sun0(yr, mo, dy);
        let pasaran = if cfg.extra_calendar == "jawa" {
            format!(" {}", pasaran_jawa_name(yr, mo, dy))
        } else {
            String::new()
        };
        let date_full = format!(
            "{}{}, {} {} {}",
            weekday_name_localized(wday, &cfg.display_language),
            pasaran,
            dy,
            month_name_localized(mo, &cfg.display_language),
            yr
        );
        let dw = self.fonts.measure_text(&date_full, 15.0, FontKind::Bold);
        self.canvas.draw_text(
            &mut self.fonts,
            &date_full,
            (w - dw) * 0.5,
            clock_y + 62.0,
            15.0,
            FontKind::Bold,
            [226, 232, 240, 240],
        );

        // Frosted Windows 11 Sign-in Card
        self.canvas.fill_rounded_rect(
            Rect::new(card.x + 4.0, card.y + 8.0, card.w, card.h),
            14.0,
            [0, 0, 0, 105],
        );
        self.canvas.draw_win11_card(card, &pal, true);

        // Circular User Avatar Badge
        let av_cx = card.x + card.w * 0.5;
        let av_cy = card.y + 52.0;
        self.canvas.fill_circle(av_cx, av_cy, 30.0, pal.bg_elevated);
        self.canvas
            .stroke_circle(av_cx, av_cy, 30.0, 2.0, pal.accent);
        let uname = active_user
            .as_ref()
            .map(|u| u.username.as_str())
            .unwrap_or("karsa");
        let initial = uname
            .chars()
            .next()
            .unwrap_or('K')
            .to_uppercase()
            .to_string();
        let iw = self.fonts.measure_text(&initial, 24.0, FontKind::Bold);
        self.canvas.draw_text(
            &mut self.fonts,
            &initial,
            av_cx - iw * 0.5,
            av_cy - 13.0,
            24.0,
            FontKind::Bold,
            pal.accent,
        );

        // User selector pill
        let user_btn = self.user_btn_rect();
        self.canvas
            .fill_rounded_rect(user_btn, 8.0, pal.bg_elevated);
        self.canvas
            .stroke_rounded_rect(user_btn, 8.0, 1.0, pal.border_subtle);
        let utitle = if self.users.len() > 1 {
            format!("{uname}  ▾")
        } else {
            uname.to_string()
        };
        let uw = self.fonts.measure_text(&utitle, 15.0, FontKind::Bold);
        self.canvas.draw_text(
            &mut self.fonts,
            &utitle,
            user_btn.x + (user_btn.w - uw) * 0.5,
            user_btn.y + 11.0,
            15.0,
            FontKind::Bold,
            pal.fg_primary,
        );

        // Password box with Windows 11 bottom accent underline
        self.canvas.fill_rounded_rect(pass_box, 7.0, pal.bg_base);
        self.canvas
            .stroke_rounded_rect(pass_box, 7.0, 1.2, pal.border_subtle);
        self.canvas.fill_rect(
            Rect::new(
                pass_box.x + 2.0,
                pass_box.y + pass_box.h - 2.5,
                pass_box.w - 4.0,
                2.5,
            ),
            pal.accent,
        );
        let masked: String = "•".repeat(self.password.chars().count());
        let display_pw = if masked.is_empty() {
            "Kata sandi (default: karsa)"
        } else {
            &masked
        };
        let pw_col = if masked.is_empty() {
            pal.fg_muted
        } else {
            pal.fg_primary
        };
        self.canvas.draw_text_clipped(
            &mut self.fonts,
            display_pw,
            pass_box.x + 14.0,
            pass_box.y + 12.0,
            14.0,
            FontKind::Regular,
            pw_col,
            Some(pass_box.w - 28.0),
        );

        // Sign-in button
        let btn_col = if login_btn.contains(self.cursor_x, self.cursor_y) {
            pal.accent_glow
        } else {
            pal.accent
        };
        self.canvas.fill_rounded_rect(login_btn, 7.0, btn_col);
        let label = "Masuk ke KarsaDE  →";
        let lw = self.fonts.measure_text(label, 14.5, FontKind::Bold);
        self.canvas.draw_text(
            &mut self.fonts,
            label,
            login_btn.x + (login_btn.w - lw) * 0.5,
            login_btn.y + 12.0,
            14.5,
            FontKind::Bold,
            pal.contrast_on_accent(),
        );

        let status_txt = self
            .error_msg
            .as_deref()
            .unwrap_or("Sesi Wayland: Windows 11 Modern • Konsole (Fish) • Dolphin • Kate");
        let status_col = if self.error_msg.is_some() {
            pal.danger
        } else {
            pal.fg_muted
        };
        let sw = self.fonts.measure_text(status_txt, 11.5, FontKind::Regular);
        self.canvas.draw_text_clipped(
            &mut self.fonts,
            status_txt,
            card.x + ((card.w - sw) * 0.5).max(16.0),
            card.y + 284.0,
            11.5,
            FontKind::Regular,
            status_col,
            Some(card.w - 32.0),
        );

        // Bottom-left OS badge
        self.canvas.draw_icon_win11_start(
            Rect::new(20.0, h - 44.0, 22.0, 22.0),
            pal.accent,
            pal.accent_glow,
        );
        self.canvas.draw_text(
            &mut self.fonts,
            &format!("{}  •  KarsaDE Windows 11 Edition (Rust)", os_pretty_name()),
            50.0,
            h - 41.0,
            12.5,
            FontKind::Bold,
            [236, 242, 250, 235],
        );

        // Bottom-right Reboot / Power pills
        self.canvas
            .fill_rounded_rect(reboot_btn, 8.0, pal.bg_elevated);
        self.canvas
            .stroke_rounded_rect(reboot_btn, 8.0, 1.0, pal.border_subtle);
        self.canvas.draw_text(
            &mut self.fonts,
            "↻ Reboot",
            reboot_btn.x + 16.0,
            reboot_btn.y + 9.0,
            12.5,
            FontKind::Bold,
            pal.fg_primary,
        );

        self.canvas
            .fill_rounded_rect(power_btn, 8.0, pal.bg_elevated);
        self.canvas
            .stroke_rounded_rect(power_btn, 8.0, 1.0, pal.danger);
        self.canvas.draw_text(
            &mut self.fonts,
            "⏻ Matikan",
            power_btn.x + 13.0,
            power_btn.y + 9.0,
            12.5,
            FontKind::Bold,
            pal.danger,
        );

        self.canvas
            .draw_cursor_sized(self.cursor_x, self.cursor_y, cfg.cursor_size, pal.accent);
    }
}

fn chown_recursive_best_effort(path: &Path, uid: u32, gid: u32) {
    let _ = chown(path, Some(uid), Some(gid));
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            let _ = chown(&p, Some(uid), Some(gid));
            if p.is_dir() {
                chown_recursive_best_effort(&p, uid, gid);
            }
        }
    }
}

fn launch_compositor_session(user: &UserAccount) {
    let runtime_dir = format!("/run/user/{}", user.uid);
    let _ = fs::create_dir_all(&runtime_dir);
    let _ = chown(&runtime_dir, Some(user.uid), Some(user.gid));
    let _ = fs::set_permissions(&runtime_dir, fs::Permissions::from_mode(0o700));

    let home_path = Path::new(&user.home);
    let cfg = load_user_config(user);
    let _ = fs::create_dir_all(home_path.join(".config/karsa"));
    let _ = fs::create_dir_all(home_path.join("Pictures"));
    let _ = kde_sync::sync_kde_and_shell_configs_in_home(&cfg, home_path);
    chown_recursive_best_effort(&home_path.join(".config"), user.uid, user.gid);
    chown_recursive_best_effort(&home_path.join(".local"), user.uid, user.gid);
    let _ = chown(home_path.join("Pictures"), Some(user.uid), Some(user.gid));

    let uname_c =
        CString::new(user.username.as_str()).unwrap_or_else(|_| CString::new("karsa").unwrap());
    let uid = user.uid;
    let gid = user.gid;

    let qt_scale = match cfg.ui_scale_pct {
        125 => "1.25",
        150 => "1.5",
        _ => "1",
    };

    let use_dbus_wrapper = Path::new("/usr/bin/dbus-run-session").exists();
    let mut cmd = if use_dbus_wrapper {
        let mut c = Command::new("/usr/bin/dbus-run-session");
        c.args(["--", "/usr/local/bin/karsa-compositor"]);
        c
    } else {
        Command::new("/usr/local/bin/karsa-compositor")
    };

    let preferred_shell = if Path::new("/usr/bin/fish").exists() {
        "/usr/bin/fish"
    } else {
        user.shell.as_str()
    };

    cmd.env_clear()
        .env("HOME", &user.home)
        .env("USER", &user.username)
        .env("LOGNAME", &user.username)
        .env("SHELL", preferred_shell)
        .env("LANG", &cfg.region_format)
        .env("LC_ALL", &cfg.region_format)
        .env("PATH", "/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin")
        .env("XDG_RUNTIME_DIR", &runtime_dir)
        .env("XDG_SESSION_TYPE", "wayland")
        .env("XDG_CURRENT_DESKTOP", "KDE")
        .env("XDG_SESSION_DESKTOP", "KarsaDE")
        .env("DESKTOP_SESSION", "karsa")
        .env("KDE_FULL_SESSION", "true")
        .env("KDE_SESSION_VERSION", "5")
        .env("QT_QPA_PLATFORM", "wayland;xcb")
        .env("QT_QPA_PLATFORMTHEME", "kde")
        .env("QT_STYLE_OVERRIDE", "breeze")
        .env("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1")
        .env("QT_AUTO_SCREEN_SCALE_FACTOR", "0")
        .env("QT_SCALE_FACTOR", qt_scale)
        .env("MOZ_ENABLE_WAYLAND", "1")
        .env("LIBSEAT_BACKEND", "seatd")
        .env("SEATD_SOCK", "/run/seatd.sock")
        .current_dir(&user.home);

    unsafe {
        cmd.pre_exec(move || {
            libc::setsid();
            libc::initgroups(uname_c.as_ptr(), gid as libc::gid_t);
            if libc::setgid(gid as libc::gid_t) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::setuid(uid as libc::uid_t) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }

    match cmd.spawn() {
        Ok(mut child) => {
            let _ = child.wait();
        }
        Err(e) => {
            log::error!("Gagal menjalankan karsa-compositor: {e}");
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}

fn open_drm_with_retry() -> DrmOutputScanout {
    loop {
        match DrmOutputScanout::open_primary() {
            Ok(out) => return out,
            Err(e) => {
                log::warn!("Menunggu DRM/KMS siap: {e}");
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    log::info!("Memulai karsa-dm (KarsaOS Windows 11 Display Manager)...");

    let xkb_ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let keymap = xkb::Keymap::new_from_names(
        &xkb_ctx,
        "evdev",
        "pc105",
        "us",
        "",
        None,
        xkb::KEYMAP_COMPILE_NO_FLAGS,
    )
    .expect("xkb keymap");

    loop {
        let mut drm = open_drm_with_retry();
        let (w, h) = drm.size();

        let mut libinput = Libinput::new_with_udev(DmInputInterface);
        if let Err(e) = libinput.udev_assign_seat("seat0") {
            log::error!("libinput udev_assign_seat gagal: {e:?}");
        }

        let mut xkb_state = xkb::State::new(&keymap);
        let users = discover_users();
        let mut ui = DmUiState {
            users,
            selected_user: 0,
            password: String::new(),
            error_msg: None,
            cursor_x: (w as f32) * 0.5,
            cursor_y: (h as f32) * 0.5,
            screen_w: w,
            screen_h: h,
            fonts: FontSystem::new(),
            canvas: Canvas::new(w, h),
        };

        let mut dirty = true;
        let mut last_clock = Instant::now();
        let authenticated_user: Option<UserAccount>;

        'login_loop: loop {
            if let Some((nw, nh)) = drm.reprobe_if_changed() {
                ui.screen_w = nw;
                ui.screen_h = nh;
                ui.cursor_x = ui.cursor_x.clamp(0.0, nw as f32 - 1.0);
                ui.cursor_y = ui.cursor_y.clamp(0.0, nh as f32 - 1.0);
                dirty = true;
            }

            if last_clock.elapsed() >= Duration::from_secs(15) {
                last_clock = Instant::now();
                dirty = true;
            }

            if libinput.dispatch().is_ok() {
                for ev in &mut libinput {
                    match ev {
                        InputEvent::Pointer(PointerEvent::Motion(m)) => {
                            ui.cursor_x =
                                (ui.cursor_x + m.dx() as f32).clamp(0.0, ui.screen_w as f32 - 1.0);
                            ui.cursor_y =
                                (ui.cursor_y + m.dy() as f32).clamp(0.0, ui.screen_h as f32 - 1.0);
                            dirty = true;
                        }
                        InputEvent::Pointer(PointerEvent::MotionAbsolute(m)) => {
                            ui.cursor_x = (m.absolute_x_transformed(ui.screen_w) as f32)
                                .clamp(0.0, ui.screen_w as f32 - 1.0);
                            ui.cursor_y = (m.absolute_y_transformed(ui.screen_h) as f32)
                                .clamp(0.0, ui.screen_h as f32 - 1.0);
                            dirty = true;
                        }
                        InputEvent::Pointer(PointerEvent::Button(b)) => {
                            if b.button() == BTN_LEFT && b.button_state() == ButtonState::Pressed {
                                let (_, _, login_btn, reboot_btn, power_btn) = ui.layout();
                                let user_btn = ui.user_btn_rect();
                                if user_btn.contains(ui.cursor_x, ui.cursor_y) && !ui.users.is_empty()
                                {
                                    ui.selected_user = (ui.selected_user + 1) % ui.users.len();
                                    ui.password.clear();
                                    ui.error_msg = None;
                                    dirty = true;
                                } else if login_btn.contains(ui.cursor_x, ui.cursor_y) {
                                    if let Some(u) = ui.users.get(ui.selected_user).cloned() {
                                        if verify_shadow_password(&u.username, &ui.password) {
                                            authenticated_user = Some(u);
                                            break 'login_loop;
                                        } else {
                                            ui.error_msg = Some(
                                                "Kata sandi tidak sesuai. Silakan coba lagi."
                                                    .to_string(),
                                            );
                                            ui.password.clear();
                                            dirty = true;
                                        }
                                    }
                                } else if reboot_btn.contains(ui.cursor_x, ui.cursor_y) {
                                    let _ = Command::new("/bin/systemctl").arg("reboot").spawn();
                                } else if power_btn.contains(ui.cursor_x, ui.cursor_y) {
                                    let _ = Command::new("/bin/systemctl").arg("poweroff").spawn();
                                }
                            }
                        }
                        InputEvent::Keyboard(KeyboardEvent::Key(k)) => {
                            let keycode = xkb::Keycode::new(k.key() + 8);
                            let pressed = k.key_state() == KeyState::Pressed;
                            let sym = xkb_state.key_get_one_sym(keycode);
                            let utf8 = xkb_state.key_get_utf8(keycode);
                            xkb_state.update_key(
                                keycode,
                                if pressed {
                                    xkb::KeyDirection::Down
                                } else {
                                    xkb::KeyDirection::Up
                                },
                            );

                            if pressed {
                                if sym == xkb::Keysym::Return || sym == xkb::Keysym::KP_Enter {
                                    if let Some(u) = ui.users.get(ui.selected_user).cloned() {
                                        if verify_shadow_password(&u.username, &ui.password) {
                                            authenticated_user = Some(u);
                                            break 'login_loop;
                                        } else {
                                            ui.error_msg = Some(
                                                "Kata sandi tidak sesuai. Silakan coba lagi."
                                                    .to_string(),
                                            );
                                            ui.password.clear();
                                            dirty = true;
                                        }
                                    }
                                } else if sym == xkb::Keysym::BackSpace {
                                    ui.password.pop();
                                    ui.error_msg = None;
                                    dirty = true;
                                } else if sym == xkb::Keysym::Escape {
                                    ui.password.clear();
                                    ui.error_msg = None;
                                    dirty = true;
                                } else if sym == xkb::Keysym::Tab && !ui.users.is_empty() {
                                    ui.selected_user = (ui.selected_user + 1) % ui.users.len();
                                    ui.password.clear();
                                    ui.error_msg = None;
                                    dirty = true;
                                } else {
                                    for ch in utf8.chars() {
                                        if !ch.is_control() && ui.password.len() < 64 {
                                            ui.password.push(ch);
                                            ui.error_msg = None;
                                            dirty = true;
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }

            if dirty {
                ui.render();
                if let Err(e) = drm.present_rgba(ui.canvas.data()) {
                    log::warn!("present_rgba karsa-dm gagal: {e}");
                }
                dirty = false;
            }

            std::thread::sleep(Duration::from_millis(16));
        }

        drm.release_master();
        if let Some(user) = authenticated_user {
            log::info!("Login berhasil untuk '{}', memulai sesi Wayland...", user.username);
            launch_compositor_session(&user);
            log::info!("Sesi Wayland berakhir, kembali ke layar masuk.");
        }
    }
}
