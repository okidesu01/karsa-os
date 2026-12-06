# KarsaOS 1.0 ("Nusantara")

Distro Linux pribadi berbasis **Debian 12 (Bookworm)** dengan **KarsaDE**, sebuah Desktop Environment Wayland lengkap yang ditulis dari nol menggunakan **Rust**.

## Arsitektur Sistem

- **Basis OS**: Debian 12 Bookworm (`amd64`), `systemd`, `seatd`, `open-vm-tools`, `NetworkManager`, kernel `linux-image-amd64` + `vmwgfx`.
- **Komponen KarsaDE (100% Rust)**:
  - `karsa-core`: Konfigurasi live (`~/.config/karsa/theme.toml`), 4 preset tema, dan telemetri CPU/RAM/VM.
  - `karsa-ui`: Toolkit grafis 2D vektor dari nol (`tiny-skia` + `fontdue` + ikon vektor bawaan).
  - `karsa-drm`: Scanout DRM/KMS *double-buffered* Dumb Buffer dengan `dirty_framebuffer` khusus kestabilan `vmwgfx` di VMware.
  - `karsa-dm`: Display Manager / Layar Login grafis dengan autentikasi `/etc/shadow` (`libcrypt`) dan transisi sesi `seatd` yang bersih.
  - `karsa-compositor`: Wayland compositor (`Smithay 0.7` + `PixmanRenderer` + `LibSeatSession` + `libinput`) dengan Hybrid Tiling/Floating WM, 4 workspace, Top Bar, Floating Dock, dan **Karsa Command Center**.
  - `karsa-term`: Emulator terminal PTY berbasis `vte` dengan *scrollback* 2000 baris dan warna 24-bit.
  - `karsa-files`: Pengelola berkas 3-kolom dengan bookmark, filter cepat, dan pratinjau berkas teks langsung.
  - `karsa-settings`: Panel kontrol 4-tab untuk ganti tema *live*, atur gap/rasio tiling, input, dan info VMware.

## Build Otomatis via GitHub Actions

Workflow CI lengkap tersedia di `.github/workflows/build-karsa-os.yml`. Setiap kali kamu `git push` ke branch `main`/`master` (atau menjalankan **Run workflow** secara manual di tab **Actions**):

1. Membangun image builder Debian 12 Bookworm (`distro/Dockerfile.builder`).
2. Menjalankan `cargo test --workspace` dan kompilasi biner Rust rilis (`--release` dengan LTO & strip).
3. Menjalankan `distro/build-rootfs.sh` (`debootstrap` Debian 12 + `open-vm-tools` + `seatd` + `grub-mkrescue`) untuk mencetak ISO hybrid BIOS + UEFI.
4. Menjalankan uji boot otomatis QEMU (`UEFI` + `-vga vmware`) dan mengambil tangkapan layar boot.
5. Mengumpulkan seluruh log ke:
   - `errors.log` — daftar error atau status `[CLEAN] 0 error`
   - `warnings.log` — ringkasan peringatan build
   - `complete.log` — laporan lengkap + seluruh log per tahap (`01`–`05`)
6. Mengunggah semua hasil ke:
   - **Actions → Artifacts**: `karsa-os-logs`, `karsa-os-binaries-and-screenshots`, dan `karsa-os-iso`
   - **GitHub Releases** (tag `latest-build` atau tag `v*`): `karsa-os-1.0-amd64.iso`, `SHA256SUMS.txt`, `complete.log`, `warnings.log`, `errors.log`, arsip biner KarsaDE, dan screenshot verifikasi QEMU.

## Build Lokal (Opsional)

```bash
chmod +x distro/build-all.sh distro/build-rootfs.sh scripts/verify-iso-qemu.py scripts/collect-ci-logs.sh
./distro/build-all.sh
```

Output ISO bootable BIOS + UEFI akan dihasilkan di `dist/karsa-os-1.0-amd64.iso`.

## Menjalankan di VMware

- **Guest OS**: Linux -> **Debian 12.x 64-bit**
- **RAM**: Minimal `2048 MB` (disarankan `4096 MB`), **CPU**: `2+ core`
- **Firmware**: UEFI atau BIOS (ISO bersifat hybrid BIOS + UEFI)
- **Display**: `Accelerate 3D graphics` boleh **dimatikan** (KarsaDE memakai software compositor Pixman yang langsung mulus di `vmwgfx`)
- **Login Default**: User `karsa`, Sandi `karsa`
