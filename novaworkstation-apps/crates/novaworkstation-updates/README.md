# Nova Workstation Aggiornamenti

App di sistema (`org.novaworkstation.Updates`, binario `novaworkstation-updates`): controlla e
applica gli aggiornamenti di sistema, aggiorna i Flatpak e cambia desktop.

## Cosa fa

- **Sistema corrente**: nome e variante da `/etc/os-release` (`PRETTY_NAME`,
  `VARIANT_ID`).
- **Controllo aggiornamenti** (pulsante "Controlla aggiornamenti", un
  verdetto per sorgente + verdetto combinato):
  - `dnf check-update` — exit 100 = aggiornamenti disponibili,
    0 = sistema aggiornato, 1 = errore (documentato nel man); l'output
    viene parsato per elencare i pacchetti aggiornabili.
  - `flatpak remote-ls --system --updates` e `--user --updates` —
    elencano gli aggiornamenti senza applicarli.
- **Applica aggiornamento di sistema**: dopo conferma, in streaming nel
  log `pkexec dnf upgrade -y`. Gli aggiornamenti sono attivi subito
  (niente riavvio obbligatorio; serve solo se è stato aggiornato il
  kernel). A successo: notifica.
- **Aggiorna Flatpak**: in streaming `pkexec flatpak update --system -y`
  e poi `flatpak update --user -y` (senza pkexec), esito per ambito nel log.
- **Cambio desktop**: una riga per ciascuno dei 5 DE (GNOME, COSMIC,
  Hyprland, MangoWC, Niri) con il comando dnf che verrà eseguito e badge
  "In uso". Conferma, poi in streaming: prima `pkexec dnf copr enable -y`
  per i COPR richiesti (Hyprland: sdegler/hyprland + duxlabs/dms; Niri e
  MangoWC: duxlabs/dms), poi `pkexec dnf group install` (GNOME, COSMIC)
  o `pkexec dnf install` (Hyprland, MangoWC, Niri). Il desktop attuale
  **resta installato**: i due coesistono e la sessione si sceglie da GDM
  al login. MangoWC richiede anche il repo Terra (nota in UI).
- **Log**: TextView monospace con autoscroll; "Riavvia ora" (conferma →
  `pkexec systemctl reboot`) sempre disponibile (serve dopo gli upgrade
  che toccano il kernel).

## Comandi usati

| Operazione | Comando |
|---|---|
| Check sistema | `dnf check-update` (exit 100 = disponibili, 0 = aggiornato) |
| Check Flatpak | `flatpak remote-ls --system/--user --updates` |
| Upgrade sistema | `pkexec dnf upgrade -y` |
| Upgrade Flatpak | `pkexec flatpak update --system -y`, `flatpak update --user -y` |
| Cambio desktop | `pkexec dnf copr enable -y <repo>` (se serve) + `pkexec dnf group install` / `dnf install` |
| Riavvio | `pkexec systemctl reboot` |
| Notifica | `notify-send` (via `novaworkstation-common`) |

## Architettura

- `src/main.rs`: UI libadwaita (stesso pattern di `nova-ai-ui`:
  `adw::Application` single-instance, worker thread + `async_channel`
  verso il main loop). Tutte le operazioni lunghe girano in worker thread.
- `src/checks.rs`: logica pura dei verdetti (exit code di
  `dnf check-update`, parsing dell'output dnf e di `flatpak remote-ls
  --updates`) con unit test. Niente UI e niente rete nei test.
- `src/../novaworkstation-common/src/de.rs`: mappa DE → target dnf
  (`install_target`, `install_summary`) con unit test.

## Limiti e TODO (da confermare su Fedora reale)

- **L'UI si può solo type-checkare su questa VM** (niente GTK reale):
  `cargo check` con i `.pc` stub in `$HOME/tmp/fake-pkgconfig`.
  L'app non è mai stata eseguita, né su Fedora reale né altrove.
- Il formato esatto di `flatpak remote-ls --updates` e l'output di
  `dnf check-update` con repo di terze parti lenti o falliti vanno
  confermati sul sistema reale; se il parse non torna, il verdetto
  diventa "Non determinabile" invece di indovinare (vedi TODO in
  `checks.rs`).
- I flussi pkexec (agente polkit del DE, password) e l'installazione
  di un secondo DE su hardware vero non sono mai stati provati da
  questa app.
- Il gruppo dnf di GNOME è `Fedora Workstation` e il gruppo COSMIC è
  `@cosmic-desktop`: i nomi dei gruppi vanno confermati su Fedora 45
  (se il nome non risolve, `dnf group install` fallisce e l'app lo
  riporta onestamente).
