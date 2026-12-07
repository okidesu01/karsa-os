use karsa_core::sysctl::{AudioState, BluetoothState, NetworkOverview, PowerState, WifiNetwork};
use karsa_core::{ConfigWatcher, KarsaConfig, LayoutMode, PanelPosition};
use smithay::{
    backend::renderer::utils::on_commit_buffer_handler,
    delegate_compositor, delegate_data_device, delegate_output, delegate_seat, delegate_shm,
    delegate_xdg_decoration, delegate_xdg_shell,
    desktop::{PopupKind, PopupManager, Space, Window},
    input::{keyboard::XkbConfig, Seat, SeatHandler, SeatState},
    output::Output,
    reexports::{
        calloop::LoopHandle,
        wayland_protocols::xdg::{
            decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode,
            shell::server::xdg_toplevel,
        },
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason, ObjectId},
            protocol::{wl_buffer, wl_seat, wl_surface::WlSurface},
            Client, DisplayHandle, Resource,
        },
    },
    utils::{Logical, Point, Rectangle, Serial},
    wayland::{
        buffer::BufferHandler,
        compositor::{with_states, CompositorClientState, CompositorHandler, CompositorState},
        output::OutputManagerState,
        selection::{
            data_device::{
                ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
            },
            SelectionHandler,
        },
        shell::xdg::{
            decoration::{XdgDecorationHandler, XdgDecorationState},
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
            XdgToplevelSurfaceData,
        },
        shm::{ShmHandler, ShmState},
    },
};
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::time::Instant;

pub const TITLEBAR_H: i32 = 32;
pub const FRAME_BORDER: i32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapZone {
    LeftHalf,
    RightHalf,
    LeftTwoThirds,
    RightOneThird,
    ColLeft,
    ColCenter,
    ColRight,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Maximize,
}

#[derive(Debug, Clone)]
pub enum AsyncShellUpdate {
    NetworkOverview(NetworkOverview),
    WifiScan(Vec<WifiNetwork>, String),
    Bluetooth(BluetoothState),
    Audio(AudioState),
    Power(PowerState),
    ActionToast {
        category: String,
        title: String,
        body: String,
    },
}

#[derive(Default)]
pub struct KarsaClientData {
    pub compositor_state: CompositorClientState,
}

impl ClientData for KarsaClientData {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

#[derive(Clone, Debug)]
pub struct WindowMeta {
    pub workspace: usize,
    pub floating: bool,
    pub maximized: bool,
    pub minimized: bool,
    pub float_geo: Rectangle<i32, Logical>,
    pub pre_max_geo: Option<Rectangle<i32, Logical>>,
    pub mapped_geo: Rectangle<i32, Logical>,
}

#[derive(Clone, Debug)]
pub struct WorkspaceState {
    #[allow(dead_code)]
    pub name: &'static str,
    pub layout: LayoutMode,
    pub order: Vec<ObjectId>,
    pub master_ratio: f32,
}

#[derive(Clone, Debug)]
pub enum GrabState {
    None,
    Move {
        win_id: ObjectId,
        start_pointer: Point<f64, Logical>,
        start_loc: Point<i32, Logical>,
    },
    Resize {
        win_id: ObjectId,
        start_pointer: Point<f64, Logical>,
        start_geo: Rectangle<i32, Logical>,
    },
}

pub struct KarsaState {
    pub display_handle: DisplayHandle,
    #[allow(dead_code)]
    pub loop_handle: LoopHandle<'static, KarsaState>,
    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    #[allow(dead_code)]
    pub xdg_decoration_state: XdgDecorationState,
    pub shm_state: ShmState,
    pub seat_state: SeatState<KarsaState>,
    pub data_device_state: DataDeviceState,
    #[allow(dead_code)]
    pub output_manager_state: OutputManagerState,
    pub seat: Seat<KarsaState>,
    pub space: Space<Window>,
    pub output: Output,
    pub popups: PopupManager,
    pub screen_w: i32,
    pub screen_h: i32,
    pub workspaces: [WorkspaceState; 4],
    pub active_ws: usize,
    pub windows_by_id: HashMap<ObjectId, Window>,
    pub window_meta: HashMap<ObjectId, WindowMeta>,
    pub focused_id: Option<ObjectId>,
    pub pointer_loc: Point<f64, Logical>,
    pub grab: GrabState,
    pub super_pressed: bool,
    pub super_used_chord: bool,
    pub locked: bool,
    pub lock_password: String,
    pub lock_error: Option<String>,
    pub input_devices: Vec<input::Device>,
    pub last_user_activity: Instant,
    pub pending_screenshot: bool,
    pub config: KarsaConfig,
    pub config_watcher: ConfigWatcher,
    pub async_tx: mpsc::Sender<AsyncShellUpdate>,
    pub async_rx: mpsc::Receiver<AsyncShellUpdate>,
    pub needs_redraw: bool,
    pub should_quit: bool,
    pub shell: crate::shell::ShellUi,
}

impl KarsaState {
    pub fn spawn_app(&self, bin: &str, args: &[&str]) {
        let mut cmd = Command::new(bin);
        cmd.args(args);
        if let Err(e) = cmd.spawn() {
            log::error!("Gagal menjalankan '{bin}': {e}");
        }
    }

