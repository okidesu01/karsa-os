use karsa_ui::{rgba_to_bgra_xrgb, Canvas, FontSystem};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData},
    delegate_registry,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    reexports::{
        calloop::{
            generic::Generic,
            timer::{TimeoutAction, Timer},
            EventLoop, Interest, Mode as TriggerMode, PostAction,
        },
        calloop_wayland_source::WaylandSource,
        client::{
            globals::registry_queue_init,
            protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
            Connection, QueueHandle,
        },
    },
    seat::{
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT},
        Capability, SeatHandler, SeatState,
    },
    shell::{
        xdg::{
            window::{Window, WindowConfigure, WindowDecorations, WindowHandler},
            XdgShell,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};
use std::os::fd::{BorrowedFd, RawFd};
use std::time::Duration;

pub use smithay_client_toolkit::seat::keyboard::{Keysym as KarsaKeysym, Modifiers as KarsaModifiers};
pub const MOUSE_LEFT: u32 = BTN_LEFT;
pub const MOUSE_RIGHT: u32 = BTN_RIGHT;
pub const MOUSE_MIDDLE: u32 = BTN_MIDDLE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppAction {
    None,
    Redraw,
    Quit,
}

pub trait KarsaApp {
    fn title(&self) -> String;
    fn app_id(&self) -> String;
    fn initial_size(&self) -> (u32, u32);
    fn on_resize(&mut self, _w: u32, _h: u32) {}
    fn on_key(&mut self, keysym: Keysym, utf8: Option<String>, modifiers: Modifiers) -> AppAction;
    fn on_pointer_move(&mut self, x: f64, y: f64) -> bool;
    fn on_pointer_button(&mut self, x: f64, y: f64, button: u32, pressed: bool) -> AppAction;
    fn on_scroll(&mut self, dx: f64, dy: f64) -> bool;
    fn on_tick(&mut self) -> bool {
        false
    }
    fn extra_fd(&self) -> Option<RawFd> {
        None
    }
    fn on_fd_readable(&mut self) -> AppAction {
        AppAction::None
    }
    fn render(&mut self, canvas: &mut Canvas, fonts: &mut FontSystem);
}

struct ClientRunner {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    pool: SlotPool,
    window: Window,
    width: u32,
    height: u32,
    configured: bool,
    exit: bool,
    dirty: bool,
    kbd_focus: bool,
    modifiers: Modifiers,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    canvas: Canvas,
    fonts: FontSystem,
    app: Box<dyn KarsaApp>,
}

impl ClientRunner {
    fn draw(&mut self, qh: &QueueHandle<Self>) {
        if !self.configured || self.width == 0 || self.height == 0 {
            return;
        }
        self.canvas.resize(self.width, self.height);
        self.app.render(&mut self.canvas, &mut self.fonts);

        let stride = (self.width * 4) as i32;
        let needed = (stride as usize) * (self.height as usize);
        if self.pool.len() < needed {
            let _ = self.pool.resize(needed);
        }
        if let Ok((buffer, slice)) = self.pool.create_buffer(
            self.width as i32,
            self.height as i32,
            stride,
            wl_shm::Format::Xrgb8888,
        ) {
            rgba_to_bgra_xrgb(self.canvas.data(), &mut slice[..needed]);
            let surf = self.window.wl_surface();
            surf.damage_buffer(0, 0, self.width as i32, self.height as i32);
            let _ = buffer.attach_to(surf);
            surf.frame(qh, FrameCallbackData(surf.clone()));
            surf.commit();
        }
        self.dirty = false;
    }
}

pub fn run_karsa_app<A: KarsaApp + 'static>(app: A) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| format!("Gagal terhubung ke Wayland: {e}"))?;
    let (globals, event_queue) =
        registry_queue_init(&conn).map_err(|e| format!("registry_queue_init gagal: {e}"))?;
    let qh = event_queue.handle();

    let registry_state = RegistryState::new(&globals);
    let seat_state = SeatState::new(&globals, &qh);
    let output_state = OutputState::new(&globals, &qh);
    let compositor_state =
        CompositorState::bind(&globals, &qh).map_err(|e| format!("wl_compositor: {e}"))?;
    let xdg_shell = XdgShell::bind(&globals, &qh).map_err(|e| format!("xdg_shell: {e}"))?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| format!("wl_shm: {e}"))?;

    let (init_w, init_h) = app.initial_size();
    let pool = SlotPool::new((init_w * init_h * 4) as usize, &shm)
        .map_err(|e| format!("SlotPool gagal: {e}"))?;

    let surface = compositor_state.create_surface(&qh);
    let window = xdg_shell.create_window(surface, WindowDecorations::RequestServer, &qh);
    window.set_title(app.title());
    window.set_app_id(app.app_id());
    window.set_min_size(Some((320, 220)));
    window.commit();

    let extra_fd = app.extra_fd();

    let mut runner = ClientRunner {
        registry_state,
        seat_state,
        output_state,
        shm,
        pool,
        window,
        width: init_w,
        height: init_h,
        configured: false,
        exit: false,
        dirty: true,
        kbd_focus: false,
        modifiers: Modifiers::default(),
        keyboard: None,
        pointer: None,
        canvas: Canvas::new(init_w, init_h),
        fonts: FontSystem::new(),
        app: Box::new(app),
    };

    let mut event_loop: EventLoop<ClientRunner> =
        EventLoop::try_new().map_err(|e| format!("EventLoop gagal: {e}"))?;
    let loop_handle = event_loop.handle();

    WaylandSource::new(conn.clone(), event_queue)
        .insert(loop_handle.clone())
        .map_err(|e| format!("WaylandSource gagal: {e}"))?;

    if let Some(fd) = extra_fd {
        let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
        let source = Generic::new(borrowed, Interest::READ, TriggerMode::Level);
        let qh_fd = qh.clone();
        loop_handle
            .insert_source(source, move |_, _, state: &mut ClientRunner| {
                match state.app.on_fd_readable() {
                    AppAction::Quit => state.exit = true,
                    AppAction::Redraw => {
                        state.dirty = true;
                        state.draw(&qh_fd);
                    }
                    AppAction::None => {}
                }
                Ok(PostAction::Continue)
            })
            .map_err(|e| format!("Generic fd source gagal: {e}"))?;
    }

    let qh_tick = qh.clone();
    loop_handle
        .insert_source(Timer::from_duration(Duration::from_millis(250)), move |_, _, state: &mut ClientRunner| {
            if state.app.on_tick() || state.dirty {
                state.draw(&qh_tick);
            }
            TimeoutAction::ToDuration(Duration::from_millis(250))
        })
        .map_err(|e| format!("Timer gagal: {e}"))?;

    while !runner.exit {
        event_loop
            .dispatch(Some(Duration::from_millis(50)), &mut runner)
            .map_err(|e| format!("dispatch gagal: {e}"))?;
        if runner.dirty && runner.configured {
            runner.draw(&qh);
        }
        let _ = conn.flush();
    }

    Ok(())
}

