# KarsaOS 1.0 ("Nusantara") — KarsaDE Plasma 2.0

Distro Linux pribadi berbasis **Debian 12 (Bookworm)** dengan **KarsaDE Plasma 2.0**, sebuah Desktop Environment Wayland bergaya KDE Plasma lengkap yang ditulis dari nol menggunakan **Rust** (11 crate, tanpa dependency GUI pihak ketiga).

## Fitur Lengkap KarsaDE Plasma 2.0

- **Plasma Panel Terpadu** (bisa di bawah/atas, mode *Floating Pill* atau *Docked*, tinggi 40–56px):
  - **Kickoff Application Menu (`✦`)** dengan pencarian aplikasi, kalkulator cepat (`=`), dan eksekusi shell (`!`).
  - **Pinned Quick Launchers** & **Live Task Manager** (klik untuk fokus/minimize/restore).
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

## Build Manual (Tanpa GitHub Actions)

Ini adalah cara utama untuk membangun biner Rust Debian 12, rootfs, dan file `.iso` secara langsung di mesin lokal tanpa bergantung pada GitHub Actions.

### Prasyarat

- Host Linux `x86_64` dengan **Docker** terpasang dan daemon Docker berjalan (pastikan user berada di grup `docker`, atau jalankan perintah Docker dengan `sudo`).
- Ruang disk kosong minimal **±15 GB** (untuk image builder, cache Cargo, rootfs sementara, dan file ISO).
- Koneksi internet untuk mengambil paket Debian (`deb.debian.org`), crate Rust (`crates.io`), dan toolchain (`static.rust-lang.org`).
- `python3` terpasang; serta opsional `qemu-system-x86_64` + firmware **OVMF** (UEFI) jika ingin mengetes ISO langsung di QEMU sebelum ke VMware.

### Opsi A — Satu Perintah Otomatis

```bash
chmod +x distro/*.sh scripts/*.sh scripts/*.py
./distro/build-all.sh
sudo chown -R "$(id -u):$(id -g)" target dist
```

File ISO hasil build berada di `dist/karsa-os-1.0-amd64.iso`. Perkiraan waktu untuk build pertama kali sekitar **20–40 menit** (tergantung kecepatan internet & CPU; build berikutnya jauh lebih cepat berkat cache Docker dan volume `karsa-cargo-cache`). Perintah `chown` di akhir memastikan folder `target/` dan `dist/` yang ditulis dari dalam kontainer Docker dimiliki oleh user lokalmu, bukan `root`.

### Opsi B — Langkah demi Langkah dengan Log Lengkap

Jalankan perintah berikut dari direktori root repositori:

```bash
# 1. Siapkan folder output & log
mkdir -p artifacts/logs artifacts/iso artifacts/binaries artifacts/screenshots

# 2. Bangun Docker image builder Debian 12 Bookworm
docker build --network=host -t karsa-builder:bookworm -f distro/Dockerfile.builder distro \
  2>&1 | tee artifacts/logs/01-docker-builder.log

# 3. Jalankan unit test Rust workspace
docker run --rm --network=host \
  -v "$PWD:/workspace" \
  -v karsa-cargo-cache:/usr/local/cargo/registry \
  karsa-builder:bookworm cargo test --workspace \
  2>&1 | tee artifacts/logs/02-cargo-test.log

# 4. Kompilasi biner release (ABI Debian 12 Bookworm)
docker run --rm --network=host \
  -v "$PWD:/workspace" \
  -v karsa-cargo-cache:/usr/local/cargo/registry \
  karsa-builder:bookworm cargo build --release --workspace \
  2>&1 | tee artifacts/logs/03-cargo-build.log

# 5. Bangun rootfs Debian 12 & cetak ISO hybrid BIOS + UEFI
docker run --rm --privileged --network=host \
  -v "$PWD:/workspace" \
  karsa-builder:bookworm bash /workspace/distro/build-rootfs.sh \
  2>&1 | tee artifacts/logs/04-rootfs-iso.log

# 6. Kembalikan kepemilikan folder hasil Docker ke user lokal
sudo chown -R "$(id -u):$(id -g)" target dist

# 7. Salin biner, ISO, dan buat checksum SHA256
cp target/release/karsa-* artifacts/binaries/ 2>/dev/null || true
rm -f artifacts/binaries/*.d
cp dist/karsa-os-1.0-amd64.iso artifacts/iso/
(cd artifacts/iso && sha256sum karsa-os-1.0-amd64.iso > SHA256SUMS.txt)

# 8. (Opsional) Uji boot ISO di QEMU (UEFI + VMware SVGA) & ambil screenshot
python3 scripts/verify-iso-qemu.py artifacts/screenshots \
  2>&1 | tee artifacts/logs/05-qemu-verify.log

# 9. Kumpulkan ringkasan log (errors.log, warnings.log, complete.log)
bash scripts/collect-ci-logs.sh artifacts/logs artifacts
```