    pub fn spawn_first_available(&mut self, label: &str, candidates: &[(&str, &[&str])]) {
        for (bin, args) in candidates {
            if Path::new(bin).exists() {
                self.spawn_app(bin, args);
                return;
            }
        }
        // Try PATH resolution on first candidate
        if let Some((bin, args)) = candidates.first() {
            if Command::new(bin).args(*args).spawn().is_ok() {
                return;
            }
        }
        self.shell.push_toast(
            "system",
            label,
            "Paket aplikasi belum terpasang di sistem saat ini.",
        );
    }

    pub fn spawn_terminal(&mut self) {
        self.spawn_first_available(
            "Konsole (Fish)",
            &[
                ("/usr/bin/konsole", &[]),
                ("/usr/bin/x-terminal-emulator", &[]),
            ],
        );
    }

    pub fn spawn_file_manager(&mut self) {
        self.spawn_first_available("Dolphin File Manager", &[("/usr/bin/dolphin", &[])]);
    }

    pub fn spawn_text_editor(&mut self) {
        self.spawn_first_available(
            "Kate Text Editor",
            &[("/usr/bin/kate", &[]), ("/usr/bin/kwrite", &[])],
        );
    }

    pub fn spawn_settings(&self, tab: Option<&str>) {
        if let Some(t) = tab {
            self.spawn_app("/usr/local/bin/karsa-settings", &["--tab", t]);
        } else {
            self.spawn_app("/usr/local/bin/karsa-settings", &[]);
        }
    }

    pub fn spawn_monitor(&self) {
        self.spawn_app("/usr/local/bin/karsa-monitor", &[]);
    }

    pub fn apply_input_config_to_devices(&mut self) {
        let speed = (self.config.pointer_speed as f64).clamp(-1.0, 1.0);
        let left_handed = self.config.mouse_primary_right;
        let tap = self.config.tap_to_click;
        let natural = self.config.natural_scroll;
        let two_finger = self.config.two_finger_scroll;
        let dwt = self.config.touchpad_dwt;

        for dev in &mut self.input_devices {
            let _ = dev.config_accel_set_speed(speed);
            let _ = dev.config_left_handed_set(left_handed);
            let _ = dev.config_tap_set_enabled(tap);
            let _ = dev.config_scroll_set_natural_scroll_enabled(natural);
            if two_finger {
                let _ = dev.config_scroll_set_method(input::ScrollMethod::TwoFinger);
            }
            let _ = dev.config_dwt_set_enabled(dwt);
        }
    }

    pub fn apply_keyboard_config(&mut self) {
        let delay = self.config.kb_repeat_delay_ms as i32;
        let rate = self.config.kb_repeat_rate as i32;
        let layout_str = self.config.kb_layout.clone();
        if let Some(kbd) = self.seat.get_keyboard() {
            kbd.change_repeat_info(rate, delay);
            let xkb = XkbConfig {
                layout: &layout_str,
                ..Default::default()
            };
            let _ = kbd.set_xkb_config(self, xkb);
        }
    }

