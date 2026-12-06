use input::event::keyboard::{KeyState, KeyboardEventTrait};
use input::event::pointer::{ButtonState, PointerEvent};
use input::event::{Event as InputEvent, KeyboardEvent};
use input::{Libinput, LibinputInterface};
use karsa_core::{local_time_hms, os_pretty_name, KarsaConfig};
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
            .read((flags & libc::O_ACCMODE) == libc::O_RDONLY || (flags & libc::O_ACCMODE) == libc::O_RDWR)
            .write((flags & libc::O_ACCMODE) == libc::O_WRONLY || (flags & libc::O_ACCMODE) == libc::O_RDWR)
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
        users.push(UserAccount {
            username: "karsa".to_string(),
            uid: 1000,
            gid: 1000,
            home: "/home/karsa".to_string(),
            shell: "/bin/bash".to_string(),
        });
    }
    // Put "karsa" first if present
    users.sort_by_key(|u| if u.username == "karsa" { 0 } else { 1 });
    users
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
        let card = Rect::new((w - 430.0) * 0.5, (h - 330.0) * 0.5, 430.0, 330.0);
        let user_btn = Rect::new(card.x + 28.0, card.y + 92.0, card.w - 56.0, 44.0);
        let pass_box = Rect::new(card.x + 28.0, card.y + 168.0, card.w - 56.0, 44.0);
        let login_btn = Rect::new(card.x + 28.0, card.y + 234.0, card.w - 56.0, 46.0);
        let reboot_btn = Rect::new(w - 230.0, h - 54.0, 96.0, 34.0);
        let power_btn = Rect::new(w - 122.0, h - 54.0, 96.0, 34.0);
        // Pack into tuple + compute user_btn separately if needed
        let _ = user_btn;
        (card, pass_box, login_btn, reboot_btn, power_btn)
    }

    fn user_btn_rect(&self) -> Rect {
        let (card, _, _, _, _) = self.layout();
        Rect::new(card.x + 28.0, card.y + 92.0, card.w - 56.0, 44.0)
    }

    fn render(&mut self) {
        let cfg = KarsaConfig::load();
        let pal = cfg.palette();
        self.canvas.resize(self.screen_w, self.screen_h);
        self.canvas.draw_wallpaper(&pal);

        let w = self.screen_w as f32;
        let h = self.screen_h as f32;

        // Top bar
        self.canvas
            .fill_rect(Rect::new(0.0, 0.0, w, 38.0), [pal.bg_surface[0], pal.bg_surface[1], pal.bg_surface[2], 220]);
        self.canvas.draw_icon_karsa(
            Rect::new(16.0, 8.0, 22.0, 22.0),
            pal.accent,
            pal.accent_glow,
        );
        self.canvas.draw_text(
            &mut self.fonts,
            &format!("{}  •  Wayland Rust Display Manager", os_pretty_name()),
            46.0,
            10.0,
            14.0,
            FontKind::Bold,
            pal.fg_primary,
        );
        let (hr, min, _, date_str) = local_time_hms();
        let clock_str = format!("{date_str}   {hr:02}:{min:02}");
        let cw = self.fonts.measure_text(&clock_str, 14.0, FontKind::Bold);
        self.canvas.draw_text(
            &mut self.fonts,
            &clock_str,
            w - cw - 20.0,
            10.0,
            14.0,
            FontKind::Bold,
            pal.fg_primary,
        );

        let (card, pass_box, login_btn, reboot_btn, power_btn) = self.layout();
        let user_btn = self.user_btn_rect();

        // Card container
        self.canvas.fill_rounded_rect(
            Rect::new(card.x + 6.0, card.y + 8.0, card.w, card.h),
            16.0,
            [0, 0, 0, 110],
        );
        self.canvas.fill_rounded_rect(card, 16.0, pal.bg_surface);
        self.canvas.stroke_rounded_rect(card, 16.0, 1.5, pal.border_subtle);

        self.canvas.draw_text(
            &mut self.fonts,
            "Selamat Datang di KarsaDE",
            card.x + 28.0,
            card.y + 24.0,
            21.0,
            FontKind::Bold,
            pal.fg_primary,
        );
        self.canvas.draw_text(
            &mut self.fonts,
            "Sesi: KarsaOS Wayland (Smithay Compositor)",
            card.x + 28.0,
            card.y + 52.0,
            13.0,
            FontKind::Regular,
            pal.accent_glow,
        );

        // User selector
        let uname = self
            .users
            .get(self.selected_user)
            .map(|u| u.username.as_str())
            .unwrap_or("karsa");
        self.canvas.fill_rounded_rect(user_btn, 10.0, pal.bg_elevated);
        self.canvas.stroke_rounded_rect(user_btn, 10.0, 1.0, pal.border_subtle);
        self.canvas.draw_text(
            &mut self.fonts,
            &format!("Pengguna:  {uname}"),
            user_btn.x + 14.0,
            user_btn.y + 13.0,
            15.0,
            FontKind::Bold,
            pal.fg_primary,
        );
        if self.users.len() > 1 {
            self.canvas.draw_text(
                &mut self.fonts,
                "Ganti ▾",
                user_btn.x + user_btn.w - 64.0,
                user_btn.y + 14.0,
                13.0,
                FontKind::Regular,
                pal.fg_muted,
            );
        }

        // Password box
        self.canvas.draw_text(
            &mut self.fonts,
            "Kata Sandi:",
            pass_box.x,
            pass_box.y - 22.0,
            13.0,
            FontKind::Regular,
            pal.fg_muted,
        );
        self.canvas.fill_rounded_rect(pass_box, 10.0, pal.bg_base);
        self.canvas.stroke_rounded_rect(pass_box, 10.0, 1.8, pal.accent);
        let masked: String = "•".repeat(self.password.chars().count());
        let display_pw = if masked.is_empty() {
            "Ketik sandi (default: karsa)..."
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
            pass_box.y + 13.0,
            15.0,
            FontKind::Mono,
            pw_col,
            Some(pass_box.w - 28.0),
        );

        // Login button
        let btn_col = if login_btn.contains(self.cursor_x, self.cursor_y) {
            pal.accent_glow
        } else {
            pal.accent
        };
        self.canvas.fill_rounded_rect(login_btn, 10.0, btn_col);
        let label = "Masuk ke KarsaDE  →";
        let lw = self.fonts.measure_text(label, 15.0, FontKind::Bold);
        self.canvas.draw_text(
            &mut self.fonts,
            label,
            login_btn.x + (login_btn.w - lw) * 0.5,
            login_btn.y + 14.0,
            15.0,
            FontKind::Bold,
            [10, 14, 20, 255],
        );

        if let Some(err) = &self.error_msg {
            self.canvas.draw_text(
                &mut self.fonts,
                err,
                card.x + 28.0,
                card.y + 294.0,
                13.0,
                FontKind::Bold,
                pal.danger,
            );
        } else {
            self.canvas.draw_text(
                &mut self.fonts,
                "Live Login: user 'karsa'  •  sandi 'karsa'",
                card.x + 28.0,
                card.y + 294.0,
                12.5,
                FontKind::Regular,
                pal.fg_muted,
            );
        }

        // Bottom power controls
        self.canvas.fill_rounded_rect(reboot_btn, 8.0, pal.bg_elevated);
        self.canvas.stroke_rounded_rect(reboot_btn, 8.0, 1.0, pal.border_subtle);
        self.canvas.draw_text(
            &mut self.fonts,
            "↻ Reboot",
            reboot_btn.x + 15.0,
            reboot_btn.y + 9.0,
            13.0,
            FontKind::Bold,
            pal.fg_primary,
        );

        self.canvas.fill_rounded_rect(power_btn, 8.0, pal.bg_elevated);
        self.canvas.stroke_rounded_rect(power_btn, 8.0, 1.0, pal.danger);
        self.canvas.draw_text(
            &mut self.fonts,
            "⏻ Matikan",
            power_btn.x + 12.0,
            power_btn.y + 9.0,
            13.0,
            FontKind::Bold,
            pal.danger,
        );

        // Bottom-left info
        self.canvas.draw_text(
            &mut self.fonts,
            "Dibangun dari nol dengan Rust  •  Basis Debian 12 Bookworm",
            20.0,
            h - 32.0,
            12.5,
            FontKind::Regular,
            pal.fg_muted,
        );

        // Cursor
        self.canvas.draw_cursor(self.cursor_x, self.cursor_y, pal.accent);
    }
}

