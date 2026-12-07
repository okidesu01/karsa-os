#!/usr/bin/env bash
set -euo pipefail

WORKSPACE="/workspace"
BUILD_DIR="/tmp/karsa-build"
CHROOT="${BUILD_DIR}/chroot"
ISO_DIR="${BUILD_DIR}/iso"
OUT_DIR="${WORKSPACE}/dist"
ISO_OUT="${OUT_DIR}/karsa-os-1.0-amd64.iso"

cleanup_mounts() {
    for m in "${CHROOT}/dev/pts" "${CHROOT}/sys" "${CHROOT}/proc"; do
        if mountpoint -q "$m" 2>/dev/null; then
            umount -lf "$m" || true
        fi
    done
}
trap cleanup_mounts EXIT

rm -rf "${BUILD_DIR}"
mkdir -p "${CHROOT}" "${ISO_DIR}/live" "${ISO_DIR}/boot/grub" "${OUT_DIR}"

echo "[1/7] Bootstrapping Debian 12 (Bookworm) base rootfs..."
debootstrap --arch=amd64 --variant=minbase bookworm "${CHROOT}" http://deb.debian.org/debian

cat > "${CHROOT}/etc/apt/sources.list" <<'EOF'
deb http://deb.debian.org/debian bookworm main contrib non-free-firmware
deb http://deb.debian.org/debian bookworm-updates main contrib non-free-firmware
deb http://deb.debian.org/debian-security bookworm-security main contrib non-free-firmware
EOF

mount -t proc /proc "${CHROOT}/proc"
mount -t sysfs /sys "${CHROOT}/sys"

echo "[2/7] Installing kernel, Wayland/DRM/seatd, KDE apps (Konsole+Fish, Dolphin, Kate) & system services..."
cat > "${CHROOT}/usr/sbin/policy-rc.d" <<'EOF'
#!/bin/sh
exit 101
EOF
chmod +x "${CHROOT}/usr/sbin/policy-rc.d"

chroot "${CHROOT}" env DEBIAN_FRONTEND=noninteractive apt-get update
chroot "${CHROOT}" env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    linux-image-amd64 \
    live-boot \
    live-boot-initramfs-tools \
    systemd-sysv \
    systemd-timesyncd \
    initramfs-tools \
    kmod \
    udev \
    dbus \
    dbus-user-session \
    polkitd \
    xdg-desktop-portal \
    seatd \
    libseat1 \
    libinput10 \
    libudev1 \
    libdrm2 \
    libgbm1 \
    libpixman-1-0 \
    libwayland-server0 \
    libwayland-client0 \
    libwayland-cursor0 \
    libxkbcommon0 \
    xkb-data \
    fontconfig \
    fonts-dejavu-core \
    fonts-noto-core \
    fonts-liberation2 \
    libcrypt1 \
    konsole \
    fish \
    dolphin \
    kio-extras \
    kate \
    qtwayland5 \
    kde-style-breeze \
    plasma-integration \
    breeze-icon-theme \
    open-vm-tools \
    open-vm-tools-desktop \
    pciutils \
    network-manager \
    wpasupplicant \
    dnsmasq-base \
    iptables \
    rfkill \
    wireless-tools \
    iw \
    bluez \
    pipewire \
    pipewire-pulse \
    wireplumber \
    pipewire-alsa \
    alsa-utils \
    pulseaudio-utils \
    libpam-modules \
    tzdata \
    firmware-linux-free \
    firmware-iwlwifi \
    firmware-realtek \
    firmware-atheros \
    iproute2 \
    iputils-ping \
    curl \
    ca-certificates \
    sudo \
    bash-completion \
    procps \
    psmisc \
    nano \
    htop \
    less \
    locales

rm -f "${CHROOT}/usr/sbin/policy-rc.d"

echo "[3/7] Configuring KarsaOS identity, Fish Shell, Konsole profile, Polkit rules & karsa-dm..."
cat > "${CHROOT}/etc/os-release" <<'EOF'
PRETTY_NAME="KarsaOS 1.0 (Nusantara)"
NAME="KarsaOS"
VERSION_ID="1.0"
VERSION="1.0 (Nusantara — Windows 11 Modern Edition)"
VERSION_CODENAME=bookworm
ID=karsaos
ID_LIKE=debian
HOME_URL="https://karsa-os.local"
EOF