    pub fn toggle_kb_layout(&mut self) {
        let sec = if self.config.kb_secondary_layout == "none"
            || self.config.kb_secondary_layout == self.config.kb_layout
        {
            if self.config.kb_layout == "us" {
                "id".to_string()
            } else {
                "us".to_string()
            }
        } else {
            self.config.kb_secondary_layout.clone()
        };
        let old = std::mem::replace(&mut self.config.kb_layout, sec);
        self.config.kb_secondary_layout = old;
        let _ = self.config.save();
        self.apply_keyboard_config();
        self.shell.push_toast(
            "keyboard",
            "Tata Letak Keyboard",
            &format!("Aktif: {}", self.config.kb_layout.to_uppercase()),
        );
        self.needs_redraw = true;
    }

    pub fn window_id(w: &Window) -> Option<ObjectId> {
        w.toplevel().map(|t| t.wl_surface().id())
    }

    pub fn panel_margin(&self) -> i32 {
        if self.config.panel_floating {
            8
        } else {
            0
        }
    }

    pub fn panel_reserved_top(&self) -> i32 {
        if self.config.panel_position == PanelPosition::Top {
            self.config.panel_height + self.panel_margin()
        } else {
            0
        }
    }

    pub fn panel_reserved_bottom(&self) -> i32 {
        if self.config.panel_position == PanelPosition::Bottom {
            self.config.panel_height + self.panel_margin()
        } else {
            0
        }
    }

    pub fn work_area(&self) -> Rectangle<i32, Logical> {
        let gap = self.config.window_gap;
        let top_r = self.panel_reserved_top();
        let bot_r = self.panel_reserved_bottom();
        Rectangle::new(
            (gap, top_r + gap).into(),
            (
                (self.screen_w - 2 * gap).max(320),
                (self.screen_h - top_r - bot_r - 2 * gap).max(200),
            )
                .into(),
        )
    }

    pub fn apply_snap_zone(&mut self, id: &ObjectId, zone: SnapZone) {
        if zone == SnapZone::Maximize {
            self.focus_window(Some(id.clone()));
            if let Some(meta) = self.window_meta.get_mut(id) {
                meta.pre_max_geo = Some(meta.mapped_geo);
                meta.maximized = true;
            }
            self.relayout_active_workspace();
            self.needs_redraw = true;
            return;
        }

        let work = self.work_area();
        let gap = self.config.window_gap.max(4);
        let wx = work.loc.x;
        let wy = work.loc.y;
        let ww = work.size.w;
        let wh = work.size.h;

        let half_w = ((ww - gap) / 2).max(220);
        let half_h = ((wh - gap) / 2).max(160);
        let two_thirds_w = (((ww - gap) * 2) / 3).max(260);
        let one_third_w = (ww - gap - two_thirds_w).max(200);
        let col_w = ((ww - 2 * gap) / 3).max(180);

        let outer = match zone {
            SnapZone::LeftHalf => Rectangle::new((wx, wy).into(), (half_w, wh).into()),
            SnapZone::RightHalf => Rectangle::new(
                (wx + half_w + gap, wy).into(),
                ((ww - half_w - gap).max(220), wh).into(),
            ),
            SnapZone::LeftTwoThirds => Rectangle::new((wx, wy).into(), (two_thirds_w, wh).into()),
            SnapZone::RightOneThird => Rectangle::new(
                (wx + two_thirds_w + gap, wy).into(),
                (one_third_w, wh).into(),
            ),
            SnapZone::ColLeft => Rectangle::new((wx, wy).into(), (col_w, wh).into()),
            SnapZone::ColCenter => {
                Rectangle::new((wx + col_w + gap, wy).into(), (col_w, wh).into())
            }
            SnapZone::ColRight => Rectangle::new(
                (wx + 2 * (col_w + gap), wy).into(),
                ((ww - 2 * (col_w + gap)).max(180), wh).into(),
            ),
            SnapZone::TopLeft => Rectangle::new((wx, wy).into(), (half_w, half_h).into()),
            SnapZone::TopRight => Rectangle::new(
                (wx + half_w + gap, wy).into(),
                ((ww - half_w - gap).max(220), half_h).into(),
            ),
            SnapZone::BottomLeft => Rectangle::new(
                (wx, wy + half_h + gap).into(),
                (half_w, (wh - half_h - gap).max(160)).into(),
            ),
            SnapZone::BottomRight => Rectangle::new(
                (wx + half_w + gap, wy + half_h + gap).into(),
                (
                    (ww - half_w - gap).max(220),
                    (wh - half_h - gap).max(160),
                )
                    .into(),
            ),
            SnapZone::Maximize => work,
        };

        let client_geo = Rectangle::new(
            (outer.loc.x + FRAME_BORDER, outer.loc.y + TITLEBAR_H).into(),
            (
                (outer.size.w - 2 * FRAME_BORDER).max(200),
                (outer.size.h - TITLEBAR_H - FRAME_BORDER).max(140),
            )
                .into(),
        );

        if let Some(meta) = self.window_meta.get_mut(id) {
            meta.floating = true;
            meta.maximized = false;
            meta.minimized = false;
            meta.float_geo = client_geo;
        }
        self.focus_window(Some(id.clone()));
        self.relayout_active_workspace();
        self.needs_redraw = true;
    }

