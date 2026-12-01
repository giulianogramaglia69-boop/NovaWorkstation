# Nova Workstation — GNOME (Fedora Workstation 45)
#
# GNOME 51 (verificato 2026-12-01 contro la repodata F45 release:
# gnome-shell 51.0-1.fc45, gdm 51.0). Il gruppo @gnome-desktop porta
# l'intero desktop; gnome-tweaks è l'unico extra.
# Nessun repository di terze parti per questo DE.

%include novaworkstation-base.ks

%packages
@gnome-desktop
gnome-tweaks
%end

%post --log=/root/novaworkstation-post-gnome.log
bash /tmp/nw-overlay/scripts/post-identity.sh gnome
bash /tmp/nw-overlay/scripts/post-de.sh gnome
rm -rf /tmp/nw-overlay /tmp/overlay.tar.gz
%end
