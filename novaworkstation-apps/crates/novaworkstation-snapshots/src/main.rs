//! novaworkstation-snapshots — elenco degli snapshot btrfs (snapper).
//!
//! Finestra libadwaita (`org.novaworkstation.Snapshots`, single-instance):
//! una riga per snapshot con badge (Attuale / Protetto / Pre / Post) e
//! azioni Ripristina / Mantieni / Rimuovi protezione / Elimina, più
//! "Crea snapshot", "Torna al precedente" (rollback allo snapshot più
//! recente) e "Riavvia ora" dopo un rollback riuscito.
//!
//! Se snapper non è installato o la config `root` non esiste, la UI
//! lo dice onestamente e indica il comando per configurarlo, invece
//! di fingere snapshot.
//!
//! Tutte le operazioni privilegiate passano da pkexec e girano in
//! worker thread; i risultati tornano in UI su un `async_channel`
//! (stesso pattern di `nova-ai-ui`: worker thread + canale verso il
//! main loop). L'output dei comandi finisce nel registro in fondo.
//!
//! La UI si può solo type-checkare su questa VM (niente GTK reale):
//! vedi README.md.

use novaworkstation_snapshots::rows;

use std::cell::RefCell;
use std::rc::Rc;

use adw::Application;
use adw::prelude::*;
use gio::ApplicationFlags;
use novaworkstation_common::notify::notify;
use novaworkstation_common::snapper::{self, SnapperStatus, Snapshot};
use novaworkstation_common::system::{self, run_streaming};

/// Operazione privilegiata in corso (per log, notifiche e UI).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpKind {
    Create,
    Delete,
    Rollback,
    Keep,
    Unkeep,
    Reboot,
}

impl OpKind {
    /// Nome dell'operazione (per i messaggi di errore).
    fn label(self) -> &'static str {
        match self {
            OpKind::Create => "Creazione dello snapshot",
            OpKind::Delete => "Eliminazione dello snapshot",
            OpKind::Rollback => "Rollback",
            OpKind::Keep => "Protezione dello snapshot",
            OpKind::Unkeep => "Rimozione della protezione",
            OpKind::Reboot => "Riavvio",
        }
    }

    /// Riga di log a operazione riuscita.
    fn done_label(self) -> &'static str {
        match self {
            OpKind::Create => "Snapshot creato.",
            OpKind::Delete => "Snapshot eliminato.",
            OpKind::Rollback => "Rollback riuscito.",
            OpKind::Keep => "Protezione applicata.",
            OpKind::Unkeep => "Protezione rimossa.",
            OpKind::Reboot => "Riavvio avviato.",
        }
    }

    /// Testo della notifica a operazione riuscita.
    fn success_note(self) -> &'static str {
        match self {
            OpKind::Create => "Snapshot creato.",
            OpKind::Delete => "Snapshot eliminato.",
            OpKind::Rollback => "Rollback pronto: riavvia per applicarlo.",
            OpKind::Keep => "Snapshot protetto dalla pulizia automatica.",
            OpKind::Unkeep => "Protezione rimossa.",
            OpKind::Reboot => "Riavvio in corso.",
        }
    }
}

/// Eventi dai worker thread verso il main loop.
enum UiEvent {
    /// `snapper list` completato (lista o stato di indisponibilità).
    Loaded(Result<Vec<Snapshot>, SnapperStatus>),
    /// Una riga di output di un comando privilegiato.
    LogLine(String),
    /// Un'operazione privilegiata è terminata.
    OpFinished {
        kind: OpKind,
        code: Option<i32>,
        error: Option<String>,
    },
}