    pub fn focus_window(&mut self, win_id: Option<ObjectId>) {
        if let Some(ref id) = win_id {
            if let Some(meta) = self.window_meta.get_mut(id) {
                if meta.minimized {
                    meta.minimized = false;
                    self.relayout_active_workspace();
                }
            }
        }
        self.focused_id = win_id.clone();
        if let Some(ref id) = win_id {
            if let Some(w) = self.windows_by_id.get(id).cloned() {
                self.space.raise_element(&w, true);
                if let Some(kbd) = self.seat.get_keyboard() {
                    if let Some(t) = w.toplevel() {
                        kbd.set_focus(self, Some(t.wl_surface().clone()), Serial::from(0));
                    }
                }
                return;
            }
        }
        if let Some(kbd) = self.seat.get_keyboard() {
            kbd.set_focus(self, None, Serial::from(0));
        }
    }

    pub fn minimize_window(&mut self, id: &ObjectId) {
        if let Some(meta) = self.window_meta.get_mut(id) {
            meta.minimized = true;
        }
        if self.focused_id.as_ref() == Some(id) {
            let next = self.workspaces[self.active_ws]
                .order
                .iter()
                .rev()
                .find(|wid| {
                    *wid != id
                        && self
                            .window_meta
                            .get(*wid)
                            .map(|m| !m.minimized)
                            .unwrap_or(false)
                })
                .cloned();
            self.focused_id = next.clone();
            if let Some(ref nid) = next {
                if let Some(w) = self.windows_by_id.get(nid).cloned() {
                    self.space.raise_element(&w, true);
                    if let Some(kbd) = self.seat.get_keyboard() {
                        if let Some(t) = w.toplevel() {
                            kbd.set_focus(self, Some(t.wl_surface().clone()), Serial::from(0));
                        }
                    }
                }
            } else if let Some(kbd) = self.seat.get_keyboard() {
                kbd.set_focus(self, None, Serial::from(0));
            }
        }
        self.relayout_active_workspace();
        self.needs_redraw = true;
    }

    pub fn restore_or_toggle_taskbar_window(&mut self, id: &ObjectId) {
        let is_min = self
            .window_meta
            .get(id)
            .map(|m| m.minimized)
            .unwrap_or(false);
        let is_focused = self.focused_id.as_ref() == Some(id);
        if is_min {
            if let Some(meta) = self.window_meta.get_mut(id) {
                meta.minimized = false;
            }
            self.relayout_active_workspace();
            self.focus_window(Some(id.clone()));
        } else if is_focused {
            self.minimize_window(id);
        } else {
            self.focus_window(Some(id.clone()));
        }
        self.needs_redraw = true;
    }

    pub fn toggle_show_desktop(&mut self) {
        let order = self.workspaces[self.active_ws].order.clone();
        let any_visible = order.iter().any(|id| {
            self.window_meta
                .get(id)
                .map(|m| !m.minimized)
                .unwrap_or(false)
        });
        for id in &order {
            if let Some(meta) = self.window_meta.get_mut(id) {
                meta.minimized = any_visible;
            }
        }
        self.relayout_active_workspace();
        if !any_visible {
            let top = order.last().cloned();
            self.focus_window(top);
        } else {
            self.focus_window(None);
        }
        self.needs_redraw = true;
    }

