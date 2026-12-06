#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

echo "=== [1/3] Building karsa-builder:bookworm ==="
docker build --network=host -t karsa-builder:bookworm -f "${SCRIPT_DIR}/Dockerfile.builder" "${SCRIPT_DIR}"

echo "=== [2/3] Testing & compiling KarsaOS Rust workspace ==="
docker run --rm --network=host \
    -v "${ROOT_DIR}:/workspace" \
    -v karsa-cargo-cache:/usr/local/cargo/registry \
    karsa-builder:bookworm \
    bash -c "cargo test --workspace && cargo build --release --workspace"

echo "=== [3/3] Building Debian 12 Bookworm Rootfs & Hybrid VMware ISO ==="
docker run --rm --privileged --network=host \
    -v "${ROOT_DIR}:/workspace" \
    karsa-builder:bookworm \
    bash /workspace/distro/build-rootfs.sh
