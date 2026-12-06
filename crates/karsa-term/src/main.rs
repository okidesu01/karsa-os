use karsa_client::{run_karsa_app, AppAction, KarsaApp, KarsaKeysym, KarsaModifiers};
use karsa_core::{ConfigWatcher, KarsaConfig};
use karsa_ui::{Canvas, FontKind, FontSystem, Rect};
use std::collections::VecDeque;
use std::ffi::CString;
use std::os::fd::RawFd;
use vte::{Params, Parser, Perform};

const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 10.0;
const FONT_SIZE: f32 = 14.0;
const MAX_SCROLLBACK: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cell {
    ch: char,
    fg: [u8; 4],
    bg: Option<[u8; 4]>,
    bold: bool,
    inverse: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: [236, 242, 252, 255],
            bg: None,
            bold: false,
            inverse: false,
        }
    }
}

fn ansi_color(idx: u8, bold: bool) -> [u8; 4] {
    let idx = if bold && idx < 8 { idx + 8 } else { idx };
    match idx {
        0 => [24, 30, 42, 255],
        1 => [239, 68, 68, 255],
        2 => [34, 197, 94, 255],
        3 => [245, 158, 11, 255],
        4 => [56, 189, 248, 255],
        5 => [192, 132, 252, 255],
        6 => [6, 182, 212, 255],
        7 => [203, 213, 225, 255],
        8 => [100, 116, 139, 255],
        9 => [248, 113, 113, 255],
        10 => [74, 222, 128, 255],
        11 => [251, 191, 36, 255],
        12 => [96, 165, 250, 255],
        13 => [216, 180, 254, 255],
        14 => [34, 211, 238, 255],
        15 => [248, 250, 252, 255],
        16..=231 => {
            let n = idx - 16;
            let r = (n / 36) % 6;
            let g = (n / 6) % 6;
            let b = n % 6;
            let f = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            [f(r), f(g), f(b), 255]
        }
        _ => {
            let g = 8 + (idx - 232) * 10;
            [g, g, g, 255]
        }
    }
}

struct TermGrid {
    cols: usize,
    rows: usize,
    cells: Vec<Vec<Cell>>,
    alt_cells: Vec<Vec<Cell>>,
    in_alt: bool,
    scrollback: VecDeque<Vec<Cell>>,
    scroll_offset: usize,
    cx: usize,
    cy: usize,
    saved_cx: usize,
    saved_cy: usize,
    cur_fg: [u8; 4],
    cur_bg: Option<[u8; 4]>,
    cur_bold: bool,
    cur_inverse: bool,
    default_fg: [u8; 4],
    scroll_top: usize,
    scroll_bottom: usize,
}

impl TermGrid {
    fn new(cols: usize, rows: usize, default_fg: [u8; 4]) -> Self {
        let row = vec![Cell { fg: default_fg, ..Default::default() }; cols];
        Self {
            cols,
            rows,
            cells: vec![row.clone(); rows],
            alt_cells: vec![row; rows],
            in_alt: false,
            scrollback: VecDeque::with_capacity(MAX_SCROLLBACK),
            scroll_offset: 0,
            cx: 0,
            cy: 0,
            saved_cx: 0,
            saved_cy: 0,
            cur_fg: default_fg,
            cur_bg: None,
            cur_bold: false,
            cur_inverse: false,
            default_fg,
            scroll_top: 0,
            scroll_bottom: rows.saturating_sub(1),
        }
    }

    fn blank_cell(&self) -> Cell {
        Cell {
            ch: ' ',
            fg: self.default_fg,
            bg: None,
            bold: false,
            inverse: false,
        }
    }

