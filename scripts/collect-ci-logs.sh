#!/usr/bin/env bash
set -euo pipefail

LOGS_DIR="${1:-artifacts/logs}"
ART_DIR="${2:-artifacts}"

mkdir -p "${LOGS_DIR}"

ERRORS_LOG="${LOGS_DIR}/errors.log"
WARNINGS_LOG="${LOGS_DIR}/warnings.log"
COMPLETE_LOG="${LOGS_DIR}/complete.log"
STAGE_STATUS="${LOGS_DIR}/stage-status.txt"

NOW_UTC="$(date -u '+%Y-%m-%d %H:%M:%S UTC')"
GIT_SHA="$(git rev-parse --short HEAD 2>/dev/null || echo 'uncommitted')"

# 1. Generate errors.log
{
    echo "============================================================"
    echo "KarsaOS 1.0 (Nusantara) — CI Error Report"
    echo "Timestamp : ${NOW_UTC}"
    echo "Commit    : ${GIT_SHA}"
    echo "============================================================"
    echo ""
    if [ -f "${STAGE_STATUS}" ]; then
        echo "--- Status Tahapan Build ---"
        cat "${STAGE_STATUS}"
        echo ""
    fi

    echo "--- Error yang Terdeteksi ---"
    MATCHES="$(grep -rnE '(^error(\[E[0-9]+\])?:|^E: |^FATAL:|ERROR:|not found$|Command exited with code [^0])' "${LOGS_DIR}"/0*.log 2>/dev/null || true)"
    if [ -n "${MATCHES}" ]; then
        echo "${MATCHES}"
    else
        echo "[CLEAN] 0 error ditemukan pada seluruh tahapan build."
    fi
} > "${ERRORS_LOG}"

# 2. Generate warnings.log
{
    echo "============================================================"
    echo "KarsaOS 1.0 (Nusantara) — CI Warning Report"
    echo "Timestamp : ${NOW_UTC}"
    echo "Commit    : ${GIT_SHA}"
    echo "============================================================"
    echo ""
    WARN_MATCHES="$(grep -rnE '(^warning:|^W: |WARN:|xorriso : WARNING|dpkg-architecture: warning)' "${LOGS_DIR}"/0*.log 2>/dev/null || true)"
    if [ -n "${WARN_MATCHES}" ]; then
        WARN_COUNT="$(printf '%s\n' "${WARN_MATCHES}" | wc -l)"
        echo "Total peringatan ditemukan: ${WARN_COUNT}"
        echo ""
        echo "${WARN_MATCHES}"
    else
        echo "[CLEAN] 0 warning ditemukan pada seluruh tahapan build."
    fi
} > "${WARNINGS_LOG}"

ERR_COUNT="$(grep -cE '(^|/)0[0-9].*\.log:' "${ERRORS_LOG}" || true)"
WARN_COUNT="$(grep -cE '(^|/)0[0-9].*\.log:' "${WARNINGS_LOG}" || true)"

# 3. Generate complete.log
{
    echo "============================================================"
    echo "KarsaOS 1.0 (Nusantara) — Complete Build & Verification Log"
    echo "Timestamp : ${NOW_UTC}"
    echo "Commit    : ${GIT_SHA}"
    echo "Runner OS : $(uname -a)"
    echo "============================================================"
    echo ""
    echo "--- Ringkasan Status Tahapan ---"
    if [ -f "${STAGE_STATUS}" ]; then
        cat "${STAGE_STATUS}"
    else
        echo "(stage-status.txt tidak tersedia)"
    fi
    echo ""
    echo "Ringkasan Diagnostik: Errors=${ERR_COUNT} | Warnings=${WARN_COUNT}"
    echo ""
    echo "--- Artefak Biner KarsaDE (Debian 12 Bookworm) ---"
    if ls "${ART_DIR}"/binaries/karsa-* >/dev/null 2>&1; then
        ls -lh "${ART_DIR}"/binaries/
        echo ""
        (cd "${ART_DIR}/binaries" && sha256sum karsa-* 2>/dev/null || true)
    else
        echo "(Biner belum tersedia)"
    fi
    echo ""
    echo "--- Artefak ISO & Checksum ---"
    if [ -f "${ART_DIR}/iso/karsa-os-1.0-amd64.iso" ]; then
        ls -lh "${ART_DIR}/iso/"
        cat "${ART_DIR}/iso/SHA256SUMS.txt" 2>/dev/null || true
    else
        echo "(ISO belum dihasilkan)"
    fi
    echo ""
    echo "--- Screenshot Verifikasi QEMU ---"
    if ls "${ART_DIR}"/screenshots/*.png >/dev/null 2>&1; then
        ls -lh "${ART_DIR}"/screenshots/*.png
    else
        echo "(Screenshot QEMU tidak tersedia)"
    fi
    echo ""
    echo "============================================================"
    echo "LOG LENGKAP PER TAHAP"
    echo "============================================================"
    for f in "${LOGS_DIR}"/0*.log; do
        if [ -f "$f" ]; then
            echo ""
            echo ">>> FILE: $(basename "$f") <<<"
            cat "$f"
        fi
    done
} > "${COMPLETE_LOG}"

echo "Logs generated: errors=${ERR_COUNT}, warnings=${WARN_COUNT}"
ls -lh "${ERRORS_LOG}" "${WARNINGS_LOG}" "${COMPLETE_LOG}"
