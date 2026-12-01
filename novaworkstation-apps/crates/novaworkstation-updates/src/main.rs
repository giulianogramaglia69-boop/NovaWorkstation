//! novaworkstation-updates — aggiornamenti di sistema e cambio desktop.
//!
//! Finestra libadwaita con quattro sezioni: sistema corrente, controllo
//! e applicazione degli aggiornamenti (dnf / Flatpak),
//! cambio desktop (`dnf group install` / `dnf install`, il desktop
//! attuale resta installato e i due coesistono; la sessione si sceglie
//! da GDM al login) e log.
//!
//! Tutte le operazioni lunghe girano in worker thread; i risultati
//! tornano in UI su un canale async-channel, come in nova-ai-ui
//! (adw::Application single-instance, worker + async_channel).
//!
//! Nota ambiente: su questa VM l'UI si può solo type-checkare
//! (niente GTK reale): `cargo check` con i .pc stub in
//! `$HOME/tmp/fake-pkgconfig`. Niente di tutto questo è mai stato
//! eseguito su un sistema Nova Workstation reale: i flussi pkexec,
//! il check dnf e il parsing di `flatpak remote-ls --updates` vanno
//! confermati su Fedora reale (vedi README.md).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use gio::ApplicationFlags;
use novaworkstation_common::notify::notify;
use novaworkstation_common::{de, osrelease, system};
use novaworkstation_updates::checks::{
    CheckReport, FlatpakCheck, Verdict, parse_dnf_check_update, verdict_dnf,
};

/// Eventi dai worker thread verso il main loop GTK.
enum UiEvent {
    /// Una riga da aggiungere al log.
    Log(String),
    /// Esito del controllo aggiornamenti.
    CheckDone(CheckReport),
    /// Esito dell'aggiornamento di sistema.
    ApplyDone { success: bool, message: String },
    /// Esito dell'aggiornamento Flatpak, per ambito.
    FlatpakDone {
        system: ScopeOutcome,
        user: ScopeOutcome,
    },
    /// Esito dell'installazione di un desktop.
    SwitchDone {
        de_label: String,
        success: bool,
        message: String,
    },
    /// Esito del riavvio (arriva solo se il riavvio NON è partito).
    RebootDone { success: bool, message: String },
}

/// Esito di un singolo comando in streaming.
struct ScopeOutcome {
    code: Option<i32>,
    error: Option<String>,
}

impl ScopeOutcome {
    fn succeeded(&self) -> bool {
        self.code == Some(0) && self.error.is_none()
    }

    fn describe(&self, what: &str) -> String {
        match (&self.code, &self.error) {
            (_, Some(error)) => format!("{what}: errore di avvio: {error}"),
            (Some(0), None) => format!("{what}: completato"),
            (Some(code), None) => format!("{what}: fallito (codice di uscita {code})"),
            (None, None) => format!("{what}: terminato da un segnale"),
        }
    }
}

/// Widget + stato condiviso della finestra (Rc, main thread only).
struct AppUi {
    win: adw::ApplicationWindow,
    log_buffer: gtk4::TextBuffer,
    log_scroll: gtk4::ScrolledWindow,
    check_btn: gtk4::Button,
    apply_btn: gtk4::Button,
    flatpak_btn: gtk4::Button,
    dnf_row: adw::ActionRow,
    flatpak_row: adw::ActionRow,
    combined_label: gtk4::Label,
    switch_btns: HashMap<String, gtk4::Button>,
    current_de: Option<String>,
    last_check: RefCell<Option<CheckReport>>,
    busy: RefCell<bool>,
}

fn main() {
    let app = adw::Application::builder()
        .application_id("org.novaworkstation.Updates")
        .flags(ApplicationFlags::empty())
        .build();
    app.connect_activate(build_ui);
    app.run();
}

// ---------------------------------------------------------------------------
// Costruzione UI
// ---------------------------------------------------------------------------