    pub fn switch_workspace(&mut self, target: usize) {
        if target >= 4 || target == self.active_ws {
            return;
        }
        let old_ids = self.workspaces[self.active_ws].order.clone();
        for id in old_ids {
            if let Some(w) = self.windows_by_id.get(&id) {
                self.space.unmap_elem(w);
            }
        }
        self.active_ws = target;
        self.relayout_active_workspace();
        let new_focus = self.workspaces[target]
            .order
            .iter()
            .rev()
            .find(|id| {
                self.window_meta
                    .get(*id)
                    .map(|m| !m.minimized)
                    .unwrap_or(false)
            })
            .cloned();
        self.focus_window(new_focus);
        self.needs_redraw = true;
    }

    pub fn move_focused_to_workspace(&mut self, target: usize) {
        if target >= 4 || target == self.active_ws {
            return;
        }
        let Some(id) = self.focused_id.clone() else {
            return;
        };
        self.workspaces[self.active_ws].order.retain(|x| x != &id);
        if let Some(w) = self.windows_by_id.get(&id) {
            self.space.unmap_elem(w);
        }
        if let Some(meta) = self.window_meta.get_mut(&id) {
            meta.workspace = target;
        }
        self.workspaces[target].order.push(id);
        let next = self.workspaces[self.active_ws].order.last().cloned();
        self.relayout_active_workspace();
        self.focus_window(next);
        self.needs_redraw = true;
    }