    fn resize(&mut self, new_cols: usize, new_rows: usize) {
        let new_cols = new_cols.max(20);
        let new_rows = new_rows.max(6);
        let blank = self.blank_cell();
        for grid in [&mut self.cells, &mut self.alt_cells] {
            for r in grid.iter_mut() {
                r.resize(new_cols, blank);
            }
            while grid.len() < new_rows {
                grid.push(vec![blank; new_cols]);
            }
            while grid.len() > new_rows {
                grid.remove(0);
            }
        }
        self.cols = new_cols;
        self.rows = new_rows;
        self.cx = self.cx.min(new_cols - 1);
        self.cy = self.cy.min(new_rows - 1);
        self.scroll_top = 0;
        self.scroll_bottom = new_rows - 1;
    }

    fn active_mut(&mut self) -> &mut Vec<Vec<Cell>> {
        if self.in_alt {
            &mut self.alt_cells
        } else {
            &mut self.cells
        }
    }

    fn scroll_up(&mut self, count: usize) {
        let top = self.scroll_top.min(self.rows.saturating_sub(1));
        let bot = self.scroll_bottom.min(self.rows.saturating_sub(1));
        if top >= bot {
            return;
        }
        let blank = vec![self.blank_cell(); self.cols];
        for _ in 0..count {
            let removed = {
                let g = self.active_mut();
                let rem = g.remove(top);
                g.insert(bot, blank.clone());
                rem
            };
            if !self.in_alt && top == 0 {
                if self.scrollback.len() >= MAX_SCROLLBACK {
                    self.scrollback.pop_front();
                }
                self.scrollback.push_back(removed);
            }
        }
    }

    fn scroll_down(&mut self, count: usize) {
        let top = self.scroll_top.min(self.rows.saturating_sub(1));
        let bot = self.scroll_bottom.min(self.rows.saturating_sub(1));
        if top >= bot {
            return;
        }
        let blank = vec![self.blank_cell(); self.cols];
        let g = self.active_mut();
        for _ in 0..count {
            g.remove(bot);
            g.insert(top, blank.clone());
        }
    }

    fn newline(&mut self) {
        if self.cy >= self.scroll_bottom {
            self.scroll_up(1);
        } else if self.cy + 1 < self.rows {
            self.cy += 1;
        }
    }

    fn put_char(&mut self, c: char) {
        if self.cx >= self.cols {
            self.cx = 0;
            self.newline();
        }
        let cell = Cell {
            ch: c,
            fg: self.cur_fg,
            bg: self.cur_bg,
            bold: self.cur_bold,
            inverse: self.cur_inverse,
        };
        let cy = self.cy;
        let cx = self.cx;
        if let Some(row) = self.active_mut().get_mut(cy) {
            if let Some(slot) = row.get_mut(cx) {
                *slot = cell;
            }
        }
        self.cx += 1;
        self.scroll_offset = 0;
    }
}