fn build_ui(app: &adw::Application) {
    // --- Dati di sistema (letture sincrone, comandi locali veloci) ---
    let os_info = osrelease::read().unwrap_or_default();
    let pretty = os_info
        .get("PRETTY_NAME")
        .cloned()
        .unwrap_or_else(|| "Nova Workstation".to_string());
    let variant = os_info.get("VARIANT_ID").cloned().unwrap_or_default();
    let current_de = osrelease::current_de(&os_info);

    // --- Finestra ---
    let win = adw::ApplicationWindow::builder()
        .application(app)
        .title("Aggiornamenti Nova Workstation")
        .default_width(640)
        .default_height(720)
        .build();
    let header = adw::HeaderBar::new();
    let title = gtk4::Label::new(Some("Aggiornamenti Nova Workstation"));
    title.add_css_class("title");
    header.set_title_widget(Some(&title));
    win.set_titlebar(Some(&header));

    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);

    // --- 1. Sistema corrente ---
    let system_group = adw::PreferencesGroup::builder()
        .title("Sistema corrente")
        .build();
    let system_subtitle = if variant.is_empty() {
        pretty.clone()
    } else {
        format!("{pretty} ({variant})")
    };
    let system_row = adw::ActionRow::builder()
        .title("Sistema")
        .subtitle(&system_subtitle)
        .build();
    system_group.add(&system_row);
    content.append(&system_group);

    // --- 2. Controllo aggiornamenti ---
    let check_group = adw::PreferencesGroup::builder()
        .title("Aggiornamenti")
        .build();
    let dnf_row = adw::ActionRow::builder()
        .title("dnf (sistema)")
        .subtitle("Non ancora controllato.")
        .build();
    let flatpak_row = adw::ActionRow::builder()
        .title("Flatpak")
        .subtitle("Non ancora controllato.")
        .build();
    check_group.add(&dnf_row);
    check_group.add(&flatpak_row);
    content.append(&check_group);

    let combined_label = gtk4::Label::new(Some("Premi «Controlla aggiornamenti» per verificare."));
    combined_label.set_wrap(true);
    combined_label.set_xalign(0.0);
    content.append(&combined_label);

    let check_btn = gtk4::Button::with_label("Controlla aggiornamenti");
    check_btn.add_css_class("suggested-action");
    let apply_btn = gtk4::Button::with_label("Applica aggiornamento di sistema");
    apply_btn.set_sensitive(false);
    apply_btn.set_tooltip_text(Some(
        "Controlla prima gli aggiornamenti: si attiva solo se ce ne sono.",
    ));
    let flatpak_btn = gtk4::Button::with_label("Aggiorna Flatpak");
    let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    actions.append(&check_btn);
    actions.append(&apply_btn);
    actions.append(&flatpak_btn);
    content.append(&actions);

    // --- 3. Cambio desktop ---
    let de_group = adw::PreferencesGroup::builder()
        .title("Cambio desktop")
        .description(
            "Il cambio installa il nuovo desktop con dnf: il desktop attuale resta \
             installato e i due coesistono. La sessione si sceglie da GDM al login.",
        )
        .build();
    let mut switch_btns: HashMap<String, gtk4::Button> = HashMap::new();
    let mut de_buttons: Vec<(String, String, de::DeInstall, gtk4::Button)> = Vec::new();
    for id in de::DES {
        let label = de::label(id);
        let target = de::install_target(id).expect("DE noto senza target dnf");
        let subtitle = de::install_summary(id).unwrap_or_default();
        let row = adw::ActionRow::builder()
            .title(label)
            .subtitle(&subtitle)
            .build();
        if current_de.as_deref() == Some(id) {
            let badge = gtk4::Label::new(Some("In uso"));
            badge.add_css_class("success");
            row.add_suffix(&badge);
        } else {
            let btn = gtk4::Button::with_label(&format!("Installa {label}"));
            row.add_suffix(&btn);
            de_buttons.push((id.to_string(), label.to_string(), target, btn.clone()));
            switch_btns.insert(id.to_string(), btn);
        }
        de_group.add(&row);
    }
    content.append(&de_group);

    // --- 4. Log ---
    let log_heading = gtk4::Label::new(Some("Log"));
    log_heading.add_css_class("title-4");
    log_heading.set_xalign(0.0);
    content.append(&log_heading);
    let log_view = gtk4::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .build();
    let log_buffer = log_view.buffer();
    let log_scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .child(&log_view)
        .build();
    log_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    log_scroll.set_min_content_height(180);
    content.append(&log_scroll);

    // Il riavvio resta sempre disponibile: dopo un `dnf upgrade` che
    // ha aggiornato il kernel serve riavviare per usarlo.
    let reboot_btn = gtk4::Button::with_label("Riavvia ora");
    reboot_btn.add_css_class("suggested-action");
    let log_actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    log_actions.append(&reboot_btn);
    content.append(&log_actions);

    let scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .child(&content)
        .build();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    win.set_content(Some(&scroll));

    let ui = Rc::new(AppUi {
        win: win.clone(),
        log_buffer,
        log_scroll,
        check_btn: check_btn.clone(),
        apply_btn: apply_btn.clone(),
        flatpak_btn: flatpak_btn.clone(),
        dnf_row: dnf_row.clone(),
        flatpak_row: flatpak_row.clone(),
        combined_label: combined_label.clone(),
        switch_btns,
        current_de,
        last_check: RefCell::new(None),
        busy: RefCell::new(false),
    });

    // Canale worker -> UI.
    let (tx, rx) = async_channel::bounded::<UiEvent>(64);

    // --- Cablaggio pulsanti ---
    {
        let ui = ui.clone();
        let tx = tx.clone();
        check_btn.connect_clicked(move |_| {
            set_busy(&ui, true);
            spawn_check(tx.clone());
        });
    }
    {
        let ui = ui.clone();
        let tx = tx.clone();
        apply_btn.connect_clicked(move |_| {
            let ui = ui.clone();
            let tx = tx.clone();
            let win = ui.win.clone();
            confirm_dialog(
                &win,
                "Applicare l'aggiornamento di sistema?",
                "Esegue `pkexec dnf upgrade -y`: gli aggiornamenti si installano subito, \
                 senza riavvio obbligatorio (serve solo se è stato aggiornato il kernel).",
                "Applica",
                move || {
                    set_busy(&ui, true);
                    spawn_apply(tx.clone());
                },
            );
        });
    }
    {
        let ui = ui.clone();
        let tx = tx.clone();
        flatpak_btn.connect_clicked(move |_| {
            set_busy(&ui, true);
            spawn_flatpak_update(tx.clone());
        });
    }
    {
        let ui = ui.clone();
        let tx = tx.clone();
        reboot_btn.connect_clicked(move |_| {
            let ui = ui.clone();
            let tx = tx.clone();
            let win = ui.win.clone();
            confirm_dialog(
                &win,
                "Riavviare ora?",
                "Il sistema si riavvia subito. Salva il lavoro aperto prima di continuare.",
                "Riavvia",
                move || {
                    set_busy(&ui, true);
                    spawn_reboot(tx.clone());
                },
            );
        });
    }
    for (_id, label, target, btn) in de_buttons {
        let ui = ui.clone();
        let tx = tx.clone();
        btn.connect_clicked(move |_| {
            let ui = ui.clone();
            let tx = tx.clone();
            let win = ui.win.clone();
            let mut body = format!(
                "Esegue:\n$ {}\n\nIl desktop attuale resta installato: i due desktop \
                 coesistono e la sessione si sceglie da GDM al login.",
                target.argv.join(" ")
            );
            if let Some(note) = target.note {
                body.push_str(&format!("\n\n{note}"));
            }
            let heading = format!("Installare {label}?");
            let confirm_label = format!("Installa {label}");
            let label2 = label.clone();
            let target2 = target.clone();
            confirm_dialog(&win, &heading, &body, &confirm_label, move || {
                set_busy(&ui, true);
                spawn_switch(tx.clone(), label2, target2);
            });
        });
    }

    // --- Ricevitore eventi (main loop) ---
    {
        let ui = ui.clone();
        glib::MainContext::default().spawn_local(async move {
            while let Ok(event) = rx.recv().await {
                handle_event(&ui, event);
            }
        });
    }

    append_log(
        &ui,
        "Nova Workstation Aggiornamenti — pronto. Premi «Controlla aggiornamenti» per iniziare.",
    );
    win.present();
}

