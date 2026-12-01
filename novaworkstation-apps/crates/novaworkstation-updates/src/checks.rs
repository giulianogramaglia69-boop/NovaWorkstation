//! Verdetti dei controlli di aggiornamento: parsing puro, testabile
//! senza UI, senza comandi di sistema e senza rete.
//!
//! Su Nova Workstation classica c'è un'unica sorgente di sistema:
//! `dnf check-update` (exit 100 = aggiornamenti disponibili,
//! 0 = sistema aggiornato, 1 = errore; man dnf). L'output viene
//! parsato per elencare i pacchetti aggiornabili.
//!
//! - `flatpak remote-ls --updates` elenca gli aggiornamenti Flatpak
//!   senza applicarli (man flatpak-remote-ls).
//!
//! TODO(verifica-su-fedora): il formato esatto di
//! `flatpak remote-ls --updates` e l'output di `dnf check-update`
//! con repo di terze parti lenti o falliti vanno confermati sul
//! sistema reale; se il parse non torna, i verdetti diventano
//! "Non determinabile" invece di indovinare.

use novaworkstation_common::system::CmdOutput;

/// Verdetto di una sorgente di aggiornamenti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Aggiornamenti disponibili.
    Available,
    /// Nessun aggiornamento disponibile.
    UpToDate,
    /// Non si è potuto stabilire (con il motivo, mostrato in UI).
    Unknown(String),
}

impl Verdict {
    /// Etichetta breve per la UI.
    pub fn label(&self) -> &'static str {
        match self {
            Verdict::Available => "Aggiornamenti disponibili",
            Verdict::UpToDate => "Sistema aggiornato",
            Verdict::Unknown(_) => "Non determinabile",
        }
    }

    /// Etichetta + dettaglio (il motivo, per `Unknown`).
    pub fn describe(&self) -> String {
        match self {
            Verdict::Available => "Aggiornamenti disponibili".to_string(),
            Verdict::UpToDate => "Sistema aggiornato".to_string(),
            Verdict::Unknown(reason) => format!("Non determinabile: {reason}"),
        }
    }

    pub fn is_available(&self) -> bool {
        matches!(self, Verdict::Available)
    }
}

/// Parsea l'output di `dnf check-update`: nomi dei pacchetti
/// aggiornabili (`Some`), oppure `None` se l'output non assomiglia a
/// quello atteso (errore di rete o dei repo).
/// Le righe sono del tipo `nome-pacchetto.arch  versione  repo`;
/// vengono saltate le righe informative ("Last metadata expiration
/// check…", "Obsoleting Packages", intestazioni) e le righe vuote.
/// `Some(vec![])` = nessun aggiornamento disponibile.
pub fn parse_dnf_check_update(text: &str) -> Option<Vec<String>> {
    let mut packages: Vec<String> = Vec::new();
    let mut saw_table = false;
    for line in text.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            continue;
        }
        if line.starts_with("Last metadata expiration check") {
            continue;
        }
        if line.starts_with("Obsoleting Packages") {
            break;
        }
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 3 {
            // Riga non tabellare (errore dnf, avviso, …): output non
            // interpretabile come lista di aggiornamenti.
            if packages.is_empty() && !saw_table {
                return None;
            }
            continue;
        }
        let (name_arch, version, _repo) = (cols[0], cols[1], cols[2]);
        let Some((name, _arch)) = name_arch.rsplit_once('.') else {
            continue;
        };
        if name.is_empty() || !version.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            continue;
        }
        saw_table = true;
        packages.push(name.to_string());
    }
    if packages.is_empty() {
        let lower = text.to_ascii_lowercase();
        if lower.contains("error")
            || lower.contains("errore")
            || lower.contains("failed to synchronize")
            || lower.contains("could not resolve")
        {
            return None;
        }
    }
    Some(packages)
}

