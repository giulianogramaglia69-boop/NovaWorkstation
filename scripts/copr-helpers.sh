#!/usr/bin/bash
# COPR helpers — Nova Workstation variant.
#
# Adattato dalla variante a immagini immutabili (build/copr-helpers.sh):
# lì il repository veniva abilitato solo per l'installazione e subito
# disabilitato (copr_install_isolated), perché su un'immagine
# immutabile i repository di terze parti non devono sopravvivere.
#
# Su Nova Workstation i repository DEVONO restare abilitati dopo
# l'installazione: Hyprland, Dux Shell e MangoWC si aggiornano con dnf
# come tutti gli altri pacchetti, e disabilitare il repository li
# congelerebbe alla versione del build. Per questo la funzione
# principale qui è copr_install_persistent: enable + install, e il
# repository resta attivo. copr_install_isolated è tenuta per gli
# installi una-tantum in cui non si vuole lasciare il repository
# abilitato (al momento non usata da nessuno script di build).
#
# Entrambe le funzioni richiedono dnf5 e accesso di rete.

set -euo pipefail

# copr_install_persistent <copr> <pkg...>
# Abilita il COPR, installa i pacchetti e LASCIA il repository abilitato.
copr_install_persistent() {
    local copr_name="$1"
    shift
    local packages=("$@")

    if [[ ${#packages[@]} -eq 0 ]]; then
        echo "ERROR: No packages specified for copr_install_persistent" >&2
        return 1
    fi

    echo "Installing ${packages[*]} from COPR ${copr_name} (persistent repo)"
    dnf5 -y copr enable "${copr_name}"
    dnf5 -y install "${packages[@]}"
    echo "Installed ${packages[*]} from ${copr_name} (repo left enabled)"
}

# copr_install_isolated <copr> <pkg...>
# Abilita il COPR solo per l'installazione, poi lo disabilita di nuovo.
# Variante ereditata dalla build a immagini; su Nova Workstation non
# è la scelta di default (vedi nota in testa al file).
copr_install_isolated() {
    local copr_name="$1"
    shift
    local packages=("$@")

    if [[ ${#packages[@]} -eq 0 ]]; then
        echo "ERROR: No packages specified for copr_install_isolated" >&2
        return 1
    fi

    local repo_id="copr:copr.fedorainfracloud.org:${copr_name//\//:}"

    echo "Installing ${packages[*]} from COPR ${copr_name} (isolated)"
    dnf5 -y copr enable "${copr_name}"
    dnf5 -y copr disable "${copr_name}"
    dnf5 -y install --enablerepo="${repo_id}" "${packages[@]}"
    echo "Installed ${packages[*]} from ${copr_name}"
}
