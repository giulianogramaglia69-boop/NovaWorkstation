# Analisi tecnica di NovaOS — base per la variante "Nova Workstation"

> **Scopo:** rapporto tecnico di sola lettura sul repository NovaOS (`~/workspace/NovaOS/`, repo pubblico `giulianogramaglia69-boop/NovaOS`, GPLv3) per costruire una variante **Nova Workstation** su **Fedora Workstation 45 classica** (dnf, installazione normale via kickstart + live ISO con lorax/livemedia-creator) invece che rpm-ostree/Atomic.
>
> **Data analisi:** 1 dicembre 2026 — stato del repo: immagini pubblicate su GHCR ai tag `:45` e `:45.20261127`. **NovaOS non è mai stata avviata**: nessun primo boot, nessuna verifica su sistema reale di flussi pkexec, `bootc switch`, deploy/rollback, formato di `ostree admin status`, conflitti `ffmpeg-free`. Tutto ciò che nel repo è marcato "verificato" è verificato solo contro repodata/CI, non contro un sistema avviato.
>
> **Metodo:** lettura diretta di tutti i file sorgente (esclusi `.git/` e `*/target/`). I numeri di riga citati si riferiscono allo stato del repo al momento dell'analisi. Occorrenze testuali: **327 righe** contengono `novaos` (case-insensitive, esclusi `.git/`, `target/`, `Cargo.lock`).

---

## 0. Panoramica del repository

```
Containerfile                  # un file, ARG DE seleziona il desktop
Justfile                       # just build / build-qcow2 / build-iso / run-vm-*
build/                         # 00, 10, 20, 30, 40, 45, 50, 90 + copr-helpers.sh
desktops/<de>/packages.txt     # liste pacchetti per DE (+ mangowc/README.md)
system_files/                  # file specchiati nella radice dell'immagine
iso/                           # disk.toml, iso.toml (config Bootc Image Builder)
nova-ai/                       # agente Rust (workspace: nova-ai-core + nova-ai-ui)
novaos-apps/                   # 3 app di sistema + novaos-common (Rust, GTK4/libadwaita)
.github/workflows/             # build.yml (5 immagini) + build-disk.yml (ISO)
```

Cinque immagini, una per DE, dallo stesso `Containerfile`:

| Immagine | DE | Base image | Versione DE (dichiarata nel repo) |
|---|---|---|---|
| `novaos-gnome` | GNOME 51 | `ghcr.io/ublue-os/silverblue-main:45` | GNOME già nella base |
| `novaos-cosmic` | COSMIC 1.10.0 | `ghcr.io/ublue-os/base-main:45` | gruppo `cosmic-desktop` |
| `novaos-hyprland` | Hyprland 0.57.0 + Dux Shell | `ghcr.io/ublue-os/base-main:45` | COPR `sdegler/hyprland` |
| `novaos-mangowc` | MangoWC 0.19.0 + Dux Shell | `ghcr.io/ublue-os/base-main:45` | Terra, pacchetto `mangowm` |
| `novaos-niri` | Niri + Dux Shell | `ghcr.io/ublue-os/base-main:45` | repo ufficiali Fedora |

Template di origine: `projectbluefin/finpilot`. Differenze dichiarate (`Containerfile:14-21`, `README.md:65-79`): niente stage OCI `projectbluefin/common` / `ublue-os/brew`, base `ghcr.io/ublue-os/*-main` invece di `quay.io/fedora-ostree-desktops/*`, niente lane stable/stable-testing (main pubblica direttamente `:45`).

---

## 1. Struttura del build

### 1.1 `Containerfile`

- **ARG** (righe 27-52): `FEDORA_MAJOR_VERSION="45"`, `BASE_IMAGE_NAME="silverblue-main"`, `DE="gnome"`, `IMAGE_NAME="novaos-gnome"`, `IMAGE_VENDOR="giulianogramaglia69-boop"`, `UBLUE_IMAGE_TAG="45"`, `MANGOWC_SOURCE="terra"`, `MANGOWC_PKG="mangowm"`, `VERSION=""`.
- **Stage `ctx`** (righe 34-39): `FROM scratch`, copia `build/`, `system_files/`, `desktops/`, `nova-ai/`, `novaos-apps/` — solo file propri, niente stage di terze parti.
- **Base** (riga 42): `FROM ghcr.io/ublue-os/${BASE_IMAGE_NAME}:${FEDORA_MAJOR_VERSION}`.
- **Impostazioni dnf** (righe 76-79): `dnf5 config-manager setopt keepcache=1 install_weak_deps=0` — persiste nei layer successivi; `install_weak_deps=0` è il motivo per cui le weak dependency di `niri` (alacritty, fuzzel, swaylock, waybar…) sono elencate esplicitamente in `desktops/niri/packages.txt`.
- **Ordine reale degli script** (righe 83-155) — attenzione: **non è l'ordine numerico**. `45-novaos-apps.sh` gira **dopo** `50-flatpaks.sh`, non prima:

| # | Script | Righe Containerfile | Ruolo |
|---|---|---|---|
| 1 | `00-image-info.sh` | 83-87 | identità immagine |
| 2 | `10-overlay.sh` | 94-100 | copia `system_files/` |
| 3 | `20-packages-and-services.sh` | 107-114 | pacchetti DE + servizi |
| 4 | `30-branding.sh` | 121-128 | logo, wallpaper, GDM |
| 5 | `40-nova-ai.sh` | 135-142 | compila NovaAI |
| 6 | `50-flatpaks.sh` | 149-155 | BoxBuddy da Flathub |
| 7 | `45-novaos-apps.sh` | 149-155 (dopo 50) | compila le 3 app |
| 8 | `90-cleanup.sh` | 161-165 | repo, flatpak, prune |

Ogni `RUN` usa mount bind da `ctx` (`--mount=type=bind,from=ctx,source=/,target=/ctx`), cache dnf/rpm-ostree e tmpfs su `/boot` e `/tmp`. Gli script sono invocati con `bash` esplicito, mai come eseguibili: i file pushati via API GitHub perdono il bit eseguibile (errore 126 nella prima run CI — `Containerfile:56-61`).

- **`/opt`** (riga ~168): `rm -rf /opt && ln -s /var/opt /opt` — rende `/opt` scrivibile (pattern Atomic: `/opt` è symlink a `/var/opt`).
- **Metadati** (righe 161-181): label OCI; `IMAGE_DESC="NovaOS — rpm-ostree desktops, interchangeable by rebase"`; `IMAGE_KEYWORDS="bootc,ublue,universal-blue,fedora-atomic,novaos"`; `containers.bootc="1"`.
- **`CMD ["/sbin/init"]`** (riga ~184) — richiesto per le immagini bootc.
- **Lint finale** (riga 188): `RUN bootc container lint --fatal-warnings`.

### 1.2 `Justfile`

- Env: `FEDORA_MAJOR_VERSION=45`, `IMAGE_VENDOR=giulianogramaglia69-boop`, `bib_image=ghcr.io/osbuild/bootc-image-builder:latest@sha256:b2f639986cb1cad3dae1de76ded19c081ce4699b053115296c7460919d2edf47` (riga 19, pin per SHA), `VM_RAM=8192`, `VM_CPUS=4`.
- **`build <image> <tag>`** (default `novaos-niri:45`): ricava `DE` e base dal nome immagine (`gnome` → `silverblue-main`, altri → `base-main`); versione `45.YYYYMMDD` con controllo collisioni via `skopeo list-tags` (suffisso `.1`, `.2`…); passa tutti i build-arg a `podman build --pull=newer`.
- **`tag-images`**: pattern Bluefin, separa tagging e push.
- **`_rootful_load_image`**: rende l'immagine visibile a podman rootful (`podman image scp`) perché BIB gira come root.
- **`_build-bib <image> <tag> <type> <config>`**: `podman run --privileged` di BIB con `--type <type> --use-librepo=True --rootfs=btrfs`; per le ISO legge `image-ref` da `/usr/share/ublue-os/image-info.json` dentro l'immagine e ri-tagga l'immagine col ref pubblicato. Output in `output/`.
- **Ricette**: `build-qcow2` / `build-raw` (config `iso/disk.toml`), `build-iso` (config `iso/iso.toml`), `rebuild-*` (ricostruiscono prima l'immagine), `run-vm-qcow2` / `run-vm-iso` (QEMU/KVM, OVMF, 64G di scratch disk per le ISO, ssh forward su 2222+).
- `lint` (shellcheck su `build/*.sh`), `check`/`fix` (formato Just), `clean`.

### 1.3 Workflow GitHub Actions

**`.github/workflows/build.yml`** — "Build and Push Images":
- Trigger: push su `main` (ignora `**.md`) + `workflow_dispatch`. Concurrency con `cancel-in-progress: true`. Timeout 360 min.
- Permessi: `contents: read`, `packages: write`, `id-token: write`, `attestations: write`.
- Matrix: `de: [gnome, cosmic, hyprland, mangowc, niri]`, `fail-fast: false`, runner `ubuntu-24.04`.
- Step: checkout v7 → `projectbluefin/actions/bootc-build/setup-runner@v1` (storage btrfs, native-overlay, update-podman, install `just`) → build con `nick-fields/retry@v4` (3 tentativi, 120 min, 300 s di attesa; `sudo -E just build`) → calcolo tag da label OCI (`:45` + `:45.YYYYMMDD`) → `just tag-images` → push via `projectbluefin/actions/bootc-build/push-image@v1` → firma keyless Cosign/Sigstore OIDC + attestazione SLSA (`sign-and-publish@v1`, `continue-on-error: true`, `generate-sbom: false`) → riepilogo telemetria (dimensione immagine, n. layer).
- Niente lane di promozione: main pubblica direttamente.

**`.github/workflows/build-disk.yml`** — "Build Disk Images (ISO / qcow2)":
- Solo `workflow_dispatch`, input `de` (singolo DE o `all`, default `niri`).
- Ogni job ricostruisce l'immagine in locale (`just rebuild-iso`) e la converte con BIB, poi carica `output/bootiso/install.iso` come artifact (retention 30 giorni).
- La ISO installa il **ref pubblicato** letto da `image-info.json`, quindi installa il tag `:45` corrispondente.

### 1.4 `iso/disk.toml` e `iso/iso.toml`

- `iso/disk.toml`: partizionamento per qcow2/raw — solo `/` con `minsize = "20 GiB"` (con rootfs btrfs solo `/` e `/boot` sono configurabili).
- `iso/iso.toml`: installazione interattiva. BIB inietta `clearpart --all`, `autopart --nohome`, `reboot --eject` quando non c'è tabella kickstart — per questo la tabella è presente ma con `contents` quasi vuoto (solo commento: "BIB supplies the ostreecontainer payload line and the bootc origin"). Moduli Anaconda: abilitato solo `Timezone`, disabilitato `Subscription`. Niente layout disco, locale, utente o timezone preimpostati: li chiede Anaconda.

### 1.5 Script in `build/` — cosa fa ciascuno, in ordine

**`00-image-info.sh`** — Identità. Richiede `IMAGE_NAME`, `IMAGE_VENDOR`, `UBLUE_IMAGE_TAG`, `BASE_IMAGE_NAME`, `DE`. Scrive `/usr/share/ublue-os/image-info.json` (`image-name`, `image-vendor`, `image-ref`, `image-tag`, `base-image-name`, `desktop-environment`, `fedora-version`) e riscrive `/usr/lib/os-release` (sostituisce, non appende): `VARIANT_ID=<image-name>`, `PRETTY_NAME`, `NAME`, `HOME_URL`, `DOCUMENTATION_URL`, `SUPPORT_URL`, `BUG_REPORT_URL`, `VERSION`, `OSTREE_VERSION`, `IMAGE_ID`, `IMAGE_VERSION`, `LOGO=novaos-logo`. `IMAGE_REF="ostree-unverified-image:docker://ghcr.io/…"` — trasporto deliberatamente non verificato (firma keyless OIDC non abbinabile a `containers/policy.json`: il certificato Fulcio non ha SAN email; vedi commento righe 42-63). `ROOT_DIR` è un test seam.

**`10-overlay.sh`** — Copia `system_files/` sulla radice con `rsync -rvK` (fallback `cp -rv`). Non installa pacchetti né abilita servizi. Nota esplicita: GDM **non** viene abilitato qui perché sulle immagini `base-main` non esiste ancora (falliva con "Unit gdm.service does not exist" nella CI run 45642597872); l'enable è in `20-…`.

**`20-packages-and-services.sh`** — Pacchetti e servizi (dettaglio in §2). Logica: installa tool condivisi → `case $DE` (gnome/cosmic/hyprland/niri/mangowc) → installa GDM se assente → disabilita `lightdm`/`cosmic-greeter`, rimuove il symlink `/etc/systemd/system/display-manager.service`, abilita `gdm.service`. Il `dnf5 swap tuned-ppd power-profiles-daemon` gestisce il conflitto tra i due demoni di alimentazione (F41+).

**`30-branding.sh`** — Branding (dettaglio in §5). Tre passi, **nessuno fatale** (un fallimento avverte e continua, con restore del tema originale se il patch GDM fallisce): (1) `glib-compile-schemas` per l'override wallpaper GNOME; (2) `dconf update` per il logo GDM; (3) patch del gresource del tema GNOME Shell (estrae tutte le risorse, copia `novaos-dark.jpg` come `novaos-login.jpg`, appende una regola `#lockDialogGroup` a `gnome-shell[-dark|-light|-high-contrast].css`, ricompila con `glib-compile-resources` — installa temporaneamente `glib2-devel` e lo rimuove).

**`40-nova-ai.sh`** — Compila NovaAI (dettaglio in §3).

**`50-flatpaks.sh`** — Preinstalla **BoxBuddy** (`io.github.dvlv.boxbuddyrs`, system scope) da Flathub. Fatale in caso di fallimento. Il remote Flathub è già in `system_files/usr/share/flatpak/remotes.d/flathub.flatpakrepo`; il `remote-add --if-not-exists` è un fallback.

**`45-novaos-apps.sh`** — Compila `novaos-setup`, `novaos-updates`, `novaos-snapshots` con cargo (`--release --locked`) e li installa in `/usr/bin/`. I `.desktop` arrivano da `system_files/`; l'autostart di setup da `system_files/etc/xdg/autostart/`. Toolchain rimossa dopo il build. Commento: le app non devono mai abilitare repo di terze parti a build time.

**`90-cleanup.sh`** — Pulizia finale. (a) Ripristina le opzioni dnf (`unsetopt keepcache install_weak_deps`, `versionlock clear`). (b) Disabilita **ogni** repo di terze parti: lista fissa (glob `_copr*`, `rpmfusion-*`, `negativo17-*`, `fedora-multimedia`, `tailscale`, `fedora-cisco-openh264`, `fedora-coreos-pool`) **più** classificazione per proprietà RPM (i file `.repo` non posseduti da `fedora-repos*` sono terze parti); poi guard che interroga `dnf5 repo list --enabled` e fallisce il build se resta qualcosa fuori dall'allowlist (`fedora updates fedora-updates fedora-cisco-openh264 fedora-updates-archive updates-archive`). La storia dei fallimenti CI (repo `fedora-multimedia` di negativo17 sopravvissuto al disable) è documentata nei commenti. (c) Disabilita e maschera `flatpak-add-fedora-repos.service` e rimuove il file unit. (d) Disabilita `rpm-ostreed-automatic.timer` (l'updater del base non deve correre contro uupd). (e) Prune di `/var` (tranne `cache`), `/var/cache` (tranne `libdnf5`, `rpm-ostree`), `/tmp`, `/boot`, `/run` (rispettando i mountpoint).

