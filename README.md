# KarsaOS 1.0 ("Nusantara") — KarsaDE Windows 11 Modern Edition

Distro Linux pribadi berbasis **Debian 12 (Bookworm) `amd64`** dengan **KarsaDE Windows 11 Modern Edition**, sebuah Desktop Environment Wayland kustom yang ditulis menggunakan **Rust** (`Smithay 0.7`, `tiny-skia`, `fontdue`, `libinput`, `DRM/KMS`) dengan pola arsitektur modular terinspirasi `kde/plasma-desktop`, dipadukan langsung dengan aplikasi inti KDE **Konsole (`fish`)**, **Dolphin**, dan **Kate**.

## Fitur Utama KarsaDE Windows 11 Modern

- **Shell Desktop Bergaya Windows 11 Modern (Mica & Acrylic)**:
  - **Taskbar Terpusat (`48px`)**: tombol Start 4-kotak, Search pill, Task View (`Win+Tab`), aplikasi tersemat (**Konsole Fish**, **Dolphin**, **Kate**, **Pengaturan**, **Monitor Sistem**) dengan *indicator pill* bawah khas Windows 11, indikator tata letak keyboard (`US`/`ID`), pill **Quick Settings Terpadu** (`📶 🔊 🔋`), jam 2-baris + tanggal, serta *Show Desktop sliver*.
  - **Start Menu Mengambang Terpusat (`580×532`)**: pencarian instan aplikasi & ke-17 modul pengaturan, kalkulator cepat (`= 1024*8`), eksekusi Fish Shell (`! perintah`), profil pengguna, serta tombol Kunci/Keluar/Reboot/Matikan.
  - **Snap Layouts Windows 11 (`Win+Z`, tombol `⊞` di jendela, klik-kanan tombol Maximize, & *Edge-Drag*)**: kisi penataan cepat `50|50`, `67|33`, `3-kolom`, dan `4-kuadran`, ditambah opsi **Hybrid Master-Stack Tiling (`Win+T`)**.
  - **Quick Settings Flyout (`Win+A`) & Pusat Notifikasi + Kalender (`Win+N`)**: 6 ubin aksi cepat (Wi-Fi + pemindai SSID, Bluetooth + pairing, Mode Pesawat, Mobile Hotspot, Cahaya Malam, Jangan Ganggu), slider Volume & Kecerahan, serta Kalender Bulanan lengkap dengan **Siklus Pasaran Jawa** (*Legi, Pahing, Pon, Wage, Kliwon*).
  - **Layar Masuk (`karsa-dm`) & Kunci Layar (`Win+L`)**: tampilan jam hero Windows 11 dengan verifikasi kata sandi PAM `unix_chkpwd` tanpa sandi *hardcode*, serta tangkapan layar PNG (`Print` → `~/Pictures/`).
- **System Settings Lengkap — 17 Modul (`karsa-settings` / `Win+I`)**:
  1. **Mouse & Touchpad** — tombol utama kiri/kanan, kecepatan akselerasi `libinput`, ukuran kursor, *tap-to-click*, *two-finger scroll*, *natural scroll*, & *palm rejection (DWT)*.
  2. **Keyboard** — tata letak XKB (`US`/`ID`/`GB`/`DE`), *repeat delay & rate*, OSD Caps/Num Lock, kotak uji ketik & daftar pintasan Windows 11.
  3. **Sound** — volume & mute speaker output, volume & mute mikrofon input (`PipeWire`/`PulseAudio`/`ALSA`), efek suara notifikasi, & mixer aliran audio aplikasi.
  4. **Display & Monitor** — deteksi konektor & ganti resolusi layar DRM/KMS secara langsung, skala UI (`100%`/`125%`/`150%`), orientasi layar, kecerahan, & filter hangat **Cahaya Malam** dengan slider intensitas.
  5. **Aksesibilitas** — tema Kontras Tinggi, skala teks (`100%–175%`), perbesaran layar, kurangi transparansi Mica, kurangi animasi, *Sticky Keys*, *Slow Keys*, & *Visual Bell*.
  6. **Bluetooth** — daya adapter BlueZ, mode *Discoverable*, pemindaian perangkat, *pair/connect/disconnect/remove*.
  7. **Wi-Fi & Internet** — status IPv4 `NetworkManager`, Mode Pesawat (`rfkill`), pemindai & koneksi Wi-Fi WPA2/WPA3, **Mobile Hotspot** (`2.4 GHz`/`5 GHz`), & pilihan DNS (*Auto/Cloudflare/Google/Quad9*).
  8. **Wallpaper** — pratinjau desktop langsung, tema *Windows 11 Dark/Light Mica* & palet Nusantara, gaya *Windows 11 Bloom*, *Batik Nusantara*, serta pemilih berkas gambar **PNG kustom**.
  9. **Teks & Font** — pemilih font antarmuka & monospace (otomatis tersinkron ke **Konsole Fish**, **Kate**, **Dolphin**, & Fontconfig), ukuran font dasar, anti-aliasing RGB, & tingkat hinting.
  10. **Notifikasi** — sakelar utama, *Jangan Ganggu (DND)*, aturan layar kunci/layar penuh, serta izin notifikasi per aplikasi (*Dolphin, Kate, Konsole, Sistem*).
  11. **Pengelolaan Jendela** — mode *Floating Modern* vs *Hybrid Tiling*, *Snap Windows*, *Snap Layouts*, radius sudut membulat (`0–14 px`), *window gap*, *focus follows mouse*, & perataan Taskbar (*Tengah / Kiri*).
  12. **Penguncian Layar** — batas waktu kunci otomatis saat *idle*, kewajiban sandi PAM, wallpaper layar kunci, & visibilitas jam/status baterai.
  13. **Perizinan Aplikasi** — kontrol privasi akses kamera, mikrofon (otomatis mute perangkat saat dicabut), rekam layar Wayland Portal, lokasi, & aplikasi latar belakang.
  14. **Wilayah & Bahasa** — bahasa antarmuka (*Bahasa Indonesia* / *English* secara *live*) & format regional (`id_ID.UTF-8` / `en_US.UTF-8`).
  15. **Tanggal & Waktu** — sinkronisasi waktu otomatis NTP (`timedatectl`), format 24-jam/12-jam, zona waktu (`WIB`, `WITA`, `WIT`, `Asia/Singapore`, `UTC`), & kalender **Pasaran Jawa**.
  16. **Tentang Sistem** — informasi CPU, RAM, Disk, driver GPU/KMS, kernel, edisi KarsaOS, serta pengubah nama perangkat (*Hostname* via `hostnamectl`).
  17. **Pengelolaan Daya** — status baterai/AC, profil daya (*Hemat Daya / Seimbang / Performa Tinggi*), batas mati layar & tidur, serta aksi penutup layar laptop.
- **Aplikasi Inti Bawaan (Terintegrasi Penuh di Wayland)**:
  - **Terminal**: KDE **Konsole** dengan **Fish Shell** (`/usr/bin/fish`) sebagai shell interaktif bawaan (`Win+Enter`).
  - **File Manager**: KDE **Dolphin** + `kio-extras` (`Win+E`).
  - **Text & Code Editor**: KDE **Kate** (`Win+K`).
  - **Sinkronisasi Tema Otomatis (`kde_sync`)**: setiap perubahan tema gelap/terang, warna aksen, font, skala UI, maupun mouse kidal di `karsa-settings` otomatis ditulis ke `~/.config/kdeglobals`, `Karsa.profile`, dan `fonts.conf` sehingga aplikasi Qt5/KDE tampil selaras tanpa *double titlebar* (`xdg-decoration` Server-Side).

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