// ---------------------------------------------------------------------------
// Gestione eventi in arrivo dai worker
// ---------------------------------------------------------------------------

fn handle_event(ui: &Rc<AppUi>, event: UiEvent) {
    match event {
        UiEvent::Log(line) => append_log(ui, &line),
        UiEvent::CheckDone(report) => {
            ui.dnf_row.set_subtitle(&format!(
                "dnf — {}{}",
                report.dnf.describe(),
                if report.dnf_packages.is_empty() {
                    String::new()
                } else {
                    format!(" ({} pacchetti)", report.dnf_packages.len())
                }
            ));
            ui.flatpak_row.set_subtitle(&format!(
                "Sistema: {}; utente: {}",
                report.flatpak_system.detail(),
                report.flatpak_user.detail()
            ));
            ui.combined_label.set_text(&format!(
                "{} — {}",
                report.combined().label(),
                report.combined_detail()
            ));
            append_log(
                ui,
                &format!(
                    "Controllo completato: {} — {}",
                    report.combined().label(),
                    report.combined_detail()
                ),
            );
            if report.flatpak_available() {
                append_log(
                    ui,
                    "Aggiornamenti Flatpak disponibili: usa «Aggiorna Flatpak».",
                );
            }
            *ui.last_check.borrow_mut() = Some(report);
            set_busy(ui, false);
        }
        UiEvent::ApplyDone { success, message } => {
            if success {
                notify(
                    "Nova Workstation Aggiornamenti",
                    "Aggiornamento di sistema applicato. Se è stato aggiornato il kernel, riavvia per usarlo.",
                );
            }
            append_log(ui, &message);
            set_busy(ui, false);
        }
        UiEvent::FlatpakDone { system, user } => {
            append_log(ui, &system.describe("Flatpak (sistema)"));
            append_log(ui, &user.describe("Flatpak (utente)"));
            set_busy(ui, false);
        }
        UiEvent::SwitchDone {
            de_label,
            success,
            message,
        } => {
            if success {
                notify(
                    "Nova Workstation Aggiornamenti",
                    &format!(
                        "{de_label} installato. Esci dalla sessione e scegli {de_label} da GDM al login."
                    ),
                );
            }
            append_log(ui, &message);
            set_busy(ui, false);
        }
        UiEvent::RebootDone { success, message } => {
            if !success {
                append_log(ui, &message);
            }
            set_busy(ui, false);
        }
    }
}

