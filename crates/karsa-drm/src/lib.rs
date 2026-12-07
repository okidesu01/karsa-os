use drm::buffer::{Buffer, DrmFourcc};
use drm::control::dumbbuffer::DumbBuffer;
use drm::control::{connector, crtc, framebuffer, ClipRect, Device as ControlDevice, Mode};
use drm::Device as BasicDevice;
use std::fs::{self, File, OpenOptions};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};

pub struct DrmCard(OwnedFd);

impl DrmCard {
    pub fn open_path(path: &str) -> std::io::Result<Self> {
        let file: File = OpenOptions::new().read(true).write(true).open(path)?;
        Ok(Self(OwnedFd::from(file)))
    }

    pub fn from_raw_fd(fd: i32) -> Self {
        unsafe { Self(OwnedFd::from_raw_fd(fd)) }
    }

    pub fn into_owned_fd(self) -> OwnedFd {
        self.0
    }
}

impl AsFd for DrmCard {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl BasicDevice for DrmCard {}
impl ControlDevice for DrmCard {}

struct BufferSlot {
    dumb: DumbBuffer,
    fb: framebuffer::Handle,
}

pub struct DrmOutputScanout {
    card: DrmCard,
    connector: connector::Handle,
    crtc: crtc::Handle,
    mode: Mode,
    width: u32,
    height: u32,
    preferred_res: String,
    slots: [BufferSlot; 2],
    front_idx: usize,
    needs_modeset: bool,
}

impl DrmOutputScanout {
    pub fn open_primary() -> Result<Self, String> {
        for idx in 0..4 {
            let path = format!("/dev/dri/card{idx}");
            if let Ok(card) = DrmCard::open_path(&path) {
                if let Ok(out) = Self::from_card(card) {
                    return Ok(out);
                }
            }
        }
        Err("Tidak menemukan DRM/KMS output yang terhubung (/dev/dri/card0..3)".to_string())
    }

    pub fn from_owned_fd(fd: OwnedFd) -> Result<Self, String> {
        Self::from_card(DrmCard(fd))
    }

    pub fn from_card(card: DrmCard) -> Result<Self, String> {
        let _ = BasicDevice::acquire_master_lock(&card);
        let (connector, crtc, mode, conn_label, mode_list) = pick_output(&card, "auto")?;
        let (w, h) = mode.size();
        let width = w as u32;
        let height = h as u32;
        let slot0 = alloc_slot(&card, width, height)?;
        let slot1 = alloc_slot(&card, width, height)?;
        export_display_info(&conn_label, width, height, &mode_list);
        Ok(Self {
            card,
            connector,
            crtc,
            mode,
            width,
            height,
            preferred_res: "auto".to_string(),
            slots: [slot0, slot1],
            front_idx: 0,
            needs_modeset: true,
        })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn raw_fd(&self) -> i32 {
        self.card.as_fd().as_raw_fd()
    }

    pub fn set_preferred_resolution(&mut self, pref: &str) -> Option<(u32, u32)> {
        let clean = pref.trim();
        if clean == self.preferred_res {
            return None;
        }
        self.preferred_res = clean.to_string();
        self.reprobe_internal(true)
    }

    pub fn present_rgba(&mut self, rgba_pixels: &[u8]) -> Result<(), String> {
        let back_idx = 1 - self.front_idx;
        let w = self.width as usize;
        let h = self.height as usize;
        if rgba_pixels.len() < w * h * 4 {
            return Err("Buffer RGBA lebih kecil dari ukuran layar".to_string());
        }

        let fb = self.slots[back_idx].fb;
        let pitch = self.slots[back_idx].dumb.pitch() as usize;
        {
            let mut mapping = self
                .card
                .map_dumb_buffer(&mut self.slots[back_idx].dumb)
                .map_err(|e| format!("map_dumb_buffer gagal: {e}"))?;
            let dst = mapping.as_mut();
            let row_bytes = w * 4;
            for y in 0..h {
                let s_off = y * row_bytes;
                let d_off = y * pitch;
                let src_row = &rgba_pixels[s_off..s_off + row_bytes];
                let dst_row = &mut dst[d_off..d_off + row_bytes];
                for (s, d) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                    d[0] = s[2];
                    d[1] = s[1];
                    d[2] = s[0];
                    d[3] = 255;
                }
            }
        }

        self.commit_fb(fb, back_idx)
    }