Setelah langkah 9 selesai, ringkasan log tersedia di `artifacts/logs/errors.log`, `artifacts/logs/warnings.log`, dan `artifacts/logs/complete.log`.

### Tes Cepat di QEMU & VMware

- Untuk mengetes ISO secara cepat tanpa VMware, gunakan langkah 8 di atas (`python3 scripts/verify-iso-qemu.py artifacts/screenshots`). Skrip otomatis memakai KVM/TCG + UEFI (OVMF) + `-vga vmware` dan menyimpan screenshot layar login maupun desktop ke `artifacts/screenshots/`.
- Untuk menjalankan langsung di VMware Workstation / Player / Fusion, ikuti panduan di bagian [Menjalankan di VMware](#menjalankan-di-vmware) di bawah.

### Troubleshooting Build Manual

- **Pull/download Docker lambat atau macet di jaringan bridge**: selalu gunakan `--network=host` (sudah disertakan pada `distro/build-all.sh` dan perintah langkah demi langkah di atas).
- **Ruang disk penuh**: bersihkan cache dan artefak sementara dengan:
  ```bash
  docker volume rm karsa-cargo-cache
  docker image prune -f
  rm -rf target dist artifacts
  ```
- **Error `Permission denied` pada `target/` atau `dist/`**: jalankan `sudo chown -R "$(id -u):$(id -g)" target dist` karena kontainer Docker menulis sebagai `root`.
- **`debootstrap` atau `mount` gagal di `build-rootfs.sh`**: pastikan flag `--privileged` disertakan saat menjalankan kontainer pada langkah 5.

## Build via GitHub Actions (Manual Saja)

Workflow CI di `.github/workflows/build-karsa-os.yml` dikonfigurasi dengan pemicu **`workflow_dispatch` saja**. Artinya, **melakukan `git push` atau `pull_request` ke GitHub TIDAK akan menjalankan build otomatis**.

Cara menjalankan workflow secara manual saat dibutuhkan:

1. **Melalui UI GitHub**: buka tab **Actions** → pilih workflow **"Build KarsaOS 1.0 ISO (Debian 12 + Rust KarsaDE)"** → klik **Run workflow** → pilih branch (mis. `main`), atur opsi `run_qemu_test` dan `publish_release`, lalu klik **Run workflow**.
2. **Melalui GitHub CLI (`gh`)**:
   ```bash
   gh workflow run build-karsa-os.yml -f run_qemu_test=true -f publish_release=true
   gh run watch
   ```

Setelah selesai, hasil build tetap diunggah ke:
- **Actions → Artifacts**: `karsa-os-logs` (`errors.log`, `warnings.log`, `complete.log`, log tahap `01`–`05`), `karsa-os-binaries-and-screenshots`, dan `karsa-os-iso`.
- **GitHub Releases** (tag `latest-build`): `karsa-os-1.0-amd64.iso`, `SHA256SUMS.txt`, `complete.log`, `warnings.log`, `errors.log`, `karsa-de-binaries-bookworm-amd64.tar.zst`, dan screenshot uji QEMU.

## Menjalankan di VMware

- **Guest OS**: Linux → **Debian 12.x 64-bit** | **RAM**: `2048 MB+` | **CPU**: `2+ core` | **Firmware**: UEFI atau BIOS
- **Display**: `Accelerate 3D graphics` boleh dimatikan (memakai Pixman software compositor yang stabil di `vmwgfx`)
- **Login Default**: User `karsa`, Sandi `karsa`
- **Catatan Wi-Fi/Hotspot/Bluetooth di VMware**: fitur terintegrasi penuh dengan `nmcli` & `bluetoothctl` — di VM standar tanpa USB Wi-Fi/BT passthrough, panel akan otomatis menampilkan status Ethernet virtual dan siap memakai Wi-Fi/Hotspot/Bluetooth begitu adapter USB Wi-Fi/Bluetooth di-passthrough ke VM atau diinstal di laptop fisik.