/// Stato condiviso della finestra.
struct Ui {
    win: adw::ApplicationWindow,
    tx: async_channel::Sender<UiEvent>,
    list: gtk4::ListBox,
    status_label: gtk4::Label,
    log_buffer: gtk4::TextBuffer,
    log_scroll: gtk4::ScrolledWindow,
    refresh_btn: gtk4::Button,
    create_btn: gtk4::Button,
    rollback_btn: gtk4::Button,
    reboot_btn: gtk4::Button,
    snapshots: Vec<Snapshot>,
    busy: bool,
}

/// Aggiorna la sensibilità dei pulsanti in base a `busy` e alla lista.
fn set_busy(ui: &Rc<RefCell<Ui>>, busy: bool) {
    let mut guard = ui.borrow_mut();
    guard.busy = busy;
    guard.refresh_btn.set_sensitive(!busy);
    guard.create_btn.set_sensitive(!busy);
    guard.reboot_btn.set_sensitive(!busy);
    guard
        .rollback_btn
        .set_sensitive(!busy && rows::can_rollback(&guard.snapshots));
}

/// Mostra (o nasconde, se vuoto) il messaggio di stato sopra la lista.
fn set_status(ui: &Rc<RefCell<Ui>>, text: &str) {
    let guard = ui.borrow();
    guard.status_label.set_text(text);
    guard.status_label.set_visible(!text.is_empty());
}

/// Aggiunge una riga al registro e scorre in fondo.
fn append_log(ui: &Rc<RefCell<Ui>>, line: &str) {
    let guard = ui.borrow();
    guard
        .log_buffer
        .insert(&mut guard.log_buffer.end_iter(), &format!("{line}\n"));
    let adj = guard.log_scroll.vadjustment();
    adj.set_value(adj.upper() - adj.page_size());
}

/// Ricarica la lista da `snapper list` (worker thread). Se snapper
/// non è utilizzabile, l'errore è lo stato onesto (installato?
/// configurato?) invece di un dettaglio tecnico nudo.
fn refresh(ui: &Rc<RefCell<Ui>>) {
    if ui.borrow().busy {
        return;
    }
    set_busy(ui, true);
    set_status(ui, "Caricamento degli snapshot…");
    append_log(ui, "$ snapper list");
    let tx = ui.borrow().tx.clone();
    std::thread::spawn(move || {
        let result = if !system::command_exists("snapper") {
            Err(SnapperStatus::NotInstalled)
        } else {
            match snapper::list_snapshots() {
                Ok(snaps) => Ok(snaps),
                Err(detail) => Err(SnapperStatus::NotConfigured(detail)),
            }
        };
        let _ = tx.send_blocking(UiEvent::Loaded(result));
    });
}

/// Ricostruisce le righe della lista dagli snapshot correnti.
fn rebuild_list(ui: &Rc<RefCell<Ui>>) {
    let list = ui.borrow().list.clone();
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    for snap in ui.borrow().snapshots.clone() {
        list.append(&build_row(ui, &snap));
    }
}

