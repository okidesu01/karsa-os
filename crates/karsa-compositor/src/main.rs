mod popups;
mod shell;
mod state;

use crate::popups::{execute_kickoff_action, refresh_tray_async, step_calendar, ActivePopup};
use crate::shell::{PanelHit, PopupHit, ShellUi};
use crate::state::{init_workspaces, AsyncShellUpdate, GrabState, KarsaClientData, KarsaState, TITLEBAR_H};
use input::Libinput;
use karsa_core::sysctl::{self, verify_password_unix_chkpwd};
use karsa_core::{clear_notifications, push_notification, ConfigWatcher, KarsaConfig};
use karsa_drm::DrmOutputScanout;
use karsa_ui::apply_bgra_display_filter;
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
    utils::{Logical, Point, Rectangle, Serial, Transform},
    wayland::{
        compositor::CompositorState,
        output::OutputManagerState,
        selection::data_device::DataDeviceState,
        shell::xdg::XdgShellState,
        shm::ShmState,
        socket::ListeningSocketSource,
    },
};
use std::collections::HashMap;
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

fn start_user_audio_stack_best_effort() {
    for bin in ["pipewire", "wireplumber", "pipewire-pulse"] {
        if Path::new(&format!("/usr/bin/{bin}")).exists() {
            let _ = Command::new("/usr/bin/pkill")
                .args(["-0", "-u", &std::env::var("USER").unwrap_or_else(|_| "karsa".into()), bin])
                .status()
                .map(|st| {
                    if !st.success() {
                        let _ = Command::new(format!("/usr/bin/{bin}")).spawn();
                    }
                });
        }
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

    // 1. Software Cursor (always topmost)
    if let Some(cur) = state.shell.cursor_element(renderer, state.pointer_loc, &pal) {
        elements.push(cur.into());
    }

    if state.locked {
        if let Some(lock_el) = state.shell.lock_screen_element(
            renderer,
            w,
            h,
            &state.lock_password,
            state.lock_error.as_deref(),
            &pal,
        ) {
            elements.push(lock_el.into());
        }
    } else {
        // 2. Active Plasma Popup (Kickoff, Wi-Fi, Bluetooth, Audio, Power, Calendar, Context)
        if let Some(pop_el) = state.shell.popup_element(renderer, w, h, &cfg) {
            elements.push(pop_el.into());
        }

        // 3. Live Notification Toast
        if let Some(toast_el) = state.shell.toast_element(renderer, w, h, &cfg, &pal) {
            elements.push(toast_el.into());
        }

        // 4. Unified KDE Plasma Panel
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

        if let Some(panel_el) = state.shell.plasma_panel_element(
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

        // 5. Windows in active workspace (front-to-back)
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
                is_focused,
                meta.floating,
                &pal,
            ) {
                elements.push(frame_el.into());
            }
        }

        // 6. Desktop Plasmoid Widget Card
        if let Some(w_el) = state.shell.desktop_widget_element(renderer, w, &cfg, &pal) {
            elements.push(w_el.into());
        }

        // 7. Styled Wallpaper
        if let Some(wp) =
            state
                .shell
                .wallpaper_element(renderer, w, h, &cfg.wallpaper_style, &pal)
        {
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
                Color32F::new(0.04, 0.06, 0.09, 1.0),
            );
            drop(frame_target);
        }
    }

    // Apply software brightness / Night Light filter when active
    if cfg.brightness_pct < 100 || cfg.night_light {
        apply_bgra_display_filter(pixel_buf, cfg.brightness_pct, cfg.night_light);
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
    cfg_brightness: u8,
) {
    std::thread::spawn(move || {
        match sysctl::connect_wifi(&ssid, &password) {
            Ok(msg) => {
                push_notification("wifi", "Wi-Fi Terhubung", &msg);
                let _ = tx.send(AsyncShellUpdate::ActionToast {
                    category: "wifi".into(),
                    title: "Wi-Fi Terhubung".into(),
                    body: msg,
                });
            }
            Err(err) => {
                push_notification("wifi", "Wi-Fi Gagal", &err);
                let _ = tx.send(AsyncShellUpdate::ActionToast {
                    category: "wifi".into(),
                    title: "Wi-Fi Gagal".into(),
                    body: err,
                });
            }
        }
        let _ = tx.send(AsyncShellUpdate::NetworkOverview(sysctl::get_network_overview()));
        let (nets, msg) = sysctl::scan_wifi_networks(false);
        let _ = tx.send(AsyncShellUpdate::WifiScan(nets, msg));
        let _ = tx.send(AsyncShellUpdate::Power(sysctl::get_power_state(cfg_brightness)));
    });
}