// ---------------------------------------------------------------------------
// Helper UI
// ---------------------------------------------------------------------------

/// Aggiunge una riga al log e scorre in fondo.
fn append_log(ui: &AppUi, text: &str) {
    let buffer = &ui.log_buffer;
    let mut end = buffer.end_iter();
    buffer.insert(&mut end, &format!("{text}\n"));
    let adj = ui.log_scroll.vadjustment();
    adj.set_value(adj.upper() - adj.page_size());
}

/// Abilita/disabilita i pulsanti di azione mentre un lavoro è in corso.
/// "Applica" resta abilitato solo se l'ultimo controllo ha trovato
/// aggiornamenti di sistema.
fn set_busy(ui: &AppUi, busy: bool) {
    *ui.busy.borrow_mut() = busy;
    let system_available = ui
        .last_check
        .borrow()
        .as_ref()
        .map(CheckReport::system_available)
        .unwrap_or(false);
    ui.check_btn.set_sensitive(!busy);
    ui.apply_btn.set_sensitive(!busy && system_available);
    ui.flatpak_btn.set_sensitive(!busy);
    for (id, btn) in &ui.switch_btns {
        let is_current = ui.current_de.as_deref() == Some(id.as_str());
        btn.set_sensitive(!busy && !is_current);
    }
}

/// Azione di conferma in attesa (presa una sola volta dal dialogo).
type ConfirmAction = Rc<RefCell<Option<Box<dyn FnOnce()>>>>;

