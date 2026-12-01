# Nova Workstation — MangoWC + Dux Shell (Fedora Workstation 45)
#
# Pacchetti ufficiali qui sotto; il compositor MangoWC (pacchetto
# mangowm 0.19.0) arriva dal repository Terra di Fyra Labs e Dux Shell
# (dms, quickshell, matugen) dal COPR duxlabs/dms, installati in %post
# da post-de.sh — i repository restano ABILITATI dopo l'installazione
# (decisione del coordinatore: servono per gli aggiornamenti).
# post-de.sh appende anche le righe exec_once di autostart a
# /etc/mango/config.conf (il file di default del pacchetto non ne ha).

%include novaworkstation-base.ks

%packages
alacritty
waybar
wofi
swaybg
gnome-software
xwayland-satellite
xdg-desktop-portal-wlr
xdg-desktop-portal-gtk
pipewire
wireplumber
lxpolkit
gnome-keyring
%end

%post --log=/root/novaworkstation-post-mangowc.log
bash /tmp/nw-overlay/scripts/post-identity.sh mangowc
bash /tmp/nw-overlay/scripts/post-de.sh mangowc
rm -rf /tmp/nw-overlay /tmp/overlay.tar.gz
%end
