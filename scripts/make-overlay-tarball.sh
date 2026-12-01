#!/usr/bin/env bash
# make-overlay-tarball.sh — crea overlay.tar.gz + SHA256SUMS.
#
# L'overlay è il meccanismo di consegna dei file dentro il build ISO:
# la CI compila i binari Rust, questo script impacchetta system_files/
# + binari precompilati + libvosk.so + script %post in un tarball, e
# il %post del kickstart lo scarica da un server HTTP locale
# (http://localhost:8000/overlay.tar.gz) e lo estrae nella root
# installata. Lo stesso flusso vale in locale via Justfile.
#
# Layout del tarball:
#   system_files/   albero da specchiare in / (post-overlay.sh)
#   bin/            nova-ai, novaworkstation-setup, novaworkstation-updates,
#                   novaworkstation-snapshots
#   lib64/          libvosk.so (solo se presente — vedi sotto)
#   scripts/        post-install.sh, post-overlay.sh, post-identity.sh,
#                   post-branding.sh, post-services.sh, post-de.sh,
#                   copr-helpers.sh
#
# Input attesi (percorsi sovrascrivibili via variabili d'ambiente):
#   SYSTEM_FILES   default: <repo>/system_files/          (OBBLIGATORIO)
#   NOVA_AI_BIN    default: <repo>/nova-ai/target/release/nova-ai
#   APPS_BIN_DIR   default: <repo>/novaworkstation-apps/target/release
#   LIBVOSK_PATH   default: <repo>/build-deps/libvosk.so  (OPZIONALE)
#   OUT_DIR        default: <repo>/output
#
# Fallisce rumorosamente (exit 1 con messaggio chiaro) se manca
# system_files/, un binario o uno script: niente placeholder
# silenziosi, niente tarball incompleto. libvosk.so è l'unica eccezione:
# se manca, il tarball viene creato comunque ma con un WARNING ben
# visibile (in quel caso il job CI deve aver compilato NovaAI con
# --no-default-features, senza wake word — vedi post-install.sh).

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SYSTEM_FILES="${SYSTEM_FILES:-${REPO_ROOT}/system_files}"
NOVA_AI_BIN="${NOVA_AI_BIN:-${REPO_ROOT}/nova-ai/target/release/nova-ai}"
APPS_BIN_DIR="${APPS_BIN_DIR:-${REPO_ROOT}/novaworkstation-apps/target/release}"
LIBVOSK_PATH="${LIBVOSK_PATH:-${REPO_ROOT}/build-deps/libvosk.so}"
OUT_DIR="${OUT_DIR:-${REPO_ROOT}/output}"

MISSING=()

# --- Controlli sugli input (niente placeholder silenziosi) -------------
if [[ ! -d "${SYSTEM_FILES}" ]]; then
    MISSING+=("system_files/ directory not found: ${SYSTEM_FILES} (branding files — produced by the branding agent)")
fi
if [[ ! -x "${NOVA_AI_BIN}" ]]; then
    MISSING+=("nova-ai binary not found or not executable: ${NOVA_AI_BIN} (build it first: cargo build --release --locked in nova-ai/)")
fi
for app in novaworkstation-setup novaworkstation-updates novaworkstation-snapshots; do
    if [[ ! -x "${APPS_BIN_DIR}/${app}" ]]; then
        MISSING+=("${app} binary not found or not executable: ${APPS_BIN_DIR}/${app} (build it first: cargo build --release --locked in novaworkstation-apps/)")
    fi
done
for s in post-install.sh post-overlay.sh post-identity.sh post-branding.sh post-services.sh post-de.sh copr-helpers.sh; do
    if [[ ! -f "${REPO_ROOT}/scripts/${s}" ]]; then
        MISSING+=("post script not found: ${REPO_ROOT}/scripts/${s}")
    fi
done

if [[ ${#MISSING[@]} -gt 0 ]]; then
    echo "ERROR: cannot build overlay tarball — missing inputs:" >&2
    for m in "${MISSING[@]}"; do
        echo "  - ${m}" >&2
    done
    exit 1
fi

HAVE_VOSK=0
if [[ -f "${LIBVOSK_PATH}" ]]; then
    HAVE_VOSK=1
else
    echo "WARNING: libvosk.so not found at ${LIBVOSK_PATH} — overlay will be built WITHOUT it; NovaAI must have been compiled with --no-default-features (no wake word)." >&2
fi

# --- Staging ------------------------------------------------------------
STAGE="$(mktemp -d)"
trap 'rm -rf "${STAGE}"' EXIT

mkdir -p "${STAGE}/bin" "${STAGE}/scripts" "${STAGE}/system_files"
cp -a "${SYSTEM_FILES}/." "${STAGE}/system_files/"
cp -a "${REPO_ROOT}/scripts/post-install.sh" "${REPO_ROOT}/scripts/post-overlay.sh" \
      "${REPO_ROOT}/scripts/post-identity.sh" "${REPO_ROOT}/scripts/post-branding.sh" \
      "${REPO_ROOT}/scripts/post-services.sh" "${REPO_ROOT}/scripts/post-de.sh" \
      "${REPO_ROOT}/scripts/copr-helpers.sh" "${STAGE}/scripts/"
install -m 0755 "${NOVA_AI_BIN}" "${STAGE}/bin/nova-ai"
for app in novaworkstation-setup novaworkstation-updates novaworkstation-snapshots; do
    install -m 0755 "${APPS_BIN_DIR}/${app}" "${STAGE}/bin/${app}"
done
if [[ "${HAVE_VOSK}" -eq 1 ]]; then
    mkdir -p "${STAGE}/lib64"
    install -m 0755 "${LIBVOSK_PATH}" "${STAGE}/lib64/libvosk.so"
fi

# Riduci la dimensione: i binari Rust sono grossi, lo strip in staging
# non tocca gli originali.
if command -v strip >/dev/null 2>&1; then
    strip "${STAGE}/bin/"* 2>/dev/null || true
fi

# --- Tarball + checksum --------------------------------------------------
mkdir -p "${OUT_DIR}"
tar --sort=name --owner=0 --group=0 --numeric-owner -czf "${OUT_DIR}/overlay.tar.gz" -C "${STAGE}" .
( cd "${OUT_DIR}" && sha256sum overlay.tar.gz > SHA256SUMS )

echo "Overlay built:"
echo "  ${OUT_DIR}/overlay.tar.gz"
sha256sum "${OUT_DIR}/overlay.tar.gz"
echo "  libvosk included: $([[ "${HAVE_VOSK}" -eq 1 ]] && echo yes || echo NO)"
echo "  contents:"
tar -tzf "${OUT_DIR}/overlay.tar.gz" | sed 's/^/    /'
