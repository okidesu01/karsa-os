# KarsaOS 1.0 ("Nusantara") — KarsaDE Plasma 2.0

Distro Linux pribadi berbasis **Debian 12 (Bookworm)** dengan **KarsaDE Plasma 2.0**, sebuah Desktop Environment Wayland bergaya KDE Plasma lengkap yang ditulis dari nol menggunakan **Rust** (11 crate, tanpa dependency GUI pihak ketiga).

## Fitur Lengkap KarsaDE Plasma 2.0

- **Plasma Panel Terpadu** (bisa di bawah/atas, mode *Floating Pill* atau *Docked*, tinggi 40–56px):
  - **Kickoff Application Menu (`✦`)** dengan pencarian aplikasi, kalkulator cepat (`=`), dan eksekusi shell (`!`).
  - **Quick Launchers** & **Live Task Manager** (klik untuk fokus/minimize/restore jendela).
  - **Workspace Pager (`1..4`)** & tombol cepat **Hybrid WM (`⊞ Tile` ↔ `❐ Float`)**.
  - **System Tray Interaktif**:
    - **Wi-Fi & Hotspot (`nmcli`)**: toggle Wi-Fi, pindai SSID, hubung dengan sandi inline, serta aktifkan/matikan **Hotspot Wi-Fi Pribadi**.
    - **Bluetooth (`bluez` / `bluetoothctl`)**: nyalakan radio, mode *Discoverable*, pindai, *pair & connect* perangkat.
    - **Audio (`PipeWire` / `wpctl` / `pactl` / `amixer`)**: slider volume interaktif & mute instan.
    - **Daya & Kecerahan**: slider kecerahan (hardware + software), **Night Light** filter hangat, profil daya, Kunci Layar, Reboot/Poweroff.
    - **Pusat Notifikasi** + toast notifikasi melayang otomatis.
    - **Jam & Kalender Bulanan Interaktif** + tombol **Show Desktop**.
- **Plasmoid Widget Desktop**: kartu Jam Digital + grafik CPU/RAM/Jaringan langsung di wallpaper.
- **Lock Screen Wayland**: kunci layar (`Super+Shift+L`) dengan verifikasi sandi `unix_chkpwd`.
- **6 Tema Plasma** (*Breeze Midnight Cyan*, *Breeze Plasma Light*, *Nusantara Emerald*, *Solaris Amber*, *Sakura Crimson*, *Nord Frost*) + **4 Gaya Wallpaper Prosedural**.
- **Aplikasi Rust Bawaan**:
  - `karsa-settings`: **System Settings 10 Modul** (Wi-Fi, Hotspot, Bluetooth, Audio, Layar, Tema & Wallpaper, Panel & WM, Daya, Input & Zona Waktu, Tentang & Layanan).
  - `karsa-term`: Terminal emulator PTY (`openpty` + `vte`, *scrollback* 2000 baris, 24-bit color).
  - `karsa-files`: File manager 3-kolom dengan bookmark & pratinjau berkas teks.
  - `karsa-editor`: Editor teks & kode bergaya Kate (`Ctrl+S` simpan, `Ctrl+N` baru, line numbers).
  - `karsa-monitor`: System Monitor dengan grafik riwayat CPU/RAM real-time, disk usage, dan manajemen proses (`/proc` + Kill).

## Build Otomatis via GitHub Actions

Workflow CI lengkap tersedia di `.github/workflows/build-karsa-os.yml`. Setiap kali `git push` ke `main`/`master` (atau jalankan **Run workflow** di tab **Actions**):
- Mengompilasi dan mengetes seluruh 11 crate Rust di Debian 12 Bookworm.
- Membangun rootfs Debian 12 lengkap (`NetworkManager`, `wpasupplicant`, `dnsmasq-base`, `bluez`, `pipewire`, `wireplumber`, `open-vm-tools`, `seatd`) dan mencetak `karsa-os-1.0-amd64.iso` (Hybrid BIOS + UEFI).
- Mengunggah `errors.log`, `warnings.log`, `complete.log`, log per tahap, 7 biner Rust, screenshot QEMU, `SHA256SUMS.txt`, dan file `.iso` ke **Actions Artifacts** dan **GitHub Releases**.

## Menjalankan di VMware

- **Guest OS**: Linux → **Debian 12.x 64-bit** | **RAM**: `2048 MB+` | **CPU**: `2+ core` | **Firmware**: UEFI atau BIOS
- **Display**: `Accelerate 3D graphics` boleh dimatikan (memakai Pixman software compositor yang stabil di `vmwgfx`)
- **Login Default**: User `karsa`, Sandi `karsa`
- **Catatan Wi-Fi/Hotspot/Bluetooth di VMware**: fitur terintegrasi penuh dengan `nmcli` & `bluetoothctl` — di VM standar tanpa USB Wi-Fi/BT passthrough, panel akan otomatis menampilkan status Ethernet virtual dan siap memakai Wi-Fi/Hotspot/Bluetooth begitu adapter USB Wi-Fi/Bluetooth di-passthrough ke VM atau diinstal di laptop fisik.
