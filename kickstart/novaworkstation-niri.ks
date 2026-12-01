# Nova Workstation — Niri + Dux Shell (Fedora Workstation 45)
#
# Pacchetti ufficiali qui sotto; Dux Shell (dms, quickshell, matugen)
# arriva dal COPR duxlabs/dms, installato in %post da post-de.sh — il
# repository resta ABILITATO dopo l'installazione (decisione del
# coordinatore: serve per gli aggiornamenti).
# Nota: in kickstart le weak dependencies vengono installate di
# default, quindi le dipendenze deboli di niri (alacritty, fuzzel,
# swaylock, waybar, ...) elencate qui esplicitamente sono ridondanti
# ma innocue — tenute per parità con la lista di origine.

%include novaworkstation-base.ks

%packages
niri
alacritty
fuzzel
swaylock
swaybg
waybar
gnome-software
xdg-desktop-portal-gnome
xdg-desktop-portal-gtk
xwayland-satellite
pipewire
wireplumber
lxpolkit
gnome-keyring
%end

%post --log=/root/novaworkstation-post-niri.log
bash /tmp/nw-overlay/scripts/post-identity.sh niri
bash /tmp/nw-overlay/scripts/post-de.sh niri
rm -rf /tmp/nw-overlay /tmp/overlay.tar.gz
%end
