mod popups;
mod shell;
mod state;

use crate::popups::{execute_start_action, refresh_tray_async, step_calendar, ActivePopup};
use crate::shell::{PanelHit, PinnedAppKind, PopupHit, ShellUi};
use crate::state::{
    init_workspaces, AsyncShellUpdate, GrabState, KarsaClientData, KarsaState, SnapZone,
};
use input::Libinput;
use karsa_core::sysctl::{self, verify_password_unix_chkpwd};
use karsa_core::{
    clear_notifications, local_date_parts, local_time_hms, push_notification, ConfigWatcher,
    KarsaConfig,
};
use karsa_drm::DrmOutputScanout;
use karsa_ui::{apply_bgra_display_filter_ext, Canvas};
use smithay::{
    backend::{
        input::{
            AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event as BackendInputEvent,
            InputBackend, InputEvent, KeyState, KeyboardKeyEvent, PointerAxisEvent,
            PointerButtonEvent, PointerMotionEvent,
        },
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{
            damage::OutputDamageTracker,
            element::{
                memory::MemoryRenderBufferRenderElement,
                surface::WaylandSurfaceRenderElement,
                AsRenderElements,
            },
            pixman::PixmanRenderer,
            Bind, Color32F,
        },
        session::{libseat::LibSeatSession, Session},
        udev::{UdevBackend, UdevEvent},
    },
    desktop::{PopupManager, Space, Window},
    input::{
        keyboard::{FilterResult, Keysym, XkbConfig},
        pointer::{AxisFrame, ButtonEvent, MotionEvent},
        SeatState,
    },
    output::{Mode as OutputMode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::{
            generic::Generic,
            timer::{TimeoutAction, Timer},
            EventLoop, Interest, Mode as TriggerMode, PostAction,
        },
        pixman::{FormatCode, Image as PixmanImage},
        rustix::fs::OFlags,
        wayland_server::Display,
    },
    render_elements,
    utils::{Logical, Point, Serial},
    wayland::{
        compositor::CompositorState,
        output::OutputManagerState,
        selection::data_device::DataDeviceState,
        shell::xdg::{decoration::XdgDecorationState, XdgShellState},
        shm::ShmState,
        socket::ListeningSocketSource,
    },
};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;

render_elements! {
    pub KarsaRenderElement<=PixmanRenderer>;
    Surface = WaylandSurfaceRenderElement<PixmanRenderer>,
    Memory = MemoryRenderBufferRenderElement<PixmanRenderer>,
}

fn find_drm_device_path() -> String {
    for i in 0..4 {
        let p = format!("/dev/dri/card{i}");
        if Path::new(&p).exists() {
            return p;
        }
    }
    "/dev/dri/card0".to_string()
}

fn start_user_services_best_effort() {
    let user = std::env::var("USER").unwrap_or_else(|_| "karsa".into());
    for bin in ["pipewire", "wireplumber", "pipewire-pulse"] {
        let full = format!("/usr/bin/{bin}");
        if Path::new(&full).exists() {
            let running = Command::new("/usr/bin/pkill")
                .args(["-0", "-u", &user, bin])
                .status()
                .map(|st| st.success())
                .unwrap_or(false);
            if !running {
                let _ = Command::new(full).spawn();
            }
        }
    }
}

fn save_screenshot_png(state: &mut KarsaState, bgra_buf: &[u8], stride_bytes: usize) {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home/karsa".to_string());
    let dir = Path::new(&home).join("Pictures");
    let _ = fs::create_dir_all(&dir);
    let (yr, mo, dy) = local_date_parts();
    let (hr, mn, sc, _) = local_time_hms();
    let fname = format!("Screenshot-{yr:04}{mo:02}{dy:02}-{hr:02}{mn:02}{sc:02}.png");
    let path = dir.join(&fname);
    let canvas = Canvas::from_bgra_xrgb(
        state.screen_w.max(1) as u32,
        state.screen_h.max(1) as u32,
        bgra_buf,
        stride_bytes,
    );
    match canvas.save_png(&path) {
        Ok(()) => state.shell.push_toast_with_dnd(
            "system",
            "Tangkapan Layar Tersimpan",
            &format!("Disimpan ke ~/Pictures/{fname}"),
            state.config.dnd_mode,
            state.config.notifications_enabled,
        ),
        Err(e) => state.shell.push_toast_with_dnd(
            "system",
            "Gagal Menyimpan Screenshot",
            &e,
            state.config.dnd_mode,
            state.config.notifications_enabled,
        ),
    }
}

