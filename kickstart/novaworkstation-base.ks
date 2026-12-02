# Nova Workstation — kickstart di base (live ISO, Fedora Workstation 45)
#
# Definisce il sistema comune a tutti e cinque i desktop: lingua e
# tastiera italiane, fuso orario, rete, partizionamento btrfs, pacchetti
# di base di Fedora Workstation + tool condivisi, e il %post che scarica
# l'overlay tarball (system_files + binari Rust + script) da un server
# HTTP locale e lancia post-install.sh.
#
# I kickstart per-DE (novaworkstation-<de>.ks) fanno %include di questo
# file e aggiungono solo i pacchetti/gruppi del loro desktop e un %post
# con le installazioni specifiche del DE (COPR/Terra) e l'identità.
#
# NOTA SULL'ORIGINE: i kickstart ufficiali Fedora 45 non erano
# scaricabili al momento della stesura (pagure.io è stato dismesso nel
# 2026: il progetto fedora-kickstarts è un archivio statico, i raw URL
# rispondono 404 e il clone git si interrompe). Questo file è quindi
# scritto da zero seguendo la struttura standard dei live kickstart
# Fedora (gruppi comps verificati contro la repodata F45 del
# 2026-12-01). Il primo build con lorax è la validazione vera.
#
# NOTA SUL PARTIZIONAMENTO: clearpart + autopart --type=btrfs servono
# al futuro backend snapshot basato su snapper (il sottovolume root
# btrfs è il prerequisito). --nohome tiene un unico volume root; la
# home separata complicherebbe il rollback. Per l'installazione da live
# ISO, Anaconda usa comunque i suoi default se l'utente sceglie il
# partizionamento automatico in interfaccia grafica.

lang it_IT.UTF-8
keyboard it
timezone Europe/Rome --utc
network --bootproto=dhcp --device=link --activate
rootpw --lock --iscrypted locked
user --groups=wheel --name=liveuser --password="" --gecos="Live System User" --homedir=/home/liveuser
selinux --enforcing
firewall --enabled --service=mdns,ssh
bootloader --timeout=1
clearpart --all --initlabel
autopart --type=btrfs --nohome
services --enabled=NetworkManager

%packages --excludedocs
@core
@hardware-support
@standard
@fonts
@multimedia
@networkmanager-submodules
@printing
@workstation-product

# Tool condivisi (stessa lista della variante a immagini, adattata):
# just (entry point), fastfetch (identità a terminale), brightnessctl
# (NovaAI set_brightness), pipewire-utils (pw-record, input vocale
# NovaAI), libsecret (secret-tool, store API key NovaAI), distrobox,
# grim (screenshot NovaAI), flatpak, firefox (browser headless NovaAI
# via WebDriver), bubblewrap (sandbox bwrap NovaAI), upower (batteria,
# watcher NovaAI), libnotify (notify-send), lxpolkit (agente polkit:
# GNOME ce l'ha in gnome-shell, COSMIC e i tiling no), gtk4-layer-shell
# (libreria runtime di NovaAI: il tab usa gtk4-layer-shell, senza di
# essa il binario non parte sulla ISO).
just
fastfetch
brightnessctl
pipewire-utils
libsecret
gtk4-layer-shell
distrobox
grim
flatpak
firefox
bubblewrap
upower
libnotify
lxpolkit
# Power daemon: Fedora 41+ usa tuned-ppd di default; i due confliggono.
# Escludiamo tuned-ppd qui e installiamo power-profiles-daemon; lo
# script post-services.sh rifà lo swap in modo condizionato nel caso
# tuned-ppd rientri da un altro gruppo.
-tuned-ppd
power-profiles-daemon

# Strumenti necessari al %post e al boot live.
curl
rsync
glib2
dconf
dracut-live
livesys-scripts
%end

%post --log=/root/novaworkstation-post.log
set -x

# L'overlay tarball (system_files/ + binari Rust precompilati +
# libvosk.so + script %post) è servito via HTTP locale dal sistema che
# lancia livemedia-creator (python3 -m http.server 8000, vedi Justfile
# e workflow CI). Richiede --no-virt: con la VM di default, localhost
# sarebbe la VM e non l'host che serve il tarball.
OVERLAY_URL="http://localhost:8000/overlay.tar.gz"
if ! curl -fsSL "${OVERLAY_URL}" -o /tmp/overlay.tar.gz; then
    echo "ERROR: cannot download overlay tarball from ${OVERLAY_URL}" >&2
    echo "Is the overlay HTTP server running? (just make-overlay, then serve output/ on port 8000)" >&2
    exit 1
fi
mkdir -p /tmp/nw-overlay
tar -xzf /tmp/overlay.tar.gz -C /tmp/nw-overlay
bash /tmp/nw-overlay/scripts/post-install.sh /tmp/nw-overlay

# Autologin della sessione live come liveuser (standard dei live
# Fedora: la password dell'utente live è vuota, il login passa
# dall'autologin, non dalla password). All'installazione su disco
# Anaconda rimuove l'utente live e questa configurazione va verificata
# al primo boot installato — vedi README, "da validare".
mkdir -p /etc/gdm
cat > /etc/gdm/custom.conf <<'EOF'
[daemon]
AutomaticLoginEnable=True
AutomaticLogin=liveuser
[security]
[xdmcp]
[chooser]
[debug]
EOF
# NOTA: /tmp/nw-overlay NON viene rimosso qui: i %post dei kickstart
# per-DE ne hanno ancora bisogno (post-identity.sh, post-de.sh).
# La pulizia è l'ultima riga di ogni kickstart per-DE.
%end