fn handle_popup_click(state: &mut KarsaState, hit: PopupHit, px: f32) {
    let tx = state.async_tx.clone();
    match hit {
        PopupHit::KickoffSelectTab(tab) => {
            state.shell.kickoff_tab = tab;
            state.shell.kickoff_selected = 0;
        }
        PopupHit::KickoffRunIdx(idx) => {
            if let Some(item) = state.shell.kickoff_items.get(idx).cloned() {
                execute_kickoff_action(state, item.action);
            }
        }
        PopupHit::KickoffExec(act) => {
            execute_kickoff_action(state, act);
        }
        PopupHit::WifiToggle(on) => {
            std::thread::spawn(move || {
                match sysctl::set_wifi_enabled(on) {
                    Ok(m) => {
                        push_notification("wifi", "Status Wi-Fi", &m);
                        let _ = tx.send(AsyncShellUpdate::ActionToast {
                            category: "wifi".into(),
                            title: "Status Wi-Fi".into(),
                            body: m,
                        });
                    }
                    Err(e) => {
                        let _ = tx.send(AsyncShellUpdate::ActionToast {
                            category: "wifi".into(),
                            title: "Wi-Fi Error".into(),
                            body: e,
                        });
                    }
                }
                let _ = tx.send(AsyncShellUpdate::NetworkOverview(sysctl::get_network_overview()));
            });
        }
        PopupHit::HotspotToggle(on) => {
            let ssid = state.config.hotspot_ssid.clone();
            let pw = state.config.hotspot_password.clone();
            let band = state.config.hotspot_band.clone();
            std::thread::spawn(move || {
                let res = if on {
                    sysctl::start_hotspot(&ssid, &pw, &band)
                } else {
                    sysctl::stop_hotspot()
                };
                match res {
                    Ok(m) => {
                        push_notification("hotspot", "Hotspot Wi-Fi", &m);
                        let _ = tx.send(AsyncShellUpdate::ActionToast {
                            category: "hotspot".into(),
                            title: "Hotspot Wi-Fi".into(),
                            body: m,
                        });
                    }
                    Err(e) => {
                        push_notification("hotspot", "Hotspot Gagal", &e);
                        let _ = tx.send(AsyncShellUpdate::ActionToast {
                            category: "hotspot".into(),
                            title: "Hotspot Gagal".into(),
                            body: e,
                        });
                    }
                }
                let _ = tx.send(AsyncShellUpdate::NetworkOverview(sysctl::get_network_overview()));
            });
        }
        PopupHit::WifiScan => {
            state.shell.wifi_status = "Memindai jaringan Wi-Fi...".to_string();
            std::thread::spawn(move || {
                let (nets, msg) = sysctl::scan_wifi_networks(true);
                let _ = tx.send(AsyncShellUpdate::WifiScan(nets, msg));
                let _ = tx.send(AsyncShellUpdate::NetworkOverview(sysctl::get_network_overview()));
            });
        }
        PopupHit::WifiSelectSsid(idx) => {
            if let Some(net) = state.shell.wifi_list.get(idx).cloned() {
                if net.in_use {
                    std::thread::spawn(move || {
                        let res = sysctl::disconnect_wifi();
                        let body = res.unwrap_or_else(|e| e);
                        let _ = tx.send(AsyncShellUpdate::ActionToast {
                            category: "wifi".into(),
                            title: "Wi-Fi".into(),
                            body,
                        });
                        let _ = tx.send(AsyncShellUpdate::NetworkOverview(sysctl::get_network_overview()));
                        let (nets, msg) = sysctl::scan_wifi_networks(false);
                        let _ = tx.send(AsyncShellUpdate::WifiScan(nets, msg));
                    });
                    state.shell.wifi_selected_ssid = None;
                } else {
                    state.shell.wifi_selected_ssid = Some(net.ssid);
                    state.shell.wifi_password_input.clear();
                }
            }
        }
        PopupHit::WifiConnectSelected => {
            if let Some(ssid) = state.shell.wifi_selected_ssid.take() {
                let pw = std::mem::take(&mut state.shell.wifi_password_input);
                spawn_wifi_connect(tx, ssid, pw, state.config.brightness_pct);
            }
        }
        PopupHit::BtTogglePower(on) => {
            std::thread::spawn(move || {
                let msg = sysctl::set_bluetooth_power(on).unwrap_or_else(|e| e);
                push_notification("bluetooth", "Bluetooth", &msg);
                let _ = tx.send(AsyncShellUpdate::ActionToast {
                    category: "bluetooth".into(),
                    title: "Bluetooth".into(),
                    body: msg,
                });
                let _ = tx.send(AsyncShellUpdate::Bluetooth(sysctl::get_bluetooth_state()));
            });
        }
        PopupHit::BtToggleDiscoverable(on) => {
            std::thread::spawn(move || {
                let _ = sysctl::set_bluetooth_discoverable(on);
                let _ = tx.send(AsyncShellUpdate::Bluetooth(sysctl::get_bluetooth_state()));
            });
        }
        PopupHit::BtScan => {
            std::thread::spawn(move || {
                let _ = sysctl::scan_bluetooth_brief();
                let _ = tx.send(AsyncShellUpdate::Bluetooth(sysctl::get_bluetooth_state()));
            });
        }
        PopupHit::BtToggleDevice(idx) => {
            if let Some(dev) = state.shell.bt_state.devices.get(idx).cloned() {
                std::thread::spawn(move || {
                    let res = if dev.connected {
                        sysctl::bt_action("disconnect", &dev.mac)
                    } else {
                        if !dev.paired {
                            let _ = sysctl::bt_action("pair", &dev.mac);
                            let _ = sysctl::bt_action("trust", &dev.mac);
                        }
                        sysctl::bt_action("connect", &dev.mac)
                    };
                    let body = res.unwrap_or_else(|e| e);
                    push_notification("bluetooth", "Bluetooth", &body);
                    let _ = tx.send(AsyncShellUpdate::ActionToast {
                        category: "bluetooth".into(),
                        title: "Bluetooth".into(),
                        body,
                    });
                    let _ = tx.send(AsyncShellUpdate::Bluetooth(sysctl::get_bluetooth_state()));
                });
            }
        }
        PopupHit::AudioSlider(bar) => {
            let ratio = ((px - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
            let pct = (ratio * 100.0).round() as u8;
            state.shell.audio_state.volume_pct = pct;
            std::thread::spawn(move || {
                let st = sysctl::set_audio_volume(pct);
                let _ = tx.send(AsyncShellUpdate::Audio(st));
            });
        }
        PopupHit::AudioMuteToggle => {
            std::thread::spawn(move || {
                let st = sysctl::toggle_audio_mute();
                let _ = tx.send(AsyncShellUpdate::Audio(st));
            });
        }
        PopupHit::BrightnessSlider(bar) => {
            let ratio = ((px - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
            let pct = (25.0 + ratio * 75.0).round() as u8;
            state.config.brightness_pct = pct.clamp(25, 100);
            let _ = state.config.save();
            sysctl::set_hw_brightness(state.config.brightness_pct);
        }
        PopupHit::NightLightToggle => {
            state.config.night_light = !state.config.night_light;
            let _ = state.config.save();
            let on = state.config.night_light;
            state.shell.push_toast(
                "display",
                "Night Light",
                if on { "Cahaya hangat diaktifkan." } else { "Night Light dimatikan." },
            );
        }
        PopupHit::PowerProfile(prof) => {
            state.config.power_profile = prof.to_string();
            let _ = state.config.save();
            state
                .shell
                .push_toast("power", "Profil Daya", &format!("Profil diatur ke '{prof}'."));
        }
        PopupHit::ClearNotifications => {
            clear_notifications();
            state.shell.notifications.clear();
            state.shell.unread_notify_count = 0;
        }
        PopupHit::CalMonthDelta(delta) => {
            let (ny, nm) = step_calendar(state.shell.cal_year, state.shell.cal_month, delta);
            state.shell.cal_year = ny;
            state.shell.cal_month = nm;
        }
        PopupHit::OpenSettingsTab(tab) => {
            state.shell.active_popup = ActivePopup::None;
            state.spawn_app("/usr/local/bin/karsa-settings", &["--tab", tab]);
        }
    }
    state.needs_redraw = true;
}

fn handle_input_event<B: InputBackend>(state: &mut KarsaState, event: InputEvent<B>) {
    match event {
        InputEvent::Keyboard { event, .. } => {
            let serial = Serial::from(0);
            let time = event.time_msec();
            let key_state = event.state();
            let keycode = event.key_code();

            if let Some(kbd) = state.seat.get_keyboard() {
                let mut handled_shortcut = false;
                let mut open_kickoff_on_tap = false;

                kbd.input::<(), _>(state, keycode, key_state, serial, time, |st, mods, handle| {
                    let sym = handle.modified_sym();
                    let raw_syms = handle.raw_syms();

                    // Lock Screen captures all keyboard input
                    if st.locked {
                        if key_state == KeyState::Pressed {
                            if sym == Keysym::Return || sym == Keysym::KP_Enter {
                                let user = std::env::var("USER").unwrap_or_else(|_| "karsa".into());
                                if verify_password_unix_chkpwd(&user, &st.lock_password) {
                                    st.locked = false;
                                    st.lock_password.clear();
                                    st.lock_error = None;
                                } else {
                                    st.lock_password.clear();
                                    st.lock_error = Some("Kata sandi salah.".to_string());
                                }
                                st.needs_redraw = true;
                            } else if sym == Keysym::BackSpace {
                                st.lock_password.pop();
                                st.lock_error = None;
                                st.needs_redraw = true;
                            } else if let Some(ch) = sym.key_char() {
                                if !ch.is_control() {
                                    st.lock_password.push(ch);
                                    st.lock_error = None;
                                    st.needs_redraw = true;
                                }
                            }
                        }
                        handled_shortcut = true;
                        return FilterResult::Intercept(());
                    }

                    let is_super_key = raw_syms
                        .iter()
                        .any(|s| *s == Keysym::Super_L || *s == Keysym::Super_R);

                    if is_super_key {
                        if key_state == KeyState::Pressed {
                            st.super_pressed = true;
                            st.super_used_chord = false;
                        } else {
                            if st.super_pressed && !st.super_used_chord {
                                open_kickoff_on_tap = true;
                            }
                            st.super_pressed = false;
                        }
                        return FilterResult::Forward;
                    }

                    if key_state == KeyState::Pressed && (mods.logo || st.super_pressed) {
                        st.super_used_chord = true;
                    }

                    // Active Kickoff Menu keyboard capture
                    if matches!(st.shell.active_popup, ActivePopup::KickoffMenu)
                        && key_state == KeyState::Pressed
                    {
                        handled_shortcut = true;
                        if sym == Keysym::Escape {
                            st.shell.active_popup = ActivePopup::None;
                        } else if sym == Keysym::Return || sym == Keysym::KP_Enter {
                            if let Some(entry) =
                                st.shell.kickoff_items.get(st.shell.kickoff_selected).cloned()
                            {
                                execute_kickoff_action(st, entry.action);
                            }
                        } else if sym == Keysym::Down {
                            if !st.shell.kickoff_items.is_empty() {
                                st.shell.kickoff_selected =
                                    (st.shell.kickoff_selected + 1) % st.shell.kickoff_items.len();
                            }
                        } else if sym == Keysym::Up {
                            if !st.shell.kickoff_items.is_empty() {
                                let n = st.shell.kickoff_items.len();
                                st.shell.kickoff_selected =
                                    (st.shell.kickoff_selected + n - 1) % n;
                            }
                        } else if sym == Keysym::BackSpace {
                            st.shell.kickoff_query.pop();
                            st.shell.kickoff_selected = 0;
                        } else if let Some(ch) = sym.key_char() {
                            if !ch.is_control() {
                                st.shell.kickoff_query.push(ch);
                                st.shell.kickoff_selected = 0;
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

                    // Escape closes any open Plasma popup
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
                        if mods.ctrl && mods.shift && sym == Keysym::Escape {
                            st.spawn_app("/usr/local/bin/karsa-monitor", &[]);
                            handled_shortcut = true;
                            return FilterResult::Intercept(());
                        }

                        if (mods.alt && sym == Keysym::space)
                            || ((mods.logo || st.super_pressed)
                                && (sym == Keysym::p || sym == Keysym::P))
                        {
                            st.shell.toggle_popup(ActivePopup::KickoffMenu);
                            st.needs_redraw = true;
                            handled_shortcut = true;
                            return FilterResult::Intercept(());
                        }

                        if mods.logo || st.super_pressed {
                            handled_shortcut = true;
                            match sym {
                                Keysym::Return | Keysym::KP_Enter => {
                                    if mods.shift {
                                        st.swap_focused_with_master();
                                    } else {
                                        st.spawn_app("/usr/local/bin/karsa-term", &[]);
                                    }
                                    return FilterResult::Intercept(());
                                }
                                Keysym::e | Keysym::E => {
                                    if mods.shift {
                                        st.should_quit = true;
                                    } else {
                                        st.spawn_app("/usr/local/bin/karsa-files", &[]);
                                    }
                                    return FilterResult::Intercept(());
                                }
                                Keysym::t | Keysym::T => {
                                    st.spawn_app("/usr/local/bin/karsa-editor", &[]);
                                    return FilterResult::Intercept(());
                                }
                                Keysym::i | Keysym::I | Keysym::comma => {
                                    st.spawn_app("/usr/local/bin/karsa-settings", &[]);
                                    return FilterResult::Intercept(());
                                }
                                Keysym::l | Keysym::L if mods.shift => {
                                    st.locked = true;
                                    st.lock_password.clear();
                                    st.lock_error = None;
                                    st.needs_redraw = true;
                                    return FilterResult::Intercept(());
                                }
                                Keysym::space => {
                                    st.toggle_workspace_layout();
                                    return FilterResult::Intercept(());
                                }
                                Keysym::f | Keysym::F => {
                                    st.toggle_focused_floating();
                                    return FilterResult::Intercept(());
                                }
                                Keysym::m | Keysym::M => {
                                    st.toggle_focused_maximize();
                                    return FilterResult::Intercept(());
                                }
                                Keysym::q | Keysym::Q => {
                                    st.close_focused();
                                    return FilterResult::Intercept(());
                                }
                                Keysym::j | Keysym::J => {
                                    st.focus_next(true);
                                    return FilterResult::Intercept(());
                                }
                                Keysym::k | Keysym::K => {
                                    st.focus_next(false);
                                    return FilterResult::Intercept(());
                                }
                                Keysym::h | Keysym::H => {
                                    st.adjust_master_ratio(-0.05);
                                    return FilterResult::Intercept(());
                                }
                                Keysym::l | Keysym::L => {
                                    st.adjust_master_ratio(0.05);
                                    return FilterResult::Intercept(());
                                }
                                Keysym::_1 | Keysym::exclam => {
                                    if mods.shift {
                                        st.move_focused_to_workspace(0);
                                    } else {
                                        st.switch_workspace(0);
                                    }
                                    return FilterResult::Intercept(());
                                }
                                Keysym::_2 | Keysym::at => {
                                    if mods.shift {
                                        st.move_focused_to_workspace(1);
                                    } else {
                                        st.switch_workspace(1);
                                    }
                                    return FilterResult::Intercept(());
                                }
                                Keysym::_3 | Keysym::numbersign => {
                                    if mods.shift {
                                        st.move_focused_to_workspace(2);
                                    } else {
                                        st.switch_workspace(2);
                                    }
                                    return FilterResult::Intercept(());
                                }
                                Keysym::_4 | Keysym::dollar => {
                                    if mods.shift {
                                        st.move_focused_to_workspace(3);
                                    } else {
                                        st.switch_workspace(3);
                                    }
                                    return FilterResult::Intercept(());
                                }
                                _ => {
                                    handled_shortcut = false;
                                }
                            }
                        }
                    }

                    FilterResult::Forward
                });

                if open_kickoff_on_tap && !handled_shortcut && !state.locked {
                    state.shell.toggle_popup(ActivePopup::KickoffMenu);
                    state.needs_redraw = true;
                }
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
            if state.locked {
                return;
            }
            let btn = event.button_code();
            let pressed = event.state() == ButtonState::Pressed;
            let time = event.time_msec();
            let px = state.pointer_loc.x as f32;
            let py = state.pointer_loc.y as f32;

            if !pressed {
                if !matches!(state.grab, GrabState::None) {
                    state.grab = GrabState::None;
                    state.needs_redraw = true;
                    return;
                }
            } else if btn == BTN_LEFT {
                // 1. Check active Plasma popup hits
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

                // 2. Check Unified Plasma Panel
                if state.shell.panel_rect.contains(px, py) {
                    let matched = state
                        .shell
                        .panel_hits
                        .iter()
                        .find(|(_, r)| r.contains(px, py))
                        .map(|(h, _)| h.clone());
                    if let Some(hit) = matched {
                        match hit {
                            PanelHit::ToggleKickoff => state.shell.toggle_popup(ActivePopup::KickoffMenu),
                            PanelHit::Launch(bin) => {
                                state.shell.active_popup = ActivePopup::None;
                                state.spawn_app(bin, &[]);
                            }
                            PanelHit::TaskWindow(wid) => {
                                state.shell.active_popup = ActivePopup::None;
                                state.restore_or_toggle_taskbar_window(&wid);
                            }
                            PanelHit::Workspace(ws) => state.switch_workspace(ws),
                            PanelHit::ToggleLayout => state.toggle_workspace_layout(),
                            PanelHit::OpenNet => {
                                state.shell.toggle_popup(ActivePopup::NetworkApplet);
                                refresh_tray_async(state.async_tx.clone(), state.config.brightness_pct);
                            }
                            PanelHit::OpenBt => {
                                state.shell.toggle_popup(ActivePopup::BluetoothApplet);
                                refresh_tray_async(state.async_tx.clone(), state.config.brightness_pct);
                            }
                            PanelHit::OpenAudio => {
                                state.shell.toggle_popup(ActivePopup::AudioApplet);
                                refresh_tray_async(state.async_tx.clone(), state.config.brightness_pct);
                            }
                            PanelHit::OpenPower => {
                                state.shell.toggle_popup(ActivePopup::PowerApplet);
                                refresh_tray_async(state.async_tx.clone(), state.config.brightness_pct);
                            }
                            PanelHit::OpenNotify => state.shell.toggle_popup(ActivePopup::NotificationCenter),
                            PanelHit::OpenCalendar => state.shell.toggle_popup(ActivePopup::CalendarPopup),
                            PanelHit::ShowDesktop => state.toggle_show_desktop(),
                        }
                        state.needs_redraw = true;
                    }
                    return;
                }

                // 3. Check 4-button Window Titlebars & Resize Grips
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
                    if hit.float_btn.contains(px, py) {
                        state.focus_window(Some(hit.win_id.clone()));
                        state.toggle_focused_floating();
                        return;
                    }
                    if hit.min_btn.contains(px, py) {
                        state.minimize_window(&hit.win_id);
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

            // 4. Focus window under pointer & forward to Wayland client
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
            if state.locked {
                return;
            }
            let mut frame = AxisFrame::new(event.time_msec()).source(AxisSource::Wheel);
            let dir = if state.config.natural_scroll { -1.0 } else { 1.0 };
            if let Some(v) = event.amount(Axis::Vertical) {
                frame = frame.value(Axis::Vertical, v * dir);
            } else if let Some(v) = event.amount_v120(Axis::Vertical) {
                frame = frame.value(Axis::Vertical, (v / 120.0) * 15.0 * dir);
            }
            if let Some(h) = event.amount(Axis::Horizontal) {
                frame = frame.value(Axis::Horizontal, h * dir);
            }
            if let Some(ptr) = state.seat.get_pointer() {
                ptr.axis(state, frame);
                ptr.frame(state);
            }
        }
        _ => {}
    }
}

fn handle_pointer_move_common(state: &mut KarsaState, time: u32) {
    if state.locked {
        state.needs_redraw = true;
        return;
    }
    let min_top = state.panel_reserved_top() + TITLEBAR_H;
    match state.grab.clone() {
        GrabState::Move {
            win_id,
            start_pointer,
            start_loc,
        } => {
            let dx = (state.pointer_loc.x - start_pointer.x) as i32;
            let dy = (state.pointer_loc.y - start_pointer.y) as i32;
            let new_loc: Point<i32, Logical> =
                (start_loc.x + dx, (start_loc.y + dy).max(min_top)).into();
            if let Some(meta) = state.window_meta.get_mut(&win_id) {
                meta.float_geo.loc = new_loc;
                meta.mapped_geo.loc = new_loc;
            }
            if let Some(w) = state.windows_by_id.get(&win_id).cloned() {
                state.space.map_element(w, new_loc, false);
            }
            state.needs_redraw = true;
            return;
        }
        GrabState::Resize {
            win_id,
            start_pointer,
            start_geo,
        } => {
            let dx = (state.pointer_loc.x - start_pointer.x) as i32;
            let dy = (state.pointer_loc.y - start_pointer.y) as i32;
            let nw = (start_geo.size.w + dx).max(320);
            let nh = (start_geo.size.h + dy).max(200);
            let new_geo = Rectangle::new(start_geo.loc, (nw, nh).into());
            if let Some(meta) = state.window_meta.get_mut(&win_id) {
                meta.float_geo = new_geo;
            }
            state.apply_window_rect(&win_id, new_geo, false);
            state.needs_redraw = true;
            return;
        }
        GrabState::None => {}
    }

    let under = state.surface_under(state.pointer_loc);
    if let Some(ptr) = state.seat.get_pointer() {
        ptr.motion(
            state,
            under,
            &MotionEvent {
                location: state.pointer_loc,
                serial: Serial::from(0),
                time,
            },
        );
        ptr.frame(state);
    }
    state.needs_redraw = true;
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    log::info!("Memulai karsa-compositor (KarsaDE Plasma Wayland/Smithay)...");

    start_user_audio_stack_best_effort();

    let config = KarsaConfig::load();
    let (mut session, session_notifier) = LibSeatSession::new()?;
    let seat_name = session.seat();

    let drm_path = find_drm_device_path();
    let drm_fd = session.open(
        Path::new(&drm_path),
        OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY,
    )?;
    let mut drm = DrmOutputScanout::from_owned_fd(drm_fd)
        .map_err(|e| format!("Inisialisasi DRM gagal: {e}"))?;
    let (init_w, init_h) = drm.size();

    let display: Display<KarsaState> = Display::new()?;
    let dh = display.handle();

    let mut event_loop: EventLoop<'static, KarsaState> = EventLoop::try_new()?;
    let loop_handle = event_loop.handle();

    let compositor_state = CompositorState::new::<KarsaState>(&dh);
    let xdg_shell_state = XdgShellState::new::<KarsaState>(&dh);
    let shm_state = ShmState::new::<KarsaState>(&dh, vec![]);
    let mut seat_state = SeatState::new();
    let data_device_state = DataDeviceState::new::<KarsaState>(&dh);
    let output_manager_state = OutputManagerState::new_with_xdg_output::<KarsaState>(&dh);

    let mut seat = seat_state.new_wl_seat(&dh, &seat_name);
    let xkb_cfg = XkbConfig {
        layout: &config.kb_layout,
        ..Default::default()
    };
    seat.add_keyboard(xkb_cfg, 250, 35)?;
    seat.add_pointer();

    let mode = OutputMode {
        size: (init_w as i32, init_h as i32).into(),
        refresh: 60_000,
    };
    let output = Output::new(
        "Karsa-DRM-1".to_string(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "KarsaOS".to_string(),
            model: "VMware/Virtual".to_string(),
        },
    );
    let _global = output.create_global::<KarsaState>(&dh);
    output.change_current_state(Some(mode), Some(Transform::Normal), None, Some((0, 0).into()));
    output.set_preferred(mode);

    let mut space = Space::default();
    space.map_output(&output, (0, 0));

    let (async_tx, async_rx) = mpsc::channel();
    let workspaces = init_workspaces(config.default_layout, config.master_ratio);
    let init_brightness = config.brightness_pct;

    let mut state = KarsaState {
        display_handle: dh.clone(),
        loop_handle: loop_handle.clone(),
        compositor_state,
        xdg_shell_state,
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
        workspaces,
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
        Timer::from_duration(Duration::from_millis(33)),
        |_, _, st| {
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
                    } => st.shell.push_toast(&category, &title, &body),
                }
            }
            if let Some(new_cfg) = st.config_watcher.poll() {
                st.config = new_cfg;
                st.workspaces[st.active_ws].master_ratio = st.config.master_ratio;
                st.relayout_active_workspace();
                changed = true;
            }
            if st.shell.update_telemetry() {
                changed = true;
            }
            if changed {
                st.needs_redraw = true;
            }
            TimeoutAction::ToDuration(Duration::from_millis(33))
        },
    )?;

    refresh_tray_async(async_tx, state.config.brightness_pct);
    state.shell.push_toast(
        "system",
        "Selamat Datang di KarsaDE",
        "Desktop Plasma Rust aktif. Klik ikon [✦] atau tekan Super.",
    );
    state.spawn_app("/usr/local/bin/karsa-term", &[]);

    while !state.should_quit {
        event_loop.dispatch(Some(Duration::from_millis(16)), &mut state)?;

        if let Some((nw, nh)) = drm.reprobe_if_changed() {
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