echo "karsa-os" > "${CHROOT}/etc/hostname"
cat > "${CHROOT}/etc/hosts" <<'EOF'
127.0.0.1 localhost
127.0.1.1 karsa-os
::1       localhost ip6-localhost ip6-loopback
EOF

sed -i 's/# en_US.UTF-8 UTF-8/en_US.UTF-8 UTF-8/' "${CHROOT}/etc/locale.gen" || true
sed -i 's/# id_ID.UTF-8 UTF-8/id_ID.UTF-8 UTF-8/' "${CHROOT}/etc/locale.gen" || true
grep -q "^en_US.UTF-8" "${CHROOT}/etc/locale.gen" || echo "en_US.UTF-8 UTF-8" >> "${CHROOT}/etc/locale.gen"
grep -q "^id_ID.UTF-8" "${CHROOT}/etc/locale.gen" || echo "id_ID.UTF-8 UTF-8" >> "${CHROOT}/etc/locale.gen"
chroot "${CHROOT}" locale-gen || true
ln -sf /usr/share/zoneinfo/Asia/Jakarta "${CHROOT}/etc/localtime"
echo "Asia/Jakarta" > "${CHROOT}/etc/timezone"

chroot "${CHROOT}" useradd -m -s /usr/bin/fish -G sudo,video,render,input,audio,netdev,plugdev karsa || true
chroot "${CHROOT}" chsh -s /usr/bin/fish karsa || true
chroot "${CHROOT}" usermod -aG bluetooth karsa || true
echo "karsa:karsa" | chroot "${CHROOT}" chpasswd
echo "root:karsa" | chroot "${CHROOT}" chpasswd
echo "karsa ALL=(ALL) NOPASSWD:ALL" > "${CHROOT}/etc/sudoers.d/karsa"
chmod 0440 "${CHROOT}/etc/sudoers.d/karsa"

# Polkit rules so NetworkManager, BlueZ, timedatectl, hostnamectl & Dolphin storage mounts work smoothly
mkdir -p "${CHROOT}/etc/polkit-1/rules.d"
cat > "${CHROOT}/etc/polkit-1/rules.d/50-karsa-desktop.rules" <<'EOF'
polkit.addRule(function(action, subject) {
    if ((action.id.indexOf("org.freedesktop.NetworkManager.") === 0 ||
         action.id.indexOf("org.bluez.") === 0 ||
         action.id.indexOf("org.freedesktop.timedate1.") === 0 ||
         action.id.indexOf("org.freedesktop.hostname1.") === 0 ||
         action.id.indexOf("org.freedesktop.udisks2.") === 0 ||
         action.id.indexOf("org.freedesktop.login1.") === 0) &&
        (subject.isInGroup("sudo") || subject.isInGroup("netdev"))) {
        return polkit.Result.YES;
    }
});
EOF

mkdir -p \
    "${CHROOT}/home/karsa/Desktop" \
    "${CHROOT}/home/karsa/Dokumen" \
    "${CHROOT}/home/karsa/Unduhan" \
    "${CHROOT}/home/karsa/Pictures" \
    "${CHROOT}/home/karsa/.config/karsa" \
    "${CHROOT}/home/karsa/.config/fish" \
    "${CHROOT}/home/karsa/.local/share/konsole"

cat > "${CHROOT}/home/karsa/Dokumen/Selamat-Datang-KarsaOS.md" <<'EOF'
# Selamat Datang di KarsaOS 1.0 ("Nusantara")

KarsaOS menggunakan **KarsaDE Windows 11 Modern Edition** berbasis Wayland yang ditulis dalam **Rust**, dipadukan dengan aplikasi inti KDE **Konsole (`fish`)**, **Dolphin**, dan **Kate**.

