#!/usr/bin/env bash
# post-install.sh — entry point del %post del kickstart base.
#
# Uso: post-install.sh <staging-dir>
#   <staging-dir> è la directory in cui è stato estratto
#   overlay.tar.gz (in %post: /tmp/nw-overlay). Contiene:
#     system_files/   albero da specchiare in /
#     bin/            nova-ai, novaworkstation-setup/updates/snapshots
#     lib64/          libvosk.so (opzionale)
#     scripts/        questi script (post-*.sh, copr-helpers.sh)
#
# Ordine dei passi:
#   1. post-overlay.sh — copia system_files/ in /
#   2. installa i binari Rust in /usr/bin (0755)
#   3. installa libvosk.so in /usr/lib64 + ldconfig (se presente nel
#      tarball; se assente, NovaAI gira senza wake word — vedi sotto)
#   4. post-branding.sh — wallpaper, logo GDM, sfondo login
#   5. post-services.sh — GDM unico DM, solo Flathub, power daemon
#   6. installa BoxBuddy da Flathub (system scope)
#
# NON imposta l'identità (post-identity.sh) e NON fa gli install
# specifici del DE (post-de.sh): quelli girano nel %post del kickstart
# per-DE, che conosce il desktop. NON rimuove la staging dir: la
# pulizia è l'ultima riga di ogni kickstart per-DE.
#
# libvosk: se il tarball non contiene libvosk.so, l'installazione
# prosegue ma NovaAI è stato compilato SENZA la feature wake word
# (il job CI compila con --no-default-features in quel caso, e la UI
# lo segnala). Se invece il binario è stato compilato CON wake word
# ma la libreria manca, nova-ai non si avvia: il contratto è che il
# job CI scarichi libvosk PRIMA di compilare e lo includa nel tarball
# — make-overlay-tarball.sh avverte rumorosamente se manca.

set -euo pipefail

STAGE="${1:?Usage: post-install.sh <staging-dir>}"
ROOT_DIR="${ROOT_DIR:-/}"
SCRIPT_DIR="${STAGE}/scripts"

for s in post-overlay.sh post-branding.sh post-services.sh; do
    if [[ ! -f "${SCRIPT_DIR}/${s}" ]]; then
        echo "ERROR (post-install): missing script in overlay: ${SCRIPT_DIR}/${s}" >&2
        exit 1
    fi
done

echo "=== Nova Workstation post-install (staging: ${STAGE}) ==="

# 1. Overlay: system_files/ -> /
bash "${SCRIPT_DIR}/post-overlay.sh" "${STAGE}"

# 2. Binari Rust -> /usr/bin.
for bin in nova-ai novaworkstation-setup novaworkstation-updates novaworkstation-snapshots; do
    src="${STAGE}/bin/${bin}"
    if [[ ! -x "${src}" ]]; then
        echo "ERROR (post-install): missing binary in overlay: ${src}" >&2
        exit 1
    fi
    install -m 0755 "${src}" "${ROOT_DIR}/usr/bin/${bin}"
    echo "installed /usr/bin/${bin}"
done

# 3. libvosk (wake word "Ehi Nova") — opzionale, vedi nota in testa.
if [[ -f "${STAGE}/lib64/libvosk.so" ]]; then
    install -m 0755 "${STAGE}/lib64/libvosk.so" "${ROOT_DIR}/usr/lib64/libvosk.so"
    ldconfig
    echo "libvosk installed in /usr/lib64 — wake word enabled"
else
    echo "WARNING (post-install): no libvosk.so in overlay — NovaAI runs WITHOUT the wake-word feature" >&2
fi

# 4. Branding (non fatale per passo: avverte e continua).
bash "${SCRIPT_DIR}/post-branding.sh"

# 5. Servizi.
bash "${SCRIPT_DIR}/post-services.sh"

# 6. BoxBuddy da Flathub (system scope). Fatale se fallisce: un
# Flatpak mezzo installato è peggio di un build fallito — l'errore
# dice quale app si è rotta. Il remote Flathub arriva da system_files/
# (flathub.flatpakrepo); il remote-add è un fallback.
echo "::group:: Preinstall Flatpaks (BoxBuddy)"
flatpak remote-add --if-not-exists --system flathub https://dl.flathub.org/repo/flathub.flatpakrepo
if ! flatpak install --system -y flathub io.github.dvlv.boxbuddyrs; then
    echo "ERROR (post-install): BoxBuddy install from Flathub failed (app id io.github.dvlv.boxbuddyrs)" >&2
    exit 1
fi
flatpak list --system --app --columns=application,version | grep -F io.github.dvlv.boxbuddyrs || {
    echo "ERROR (post-install): BoxBuddy not found after install" >&2
    exit 1
}
echo "::endgroup::"

echo "=== Nova Workstation post-install complete ==="