    pub fn cycle_focus(&mut self, forward: bool) {
        let visible: Vec<ObjectId> = self.workspaces[self.active_ws]
            .order
            .iter()
            .filter(|id| {
                self.window_meta
                    .get(*id)
                    .map(|m| !m.minimized)
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        if visible.is_empty() {
            return;
        }
        let next = if let Some(ref cur) = self.focused_id {
            if let Some(pos) = visible.iter().position(|x| x == cur) {
                let idx = if forward {
                    (pos + 1) % visible.len()
                } else {
                    (pos + visible.len() - 1) % visible.len()
                };
                Some(visible[idx].clone())
            } else {
                visible.last().cloned()
            }
        } else {
            visible.last().cloned()
        };
        self.focus_window(next);
        self.needs_redraw = true;
    }

    pub fn toggle_workspace_layout(&mut self) {
        let ws = &mut self.workspaces[self.active_ws];
        ws.layout = match ws.layout {
            LayoutMode::Tiling => LayoutMode::Floating,
            LayoutMode::Floating => LayoutMode::Tiling,
        };
        let order = ws.order.clone();
        let is_float = ws.layout == LayoutMode::Floating;
        for id in order {
            if let Some(meta) = self.window_meta.get_mut(&id) {
                meta.floating = is_float;
            }
        }
        self.relayout_active_workspace();
        self.needs_redraw = true;
    }

    pub fn toggle_focused_floating(&mut self) {
        let Some(id) = self.focused_id.clone() else {
            return;
        };
        if let Some(meta) = self.window_meta.get_mut(&id) {
            meta.floating = !meta.floating;
            meta.maximized = false;
        }
        self.relayout_active_workspace();
        self.needs_redraw = true;
    }

    pub fn toggle_focused_maximize(&mut self) {
        let Some(id) = self.focused_id.clone() else {
            return;
        };
        if let Some(meta) = self.window_meta.get_mut(&id) {
            if meta.maximized {
                meta.maximized = false;
                if let Some(prev) = meta.pre_max_geo.take() {
                    meta.float_geo = prev;
                }
            } else {
                meta.pre_max_geo = Some(meta.mapped_geo);
                meta.maximized = true;
            }
        }
        self.relayout_active_workspace();
        self.needs_redraw = true;
    }

    pub fn swap_focused_with_master(&mut self) {
        let order = &mut self.workspaces[self.active_ws].order;
        let Some(ref fid) = self.focused_id else {
            return;
        };
        if let Some(pos) = order.iter().position(|id| id == fid) {
            if pos > 0 {
                order.swap(0, pos);
                self.relayout_active_workspace();
                self.needs_redraw = true;
            }
        }
    }

    pub fn adjust_master_ratio(&mut self, delta: f32) {
        let ws = &mut self.workspaces[self.active_ws];
        ws.master_ratio = (ws.master_ratio + delta).clamp(0.30, 0.70);
        self.relayout_active_workspace();
        self.needs_redraw = true;
    }

    pub fn close_focused(&mut self) {
        if let Some(ref id) = self.focused_id {
            if let Some(w) = self.windows_by_id.get(id) {
                if let Some(t) = w.toplevel() {
                    t.send_close();
                }
            }
        }
    }

    pub fn close_window_by_id(&mut self, id: &ObjectId) {
        if let Some(w) = self.windows_by_id.get(id) {
            if let Some(t) = w.toplevel() {
                t.send_close();
            }
        }
    }

    pub fn relayout_active_workspace(&mut self) {
        let ws_idx = self.active_ws;
        let ws_layout = self.workspaces[ws_idx].layout;
        let ratio = self.workspaces[ws_idx].master_ratio;
        let gap = self.config.window_gap;
        let work = self.work_area();
        let top_r = self.panel_reserved_top();
        let bot_r = self.panel_reserved_bottom();
        let order = self.workspaces[ws_idx].order.clone();

        for id in &order {
            if let Some(meta) = self.window_meta.get(id) {
                if meta.minimized {
                    if let Some(w) = self.windows_by_id.get(id) {
                        self.space.unmap_elem(w);
                    }
                }
            }
        }

        let mut tiled_ids = Vec::new();
        for id in &order {
            if let Some(meta) = self.window_meta.get(id) {
                if !meta.minimized
                    && ws_layout == LayoutMode::Tiling
                    && !meta.floating
                    && !meta.maximized
                {
                    tiled_ids.push(id.clone());
                }
            }
        }

        let n = tiled_ids.len();
        for (idx, id) in tiled_ids.iter().enumerate() {
            let cell = if n == 1 {
                work
            } else if idx == 0 {
                let mw = ((work.size.w as f32) * ratio) as i32 - gap / 2;
                Rectangle::new(work.loc, (mw.max(240), work.size.h).into())
            } else {
                let mw = ((work.size.w as f32) * ratio) as i32 - gap / 2;
                let sx = work.loc.x + mw + gap;
                let sw = (work.size.w - mw - gap).max(240);
                let stack_n = (n - 1) as i32;
                let si = (idx - 1) as i32;
                let total_gaps = gap * (stack_n - 1);
                let sh = ((work.size.h - total_gaps) / stack_n).max(140);
                let sy = work.loc.y + si * (sh + gap);
                let actual_h = if si == stack_n - 1 {
                    (work.loc.y + work.size.h) - sy
                } else {
                    sh
                };
                Rectangle::new((sx, sy).into(), (sw, actual_h.max(140)).into())
            };

            let client_rect = Rectangle::new(
                (cell.loc.x + FRAME_BORDER, cell.loc.y + TITLEBAR_H).into(),
                (
                    (cell.size.w - 2 * FRAME_BORDER).max(200),
                    (cell.size.h - TITLEBAR_H - FRAME_BORDER).max(140),
                )
                    .into(),
            );
            self.apply_window_rect(id, client_rect, true);
        }

        for id in &order {
            let Some(meta) = self.window_meta.get(id).cloned() else {
                continue;
            };
            if meta.minimized {
                continue;
            }
            if meta.maximized {
                let client_rect = Rectangle::new(
                    (FRAME_BORDER, top_r + TITLEBAR_H).into(),
                    (
                        (self.screen_w - 2 * FRAME_BORDER).max(320),
                        (self.screen_h - top_r - bot_r - TITLEBAR_H - FRAME_BORDER).max(200),
                    )
                        .into(),
                );
                self.apply_window_rect(id, client_rect, false);
            } else if ws_layout == LayoutMode::Floating || meta.floating {
                let r = meta.float_geo;
                self.apply_window_rect(id, r, false);
            }
        }
    }

    pub fn apply_window_rect(
        &mut self,
        id: &ObjectId,
        client_rect: Rectangle<i32, Logical>,
        tiled: bool,
    ) {
        if let Some(meta) = self.window_meta.get_mut(id) {
            meta.mapped_geo = client_rect;
        }
        if let Some(w) = self.windows_by_id.get(id).cloned() {
            if let Some(t) = w.toplevel() {
                t.with_pending_state(|state| {
                    state.size = Some(client_rect.size);
                    state.decoration_mode = Some(DecorationMode::ServerSide);
                    if tiled {
                        state.states.set(xdg_toplevel::State::TiledLeft);
                        state.states.set(xdg_toplevel::State::TiledRight);
                    } else {
                        state.states.unset(xdg_toplevel::State::TiledLeft);
                        state.states.unset(xdg_toplevel::State::TiledRight);
                    }
                });
                t.send_pending_configure();
            }
            self.space.map_element(w, client_rect.loc, false);
        }
    }
}

impl BufferHandler for KarsaState {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl CompositorHandler for KarsaState {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client.get_data::<KarsaClientData>().unwrap().compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<KarsaState>(surface);
        self.popups.commit(surface);

        let id = surface.id();
        if let Some(window) = self.windows_by_id.get(&id).cloned() {
            window.on_commit();
            let initial_configure_sent = with_states(surface, |states| {
                states
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .map(|d| d.lock().unwrap().initial_configure_sent)
                    .unwrap_or(true)
            });
            if !initial_configure_sent {
                self.relayout_active_workspace();
            }
        }
        self.needs_redraw = true;
    }
}

impl ShmHandler for KarsaState {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl smithay::wayland::output::OutputHandler for KarsaState {}

impl XdgDecorationHandler for KarsaState {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ServerSide);
        });
        toplevel.send_pending_configure();
    }