/// Verdetto di `dnf check-update` dall'output catturato.
/// Man dnf: exit 100 = aggiornamenti disponibili, 0 = aggiornato,
/// 1 = errore. L'output viene incrociato con l'exit code: con exit
/// 100 le righe tabellari sono i pacchetti aggiornabili.
pub fn verdict_dnf(out: &CmdOutput) -> Verdict {
    match out.code {
        Some(0) => Verdict::UpToDate,
        Some(100) => Verdict::Available,
        Some(code) => {
            let detail = first_non_empty(&[&out.stderr, &out.stdout]);
            Verdict::Unknown(format!(
                "dnf check-update: codice di uscita {code}{}",
                detail.map_or(String::new(), |d| format!(": {d}"))
            ))
        }
        None => Verdict::Unknown("processo terminato da un segnale".to_string()),
    }
}

/// Parsea `flatpak remote-ls --updates`: una riga per app, ID = primo
/// token in notazione DNS inversa (almeno due punti, es.
/// `org.mozilla.firefox`). La riga di intestazione viene saltata.
/// Se il formato non torna, le righe non riconosciute vengono
/// ignorate invece di inventare ID.
pub fn parse_flatpak_updates(output: &str) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // Riga di intestazione: "Name  Application ID  Version ...".
        if line.starts_with("Name") && line.contains("Application ID") {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let id = tokens
            .iter()
            .copied()
            .find(|t| looks_like_app_id(t))
            .or_else(|| tokens.get(1).copied());
        if let Some(id) = id {
            let id = id.to_string();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

/// `true` se il token assomiglia a un ID Flatpak (DNS inversa con
/// almeno due punti, solo caratteri ammessi negli ID).
fn looks_like_app_id(token: &str) -> bool {
    token.chars().filter(|c| *c == '.').count() >= 2
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// Prima riga non vuota tra le stringhe date (già trimmata).
fn first_non_empty<'a>(texts: &[&'a str]) -> Option<&'a str> {
    texts
        .iter()
        .copied()
        .filter_map(|t| {
            let t = t.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.lines().next().unwrap_or(t))
            }
        })
        .next()
}

/// Esito del controllo Flatpak per un ambito (`--system` / `--user`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatpakCheck {
    /// ID delle app con aggiornamenti disponibili.
    pub apps: Vec<String>,
    /// Errore del comando (`None` se il comando è riuscito).
    pub error: Option<String>,
}

impl FlatpakCheck {
    pub fn verdict(&self) -> Verdict {
        if let Some(error) = &self.error {
            Verdict::Unknown(error.clone())
        } else if self.apps.is_empty() {
            Verdict::UpToDate
        } else {
            Verdict::Available
        }
    }

    /// Dettaglio leggibile: lista app, "nessun aggiornamento", o errore.
    pub fn detail(&self) -> String {
        if let Some(error) = &self.error {
            error.clone()
        } else if self.apps.is_empty() {
            "nessun aggiornamento".to_string()
        } else {
            format!(
                "{} aggiornamento/i: {}",
                self.apps.len(),
                self.apps.join(", ")
            )
        }
    }
}

/// Esito completo del controllo aggiornamenti (una voce per sorgente).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckReport {
    /// Verdetto dnf (`dnf check-update`).
    pub dnf: Verdict,
    /// Pacchetti aggiornabili secondo dnf (vuoto se aggiornato o
    /// se il controllo non è riuscito a parsare l'output).
    pub dnf_packages: Vec<String>,
    pub flatpak_system: FlatpakCheck,
    pub flatpak_user: FlatpakCheck,
}

impl CheckReport {
    /// `true` se c'è un aggiornamento di sistema (dnf).
    pub fn system_available(&self) -> bool {
        self.dnf.is_available()
    }

    /// `true` se c'è almeno un aggiornamento Flatpak.
    pub fn flatpak_available(&self) -> bool {
        self.flatpak_system.verdict().is_available() || self.flatpak_user.verdict().is_available()
    }

    /// Verdetto combinato: disponibili se almeno una sorgente ne ha,
    /// altrimenti non determinabile se almeno una sorgente è ignota,
    /// altrimenti aggiornato.
    pub fn combined(&self) -> Verdict {
        let verdicts = [
            self.dnf.clone(),
            self.flatpak_system.verdict(),
            self.flatpak_user.verdict(),
        ];
        if verdicts.iter().any(Verdict::is_available) {
            return Verdict::Available;
        }
        if let Some(unknown) = verdicts.iter().find(|v| matches!(v, Verdict::Unknown(_))) {
            return unknown.clone();
        }
        Verdict::UpToDate
    }