/// Una riga snapshot: titolo, sottotitolo, badge e pulsanti azione.
fn build_row(ui: &Rc<RefCell<Ui>>, snap: &Snapshot) -> gtk4::ListBoxRow {
    let view = rows::row_view(snap);

    let title = gtk4::Label::new(Some(&view.title));
    title.set_xalign(0.0);
    title.add_css_class("title-4");
    let subtitle = gtk4::Label::new(Some(&view.subtitle));
    subtitle.set_xalign(0.0);
    subtitle.add_css_class("dim-label");
    subtitle.set_wrap(true);

    let text = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    text.set_hexpand(true);
    text.append(&title);
    text.append(&subtitle);
    if !view.badges.is_empty() {
        let badges = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        badges.set_margin_top(4);
        for badge in &view.badges {
            let label = gtk4::Label::new(Some(badge.label()));
            label.add_css_class("snap-badge");
            badges.append(&label);
        }
        text.append(&badges);
    }

    let row_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    row_box.set_margin_top(8);
    row_box.set_margin_bottom(8);
    row_box.set_margin_start(8);
    row_box.set_margin_end(8);
    row_box.append(&text);

    if view.can_rollback {
        let snap = snap.clone();
        let ui = ui.clone();
        let btn = gtk4::Button::with_label("Ripristina");
        btn.add_css_class("suggested-action");
        btn.set_tooltip_text(Some(
            "Torna a questo snapshot al prossimo riavvio (snapper rollback)",
        ));
        btn.connect_clicked(move |_| {
            if ui.borrow().busy {
                return;
            }
            let number = snap.number;
            let label = snap.label();
            let ui = ui.clone();
            let win = ui.borrow().win.clone();
            confirm(
                &win,
                "Tornare a questo snapshot?",
                &format!(
                    "Il sistema tornerà allo snapshot «{label}» (#{number}) al prossimo riavvio."
                ),
                "Ripristina",
                true,
                move || {
                    run_privileged_streaming(&ui, OpKind::Rollback, snapper::rollback_argv(number));
                },
            );
        });
        row_box.append(&btn);
    }

    {
        let snap = snap.clone();
        let ui = ui.clone();
        let btn = gtk4::Button::with_label(view.keep_label);
        btn.set_tooltip_text(Some(if snap.is_kept() {
            "Toglie la protezione dalla pulizia automatica"
        } else {
            "Protegge lo snapshot dalla pulizia automatica"
        }));
        btn.connect_clicked(move |_| {
            if ui.borrow().busy {
                return;
            }
            let number = snap.number;
            let keep = !snap.is_kept();
            let kind = if keep { OpKind::Keep } else { OpKind::Unkeep };
            run_privileged_streaming(&ui, kind, snapper::set_keep_argv(number, keep));
        });
        row_box.append(&btn);
    }

    if view.can_delete {
        let snap = snap.clone();
        let ui = ui.clone();
        let btn = gtk4::Button::with_label("Elimina");
        btn.add_css_class("destructive-action");
        btn.connect_clicked(move |_| {
            if ui.borrow().busy {
                return;
            }
            let number = snap.number;
            let label = snap.label();
            let ui = ui.clone();
            let win = ui.borrow().win.clone();
            confirm(
                &win,
                "Eliminare questo snapshot?",
                &format!("Lo snapshot «{label}» (#{number}) verrà eliminato per sempre."),
                "Elimina",
                true,
                move || {
                    run_privileged_streaming(&ui, OpKind::Delete, snapper::delete_argv(number));
                },
            );
        });
        row_box.append(&btn);
    }

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&row_box));
    row
}

/// Dialogo di conferma (adw::AlertDialog). `on_confirm` gira solo se
/// l'utente sceglie la risposta di conferma.
fn confirm(
    parent: &adw::ApplicationWindow,
    heading: &str,
    body: &str,
    confirm_label: &str,
    destructive: bool,
    on_confirm: impl FnOnce() + 'static,
) {
    let dialog = adw::AlertDialog::builder().build();
    dialog.set_heading(Some(heading));
    dialog.set_body(body);
    dialog.add_response("annulla", "Annulla");
    dialog.add_response("conferma", confirm_label);
    dialog.set_default_response(Some("annulla"));
    dialog.set_close_response("annulla");
    dialog.set_response_appearance(
        "conferma",
        if destructive {
            adw::ResponseAppearance::Destructive
        } else {
            adw::ResponseAppearance::Suggested
        },
    );
    dialog.choose(parent, None::<&gio::Cancellable>, move |resp| {
        if resp.as_str() == "conferma" {
            on_confirm();
        }
    });
}

/// Azione di conferma in attesa per il dialogo di creazione
/// (presa una sola volta dal dialogo).
type PromptAction = Rc<RefCell<Option<Box<dyn FnOnce(String)>>>>;

