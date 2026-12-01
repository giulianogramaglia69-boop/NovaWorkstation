# Nova Workstation — COSMIC (Fedora Workstation 45)
#
# COSMIC 1.10.0 nei repository ufficiali F45 (verificato 2026-12-01:
# cosmic-session 1.10.0 in repodata; gruppo cosmic-desktop presente
# nei comps F45). Il gruppo tira cosmic-session e il core desktop
# (comp, panel, launcher, settings, greeter, portal). Wayland-only.
# Il greeter COSMIC viene disabilitato da post-services.sh: GDM resta
# l'unico display manager. Nessun repository di terze parti.

%include novaworkstation-base.ks

%packages
@cosmic-desktop
%end

%post --log=/root/novaworkstation-post-cosmic.log
bash /tmp/nw-overlay/scripts/post-identity.sh cosmic
bash /tmp/nw-overlay/scripts/post-de.sh cosmic
rm -rf /tmp/nw-overlay /tmp/overlay.tar.gz
%end