    pub fn present_bgra(
        &mut self,
        bgra_pixels: &[u8],
        src_stride_bytes: usize,
    ) -> Result<(), String> {
        let back_idx = 1 - self.front_idx;
        let w = self.width as usize;
        let h = self.height as usize;
        let row_bytes = w * 4;
        if src_stride_bytes < row_bytes || bgra_pixels.len() < src_stride_bytes * h {
            return Err("Buffer BGRA tidak mencukupi".to_string());
        }

        let fb = self.slots[back_idx].fb;
        let pitch = self.slots[back_idx].dumb.pitch() as usize;
        {
            let mut mapping = self
                .card
                .map_dumb_buffer(&mut self.slots[back_idx].dumb)
                .map_err(|e| format!("map_dumb_buffer gagal: {e}"))?;
            let dst = mapping.as_mut();
            for y in 0..h {
                let s_off = y * src_stride_bytes;
                let d_off = y * pitch;
                dst[d_off..d_off + row_bytes]
                    .copy_from_slice(&bgra_pixels[s_off..s_off + row_bytes]);
            }
        }

        self.commit_fb(fb, back_idx)
    }

    fn commit_fb(&mut self, fb: framebuffer::Handle, back_idx: usize) -> Result<(), String> {
        if self.needs_modeset {
            self.card
                .set_crtc(
                    self.crtc,
                    Some(fb),
                    (0, 0),
                    &[self.connector],
                    Some(self.mode),
                )
                .map_err(|e| format!("set_crtc awal gagal: {e}"))?;
            self.needs_modeset = false;
        } else if let Err(e) = self.card.set_crtc(
            self.crtc,
            Some(fb),
            (0, 0),
            &[self.connector],
            Some(self.mode),
        ) {
            log::warn!("set_crtc swap gagal: {e}");
        }

        // CRITICAL for VMware vmwgfx: notify hypervisor that dumb framebuffer changed
        let clips = [ClipRect::new(0, 0, self.width as u16, self.height as u16)];
        let _ = self.card.dirty_framebuffer(fb, &clips);
        self.front_idx = back_idx;
        Ok(())
    }

    pub fn reprobe_if_changed(&mut self) -> Option<(u32, u32)> {
        self.reprobe_internal(false)
    }

    fn reprobe_internal(&mut self, force_check: bool) -> Option<(u32, u32)> {
        let Ok((conn, crtc, mode, conn_label, mode_list)) =
            pick_output(&self.card, &self.preferred_res)
        else {
            return None;
        };
        let (w, h) = mode.size();
        let new_w = w as u32;
        let new_h = h as u32;
        if !force_check
            && conn == self.connector
            && crtc == self.crtc
            && new_w == self.width
            && new_h == self.height
        {
            return None;
        }
        if conn == self.connector
            && crtc == self.crtc
            && new_w == self.width
            && new_h == self.height
        {
            export_display_info(&conn_label, new_w, new_h, &mode_list);
            return None;
        }
        let Ok(slot0) = alloc_slot(&self.card, new_w, new_h) else {
            return None;
        };
        let Ok(slot1) = alloc_slot(&self.card, new_w, new_h) else {
            let _ = self.card.destroy_framebuffer(slot0.fb);
            let _ = self.card.destroy_dumb_buffer(slot0.dumb);
            return None;
        };

        let old_slots = std::mem::replace(&mut self.slots, [slot0, slot1]);
        for s in old_slots {
            let _ = self.card.destroy_framebuffer(s.fb);
            let _ = self.card.destroy_dumb_buffer(s.dumb);
        }
        self.connector = conn;
        self.crtc = crtc;
        self.mode = mode;
        self.width = new_w;
        self.height = new_h;
        self.front_idx = 0;
        self.needs_modeset = true;
        export_display_info(&conn_label, new_w, new_h, &mode_list);
        Some((new_w, new_h))
    }