impl Perform for TermGrid {
    fn print(&mut self, c: char) {
        self.put_char(c);
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            b'\r' => self.cx = 0,
            b'\n' | 0x0b | 0x0c => self.newline(),
            0x08 => self.cx = self.cx.saturating_sub(1),
            b'\t' => {
                let next = ((self.cx / 8) + 1) * 8;
                self.cx = next.min(self.cols.saturating_sub(1));
            }
            _ => {}
        }
    }

    fn hook(&mut self, _: &Params, _: &[u8], _: bool, _: char) {}
    fn put(&mut self, _: u8) {}
    fn unhook(&mut self) {}
    fn osc_dispatch(&mut self, _: &[&[u8]], _: bool) {}
    fn esc_dispatch(&mut self, _: &[u8], _: bool, byte: u8) {
        match byte {
            b'7' => {
                self.saved_cx = self.cx;
                self.saved_cy = self.cy;
            }
            b'8' => {
                self.cx = self.saved_cx.min(self.cols.saturating_sub(1));
                self.cy = self.saved_cy.min(self.rows.saturating_sub(1));
            }
            b'M' => {
                if self.cy <= self.scroll_top {
                    self.scroll_down(1);
                } else {
                    self.cy = self.cy.saturating_sub(1);
                }
            }
            b'c' => {
                let fg = self.default_fg;
                *self = TermGrid::new(self.cols, self.rows, fg);
            }
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], _ignore: bool, action: char) {
        let p = |idx: usize, def: usize| -> usize {
            params
                .iter()
                .nth(idx)
                .and_then(|s| s.first().copied())
                .map(|v| if v == 0 { def } else { v as usize })
                .unwrap_or(def)
        };
        let p_zero = |idx: usize| -> usize {
            params
                .iter()
                .nth(idx)
                .and_then(|s| s.first().copied())
                .map(|v| v as usize)
                .unwrap_or(0)
        };

        if intermediates == [b'?'] {
            for sub in params.iter() {
                if let Some(&mode) = sub.first() {
                    if mode == 1049 || mode == 47 || mode == 1047 {
                        if action == 'h' && !self.in_alt {
                            self.in_alt = true;
                            let blank = self.blank_cell();
                            for r in &mut self.alt_cells {
                                r.fill(blank);
                            }
                            self.cx = 0;
                            self.cy = 0;
                        } else if action == 'l' && self.in_alt {
                            self.in_alt = false;
                        }
                    }
                }
            }
            return;
        }

        match action {
            'A' => self.cy = self.cy.saturating_sub(p(0, 1)),
            'B' | 'e' => self.cy = (self.cy + p(0, 1)).min(self.rows.saturating_sub(1)),
            'C' | 'a' => self.cx = (self.cx + p(0, 1)).min(self.cols.saturating_sub(1)),
            'D' => self.cx = self.cx.saturating_sub(p(0, 1)),
            'E' => {
                self.cy = (self.cy + p(0, 1)).min(self.rows.saturating_sub(1));
                self.cx = 0;
            }
            'F' => {
                self.cy = self.cy.saturating_sub(p(0, 1));
                self.cx = 0;
            }
            'G' | '`' => self.cx = p(0, 1).saturating_sub(1).min(self.cols.saturating_sub(1)),
            'd' => self.cy = p(0, 1).saturating_sub(1).min(self.rows.saturating_sub(1)),
            'H' | 'f' => {
                let r = p(0, 1).saturating_sub(1);
                let c = p(1, 1).saturating_sub(1);
                self.cy = r.min(self.rows.saturating_sub(1));
                self.cx = c.min(self.cols.saturating_sub(1));
            }
            'J' => {
                let mode = p_zero(0);
                let blank = self.blank_cell();
                let cy = self.cy;
                let cx = self.cx;
                let cols = self.cols;
                let rows = self.rows;
                let g = self.active_mut();
                match mode {
                    0 => {
                        if let Some(row) = g.get_mut(cy) {
                            for x in cx.min(cols)..cols {
                                row[x] = blank;
                            }
                        }
                        for y in (cy + 1)..rows {
                            g[y].fill(blank);
                        }
                    }
                    1 => {
                        for y in 0..cy.min(rows) {
                            g[y].fill(blank);
                        }
                        if let Some(row) = g.get_mut(cy) {
                            for x in 0..=cx.min(cols.saturating_sub(1)) {
                                row[x] = blank;
                            }
                        }
                    }
                    2 | 3 => {
                        for row in g.iter_mut() {
                            row.fill(blank);
                        }
                    }
                    _ => {}
                }
            }
            'K' => {
                let mode = p_zero(0);
                let blank = self.blank_cell();
                let cy = self.cy;
                let cx = self.cx;
                let cols = self.cols;
                if let Some(row) = self.active_mut().get_mut(cy) {
                    match mode {
                        0 => {
                            for x in cx.min(cols)..cols {
                                row[x] = blank;
                            }
                        }
                        1 => {
                            for x in 0..=cx.min(cols.saturating_sub(1)) {
                                row[x] = blank;
                            }
                        }
                        2 => row.fill(blank),
                        _ => {}
                    }
                }
            }
            'L' => {
                let n = p(0, 1);
                let cy = self.cy;
                let bot = self.scroll_bottom.min(self.rows.saturating_sub(1));
                let blank = vec![self.blank_cell(); self.cols];
                let g = self.active_mut();
                for _ in 0..n {
                    if cy <= bot {
                        g.remove(bot);
                        g.insert(cy, blank.clone());
                    }
                }
            }
            'M' => {
                let n = p(0, 1);
                let cy = self.cy;
                let bot = self.scroll_bottom.min(self.rows.saturating_sub(1));
                let blank = vec![self.blank_cell(); self.cols];
                let g = self.active_mut();
                for _ in 0..n {
                    if cy <= bot {
                        g.remove(cy);
                        g.insert(bot, blank.clone());
                    }
                }
            }
            'P' => {
                let n = p(0, 1);
                let cy = self.cy;
                let cx = self.cx;
                let blank = self.blank_cell();
                if let Some(row) = self.active_mut().get_mut(cy) {
                    for _ in 0..n {
                        if cx < row.len() {
                            row.remove(cx);
                            row.push(blank);
                        }
                    }
                }
            }
            '@' => {
                let n = p(0, 1);
                let cy = self.cy;
                let cx = self.cx;
                let blank = self.blank_cell();
                if let Some(row) = self.active_mut().get_mut(cy) {
                    for _ in 0..n {
                        if cx < row.len() {
                            row.pop();
                            row.insert(cx, blank);
                        }
                    }
                }
            }
            'S' => self.scroll_up(p(0, 1)),
            'T' => self.scroll_down(p(0, 1)),
            'r' => {
                let top = p(0, 1).saturating_sub(1);
                let bot = p(1, self.rows).saturating_sub(1).min(self.rows.saturating_sub(1));
                if top < bot {
                    self.scroll_top = top;
                    self.scroll_bottom = bot;
                }
                self.cx = 0;
                self.cy = 0;
            }
            'm' => {
                let mut iter = params.iter();
                if params.is_empty() {
                    self.cur_fg = self.default_fg;
                    self.cur_bg = None;
                    self.cur_bold = false;
                    self.cur_inverse = false;
                    return;
                }
                while let Some(sub) = iter.next() {
                    let code = sub.first().copied().unwrap_or(0);
                    match code {
                        0 => {
                            self.cur_fg = self.default_fg;
                            self.cur_bg = None;
                            self.cur_bold = false;
                            self.cur_inverse = false;
                        }
                        1 => self.cur_bold = true,
                        7 => self.cur_inverse = true,
                        22 => self.cur_bold = false,
                        27 => self.cur_inverse = false,
                        30..=37 => self.cur_fg = ansi_color((code - 30) as u8, self.cur_bold),
                        39 => self.cur_fg = self.default_fg,
                        40..=47 => self.cur_bg = Some(ansi_color((code - 40) as u8, false)),
                        49 => self.cur_bg = None,
                        90..=97 => self.cur_fg = ansi_color((code - 90 + 8) as u8, false),
                        100..=107 => self.cur_bg = Some(ansi_color((code - 100 + 8) as u8, false)),
                        38 | 48 => {
                            let is_fg = code == 38;
                            if let Some(kind_p) = iter.next() {
                                let kind = kind_p.first().copied().unwrap_or(0);
                                if kind == 5 {
                                    if let Some(idx_p) = iter.next() {
                                        let col = ansi_color(idx_p.first().copied().unwrap_or(7) as u8, false);
                                        if is_fg {
                                            self.cur_fg = col;
                                        } else {
                                            self.cur_bg = Some(col);
                                        }
                                    }
                                } else if kind == 2 {
                                    let r = iter.next().and_then(|s| s.first().copied()).unwrap_or(0) as u8;
                                    let g = iter.next().and_then(|s| s.first().copied()).unwrap_or(0) as u8;
                                    let b = iter.next().and_then(|s| s.first().copied()).unwrap_or(0) as u8;
                                    if is_fg {
                                        self.cur_fg = [r, g, b, 255];
                                    } else {
                                        self.cur_bg = Some([r, g, b, 255]);
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

struct KarsaTermApp {
    master_fd: RawFd,
    child_pid: libc::pid_t,
    parser: Parser,
    grid: TermGrid,
    config: KarsaConfig,
    watcher: ConfigWatcher,
    cell_w: f32,
    cell_h: f32,
    win_w: u32,
    win_h: u32,
    blink_on: bool,
}

impl KarsaTermApp {
    fn new(cwd: Option<String>, exec_cmd: Vec<String>) -> Result<Self, String> {
        let mut master: libc::c_int = 0;
        let mut slave: libc::c_int = 0;
        let mut ws = libc::winsize {
            ws_row: 24,
            ws_col: 80,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        unsafe {
            if libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut ws,
            ) != 0
            {
                return Err("openpty gagal".to_string());
            }
        }

        let pid = unsafe { libc::fork() };
        if pid < 0 {
            return Err("fork gagal".to_string());
        }
        if pid == 0 {
            unsafe {
                libc::close(master);
                libc::setsid();
                libc::ioctl(slave, libc::TIOCSCTTY as _, 0);
                libc::dup2(slave, 0);
                libc::dup2(slave, 1);
                libc::dup2(slave, 2);
                if slave > 2 {
                    libc::close(slave);
                }
            }
            if let Some(dir) = cwd {
                let _ = std::env::set_current_dir(dir);
            }
            std::env::set_var("TERM", "xterm-256color");
            std::env::set_var("COLORTERM", "truecolor");

            let prog = if exec_cmd.is_empty() {
                std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string())
            } else {
                exec_cmd[0].clone()
            };
            let c_prog = CString::new(prog.as_str()).unwrap();
            let mut c_args: Vec<CString> = Vec::new();
            c_args.push(c_prog.clone());
            if exec_cmd.len() > 1 {
                for a in &exec_cmd[1..] {
                    c_args.push(CString::new(a.as_str()).unwrap());
                }
            }
            let ptrs: Vec<*const libc::c_char> = c_args
                .iter()
                .map(|s| s.as_ptr())
                .chain(std::iter::once(std::ptr::null()))
                .collect();
            unsafe {
                libc::execvp(c_prog.as_ptr(), ptrs.as_ptr());
                libc::_exit(127);
            }
        }

        unsafe {
            libc::close(slave);
            let flags = libc::fcntl(master, libc::F_GETFL);
            libc::fcntl(master, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }

        let config = KarsaConfig::load();
        let pal = config.palette();
        let mut fonts = FontSystem::new();
        let (cell_w, cell_h) = fonts.mono_advance(FONT_SIZE);

        Ok(Self {
            master_fd: master,
            child_pid: pid,
            parser: Parser::new(),
            grid: TermGrid::new(80, 24, pal.fg_primary),
            config,
            watcher: ConfigWatcher::new(),
            cell_w,
            cell_h,
            win_w: 800,
            win_h: 520,
            blink_on: true,
        })
    }

    fn write_pty(&self, bytes: &[u8]) {
        let mut sent = 0;
        while sent < bytes.len() {
            let n = unsafe {
                libc::write(
                    self.master_fd,
                    bytes[sent..].as_ptr() as *const libc::c_void,
                    bytes.len() - sent,
                )
            };
            if n > 0 {
                sent += n as usize;
            } else {
                break;
            }
        }
    }

    fn sync_pty_winsize(&mut self, w: u32, h: u32) {
        self.win_w = w;
        self.win_h = h;
        let cols = (((w as f32) - PAD_X * 2.0) / self.cell_w).floor().max(20.0) as usize;
        let rows = (((h as f32) - PAD_Y * 2.0) / self.cell_h).floor().max(6.0) as usize;
        if cols != self.grid.cols || rows != self.grid.rows {
            self.grid.resize(cols, rows);
            let ws = libc::winsize {
                ws_row: rows as u16,
                ws_col: cols as u16,
                ws_xpixel: w as u16,
                ws_ypixel: h as u16,
            };
            unsafe {
                libc::ioctl(self.master_fd, libc::TIOCSWINSZ as _, &ws);
            }
        }
    }
}

impl Drop for KarsaTermApp {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.master_fd);
            libc::kill(self.child_pid, libc::SIGHUP);
        }
    }
}

impl KarsaApp for KarsaTermApp {
    fn title(&self) -> String {
        "Karsa Terminal".to_string()
    }

    fn app_id(&self) -> String {
        "karsa-term".to_string()
    }

    fn initial_size(&self) -> (u32, u32) {
        (820, 520)
    }

    fn on_resize(&mut self, w: u32, h: u32) {
        self.sync_pty_winsize(w, h);
    }

    fn extra_fd(&self) -> Option<RawFd> {
        Some(self.master_fd)
    }

    fn on_fd_readable(&mut self) -> AppAction {
        let mut buf = [0u8; 8192];
        let mut got_any = false;
        loop {
            let n = unsafe {
                libc::read(
                    self.master_fd,
                    buf.as_mut_ptr() as *mut libc::c_void,
                    buf.len(),
                )
            };
            if n > 0 {
                got_any = true;
                self.parser.advance(&mut self.grid, &buf[..n as usize]);
            } else if n == 0 {
                return AppAction::Quit;
            } else {
                let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                if err == libc::EAGAIN || err == libc::EWOULDBLOCK {
                    break;
                }
                return AppAction::Quit;
            }
        }
        if got_any {
            AppAction::Redraw
        } else {
            AppAction::None
        }
    }

    fn on_key(&mut self, keysym: KarsaKeysym, utf8: Option<String>, mods: KarsaModifiers) -> AppAction {
        self.grid.scroll_offset = 0;

        if mods.shift && keysym == KarsaKeysym::Page_Up {
            self.grid.scroll_offset = (self.grid.scroll_offset + 5).min(self.grid.scrollback.len());
            return AppAction::Redraw;
        }
        if mods.shift && keysym == KarsaKeysym::Page_Down {
            self.grid.scroll_offset = self.grid.scroll_offset.saturating_sub(5);
            return AppAction::Redraw;
        }

        let seq: Option<&[u8]> = match keysym {
            KarsaKeysym::Return | KarsaKeysym::KP_Enter => Some(b"\r"),
            KarsaKeysym::BackSpace => Some(b"\x7f"),
            KarsaKeysym::Tab => Some(b"\t"),
            KarsaKeysym::Escape => Some(b"\x1b"),
            KarsaKeysym::Up => Some(b"\x1b[A"),
            KarsaKeysym::Down => Some(b"\x1b[B"),
            KarsaKeysym::Right => Some(b"\x1b[C"),
            KarsaKeysym::Left => Some(b"\x1b[D"),
            KarsaKeysym::Home => Some(b"\x1b[H"),
            KarsaKeysym::End => Some(b"\x1b[F"),
            KarsaKeysym::Delete => Some(b"\x1b[3~"),
            KarsaKeysym::Page_Up => Some(b"\x1b[5~"),
            KarsaKeysym::Page_Down => Some(b"\x1b[6~"),
            _ => None,
        };

        if let Some(bytes) = seq {
            self.write_pty(bytes);
            return AppAction::Redraw;
        }

        if mods.ctrl {
            if let Some(ch) = keysym.key_char() {
                let lower = ch.to_ascii_lowercase();
                if lower.is_ascii_lowercase() {
                    let ctrl_byte = (lower as u8) - b'a' + 1;
                    self.write_pty(&[ctrl_byte]);
                    return AppAction::Redraw;
                }
            }
        }

        if let Some(text) = utf8 {
            if !text.is_empty() {
                self.write_pty(text.as_bytes());
                return AppAction::Redraw;
            }
        }
        AppAction::None
    }

    fn on_pointer_move(&mut self, _x: f64, _y: f64) -> bool {
        false
    }

    fn on_pointer_button(&mut self, _x: f64, _y: f64, _button: u32, _pressed: bool) -> AppAction {
        AppAction::None
    }

    fn on_scroll(&mut self, _dx: f64, dy: f64) -> bool {
        if dy < 0.0 {
            self.grid.scroll_offset = (self.grid.scroll_offset + 3).min(self.grid.scrollback.len());
            true
        } else if dy > 0.0 {
            self.grid.scroll_offset = self.grid.scroll_offset.saturating_sub(3);
            true
        } else {
            false
        }
    }

    fn on_tick(&mut self) -> bool {
        self.blink_on = !self.blink_on;
        if let Some(new_cfg) = self.watcher.poll() {
            self.config = new_cfg;
            self.grid.default_fg = self.config.palette().fg_primary;
        }
        true
    }

    fn render(&mut self, canvas: &mut Canvas, fonts: &mut FontSystem) {
        let pal = self.config.palette();
        canvas.clear(pal.bg_base);

        let sb_len = self.grid.scrollback.len();
        let active_rows = if self.grid.in_alt {
            &self.grid.alt_cells
        } else {
            &self.grid.cells
        };
        let off = if self.grid.in_alt { 0 } else { self.grid.scroll_offset.min(sb_len) };

        let mut buf_s = [0u8; 4];
        for r in 0..self.grid.rows {
            let row_slice: &[Cell] = if off > 0 {
                let total_idx = sb_len - off + r;
                if total_idx < sb_len {
                    &self.grid.scrollback[total_idx]
                } else {
                    &active_rows[total_idx - sb_len]
                }
            } else {
                &active_rows[r]
            };

            let py = PAD_Y + (r as f32) * self.cell_h;
            for (c, cell) in row_slice.iter().enumerate().take(self.grid.cols) {
                let px = PAD_X + (c as f32) * self.cell_w;
                let is_cursor = off == 0 && r == self.grid.cy && c == self.grid.cx && self.blink_on;

                let (fg, bg) = if is_cursor {
                    (pal.bg_base, Some(pal.accent_glow))
                } else if cell.inverse {
                    (pal.bg_base, Some(cell.fg))
                } else {
                    (cell.fg, cell.bg)
                };

                if let Some(bg_col) = bg {
                    canvas.fill_rect(Rect::new(px, py, self.cell_w + 0.6, self.cell_h), bg_col);
                }

                if cell.ch != ' ' {
                    let s = cell.ch.encode_utf8(&mut buf_s);
                    canvas.draw_text(fonts, s, px, py, FONT_SIZE, FontKind::Mono, fg);
                }
            }
        }

        if off > 0 {
            let badge = format!("SCROLL +{off}");
            let bw = fonts.measure_text(&badge, 11.0, FontKind::Bold) + 14.0;
            let br = Rect::new(canvas.width() as f32 - bw - 10.0, 8.0, bw, 22.0);
            canvas.fill_rounded_rect(br, 6.0, pal.accent);
            canvas.draw_text(fonts, &badge, br.x + 7.0, br.y + 4.0, 11.0, FontKind::Bold, pal.bg_base);
        }
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let mut args = std::env::args().skip(1);
    let mut cwd = None;
    let mut exec_cmd = Vec::new();
    while let Some(arg) = args.next() {
        if arg == "--cwd" {
            cwd = args.next();
        } else if arg == "-e" {
            exec_cmd.extend(args);
            break;
        }
    }
    match KarsaTermApp::new(cwd, exec_cmd) {
        Ok(app) => {
            if let Err(e) = run_karsa_app(app) {
                log::error!("karsa-term error: {e}");
            }
        }
        Err(e) => log::error!("karsa-term gagal start: {e}"),
    }
}