**`copr-helpers.sh`** — `copr_install_isolated <copr> <pkg…>`: `dnf5 copr enable`, subito `dnf5 copr disable`, poi `dnf5 install --enablerepo="copr:copr.fedorainfracloud.org:<owner>:<progetto>"`. Il repo non resta mai abilitato sull'immagine finita.

---

## 2. Pacchetti e repository

### 2.1 Tool condivisi — tutte le immagini

`build/20-packages-and-services.sh:60` (dopo lo swap `tuned-ppd` → `power-profiles-daemon`, vedi sotto):

```
just fastfetch brightnessctl pipewire-utils libsecret distrobox grim
flatpak firefox bubblewrap upower libnotify lxpolkit
+ power-profiles-daemon (oppure dnf5 swap tuned-ppd power-profiles-daemon
  se tuned-ppd è presente — i due confliggono: tuned-ppd fornisce lo stesso
  servizio ppd; presente sulla base silverblue-main)
```

Motivazioni dichiarate nei commenti (righe 30-58): `just` (entry point stile ujust), `fastfetch` (identità a terminale), `brightnessctl` (NovaAI `set_brightness`), `pipewire-utils` (`pw-record` per input vocale NovaAI), `libsecret` (`secret-tool`, store API key NovaAI), `distrobox` (container, guidato da NovaAI + BoxBuddy), `grim` (screenshot NovaAI su compositor wlroots), `flatpak` (NovaAI + BoxBuddy), `firefox` (browser headless per il tool `browser` di NovaAI via WebDriver), `bubblewrap` (sandbox `bwrap` per shell di sola lettura NovaAI), `upower` (batteria per i watcher `nova-ai --check`), `libnotify` (`notify-send`), `lxpolkit` (agente polkit: GNOME ce l'ha in gnome-shell, COSMIC non ne ha uno proprio — pop-os/cosmic-epoch #2116).

### 2.2 Pacchetti per DE (`desktops/*/packages.txt`)

**GNOME** (`desktops/gnome/packages.txt`) — base `silverblue-main` già con GNOME 51; solo extra:
```
gnome-tweaks
```

**COSMIC** (`desktops/cosmic/packages.txt` — vuoto): installato come **gruppo dnf** `cosmic-desktop` (`build/20-…:92`). COSMIC 1.10.0 nei repo ufficiali F45 (verificato 25 nov 2026 contro repodata: 29 pacchetti; il nome `cosmic-desktop-environment` citato da molte guide **non esiste** su F45). Il gruppo tira `cosmic-session` e il core (comp, panel, launcher, settings, greeter, portal); session file `/usr/share/wayland-sessions/cosmic.desktop`. Wayland-only; XWayland via `cosmic-comp`. Il gruppo porta anche `cosmic-greeter` (+ `greetd`), che resta inattivo — GDM è il DM su tutte le immagini.

**Hyprland** (`desktops/hyprland/packages.txt`, repo ufficiali):
```
alacritty waybar wofi gnome-software xwayland-satellite
xdg-desktop-portal-gtk pipewire wireplumber lxpolkit gnome-keyring
```
+ **COPR `sdegler/hyprland`**: `hyprland hyprlock hypridle hyprpaper xdg-desktop-portal-hyprland` (Hyprland 0.57.0; **non** in Fedora 45 — verificato contro repodata release+updates; il noto COPR `solopasha/hyprland` non ha più build F45).
+ **COPR `duxlabs/dms`**: `dms quickshell matugen` (Dux Shell).

**Niri** (`desktops/niri/packages.txt`, repo ufficiali):
```
niri alacritty fuzzel swaylock swaybg waybar gnome-software
xdg-desktop-portal-gnome xdg-desktop-portal-gtk xwayland-satellite
pipewire wireplumber lxpolkit gnome-keyring
```
+ **COPR `duxlabs/dms`**: `dms quickshell matugen`. Nota: con `install_weak_deps=0` le weak dependency di `niri` sono elencate esplicitamente.

**MangoWC** (`desktops/mangowc/packages.txt`, repo ufficiali):
```
alacritty waybar wofi swaybg gnome-software xwayland-satellite
xdg-desktop-portal-wlr xdg-desktop-portal-gtk pipewire wireplumber
lxpolkit gnome-keyring
```
+ **Terra** (repo Fyra Labs, default `MANGOWC_SOURCE=terra`): `terra-release` installato via `--repofrompath "terra,https://repos.fyralabs.com/terra45"` con `--nogpgcheck`, poi pacchetto **`mangowm`** 0.19.0 (non `mangowc`; binari `/usr/bin/mango`, `/usr/bin/mangonag`, `/usr/bin/mmsg`; config `/etc/mango/config.conf` + `config.toml`). Fallback: COPR `dennemann/MangoWC` (non verificato per F45) o build da sorgente (non cablata — errore esplicito). Dettagli in `desktops/mangowc/README.md`.
+ **COPR `duxlabs/dms`**: `dms quickshell matugen`.
+ Autostart: il `config.conf` di default del pacchetto **non ha righe di autostart** (verificato sul RPM Terra `mangowm` 0.19.2): `20-…` appende `exec_once=dms run`, `exec_once=swaybg -m fill -i /usr/share/backgrounds/novaos/novaos-dark.jpg`, `exec_once=nova-ai`, `exec_once=lxpolkit`, `exec_once=novaos-setup --first-run` (con guardia se il file manca: solo warning). Non è in `system_files/` perché il file è posseduto dal pacchetto e l'install lo sovrascriverebbe.

### 2.3 Repository

| Repo | Uso | Stato su immagine finita |
|---|---|---|
| Fedora + updates (+ `fedora-cisco-openh264`, `updates-archive`) | tutto il resto | abilitati (allowlist in `90-cleanup.sh`) |
| COPR `sdegler/hyprland` | Hyprland 0.57.0 + companion | disabilitato dopo l'install (`copr_install_isolated`) |
| COPR `duxlabs/dms` | Dux Shell (`dms`, `quickshell`, `matugen`) | disabilitato dopo l'install; `quickshell`/`matugen` possono risolversi anche da `duxlabs/dux-repo` o Fedora |
| Terra `https://repos.fyralabs.com/terra45` | `mangowm` 0.19.0 | disabilitato da `90-cleanup.sh` (repo non posseduto da `fedora-repos*`) |
| Flathub | BoxBuddy (system), Steam, VS Code (a runtime) | remote preconfigurato in `/usr/share/flatpak/remotes.d/flathub.flatpakrepo` |
| RPM Fusion free | solo a runtime, da `novaos-setup` se l'utente lo chiede | **mai** abilitato a build time |

**Flatpak preinstallati a build time:** solo **BoxBuddy** (`io.github.dvlv.boxbuddyrs`, system scope, `build/50-flatpaks.sh`). Steam e VS Code sono Flatpak installati **a runtime** da `novaos-setup` (vedi §4.1).

### 2.4 Servizi systemd

- **Abilitati**: `gdm.service` (unico display manager, su tutte le immagini; `20-…` disabilita `lightdm` e `cosmic-greeter` e azzera il symlink `display-manager.service` prima di abilitarlo — workaround per il conflitto di alias che uccise il job Cinnamon della CI run 45667619037).
- **Disabilitati/mascherati** (`90-cleanup.sh`): `flatpak-add-fedora-repos.service` (disable + mask + rimozione del file unit: il remote Flatpak Fedora **non** deve essere aggiunto al primo avvio), `rpm-ostreed-automatic.timer` (l'updater del base non deve correre contro uupd).
- **Timer utente NovaAI**: `nova-ai-watch.timer` / `nova-ai-watch.service` (hourly `nova-ai --check`) — **non** installati nell'immagine: vengono creati da NovaAI stessa dalle impostazioni (vedi §3.5).
- Nessun altro servizio abilitato/disabilitato esplicitamente negli script.

### 2.5 Note sui repo per la variante Workstation

- I COPR si abilitano in kickstart con `repo --name=… --baseurl=https://download.copr.fedorainfracloud.org/results/…` oppure in `%post` con `dnf5 copr enable` + disable post-install (stesso pattern `copr_install_isolated`, riutilizzabile quasi alla lettera in `%post`).
- Terra: in kickstart va aggiunto come `repo` con baseurl `https://repos.fyralabs.com/terra45` (il pacchetto `terra-release` resta l'alternativa in `%post`).
- Su Workstation classica **non serve** disabilitare i repo di terze parti dopo l'install: l'utente deve poter aggiornare Hyprland/Dux Shell/MangoWC. La logica di `90-cleanup.sh` va rovesciata: i repo COPR/Terra **restano abilitati** (o almeno: la scelta va presa esplicitamente — vedi §8).
- `power-profiles-daemon` vs `tuned-ppd`: Fedora Workstation 41+ usa `tuned-ppd` di default come NovaOS; lo `swap` resta necessario se NovaAI deve usare `powerprofilesctl` — da verificare su Workstation 45 (vedi §8).

---

## 3. NovaAI

Sorgente: `nova-ai/` — workspace Cargo con due crate (`nova-ai-core` lib senza GTK, `nova-ai-ui` binario GTK4/libadwaita). Version 0.1.0, edition 2024, GPL-3.0-only. Test: 68 lib + 10 integration (dichiarati in `nova-ai/README.md:421`). Il core è testabile ovunque con mock HTTP; l'UI è solo type-checkata sulla VM di build (niente GTK reale).

### 3.1 Integrazione a build time — `build/40-nova-ai.sh`

1. **Build deps**: `dnf5 install -y rust cargo gtk4-devel libadwaita-devel gtk4-layer-shell-devel libsecret-devel alsa-lib-devel`.
2. **Runtime libs** (restano): `gtk4 libadwaita gtk4-layer-shell libsecret alsa-lib`.
3. **libvosk 0.3.45**: scaricata come zip prebuilt upstream (`https://github.com/alphacep/vosk-api/releases/download/v0.3.45/vosk-linux-x86_64-0.3.45.zip`), estratta, `libvosk.so` copiata in `/usr/lib64/` + `ldconfig`. **Fedora non pacchettizza libvosk.** Se il download fallisce, build con `--no-default-features` (senza wake word) e la UI lo segnala.
4. **Cargo build**: sorgente copiata da `/ctx/nova-ai` (context read-only) in `/var/tmp/nova-ai-build/src`; `cargo build --release --locked` con `RUSTFLAGS="-L /usr/lib64"`; installa `/usr/bin/nova-ai`.
5. **Cleanup**: toolchain e `-devel` rimossi; runtime libs e libvosk restano.

Dipendenze Cargo rilevanti (`nova-ai/crates/nova-ai-core/Cargo.toml`, `nova-ai-ui/Cargo.toml`): `serde`, `serde_json`, `toml`, `ureq 3` (client HTTP), `base64`, `zip` + `tar` + `flate2` (download/estrazione modelli), `vosk 0.3.1` + `cpal 0.15` (opzionali, feature `wakeword`, default on); UI: `gtk4 0.9` (feature `v4_12`), `libadwaita 0.7` (feature `v1_5`), `gtk4-layer-shell 0.4`, `glib/gio/gdk-pixbuf 0.20` (vincolo esplicito: le direct deps devono essere 0.20 o i tipi `glib` si sdoppiano), `async-channel`.

### 3.2 Desktop entry e autostart per DE

| File | Contenuto |
|---|---|
| `system_files/usr/share/applications/nova-ai.desktop` | `Name=NovaAI`, `Comment=Assistente AI di NovaOS`, `Exec=nova-ai`, `Icon=novaos-logo`, `StartupWMClass=org.novaos.NovaAI` |
| `system_files/etc/xdg/autostart/nova-ai.desktop` | come sopra + `X-GNOME-Autostart-enabled=true`, `X-GNOME-Autostart-Delay=2` |
| `nova-ai/nova-ai.desktop` | copia identica alla precedente, tenuta nella sorgente dell'app (non usata dal build: l'overlay copia quella in `system_files/`) |

Autostart effettivo per DE:
- **GNOME / COSMIC**: XDG autostart (`/etc/xdg/autostart/nova-ai.desktop`).
- **Niri**: `system_files/etc/skel/.config/niri/config.kdl` → `spawn-at-startup "nova-ai"` (insieme a `dms run`, `swaybg`, `lxpolkit`, `novaos-setup --first-run`).
- **Hyprland**: `system_files/etc/skel/.config/hypr/hyprland.lua` → `hl.exec_cmd("nova-ai")` in `hl.on("hyprland.start", …)` (insieme a `dms run`, `waybar`, `hyprpaper`, `lxpolkit`, `novaos-setup --first-run`).
- **MangoWC**: `exec_once=nova-ai` appendato a `/etc/mango/config.conf` da `20-packages-and-services.sh` (vedi §2.2).
- **lxpolkit** è autostartato ovunque allo stesso modo (XDG autostart + spawn/exec_once sui tiling).

### 3.3 Single-instance via D-Bus

`nova-ai/crates/nova-ai-ui/src/main.rs:63`: `application_id("org.novaos.NovaAI")`. Essendo una `adw::Application` (gio, single-instance di default), un secondo lancio attiva la tab già in esecuzione invece di aprirne una seconda. Stesso pattern nelle tre app (`org.novaos.Setup`, `org.novaos.Updates`, `org.novaos.Snapshots`). **Da rinominare** in `org.novaworkstation.NovaAI` (vedi §5); il cambio è meccanico (stringa + `StartupWMClass` nel `.desktop`).

### 3.4 Dipendenze runtime

| Dipendenza | Origine | Note |
|---|---|---|
| `libvosk.so` 0.3.45 | zip upstream GitHub, installata a build time in `/usr/lib64/` | serve solo la feature wake word |
| Modello Vosk `vosk-model-small-it-0.22` (~47 MB) | download al primo uso (`https://alphacephei.com/vosk/models/vosk-model-small-it-0.22.zip`) in `~/.local/share/nova-ai/models/` | `nova-ai-core/src/wakeword.rs:29-31` |
| Piper TTS (binario 2023.11.14-2, ~26 MB) + voce `it_IT-riccardo-x_low` (~55 MB tot) | download al primo uso da GitHub rhasspy/piper + HuggingFace in `~/.local/share/nova-ai/piper/` | `nova-ai-core/src/tts.rs:29-35`; playback via `pw-play` |
| geckodriver 0.37.1 (~4 MB) | download al primo uso da mozilla/geckodriver in `~/.local/share/nova-ai/geckodriver/` | `nova-ai-core/src/browser.rs:29`; browser = Firefox headless via WebDriver (il pacchetto `firefox` è installato a build time) |
| Ollama | **NON nell'immagine** — lo installa l'utente | provider "Locale (Ollama)", default `http://localhost:11434/v1`, modello `qwen2.5:7b` (`providers.rs:72`); nessuna API key |
| bubblewrap (`bwrap`) | pacchetto Fedora, installato a build time | sandbox per shell di sola lettura (`tools.rs:1445-1574`): `/` read-only, `/tmp` scrivibile, `$HOME` read-only, no network; se manca, degradazione elegante con nota in chat |
| `grim`, `brightnessctl`, `powerprofilesctl`, `upower`, `wpctl`, `bluetoothctl`, `distrobox`, `flatpak`, `notify-send`, `secret-tool` | pacchetti Fedora (vedi §2.1) | tool di sistema di NovaAI |
| API key provider | libsecret, servizio `NovaAI`, attributo `provider=<nome>` (`keyring.rs:6-16`); fallback file config | mai in chiaro su disco |
| Config | `~/.config/nova-ai/config.toml` (mode 0600) | `config.rs:92-102` |
| Memoria/piani | `~/.local/share/nova-ai/memory/` (file plain) | `config.rs:43` |

### 3.5 Watcher proattivi

`nova-ai --check` (`main.rs:39-45`) esegue i watcher (`watchers.rs`): aggiornamenti OS, batteria < 20% in scarica, disco ≥ 90%; notifiche via `notify-send`. Il timer utente `nova-ai-watch.timer` (hourly) viene **installato da NovaAI stessa** dalle impostazioni (`watchers.rs:158-223`, scrive le unit in `~/.config/systemd/user/` e fa `systemctl --user enable --now`).

### 3.6 Cosa dipende da rpm-ostree/bootc nel codice NovaAI (e cosa no)

**Dipende da Atomic — da riscrivere:**

| Posizione | Cosa fa | Sostituzione su Workstation |
|---|---|---|
| `nova-ai-core/src/tools.rs:187` | descrizione tool `system`: "os_update_check (controlla aggiornamenti OS via bootc/rpm-ostree)" | riscrivere descrizione |
| `tools.rs:215` | descrizione tool `install_system_package`: "Installa un pacchetto RPM di sistema con rpm-ostree (layering)…" | riscrivere: `dnf install` |
| `tools.rs:478` | testo di conferma installazione pacchetto (cita layering + riavvio) | riscrivere: installazione immediata, niente riavvio |
| `tools.rs:606` | dispatch → `rpm_ostree_install(package)` | sostituire con `dnf_install` (pkexec `dnf install -y`) |
| `tools.rs:1097-1098` | allowlist dei comandi shell: `"rpm-ostree"`, `"bootc"` | sostituire con `"dnf"`, `"dnf5"` (o rimuoverle; `dnf` va valutato: è mutating, va in conferma) |
| `tools.rs:2148-2190` | `os_update_check()`: prova `bootc upgrade --check`, fallback `rpm-ostree upgrade --check` | `dnf check-update` (exit 100 = aggiornamenti disponibili, 0 = aggiornato) oppure `dnf upgrade --refresh --assumeno`… da decidere; il parsing testuale va riscritto |
| `tools.rs:2194-2250` | `os_update()`: `pkexec bootc upgrade` / `pkexec rpm-ostree upgrade`, timeout 900 s | `pkexec dnf upgrade -y` (o via GNOME Software/PackageKit); timeout riducibile, niente più "scarica una nuova immagine" |
| `tools.rs:2245` | testo conferma os_update ("bootc upgrade… Scarica la nuova immagine") | riscrivere |
| `tools.rs:2474-2500` | `rpm_ostree_install()`: `pkexec rpm-ostree install <pkg>` + messaggio "layer… Riavvia" | riscrivere come `dnf install` |
| `tools.rs:2224` | commento "(bootc/rpm-ostree sono transazionali)" | aggiornare commento |
| `nova-ai-core/src/agent.rs:30` | system prompt: installazione pacchetti "con rpm-ostree (layering: rallenta gli aggiornamenti, serve riavvio)" | riscrivere il prompt |
| `nova-ai-core/src/watchers.rs:81-96` | `updates_alert()`: parsa `AvailableUpdate:` da `rpm-ostree upgrade --check` | riscrivere per `dnf check-update` (o `dnf upgrade --check`? da decidere — vedi §8) |
| `nova-ai-core/src/watchers.rs:113-116` | `run_checks()`: lancia `rpm-ostree upgrade --check` | sostituire comando |
| `watchers.rs:92-94` (testo) | "Aggiornamento di NovaOS disponibile (versione …)" | rinominare in "Nova Workstation" |

**Neutro rispetto alla base — riutilizzabile così com'è:** client LLM (OpenAI/Groq/OpenRouter/custom/Ollama via `ureq`), memoria persistente, piani multi-passo, calendario ICS, contatti vCard, browser WebDriver, TTS Piper, wake word Vosk, tool shell/file/screenshot (grim)/finestre (Niri/Hyprland — dipendenza dal DE, non da Atomic), servizi systemd utente, profili energetici, Bluetooth, audio PipeWire, Distrobox, Flatpak, web search/fetch/download, sandbox bubblewrap, keyring libsecret. **Nota:** il tool finestre copre solo Niri/Hyprland (limite dichiarato, invariato sulla variante).

**Attenzione — comportamento da ridefinire:** su Atomic l'installazione di pacchetti è un'operazione "pesante" (layering + riavvio) e per questo NovaAI chiede conferma e avverte. Su Workstation `dnf install` è immediato e reversibile (`dnf history undo`): la conferma resta sensata, ma il testo e la logica di `needs_reboot` spariscono. Inoltre su Workstation l'agente potrebbe usare `dnf` anche per `remove`/`search` — da decidere se ampliare il tool o no.

---

## 4. Le tre app di sistema (`novaos-apps/`)

Workspace Cargo (`novaos-apps/Cargo.toml`): `novaos-common` (lib, no GUI) + `novaos-setup`, `novaos-updates`, `novaos-snapshots` (ognuna: lib con la logica testabile + binario GTK4/libadwaita). 62 test lib (`cargo test --workspace --lib --offline`). Pattern comune: `adw::Application` single-instance, worker thread + `async_channel` verso il main loop GTK. Le UI sono solo type-checkate (`.pc` stub), mai eseguite.

### 4.1 `novaos-setup` — benvenuto al primo avvio

- **App ID** `org.novaos.Setup`, binario `/usr/bin/novaos-setup`, `.desktop` in `system_files/usr/share/applications/novaos-setup.desktop` + autostart XDG `system_files/etc/xdg/autostart/novaos-setup.desktop` (`Exec=novaos-setup --first-run`).
- **First-run**: `--first-run` esce subito con codice 0 se il flag `setup/first-run` è già visto (`novaos-common/src/flags.rs`: flag = file vuoti in `~/.local/share/novaos/<app>/<nome>`, XDG rispettati). Riapribile dal menu. Autostart anche via `spawn-at-startup` (Niri), `exec_cmd` (Hyprland), `exec_once` (MangoWC).
- **Tre gruppi** (`crates/novaos-setup/src/steps.rs`), ognuno con skip-check (`rpm -q`, `flatpak list`) e installazione in streaming con log in UI:
  - **Codec multimediali**: abilita RPM Fusion **free** (URL `https://download1.rpmfusion.org/free/fedora/rpmfusion-free-release-45.noarch.rpm`, pacchetto `rpmfusion-free-release-45-2.noarch`), poi installa `ffmpeg`, `gstreamer1-plugins-bad-freeworld`, `gstreamer1-plugins-ugly`, `gstreamer1-plugin-libav` (nome al singolare). Conflitto `ffmpeg` vs `ffmpeg-free`: se `ffmpeg-free` è installato (o se l'install normale fallisce citando `ffmpeg-free`), riprova con override.
  - **Gaming**: Steam Flatpak `com.valvesoftware.Steam` (Flathub, system scope) + `mangohud`, `mangohud.i686`, `gamemode`, `gamemode.i686` (pacchetti Fedora, anche i686).
  - **Dev**: `rustup` come **utente** (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable`, mai con pkexec) + VS Code Flatpak `com.visualstudio.code` + `git`.
  - `code-oss` esplicitamente **non** usato (non nei repo ufficiali F45, solo COPR).
- **Dipendenza da Atomic (da riscrivere — `steps.rs`):** tutti gli argv RPM passano per `rpm-ostree`:
  - `codec_repo_argv()` (riga ~196): `rpm-ostree install <url rpmfusion>` → su Workstation: `dnf install -y <url>` (o `dnf install -y rpmfusion-free-release` dopo aver aggiunto il repo; il pacchetto release si installa con dnf normale).
  - `codec_install_argv(ffmpeg_free)` (riga ~205): `rpm-ostree install …` oppure `rpm-ostree override remove ffmpeg-free --install …` → su Workstation: `dnf install -y …` oppure **`dnf swap ffmpeg-free ffmpeg …`** (il meccanismo dnf nativo per il conflitto; da verificare che `ffmpeg-free` sia davvero installato su Workstation 45 — vedi §8).
  - `gaming_system_argv()` (riga ~237): `rpm-ostree install mangohud mangohud.i686 gamemode gamemode.i686` → `dnf install -y …`.
  - `dev_git_argv()` (riga ~256): `rpm-ostree install git` → `dnf install -y git`.
  - `StepSpec.needs_reboot` (riga ~130) e `GroupOutcome.needs_reboot`: su Atomic i pacchetti layered richiedono riavvio; su Workstation **spariscono** (solo Flatpak/rustup non lo richiedevano nemmeno lì). Tutta la logica `needs_reboot` e i testi "Richiede riavvio" vanno rimossi o resi no-op.
  - I test in `steps.rs` (20 test `#[test]`) assertano gli argv `rpm-ostree` alla lettera: vanno aggiornati insieme al codice.
- **Riutilizzabile così com'è:** tutta la UI (schede, stati, log in streaming), i skip-check (`rpm -q`, `flatpak list`), i passi Flatpak (Steam, VS Code), il passo rustup, il `Runner` trait + `RealRunner`/`FakeRunner`, `flags.rs`, `system.rs`.

### 4.2 `novaos-updates` — aggiornamenti + cambio desktop

- **App ID** `org.novaos.Updates`, binario `/usr/bin/novaos-updates`.
- **Sezioni UI** (`crates/novaos-updates/src/main.rs`): sistema corrente (da os-release + `rpm-ostree status`), controllo aggiornamenti (4 sorgenti), cambio desktop (5 righe, una per immagine GHCR), log, pulsanti Riavvia / fallback.
- **Check** (`crates/novaos-updates/src/checks.rs` — 17 test):
  - `rpm-ostree upgrade --check`: exit **77** = aggiornato, 0 = disponibili (da man rpm-ostree).
  - `bootc upgrade --check`: stringa `"No changes in:"` = aggiornato (come fa uupd); exit code ignorato perché non documentato.
  - `flatpak remote-ls --<scope> --updates` (system + user): parsing per riga, ID = token in DNS inversa.
  - `CheckReport`: `rpm_ostree`, `bootc`, `flatpak_system`, `flatpak_user`; verdetto combinato.
- **Apply** (`main.rs`, `spawn_apply`): `pkexec bootc upgrade`, fallback `pkexec rpm-ostree upgrade` se bootc manca o fallisce.
- **Cambio desktop** (`main.rs`, `spawn_switch` / `spawn_rebase`): `pkexec bootc switch ghcr.io/giulianogramaglia69-boop/novaos-<de>:45`; se fallisce, pulsante fallback `pkexec rpm-ostree rebase ostree-unverified-registry:<ref>`. I ref immagine sono in `novaos-common/src/de.rs` (`DES`, `image_ref()`).
- **Flatpak**: `pkexec flatpak update --system -y` + `flatpak update --user -y`.
- **Riavvio**: `pkexec systemctl reboot`.
- **Dipendenza da Atomic (da riscrivere — quasi tutto tranne Flatpak):**
  - `checks.rs`: i campi `rpm_ostree`/`bootc` di `CheckReport`, `verdict_rpm_ostree()`, `verdict_bootc()`, `system_available()`, `combined_detail()` (cita "rpm-ostree"/"bootc"). **Sostituzione:** una sola sorgente di sistema `dnf`: `dnf check-update` (exit 100 = disponibili, 0 = aggiornato, 1 = errore) oppure `dnf upgrade --check`? Da decidere e verificare il comportamento esatto (vedi §8). In alternativa: delegare a PackageKit/GNOME Software e tenere l'app solo per Flatpak + cambio DE.
  - `main.rs` `run_checks()`, `spawn_apply()`: sostituire con `dnf upgrade`.
  - `main.rs` `spawn_switch()` / `spawn_rebase()` e la sezione "Cambio desktop": **concetto da ripensare**: su Workstation non c'è rebase. Il cambio DE diventa: `dnf group install <gruppo DE>` (+ eventuale `dnf group remove` del vecchio? pericoloso — da decidere) e selezione della sessione a login da GDM. I 5 DE restano installabili, ma **coesistono** nello stesso sistema invece di essere 5 immagini separate (con le conseguenze note nel README: portali in conflitto, due compositor, ecc. — vedi §8, domanda aperta: 5 ISO separate o 1 ISO con scelta DE?).
  - `de.rs`: `image_ref()` / `IMAGE_VENDOR` / `IMAGE_TAG` non hanno più senso; restano utili `label()`, `is_known_de()`, `DES` (da rimappare su gruppi dnf: `cosmic-desktop`, pacchetti Hyprland, ecc.).
  - `osrelease.rs` `current_de()`: ricava il DE da `VARIANT_ID=novaos-<de>`; su Workstation `VARIANT_ID` sarà `workstation` (o `novaworkstation-<de>` se si mantiene lo schema per-immagine): da adattare. In alternativa rilevare il DE dalla sessione corrente (`XDG_CURRENT_DESKTOP` / `DESKTOP_SESSION`).
  - La riga "Deployment avviato" e la gestione `staged` (riavvia per applicare) spariscono: su dnf non c'è staged.
- **Riutilizzabile così com'è:** tutta la logica Flatpak (`flatpak_check`, `parse_flatpak_updates`, `spawn_flatpak_update`), la struttura UI (gruppi, log, dialoghi di conferma, `set_busy`), `system.rs`, `notify.rs`.

### 4.3 `novaos-snapshots` — deployment come snapshot

- **App ID** `org.novaos.Snapshots`, binario `/usr/bin/novaos-snapshots`.
- **Modello dati** (`novaos-common/src/ostree.rs`, intero file): `Deployment { checksum, osname, version, timestamp, booted, pinned, staged, origin }`, parsato da `rpm-ostree status --json` (`status_from_json`, `status()`); `booted()`, `staged()`; `pin_index_from_admin_status()` parsa `ostree admin status` (righe `* <osname> <checksum> (<versione>) [(pinned)]`) per mappare checksum → indice (0 = primo).
- **Azioni** (`crates/novaos-snapshots/src/main.rs`):
  - **Avvia** (deploy): `pkexec rpm-ostree deploy <checksum>` (riga ~221).
  - **Pin / Rimuovi pin**: `ostree admin status` (prima senza privilegi, poi con pkexec) → `pkexec ostree admin pin [--unpin] <indice>` (righe ~316-380). Se l'indice non si trova, il pin è disabilitato in UI con spiegazione (mai indovinare).
  - **Torna al precedente** (rollback): `pkexec rpm-ostree rollback` (riga ~403).
  - **Riavvia ora**: `pkexec systemctl reboot`.
- **Dipendenza da Atomic: TOTALE — l'app è interamente costruita sul concetto di deployment.** Su Workstation classica non esiste `rpm-ostree status`, non esistono deployment, checksum, pin. Opzioni (decisione di prodotto, vedi §8):
  1. **Riscriverla sopra snapper + btrfs** (Fedora Workstation 45 usa btrfs di default: snapshot del sottovolume root, rollback via `snapper rollback` + riavvio; "pin" ≈ snapshot da preservare). È il sostituto concettualmente più vicino, ma è un'app nuova (nuovo modulo in `novaos-common`, nuova UI, nuovi test).
  2. **Riscriverla sopra `dnf history`** (elenco transazioni, `dnf history undo <id>` come "rollback", niente snapshot veri). Più semplice, ma non è uno snapshot del sistema.
  3. **Eliminarla** dalla variante Workstation (GNOME Software + `dnf history` coprono parte del bisogno; lo snapshot vero resta a snapper da terminale).
  - In tutti i casi `novaos-common/src/ostree.rs` va **eliminato** (o sostituito dal nuovo backend) e `rows.rs` (badge Avviato/In attesa/Pinnato, `can_deploy`, `pin_label`) va riscritto sul nuovo modello. I test di `ostree.rs` (4 test) e `rows.rs` (7 test) vanno riscritti o rimossi.
- **Riutilizzabile:** lo scheletro UI (lista + righe + log + conferma), `system.rs`, `dates.rs`, `notify.rs`.

### 4.4 `novaos-common` — cosa resta valido

| Modulo | Stato su Workstation |
|---|---|
| `system.rs` (run/run_privileged/run_streaming via pkexec, `command_exists`) | **riutilizzabile al 100%** — nessuna dipendenza da Atomic |
| `flags.rs` (`~/.local/share/novaos/<app>/<nome>`) | riutilizzabile; **rinominare il path** in `~/.local/share/novaworkstation/` (o tenere `novaos`? vedi §5) |
| `dates.rs` (formato timestamp italiano) | riutilizzabile |
| `notify.rs` (`notify-send`) | riutilizzabile |
| `osrelease.rs` (parse `/etc/os-release`) | riutilizzabile il parser; `current_de()` da adattare al nuovo `VARIANT_ID` |
| `de.rs` (5 DE + ref GHCR) | `label()`/`is_known_de()` riutilizzabili; `image_ref()`/`IMAGE_VENDOR`/`IMAGE_TAG` da sostituire con gruppi dnf |
| `ostree.rs` | **da eliminare / sostituire** (vedi §4.3) |
| `lib.rs` | aggiornare la doc (`ostree` nel sommario) e il `pub mod ostree` |

---

## 5. Branding

### 5.1 Dove vive

Tutto in `system_files/` (copiato da `10-overlay.sh`) + `build/30-branding.sh` (compilazione/attivazione):

| Asset | Percorso nell'immagine | Note |
|---|---|---|
| Logo PNG 256×256 | `system_files/usr/share/icons/hicolor/256x256/apps/novaos-logo.png` | icona app (Icon=`novaos-logo` nei `.desktop`) |
| Logo PNG (fallback) | `system_files/usr/share/pixmaps/novaos-logo.png` | usato da GDM (`00-novaos` dconf) |
| Wallpaper default | `system_files/usr/share/backgrounds/novaos/novaos-dark.jpg` (147 KB) | default ovunque |
| Wallpaper chiaro | `…/novaos-light.jpg` (124 KB) | COSMIC light mode |
| Wallpaper galassia | `…/novaos-galaxy.jpg` (307 KB) | extra |
| Poster logo | `…/novaos-logo.jpg` (90 KB) | lockup logo |
| Logo fastfetch ASCII | `system_files/usr/share/novaos/fastfetch-logo.txt` | "N" cristallina blu/oro + testo `nova OS` |
| Config fastfetch | `system_files/etc/fastfetch/config.jsonc` | logo da file, colori blue/yellow/white/cyan |
| Override GNOME wallpaper | `system_files/usr/share/glib-2.0/schemas/90-novaos.gschema.override` | desktop + lock screen → `novaos-dark.jpg`, compilato da `30-branding.sh` |
| Logo GDM | `system_files/etc/dconf/db/gdm.d/00-novaos` + `system_files/etc/dconf/profile/gdm` | `logo='/usr/share/pixmaps/novaos-logo.png'`, attivato con `dconf update` |
| Sfondo GDM | patch in `30-branding.sh` | `novaos-dark.jpg` iniettato nel gresource di GNOME Shell (`#lockDialogGroup`) |
| Wallpaper COSMIC | `system_files/usr/share/cosmic/com.system76.CosmicBackground[.Dark\|.Light]/v1/all` (+ `com.system76.CosmicBackground/v1/all`) | dark → `novaos-dark.jpg`, light → `novaos-light.jpg`, rotazione 900 s |
| Sessione MangoWC | `system_files/usr/share/wayland-sessions/mangowm.desktop` | `Exec=/usr/bin/mango`, `DesktopNames=mangowm` |
| Remote Flathub | `system_files/usr/share/flatpak/remotes.d/flathub.flatpakrepo` | con chiave GPG inline |
| Config Niri | `system_files/etc/skel/.config/niri/config.kdl` | tastiera `it`, Dux Shell, swaybg, NovaAI, lxpolkit, setup |
| Config Hyprland | `system_files/etc/skel/.config/hypr/hyprland.lua` + `hyprpaper.conf` | Lua (Hyprland 0.55+), tastiera `it` |
| Autostart XDG | `system_files/etc/xdg/autostart/{nova-ai,novaos-setup,lxpolkit}.desktop` | GNOME/COSMIC |
| App `.desktop` | `system_files/usr/share/applications/{nova-ai,novaos-setup,novaos-updates,novaos-snapshots}.desktop` | `Icon=novaos-logo`, `StartupWMClass=org.novaos.*` |

**Limiti noti del branding (da `README.md:227-270`):** i wallpaper sono 1179×658 (formato telefono: su 1080p+ risultano leggermente morbidi); la lock screen COSMIC non ha un default di sistema (legge lo stato per-utente); MangoWC non ha meccanismo di wallpaper cablato (i file sono installati, la scelta è via Dux Shell).

### 5.2 Occorrenze di "NovaOS"/"novaos" da rinominare

Totale: **327 righe** (case-insensitive, esclusi `.git/`, `target/`, `Cargo.lock`). Mappa di rinomina proposta (`NovaOS` → `Nova Workstation`, `novaos` → `novaworkstation`, `org.novaos` → `org.novaworkstation`):

| Categoria | Occorrenze (esempi con percorso) | Nuovo valore |
|---|---|---|
| Nomi immagini | `Containerfile` ARG `IMAGE_NAME="novaos-gnome"`; `Justfile` (derivazione da nome); `README.md:9-11` tabella; `de.rs: DES` | `novaworkstation-gnome` ecc. |
| Nomi binari | `novaos-setup`, `novaos-updates`, `novaos-snapshots` (in `45-…sh`, `.desktop`, `Cargo.toml` dei crate, codice) | `novaworkstation-setup` ecc. **oppure** mantenere i binari corti? Decisione: se si rinomina, va fatto ovunque inclusi i nomi crate Rust (`novaos-setup` → `novaworkstation-setup`, `novaos-common` → `novaworkstation-common`) e i test che assertano gli argv |
| Nomi crate | `novaos-common`, `novaos-setup`, `novaos-updates`, `novaos-snapshots` (`novaos-apps/*/Cargo.toml`, `use novaos_common::…`) | come sopra |
| App ID D-Bus | `org.novaos.NovaAI` (`main.rs:63` NovaAI, `.desktop` `StartupWMClass`), `org.novaos.Setup/Updates/Snapshots` | `org.novaworkstation.NovaAI` ecc. |
| Percorsi disco | `/usr/share/backgrounds/novaos/`, `/usr/share/novaos/fastfetch-logo.txt`, `~/.local/share/novaos/` (flag, `flags.rs:3-16`) | `/usr/share/backgrounds/novaworkstation/`, `/usr/share/novaworkstation/`, `~/.local/share/novaworkstation/` |
| Nomi file | `00-novaos` (dconf GDM), `90-novaos.gschema.override`, `novaos-logo.png` (×2), `novaos-dark/light/galaxy/logo.jpg`, `novaos-setup.desktop` (×2: applications + autostart), `novaos-updates.desktop`, `novaos-snapshots.desktop` | `00-novaworkstation`, `90-novaworkstation.gschema.override`, `novaworkstation-logo.png`, `novaworkstation-*.jpg`, ecc. |
| os-release | `VARIANT_ID=novaos-<de>`, `LOGO=novaos-logo`, `NAME`/`PRETTY_NAME` (`00-image-info.sh:119-133`) | `VARIANT_ID=novaworkstation-<de>` (se si mantiene lo schema per-DE), `LOGO=novaworkstation-logo` |
| `image-info.json` | `image-name`, `image-ref` (`00-image-info.sh:96-108`) | da eliminare con tutto lo script (vedi §6), o ridefinire |
| Icona nei `.desktop` | `Icon=novaos-logo` (tutti i `.desktop`, incl. `lxpolkit.desktop`) | `Icon=novaworkstation-logo` |
| Testi UI | "Assistente AI di NovaOS", "Configurazione NovaOS", "Aggiornamenti NovaOS", "Snapshot NovaOS", "Aggiornamento di NovaOS disponibile", "NovaOS Aggiornamenti — pronto", commenti "NovaOS wallpaper", "NovaOS starter config" | "…di Nova Workstation" ecc. |
| Testo fastfetch | `fastfetch-logo.txt`: riga `$3nova $4OS` (ASCII art con scritta "nova OS") | rifare la scritta ("nova WS"? o testo "Nova Workstation" — l'ASCII è larga 8 colonne, va ridisegnata) |
| Commenti/doc | `Containerfile`, `Justfile`, `README.md`, `build/*.sh`, `desktops/*/packages.txt`, `mangowc/README.md`, `nova-ai/README.md`, `novaos-apps/*/README.md` | aggiornamento meccanico |
| Chiave `OSTREE_VERSION` | `00-image-info.sh:129` | eliminare (vedi §6) |

**Cosa NON si rinomina:** `NovaAI` (è il nome dell'agente, non della distro — resta `nova-ai`, `/usr/bin/nova-ai`, `~/.config/nova-ai/`, `~/.local/share/nova-ai/`); il nome utente GitHub `giulianogramaglia69-boop`; `Dux Shell`, `MangoWC` ecc.

**Trappole:** (a) `osrelease.rs::current_de()` fa `strip_prefix("novaos-")` — se cambia `VARIANT_ID` va aggiornato di conseguenza; (b) i test di `steps.rs` assertano stringhe con `rpm-ostree` e nomi file; (c) `fastfetch-logo.txt` è arte ASCII, non solo una stringa; (d) `lxpolkit.desktop` usa `Icon=novaos-logo` — va aggiornata anche lei; (e) il `Comment` di `mangowm.desktop` cita "(NovaOS)".

---

## 6. Dipendenze da rpm-ostree/Atomic — elenco esaustivo

Legenda verdetti: **ELIMINARE** (sparisce), **SOSTITUIRE** (con l'alternativa indicata), **INNOCUA** (commento/doc, va solo aggiornata o può restare in un contesto storico). "composefs" non occorre **mai** nel repo (0 occorrenze). Le righe sono quelle dello stato attuale del repo.

### 6.1 Build system (Containerfile, Justfile, CI, iso/)

| File:riga | Contenuto | Verdetto |
|---|---|---|
| `Containerfile:2` | "NovaOS — an rpm-ostree distro like Bluefin" | SOSTITUIRE (descrizione: "Fedora Workstation 45 classica…") |
| `Containerfile:19` | base `quay.io/fedora-ostree-desktops/*` (citata come alternativa scartata) | INNOCUA (commento storico) |
| `Containerfile:44` | "these define how bootc, fastfetch, and the ublue ecosystem recognize your image" | SOSTITUIRE (commento) |
| `Containerfile:85,95,106,118,130,143` | `--mount=type=cache,dst=/var/cache/rpm-ostree` in ogni RUN | ELIMINARE (non c'è più Containerfile; in kickstart `%post` non serve) |
| `Containerfile:161` | `IMAGE_DESC="NovaOS — rpm-ostree desktops, interchangeable by rebase"` | SOSTITUIRE (nuova descrizione) |
| `Containerfile:164` | `IMAGE_KEYWORDS="bootc,ublue,universal-blue,fedora-atomic,novaos"` | SOSTITUIRE (`fedora-workstation,novaworkstation`, niente bootc/ublue) |
| `Containerfile:180` | label `containers.bootc="1"` | ELIMINARE |
| `Containerfile:183` | "Required for bootc images" + `CMD ["/sbin/init"]` | ELIMINARE (intero file) |
| `Containerfile:188` | `RUN bootc container lint --fatal-warnings` | ELIMINARE (intero file) |
| `Containerfile` (intero) | FROM `ghcr.io/ublue-os/*-main`, stage ctx, script `build/*` | **ELIMINARE — sostituito da kickstart + lorax/livemedia-creator** (vedi §7) |
| `Justfile:19` | `bib_image = ghcr.io/osbuild/bootc-image-builder:latest@sha256:b2f63…` | ELIMINARE |
| `Justfile:132` | `_rootful_load_image` ("so Bootc Image Builder can read it") | ELIMINARE |
| `Justfile:154` | `_build-bib` ("Convert a container image into a bootable disk with Bootc Image Builder") | ELIMINARE → sostituire con ricetta `build-iso` via `livemedia-creator` |
| `Justfile:211` | `vm-artifact` (percorsi `output/qcow2/disk.qcow2`, `output/bootiso/install.iso` di BIB) | ELIMINARE / riscrivere sui percorsi lorax |
| `Justfile` (ricette `build-qcow2`, `build-raw`, `build-iso`, `rebuild-*`) | conversione via BIB | ELIMINARE → riscrivere (kickstart + livemedia-creator; qcow2 opzionale via `livemedia-creator --make-disk` o `virt-install`) |
| `.github/workflows/build.yml:60` | `projectbluefin/actions/bootc-build/setup-runner@v1` | ELIMINARE → runner con `lorax` + `git` installati (o container Fedora con lorax) |
| `.github/workflows/build.yml:108` | `projectbluefin/actions/bootc-build/push-image@v1` | ELIMINARE (niente più push GHCR di immagini container; semmai upload ISO come artifact/release) |
| `.github/workflows/build.yml:119` | `projectbluefin/actions/bootc-build/sign-and-publish@v1` (firma keyless) | ELIMINARE (la firma ISO, se voluta, è GPG/checksum `SHA256SUMS`, non Cosign) |
| `.github/workflows/build-disk.yml:4,58` | "Builds a bootable ISO per desktop with bootc-image-builder" + setup-runner | ELIMINARE → riscrivere il workflow intorno a `livemedia-creator` |
| `iso/disk.toml` (intero) | `[[customizations.filesystem]] mountpoint="/" minsize="20 GiB"` | ELIMINARE → il partizionamento va nel kickstart (`part / --size=…`, `autopart` o `clearpart`+`autopart`) |
| `iso/iso.toml:1` | "bootc-image-builder injects clearpart --all, autopart --nohome…" | ELIMINARE (intero file) |
| `iso/iso.toml:10-11` | "bootc-image-builder supplies the ostreecontainer payload line and the bootc origin" | ELIMINARE |
| `iso/iso.toml:15` | "Only entries that differ from bootc-image-builder's own defaults" | ELIMINARE |
| `.dockerignore` | esclude `nova-ai/target`, `novaos-apps/target` dal context | ELIMINARE (niente più context container; `.gitignore` resta utile) |

### 6.2 Script `build/`

| File:riga | Contenuto | Verdetto |
|---|---|---|
| `build/00-image-info.sh:9` | "consumed by bootc tooling" | ELIMINARE (intero script; vedi sotto) |
| `build/00-image-info.sh:48` | commento `ostree-image-signed:` / policy.json | ELIMINARE |
| `build/00-image-info.sh:65` | `IMAGE_REF="ostree-unverified-image:docker://ghcr.io/…"` | ELIMINARE |
| `build/00-image-info.sh:99` | "bootc image builders and ISO tooling read image-ref" | ELIMINARE |
| `build/00-image-info.sh:129` | `OSTREE_VERSION` in os-release | ELIMINARE |
| `build/00-image-info.sh` (intero) | riscrittura os-release (`VARIANT_ID`, `PRETTY_NAME`, `NAME`, `LOGO=novaos-logo`…) | **SOSTITUIRE**: su Workstation `/usr/lib/os-release` è posseduto da `fedora-release-workstation`; l'identità va impostata in `%post` del kickstart (o, più pulito, con un pacchetto `novaworkstation-release` che fa override). Attenzione: gli aggiornamenti di `fedora-release` possono sovrascrivere i valori — da verificare. `VARIANT_ID` → `novaworkstation-<de>` (o `workstation` + altro marcatore); `LOGO` → `novaworkstation-logo` |
| `build/10-overlay.sh` (intero) | `rsync /ctx/system_files/ /` | **SOSTITUIRE**: la stessa logica diventa un `%post --nochroot`/`%post` che copia `system_files/` nella root installata, oppure un pacchetto RPM `novaworkstation-files`. I contenuti restano validi (vedi §7) |
| `build/20-packages-and-services.sh` (intero) | `dnf5 install` per DE + GDM + COPR/Terra | **SOSTITUIRE**: la logica si sposta in `%packages` del kickstart (pacchetti Fedora + gruppi) e in `%post` (COPR/Terra/Dux Shell). I contenuti (liste pacchetti, gruppi, GDM) restano validi — vedi §2 e §7 |
| `build/30-branding.sh` (intero) | `glib-compile-schemas`, `dconf update`, patch gresource GDM | **SOSTITUIRE** (solo il meccanismo): gli stessi 3 passi girano in `%post` del kickstart. Il gresource patch va applicato all'immagine live **e** deve restare valido dopo l'installazione (il file patchato è in `/usr/share/gnome-shell/`, quindi sopravvive all'installazione se applicato nel rootfs dell'ISO live — da verificare con lorax: `%post` del kickstart live agisce sul rootfs installato, non sull'ISO) |
| `build/40-nova-ai.sh` (intero) | build cargo + libvosk in immagine | **SOSTITUIRE** (meccanismo): compilare NovaAI **fuori** dall'immagine (CI: `cargo build --release --locked`) e installare il binario + `libvosk.so` in `%post`, oppure impacchettarlo come RPM (COPR proprio) e metterlo in `%packages`. Il codice non cambia |
| `build/45-novaos-apps.sh` (intero) | build cargo delle 3 app in immagine | Come sopra: build in CI, installazione binari in `%post` o via RPM |
| `build/50-flatpaks.sh` (intero) | `flatpak install --system` BoxBuddy | **SOSTITUIRE** (meccanismo): `flatpak install` in `%post` del kickstart live (il remote Flathub è già in `system_files/`). Funziona solo se c'è rete a build time — in CI sì |
| `build/90-cleanup.sh:8` | "before image metadata, init, and `bootc container lint`" | ELIMINARE (commento) |
| `build/90-cleanup.sh:82` | "rpm is always present in a bootc Fedora image" | INNOCUA (commento; il passaggio di ownership dei `.repo` va ripensato: su Workstation i repo COPR/Terra **restano abilitati**, vedi §2.5) |
| `build/90-cleanup.sh:176` | `systemctl disable rpm-ostreed-automatic.timer` | ELIMINARE (il timer non esiste su Workstation; al suo posto GNOME Software/PackageKit gestisce gli aggiornamenti) |
| `build/90-cleanup.sh:184,187` | prune `/var/cache/{libdnf5,rpm-ostree}` | ELIMINARE (logica da immagine container) |
| `build/90-cleanup.sh` (disable repo, guard) | disabilita tutti i repo terze parti + guard che fallisce il build | **ELIMINARE** come logica (su Workstation i repo di terze parti servono per gli aggiornamenti); tenere solo l'idea del guard come check opzionale in CI |
| `build/90-cleanup.sh` (flatpak) | disable+mask+rm `flatpak-add-fedora-repos.service` | **DECISIONE APERTA**: su Workstation il remote Fedora è il default di sistema e GNOME Software lo usa; rimuoverlo è una scelta di prodotto (NovaOS lo rimuoveva per avere solo Flathub). Se si tiene Flathub-only, il passaggio resta valido in `%post` |
| `build/copr-helpers.sh` (intero) | `copr_install_isolated` | **RIUTILIZZABILE** quasi alla lettera in `%post` (o in uno script di build ISO): enable → disable → install con `--enablerepo`. Su Workstation però il repo deve poi **restare abilitato** per gli aggiornamenti: serve una variante `copr_install_persistent` |

### 6.3 NovaAI — codice Rust

| File:riga | Contenuto | Verdetto |
|---|---|---|
| `nova-ai-core/src/tools.rs:187` | descrizione tool `system` cita "bootc/rpm-ostree" | SOSTITUIRE (testo) |
| `tools.rs:215` | descrizione `install_system_package` cita rpm-ostree layering | SOSTITUIRE (testo) |
| `tools.rs:478` | conferma installazione: layering + riavvio | SOSTITUIRE (testo) |
| `tools.rs:606` | dispatch a `rpm_ostree_install()` | SOSTITUIRE con `dnf_install()` |
| `tools.rs:1097-1098` | allowlist shell: `"rpm-ostree"`, `"bootc"` | SOSTITUIRE con `"dnf"`, `"dnf5"` (valutare classificazione: `dnf install` è mutating → conferma) |
| `tools.rs:2148-2190` | `os_update_check()` (`bootc` → fallback `rpm-ostree`) | SOSTITUIRE con `dnf check-update` |
| `tools.rs:2194-2250` | `os_update()` (`pkexec bootc/rpm-ostree upgrade`, timeout 900 s) | SOSTITUIRE con `pkexec dnf upgrade -y` |
| `tools.rs:2224` | commento "bootc/rpm-ostree sono transazionali" | SOSTITUIRE (commento) |
| `tools.rs:2245` | conferma os_update ("bootc upgrade… Scarica la nuova immagine") | SOSTITUIRE (testo) |
| `tools.rs:2474-2500` | `rpm_ostree_install()` | SOSTITUIRE con `dnf_install()` |
| `nova-ai-core/src/agent.rs:30` | system prompt: rpm-ostree layering | SOSTITUIRE (testo prompt) |
| `nova-ai-core/src/watchers.rs:81-96` | `updates_alert()` parsa `AvailableUpdate:` | SOSTITUIRE (parser dnf) |
| `nova-ai-core/src/watchers.rs:113-116` | `run_checks()` lancia `rpm-ostree upgrade --check` | SOSTITUIRE (comando) |
| `nova-ai/README.md:111,113,141,168,481,485` | doc: bootc/rpm-ostree nei tool, "rpm-ostree vero" | SOSTITUIRE (doc) |

### 6.4 Le tre app — codice Rust

| File:riga | Contenuto | Verdetto |
|---|---|---|
| `novaos-apps/crates/novaos-common/src/lib.rs:9,21` | doc "ostree: rpm-ostree status --json parsing" + `pub mod ostree` | SOSTITUIRE/ELIMINARE col modulo |
| `novaos-common/src/ostree.rs` (intero, ~230 righe) | `Deployment`, `status_from_json`, `status()`, `pin_index_from_admin_status`, 4 test | **ELIMINARE** (o sostituire col backend snapshot scelto — vedi §4.3) |
| `novaos-common/src/de.rs:1-4` | doc "cambio via `bootc switch <ref>` (fallback `rpm-ostree rebase…`)" | SOSTITUIRE (doc + `image_ref()`/`IMAGE_VENDOR`/`IMAGE_TAG`) |
| `novaos-common/src/osrelease.rs:1-3` | doc: `VARIANT_ID` = nome immagine (`novaos-niri`) | SOSTITUIRE (doc; `current_de()` adatta il prefisso) |
| `novaos-setup/src/steps.rs:196` | `codec_repo_argv()`: `rpm-ostree install <rpmfusion url>` | SOSTITUIRE con `dnf install -y <url>` |
| `steps.rs:205-227` | `codec_install_argv()`: `rpm-ostree install` / `rpm-ostree override remove ffmpeg-free --install …` | SOSTITUIRE con `dnf install -y` / `dnf swap ffmpeg-free ffmpeg …` |
| `steps.rs:237-244` | `gaming_system_argv()`: `rpm-ostree install mangohud…` | SOSTITUIRE con `dnf install -y …` |
| `steps.rs:256` | `dev_git_argv()`: `rpm-ostree install git` | SOSTITUIRE con `dnf install -y git` |
| `steps.rs` (test, ~20 test) | assert sugli argv `rpm-ostree` | SOSTITUIRE insieme al codice |
| `steps.rs:130, ~410-430` | `StepSpec.needs_reboot` / `GroupOutcome.needs_reboot` / testi "Richiede riavvio" | ELIMINARE (su dnf niente riavvio) |
| `steps.rs:1-14` (doc di testa) | "I pacchetti layered rpm-ostree richiedono riavvio" + regola codec | SOSTITUIRE (doc) |
| `novaos-updates/src/checks.rs:3-7` | doc: exit 77 rpm-ostree, "No changes in:" bootc/uupd | SOSTITUIRE (doc + funzioni) |
| `checks.rs:315` | commento "uupd lo leggerebbe come update presente" | SOSTITUIRE |
| `checks.rs` (`verdict_rpm_ostree`, `verdict_bootc`, campi `CheckReport`) | verdetti rpm-ostree/bootc | SOSTITUIRE con verdetto dnf |
| `novaos-updates/src/main.rs` (tutta la logica worker) | `run_checks`, `spawn_apply` (bootc→rpm-ostree), `spawn_switch` (bootc switch), `spawn_rebase` (rpm-ostree rebase), righe "Deployment avviato"/staged, `UiEvent::RebaseDone` | SOSTITUIRE (check/apply/switch) — vedi §4.2 |
| `novaos-updates/README.md:18` | "stringa `No changes in:` (come fa uupd)" | SOSTITUIRE |
| `novaos-snapshots/src/main.rs` (intero, ~660 righe) | deploy/rollback/pin via rpm-ostree/ostree | **ELIMINARE / RISCRIVERE** (vedi §4.3) |
| `novaos-snapshots/src/rows.rs` (intero) | badge deployment, `can_deploy`, `pin_label` | ELIMINARE / RISCRIVERE col nuovo modello |
| `novaos-apps/README.md:10` | "rpm-ostree deployments as snapshots: boot, pin, rollback" | SOSTITUIRE |
| `system_files/usr/share/applications/novaos-snapshots.desktop:4` | "ripristina un deployment" | SOSTITUIRE (testo) |

### 6.5 README principale e docs

| File:riga | Contenuto | Verdetto |
|---|---|---|
| `README.md:3` | "NovaOS is an rpm-ostree / bootc distro in the style of Bluefin" | SOSTITUIRE (descrizione progetto) |
| `README.md:19-44` | sezione "Switching desktop" (`bootc switch`, `rpm-ostree rebase`, `rpm-ostree rollback`) | ELIMINARE / riscrivere come "Cambio desktop" dnf |
| `README.md:120` | "system package installs via rpm-ostree layering" | SOSTITUIRE |
| `README.md:172,176-187` | descrizione setup/updates/snapshots con rpm-ostree/bootc | SOSTITUIRE |
| `README.md:217-226` | sezione "Image signing" (Cosign keyless, `ostree-unverified-image`) | ELIMINARE (sostituire con checksum GPG delle ISO, se si vuole) |
| `README.md:252-253` | "No out-of-tree kernel modules. On ostree, akmods cannot compile at boot" | **SOSTITUIRE — e qui c'è un'opportunità**: su Workstation classica akmods **funzionano** (akmod-nvidia ecc. si compilano al boot). Il limite sparisce; se serve NVIDIA, è una strada aperta |
| `README.md:263-264` | "`rpm-ostree install` … can block `bootc upgrade`" | ELIMINARE |
| `README.md:268-269` | "`ffmpeg-free` conflict path, `bootc switch`, deploy/rollback and the `ostree admin status` format are all to be confirmed at first boot" | ELIMINARE (lista di verifiche Atomic, sostituita dalle verifiche Workstation in §8) |
| `README.md:271-285` | "Repository layout" (cita Containerfile, build/, iso/ BIB) | SOSTITUIRE (nuovo layout: kickstart/, ecc.) |
| `README.md:65-79` | "How it is built" (Containerfile, matrix, GHCR) | SOSTITUIRE |

### 6.6 Occorrenze innocue (solo commenti/doc storici)

- `build/00-image-info.sh:42-63` (spiegazione lunga del perché il transport è unverified) — sparisce con lo script.
- `build/20-packages-and-services.sh:46` ("bubblewrap: sandbox for NovaAI…") — innocua, resta vera.
- `build/90-cleanup.sh:173` ("uupd owns the update policy") — sparisce con lo script; uupd non esiste su Workstation.
- `desktops/*/packages.txt` (commenti che spiegano da dove vengono Hyprland/MangoWC/Dux Shell) — **restano validi**, solo da riadattare ai riferimenti kickstart.

---

## 7. Cosa è riutilizzabile e cosa va riscritto

### 7.1 Riutilizzabile così com'è (o con modifiche meccaniche)

| Cosa | Note |
|---|---|
| `desktops/*/packages.txt` (5 file) | Le liste pacchetti Fedora sono identiche; diventano `%packages` del kickstart (per-DE: 5 kickstart, o 1 kickstart base + 5 sezioni condizionali). Attenzione: `install_weak_deps=0` non è il default di dnf in kickstart — o si imposta nel kickstart (`%packages --nocore`? no: l'opzione è a livello dnf.conf; in kickstart si usa `repo` + `%packages` e le weak deps **vengono installate** di default, quindi le liste esplicite di `niri` restano comunque corrette, solo ridondanti) |
| Gruppo `cosmic-desktop` | `dnf group install -y cosmic-desktop` in `%post` (o `@cosmic-desktop` in `%packages`) |
| `system_files/` (quasi tutto) | skel Niri/Hyprland, `.desktop`, autostart, GDM dconf, fastfetch, gschema override, cosmic backgrounds, `mangowm.desktop`, Flathub remote, logo/wallpaper — da copiare in `%post` (con rinomina `novaos` → `novaworkstation`, §5.2) |
| `build/30-branding.sh` (logica) | I 3 passi girano in `%post`; solo il contesto cambia (niente più layer container) |
| `build/copr-helpers.sh` (logica) | `copr_install_isolated` riutilizzabile in `%post`; serve la variante persistente (repo che resta abilitato) |
| NovaAI — tutto tranne §3.6 | Core, UI, provider, TTS, Vosk, browser, watcher (tranne il check aggiornamenti), sandbox, keyring. Build in CI invece che nell'immagine |
| `novaos-setup` — UI + Flatpak + rustup | Solo gli argv RPM cambiano (§4.1) |
| `novaos-updates` — UI + logica Flatpak | Solo check/apply/switch cambiano (§4.2) |
| `novaos-common` — `system`, `flags`, `dates`, `notify`, parser `osrelease` | `flags` con path rinominato; `osrelease.current_de` adattato |
| `build/50-flatpaks.sh` (logica) | `flatpak install --system` BoxBuddy in `%post` |
| GDM come DM unico | Su Workstation GDM è già il default; resta solo la logica "disabilita altri DM" se un DE ne tira uno (es. `cosmic-greeter`) |
| `lxpolkit` autostart ovunque | Resta necessario su COSMIC e tiling (GNOME ha il suo) |

### 7.2 Da riscrivere da zero

| Cosa | Nuovo approccio |
|---|---|
| `Containerfile` (intero) | **Kickstart** (`.ks`): `%packages` (base Workstation + DE + tool condivisi), `%post` (overlay `system_files/`, branding, COPR/Terra, NovaAI, app, Flatpak). Base: i pacchetti di Fedora Workstation 45 (non un'immagine container). 5 kickstart (uno per DE) o 1 base + `%include` per DE |
| Build immagini (CI `build.yml`) | Workflow che gira `livemedia-creator` (serve runner Fedora o container privilegiato con lorax; in GitHub Actions: runner `ubuntu` + container `fedora:45` privilegiato, oppure self-hosted). Niente più push GHCR / firma Cosign; artefatti = ISO (+ checksum SHA256) come release artifact |
| ISO via BIB (`build-disk.yml`, `iso/*.toml`, `Justfile` `_build-bib`) | **lorax / livemedia-creator**: `livemedia-creator --make-iso --ks <file>.ks --iso-name …` (o `livemedia-creator --make-live` per live ISO). Il kickstart deve definire esplicitamente: partizionamento (`clearpart --all --initlabel`, `autopart --type=btrfs` o schema fisso), `bootloader`, `timezone`, `lang`, `keyboard it`, `user`/`rootpw` (o lasciare ad Anaconda: live ISO → `firstboot`? Le live ISO Fedora usano l'installer Anaconda grafico con creazione utente; il kickstart live tipico usa `%packages` + `%post` e lascia utente/disco ad Anaconda) |
| `00-image-info.sh` | `%post` che imposta l'identità in `/etc/os-release` (con i caveat di §6.2) + eventuale file `/usr/share/novaworkstation/release.json` (sostituto di `image-info.json`, se serve a qualcosa) |
| `90-cleanup.sh` | Non serve più nella forma attuale; resta solo: (a) decisione sui repo terze parti (restano abilitati), (b) decisione sul remote Flatpak Fedora, (c) pulizia cache dnf (`dnf clean all` in `%post`) |
| `novaos-updates` (check/apply/switch) | Nuova logica dnf (§4.2); la sezione "Cambio desktop" cambia significato |
| `novaos-snapshots` (intera app) | Decisione di prodotto tra snapper / dnf history / eliminazione (§4.3) |
| NovaAI tool `system`/`install_system_package` + watcher updates | Riscrittura dnf (§3.6) |
| `novaos-setup` passi RPM | `dnf install` / `dnf swap` (§4.1) |
| `Justfile` (ricette build) | Ricette `build-iso`/`build-live` via livemedia-creator; `run-vm-iso` resta valida (QEMU) ma con i nuovi percorsi output |
| Firma/verifica | Cosign → checksum SHA256 + eventuale firma GPG delle ISO (chiave da creare/gestire) |

### 7.3 Schema di massima della variante (proposta)

```
NovaWorkstation/
├── kickstart/
│   ├── novaworkstation-base.ks      # %packages base Workstation + tool condivisi
│   ├── novaworkstation-gnome.ks     # %include base + GNOME (+ gnome-tweaks)
│   ├── novaworkstation-cosmic.ks    # + @cosmic-desktop
│   ├── novaworkstation-hyprland.ks  # + COPR sdegler/hyprland + dms
│   ├── novaworkstation-mangowc.ks   # + Terra mangowm + dms
│   └── novaworkstation-niri.ks      # + niri + dms
├── system_files/                    # come ora, rinominato (vedi §5.2)
├── scripts/
│   ├── post-overlay.sh              # ex 10-overlay.sh
│   ├── post-branding.sh             # ex 30-branding.sh
│   ├── install-nova-ai.sh           # binario precompilato in CI + libvosk
│   ├── install-apps.sh              # binari precompilati in CI
│   └── install-flatpaks.sh          # ex 50-flatpaks.sh
├── nova-ai/                         # invariato tranne §3.6
├── novaos-apps/ → novaworkstation-apps/  # §4
├── .github/workflows/
│   ├── build.yml                    # cargo build/test + livemedia-creator ISO
│   └── (niente build-disk separato, o solo per qcow2)
└── Justfile                         # build-iso / run-vm-iso via livemedia-creator
```

Domanda aperta collegata: **5 ISO separate o 1 ISO con scelta del DE in Anaconda?** Fedora Workstation distribuisce 1 ISO per DE (Workstation = GNOME, spin separati per gli altri). 5 ISO = 5 build lorax (lente, ~GB ciascuna). 1 ISO con tutti i DE = immagine enorme + conflitti (portali, compositor) già documentati nel README come motivo per NON mettere tutto in un'immagine. La scelta più fedele a NovaOS è 5 ISO; la più economica è 1 ISO GNOME + DE installabili post-install via `novaworkstation-updates`.

---

## 8. Rischi, incognite e domande aperte

### 8.1 Cose non verificabili da qui

1. **NovaOS non è mai stata avviata.** Tutti i flussi (pkexec, `bootc switch`, deploy/rollback, formato `ostree admin status`, conflitto `ffmpeg-free`, autostart su ogni DE, patch gresource GDM su GNOME 51) sono **non verificati anche sulla variante Atomic**. La variante Workstation eredita questa incertezza e ne aggiunge di proprie: il primo boot della variante è il primo boot in assoluto di tutto il progetto.
2. **"GNOME 51" su Fedora 45.** Il repo dichiara GNOME 51 sulla base `silverblue-main:45` (`Containerfile:40`, `README.md:9`). Fedora 45 dovrebbe avere GNOME 49 (il ciclo Fedora: F45 → GNOME 49). **Verificare** quale versione di GNOME ha davvero Fedora Workstation 45 e quale ha `silverblue-main:45`: se la base ublue è più avanti, la variante Workstation potrebbe avere un GNOME diverso (e la patch gresource di `30-branding.sh` dipende dalla struttura del tema: GNOME 48+ ha già il tema spezzato in `gnome-shell-dark.css` ecc.).
3. **COPR `sdegler/hyprland`**: build F45 di Hyprland 0.57.0 esistenti al momento della verifica (25 nov 2026). I COPR non sono garantiti: verificare che i build ci siano ancora e che risolvano le dipendenze su Workstation 45.
4. **COPR `duxlabs/dms`**: Dux Shell 1.6.3 nel COPR vs upstream 2.1 (README: limite noto). Verificare compatibilità con Hyprland 0.57 / Niri correnti e se `quickshell`/`matugen` risolvono da `duxlabs/dux-repo` o Fedora.
5. **Terra `mangowm` 0.19.0**: repo di terze parti, può sparire o restare indietro. Verificare che `https://repos.fyralabs.com/terra45` risponda ancora e che il pacchetto ci sia; fallback COPR `dennemann/MangoWC` **non verificato** per F45.
6. **Gruppo `cosmic-desktop`**: nome e contenuto su Workstation 45 (il repo lo verificò solo su repodata F45 generica; il gruppo è lo stesso, ma va confermato che l'installazione su Workstation non tiri dipendenze in conflitto con GNOME preinstallato — se la ISO COSMIC parte dalla base Workstation con GNOME, i due DE coesistono: portali, `cosmic-greeter`, ecc.).
7. **`ffmpeg-free` su Workstation 45**: il percorso `dnf swap ffmpeg-free ffmpeg` presuppone che `ffmpeg-free` sia installato. Su Fedora Workstation `ffmpeg-free` è installato di default (fa parte del gruppo base), ma va confermato, così come il comportamento di `dnf swap` con i plugin GStreamer.
8. **`tuned-ppd` vs `power-profiles-daemon` su Workstation 45**: lo swap in `20-…` era condizionato alla presenza di `tuned-ppd` sulla base Silverblue. Verificare che Workstation 45 abbia `tuned-ppd` (probabile, è il default da F41) e che lo swap non rompa GNOME Settings (che su Workstation si aspetta `power-profiles-daemon` o `tuned-ppd` a seconda della versione).
9. **`dnf check-update` come sostituto del check aggiornamenti**: exit code documentati (0 = aggiornato, 100 = disponibili, 1 = errore), ma l'output e il comportamento con `--refresh`, con repo di terze parti lenti/falliti, e con `dnf5` vs `dnf4` vanno verificati. Alternativa: `dnf upgrade --check`? O PackageKit (`pkcon get-updates`) per integrarsi con GNOME Software? **Da decidere e testare.**
10. **lorax/livemedia-creator in CI**: build ISO Fedora in GitHub Actions richiede un ambiente Fedora privilegiato (loop device, `losetup`, SELinux). Su runner `ubuntu-24.04` serve un container Fedora `--privileged` con lorax installato; i tempi sono lunghi (ogni ISO = download di tutti i pacchetti + squashfs). Alternative: self-hosted runner Fedora, o Koji/COPR, o build locale sul laptop. **Da validare con un primo build di prova.**
11. **Dimensione ISO**: 5 DE con pacchetti + Flatpak BoxBuddy + NovaAI + modelli **non** inclusi (scaricati al primo uso). Stimare: la live ISO GNOME di Fedora è ~2.5 GB; con COSMIC/Hyprland/Dux Shell si resta plausibilmente sotto i 4 GB, ma va misurato. I wallpaper sono piccoli; il grosso è il set pacchetti.
12. **libvosk a build time**: il download dello zip upstream in `%post` (o in CI) richiede rete; se fallisce, NovaAI va built senza wake word (il fallback esiste già).
13. **Secure Boot**: le live ISO Fedora sono firmate e avviano con Secure Boot; una ISO custom via lorax usa il kernel Fedora firmato → OK in linea di principio, ma va testato (shim/MOK non servono se non si aggiungono moduli kernel; **akmods** — vedi §6.5 — cambiano il discorso: se si aggiunge NVIDIA via akmod, serve MOK/firma).
14. **`ostree admin status` / deploy / rollback**: formati mai confermati (TODO esplicito in `ostree.rs:113-116`). Irrilevante per la variante (il modulo sparisce), ma conferma che **nessuna** delle tre app è mai stata eseguita.

### 8.2 Domande aperte per chi costruirà la variante

1. **Quante ISO?** 5 (una per DE, fedele a NovaOS) o 1 (GNOME) + DE installabili dopo? Impatta CI, tempi di build, dimensione, e il senso della sezione "Cambio desktop" di `novaworkstation-updates`.
2. **Snapshot: snapper, dnf history, o niente?** (vedi §4.3). Se snapper: il layout btrfs di Anaconda (`autopart --type=btrfs`) crea già i sottovolumi? Serve `snapper` + config + integrazione GRUB (`snapper-rollback` / `grub-btrfs`)? Chi scrive il nuovo backend?
3. **Repo terze parti dopo l'installazione:** COPR `sdegler/hyprland`, `duxlabs/dms`, Terra restano abilitati (serve per gli aggiornamenti) o si disabilitano come su NovaOS (e allora Hyprland/Dux/MangoWC non si aggiornano più)? Raccomandazione: restano abilitati.
4. **Remote Flatpak Fedora:** si tiene il comportamento NovaOS (solo Flathub, `flatpak-add-fedora-repos.service` rimosso) o si lascia il default Workstation (Fedora + Flathub)? Su Workstation GNOME Software mostra entrambi; la scelta impatta cosa vede l'utente.
5. **Aggiornamenti di sistema:** `novaworkstation-updates` resta l'app di riferimento (con check dnf) o si delega a GNOME Software/PackageKit e l'app tiene solo Flatpak + cambio DE? Su Workstation GNOME Software aggiorna già tutto (dnf via PackageKit) — l'app rischia di duplicare.
6. **Cambio DE su Workstation:** installare il gruppo del nuovo DE e lasciare il vecchio installato (coesistenza, con i conflitti noti) o rimuovere il vecchio (rischioso: `dnf group remove` può togliere pacchetti condivisi)? E la sessione di default dopo il cambio?
7. **Rinominare i binari/crate?** `novaos-*` → `novaworkstation-*` ovunque (crate, binari, app ID, path) o tenere i nomi corti e rinominare solo i testi visibili? Il rename totale è più coerente ma tocca test, doc e `de.rs`; quello parziale è più economico ma lascia `novaos` in `ps`, nei path e nei log.
8. **Identità os-release:** `VARIANT_ID` personalizzato (`novaworkstation-<de>`) o `workstation` standard? Un `VARIANT_ID` custom aiuta `current_de()` e l'identificazione, ma diverge da Fedora e potrebbe confondere tool che si aspettano `workstation` (es. GNOME Software, `fedora-release` upgrades). Come gestire gli upgrade a F46 (`dnf system-upgrade`)?
9. **Distribuzione:** le ISO dove vivono? Release GitHub (limite 2 GB per file — attenzione alla dimensione!), o altro hosting? E la firma: checksum SHA256? GPG?
10. **NovaAI su Workstation:** il tool `install_system_package` diventa `dnf install` — si amplia anche a `remove`/`search`? E il watcher aggiornamenti usa `dnf check-update` in polling orario (costo: refresh metadati a ogni check)?
11. **Base di partenza del kickstart:** partire dai kickstart ufficiali Fedora (`fedora-live-workstation.ks` e spin) o scriverne uno da zero? Raccomandazione: partire da quelli ufficiali e fare override mirati (è il modo standard; evita di reinventare `%packages` base, `bootloader`, `services`, ecc.).
12. **Test:** chi fa il primo boot? Serve una VM (GNOME Boxes/QEMU) o il laptop con dual boot. Definire una checklist di primo boot (GDM, ogni DE, NovaAI tab + setup provider, setup codec/gaming/dev, updates check/apply, snapshots — o il suo sostituto — Flatpak, Dux Shell su tiling).

---

## Appendice A — File del repo per area (riferimento rapido)

| Area | File |
|---|---|
| Build container | `Containerfile`, `Justfile`, `.dockerignore`, `.gitignore` |
| CI | `.github/workflows/build.yml`, `.github/workflows/build-disk.yml` |
| Script build | `build/00-image-info.sh`, `build/10-overlay.sh`, `build/20-packages-and-services.sh`, `build/30-branding.sh`, `build/40-nova-ai.sh`, `build/45-novaos-apps.sh`, `build/50-flatpaks.sh`, `build/90-cleanup.sh`, `build/copr-helpers.sh` |
| Pacchetti DE | `desktops/gnome/packages.txt`, `desktops/cosmic/packages.txt`, `desktops/hyprland/packages.txt`, `desktops/mangowc/packages.txt` (+ `README.md`), `desktops/niri/packages.txt` |
| ISO | `iso/disk.toml`, `iso/iso.toml` |
| Branding/file | `system_files/` (25 file: dconf, fastfetch, skel niri/hypr, xdg autostart, applications, backgrounds, cosmic, flatpak remote, glib schemas, icone, pixmaps, wayland-sessions) |
| NovaAI | `nova-ai/Cargo.toml`, `nova-ai/nova-ai.desktop`, `nova-ai/crates/nova-ai-core/src/*.rs` (18 file), `nova-ai/crates/nova-ai-ui/src/*.rs` (6 file) |
| App | `novaos-apps/Cargo.toml`, `novaos-apps/crates/novaos-common/src/*.rs` (8 file), `novaos-apps/crates/novaos-{setup,updates,snapshots}/src/*.rs` |
| Doc | `README.md`, `nova-ai/README.md`, `novaos-apps/README.md`, `novaos-apps/crates/novaos-*/README.md`, `desktops/mangowc/README.md` |

## Appendice B — Verdetto sintetico per file (da eliminare / sostituire / tenere)

| File | Verdetto |
|---|---|
| `Containerfile` | ELIMINARE → kickstart |
| `Justfile` | RISCRIVERE (ricette lorax) |
| `.github/workflows/build.yml` | RISCRIVERE (cargo + lorax) |
| `.github/workflows/build-disk.yml` | ELIMINARE (confluisce in build.yml) |
| `iso/disk.toml`, `iso/iso.toml` | ELIMINARE → kickstart |
| `build/00-image-info.sh` | ELIMINARE → `%post` identità |
| `build/10-overlay.sh` | SOSTITUIRE → `%post` overlay |
| `build/20-packages-and-services.sh` | SOSTITUIRE → `%packages` + `%post` (contenuti validi) |
| `build/30-branding.sh` | SOSTITUIRE → `%post` (logica valida) |
| `build/40-nova-ai.sh` | SOSTITUIRE → build CI + install binario |
| `build/45-novaos-apps.sh` | SOSTITUIRE → build CI + install binari |
| `build/50-flatpaks.sh` | SOSTITUIRE → `%post` (logica valida) |
| `build/90-cleanup.sh` | ELIMINARE (quasi tutto) |
| `build/copr-helpers.sh` | TENERE (adattare: repo persistente) |
| `desktops/*/packages.txt` | TENERE (diventano `%packages`) |
| `system_files/` | TENERE (rinominare `novaos` → `novaworkstation`) |
| `nova-ai/` | TENERE tranne §3.6 (riscrittura dnf) |
| `novaos-apps/crates/novaos-common` | TENERE tranne `ostree.rs` (eliminare) e `de.rs`/`osrelease.rs` (adattare) |
| `novaos-apps/crates/novaos-setup` | TENERE UI; riscrivere argv RPM → dnf |
| `novaos-apps/crates/novaos-updates` | TENERE UI + Flatpak; riscrivere check/apply/switch |
| `novaos-apps/crates/novaos-snapshots` | ELIMINARE / RISCRIVERE (decisione §4.3) |
| `README.md` e doc | RISCRIVERE (descrizione, build, limiti) |