fn render_frame(
    state: &mut KarsaState,
    renderer: &mut PixmanRenderer,
    damage_tracker: &mut OutputDamageTracker,
    drm: &mut DrmOutputScanout,
    pixel_buf: &mut Vec<u8>,
    start_time: Instant,
) {
    let w = state.screen_w;
    let h = state.screen_h;
    let stride_bytes = (w as usize) * 4;
    let needed = stride_bytes * (h as usize);
    if pixel_buf.len() != needed {
        pixel_buf.resize(needed, 0);
    }

    let cfg = state.config.clone();
    let pal = cfg.palette();
    state.shell.titlebar_hits.clear();

    let mut elements: Vec<KarsaRenderElement> = Vec::new();

    // 1. Software Cursor (always topmost, sized per Mouse/A11y config)
    if let Some(cur) =
        state
            .shell
            .cursor_element(renderer, state.pointer_loc, cfg.cursor_size, &pal)
    {
        elements.push(cur.into());
    }

    if state.locked {
        if let Some(lock_el) = state.shell.lock_screen_element(
            renderer,
            w,
            h,
            &cfg,
            &state.lock_password,
            state.lock_error.as_deref(),
            &pal,
        ) {
            elements.push(lock_el.into());
        }
    } else {
        let tasks: Vec<_> = state.workspaces[state.active_ws]
            .order
            .iter()
            .filter_map(|id| {
                let meta = state.window_meta.get(id)?;
                Some((
                    id.clone(),
                    state.window_title(id),
                    state.window_app_id(id),
                    state.focused_id.as_ref() == Some(id),
                    meta.minimized,
                ))
            })
            .collect();

        let ws_counts = [
            state.workspaces[0].order.len(),
            state.workspaces[1].order.len(),
            state.workspaces[2].order.len(),
            state.workspaces[3].order.len(),
        ];

        // 2. Active Windows 11 Flyout (Start, Quick Settings, Notify+Calendar, Snap, TaskView)
        if let Some(pop_el) = state.shell.popup_element(
            renderer,
            w,
            h,
            &cfg,
            state.active_ws,
            ws_counts,
            &tasks,
        ) {
            elements.push(pop_el.into());
        }

        // 3. Live Notification Toast
        if let Some(toast_el) = state.shell.toast_element(renderer, w, h, &cfg, &pal) {
            elements.push(toast_el.into());
        }

        // 4. Centered Windows 11 Taskbar
        if let Some(panel_el) = state.shell.win11_taskbar_element(
            renderer,
            w,
            h,
            &cfg,
            state.active_ws,
            state.workspaces[state.active_ws].layout,
            &tasks,
            &pal,
        ) {
            elements.push(panel_el.into());
        }

        // 5. Windows in active workspace (front-to-back, including XDG popups/menus!)
        let space_windows: Vec<Window> = state.space.elements().rev().cloned().collect();
        let active_ids: Vec<_> = state.windows_by_id.keys().cloned().collect();
        state.shell.prune_frame_caches(&active_ids);

        for win in &space_windows {
            let Some(id) = KarsaState::window_id(win) else {
                continue;
            };
            let Some(loc) = state.space.element_location(win) else {
                continue;
            };
            let Some(meta) = state.window_meta.get(&id).cloned() else {
                continue;
            };
            if meta.minimized {
                continue;
            }
            let is_focused = state.focused_id.as_ref() == Some(&id);
            let title = state.window_title(&id);
            let app_id = state.window_app_id(&id);

            // Render client surface + any active Qt5/KDE XDG popup menus on top of window frame
            let win_elems: Vec<WaylandSurfaceRenderElement<PixmanRenderer>> =
                win.render_elements(renderer, loc.to_physical(1), (1.0, 1.0).into(), 1.0);
            for we in win_elems {
                elements.push(we.into());
            }

            if let Some(frame_el) = state.shell.window_frame_element(
                renderer,
                &id,
                loc,
                (meta.mapped_geo.size.w, meta.mapped_geo.size.h),
                &title,
                &app_id,
                is_focused,
                cfg.corner_radius,
                &pal,
            ) {
                elements.push(frame_el.into());
            }
        }

        // 6. Optional Desktop Telemetry Card
        if let Some(w_el) = state.shell.desktop_widget_element(renderer, w, &cfg, &pal) {
            elements.push(w_el.into());
        }

        // 7. Windows 11 Wallpaper (Bloom / Nusantara / PNG / Solid)
        if let Some(wp) = state.shell.wallpaper_element(renderer, w, h, &cfg, &pal) {
            elements.push(wp.into());
        }
    }

    let img_ptr = pixel_buf.as_mut_ptr() as *mut u32;
    let img = unsafe {
        PixmanImage::from_raw_mut(
            FormatCode::X8R8G8B8,
            w as usize,
            h as usize,
            img_ptr,
            stride_bytes,
            false,
        )
    };
    if let Ok(mut image) = img {
        if let Ok(mut frame_target) = renderer.bind(&mut image) {
            let _ = damage_tracker.render_output(
                renderer,
                &mut frame_target,
                0,
                &elements,
                Color32F::new(0.06, 0.07, 0.09, 1.0),
            );
            drop(frame_target);
        }
    }

    if cfg.brightness_pct < 100 || cfg.night_light {
        apply_bgra_display_filter_ext(
            pixel_buf,
            cfg.brightness_pct,
            cfg.night_light,
            cfg.night_light_strength,
        );
    }

    if state.pending_screenshot {
        state.pending_screenshot = false;
        save_screenshot_png(state, pixel_buf, stride_bytes);
    }

    if let Err(e) = drm.present_bgra(pixel_buf, stride_bytes) {
        log::warn!("present_bgra gagal: {e}");
    }

    let elapsed_ms = start_time.elapsed().as_millis() as u32;
    state.send_frame_callbacks(elapsed_ms);
    state.needs_redraw = false;
}

fn spawn_wifi_connect(
    tx: mpsc::Sender<AsyncShellUpdate>,
    ssid: String,
    password: String,
    brightness: u8,
) {
    std::thread::spawn(move || {
        let res = sysctl::connect_wifi(&ssid, &password);
        let (title, body) = match res {
            Ok(m) => ("Wi-Fi Terhubung".to_string(), m),
            Err(e) => ("Koneksi Wi-Fi Gagal".to_string(), e),
        };
        let _ = tx.send(AsyncShellUpdate::ActionToast {
            category: "network".into(),
            title,
            body,
        });
        let (nets, msg) = sysctl::scan_wifi_networks(false);
        let _ = tx.send(AsyncShellUpdate::WifiScan(nets, msg));
        refresh_tray_async(tx, brightness);
    });
}

