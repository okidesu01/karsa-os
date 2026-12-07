#!/usr/bin/env python3
"""
Boot-test KarsaOS 1.0 ISO inside QEMU/KVM (or TCG fallback on CI runners)
with UEFI (OVMF) + VMware SVGA (-vga vmware), interact via QMP, and capture PNG screenshots.
"""

import json
import os
import socket
import struct
import subprocess
import sys
import time
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ISO_PATH = ROOT / "dist" / "karsa-os-1.0-amd64.iso"
OUT_DIR = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "dist" / "verify-screenshots"
QMP_SOCK = "/tmp/karsa-qmp.sock"
SERIAL_LOG = "/tmp/karsa-serial.log"

OVMF_CANDIDATES = [
    "/usr/share/OVMF/OVMF_CODE_4M.fd",
    "/usr/share/OVMF/OVMF_CODE.fd",
    "/usr/share/ovmf/OVMF.fd",
    "/usr/share/edk2/x64/OVMF_CODE.4m.fd",
    "/usr/share/edk2-ovmf/x64/OVMF_CODE.fd",
]


def find_ovmf_code() -> str | None:
    for p in OVMF_CANDIDATES:
        if os.path.exists(p):
            return p
    return None


def read_ppm_rgb(ppm_path: Path) -> tuple[int, int, bytes]:
    data = ppm_path.read_bytes()
    idx = 0

    def next_token() -> bytes:
        nonlocal idx
        while idx < len(data):
            if data[idx] == ord("#"):
                while idx < len(data) and data[idx] != ord("\n"):
                    idx += 1
            elif data[idx] in b" \t\r\n":
                idx += 1
            else:
                break
        start = idx
        while idx < len(data) and data[idx] not in b" \t\r\n":
            idx += 1
        return data[start:idx]

    magic = next_token()
    if magic != b"P6":
        raise RuntimeError(f"Unsupported PPM format: {magic!r}")
    width = int(next_token())
    height = int(next_token())
    maxval = int(next_token())
    if maxval != 255:
        raise RuntimeError(f"Unsupported maxval: {maxval}")
    idx += 1
    return width, height, data[idx : idx + width * height * 3]