/// Dialogo con campo di testo per la descrizione del nuovo snapshot
/// (AdwAlertDialog con `extra_child`: un `Entry` per la descrizione).
fn prompt_description(parent: &adw::ApplicationWindow, on_confirm: impl FnOnce(String) + 'static) {
    let entry = gtk4::Entry::builder()
        .placeholder_text("Descrizione (es. prima degli aggiornamenti)")
        .build();
    let dialog = adw::AlertDialog::builder().build();
    dialog.set_heading(Some("Crea snapshot"));
    dialog.set_body("Descrizione dello snapshot:");
    dialog.add_response("annulla", "Annulla");
    dialog.add_response("crea", "Crea");
    dialog.set_default_response(Some("crea"));
    dialog.set_close_response("annulla");
    dialog.set_response_appearance("crea", adw::ResponseAppearance::Suggested);
    dialog.set_extra_child(Some(&entry));
    let action: PromptAction = Rc::new(RefCell::new(Some(Box::new(on_confirm))));
    dialog.choose(parent, None::<&gio::Cancellable>, move |resp| {
        if resp.as_str() == "crea"
            && let Some(run) = action.borrow_mut().take()
        {
            let text = entry.text().trim().to_string();
            let desc = if text.is_empty() {
                "Snapshot manuale".to_string()
            } else {
                text
            };
            run(desc);
        }
    });
}

/// Esegue `argv` con pkexec in streaming (worker thread): ogni riga
/// va nel registro, l'esito torna come `OpFinished`.
fn run_privileged_streaming(ui: &Rc<RefCell<Ui>>, kind: OpKind, argv: Vec<String>) {
    if ui.borrow().busy {
        return;
    }
    set_busy(ui, true);
    append_log(ui, &format!("$ pkexec {}", argv.join(" ")));
    let tx = ui.borrow().tx.clone();
    std::thread::spawn(move || {
        let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
        let tx_lines = tx.clone();
        let on_line = |line: &str| {
            let _ = tx_lines.send_blocking(UiEvent::LogLine(line.to_string()));
        };
        let result = run_streaming(&refs, true, &on_line);
        let (code, error) = match result {
            Ok(code) => (code, None),
            Err(err) => (None, Some(err)),
        };
        let _ = tx.send_blocking(UiEvent::OpFinished { kind, code, error });
    });
}

/// Crea uno snapshot con la descrizione data (dopo conferma).
fn start_create(ui: &Rc<RefCell<Ui>>, description: String) {
    run_privileged_streaming(ui, OpKind::Create, snapper::create_argv(&description));
}

/// Rollback allo snapshot più recente (dopo conferma).
fn start_rollback(ui: &Rc<RefCell<Ui>>) {
    let number = {
        let guard = ui.borrow();
        snapper::previous(&guard.snapshots).map(|s| s.number)
    };
    let Some(number) = number else {
        return;
    };
    run_privileged_streaming(ui, OpKind::Rollback, snapper::rollback_argv(number));
}

/// Riavvio: `pkexec systemctl reboot` (dopo conferma, worker thread).
fn start_reboot(ui: &Rc<RefCell<Ui>>) {
    if ui.borrow().busy {
        return;
    }
    set_busy(ui, true);
    append_log(ui, "$ pkexec systemctl reboot");
    let tx = ui.borrow().tx.clone();
    std::thread::spawn(move || {
        let (code, error) = match system::run_privileged(&["systemctl", "reboot"]) {
            Ok(out) => {
                for line in out.combined().lines() {
                    let _ = tx.send_blocking(UiEvent::LogLine(line.to_string()));
                }
                (out.code, None)
            }
            Err(err) => (None, Some(err)),
        };
        let _ = tx.send_blocking(UiEvent::OpFinished {
            kind: OpKind::Reboot,
            code,
            error,
        });
    });
}

