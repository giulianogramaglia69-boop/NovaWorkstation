#!/usr/bin/env bash
# post-services.sh — display manager, power daemon, repository Flatpak.
#
# Adatta la logica servizi della build a immagini
# (20-packages-and-services.sh per GDM + 90-cleanup.sh per Flatpak):
#   - GDM è l'unico display manager su tutti e cinque i DE: disabilita
#     lightdm / cosmic-greeter se presenti, azzera il symlink
#     display-manager.service e abilita gdm.service.
#   - Solo Flathub come remote Flatpak: disabilita e maschera
#     flatpak-add-fedora-repos.service e rimuove il file unit, così il
#     remote Flatpak Fedora non viene aggiunto al primo avvio
#     (decisione ereditata dalla variante a immagini).
#   - Swap tuned-ppd -> power-profiles-daemon condizionato alla
#     presenza di tuned-ppd (i due confliggono: tuned-ppd fornisce lo
#     stesso servizio ppd). Il kickstart base esclude già tuned-ppd in
#     %packages; questo è il paracadute se rientra da un altro gruppo.
#   - Pulizia finale della cache dnf (il sistema installato parte
#     senza cache di build).
#
# Gira in %post del kickstart, dentro il chroot della root installata.
# `systemctl enable/disable` qui lavora offline (crea symlink), non
# richiede systemd in esecuzione.

set -euo pipefail

echo "::group:: Services (GDM, power daemon, Flatpak remote)"

# GDM unico display manager. Un desktop può portare il proprio display
# manager il cui %post reclama per primo l'alias display-manager.service
# (COSMIC porta cosmic-greeter): disabilitare gli altri e togliere il
# symlink dell'alias prima di abilitare GDM evita il rifiuto.
for other_dm in lightdm cosmic-greeter; do
    systemctl disable "${other_dm}.service" 2>/dev/null || true
done
rm -f /etc/systemd/system/display-manager.service
systemctl enable gdm.service
echo "gdm.service enabled (sole display manager)"

# Solo Flathub: il remote Flatpak Fedora non deve essere aggiunto.
if systemctl list-unit-files flatpak-add-fedora-repos.service >/dev/null 2>&1; then
    systemctl disable flatpak-add-fedora-repos.service 2>/dev/null || true
    systemctl mask flatpak-add-fedora-repos.service 2>/dev/null || true
fi
rm -f /usr/lib/systemd/system/flatpak-add-fedora-repos.service \
      /etc/systemd/system/flatpak-add-fedora-repos.service
echo "flatpak-add-fedora-repos.service disabled, masked and removed"

# Power daemon: tuned-ppd (default Fedora 41+) vs power-profiles-daemon
# (quello che NovaAI usa via powerprofilesctl). Swap solo se tuned-ppd
# è presente; altrimenti installa power-profiles-daemon se manca.
if rpm -q tuned-ppd >/dev/null 2>&1; then
    dnf5 swap -y tuned-ppd power-profiles-daemon
    echo "swapped tuned-ppd -> power-profiles-daemon"
elif ! rpm -q power-profiles-daemon >/dev/null 2>&1; then
    dnf5 install -y power-profiles-daemon
    echo "installed power-profiles-daemon"
else
    echo "power-profiles-daemon already present, tuned-ppd absent"
fi

dnf5 clean all 2>/dev/null || true

echo "::endgroup::"
echo "Services phase complete!"
