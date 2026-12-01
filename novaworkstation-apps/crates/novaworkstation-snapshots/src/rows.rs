//! Logica di presentazione delle righe snapshot: etichette, badge e
//! disponibilità delle azioni.
//!
//! Niente codice UI qui: tutto è unit-testabile con `cargo test`
//! senza GTK. La UI in `main.rs` si limita a tradurre queste strutture
//! in widget.

use novaworkstation_common::snapper::Snapshot;

/// Badge mostrato su una riga snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Badge {
    /// Lo snapshot live (numero 0, "current").
    Current,
    /// Protetto dalla pulizia automatica (`cleanup-algorithm=number`).
    Kept,
    /// Snapshot "pre" di una coppia pre/post (es. prima di un `dnf`).
    Pre,
    /// Snapshot "post" di una coppia pre/post.
    Post,
}

impl Badge {
    /// Etichetta italiana del badge.
    pub fn label(self) -> &'static str {
        match self {
            Badge::Current => "Attuale",
            Badge::Kept => "Protetto",
            Badge::Pre => "Pre",
            Badge::Post => "Post",
        }
    }
}

/// Vista pronta per la UI di un singolo snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowView {
    /// Etichetta principale: descrizione se presente, altrimenti numero.
    pub title: String,
    /// Riga secondaria: data, numero, tipo e cleanup (se presenti).
    pub subtitle: String,
    /// Badge da mostrare, in ordine di importanza.
    pub badges: Vec<Badge>,
    /// `true` se ha senso il pulsante "Ripristina" (mai per lo
    /// snapshot attuale).
    pub can_rollback: bool,
    /// `true` se ha senso il pulsante "Elimina" (mai per lo snapshot attuale).
    pub can_delete: bool,
    /// Etichetta del pulsante di protezione: "Mantieni" oppure
    /// "Rimuovi protezione".
    pub keep_label: &'static str,
}

/// Calcola la vista di uno snapshot.
pub fn row_view(snapshot: &Snapshot) -> RowView {
    let mut badges = Vec::new();
    if snapshot.is_current() {
        badges.push(Badge::Current);
    }
    if snapshot.is_kept() {
        badges.push(Badge::Kept);
    }
    match snapshot.snapshot_type.as_str() {
        "pre" => badges.push(Badge::Pre),
        "post" => badges.push(Badge::Post),
        _ => {}
    }
    let mut subtitle = format!("{} · #{}", snapshot.date_string(), snapshot.number);
    if !snapshot.snapshot_type.is_empty() {
        subtitle.push_str(&format!(" · {}", snapshot.snapshot_type));
    }
    if !snapshot.cleanup.is_empty() {
        subtitle.push_str(&format!(" · pulizia: {}", snapshot.cleanup));
    }
    RowView {
        title: snapshot.label(),
        subtitle,
        badges,
        can_rollback: !snapshot.is_current(),
        can_delete: !snapshot.is_current(),
        keep_label: if snapshot.is_kept() {
            "Rimuovi protezione"
        } else {
            "Mantieni"
        },
    }
}

/// `true` se il rollback ha uno snapshot a cui tornare
/// (serve almeno uno snapshot oltre allo pseudo-snapshot 0).
pub fn can_rollback(snapshots: &[Snapshot]) -> bool {
    snapshots.iter().any(|s| !s.is_current())
}

/// Messaggio mostrato quando snapper non è utilizzabile: spiega che
/// lo strumento richiede snapper + btrfs con la config `root` e
/// riporta il dettaglio tecnico e il comando per configurarlo.
pub fn snapper_unavailable_message(
    status: &novaworkstation_common::snapper::SnapperStatus,
) -> String {
    use novaworkstation_common::snapper::SnapperStatus::*;
    match status {
        NotInstalled => "snapper non è installato su questo sistema.\n\
            Installalo con `dnf install -y snapper` e crea la configurazione \
            per il volume root con `snapper -c root create-config /`."
            .to_string(),
        NotConfigured(detail) => format!(
            "snapper è installato ma non è configurato per il volume root.\n\
             Dettaglio: {detail}\n\
             Configuralo con `snapper -c root create-config /` (serve btrfs \
             con il sottovolume root)."
        ),
        Ready => "snapper è pronto.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(number: u32, description: &str, snapshot_type: &str, cleanup: &str) -> Snapshot {
        Snapshot {
            number,
            description: description.to_string(),
            timestamp: 1_764_499_200,
            snapshot_type: snapshot_type.to_string(),
            cleanup: cleanup.to_string(),
            pre_number: None,
        }
    }

    #[test]
    fn current_row_has_badge_and_no_actions() {
        let view = row_view(&snapshot(0, "current", "single", ""));
        assert_eq!(view.title, "current");
        assert_eq!(view.badges, vec![Badge::Current]);
        assert!(!view.can_rollback);
        assert!(!view.can_delete);
        assert_eq!(view.keep_label, "Mantieni");
        assert!(view.subtitle.contains("#0"));
    }

    #[test]
    fn kept_and_pre_badges() {
        let view = row_view(&snapshot(11, "aggiornamento dnf", "pre", "number"));
        assert_eq!(view.badges, vec![Badge::Kept, Badge::Pre]);
        assert!(view.can_rollback);
        assert!(view.can_delete);
        assert_eq!(view.keep_label, "Rimuovi protezione");
        assert!(view.subtitle.contains("pulizia: number"));
    }

    #[test]
    fn description_missing_falls_back_to_number() {
        let view = row_view(&snapshot(12, "", "single", "timeline"));
        assert_eq!(view.title, "#12");
    }

    #[test]
    fn rollback_needs_a_real_snapshot() {
        assert!(!can_rollback(&[]));
        assert!(!can_rollback(&[snapshot(0, "current", "single", "")]));
        assert!(can_rollback(&[
            snapshot(0, "current", "single", ""),
            snapshot(12, "prima degli aggiornamenti", "single", "timeline"),
        ]));
    }

    #[test]
    fn unavailable_message_is_honest() {
        use novaworkstation_common::snapper::SnapperStatus;
        let msg = snapper_unavailable_message(&SnapperStatus::NotInstalled);
        assert!(msg.contains("snapper non è installato"), "{msg}");
        assert!(msg.contains("dnf install -y snapper"), "{msg}");
        let msg = snapper_unavailable_message(&SnapperStatus::NotConfigured(
            "Config 'root' not found".to_string(),
        ));
        assert!(msg.contains("non è configurato"), "{msg}");
        assert!(msg.contains("create-config"), "{msg}");
        assert!(msg.contains("Config 'root' not found"), "{msg}");
    }
}