def analyze_rgb(rgb: bytes) -> dict:
    step = max(3, (len(rgb) // 4000) * 3)
    colors = set()
    non_black = 0
    cyan_accent = 0
    total = 0
    for i in range(0, len(rgb) - 2, step):
        r, g, b = rgb[i], rgb[i + 1], rgb[i + 2]
        total += 1
        colors.add((r >> 3, g >> 3, b >> 3))
        if r > 12 or g > 12 or b > 12:
            non_black += 1
        if b > 150 and g > 130 and r < 90:
            cyan_accent += 1
    return {
        "non_black_pct": (non_black / max(1, total)) * 100.0,
        "unique_colors": len(colors),
        "cyan_pixels": cyan_accent,
    }


def diff_rgb_pct(a: bytes, b: bytes) -> float:
    if len(a) != len(b) or not a:
        return 100.0
    step = max(3, (len(a) // 4000) * 3)
    changed = 0
    total = 0
    for i in range(0, len(a) - 2, step):
        total += 1
        if abs(a[i] - b[i]) + abs(a[i + 1] - b[i + 1]) + abs(a[i + 2] - b[i + 2]) > 24:
            changed += 1
    return (changed / max(1, total)) * 100.0


def write_png(png_path: Path, width: int, height: int, rgb: bytes) -> None:
    stride = width * 3
    raw_rows = bytearray()
    for y in range(height):
        raw_rows.append(0)
        raw_rows.extend(rgb[y * stride : (y + 1) * stride])

    def png_chunk(chunk_type: bytes, payload: bytes) -> bytes:
        return (
            struct.pack(">I", len(payload))
            + chunk_type
            + payload
            + struct.pack(">I", zlib.crc32(chunk_type + payload) & 0xFFFFFFFF)
        )

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    idat = zlib.compress(bytes(raw_rows), level=6)
    png_bytes = (
        b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", ihdr)
        + png_chunk(b"IDAT", idat)
        + png_chunk(b"IEND", b"")
    )
    png_path.write_bytes(png_bytes)


class QmpClient:
    def __init__(self, sock_path: str):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        for _ in range(80):
            try:
                self.sock.connect(sock_path)
                break
            except OSError:
                time.sleep(0.1)
        else:
            raise RuntimeError("Timed out connecting to QMP socket")
        self.file = self.sock.makefile("r", encoding="utf-8")
        self._read_msg()
        self.cmd("qmp_capabilities")

    def _read_msg(self) -> dict:
        while True:
            line = self.file.readline()
            if not line:
                raise RuntimeError("QMP connection closed")
            msg = json.loads(line)
            if "event" not in msg:
                return msg

    def cmd(self, execute: str, arguments: dict | None = None) -> dict:
        payload = {"execute": execute}
        if arguments is not None:
            payload["arguments"] = arguments
        self.sock.sendall((json.dumps(payload) + "\n").encode("utf-8"))
        return self._read_msg()

    def send_keys(self, qcodes: list[str], hold_ms: int = 50):
        keys = [{"type": "qcode", "data": k} for k in qcodes]
        self.cmd("send-key", {"keys": keys, "hold-time": hold_ms})

    def screendump_raw(self, ppm_tmp: Path) -> tuple[int, int, bytes]:
        self.cmd("screendump", {"filename": str(ppm_tmp)})
        w, h, rgb = read_ppm_rgb(ppm_tmp)
        ppm_tmp.unlink(missing_ok=True)
        return w, h, rgb

    def close(self):
        try:
            self.cmd("quit")
        except Exception:
            pass
        self.sock.close()


def main() -> int:
    if not ISO_PATH.exists():
        print(f"ISO tidak ditemukan: {ISO_PATH}", file=sys.stderr)
        return 1

    OUT_DIR.mkdir(parents=True, exist_ok=True)
    for p in (QMP_SOCK, SERIAL_LOG):
        try:
            os.unlink(p)
        except FileNotFoundError:
            pass

    has_kvm = os.access("/dev/kvm", os.R_OK | os.W_OK)
    ovmf_code = find_ovmf_code()

    cmd = ["qemu-system-x86_64"]
    if has_kvm:
        cmd.extend(["-enable-kvm", "-cpu", "host"])
    else:
        cmd.extend(["-accel", "tcg,thread=multi", "-cpu", "max"])

    cmd.extend(["-m", "2048", "-smp", "2"])
    if ovmf_code:
        cmd.extend(["-drive", f"if=pflash,format=raw,readonly=on,file={ovmf_code}"])
    else:
        print("WARN: OVMF UEFI firmware tidak ditemukan, menggunakan SeaBIOS fallback.")

    cmd.extend([
        "-vga", "vmware",
        "-usb",
        "-device", "usb-tablet",
        "-cdrom", str(ISO_PATH),
        "-qmp", f"unix:{QMP_SOCK},server,nowait",
        "-display", "none",
        "-serial", f"file:{SERIAL_LOG}",
    ])

    print(
        f"Starting QEMU ({'KVM' if has_kvm else 'TCG'}, {'UEFI:' + ovmf_code if ovmf_code else 'BIOS'}):",
        " ".join(cmd),
    )
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE)

    qmp = None
    try:
        qmp = QmpClient(QMP_SOCK)
        ppm_tmp = OUT_DIR / ".tmp.ppm"

        boot_timeout = 75.0 if has_kvm else 180.0
        post_login_wait = 7.0 if has_kvm else 18.0
        app_wait = 3.0 if has_kvm else 7.0

        print(f"Polling for KarsaDM graphical login screen (up to {int(boot_timeout)}s)...")
        w, h, rgb1 = 0, 0, b""
        stats1 = {}
        deadline = time.time() + boot_timeout
        time.sleep(10 if has_kvm else 20)
        while time.time() < deadline:
            w, h, rgb1 = qmp.screendump_raw(ppm_tmp)
            stats1 = analyze_rgb(rgb1)
            if stats1["unique_colors"] >= 18 and stats1["cyan_pixels"] >= 20:
                break
            time.sleep(3 if has_kvm else 5)

        shot1 = OUT_DIR / "01-karsa-dm-login.png"
        write_png(shot1, w, h, rgb1)
        print(f"Captured {shot1.name}: {w}x{h}, {stats1}")

        print("Logging in as 'karsa'...")
        for ch in ["k", "a", "r", "s", "a"]:
            qmp.send_keys([ch])
            time.sleep(0.15)
        qmp.send_keys(["ret"])

        time.sleep(post_login_wait)
        w2, h2, rgb2 = qmp.screendump_raw(ppm_tmp)
        stats2 = analyze_rgb(rgb2)
        diff12 = diff_rgb_pct(rgb1, rgb2)
        shot2 = OUT_DIR / "02-karsa-win11-desktop.png"
        write_png(shot2, w2, h2, rgb2)
        print(f"Captured {shot2.name}: {w2}x{h2}, {stats2}, diff_from_dm={diff12:.1f}%")

        print("Launching 17-Module System Settings (Win+I) & Konsole Fish (Win+Enter)...")
        qmp.send_keys(["meta_l", "i"], hold_ms=100)
        time.sleep(app_wait)
        qmp.send_keys(["meta_l", "ret"], hold_ms=100)
        time.sleep(app_wait)
        w3, h3, rgb3 = qmp.screendump_raw(ppm_tmp)
        stats3 = analyze_rgb(rgb3)
        diff23 = diff_rgb_pct(rgb2, rgb3)
        shot3 = OUT_DIR / "03-karsa-settings-and-konsole.png"
        write_png(shot3, w3, h3, rgb3)
        print(f"Captured {shot3.name}: {w3}x{h3}, {stats3}, diff_from_desktop={diff23:.1f}%")

        print("Opening Centered Windows 11 Start Menu (Alt+Space)...")
        qmp.send_keys(["alt", "spc"], hold_ms=100)
        time.sleep(2.0 if has_kvm else 4.0)
        w4, h4, rgb4 = qmp.screendump_raw(ppm_tmp)
        stats4 = analyze_rgb(rgb4)
        diff34 = diff_rgb_pct(rgb3, rgb4)
        shot4 = OUT_DIR / "04-karsa-win11-start-menu.png"
        write_png(shot4, w4, h4, rgb4)
        print(f"Captured {shot4.name}: {w4}x{h4}, {stats4}, diff_from_apps={diff34:.1f}%")

        return 0 if stats1.get("unique_colors", 0) >= 18 else 2
    finally:
        if qmp is not None:
            qmp.close()
        proc.wait(timeout=10)


if __name__ == "__main__":
    raise SystemExit(main())
