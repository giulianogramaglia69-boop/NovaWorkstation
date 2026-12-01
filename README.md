# Nova Workstation

Nova Workstation è una variante di Fedora Workstation 45 classica
(installazione normale con dnf), basata su NovaOS.

Cinque live ISO, una per desktop — GNOME, COSMIC, Hyprland, MangoWC,
Niri — costruite con kickstart + lorax/livemedia-creator. Niente
immagini container, niente sistema a immagini immutabili: gli
aggiornamenti e il cambio di desktop passano da dnf, come su una
Fedora Workstation normale.

## Cosa c'è dentro

- **NovaAI** — l'agente AI di sistema (chat, tool, voce con wake word
  "Ehi Nova", provider OpenAI/Groq/OpenRouter/custom/Ollama). Stesso
  nome e stesso binario della variante a immagini: non si rinomina.
- **Le tre app di sistema** — `novaworkstation-setup` (benvenuto al
  primo avvio: codec, gaming, dev), `novaworkstation-updates`
  (aggiornamenti dnf + Flatpak + cambio desktop), e
  `novaworkstation-snapshots` (snapshot di sistema; backend in via di
  definizione — vedi "Limiti onesti").
- **Dux Shell** sui desktop tiling (Hyprland, MangoWC, Niri).
- **Branding Nova Workstation** — logo, wallpaper, schermata di login
  GDM con lo sfondo del wallpaper.
- **Solo Flathub** come remote Flatpak (il remote Fedora viene
  rimosso, come nella variante a immagini); BoxBuddy preinstallato.

## Differenze rispetto alla variante a immagini immutabili

| Aspetto | Variante a immagini | Nova Workstation |
|---|---|---|
| Base | Immagine container | Fedora Workstation 45 classica |
| Build | Containerfile | Kickstart + lorax/livemedia-creator |
| Pacchetti di sistema | Layering con riavvio | `dnf install`, immediato e reversibile (`dnf history undo`) |
| Aggiornamenti | Nuova immagine | `dnf upgrade` (o GNOME Software) |
| Cambio desktop | Sostituzione dell'immagine | `dnf group install` del nuovo desktop + scelta della sessione in GDM |
| Repository COPR/Terra | Disabilitati dopo l'installazione | Restano abilitati (servono per gli aggiornamenti) |
| Snapshot | Deployment del sistema | Da definire (snapper su btrfs è il candidato) |
| Distribuzione | Registro container | ISO + SHA256SUMS come artifact / GitHub Release |

Il partizionamento è `autopart --type=btrfs`: il volume btrfs è il
prerequisito del futuro backend snapshot con snapper.

## Nomi e identificativi (decisioni prese)

- Nome visualizzato: **Nova Workstation**; identificativi
  `novaworkstation`; app ID D-Bus `org.novaworkstation.*`; binari
  `novaworkstation-setup`, `novaworkstation-updates`,
  `novaworkstation-snapshots`.
- `VARIANT_ID`: `novaworkstation-<de>` (es. `novaworkstation-niri`).
- ISO: `novaworkstation-<de>-45-<data>.iso` (es.
  `novaworkstation-gnome-45-20261201.iso`).
- `NovaAI` / `nova-ai` NON si rinomina.
- Repository GitHub proposto: `giulianogramaglia69-boop/NovaWorkstation`
  — **da confermare, NON creato**.

## Layout del repository

```
kickstart/                  6 kickstart: base + uno per DE
scripts/
  make-overlay-tarball.sh   crea output/overlay.tar.gz + SHA256SUMS
  post-install.sh           entry point del %post (overlay, binari,
                            libvosk, branding, servizi, BoxBuddy)
  post-overlay.sh           copia system_files/ in /
  post-identity.sh          /usr/lib/os-release + release.json
  post-branding.sh          wallpaper, logo GDM, sfondo login
  post-services.sh          GDM unico DM, solo Flathub, power daemon
  post-de.sh                install specifici del DE (COPR/Terra)
  copr-helpers.sh           install COPR (variante persistente)
.github/workflows/build.yml cargo build/test + 5 ISO + release su tag
Justfile                    make-overlay / build-iso / build-all /
                            run-vm-iso / lint / check / clean
```

`nova-ai/`, `novaworkstation-apps/` e `system_files/` non sono in
questo albero: arrivano dagli agenti Rust e branding. Lo script
`make-overlay-tarball.sh` fallisce rumorosamente se manca uno di
questi input (niente placeholder silenziosi).

## Come funziona il build

La CI compila i binari Rust, poi uno script crea un tarball overlay
(`system_files/` + binari precompilati + `libvosk.so` + script
`%post`) servito via HTTP locale (`python3 -m http.server` sulla
porta 8000). Il `%post` del kickstart lo scarica da
`http://localhost:8000/overlay.tar.gz`, lo estrae nella root
installata e lancia `post-install.sh`. Lo stesso flusso vale in
locale via Justfile. Il server HTTP richiede `livemedia-creator
--no-virt`: con la VM di default, `localhost` sarebbe la VM e non
l'host che serve il tarball.

### Build in CI

Push su `main` o tag `v*` → workflow `Build ISOs`:

1. **rust** (ubuntu-24.04): toolchain Rust stabile, `cargo build
   --release --locked` di NovaAI e delle tre app, `cargo test --lib`,
   download di `libvosk.so` 0.3.45 (se fallisce, NovaAI viene
   compilato senza wake word e il fatto è segnalato); binari
   pubblicati come artifact `rust-binaries` (retention 7 giorni).
