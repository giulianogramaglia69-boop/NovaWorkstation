# novaworkstation-snapshots

App libadwaita (`org.novaworkstation.Snapshots`, binario `novaworkstation-snapshots`) che
elenca gli snapshot btrfs di snapper come snapshot del sistema, con azioni
per crearne uno, ripristinarlo, proteggerlo dalla pulizia automatica ed
eliminarlo.

## Cosa fa

- **Elenco snapshot**: legge `snapper list` (via
  `novaworkstation-common::snapper::list_snapshots`, `--jsonout` se
  disponibile, altrimenti parsing della tabella testuale) e mostra una
  riga per snapshot con descrizione, data leggibile, numero, tipo
  (pre/post/single) e badge **Corrente** / **Protetto**. Pulsante
  **Aggiorna** in header per ricaricare.
- **Crea snapshot**: dialogo con campo descrizione (default "Snapshot
  manuale") → `pkexec snapper create -d <descrizione>` in streaming
  nel registro → a successo ricarica la lista.
- **Ripristina**: dialogo di conferma → `pkexec snapper rollback <numero>`
  in streaming nel registro → a successo compare **Riavvia ora**.
- **Mantieni / Rimuovi protezione**: `pkexec snapper modify
  --cleanup-algorithm number <numero>` (protetto: mai cancellato
  automaticamente) oppure `--cleanup-algorithm timeline <numero>`
  (rimuove la protezione) — l'equivalente del vecchio "pin" —
  e ricarica la lista.
- **Elimina**: dialogo di conferma distruttiva →
  `pkexec snapper delete <numero>` in streaming → ricarica la lista.
- **Torna al precedente**: dialogo di conferma → rollback allo snapshot
  più recente diverso da quello corrente → a successo compare
  **Riavvia ora**.
- **Riavvia ora**: visibile dopo un rollback riuscito; conferma →
  `pkexec systemctl reboot`.
- **Registro**: TextView monospace con autoscroll per output ed errori
  dei comandi privilegiati; gli errori sono sempre visibili anche nel
  messaggio di stato sopra la lista.

Se snapper non è installato o la config `root` non esiste, la UI lo dice
onestamente e mostra il comando per configurarlo (`dnf install -y
snapper`, `snapper -c root create-config /`) invece di fingere snapshot.

## Comandi usati

| Azione | Comando |
| --- | --- |
| Elenco | `snapper --jsonout list` (fallback `snapper list`) |
| Crea | `pkexec snapper create -d <descrizione>` |
| Proteggi | `pkexec snapper modify --cleanup-algorithm number <numero>` |
| Rimuovi protezione | `pkexec snapper modify --cleanup-algorithm timeline <numero>` |
| Elimina | `pkexec snapper delete <numero>` |
| Rollback | `pkexec snapper rollback <numero>` |
| Riavvio | `pkexec systemctl reboot` |

## Struttura

- `src/main.rs`: UI (adw::Application single-instance, worker thread +
  `async_channel` verso il main loop — stesso pattern di `nova-ai-ui`),
  dialoghi di conferma, comandi privilegiati in streaming, registro.
- `src/rows.rs`: logica di presentazione (etichette riga, badge,
  disponibilità azioni) con unit test, senza codice UI.
- La logica snapper (modello `Snapshot`, parsing JSON e testuale,
  argv dei comandi) vive in `novaworkstation-common/src/snapper.rs`.

## Limiti / TODO (da verificare su Fedora reale)

- **L'UI si può solo type-checkare su questa VM** (niente GTK reale):
  `cargo check` con `PKG_CONFIG_PATH=$HOME/tmp/fake-pkgconfig`.
  La finestra non è mai stata eseguita né vista.
- **Formato di `snapper --jsonout list` e di `snapper list`**: i parser
  in `novaworkstation-common` sono scritti tolleranti (ricerca
  ricorsiva dell'array, più formati di data), ma lo schema esatto e il
  formato data su Fedora reale non sono mai stati visti: vanno
  confermati; se il parse non torna, la lista si svuota con spiegazione
  invece di indovinare.
- **Lettura di `snapper list` da non-root**: non è certo che funzioni
  senza privilegi; il codice riprova con pkexec se fallisce.
- **Flussi pkexec**: mai provati qui. Se manca l'agente polkit
  (lxpolkit sui tiling, gnome-shell su GNOME), pkexec fallisce e l'app
  mostra l'errore suggerendo il terminale.
- **Rollback / riavvio**: mai eseguiti su hardware vero.
- Il pulsante **Mantieni** resta disponibile anche sullo snapshot
  corrente (proteggere lo snapshot corrente lo salva dalla pulizia
  automatica); **Ripristina** invece è nascosto per il corrente.