fn handle_popup_click(state: &mut KarsaState, hit: PopupHit, px: f32) {
    match hit {
        PopupHit::StartSelectTab(tab) => {
            state.shell.start_tab = tab;
            state.shell.start_query.clear();
            state.shell.start_selected = 0;
        }
        PopupHit::StartRunIdx(idx) => {
            if let Some(item) = state.shell.start_items.get(idx).cloned() {
                execute_start_action(state, item.action);
            }
        }
        PopupHit::StartExec(act) => execute_start_action(state, act),
        PopupHit::OpenSubPopup(sub) => {
            state.shell.active_popup = sub;
            refresh_tray_async(state.async_tx.clone(), state.config.brightness_pct);
        }
        PopupHit::WifiToggle(on) => {
            if on && state.config.airplane_mode {
                state.config.airplane_mode = false;
                let _ = state.config.save();
            }
            let tx = state.async_tx.clone();
            let br = state.config.brightness_pct;
            std::thread::spawn(move || {
                let msg = sysctl::set_wifi_enabled(on).unwrap_or_else(|e| e);
                let _ = tx.send(AsyncShellUpdate::ActionToast {
                    category: "network".into(),
                    title: "Radio Wi-Fi".into(),
                    body: msg,
                });
                refresh_tray_async(tx, br);
            });
        }
        PopupHit::HotspotToggle(on) => {
            let tx = state.async_tx.clone();
            let ssid = state.config.hotspot_ssid.clone();
            let pw = state.config.hotspot_password.clone();
            let band = state.config.hotspot_band.clone();
            let br = state.config.brightness_pct;
            std::thread::spawn(move || {
                let res = if on {
                    sysctl::start_hotspot(&ssid, &pw, &band)
                } else {
                    sysctl::stop_hotspot()
                };
                let body = res.unwrap_or_else(|e| e);
                let _ = tx.send(AsyncShellUpdate::ActionToast {
                    category: "hotspot".into(),
                    title: "Mobile Hotspot".into(),
                    body,
                });
                refresh_tray_async(tx, br);
            });
        }
        PopupHit::AirplaneToggle(on) => {
            state.config.airplane_mode = on;
            let _ = state.config.save();
            let tx = state.async_tx.clone();
            let br = state.config.brightness_pct;
            std::thread::spawn(move || {
                let msg = sysctl::set_airplane_mode(on).unwrap_or_else(|e| e);
                let _ = tx.send(AsyncShellUpdate::ActionToast {
                    category: "network".into(),
                    title: "Mode Pesawat".into(),
                    body: msg,
                });
                refresh_tray_async(tx, br);
            });
        }
        PopupHit::WifiScan => {
            state.shell.wifi_status = "Memindai jaringan Wi-Fi...".to_string();
            let tx = state.async_tx.clone();
            std::thread::spawn(move || {
                let (nets, msg) = sysctl::scan_wifi_networks(true);
                let _ = tx.send(AsyncShellUpdate::WifiScan(nets, msg));
            });
        }
        PopupHit::WifiSelectSsid(idx) => {
            if let Some(net) = state.shell.wifi_list.get(idx).cloned() {
                if net.security == "Terbuka" {
                    spawn_wifi_connect(
                        state.async_tx.clone(),
                        net.ssid,
                        String::new(),
                        state.config.brightness_pct,
                    );
                } else {
                    state.shell.wifi_selected_ssid = Some(net.ssid);
                    state.shell.wifi_password_input.clear();
                }
            }
        }
        PopupHit::WifiConnectSelected => {
            if let Some(ssid) = state.shell.wifi_selected_ssid.take() {
                let pw = std::mem::take(&mut state.shell.wifi_password_input);
                spawn_wifi_connect(
                    state.async_tx.clone(),
                    ssid,
                    pw,
                    state.config.brightness_pct,
                );
            }
        }
        PopupHit::BtTogglePower(on) => {
            let tx = state.async_tx.clone();
            let br = state.config.brightness_pct;
            std::thread::spawn(move || {
                let body = sysctl::set_bluetooth_power(on).unwrap_or_else(|e| e);
                let _ = tx.send(AsyncShellUpdate::ActionToast {
                    category: "bluetooth".into(),
                    title: "Bluetooth".into(),
                    body,
                });
                refresh_tray_async(tx, br);
            });
        }
        PopupHit::BtScan => {
            let tx = state.async_tx.clone();
            let br = state.config.brightness_pct;
            std::thread::spawn(move || {
                let body = sysctl::scan_bluetooth_brief().unwrap_or_else(|e| e);
                let _ = tx.send(AsyncShellUpdate::ActionToast {
                    category: "bluetooth".into(),
                    title: "Pindai Bluetooth".into(),
                    body,
                });
                refresh_tray_async(tx, br);
            });
        }
        PopupHit::BtToggleDevice(idx) => {
            if let Some(dev) = state.shell.bt_state.devices.get(idx).cloned() {
                let tx = state.async_tx.clone();
                let br = state.config.brightness_pct;
                std::thread::spawn(move || {
                    let cmd = if dev.connected {
                        "disconnect"
                    } else {
                        "connect"
                    };
                    if !dev.paired && !dev.connected {
                        let _ = sysctl::bt_action("pair", &dev.mac);
                    }
                    let body = sysctl::bt_action(cmd, &dev.mac).unwrap_or_else(|e| e);
                    let _ = tx.send(AsyncShellUpdate::ActionToast {
                        category: "bluetooth".into(),
                        title: dev.name,
                        body,
                    });
                    refresh_tray_async(tx, br);
                });
            }
        }
        PopupHit::AudioSlider(bar) => {
            let ratio = ((px - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
            let pct = (ratio * 100.0).round() as u8;
            state.shell.audio_state = sysctl::set_audio_volume(pct);
        }
        PopupHit::AudioMuteToggle => {
            state.shell.audio_state = sysctl::toggle_audio_mute();
        }
        PopupHit::BrightnessSlider(bar) => {
            let ratio = ((px - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
            let pct = (25.0 + ratio * 75.0).round().clamp(25.0, 100.0) as u8;
            state.config.brightness_pct = pct;
            state.shell.power_state.brightness_pct = pct;
            sysctl::set_hw_brightness(pct);
            let _ = state.config.save();
        }
        PopupHit::NightLightToggle => {
            state.config.night_light = !state.config.night_light;
            let _ = state.config.save();
        }
        PopupHit::DndToggle => {
            state.config.dnd_mode = !state.config.dnd_mode;
            let _ = state.config.save();
        }
        PopupHit::PowerProfile(prof) => {
            state.config.power_profile = prof.to_string();
            let _ = sysctl::apply_power_profile(prof);
            let _ = state.config.save();
            push_notification(
                "power",
                "Profil Daya",
                &format!("Profil daya diubah ke '{prof}'."),
            );
        }
        PopupHit::ClearNotifications => {
            state.shell.notifications.clear();
            state.shell.unread_notify_count = 0;
            clear_notifications();
        }
        PopupHit::CalMonthDelta(delta) => {
            let (ny, nm) = step_calendar(state.shell.cal_year, state.shell.cal_month, delta);
            state.shell.cal_year = ny;
            state.shell.cal_month = nm;
        }
        PopupHit::OpenSettingsTab(tab) => {
            state.shell.active_popup = ActivePopup::None;
            state.spawn_settings(Some(tab));
        }
        PopupHit::SnapActiveWindow(zone) => {
            state.shell.active_popup = ActivePopup::None;
            if let Some(fid) = state.focused_id.clone() {
                state.apply_snap_zone(&fid, zone);
            }
        }
        PopupHit::SwitchWorkspace(ws) => {
            state.shell.active_popup = ActivePopup::None;
            state.switch_workspace(ws);
        }
        PopupHit::FocusTaskWindow(wid) => {
            state.shell.active_popup = ActivePopup::None;
            state.focus_window(Some(wid));
        }
        PopupHit::CloseTaskWindow(wid) => {
            state.close_window_by_id(&wid);
        }
    }
    state.needs_redraw = true;
}

fn handle_pointer_move_common(state: &mut KarsaState, time_msec: u32) {
    state.last_user_activity = Instant::now();
    state.needs_redraw = true;
    if state.locked {
        return;
    }

    match state.grab.clone() {
        GrabState::Move {
            win_id,
            start_pointer,
            start_loc,
        } => {
            let dx = (state.pointer_loc.x - start_pointer.x).round() as i32;
            let dy = (state.pointer_loc.y - start_pointer.y).round() as i32;
            let new_loc: Point<i32, Logical> = (start_loc.x + dx, start_loc.y + dy).into();
            if let Some(meta) = state.window_meta.get_mut(&win_id) {
                meta.float_geo.loc = new_loc;
                meta.mapped_geo.loc = new_loc;
            }
            if let Some(w) = state.windows_by_id.get(&win_id).cloned() {
                state.space.map_element(w, new_loc, false);
            }
            return;
        }
        GrabState::Resize {
            win_id,
            start_pointer,
            start_geo,
        } => {
            let dx = (state.pointer_loc.x - start_pointer.x).round() as i32;
            let dy = (state.pointer_loc.y - start_pointer.y).round() as i32;
            let mut new_geo = start_geo;
            new_geo.size.w = (start_geo.size.w + dx).max(260);
            new_geo.size.h = (start_geo.size.h + dy).max(180);
            if let Some(meta) = state.window_meta.get_mut(&win_id) {
                meta.float_geo = new_geo;
            }
            state.apply_window_rect(&win_id, new_geo, false);
            return;
        }
        GrabState::None => {}
    }

    if state.config.focus_follows_mouse {
        if let Some((win, _)) = state.space.element_under(state.pointer_loc) {
            let wid = KarsaState::window_id(&win);
            if wid.is_some() && wid != state.focused_id {
                state.focus_window(wid);
            }
        }
    }

    let under = state.surface_under(state.pointer_loc);
    if let Some(ptr) = state.seat.get_pointer() {
        ptr.motion(
            state,
            under,
            &MotionEvent {
                location: state.pointer_loc,
                serial: Serial::from(0),
                time: time_msec,
            },
        );
        ptr.frame(state);
    }
}

fn handle_input_event<B: InputBackend>(state: &mut KarsaState, event: InputEvent<B>)
where
    B::Device: 'static,
{
    match event {
        InputEvent::DeviceAdded { device } => {
            let any_ref: &dyn std::any::Any = &device;
            if let Some(lib_dev) = any_ref.downcast_ref::<input::Device>() {
                state.input_devices.push(lib_dev.clone());
                state.apply_input_config_to_devices();
            }
        }
        InputEvent::DeviceRemoved { device } => {
            let any_ref: &dyn std::any::Any = &device;
            if let Some(lib_dev) = any_ref.downcast_ref::<input::Device>() {
                state.input_devices.retain(|d| d != lib_dev);
            }
        }
        InputEvent::Keyboard { event, .. } => {
            state.last_user_activity = Instant::now();
            let Some(kbd) = state.seat.get_keyboard() else {
                return;
            };
            let serial = Serial::from(0);
            let time = BackendInputEvent::time_msec(&event);
            let keycode = event.key_code();
            let key_state = event.state();

            if state.locked {
                let _ = kbd.input::<(), _>(
                    state,
                    keycode,
                    key_state,
                    serial,
                    time,
                    |st, _mods, handle| {
                        if key_state == KeyState::Pressed {
                            let sym = handle.modified_sym();
                            if sym == Keysym::Return || sym == Keysym::KP_Enter {
                                if !st.config.lock_require_password {
                                    st.locked = false;
                                    st.lock_password.clear();
                                    st.lock_error = None;
                                } else {
                                    let uname =
                                        std::env::var("USER").unwrap_or_else(|_| "karsa".into());
                                    if verify_password_unix_chkpwd(&uname, &st.lock_password) {
                                        st.locked = false;
                                        st.lock_password.clear();
                                        st.lock_error = None;
                                    } else {
                                        st.lock_error = Some(
                                            "Kata sandi salah. Silakan coba lagi.".to_string(),
                                        );
                                        st.lock_password.clear();
                                    }
                                }
                            } else if sym == Keysym::BackSpace {
                                st.lock_password.pop();
                                st.lock_error = None;
                            } else if sym == Keysym::Escape {
                                st.lock_password.clear();
                                st.lock_error = None;
                            } else if let Some(ch) = sym.key_char() {
                                if !ch.is_control() && st.lock_password.len() < 64 {
                                    st.lock_password.push(ch);
                                    st.lock_error = None;
                                }
                            }
                            st.needs_redraw = true;
                        }
                        FilterResult::Intercept(())
                    },
                );
                return;
            }

            let mut handled_shortcut = false;
            let mut open_start_on_tap = false;

            kbd.input::<(), _>(
                state,
                keycode,
                key_state,
                serial,
                time,
                |st, mods, handle| {
                    let sym = handle.modified_sym();
                    let raw_syms = handle.raw_syms();
                    let is_super_key = raw_syms
                        .iter()
                        .any(|s| *s == Keysym::Super_L || *s == Keysym::Super_R);

                    if is_super_key {
                        if key_state == KeyState::Pressed {
                            st.super_pressed = true;
                            st.super_used_chord = false;
                        } else {
                            if st.super_pressed && !st.super_used_chord {
                                open_start_on_tap = true;
                            }
                            st.super_pressed = false;
                        }
                        return FilterResult::Forward;
                    }

                    if key_state == KeyState::Pressed && (mods.logo || st.super_pressed) {
                        st.super_used_chord = true;
                    }

                    // Active Start Menu keyboard search & navigation
                    if matches!(st.shell.active_popup, ActivePopup::StartMenu)
                        && key_state == KeyState::Pressed
                        && !mods.logo
                    {
                        handled_shortcut = true;
                        if sym == Keysym::Escape {
                            st.shell.active_popup = ActivePopup::None;
                        } else if sym == Keysym::Return || sym == Keysym::KP_Enter {
                            if let Some(entry) =
                                st.shell.start_items.get(st.shell.start_selected).cloned()
                            {
                                execute_start_action(st, entry.action);
                            }
                        } else if sym == Keysym::Down {
                            if !st.shell.start_items.is_empty() {
                                st.shell.start_selected =
                                    (st.shell.start_selected + 1) % st.shell.start_items.len();
                            }
                        } else if sym == Keysym::Up {
                            if !st.shell.start_items.is_empty() {
                                let n = st.shell.start_items.len();
                                st.shell.start_selected = (st.shell.start_selected + n - 1) % n;
                            }
                        } else if sym == Keysym::BackSpace {
                            st.shell.start_query.pop();
                            st.shell.start_selected = 0;
                        } else if let Some(ch) = sym.key_char() {
                            if !ch.is_control() {
                                st.shell.start_query.push(ch);
                                st.shell.start_selected = 0;
                            }
                        }
                        st.needs_redraw = true;
                        return FilterResult::Intercept(());
                    }

                    // Wi-Fi password input inside NetworkApplet
                    if matches!(st.shell.active_popup, ActivePopup::NetworkApplet)
                        && st.shell.wifi_selected_ssid.is_some()
                        && key_state == KeyState::Pressed
                    {
                        handled_shortcut = true;
                        if sym == Keysym::Escape {
                            st.shell.wifi_selected_ssid = None;
                            st.shell.wifi_password_input.clear();
                        } else if sym == Keysym::BackSpace {
                            st.shell.wifi_password_input.pop();
                        } else if sym == Keysym::Return || sym == Keysym::KP_Enter {
                            if let Some(ssid) = st.shell.wifi_selected_ssid.take() {
                                let pw = std::mem::take(&mut st.shell.wifi_password_input);
                                spawn_wifi_connect(
                                    st.async_tx.clone(),
                                    ssid,
                                    pw,
                                    st.config.brightness_pct,
                                );
                            }
                        } else if let Some(ch) = sym.key_char() {
                            if !ch.is_control() {
                                st.shell.wifi_password_input.push(ch);
                            }
                        }
                        st.needs_redraw = true;
                        return FilterResult::Intercept(());
                    }

                    if key_state == KeyState::Pressed
                        && sym == Keysym::Escape
                        && !matches!(st.shell.active_popup, ActivePopup::None)
                    {
                        st.shell.active_popup = ActivePopup::None;
                        st.needs_redraw = true;
                        handled_shortcut = true;
                        return FilterResult::Intercept(());
                    }

                    if key_state == KeyState::Pressed {
                        // Caps Lock / Num Lock OSD notification
                        if st.config.osd_caps_num_lock
                            && (sym == Keysym::Caps_Lock || sym == Keysym::Num_Lock)
                        {
                            let key_lbl = if sym == Keysym::Caps_Lock {
                                "Caps Lock"
                            } else {
                                "Num Lock"
                            };
                            st.shell.push_toast_with_dnd(
                                "keyboard",
                                "Indikator Tombol",
                                &format!("{key_lbl} ditekan"),
                                st.config.dnd_mode,
                                st.config.notifications_enabled,
                            );
                            st.needs_redraw = true;
                        }

                        // Screenshot key (Print)
                        if sym == Keysym::Print {
                            handled_shortcut = true;
                            st.pending_screenshot = true;
                            st.needs_redraw = true;
                            return FilterResult::Intercept(());
                        }

                        // Task Manager: Ctrl + Shift + Esc
                        if mods.ctrl && mods.shift && sym == Keysym::Escape {
                            handled_shortcut = true;
                            st.spawn_monitor();
                            return FilterResult::Intercept(());
                        }

                        // Alt + F4 closes active window; Alt + Tab cycles windows; Alt + Space opens Start Search
                        if mods.alt && sym == Keysym::F4 {
                            handled_shortcut = true;
                            st.close_focused();
                            return FilterResult::Intercept(());
                        }
                        if mods.alt && sym == Keysym::Tab {
                            handled_shortcut = true;
                            st.cycle_focus(!mods.shift);
                            return FilterResult::Intercept(());
                        }
                        if mods.alt && sym == Keysym::space {
                            handled_shortcut = true;
                            st.shell.toggle_popup(ActivePopup::StartMenu);
                            st.needs_redraw = true;
                            return FilterResult::Intercept(());
                        }

                        if mods.logo || st.super_pressed {
                            handled_shortcut = true;
                            match sym {
                                Keysym::Return | Keysym::KP_Enter => {
                                    if mods.shift {
                                        st.swap_focused_with_master();
                                    } else {
                                        st.spawn_terminal();
                                    }
                                }
                                Keysym::e | Keysym::E => st.spawn_file_manager(),
                                Keysym::k | Keysym::K => st.spawn_text_editor(),
                                Keysym::i | Keysym::I => st.spawn_settings(None),
                                Keysym::a | Keysym::A => {
                                    st.shell.toggle_popup(ActivePopup::QuickSettings);
                                    refresh_tray_async(
                                        st.async_tx.clone(),
                                        st.config.brightness_pct,
                                    );
                                    st.needs_redraw = true;
                                }
                                Keysym::n | Keysym::N => {
                                    st.shell.toggle_popup(ActivePopup::NotifyCalendar);
                                    st.needs_redraw = true;
                                }
                                Keysym::z | Keysym::Z => {
                                    st.shell.toggle_popup(ActivePopup::SnapFlyout);
                                    st.needs_redraw = true;
                                }
                                Keysym::Tab => {
                                    st.shell.toggle_popup(ActivePopup::TaskView);
                                    st.needs_redraw = true;
                                }
                                Keysym::Left => {
                                    if let Some(fid) = st.focused_id.clone() {
                                        st.apply_snap_zone(&fid, SnapZone::LeftHalf);
                                    }
                                }
                                Keysym::Right => {
                                    if let Some(fid) = st.focused_id.clone() {
                                        st.apply_snap_zone(&fid, SnapZone::RightHalf);
                                    }
                                }
                                Keysym::Up => {
                                    if let Some(fid) = st.focused_id.clone() {
                                        st.apply_snap_zone(&fid, SnapZone::Maximize);
                                    }
                                }
                                Keysym::Down => {
                                    if let Some(fid) = st.focused_id.clone() {
                                        let is_max = st
                                            .window_meta
                                            .get(&fid)
                                            .map(|m| m.maximized)
                                            .unwrap_or(false);
                                        if is_max {
                                            st.toggle_focused_maximize();
                                        } else {
                                            st.minimize_window(&fid);
                                        }
                                    }
                                }
                                Keysym::space => st.toggle_kb_layout(),
                                Keysym::t | Keysym::T => st.toggle_workspace_layout(),
                                Keysym::f | Keysym::F => st.toggle_focused_floating(),
                                Keysym::m | Keysym::M => st.toggle_focused_maximize(),
                                Keysym::d | Keysym::D => st.toggle_show_desktop(),
                                Keysym::q | Keysym::Q => st.close_focused(),
                                Keysym::l | Keysym::L => {
                                    st.locked = true;
                                    st.lock_password.clear();
                                    st.lock_error = None;
                                    st.needs_redraw = true;
                                }
                                Keysym::_1 | Keysym::exclam => {
                                    if mods.shift {
                                        st.move_focused_to_workspace(0);
                                    } else {
                                        st.switch_workspace(0);
                                    }
                                }
                                Keysym::_2 | Keysym::at => {
                                    if mods.shift {
                                        st.move_focused_to_workspace(1);
                                    } else {
                                        st.switch_workspace(1);
                                    }
                                }
                                Keysym::_3 | Keysym::numbersign => {
                                    if mods.shift {
                                        st.move_focused_to_workspace(2);
                                    } else {
                                        st.switch_workspace(2);
                                    }
                                }
                                Keysym::_4 | Keysym::dollar => {
                                    if mods.shift {
                                        st.move_focused_to_workspace(3);
                                    } else {
                                        st.switch_workspace(3);
                                    }
                                }
                                Keysym::bracketleft => st.adjust_master_ratio(-0.05),
                                Keysym::bracketright => st.adjust_master_ratio(0.05),
                                Keysym::Escape if mods.shift => st.should_quit = true,
                                _ => {
                                    handled_shortcut = false;
                                }
                            }
                            if handled_shortcut {
                                return FilterResult::Intercept(());
                            }
                        }
                    }

                    FilterResult::Forward
                },
            );

            if open_start_on_tap && !handled_shortcut {
                state.shell.toggle_popup(ActivePopup::StartMenu);
                state.needs_redraw = true;
            }
        }
        InputEvent::PointerMotion { event, .. } => {
            let delta = event.delta();
            state.pointer_loc.x =
                (state.pointer_loc.x + delta.x).clamp(0.0, (state.screen_w - 1) as f64);
            state.pointer_loc.y =
                (state.pointer_loc.y + delta.y).clamp(0.0, (state.screen_h - 1) as f64);
            handle_pointer_move_common(state, event.time_msec());
        }
        InputEvent::PointerMotionAbsolute { event, .. } => {
            state.pointer_loc.x = event
                .x_transformed(state.screen_w)
                .clamp(0.0, (state.screen_w - 1) as f64);
            state.pointer_loc.y = event
                .y_transformed(state.screen_h)
                .clamp(0.0, (state.screen_h - 1) as f64);
            handle_pointer_move_common(state, event.time_msec());
        }
        InputEvent::PointerButton { event, .. } => {
            state.last_user_activity = Instant::now();
            if state.locked {
                return;
            }
            let btn = event.button_code();
            let pressed = event.state() == ButtonState::Pressed;
            let time = event.time_msec();
            let px = state.pointer_loc.x as f32;
            let py = state.pointer_loc.y as f32;

            if !pressed {
                if let GrabState::Move { win_id, .. } = state.grab.clone() {
                    state.grab = GrabState::None;
                    // Windows 11 Edge-Drag Auto-Snap
                    if state.config.snap_windows {
                        let top_r = state.panel_reserved_top() as f32;
                        if px <= 10.0 {
                            state.apply_snap_zone(&win_id, SnapZone::LeftHalf);
                        } else if px >= (state.screen_w - 10) as f32 {
                            state.apply_snap_zone(&win_id, SnapZone::RightHalf);
                        } else if py <= top_r + 8.0 {
                            state.apply_snap_zone(&win_id, SnapZone::Maximize);
                        }
                    }
                    state.needs_redraw = true;
                    return;
                }
                if !matches!(state.grab, GrabState::None) {
                    state.grab = GrabState::None;
                    state.needs_redraw = true;
                    return;
                }
            } else if btn == BTN_LEFT {
                // 1. Check active Windows 11 Flyout hits
                if !matches!(state.shell.active_popup, ActivePopup::None) {
                    if state.shell.popup_rect.contains(px, py) {
                        let matched = state
                            .shell
                            .popup_hits
                            .iter()
                            .find(|(_, r)| r.contains(px, py))
                            .map(|(h, _)| h.clone());
                        if let Some(hit) = matched {
                            handle_popup_click(state, hit, px);
                        }
                        return;
                    } else if !state.shell.panel_rect.contains(px, py) {
                        state.shell.active_popup = ActivePopup::None;
                        state.needs_redraw = true;
                    }
                }

                // 2. Check Centered Windows 11 Taskbar
                if state.shell.panel_rect.contains(px, py) {
                    let matched = state
                        .shell
                        .panel_hits
                        .iter()
                        .find(|(_, r)| r.contains(px, py))
                        .map(|(h, _)| h.clone());
                    if let Some(hit) = matched {
                        match hit {
                            PanelHit::ToggleStartMenu | PanelHit::OpenSearch => {
                                state.shell.toggle_popup(ActivePopup::StartMenu);
                            }
                            PanelHit::ToggleTaskView => {
                                state.shell.toggle_popup(ActivePopup::TaskView);
                            }
                            PanelHit::PinnedOrRunning(kind, running_id) => {
                                state.shell.active_popup = ActivePopup::None;
                                if let Some(wid) = running_id {
                                    state.restore_or_toggle_taskbar_window(&wid);
                                } else {
                                    match kind {
                                        PinnedAppKind::Konsole => state.spawn_terminal(),
                                        PinnedAppKind::Dolphin => state.spawn_file_manager(),
                                        PinnedAppKind::Kate => state.spawn_text_editor(),
                                        PinnedAppKind::Settings => state.spawn_settings(None),
                                        PinnedAppKind::Monitor => state.spawn_monitor(),
                                    }
                                }
                            }
                            PanelHit::TaskWindow(wid) => {
                                state.shell.active_popup = ActivePopup::None;
                                state.restore_or_toggle_taskbar_window(&wid);
                            }
                            PanelHit::ToggleKbLayout => state.toggle_kb_layout(),
                            PanelHit::ToggleSnapFlyout => {
                                state.shell.toggle_popup(ActivePopup::SnapFlyout);
                            }
                            PanelHit::ToggleQuickSettings => {
                                state.shell.toggle_popup(ActivePopup::QuickSettings);
                                refresh_tray_async(
                                    state.async_tx.clone(),
                                    state.config.brightness_pct,
                                );
                            }
                            PanelHit::ToggleNotifyCalendar => {
                                state.shell.toggle_popup(ActivePopup::NotifyCalendar);
                            }
                            PanelHit::ShowDesktop => state.toggle_show_desktop(),
                        }
                        state.needs_redraw = true;
                    }
                    return;
                }

                // 3. Check Windows 11 Window Titlebars & Resize Grips
                let hits = state.shell.titlebar_hits.clone();
                for hit in hits {
                    if hit.close_btn.contains(px, py) {
                        state.close_window_by_id(&hit.win_id);
                        return;
                    }
                    if hit.max_btn.contains(px, py) {
                        state.focus_window(Some(hit.win_id.clone()));
                        state.toggle_focused_maximize();
                        return;
                    }
                    if hit.min_btn.contains(px, py) {
                        state.minimize_window(&hit.win_id);
                        return;
                    }
                    if hit.snap_btn.contains(px, py) {
                        state.focus_window(Some(hit.win_id.clone()));
                        state.shell.toggle_popup(ActivePopup::SnapFlyout);
                        state.needs_redraw = true;
                        return;
                    }
                    if hit.bar_rect.contains(px, py) {
                        state.focus_window(Some(hit.win_id.clone()));
                        if let Some(meta) = state.window_meta.get_mut(&hit.win_id) {
                            meta.floating = true;
                            meta.maximized = false;
                            state.grab = GrabState::Move {
                                win_id: hit.win_id,
                                start_pointer: state.pointer_loc,
                                start_loc: meta.mapped_geo.loc,
                            };
                        }
                        state.needs_redraw = true;
                        return;
                    }
                    if hit.resize_grip.contains(px, py) {
                        state.focus_window(Some(hit.win_id.clone()));
                        if let Some(meta) = state.window_meta.get_mut(&hit.win_id) {
                            meta.floating = true;
                            meta.maximized = false;
                            state.grab = GrabState::Resize {
                                win_id: hit.win_id,
                                start_pointer: state.pointer_loc,
                                start_geo: meta.mapped_geo,
                            };
                        }
                        state.needs_redraw = true;
                        return;
                    }
                }
            } else if btn == BTN_RIGHT && pressed {
                // Right-click on Maximize button opens Windows 11 Snap Layout Flyout!
                let hits = state.shell.titlebar_hits.clone();
                for hit in hits {
                    if hit.max_btn.contains(px, py) || hit.snap_btn.contains(px, py) {
                        state.focus_window(Some(hit.win_id.clone()));
                        state.shell.active_popup = ActivePopup::SnapFlyout;
                        state.needs_redraw = true;
                        return;
                    }
                }

                let under_win = state.space.element_under(state.pointer_loc).is_some();
                if !under_win && !state.shell.panel_rect.contains(px, py) {
                    state.shell.active_popup = ActivePopup::DesktopContextMenu {
                        x: px as i32,
                        y: py as i32,
                    };
                    state.needs_redraw = true;
                    return;
                }
            }

            // 4. Focus window under pointer & forward click to Wayland client
            if pressed {
                if let Some((win, _)) = state.space.element_under(state.pointer_loc) {
                    let wid = KarsaState::window_id(&win);
                    if wid.is_some() && wid != state.focused_id {
                        state.focus_window(wid);
                        state.needs_redraw = true;
                    }
                }
            }

            if let Some(ptr) = state.seat.get_pointer() {
                ptr.button(
                    state,
                    &ButtonEvent {
                        button: btn,
                        state: event.state(),
                        serial: Serial::from(0),
                        time,
                    },
                );
                ptr.frame(state);
            }
        }
        InputEvent::PointerAxis { event, .. } => {
            state.last_user_activity = Instant::now();
            if state.locked {
                return;
            }
            let sign = if state.config.natural_scroll {
                -1.0
            } else {
                1.0
            };
            let v_amt = event.amount(Axis::Vertical).unwrap_or(0.0) * sign;
            let h_amt = event.amount(Axis::Horizontal).unwrap_or(0.0) * sign;
            let v120 = event.amount_v120(Axis::Vertical).map(|v| v * sign);
            let h120 = event.amount_v120(Axis::Horizontal).map(|v| v * sign);

            let source = match event.source() {
                AxisSource::Wheel => Some(AxisSource::Wheel),
                AxisSource::Finger => Some(AxisSource::Finger),
                AxisSource::Continuous => Some(AxisSource::Continuous),
                AxisSource::WheelTilt => Some(AxisSource::WheelTilt),
            };

            let mut frame = AxisFrame::new(event.time_msec());
            if let Some(src) = source {
                frame = frame.source(src);
            }
            if v_amt != 0.0 {
                frame = frame.value(Axis::Vertical, v_amt);
            }
            if h_amt != 0.0 {
                frame = frame.value(Axis::Horizontal, h_amt);
            }
            if let Some(d) = v120 {
                frame = frame.v120(Axis::Vertical, d as i32);
            }
            if let Some(d) = h120 {
                frame = frame.v120(Axis::Horizontal, d as i32);
            }

            if let Some(ptr) = state.seat.get_pointer() {
                ptr.axis(state, frame);
                ptr.frame(state);
            }
        }
        _ => {}
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    log::info!("Memulai karsa-compositor (KarsaDE Windows 11 Modern Edition)...");

    start_user_services_best_effort();

    let mut event_loop: EventLoop<'static, KarsaState> = EventLoop::try_new()?;
    let loop_handle = event_loop.handle();

    let (mut session, session_notifier) = LibSeatSession::new()?;
    let seat_name = session.seat();
    let drm_path = find_drm_device_path();
    let drm_fd = session.open(Path::new(&drm_path), OFlags::RDWR | OFlags::CLOEXEC)?;
    let mut drm = DrmOutputScanout::from_owned_fd(drm_fd)?;

    let config = KarsaConfig::load();
    let _ = karsa_core::kde_sync::sync_kde_and_shell_configs(&config);
    let _ = drm.set_preferred_resolution(&config.preferred_resolution);
    let (init_w, init_h) = drm.size();

    let display: Display<KarsaState> = Display::new()?;
    let dh = display.handle();

    let compositor_state = CompositorState::new::<KarsaState>(&dh);
    let xdg_shell_state = XdgShellState::new::<KarsaState>(&dh);
    let xdg_decoration_state = XdgDecorationState::new::<KarsaState>(&dh);
    let shm_state = ShmState::new::<KarsaState>(&dh, vec![]);
    let mut seat_state = SeatState::new();
    let data_device_state = DataDeviceState::new::<KarsaState>(&dh);
    let output_manager_state = OutputManagerState::new_with_xdg_output::<KarsaState>(&dh);

    let mut seat = seat_state.new_wl_seat(&dh, &seat_name);
    let xkb = XkbConfig {
        layout: &config.kb_layout,
        ..Default::default()
    };
    seat.add_keyboard(
        xkb,
        config.kb_repeat_delay_ms as i32,
        config.kb_repeat_rate as i32,
    )?;
    seat.add_pointer();

    let output = Output::new(
        "Karsa-DRM-1".to_string(),
        PhysicalProperties {
            size: (340, 210).into(),
            subpixel: Subpixel::Unknown,
            make: "KarsaOS".into(),
            model: "VMware/KMS Display".into(),
        },
    );
    let _output_global = output.create_global::<KarsaState>(&dh);
    let out_mode = OutputMode {
        size: (init_w as i32, init_h as i32).into(),
        refresh: 60_000,
    };
    output.change_current_state(Some(out_mode), None, None, Some((0, 0).into()));
    output.set_preferred(out_mode);

    let mut space = Space::default();
    space.map_output(&output, (0, 0));

    let (async_tx, async_rx) = mpsc::channel();
    let init_brightness = config.brightness_pct;

    let mut state = KarsaState {
        display_handle: dh,
        loop_handle: loop_handle.clone(),
        compositor_state,
        xdg_shell_state,
        xdg_decoration_state,
        shm_state,
        seat_state,
        data_device_state,
        output_manager_state,
        seat,
        space,
        output: output.clone(),
        popups: PopupManager::default(),
        screen_w: init_w as i32,
        screen_h: init_h as i32,
        workspaces: init_workspaces(config.default_layout, config.master_ratio),
        active_ws: 0,
        windows_by_id: HashMap::new(),
        window_meta: HashMap::new(),
        focused_id: None,
        pointer_loc: ((init_w as f64) * 0.5, (init_h as f64) * 0.5).into(),
        grab: GrabState::None,
        super_pressed: false,
        super_used_chord: false,
        locked: false,
        lock_password: String::new(),
        lock_error: None,
        input_devices: Vec::new(),
        last_user_activity: Instant::now(),
        pending_screenshot: false,
        config,
        config_watcher: ConfigWatcher::new(),
        async_tx: async_tx.clone(),
        async_rx,
        needs_redraw: true,
        should_quit: false,
        shell: ShellUi::new(init_brightness),
    };

    let listening_socket = ListeningSocketSource::new_auto()?;
    let socket_name = listening_socket.socket_name().to_os_string();
    std::env::set_var("WAYLAND_DISPLAY", &socket_name);
    log::info!("Wayland socket aktif di {:?}", socket_name);

    loop_handle.insert_source(listening_socket, move |client_stream, _, st| {
        let _ = st
            .display_handle
            .insert_client(client_stream, Arc::new(KarsaClientData::default()));
    })?;

    let display_source = Generic::new(display, Interest::READ, TriggerMode::Level);
    loop_handle.insert_source(display_source, |_, disp, st| {
        unsafe {
            let _ = disp.get_mut().dispatch_clients(st);
        }
        Ok(PostAction::Continue)
    })?;

    loop_handle.insert_source(session_notifier, |_, _, _| {})?;

    let mut libinput_ctx = Libinput::new_with_udev(LibinputSessionInterface::from(session.clone()));
    libinput_ctx
        .udev_assign_seat(&seat_name)
        .map_err(|_| "udev_assign_seat gagal")?;
    let libinput_backend = LibinputInputBackend::new(libinput_ctx);
    loop_handle.insert_source(libinput_backend, |event, _, st| {
        handle_input_event(st, event);
    })?;

    let udev_backend = UdevBackend::new(&seat_name)?;
    let mut renderer = PixmanRenderer::new()?;
    let mut damage_tracker = OutputDamageTracker::from_output(&output);
    let mut pixel_buf: Vec<u8> = Vec::new();
    let start_time = Instant::now();

    loop_handle.insert_source(udev_backend, move |ev, _, st| {
        if matches!(ev, UdevEvent::Changed { .. } | UdevEvent::Added { .. }) {
            st.needs_redraw = true;
        }
    })?;

    loop_handle.insert_source(
        Timer::from_duration(Duration::from_millis(50)),
        |_, _, st| {
            st.popups.cleanup();
            let mut changed = false;
            while let Ok(msg) = st.async_rx.try_recv() {
                changed = true;
                match msg {
                    AsyncShellUpdate::NetworkOverview(ov) => st.shell.net_ov = ov,
                    AsyncShellUpdate::WifiScan(nets, msg) => {
                        st.shell.wifi_list = nets;
                        st.shell.wifi_status = msg;
                    }
                    AsyncShellUpdate::Bluetooth(bt) => st.shell.bt_state = bt,
                    AsyncShellUpdate::Audio(aud) => st.shell.audio_state = aud,
                    AsyncShellUpdate::Power(pwr) => st.shell.power_state = pwr,
                    AsyncShellUpdate::ActionToast {
                        category,
                        title,
                        body,
                    } => st.shell.push_toast_with_dnd(
                        &category,
                        &title,
                        &body,
                        st.config.dnd_mode,
                        st.config.notifications_enabled,
                    ),
                }
            }
            if let Some(new_cfg) = st.config_watcher.poll() {
                let layout_changed = new_cfg.kb_layout != st.config.kb_layout
                    || new_cfg.kb_repeat_delay_ms != st.config.kb_repeat_delay_ms
                    || new_cfg.kb_repeat_rate != st.config.kb_repeat_rate;
                let default_layout_changed = new_cfg.default_layout != st.config.default_layout;
                st.config = new_cfg;
                if default_layout_changed {
                    st.workspaces[st.active_ws].layout = st.config.default_layout;
                }
                st.workspaces[st.active_ws].master_ratio = st.config.master_ratio;
                st.apply_input_config_to_devices();
                if layout_changed {
                    st.apply_keyboard_config();
                }
                st.relayout_active_workspace();
                changed = true;
            }
            if !st.locked && st.config.lock_timeout_mins > 0 {
                let timeout = Duration::from_secs(st.config.lock_timeout_mins as u64 * 60);
                if st.last_user_activity.elapsed() >= timeout {
                    st.locked = true;
                    st.lock_password.clear();
                    st.lock_error = None;
                    changed = true;
                }
            }
            if st.shell.update_telemetry(&st.config) {
                changed = true;
            }
            if changed {
                st.needs_redraw = true;
            }
            TimeoutAction::ToDuration(Duration::from_millis(50))
        },
    )?;

    refresh_tray_async(async_tx, state.config.brightness_pct);
    state.shell.push_toast_with_dnd(
        "system",
        "KarsaDE Windows 11 Modern",
        "Tekan Win+I untuk 17 Pengaturan Sistem, Win+Enter (Konsole Fish), Win+E (Dolphin).",
        state.config.dnd_mode,
        state.config.notifications_enabled,
    );

    while !state.should_quit {
        event_loop.dispatch(Some(Duration::from_millis(16)), &mut state)?;

        let res_change = drm
            .set_preferred_resolution(&state.config.preferred_resolution)
            .or_else(|| drm.reprobe_if_changed());
        if let Some((nw, nh)) = res_change {
            state.screen_w = nw as i32;
            state.screen_h = nh as i32;
            let new_mode = OutputMode {
                size: (nw as i32, nh as i32).into(),
                refresh: 60_000,
            };
            state
                .output
                .change_current_state(Some(new_mode), None, None, None);
            state.output.set_preferred(new_mode);
            state.relayout_active_workspace();
            state.needs_redraw = true;
        }

        if state.needs_redraw {
            render_frame(
                &mut state,
                &mut renderer,
                &mut damage_tracker,
                &mut drm,
                &mut pixel_buf,
                start_time,
            );
        }

        let _ = state.display_handle.flush_clients();
    }

    drm.release_master();
    Ok(())
}