impl CompositorHandler for ClientRunner {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: i32,
    ) {
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }

    fn frame(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: u32,
    ) {
        if self.dirty {
            self.draw(qh);
        }
    }

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for ClientRunner {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for ClientRunner {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl SeatHandler for ClientRunner {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            if let Ok(kbd) = self.seat_state.get_keyboard(qh, &seat, None) {
                self.keyboard = Some(kbd);
            }
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            if let Ok(ptr) = self.seat_state.get_pointer(qh, &seat) {
                self.pointer = Some(ptr);
            }
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard {
            if let Some(kbd) = self.keyboard.take() {
                kbd.release();
            }
        }
        if capability == Capability::Pointer {
            if let Some(ptr) = self.pointer.take() {
                ptr.release();
            }
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for ClientRunner {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        self.kbd_focus = true;
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
    ) {
        self.kbd_focus = false;
    }

    fn press_key(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        match self.app.on_key(event.keysym, event.utf8, self.modifiers) {
            AppAction::Quit => self.exit = true,
            AppAction::Redraw => {
                self.dirty = true;
                self.draw(qh);
            }
            AppAction::None => {}
        }
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }

    fn repeat_key(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        match self.app.on_key(event.keysym, event.utf8, self.modifiers) {
            AppAction::Quit => self.exit = true,
            AppAction::Redraw => {
                self.dirty = true;
                self.draw(qh);
            }
            AppAction::None => {}
        }
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        self.modifiers = modifiers;
    }
}

impl PointerHandler for ClientRunner {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        let mut need_redraw = false;
        for ev in events {
            let (x, y) = ev.position;
            match ev.kind {
                PointerEventKind::Motion { .. } | PointerEventKind::Enter { .. } => {
                    if self.app.on_pointer_move(x, y) {
                        need_redraw = true;
                    }
                }
                PointerEventKind::Press { button, .. } => {
                    match self.app.on_pointer_button(x, y, button, true) {
                        AppAction::Quit => self.exit = true,
                        AppAction::Redraw => need_redraw = true,
                        AppAction::None => {}
                    }
                }
                PointerEventKind::Release { button, .. } => {
                    match self.app.on_pointer_button(x, y, button, false) {
                        AppAction::Quit => self.exit = true,
                        AppAction::Redraw => need_redraw = true,
                        AppAction::None => {}
                    }
                }
                PointerEventKind::Axis { horizontal, vertical, .. } => {
                    if self.app.on_scroll(horizontal.absolute, vertical.absolute) {
                        need_redraw = true;
                    }
                }
                _ => {}
            }
        }
        if need_redraw {
            self.dirty = true;
            self.draw(qh);
        }
    }
}

impl WindowHandler for ClientRunner {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &Window,
        configure: WindowConfigure,
        _: u32,
    ) {
        let (init_w, init_h) = self.app.initial_size();
        let w = configure.new_size.0.map(|v| v.get()).unwrap_or(init_w).max(200);
        let h = configure.new_size.1.map(|v| v.get()).unwrap_or(init_h).max(160);
        if w != self.width || h != self.height {
            self.width = w;
            self.height = h;
            self.app.on_resize(w, h);
        }
        self.configured = true;
        self.dirty = true;
        self.draw(qh);
    }
}

impl ProvidesRegistryState for ClientRunner {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }

    registry_handlers![OutputState, SeatState];
}

delegate_registry!(ClientRunner);
smithay_client_toolkit::delegate_dispatch2!(ClientRunner);