/// Gestisce un evento arrivato dai worker thread (main loop).
fn handle_event(ui: &Rc<RefCell<Ui>>, event: UiEvent) {
    match event {
        UiEvent::Loaded(result) => {
            match result {
                Ok(snapshots) => {
                    set_status(ui, "");
                    ui.borrow_mut().snapshots = snapshots;
                    rebuild_list(ui);
                    if ui.borrow().snapshots.is_empty() {
                        set_status(ui, "Nessuno snapshot trovato.");
                    }
                }
                Err(status) => {
                    ui.borrow_mut().snapshots.clear();
                    rebuild_list(ui);
                    let msg = rows::snapper_unavailable_message(&status);
                    set_status(ui, &msg);
                    append_log(ui, &msg);
                }
            }
            set_busy(ui, false);
        }
        UiEvent::LogLine(line) => append_log(ui, &line),
        UiEvent::OpFinished { kind, code, error } => {
            set_busy(ui, false);
            match (code, error) {
                (Some(0), _) => {
                    append_log(ui, kind.done_label());
                    notify("Nova Workstation Snapshot", kind.success_note());
                    if matches!(kind, OpKind::Rollback) {
                        ui.borrow().reboot_btn.set_visible(true);
                        set_status(ui, "Snapshot pronto: riavvia per applicarlo.");
                    }
                    refresh(ui);
                }
                (Some(code), _) => {
                    let msg = format!(
                        "{} fallito (codice {code}). Vedi il registro. Se pkexec non trova \
                         l'agente polkit, esegui il comando da terminale.",
                        kind.label()
                    );
                    append_log(ui, &msg);
                    set_status(ui, &msg);
                    notify(
                        "Nova Workstation Snapshot",
                        "Operazione fallita: vedi il registro.",
                    );
                }
                (None, Some(err)) => {
                    let msg = format!(
                        "{} non avviato: {err}. Se pkexec non trova l'agente polkit, esegui il \
                         comando da terminale.",
                        kind.label()
                    );
                    append_log(ui, &msg);
                    set_status(ui, &msg);
                    notify(
                        "Nova Workstation Snapshot",
                        "Operazione fallita: vedi il registro.",
                    );
                }
                (None, None) => {
                    let msg = format!(
                        "{} interrotto (processo terminato da un segnale).",
                        kind.label()
                    );
                    append_log(ui, &msg);
                    set_status(ui, &msg);
                }
            }
        }
    }
}

