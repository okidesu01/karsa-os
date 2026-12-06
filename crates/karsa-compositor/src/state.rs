use karsa_core::sysctl::{AudioState, BluetoothState, NetworkOverview, PowerState, WifiNetwork};
use karsa_core::{ConfigWatcher, KarsaConfig, LayoutMode, PanelPosition};
use smithay::{
    backend::renderer::utils::on_commit_buffer_handler,
    delegate_compositor, delegate_data_device, delegate_output, delegate_seat, delegate_shm,
    delegate_xdg_shell,
    desktop::{PopupKind, PopupManager, Space, Window},
    input::{Seat, SeatHandler, SeatState},
    output::Output,
    reexports::{
        calloop::LoopHandle,
        wayland_protocols::xdg::shell::server::xdg_toplevel,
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
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
            XdgToplevelSurfaceData,
        },
        shm::{ShmHandler, ShmState},
    },
};
use std::collections::HashMap;
use std::process::Command;
use std::sync::mpsc;

pub const TITLEBAR_H: i32 = 28;
pub const FRAME_BORDER: i32 = 2;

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
        let is_min = self.window_meta.get(id).map(|m| m.minimized).unwrap_or(false);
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
        if any_visible {
            self.focus_window(None);
        } else {
            let last = order.last().cloned();
            self.focus_window(last);
        }
        self.relayout_active_workspace();
        self.needs_redraw = true;
    }

    pub fn focus_next(&mut self, forward: bool) {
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
        let next_id = if let Some(ref cur) = self.focused_id {
            if let Some(pos) = visible.iter().position(|id| id == cur) {
                let n = visible.len();
                let next_idx = if forward { (pos + 1) % n } else { (pos + n - 1) % n };
                visible[next_idx].clone()
            } else {
                visible[0].clone()
            }
        } else {
            visible[0].clone()
        };
        self.focus_window(Some(next_id));
        self.needs_redraw = true;
    }

    pub fn switch_workspace(&mut self, ws: usize) {
        if ws >= 4 || ws == self.active_ws {
            return;
        }
        let old_order = self.workspaces[self.active_ws].order.clone();
        for id in old_order {
            if let Some(w) = self.windows_by_id.get(&id) {
                self.space.unmap_elem(w);
            }
        }
        self.active_ws = ws;
        self.relayout_active_workspace();
        let next_focus = self.workspaces[self.active_ws]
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
        self.focus_window(next_focus);
        self.needs_redraw = true;
    }

    pub fn move_focused_to_workspace(&mut self, target_ws: usize) {
        if target_ws >= 4 || target_ws == self.active_ws {
            return;
        }
        let Some(win_id) = self.focused_id.clone() else {
            return;
        };
        if let Some(w) = self.windows_by_id.get(&win_id) {
            self.space.unmap_elem(w);
        }
        self.workspaces[self.active_ws]
            .order
            .retain(|id| id != &win_id);
        if let Some(meta) = self.window_meta.get_mut(&win_id) {
            meta.workspace = target_ws;
            meta.minimized = false;
        }
        self.workspaces[target_ws].order.push(win_id);
        self.relayout_active_workspace();
        let next_focus = self.workspaces[self.active_ws].order.last().cloned();
        self.focus_window(next_focus);
        self.needs_redraw = true;
    }

    pub fn toggle_workspace_layout(&mut self) {
        let ws = &mut self.workspaces[self.active_ws];
        ws.layout = match ws.layout {
            LayoutMode::Tiling => LayoutMode::Floating,
            LayoutMode::Floating => LayoutMode::Tiling,
        };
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

impl XdgShellHandler for KarsaState {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let wl_surf = surface.wl_surface().clone();
        let id = wl_surf.id();
        let window = Window::new_wayland_window(surface);

        let work = self.work_area();
        let offset = (self.workspaces[self.active_ws].order.len() as i32 % 5) * 28;
        let default_w = (work.size.w * 2 / 3).clamp(480, 920);
        let default_h = (work.size.h * 3 / 4).clamp(360, 660);
        let float_geo = Rectangle::new(
            (work.loc.x + 40 + offset, work.loc.y + TITLEBAR_H + 20 + offset).into(),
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

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        let _ = self.popups.track_popup(PopupKind::Xdg(surface));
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
                .unwrap_or_else(|| "Aplikasi Karsa".to_string())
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
delegate_seat!(KarsaState);
delegate_data_device!(KarsaState);
delegate_output!(KarsaState);

pub fn init_workspaces(default_layout: LayoutMode, master_ratio: f32) -> [WorkspaceState; 4] {
    [
        WorkspaceState {
            name: "1:Karsa",
            layout: default_layout,
            order: Vec::new(),
            master_ratio,
        },
        WorkspaceState {
            name: "2:Kode",
            layout: default_layout,
            order: Vec::new(),
            master_ratio,
        },
        WorkspaceState {
            name: "3:Berkas",
            layout: default_layout,
            order: Vec::new(),
            master_ratio,
        },
        WorkspaceState {
            name: "4:Sistem",
            layout: default_layout,
            order: Vec::new(),
            master_ratio,
        },
    ]
}
