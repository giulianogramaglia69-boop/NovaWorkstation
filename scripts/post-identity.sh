#!/usr/bin/env bash
# post-identity.sh — imposta l'identità di Nova Workstation.
#
# Sostituisce la fase di identità della build a immagini (lì: riscrive
# /usr/lib/os-release da zero e scrive image-info.json). Su Fedora
# Workstation classica /usr/lib/os-release è posseduto dal pacchetto
# fedora-release-workstation, quindi qui NON riscriviamo il file da
# zero: manteniamo tutte le chiavi esistenti e sovrascriviamo solo
# quelle di identità. Scrive inoltre /usr/share/novaworkstation/
# release.json con le informazioni di build.
#
# Uso: post-identity.sh <de>
#   <de> è gnome | cosmic | hyprland | mangowc | niri.
#
# CAVEAT — LEGGERE: gli aggiornamenti del pacchetto fedora-release
# (o fedora-release-workstation) possono SOVRASCRIVERE
# /usr/lib/os-release e riportare NAME / VARIANT_ID ai valori Fedora
# standard. È un comportamento noto e accettato per ora: l'identità
# "vera" sopravvive in /usr/share/novaworkstation/release.json, che
# nessun pacchetto Fedora tocca. La soluzione pulita a lungo termine
# è un pacchetto novaworkstation-release che faccia override di
# os-release (da valutare; non implementata in questa fase).

set -euo pipefail

DE="${1:?Usage: post-identity.sh <de>}"
ROOT_DIR="${ROOT_DIR:-/}"

case "${DE}" in
    gnome)    DE_LABEL="GNOME" ;;
    cosmic)   DE_LABEL="COSMIC" ;;
    hyprland) DE_LABEL="Hyprland" ;;
    mangowc)  DE_LABEL="MangoWC" ;;
    niri)     DE_LABEL="Niri" ;;
    *)
        echo "ERROR (post-identity): unknown DE: ${DE}" >&2
        exit 1
        ;;
esac

OS_RELEASE="${ROOT_DIR}/usr/lib/os-release"
if [[ ! -f "${OS_RELEASE}" ]]; then
    echo "ERROR (post-identity): ${OS_RELEASE} not found — is fedora-release-workstation installed?" >&2
    exit 1
fi

# Imposta una chiave in os-release: sostituisce la riga se esiste,
# altrimenti la appende. ID resta "fedora" di proposito: gli strumenti
# che riconoscono la base (GNOME Software, dnf system-upgrade, ...)
# continuano a vedere una Fedora Workstation 45.
set_os_release_key() {
    local key="$1" value="$2"
    if grep -q "^${key}=" "${OS_RELEASE}"; then
        sed -i "s|^${key}=.*|${key}=${value}|" "${OS_RELEASE}"
    else
        echo "${key}=${value}" >> "${OS_RELEASE}"
    fi
}

set_os_release_key NAME '"Nova Workstation"'
set_os_release_key PRETTY_NAME "\"Nova Workstation 45 (${DE_LABEL})\""
set_os_release_key VARIANT '"Nova Workstation"'
set_os_release_key VARIANT_ID "novaworkstation-${DE}"
set_os_release_key LOGO "novaworkstation-logo"

echo "os-release identity set: VARIANT_ID=novaworkstation-${DE}"

# release.json — identità di build che nessun pacchetto Fedora tocca.
RELEASE_DIR="${ROOT_DIR}/usr/share/novaworkstation"
mkdir -p "${RELEASE_DIR}"
GNOME_VERSION="$(rpm -q --queryformat '%{VERSION}' gnome-shell 2>/dev/null || echo unknown)"
BUILD_DATE="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
cat > "${RELEASE_DIR}/release.json" <<EOF
{
  "name": "Nova Workstation",
  "variant_id": "novaworkstation-${DE}",
  "desktop": "${DE}",
  "desktop_label": "${DE_LABEL}",
  "fedora_version": "45",
  "gnome_version": "${GNOME_VERSION}",
  "build_date": "${BUILD_DATE}"
}
EOF
echo "release.json written: ${RELEASE_DIR}/release.json"