/// Costruisce la finestra principale e installa il ricevitore eventi.
fn build_window(app: &Application) -> Rc<RefCell<Ui>> {
    let win = adw::ApplicationWindow::builder()
        .application(app)
        .title("Snapshot di sistema")
        .default_width(680)
        .default_height(600)
        .build();

    let header = adw::HeaderBar::new();
    let title = gtk4::Label::new(Some("Snapshot di sistema"));
    title.add_css_class("title");
    header.set_title_widget(Some(&title));
    let create_btn = gtk4::Button::with_label("Crea snapshot");
    create_btn.add_css_class("suggested-action");
    create_btn.set_tooltip_text(Some("Crea uno snapshot del sistema ora"));
    header.pack_start(&create_btn);
    let refresh_btn = gtk4::Button::with_label("Aggiorna");
    refresh_btn.set_tooltip_text(Some("Ricarica l'elenco degli snapshot"));
    header.pack_end(&refresh_btn);
    win.set_titlebar(Some(&header));

    let status_label = gtk4::Label::new(None);
    status_label.set_xalign(0.0);
    status_label.set_wrap(true);
    status_label.set_visible(false);

    let list = gtk4::ListBox::new();
    list.set_selection_mode(gtk4::SelectionMode::None);
    let list_scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .child(&list)
        .build();
    list_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);

    let rollback_btn = gtk4::Button::with_label("Torna al precedente");
    rollback_btn.add_css_class("destructive-action");
    rollback_btn.set_tooltip_text(Some(
        "Torna allo snapshot più recente al prossimo riavvio (snapper rollback)",
    ));
    let reboot_btn = gtk4::Button::with_label("Riavvia ora");
    reboot_btn.add_css_class("suggested-action");
    reboot_btn.set_visible(false);
    let bottom = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    bottom.append(&rollback_btn);
    let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    bottom.append(&spacer);
    bottom.append(&reboot_btn);

    let log_label = gtk4::Label::new(Some("Registro"));
    log_label.set_xalign(0.0);
    log_label.add_css_class("heading");
    let log_text = gtk4::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .build();
    let log_buffer = log_text.buffer();
    let log_scroll = gtk4::ScrolledWindow::builder().child(&log_text).build();
    log_scroll.set_min_content_height(140);
    log_scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);

    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.append(&status_label);
    content.append(&list_scroll);
    content.append(&bottom);
    content.append(&log_label);
    content.append(&log_scroll);
    win.set_content(Some(&content));

    let (tx, rx) = async_channel::bounded::<UiEvent>(32);
    let ui = Rc::new(RefCell::new(Ui {
        win: win.clone(),
        tx,
        list,
        status_label,
        log_buffer,
        log_scroll,
        refresh_btn: refresh_btn.clone(),
        create_btn: create_btn.clone(),
        rollback_btn: rollback_btn.clone(),
        reboot_btn: reboot_btn.clone(),
        snapshots: Vec::new(),
        busy: false,
    }));

    {
        let ui = ui.clone();
        refresh_btn.connect_clicked(move |_| refresh(&ui));
    }
    {
        let ui = ui.clone();
        let win = win.clone();
        create_btn.connect_clicked(move |_| {
            if ui.borrow().busy {
                return;
            }
            let ui = ui.clone();
            prompt_description(&win, move |desc| start_create(&ui, desc));
        });
    }
    {
        let ui = ui.clone();
        let win = win.clone();
        rollback_btn.connect_clicked(move |_| {
            if ui.borrow().busy {
                return;
            }
            let ui = ui.clone();
            confirm(
                &win,
                "Tornare allo snapshot precedente?",
                "Il sistema tornerà allo snapshot più recente al prossimo riavvio.",
                "Torna al precedente",
                true,
                move || start_rollback(&ui),
            );
        });
    }
    {
        let ui = ui.clone();
        let win = win.clone();
        reboot_btn.connect_clicked(move |_| {
            if ui.borrow().busy {
                return;
            }
            let ui = ui.clone();
            confirm(
                &win,
                "Riavviare ora?",
                "Il sistema si riavvia subito con lo snapshot selezionato.",
                "Riavvia ora",
                true,
                move || start_reboot(&ui),
            );
        });
    }

    // Ricevitore eventi (main loop), come in nova-ai-ui.
    {
        let ui = ui.clone();
        glib::MainContext::default().spawn_local(async move {
            while let Ok(event) = rx.recv().await {
                handle_event(&ui, event);
            }
        });
    }

    append_log(&ui, "Pronto. Caricamento degli snapshot in corso…");
    win.present();
    ui
}

fn main() {
    let app = Application::builder()
        .application_id("org.novaworkstation.Snapshots")
        .flags(ApplicationFlags::empty())
        .build();

    // Single-instance: se la finestra esiste già, la ripresenta.
    let ui_holder: Rc<RefCell<Option<Rc<RefCell<Ui>>>>> = Rc::new(RefCell::new(None));
    app.connect_activate(move |app| {
        if let Some(ui) = ui_holder.borrow().as_ref() {
            ui.borrow().win.present();
            return;
        }
        let css = gtk4::CssProvider::new();
        css.load_from_string(
            ".snap-badge { background: alpha(@accent_bg_color, 0.18); \
             border-radius: 999px; padding: 2px 8px; font-size: 0.85em; }",
        );
        if let Some(display) = gtk4::gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &css,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        let ui = build_window(app);
        refresh(&ui);
        *ui_holder.borrow_mut() = Some(ui);
    });

    app.run();
}
