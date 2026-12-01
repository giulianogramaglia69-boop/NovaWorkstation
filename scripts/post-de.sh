#!/usr/bin/env bash
# post-de.sh — installazioni specifiche del desktop in %post.
#
# Uso: post-de.sh <de>
#   <de> è gnome | cosmic | hyprland | mangowc | niri.
#
# Gira come secondo %post dei kickstart per-DE, DOPO il %post di base
# (che ha scaricato l'overlay in /tmp/nw-overlay): qui i COPR e Terra
# sono già disponibili tramite copr-helpers.sh e dnf.
#
# I repository di terze parti restano ABILITATI dopo l'installazione
# (decisione del coordinatore): servono per gli aggiornamenti di
# Hyprland, Dux Shell e MangoWC.
#
#   gnome / cosmic: nessun repository di terze parti, nessun passo.
#   hyprland: COPR sdegler/hyprland + COPR duxlabs/dms.
#   mangowc:  Terra (terra-release + mangowm) + COPR duxlabs/dms +
#             righe exec_once di autostart in /etc/mango/config.conf.
#   niri:     COPR duxlabs/dms.

set -euo pipefail

DE="${1:?Usage: post-de.sh <de>}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# shellcheck source=/dev/null
source "${SCRIPT_DIR}/copr-helpers.sh"

case "${DE}" in
    gnome|cosmic)
        echo "No third-party installs for ${DE}."
        ;;
    hyprland)
        # Hyprland non è nei repository Fedora 45: COPR sdegler/hyprland
        # (0.57.0 + compagni). Dux Shell dal COPR duxlabs/dms.
        copr_install_persistent "sdegler/hyprland" \
            hyprland hyprlock hypridle hyprpaper xdg-desktop-portal-hyprland
        copr_install_persistent "duxlabs/dms" dms quickshell matugen
        ;;
    niri)
        # Dux Shell dal COPR duxlabs/dms.
        copr_install_persistent "duxlabs/dms" dms quickshell matugen
        ;;
    mangowc)
        # MangoWC non è nei repository Fedora: Terra (Fyra Labs).
        # terra-release installa il file .repo (che resta abilitato);
        # poi il pacchetto è `mangowm` (non `mangowc`).
        dnf5 install -y --nogpgcheck \
            --repofrompath "terra,https://repos.fyralabs.com/terra45" \
            terra-release
        dnf5 install -y mangowm
        # Dux Shell dal COPR duxlabs/dms.
        copr_install_persistent "duxlabs/dms" dms quickshell matugen
        # Il config.conf di default del pacchetto non ha righe di
        # autostart: niente avvia Dux Shell, wallpaper, NovaAI, polkit
        # o setup al primo avvio su questo DE. Le appendiamo (con
        # guardia: se il file manca, solo warning — non deve fallire
        # l'intero build).
        if [[ -f /etc/mango/config.conf ]]; then
            if ! grep -q '^exec_once=nova-ai$' /etc/mango/config.conf; then
                {
                    echo ""
                    echo "# Nova Workstation: Dux Shell, wallpaper, NovaAI, polkit agent and first-run setup autostart."
                    echo "exec_once=dms run"
                    echo "exec_once=swaybg -m fill -i /usr/share/backgrounds/novaworkstation/novaworkstation-dark.jpg"
                    echo "exec_once=nova-ai"
                    echo "exec_once=lxpolkit"
                    echo "exec_once=novaworkstation-setup --first-run"
                } >> /etc/mango/config.conf
                echo "MangoWC autostart lines appended to /etc/mango/config.conf"
            fi
        else
            echo "WARNING (post-de): /etc/mango/config.conf not found; Dux Shell/NovaAI autostart not wired on MangoWC" >&2
        fi
        ;;
    *)
        echo "ERROR (post-de): unknown DE: ${DE}" >&2
        exit 1
        ;;
esac

echo "DE phase complete for ${DE}."