2. **iso** (matrice 5 DE, container `fedora:45` privilegiato):
   crea l'overlay, installa lorax, avvia il server HTTP, lancia
   `livemedia-creator --make-iso`, carica ISO + SHA256SUMS come
   artifact (retention 30 giorni).
3. **release** (solo su tag `v*`): carica ISO + checksum nella
   GitHub Release. **Attenzione: GitHub Release ha un limite di 2 GB
   per singolo file** — se una ISO lo supera, serve un altro hosting.

### Build locale

Prerequisiti: Fedora 45, root, `lorax` + `git`, Rust stabile +
dipendenze GTK/libadwaita (oppure binari già pronti), rete, ~20 GB
liberi per ISO.

```bash
just make-overlay          # crea output/overlay.tar.gz
sudo just build-iso gnome  # ISO in output/gnome/
just build-all             # tutti e cinque i desktop
just run-vm-iso gnome      # prova la ISO in QEMU/KVM (OVMF)
just lint                  # bash -n (+ shellcheck se presente)
just check                 # lint + formato + YAML + kickstart
```

## Installazione

Avvia la live ISO (è una Fedora live normale), installa con
Anaconda, riavvia. L'utente live è `liveuser` (autologin); in
installazione Anaconda chiede di creare l'utente reale. Al primo
avvio si apre `novaworkstation-setup` (codec multimediali, gaming,
dev) e NovaAI chiede provider e chiave API al primo lancio.

## Checklist primo boot

- [ ] GDM mostra lo sfondo Nova Workstation e il logo
- [ ] Login e desktop corretto per la ISO (GNOME / COSMIC / Hyprland /
      MangoWC / Niri)
- [ ] `fastfetch` mostra l'identità Nova Workstation
- [ ] NovaAI si apre, setup provider, wake word "Ehi Nova"
      (solo se `libvosk.so` era nel tarball)
- [ ] `novaworkstation-setup`: codec (conflitto `ffmpeg-free`),
      gaming, dev
- [ ] `novaworkstation-updates`: check e apply via dnf, Flatpak
- [ ] Dux Shell attivo sui tiling (Hyprland, MangoWC, Niri)
- [ ] `dnf upgrade` aggiorna anche Hyprland / Dux Shell / MangoWC
      (repository COPR/Terra abilitati)
- [ ] Flatpak: solo Flathub, BoxBuddy installato
- [ ] L'utente live è sparito dal sistema installato e l'autologin
      live non persiste

## Limiti onesti

- **Nessuna ISO è mai stata costruita.** Il flusso lorax in CI è da
  validare al primo run: è il rischio principale di questa
  infrastruttura (serve un container Fedora privilegiato con loop
  device e mount; i tempi per ISO sono lunghi).
- **Nessun primo boot.** Come la variante a immagini, nulla di tutto
  questo è mai stato eseguito su un sistema reale.
- I kickstart sono scritti da zero: i kickstart ufficiali Fedora 45
  non erano scaricabili (pagure.io è stato dismesso nel 2026; i raw
  URL rispondono 404 e il clone git si interrompe). La struttura
  segue lo standard dei live kickstart Fedora e i gruppi sono stati
  verificati contro i comps F45, ma solo il primo build lorax dirà
  se la sintassi e i pacchetti sono corretti.
- `novaworkstation-snapshots` è in attesa di decisione (snapper su
  btrfs, cronologia dnf, o eliminazione): il partizionamento btrfs è
  già predisposto per snapper.
- L'identità in `/usr/lib/os-release` può essere sovrascritta dagli
  aggiornamenti di `fedora-release`: l'identità stabile vive in
  `/usr/share/novaworkstation/release.json` (vedi
  `scripts/post-identity.sh`).
- La patch dello sfondo GDM dipende dalla struttura del tema GNOME
  Shell (spezzato in dark/light/high-contrast da GNOME 48): se un
  giorno cambia, il passo avverte e continua senza rompere il build.
- L'autologin live (`liveuser`) e la rimozione dell'utente live
  all'installazione sono da verificare al primo boot installato.
- Il pacchetto `livesys-scripts` e il gruppo `@workstation-product`
  sono inclusi seguendo lo standard dei live Fedora, ma la loro
  presenza esatta in F45 è verificata solo dai comps per i gruppi,
  non da un build reale.

## Verifiche fatte durante la stesura

- **GNOME 51 su Fedora 45** (non 49): verificato il 2026-12-01
  contro la repodata F45 release — `gnome-shell 51.0-1.fc45`,
  `gdm 51.0`, `gnome-software 51.0`. Il sospetto sul "GNOME 51"
  dichiarato dalla variante a immagini era infondato: Fedora 45
  segue GNOME 51 (ciclo semestrale: F43→49, F44→50, F45→51) e
  Fedora Magazine lo conferma ("based on GNOME 51").
- Gruppi comps F45 verificati: `core`, `standard`,
  `hardware-support`, `fonts`, `multimedia`,
  `networkmanager-submodules`, `printing`, `workstation-product`,
  `gnome-desktop`, `cosmic-desktop` (tutti presenti).
- Pacchetti repodata F45: `tuned-ppd` 2.28.0,
  `power-profiles-daemon` 0.30, `niri` 26.04, `cosmic-session`
  1.10.0, `lorax` 45.4.
- `bash -n` su tutti gli script, parsing YAML del workflow,
  `ksvalidator` su tutti e 6 i kickstart: esiti nel rapporto di
  consegna (il build ISO vero resta da fare).

## Licenza

GPLv3 — vedi `LICENSE`.