    /// Dettaglio del verdetto combinato: da dove arrivano gli
    /// aggiornamenti, oppure i motivi di indeterminatezza.
    pub fn combined_detail(&self) -> String {
        let mut sources: Vec<String> = Vec::new();
        if self.dnf.is_available() {
            if self.dnf_packages.is_empty() {
                sources.push("dnf".to_string());
            } else {
                let shown: Vec<&str> = self
                    .dnf_packages
                    .iter()
                    .take(5)
                    .map(String::as_str)
                    .collect();
                let extra = if self.dnf_packages.len() > 5 {
                    format!(" (e altri {})", self.dnf_packages.len() - 5)
                } else {
                    String::new()
                };
                sources.push(format!(
                    "dnf ({} pacchetti: {}{})",
                    self.dnf_packages.len(),
                    shown.join(", "),
                    extra
                ));
            }
        }
        if self.flatpak_system.verdict().is_available() {
            sources.push("Flatpak (sistema)".to_string());
        }
        if self.flatpak_user.verdict().is_available() {
            sources.push("Flatpak (utente)".to_string());
        }
        if !sources.is_empty() {
            return format!("Aggiornamenti da: {}", sources.join(", "));
        }
        let mut reasons: Vec<String> = Vec::new();
        for verdict in [
            &self.dnf,
            &self.flatpak_system.verdict(),
            &self.flatpak_user.verdict(),
        ] {
            if let Verdict::Unknown(reason) = verdict {
                reasons.push(reason.clone());
            }
        }
        if !reasons.is_empty() {
            return format!("Non determinabile: {}", reasons.join("; "));
        }
        "Tutto aggiornato.".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd_output(code: Option<i32>, stdout: &str, stderr: &str) -> CmdOutput {
        CmdOutput {
            code,
            stdout: stdout.to_string(),
            stderr: stderr.to_string(),
        }
    }

    #[test]
    fn dnf_0_is_up_to_date() {
        assert_eq!(verdict_dnf(&cmd_output(Some(0), "", "")), Verdict::UpToDate);
    }

    #[test]
    fn dnf_100_is_available() {
        assert_eq!(
            verdict_dnf(&cmd_output(
                Some(100),
                "firefox.x86_64 146.0-1.fc45 updates\n",
                ""
            )),
            Verdict::Available
        );
    }

    #[test]
    fn dnf_1_is_unknown() {
        let verdict = verdict_dnf(&cmd_output(Some(1), "", "errore repo"));
        assert!(matches!(verdict, Verdict::Unknown(_)));
        assert!(verdict.describe().contains("codice di uscita 1"));
        assert!(verdict.describe().contains("errore repo"));
    }

    #[test]
    fn dnf_signal_is_unknown() {
        assert!(matches!(
            verdict_dnf(&cmd_output(None, "", "")),
            Verdict::Unknown(_)
        ));
    }

    #[test]
    fn dnf_check_update_parses_packages() {
        let out = "Last metadata expiration check: 0:01:23 ago on Mon 01 Dec 2026 10:00:00 CET.\n\
                   firefox.x86_64  146.0-1.fc45  updates\n\
                   kernel-core.x86_64  6.17.5-200.fc45  updates\n";
        assert_eq!(
            parse_dnf_check_update(out),
            Some(vec!["firefox".to_string(), "kernel-core".to_string()])
        );
        assert_eq!(
            parse_dnf_check_update(
                "Last metadata expiration check: 0:00:10 ago on Mon 01 Dec 2026 10:00:00 CET.\n"
            ),
            Some(vec![])
        );
        assert_eq!(parse_dnf_check_update(""), Some(vec![]));
        assert_eq!(
            parse_dnf_check_update("Error: Failed to synchronize cache for repo 'updates'\n"),
            None
        );
        // La sezione "Obsoleting Packages" non conta.
        let out = "firefox.x86_64  146.0-1.fc45  updates\nObsoleting Packages\nold-pkg.x86_64  1.0-1.fc45  @System\n";
        assert_eq!(
            parse_dnf_check_update(out),
            Some(vec!["firefox".to_string()])
        );
    }

    #[test]
    fn flatpak_parses_remote_ls() {
        let output = "Name                   Application ID                  Version Branch Remote\n\
                      Firefox                org.mozilla.firefox             146.0   stable flathub\n\
                      GNOME Calculator       org.gnome.Calculator            48.0    stable flathub\n";
        assert_eq!(
            parse_flatpak_updates(output),
            vec![
                "org.mozilla.firefox".to_string(),
                "org.gnome.Calculator".to_string()
            ]
        );
    }

    #[test]
    fn flatpak_header_only_is_empty() {
        let output =
            "Name                   Application ID                  Version Branch Remote\n";
        assert!(parse_flatpak_updates(output).is_empty());
    }

    #[test]
    fn flatpak_empty_output_is_empty() {
        assert!(parse_flatpak_updates("").is_empty());
        assert!(parse_flatpak_updates("\n\n").is_empty());
    }

    #[test]
    fn flatpak_dedupes_ids() {
        let output = "Firefox org.mozilla.firefox 146.0 stable flathub\n\
                      Firefox org.mozilla.firefox 146.0 stable flathub\n";
        assert_eq!(
            parse_flatpak_updates(output),
            vec!["org.mozilla.firefox".to_string()]
        );
    }

    #[test]
    fn flatpak_check_verdicts() {
        let empty = FlatpakCheck {
            apps: vec![],
            error: None,
        };
        assert_eq!(empty.verdict(), Verdict::UpToDate);
        assert_eq!(empty.detail(), "nessun aggiornamento");

        let some = FlatpakCheck {
            apps: vec!["org.mozilla.firefox".to_string()],
            error: None,
        };
        assert_eq!(some.verdict(), Verdict::Available);
        assert!(some.detail().contains("org.mozilla.firefox"));

        let failed = FlatpakCheck {
            apps: vec![],
            error: Some("flatpak non installato".to_string()),
        };
        assert_eq!(
            failed.verdict(),
            Verdict::Unknown("flatpak non installato".to_string())
        );
    }

    fn report_all_up_to_date() -> CheckReport {
        CheckReport {
            dnf: Verdict::UpToDate,
            dnf_packages: vec![],
            flatpak_system: FlatpakCheck {
                apps: vec![],
                error: None,
            },
            flatpak_user: FlatpakCheck {
                apps: vec![],
                error: None,
            },
        }
    }

    #[test]
    fn combined_all_up_to_date() {
        let report = report_all_up_to_date();
        assert_eq!(report.combined(), Verdict::UpToDate);
        assert!(!report.system_available());
        assert!(!report.flatpak_available());
        assert_eq!(report.combined_detail(), "Tutto aggiornato.");
    }

    #[test]
    fn combined_available_wins() {
        let mut report = report_all_up_to_date();
        report.flatpak_user.apps = vec!["org.mozilla.firefox".to_string()];
        assert_eq!(report.combined(), Verdict::Available);
        assert!(report.flatpak_available());
        assert!(!report.system_available());
        assert!(report.combined_detail().contains("Flatpak (utente)"));
    }

    #[test]
    fn combined_dnf_lists_packages() {
        let mut report = report_all_up_to_date();
        report.dnf = Verdict::Available;
        report.dnf_packages = vec!["firefox".to_string(), "kernel-core".to_string()];
        assert!(report.system_available());
        assert_eq!(report.combined(), Verdict::Available);
        let detail = report.combined_detail();
        assert!(
            detail.contains("dnf (2 pacchetti: firefox, kernel-core)"),
            "{detail}"
        );
    }

    #[test]
    fn combined_unknown_when_nothing_available() {
        let mut report = report_all_up_to_date();
        report.dnf = Verdict::Unknown("dnf check-update: codice di uscita 1".to_string());
        assert_eq!(
            report.combined(),
            Verdict::Unknown("dnf check-update: codice di uscita 1".to_string())
        );
        assert!(report.combined_detail().contains("codice di uscita 1"));
    }

    #[test]
    fn verdict_labels() {
        assert_eq!(Verdict::Available.label(), "Aggiornamenti disponibili");
        assert_eq!(Verdict::UpToDate.label(), "Sistema aggiornato");
        assert_eq!(Verdict::Unknown("x".into()).label(), "Non determinabile");
        assert!(
            Verdict::Unknown("motivo".into())
                .describe()
                .contains("motivo")
        );
    }
}
