mod shell;
mod state;

use crate::shell::{DockAction, ShellUi};
use crate::state::{init_workspaces, GrabState, KarsaClientData, KarsaState, TITLEBAR_H, TOP_BAR_H};
use input::Libinput;
use karsa_core::{ConfigWatcher, KarsaConfig};
use karsa_drm::DrmOutputScanout;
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
use std::sync::Arc;
use std::time::{Duration, Instant};

const BTN_LEFT: u32 = 0x110;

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

    let pal = state.config.palette();
    state.shell.titlebar_hits.clear();

    let mut elements: Vec<KarsaRenderElement> = Vec::new();

    // 1. Software Cursor (always topmost)
    if let Some(cur) = state.shell.cursor_element(renderer, state.pointer_loc, &pal) {
        elements.push(cur.into());
    }

    // 2. Command Center overlay (if open)
    if let Some(cmd) = state.shell.command_center_element(renderer, w, h, &pal) {
        elements.push(cmd.into());
    }

    // 3. Top Bar
    let ws_counts = [
        state.workspaces[0].order.len(),
        state.workspaces[1].order.len(),
        state.workspaces[2].order.len(),
        state.workspaces[3].order.len(),
    ];
    let ws_names = [
        state.workspaces[0].name,
        state.workspaces[1].name,
        state.workspaces[2].name,
        state.workspaces[3].name,
    ];
    let focused_title = state
        .focused_id
        .as_ref()
        .map(|id| state.window_title(id))
        .unwrap_or_else(|| "KarsaDE • Tekan Super untuk Command Center".to_string());

    if let Some(tb) = state.shell.top_bar_element(
        renderer,
        w,
        state.active_ws,
        ws_counts,
        ws_names,
        state.workspaces[state.active_ws].layout,
        &focused_title,
        &pal,
    ) {
        elements.push(tb.into());
    }

    // 4. Floating Dock
    let running_app_ids: Vec<String> = state
        .windows_by_id
        .keys()
        .map(|id| state.window_app_id(id))
        .collect();
    if let Some(dock) = state
        .shell
        .dock_element(renderer, w, h, &running_app_ids, &pal)
    {
        elements.push(dock.into());
    }

    // 5. Windows in active workspace (front-to-back according to Space Z-order)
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
        let is_focused = state.focused_id.as_ref() == Some(&id);
        let title = state.window_title(&id);

        // Client surface elements (above its frame)
        let win_elems: Vec<WaylandSurfaceRenderElement<PixmanRenderer>> =
            win.render_elements(renderer, loc.to_physical(1), (1.0, 1.0).into(), 1.0);
        for we in win_elems {
            elements.push(we.into());
        }

        // Server-side window frame + titlebar behind client surface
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

    // 6. Wallpaper (bottom-most)
    if let Some(wp) = state.shell.wallpaper_element(renderer, w, h, &pal) {
        elements.push(wp.into());
    }

    // Bind slice as PixmanImage (FormatCode::X8R8G8B8 = little-endian [B,G,R,X])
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

    if let Err(e) = drm.present_bgra(pixel_buf, stride_bytes) {
        log::warn!("present_bgra gagal: {e}");
    }

    let elapsed_ms = start_time.elapsed().as_millis() as u32;
    state.send_frame_callbacks(elapsed_ms);
    state.needs_redraw = false;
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
                let mut open_cmd_on_tap = false;

                kbd.input::<(), _>(state, keycode, key_state, serial, time, |st, mods, handle| {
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
                                open_cmd_on_tap = true;
                            }
                            st.super_pressed = false;
                        }
                        return FilterResult::Forward;
                    }

                    if key_state == KeyState::Pressed && (mods.logo || st.super_pressed) {
                        st.super_used_chord = true;
                    }

                    // If Command Center is open, intercept keyboard input
                    if st.shell.cmd_open && key_state == KeyState::Pressed {
                        handled_shortcut = true;
                        if sym == Keysym::Escape {
                            st.shell.cmd_open = false;
                            st.needs_redraw = true;
                        } else if sym == Keysym::Return || sym == Keysym::KP_Enter {
                            if let Some(entry) = st.shell.cmd_items.get(st.shell.cmd_selected).cloned() {
                                ShellUi::execute_command_entry(st, entry.action);
                            }
                        } else if sym == Keysym::Down {
                            if !st.shell.cmd_items.is_empty() {
                                st.shell.cmd_selected =
                                    (st.shell.cmd_selected + 1) % st.shell.cmd_items.len();
                            }
                            st.needs_redraw = true;
                        } else if sym == Keysym::Up {
                            if !st.shell.cmd_items.is_empty() {
                                let n = st.shell.cmd_items.len();
                                st.shell.cmd_selected = (st.shell.cmd_selected + n - 1) % n;
                            }
                            st.needs_redraw = true;
                        } else if sym == Keysym::BackSpace {
                            st.shell.cmd_query.pop();
                            st.shell.refresh_command_items();
                            st.needs_redraw = true;
                        } else if let Some(ch) = sym.key_char() {
                            if !ch.is_control() {
                                st.shell.cmd_query.push(ch);
                                st.shell.refresh_command_items();
                                st.needs_redraw = true;
                            }
                        }
                        return FilterResult::Intercept(());
                    }

                    if key_state == KeyState::Pressed {
                        // Alt+Space or Super+P toggles Command Center
                        if (mods.alt && sym == Keysym::space)
                            || ((mods.logo || st.super_pressed)
                                && (sym == Keysym::p || sym == Keysym::P))
                        {
                            st.shell.toggle_command_center();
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
                                Keysym::i | Keysym::I | Keysym::comma => {
                                    st.spawn_app("/usr/local/bin/karsa-settings", &[]);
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

                if open_cmd_on_tap && !handled_shortcut {
                    state.shell.toggle_command_center();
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
                // 1. Check Command Center overlay
                if state.shell.cmd_open {
                    if !state.shell.cmd_modal_rect.contains(px, py) {
                        state.shell.cmd_open = false;
                        state.needs_redraw = true;
                    } else {
                        let clicked_row = state
                            .shell
                            .cmd_row_rects
                            .iter()
                            .position(|r| r.contains(px, py));
                        if let Some(idx) = clicked_row {
                            if let Some(entry) = state.shell.cmd_items.get(idx).cloned() {
                                ShellUi::execute_command_entry(state, entry.action);
                            }
                        }
                    }
                    return;
                }

                // 2. Check Top Bar buttons
                if state.shell.top_bar_rect.contains(px, py) {
                    if state.shell.cmd_btn_rect.contains(px, py) {
                        state.shell.toggle_command_center();
                    } else if state.shell.layout_btn_rect.contains(px, py) {
                        state.toggle_workspace_layout();
                    } else if state.shell.power_btn_rect.contains(px, py) {
                        state.should_quit = true;
                    } else {
                        for (i, r) in state.shell.ws_btn_rects.iter().enumerate() {
                            if r.contains(px, py) {
                                state.switch_workspace(i);
                                break;
                            }
                        }
                    }
                    state.needs_redraw = true;
                    return;
                }

                // 3. Check Floating Dock
                if state.shell.dock_rect.contains(px, py) {
                    let act = state
                        .shell
                        .dock_items
                        .iter()
                        .find(|(_, r)| r.contains(px, py))
                        .map(|(a, _)| a.clone());
                    if let Some(action) = act {
                        match action {
                            DockAction::ToggleCommand => state.shell.toggle_command_center(),
                            DockAction::LaunchTerm => {
                                state.spawn_app("/usr/local/bin/karsa-term", &[])
                            }
                            DockAction::LaunchFiles => {
                                state.spawn_app("/usr/local/bin/karsa-files", &[])
                            }
                            DockAction::LaunchSettings => {
                                state.spawn_app("/usr/local/bin/karsa-settings", &[])
                            }
                        }
                        state.needs_redraw = true;
                    }
                    return;
                }

                // 4. Check Window Titlebars & Resize Grips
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
            }

            // 5. Focus window under pointer & forward to Wayland client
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
    match state.grab.clone() {
        GrabState::Move {
            win_id,
            start_pointer,
            start_loc,
        } => {
            let dx = (state.pointer_loc.x - start_pointer.x) as i32;
            let dy = (state.pointer_loc.y - start_pointer.y) as i32;
            let new_loc: Point<i32, Logical> = (
                start_loc.x + dx,
                (start_loc.y + dy).max(TOP_BAR_H + TITLEBAR_H),
            )
                .into();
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
    log::info!("Memulai karsa-compositor (KarsaDE Wayland/Smithay)...");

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

    let workspaces = init_workspaces(config.default_layout, config.master_ratio);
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
        config,
        config_watcher: ConfigWatcher::new(),
        needs_redraw: true,
        should_quit: false,
        shell: ShellUi::new(),
    };

    // Wayland listening socket
    let listening_socket = ListeningSocketSource::new_auto()?;
    let socket_name = listening_socket.socket_name().to_os_string();
    std::env::set_var("WAYLAND_DISPLAY", &socket_name);
    log::info!("Wayland socket aktif di {:?}", socket_name);

    loop_handle.insert_source(listening_socket, move |client_stream, _, st| {
        let _ = st
            .display_handle
            .insert_client(client_stream, Arc::new(KarsaClientData::default()));
    })?;

    // Display fd source
    let display_source = Generic::new(display, Interest::READ, TriggerMode::Level);
    loop_handle.insert_source(display_source, |_, disp, st| {
        unsafe {
            let _ = disp.get_mut().dispatch_clients(st);
        }
        Ok(PostAction::Continue)
    })?;

    // Libseat session events
    loop_handle.insert_source(session_notifier, |_, _, _| {})?;

    // Libinput backend
    let mut libinput_ctx = Libinput::new_with_udev(LibinputSessionInterface::from(session.clone()));
    libinput_ctx
        .udev_assign_seat(&seat_name)
        .map_err(|_| "udev_assign_seat gagal")?;
    let libinput_backend = LibinputInputBackend::new(libinput_ctx);
    loop_handle.insert_source(libinput_backend, |event, _, st| {
        handle_input_event(st, event);
    })?;

    // Udev hotplug (handles VMware dynamic screen resizing!)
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

    // Periodic frame pacing & telemetry timer (~30fps / immediate wake)
    loop_handle.insert_source(
        Timer::from_duration(Duration::from_millis(33)),
        |_, _, st| {
            if let Some(new_cfg) = st.config_watcher.poll() {
                st.config = new_cfg;
                st.workspaces[st.active_ws].master_ratio = st.config.master_ratio;
                st.relayout_active_workspace();
                st.needs_redraw = true;
            }
            if st.shell.update_telemetry() {
                st.needs_redraw = true;
            }
            TimeoutAction::ToDuration(Duration::from_millis(33))
        },
    )?;

    // Launch welcome terminal once compositor loop is ready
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