    fn request_mode(&mut self, toplevel: ToplevelSurface, _mode: DecorationMode) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ServerSide);
        });
        toplevel.send_pending_configure();
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ServerSide);
        });
        toplevel.send_pending_configure();
    }
}

impl XdgShellHandler for KarsaState {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let wl_surf = surface.wl_surface().clone();
        let id = wl_surf.id();
        let window = Window::new_wayland_window(surface);

        let work = self.work_area();
        let offset = (self.workspaces[self.active_ws].order.len() as i32 % 6) * 26;
        let default_w = (work.size.w * 3 / 4).clamp(520, 980);
        let default_h = (work.size.h * 4 / 5).clamp(380, 680);
        let cx = work.loc.x + ((work.size.w - default_w) / 2).max(16) + offset - 40;
        let cy = work.loc.y + TITLEBAR_H + ((work.size.h - default_h) / 3).max(8) + offset / 2;
        let float_geo = Rectangle::new(
            (cx.max(work.loc.x + 8), cy.max(work.loc.y + TITLEBAR_H)).into(),
            (default_w, default_h).into(),
        );

        self.windows_by_id.insert(id.clone(), window);
        self.window_meta.insert(
            id.clone(),
            WindowMeta {
                workspace: self.active_ws,
                floating: self.workspaces[self.active_ws].layout == LayoutMode::Floating,
                maximized: false,
                minimized: false,
                float_geo,
                pre_max_geo: None,
                mapped_geo: float_geo,
            },
        );
        self.workspaces[self.active_ws].order.push(id.clone());
        self.relayout_active_workspace();
        self.focus_window(Some(id));
        self.needs_redraw = true;
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        let id = surface.wl_surface().id();
        if let Some(w) = self.windows_by_id.remove(&id) {
            self.space.unmap_elem(&w);
        }
        self.window_meta.remove(&id);
        for ws in &mut self.workspaces {
            ws.order.retain(|x| x != &id);
        }
        if self.focused_id.as_ref() == Some(&id) {
            let next = self.workspaces[self.active_ws].order.last().cloned();
            self.focus_window(next);
        }
        self.relayout_active_workspace();
        self.needs_redraw = true;
    }

    fn new_popup(&mut self, surface: PopupSurface, positioner: PositionerState) {
        surface.with_pending_state(|state| {
            state.geometry = positioner.get_geometry();
            state.positioner = positioner;
        });
        let _ = self.popups.track_popup(PopupKind::Xdg(surface.clone()));
        let _ = surface.send_configure();
        self.needs_redraw = true;
    }

    fn move_request(&mut self, surface: ToplevelSurface, _seat: wl_seat::WlSeat, _serial: Serial) {
        let id = surface.wl_surface().id();
        if let Some(meta) = self.window_meta.get_mut(&id) {
            meta.floating = true;
            meta.maximized = false;
            self.grab = GrabState::Move {
                win_id: id,
                start_pointer: self.pointer_loc,
                start_loc: meta.mapped_geo.loc,
            };
        }
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        _seat: wl_seat::WlSeat,
        _serial: Serial,
        _edges: xdg_toplevel::ResizeEdge,
    ) {
        let id = surface.wl_surface().id();
        if let Some(meta) = self.window_meta.get_mut(&id) {
            meta.floating = true;
            meta.maximized = false;
            self.grab = GrabState::Resize {
                win_id: id,
                start_pointer: self.pointer_loc,
                start_geo: meta.mapped_geo,
            };
        }
    }

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        let id = surface.wl_surface().id();
        self.focused_id = Some(id);
        self.toggle_focused_maximize();
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        let id = surface.wl_surface().id();
        if let Some(meta) = self.window_meta.get_mut(&id) {
            if meta.maximized {
                self.focused_id = Some(id);
                self.toggle_focused_maximize();
            }
        }
    }

    fn grab(&mut self, _surface: PopupSurface, _seat: wl_seat::WlSeat, _serial: Serial) {}

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        surface.with_pending_state(|state| {
            let geometry = positioner.get_geometry();
            state.geometry = geometry;
            state.positioner = positioner;
        });
        surface.send_repositioned(token);
        self.needs_redraw = true;
    }
}