## Pintasan Penting Windows 11 KarsaDE
- `Super (Win)` / `Alt + Spasi` : Buka Start Menu Terpusat & Pencarian Cepat (`=hitung`, `!fish`)
- `Win + Enter`                 : Buka Terminal **Konsole** dengan **Fish Shell**
- `Win + E`                     : Buka **Dolphin** File Manager
- `Win + K`                     : Buka **Kate** Text Editor
- `Win + I`                     : Buka **Pengaturan Sistem** (17 Modul Lengkap)
- `Win + Z` / `Win + Panah`     : Snap Layouts Windows 11 (`50|50`, `67|33`, `3-kolom`, `2x2`)
- `Win + Tab` / `Win + 1..4`    : Task View & Pindah Desktop Virtual `1..4`
- `Win + A` / `Win + N`         : Quick Settings & Pusat Notifikasi + Kalender Pasaran Jawa
- `Win + Spasi`                 : Ganti Tata Letak Keyboard (`US` <-> `ID`)
- `Win + L` / `Print`           : Kunci Layar PAM & Simpan Screenshot PNG ke `~/Pictures`
EOF

cat > "${CHROOT}/home/karsa/.config/fish/config.fish" <<'EOF'
# KarsaOS 1.0 ("Nusantara") — Fish Shell Configuration
if status is-interactive
    set -g fish_greeting ""
    printf "\033[1;36m❖ KarsaOS 1.0 (Nusantara)\033[0m — KarsaDE Windows 11 Modern • Debian 12 Bookworm\n"
    printf "  Pintasan: Win+I (17 Pengaturan), Win+E (Dolphin), Win+K (Kate), Win+Z (Snap)\n\n"
    alias ll="ls -lah --color=auto"
end
EOF

cat > "${CHROOT}/home/karsa/.local/share/konsole/Karsa.profile" <<'EOF'
[Appearance]
ColorScheme=Breeze
Font=DejaVu Sans Mono,11,-1,5,50,0,0,0,0,0
LineSpacing=1

[General]
Command=/usr/bin/fish
Name=Karsa Fish
Parent=FALLBACK/
TerminalMargin=8

[Scrolling]
HistoryMode=1
HistorySize=10000
EOF

cat > "${CHROOT}/home/karsa/.config/konsolerc" <<'EOF'
[Desktop Entry]
DefaultProfile=Karsa.profile

[KonsoleWindow]
RememberWindowSize=true
ShowMenuBarByDefault=false

[TabBar]
TabBarPosition=Top
TabBarVisibility=ShowTabBarWhenNeeded
EOF

cat > "${CHROOT}/home/karsa/.bashrc" <<'EOF'
case $- in
    *i*) ;;
      *) return;;
esac
export PS1='\[\033[1;36m\]karsa@karsa-os\[\033[0m\]:\[\033[1;34m\]\w\[\033[0m\]$ '
alias ls='ls --color=auto'
alias ll='ls -lah'
EOF

chroot "${CHROOT}" chown -R 1000:1000 /home/karsa

# Discover seatd path dynamically and configure group 'video'
SEATD_BIN=$(chroot "${CHROOT}" sh -c 'command -v seatd' || echo "/usr/sbin/seatd")
mkdir -p "${CHROOT}/etc/systemd/system/seatd.service.d"
cat > "${CHROOT}/etc/systemd/system/seatd.service.d/override.conf" <<EOF
[Service]
ExecStart=
ExecStart=${SEATD_BIN} -g video
EOF

cat > "${CHROOT}/etc/systemd/system/karsa-dm.service" <<'EOF'
[Unit]
Description=KarsaOS Rust Graphical Display Manager (Windows 11 Modern)
After=systemd-user-sessions.service systemd-udevd.service seatd.service dbus.service
Wants=seatd.service

[Service]
Type=simple
ExecStart=/usr/local/bin/karsa-dm
Restart=always
RestartSec=1
StandardInput=null
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
EOF