fn launch_compositor_session(user: &UserAccount) {
    let runtime_dir = format!("/run/user/{}", user.uid);
    let _ = fs::create_dir_all(&runtime_dir);
    let _ = chown(&runtime_dir, Some(user.uid), Some(user.gid));
    let _ = fs::set_permissions(&runtime_dir, fs::Permissions::from_mode(0o700));

    let cfg_dir = format!("{}/.config/karsa", user.home);
    let _ = fs::create_dir_all(&cfg_dir);
    let _ = chown(format!("{}/.config", user.home), Some(user.uid), Some(user.gid));
    let _ = chown(&cfg_dir, Some(user.uid), Some(user.gid));

    let uname_c = CString::new(user.username.as_str()).unwrap_or_else(|_| CString::new("karsa").unwrap());
    let uid = user.uid;
    let gid = user.gid;

    let mut cmd = Command::new("/usr/local/bin/karsa-compositor");
    cmd.env_clear()
        .env("HOME", &user.home)
        .env("USER", &user.username)
        .env("LOGNAME", &user.username)
        .env("SHELL", &user.shell)
        .env("PATH", "/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin")
        .env("XDG_RUNTIME_DIR", &runtime_dir)
        .env("XDG_SESSION_TYPE", "wayland")
        .env("XDG_CURRENT_DESKTOP", "KarsaDE")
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
    log::info!("Memulai karsa-dm (KarsaOS Display Manager)...");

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

            if last_clock.elapsed() >= Duration::from_secs(10) {
                last_clock = Instant::now();
                dirty = true;
            }

            if dirty {
                ui.render();
                if let Err(e) = drm.present_rgba(ui.canvas.data()) {
                    log::error!("DRM present gagal: {e}");
                }
                dirty = false;
            }

            let _ = libinput.dispatch();
            let mut had_events = false;
            for event in &mut libinput {
                had_events = true;
                match event {
                    InputEvent::Pointer(PointerEvent::Motion(m)) => {
                        ui.cursor_x = (ui.cursor_x + m.dx() as f32).clamp(0.0, ui.screen_w as f32 - 1.0);
                        ui.cursor_y = (ui.cursor_y + m.dy() as f32).clamp(0.0, ui.screen_h as f32 - 1.0);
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
                            if user_btn.contains(ui.cursor_x, ui.cursor_y) && ui.users.len() > 1 {
                                ui.selected_user = (ui.selected_user + 1) % ui.users.len();
                                ui.error_msg = None;
                                dirty = true;
                            } else if login_btn.contains(ui.cursor_x, ui.cursor_y) {
                                let u = ui.users[ui.selected_user].clone();
                                if verify_shadow_password(&u.username, &ui.password) {
                                    authenticated_user = Some(u);
                                    break 'login_loop;
                                } else {
                                    ui.password.clear();
                                    ui.error_msg = Some("Kata sandi salah. Coba lagi.".to_string());
                                    dirty = true;
                                }
                            } else if reboot_btn.contains(ui.cursor_x, ui.cursor_y) {
                                let _ = Command::new("systemctl").arg("reboot").spawn();
                            } else if power_btn.contains(ui.cursor_x, ui.cursor_y) {
                                let _ = Command::new("systemctl").arg("poweroff").spawn();
                            }
                        }
                    }
                    InputEvent::Keyboard(KeyboardEvent::Key(k)) => {
                        let keycode = xkb::Keycode::new(k.key() + 8);
                        let dir = match k.key_state() {
                            KeyState::Pressed => xkb::KeyDirection::Down,
                            KeyState::Released => xkb::KeyDirection::Up,
                        };
                        xkb_state.update_key(keycode, dir);

                        if k.key_state() == KeyState::Pressed {
                            let sym = xkb_state.key_get_one_sym(keycode);
                            if sym == xkb::Keysym::Return || sym == xkb::Keysym::KP_Enter {
                                let u = ui.users[ui.selected_user].clone();
                                if verify_shadow_password(&u.username, &ui.password) {
                                    authenticated_user = Some(u);
                                    break 'login_loop;
                                } else {
                                    ui.password.clear();
                                    ui.error_msg = Some("Kata sandi salah. Coba lagi.".to_string());
                                    dirty = true;
                                }
                            } else if sym == xkb::Keysym::BackSpace {
                                ui.password.pop();
                                ui.error_msg = None;
                                dirty = true;
                            } else if sym == xkb::Keysym::Tab && ui.users.len() > 1 {
                                ui.selected_user = (ui.selected_user + 1) % ui.users.len();
                                dirty = true;
                            } else {
                                let ch = xkb_state.key_get_utf8(keycode);
                                if !ch.is_empty() && ch.chars().all(|c| !c.is_control()) {
                                    ui.password.push_str(&ch);
                                    ui.error_msg = None;
                                    dirty = true;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }

            if !had_events {
                std::thread::sleep(Duration::from_millis(16));
            }
        }

        // Release all DRM & input device FDs before launching Wayland compositor!
        drop(libinput);
        drm.release_master();

        log::info!(
            "Login berhasil untuk pengguna '{}', memulai KarsaDE...",
            authenticated_user.as_ref().map(|u| u.username.as_str()).unwrap_or("karsa")
        );
        if let Some(user) = authenticated_user {
            launch_compositor_session(&user);
            log::info!("Sesi KarsaDE berakhir, kembali ke layar login.");
            std::thread::sleep(Duration::from_millis(300));
        }
    }
}
