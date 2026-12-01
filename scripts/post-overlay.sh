#!/usr/bin/env bash
# post-overlay.sh — copia system_files/ nella radice del sistema.
#
# Adatta la fase di overlay della build a immagini (lì: rsync di
# system_files/ sulla radice dell'immagine). Qui gira in %post del
# kickstart, dentro il chroot della root installata.
#
# Uso: post-overlay.sh <staging-dir>
#   <staging-dir> è la directory in cui è stato estratto
#   overlay.tar.gz; contiene system_files/ come sottodirectory.
#
# Fallisce rumorosamente se system_files/ manca: un overlay assente
# significherebbe un sistema senza .desktop, autostart, branding e
# configurazioni dei compositor.

set -euo pipefail

STAGE="${1:?Usage: post-overlay.sh <staging-dir>}"
ROOT_DIR="${ROOT_DIR:-/}"

SRC="${STAGE}/system_files"
if [[ ! -d "${SRC}" ]]; then
    echo "ERROR (post-overlay): system_files/ not found in staging dir: ${STAGE}" >&2
    echo "The overlay tarball was built without branding files — rebuild it with just make-overlay." >&2
    exit 1
fi

echo "::group:: Overlay system_files/ -> ${ROOT_DIR}"
if command -v rsync >/dev/null 2>&1; then
    rsync -aK "${SRC}/" "${ROOT_DIR}/"
else
    echo "rsync not found, falling back to cp -a" >&2
    cp -a "${SRC}/." "${ROOT_DIR}/"
fi
echo "::endgroup::"
echo "Overlay copied."