    pub fn release_master(self) {
        for s in self.slots {
            let _ = self.card.destroy_framebuffer(s.fb);
            let _ = self.card.destroy_dumb_buffer(s.dumb);
        }
        let _ = BasicDevice::release_master_lock(&self.card);
    }
}

fn export_display_info(conn_label: &str, w: u32, h: u32, modes: &[String]) {
    let body = format!(
        "connector={conn_label}\ncurrent={w}x{h}\nmodes={}\n",
        modes.join(",")
    );
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") {
        if !rt.is_empty() {
            let _ = fs::write(format!("{rt}/karsa-displays.txt"), &body);
        }
    }
    let _ = fs::write("/tmp/karsa-displays.txt", body);
}

fn alloc_slot(card: &DrmCard, width: u32, height: u32) -> Result<BufferSlot, String> {
    let dumb = card
        .create_dumb_buffer((width, height), DrmFourcc::Xrgb8888, 32)
        .map_err(|e| format!("create_dumb_buffer gagal ({width}x{height}): {e}"))?;
    let fb = card
        .add_framebuffer(&dumb, 24, 32)
        .map_err(|e| format!("add_framebuffer gagal: {e}"))?;
    Ok(BufferSlot { dumb, fb })
}

fn pick_output(
    card: &DrmCard,
    pref: &str,
) -> Result<(connector::Handle, crtc::Handle, Mode, String, Vec<String>), String> {
    let res = card
        .resource_handles()
        .map_err(|e| format!("resource_handles gagal: {e}"))?;

    for &conn_h in res.connectors() {
        let Ok(info) = card.get_connector(conn_h, true) else {
            continue;
        };
        if info.state() != connector::State::Connected || info.modes().is_empty() {
            continue;
        }
        let conn_label = format!("{:?}-{}", info.interface(), info.interface_id());
        let mut mode_list = Vec::new();
        for m in info.modes() {
            let (mw, mh) = m.size();
            let s = format!("{mw}x{mh}");
            if !mode_list.iter().any(|x| x == &s) {
                mode_list.push(s);
            }
        }
        let mode = select_mode(info.modes(), pref);
        let crtc_h =
            find_crtc(card, &res, &info).ok_or_else(|| "CRTC tidak tersedia".to_string())?;
        return Ok((conn_h, crtc_h, mode, conn_label, mode_list));
    }

    Err("Tidak ada konektor DRM yang terhubung".to_string())
}

fn parse_wh(pref: &str) -> Option<(u16, u16)> {
    let (ws, hs) = pref.split_once('x')?;
    let w = ws.trim().parse::<u16>().ok()?;
    let h = hs.trim().parse::<u16>().ok()?;
    Some((w, h))
}

fn select_mode(modes: &[Mode], pref: &str) -> Mode {
    if pref != "auto" {
        if let Some(target_wh) = parse_wh(pref) {
            if let Some(m) = modes.iter().find(|m| m.size() == target_wh) {
                return *m;
            }
        }
    }
    if let Some(pref_m) = modes
        .iter()
        .find(|m| m.mode_type().contains(drm::control::ModeTypeFlags::PREFERRED))
    {
        return *pref_m;
    }
    if let Some(m1280) = modes
        .iter()
        .find(|m| m.size() == (1280, 800) || m.size() == (1280, 720))
    {
        return *m1280;
    }
    modes
        .iter()
        .filter(|m| m.size().0 <= 1920 && m.size().1 <= 1200)
        .max_by_key(|m| (m.size().0 as u32) * (m.size().1 as u32))
        .copied()
        .unwrap_or(modes[0])
}

fn find_crtc(
    card: &DrmCard,
    res: &drm::control::ResourceHandles,
    conn: &connector::Info,
) -> Option<crtc::Handle> {
    if let Some(enc_h) = conn.current_encoder() {
        if let Ok(enc) = card.get_encoder(enc_h) {
            if let Some(c) = enc.crtc() {
                return Some(c);
            }
        }
    }
    for &enc_h in conn.encoders() {
        if let Ok(enc) = card.get_encoder(enc_h) {
            for c in res.filter_crtcs(enc.possible_crtcs()) {
                return Some(c);
            }
        }
    }
    res.crtcs().first().copied()
}