# Ensure getty doesn't fight karsa-dm on tty1, keep tty2 for debug shell
ln -sf /dev/null "${CHROOT}/etc/systemd/system/getty@tty1.service"
ln -sf /dev/null "${CHROOT}/etc/systemd/system/autovt@tty1.service"
mkdir -p "${CHROOT}/etc/systemd/system/multi-user.target.wants"
ln -sf /etc/systemd/system/karsa-dm.service "${CHROOT}/etc/systemd/system/multi-user.target.wants/karsa-dm.service"
ln -sf /lib/systemd/system/seatd.service "${CHROOT}/etc/systemd/system/multi-user.target.wants/seatd.service"
ln -sf /lib/systemd/system/NetworkManager.service "${CHROOT}/etc/systemd/system/multi-user.target.wants/NetworkManager.service"
ln -sf /lib/systemd/system/bluetooth.service "${CHROOT}/etc/systemd/system/multi-user.target.wants/bluetooth.service"
ln -sf /lib/systemd/system/open-vm-tools.service "${CHROOT}/etc/systemd/system/multi-user.target.wants/open-vm-tools.service"

echo "[4/7] Installing KarsaDE Rust binaries & verifying dynamic libraries + KDE core apps..."
BIN_DIR="${WORKSPACE}/target/release"
for bin in karsa-dm karsa-compositor karsa-settings karsa-monitor; do
    cp -v "${BIN_DIR}/${bin}" "${CHROOT}/usr/local/bin/${bin}"
    chmod 0755 "${CHROOT}/usr/local/bin/${bin}"
done

chroot "${CHROOT}" bash -c '
set -e
for b in /usr/local/bin/karsa-*; do
    echo "=== Checking ldd for $b ==="
    ldd "$b"
    if ldd "$b" | grep -q "not found"; then
        echo "ERROR: missing shared library for $b"
        exit 1
    fi
done
for app in /usr/bin/konsole /usr/bin/fish /usr/bin/dolphin /usr/bin/kate; do
    if [ ! -x "$app" ]; then
        echo "ERROR: expected core desktop application missing: $app"
        exit 1
    fi
done
'

echo "[5/7] Ensuring vmwgfx & virtio modules in initramfs and cleaning apt cache..."
cat >> "${CHROOT}/etc/initramfs-tools/modules" <<'EOF'
vmwgfx
vmw_balloon
vmw_vmci
vmw_vsock_vmci_transport
EOF
chroot "${CHROOT}" update-initramfs -u -k all
chroot "${CHROOT}" apt-get clean
rm -rf "${CHROOT}/var/lib/apt/lists/"* "${CHROOT}/tmp/"*

cleanup_mounts

echo "[6/7] Compressing rootfs to SquashFS (zstd)..."
VMLINUZ=$(ls "${CHROOT}"/boot/vmlinuz-* | head -n 1)
INITRD=$(ls "${CHROOT}"/boot/initrd.img-* | head -n 1)
cp "${VMLINUZ}" "${ISO_DIR}/live/vmlinuz"
cp "${INITRD}" "${ISO_DIR}/live/initrd.img"

mksquashfs "${CHROOT}" "${ISO_DIR}/live/filesystem.squashfs" -comp zstd -Xcompression-level 15 -e boot

# Free chroot disk space immediately
rm -rf "${CHROOT}"

echo "[7/7] Building Hybrid BIOS + UEFI GRUB ISO..."
cat > "${ISO_DIR}/boot/grub/grub.cfg" <<'EOF'
set default=0
set timeout=3

menuentry "KarsaOS 1.0 (Nusantara) - Live KarsaDE Windows 11 Modern (Wayland Rust)" {
    linux /live/vmlinuz boot=live components quiet
    initrd /live/initrd.img
}

menuentry "KarsaOS 1.0 (Nusantara) - Mode Verbose / Debug" {
    linux /live/vmlinuz boot=live components console=tty0 console=ttyS0,115200
    initrd /live/initrd.img
}
EOF

grub-mkrescue -o "${ISO_OUT}" "${ISO_DIR}" -- -volid "KARSA_OS_1_0"
rm -rf "${BUILD_DIR}"

echo "=== Verifying El Torito BIOS + EFI boot catalog ==="
xorriso -indev "${ISO_OUT}" -report_el_torito as_mkisofs
ls -lh "${ISO_OUT}"