/// Dialogo di conferma libadwaita (AdwMessageDialog, libadwaita 1.5+).
/// `on_confirm` gira solo se l'utente preme il pulsante di conferma.
fn confirm_dialog(
    win: &adw::ApplicationWindow,
    heading: &str,
    body: &str,
    confirm_label: &str,
    on_confirm: impl FnOnce() + 'static,
) {
    let dialog = adw::MessageDialog::builder()
        .heading(heading)
        .body(body)
        .build();
    dialog.add_response("cancel", "Annulla");
    dialog.add_response("confirm", confirm_label);
    dialog.set_response_appearance("confirm", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let action: ConfirmAction = Rc::new(RefCell::new(Some(Box::new(on_confirm))));
    dialog.connect_response(None, move |dialog: &adw::MessageDialog, response: &str| {
        if response == "confirm"
            && let Some(run) = action.borrow_mut().take()
        {
            run();
        }
        dialog.close();
    });
    dialog.set_transient_for(Some(win));
    dialog.present();
}

// ---------------------------------------------------------------------------
// Worker thread: controllo, upgrade, switch, reboot
// ---------------------------------------------------------------------------

fn log_line(tx: &async_channel::Sender<UiEvent>, text: &str) {
    let _ = tx.send_blocking(UiEvent::Log(text.to_string()));
}

/// Esegue un comando in streaming, inoltrando ogni riga al log.
fn run_streamed(
    tx: &async_channel::Sender<UiEvent>,
    argv: &[&str],
    privileged: bool,
) -> ScopeOutcome {
    let on_line = |line: &str| {
        let _ = tx.send_blocking(UiEvent::Log(line.to_string()));
    };
    match system::run_streaming(argv, privileged, &on_line) {
        Ok(code) => ScopeOutcome { code, error: None },
        Err(error) => ScopeOutcome {
            code: None,
            error: Some(error),
        },
    }
}

fn spawn_check(tx: async_channel::Sender<UiEvent>) {
    std::thread::spawn(move || {
        log_line(&tx, "Controllo aggiornamenti in corso…");
        let report = run_checks(&tx);
        let _ = tx.send_blocking(UiEvent::CheckDone(report));
    });
}

/// Controllo delle tre sorgenti (nessuna rete diretta: solo i
/// comandi di sistema; gli errori diventano "Non determinabile").
fn run_checks(tx: &async_channel::Sender<UiEvent>) -> CheckReport {
    let (dnf, dnf_packages) = if !system::command_exists("dnf") {
        (
            Verdict::Unknown("dnf non installato".to_string()),
            Vec::new(),
        )
    } else {
        match system::run(&["dnf", "check-update"]) {
            Ok(out) => {
                let verdict = verdict_dnf(&out);
                let packages = parse_dnf_check_update(&out.combined()).unwrap_or_default();
                (verdict, packages)
            }
            Err(error) => (Verdict::Unknown(error), Vec::new()),
        }
    };
    log_line(tx, &format!("dnf: {}", dnf.describe()));

    let flatpak_system = flatpak_check("system");
    let flatpak_user = flatpak_check("user");
    log_line(
        tx,
        &format!("Flatpak (sistema): {}", flatpak_system.detail()),
    );
    log_line(tx, &format!("Flatpak (utente): {}", flatpak_user.detail()));

    CheckReport {
        dnf,
        dnf_packages,
        flatpak_system,
        flatpak_user,
    }
}

/// Un ambito Flatpak: `flatpak remote-ls --<scope> --updates`.
/// Se il comando fallisce, l'esito è "non determinabile" (TODO:
/// confermare l'output sul sistema reale) ma il pulsante
/// "Aggiorna Flatpak" resta comunque disponibile.
fn flatpak_check(scope: &str) -> FlatpakCheck {
    if !system::command_exists("flatpak") {
        return FlatpakCheck {
            apps: vec![],
            error: Some("flatpak non installato".to_string()),
        };
    }
    let flag = format!("--{scope}");
    match system::run(&["flatpak", "remote-ls", &flag, "--updates"]) {
        Ok(out) => {
            if out.success() {
                FlatpakCheck {
                    apps: novaworkstation_updates::checks::parse_flatpak_updates(&out.stdout),
                    error: None,
                }
            } else {
                FlatpakCheck {
                    apps: vec![],
                    error: Some(format!(
                        "flatpak remote-ls fallito (codice {:?}): {}",
                        out.code,
                        out.stderr.trim()
                    )),
                }
            }
        }
        Err(error) => FlatpakCheck {
            apps: vec![],
            error: Some(error),
        },
    }
}

fn spawn_apply(tx: async_channel::Sender<UiEvent>) {
    std::thread::spawn(move || {
        log_line(&tx, "$ pkexec dnf upgrade -y");
        let outcome = run_streamed(&tx, &["dnf", "upgrade", "-y"], true);
        let success = outcome.succeeded();
        let message = if success {
            "Aggiornamento di sistema applicato (dnf upgrade). Se è stato aggiornato il kernel, riavvia per usarlo.".to_string()
        } else {
            format!(
                "Aggiornamento fallito: {}.",
                outcome.describe("dnf upgrade")
            )
        };
        log_line(&tx, &message);
        let _ = tx.send_blocking(UiEvent::ApplyDone { success, message });
    });
}

fn spawn_flatpak_update(tx: async_channel::Sender<UiEvent>) {
    std::thread::spawn(move || {
        log_line(&tx, "$ pkexec flatpak update --system -y");
        let system = run_streamed(&tx, &["flatpak", "update", "--system", "-y"], true);
        log_line(&tx, &system.describe("Flatpak (sistema)"));
        log_line(&tx, "$ flatpak update --user -y");
        let user = run_streamed(&tx, &["flatpak", "update", "--user", "-y"], false);
        log_line(&tx, &user.describe("Flatpak (utente)"));
        let _ = tx.send_blocking(UiEvent::FlatpakDone { system, user });
    });
}

/// Installa un desktop con dnf: prima abilita i repo COPR richiesti
/// (restano abilitati, così i pacchetti continuano ad aggiornarsi),
/// poi esegue l'installazione. Il desktop attuale NON viene rimosso.
fn spawn_switch(tx: async_channel::Sender<UiEvent>, de_label: String, target: de::DeInstall) {
    std::thread::spawn(move || {
        for repo in target.copr_repos {
            log_line(&tx, &format!("$ pkexec dnf copr enable -y {repo}"));
            let outcome = run_streamed(&tx, &["dnf", "copr", "enable", "-y", repo], true);
            if !outcome.succeeded() {
                let message = format!(
                    "Abilitazione del COPR {repo} fallita: {}.",
                    outcome.describe("dnf copr enable")
                );
                log_line(&tx, &message);
                let _ = tx.send_blocking(UiEvent::SwitchDone {
                    de_label,
                    success: false,
                    message,
                });
                return;
            }
        }
        let argv: Vec<&str> = target.argv.iter().map(String::as_str).collect();
        log_line(&tx, &format!("$ pkexec {}", target.argv.join(" ")));
        let outcome = run_streamed(&tx, &argv, true);
        let success = outcome.succeeded();
        let message = if success {
            format!(
                "{de_label} installato. Il desktop attuale resta installato: esci dalla sessione e scegli {de_label} da GDM al login."
            )
        } else {
            format!(
                "Installazione di {de_label} fallita: {}.",
                outcome.describe("dnf install")
            )
        };
        log_line(&tx, &message);
        let _ = tx.send_blocking(UiEvent::SwitchDone {
            de_label,
            success,
            message,
        });
    });
}

fn spawn_reboot(tx: async_channel::Sender<UiEvent>) {
    std::thread::spawn(move || {
        log_line(&tx, "$ pkexec systemctl reboot");
        let outcome = run_streamed(&tx, &["systemctl", "reboot"], true);
        // Se il riavvio parte, il processo muore col sistema: questo
        // evento arriva solo se il comando fallisce.
        let success = outcome.succeeded();
        let message = if success {
            "Riavvio in corso…".to_string()
        } else {
            format!("Riavvio fallito: {}.", outcome.describe("systemctl reboot"))
        };
        let _ = tx.send_blocking(UiEvent::RebootDone { success, message });
    });
}
