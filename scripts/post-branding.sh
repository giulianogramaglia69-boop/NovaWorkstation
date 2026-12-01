#!/usr/bin/env bash
# post-branding.sh — applica logo e wallpaper di Nova Workstation.
#
# Adatta la logica di branding della build a immagini (30-branding.sh):
# gli stessi tre passi girano qui in %post del kickstart, dentro il
# chroot della root installata (che è anche la root che verrà copiata
# su disco dall'installer live, quindi il branding sopravvive
# all'installazione).
#
#   1. Compila i default wallpaper GNOME (90-novaworkstation.gschema.override).
#   2. Compila il logo della schermata GDM (dconf db gdm.d).
#   3. Patcha il gresource del tema GNOME Shell così lo sfondo della
#      schermata di login è il wallpaper Nova Workstation (dconf non
#      può impostare lo sfondo del greeter da GNOME 48).
#
# GNOME 45 ha GNOME 51: il tema è spezzato da GNOME 48 in poi in
# gnome-shell-dark.css / gnome-shell-light.css (+ high-contrast), non
# c'è più un unico gnome-shell.css — lo script patcha ogni variante
# presente, come faceva la versione di origine.
#
# Niente qui è fatale: un passo fallito avverte e continua, così un
# cambiamento upstream del tema non rompe mai l'intero build. Un
# patch gresource fallito ripristina il tema originale.
#
# Richiede che system_files/ sia già stato copiato (post-overlay.sh)
# e che gnome-shell sia installato (arriva con gdm su tutti i DE).

set -euo pipefail

warn() { echo "WARNING (branding): $*" >&2; }

echo "::group:: Nova Workstation branding"

###############################################################################
# 1. Wallpaper default GNOME + lock screen (gschema override)
###############################################################################
if command -v glib-compile-schemas >/dev/null 2>&1; then
    glib-compile-schemas /usr/share/glib-2.0/schemas \
        || warn "glib-compile-schemas failed — GNOME keeps its default wallpaper"
else
    warn "glib-compile-schemas not found — GNOME keeps its default wallpaper"
fi

###############################################################################
# 2. Logo della schermata GDM (dconf)
###############################################################################
if command -v dconf >/dev/null 2>&1 && [[ -f /etc/dconf/db/gdm.d/00-novaworkstation ]]; then
    dconf update || warn "dconf update failed — GDM keeps its default logo"
else
    warn "dconf not found or no GDM branding file — GDM keeps its default logo"
fi

###############################################################################
# 3. Sfondo della schermata GDM (patch del gresource del tema GNOME Shell)
###############################################################################
patch_gdm_background() {
    local gst=/usr/share/gnome-shell/gnome-shell-theme.gresource
    local work rc=0

    [[ -f "${gst}" ]] || { warn "no gnome-shell theme gresource — GDM keeps its default background"; return 0; }
    command -v gresource >/dev/null 2>&1 || { warn "gresource not found — GDM keeps its default background"; return 0; }

    work="$(mktemp -d)" || return 0
    cp "${gst}" "${work}/orig.gresource" || { rm -rf "${work}"; return 0; }

    (
        set +e
        cd "${work}" || exit 1

        # Estrae ogni risorsa, preservando il percorso sotto /org/gnome/shell.
        # Qualsiasi cosa fuori da quel prefisso interrompe il patch
        # (layout del tema sconosciuto).
        while IFS= read -r res; do
            case "${res}" in
                /org/gnome/shell/*) ;;
                *) echo "unexpected resource prefix: ${res}" >&2; exit 1 ;;
            esac
            dest=".${res#/org/gnome/shell}"
            mkdir -p "$(dirname "${dest}")" || exit 1
            gresource extract "${gst}" "${res}" > "${dest}" || exit 1
        done < <(gresource list "${gst}")

        # GNOME 48+ non ha gnome-shell.css: il tema è spezzato in
        # gnome-shell-dark.css / gnome-shell-light.css (+ high-contrast).
        # Patcha ogni variante presente; se non ce n'è nessuna, salta
        # (non fatale).
        css_files=""
        for candidate in gnome-shell.css gnome-shell-dark.css gnome-shell-light.css gnome-shell-high-contrast.css; do
            [[ -f "./theme/${candidate}" ]] && css_files="${css_files} ${candidate}"
        done
        if [[ -z "${css_files}" ]]; then
            echo "no patchable theme CSS found — GDM keeps its default background" >&2
            exit 0
        fi

        # Il wallpaper Nova Workstation diventa lo sfondo del login.
        cp /usr/share/backgrounds/novaworkstation/novaworkstation-dark.jpg ./theme/novaworkstation-login.jpg || exit 1

        # Una regola successiva con la stessa specificità vince, quindi
        # appendere basta anche se il tema ha già una regola
        # #lockDialogGroup.
        for css in ${css_files}; do
            cat >> "./theme/${css}" <<'EOF'

/* Nova Workstation — login-screen background (added at install time). */
#lockDialogGroup {
  background: url(novaworkstation-login.jpg);
  background-size: cover;
  background-repeat: no-repeat;
}
EOF
        done

        # Ricostruisce il bundle dal tree estratto.
        {
            printf '%s\n' '<?xml version="1.0" encoding="UTF-8"?>'
            printf '%s\n' '<gresources>'
            printf '%s\n' '  <gresource prefix="/org/gnome/shell">'
            find . -type f ! -name '*.xml' ! -name 'orig.gresource' | sort | while IFS= read -r f; do
                printf '    <file>%s</file>\n' "${f#./}"
            done
            printf '%s\n' '  </gresource>'
            printf '%s\n' '</gresources>'
        } > gnome-shell-theme.gresource.xml

        glib-compile-resources gnome-shell-theme.gresource.xml || exit 1
        gresource list gnome-shell-theme.gresource | grep -q 'novaworkstation-login.jpg' || exit 1
        cp gnome-shell-theme.gresource "${gst}" || exit 1
        exit 0
    # NB: il subshell DEVE stare in una || list: con `set -e` un
    # subshell fallito nudo ucciderebbe lo script prima di rc=$?.
    ) || rc=$?

    if [[ "${rc}" -ne 0 ]]; then
        cp "${work}/orig.gresource" "${gst}" 2>/dev/null || true
        warn "GDM background patch failed (original theme restored)"
    else
        echo "GDM login background patched (novaworkstation-dark.jpg)"
    fi
    rm -rf "${work}"
    return 0
}

# glib-compile-resources vive in glib2-devel: lo installa solo per
# questo passo e lo rimuove subito dopo, così il sistema resta pulito.
if command -v glib-compile-resources >/dev/null 2>&1; then
    patch_gdm_background
else
    if dnf5 install -y glib2-devel 2>/dev/null; then
        patch_gdm_background
        dnf5 remove -y glib2-devel 2>/dev/null \
            || warn "could not remove glib2-devel (harmless, stays installed)"
    else
        warn "could not install glib2-devel — GDM keeps its default background"
    fi
fi

echo "::endgroup::"
echo "Branding phase complete!"
