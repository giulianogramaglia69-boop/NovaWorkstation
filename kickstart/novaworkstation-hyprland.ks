# Nova Workstation — Hyprland + Dux Shell (Fedora Workstation 45)
#
# Pacchetti ufficiali qui sotto; Hyprland 0.57.0 e compagni arrivano
# dal COPR sdegler/hyprland e Dux Shell (dms, quickshell, matugen) dal
# COPR duxlabs/dms, installati in %post da post-de.sh — i repository
# restano ABILITATI dopo l'installazione (decisione del coordinatore:
# servono per gli aggiornamenti).

%include novaworkstation-base.ks

%packages
alacritty
waybar
wofi
gnome-software
xwayland-satellite
xdg-desktop-portal-gtk
pipewire
wireplumber
lxpolkit
gnome-keyring
%end

%post --log=/root/novaworkstation-post-hyprland.log
bash /tmp/nw-overlay/scripts/post-identity.sh hyprland
bash /tmp/nw-overlay/scripts/post-de.sh hyprland
rm -rf /tmp/nw-overlay /tmp/overlay.tar.gz
%end