impl SeatHandler for KarsaState {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<KarsaState> {
        &mut self.seat_state
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        let dh = &self.display_handle;
        let client = focused.and_then(|s| dh.get_client(s.id()).ok());
        smithay::wayland::selection::data_device::set_data_device_focus(dh, seat, client);
    }

    fn cursor_image(
        &mut self,
        _seat: &Seat<Self>,
        _image: smithay::input::pointer::CursorImageStatus,
    ) {
    }
}

impl SelectionHandler for KarsaState {
    type SelectionUserData = ();
}

impl DataDeviceHandler for KarsaState {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl ClientDndGrabHandler for KarsaState {}
impl ServerDndGrabHandler for KarsaState {}

impl KarsaState {
    pub fn window_title(&self, id: &ObjectId) -> String {
        let Some(w) = self.windows_by_id.get(id) else {
            return "Jendela".to_string();
        };
        let Some(t) = w.toplevel() else {
            return "Jendela".to_string();
        };
        with_states(t.wl_surface(), |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|d| d.lock().unwrap().title.clone())
                .unwrap_or_else(|| "Aplikasi".to_string())
        })
    }

    pub fn window_app_id(&self, id: &ObjectId) -> String {
        let Some(w) = self.windows_by_id.get(id) else {
            return String::new();
        };
        let Some(t) = w.toplevel() else {
            return String::new();
        };
        with_states(t.wl_surface(), |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|d| d.lock().unwrap().app_id.clone())
                .unwrap_or_default()
        })
    }

    pub fn surface_under(
        &self,
        pos: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        if let Some((window, loc)) = self.space.element_under(pos) {
            let local = pos - loc.to_f64();
            if let Some((surf, surf_loc)) =
                window.surface_under(local, smithay::desktop::WindowSurfaceType::ALL)
            {
                return Some((surf, (loc + surf_loc).to_f64()));
            }
        }
        None
    }

    pub fn send_frame_callbacks(&self, time_ms: u32) {
        for elem in self.space.elements() {
            elem.send_frame(
                &self.output,
                std::time::Duration::from_millis(time_ms as u64),
                None,
                |_, _| Some(self.output.clone()),
            );
        }
    }
}

delegate_compositor!(KarsaState);
delegate_shm!(KarsaState);
delegate_xdg_shell!(KarsaState);
delegate_xdg_decoration!(KarsaState);
delegate_seat!(KarsaState);
delegate_data_device!(KarsaState);
delegate_output!(KarsaState);

pub fn init_workspaces(default_layout: LayoutMode, master_ratio: f32) -> [WorkspaceState; 4] {
    [
        WorkspaceState {
            name: "Desktop 1",
            layout: default_layout,
            order: Vec::new(),
            master_ratio,
        },
        WorkspaceState {
            name: "Desktop 2",
            layout: default_layout,
            order: Vec::new(),
            master_ratio,
        },
        WorkspaceState {
            name: "Desktop 3",
            layout: default_layout,
            order: Vec::new(),
            master_ratio,
        },
        WorkspaceState {
            name: "Desktop 4",
            layout: default_layout,
            order: Vec::new(),
            master_ratio,
        },
    ]
}
