//! Snapshot btrfs via snapper: parsing di `snapper list` e comandi
//! di gestione (crea, elimina, rollback, protezione).
//!
//! Fedora Workstation 45 usa btrfs di default: snapper gestisce
//! snapshot del sottovolume root (config `root`). Il "pin" di
//! Nova Workstation diventa la protezione dalla pulizia automatica:
//! `snapper modify --cleanup-algorithm number <n>` (lo snapshot non
//! viene mai cancellato automaticamente); per toglierla si rimette
//! l'algoritmo `timeline`.
//!
//! Formati (da verificare sul sistema reale — snapper non è
//! installato su questa VM):
//! - `snapper --jsonout list`: JSON con gli snapshot (numero,
//!   descrizione, timestamp, tipo, cleanup). Il parse è tollerante:
//!   cerca ricorsivamente il primo array di oggetti con campo
//!   `number`, così sopravvive a piccole variazioni di schema.
//! - `snapper list` testuale: tabella con colonne separate da `|`
//!   (`# | Type | Pre # | Date | User | Cleanup | Description |
//!   Userdata`); la data è provata in più formati.
//!
//! Se snapper manca o la config `root` non esiste, la UI lo dice
//! onestamente (vedi [`SnapperStatus`]) invece di fingere snapshot.

use serde::Deserialize;

/// Uno snapshot snapper (= uno snapshot del sistema).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Snapshot {
    /// Numero dello snapshot (0 = "current", lo stato live).
    #[serde(default)]
    pub number: u32,
    /// Descrizione, es. "prima degli aggiornamenti".
    #[serde(default)]
    pub description: String,
    /// Timestamp unix della creazione.
    #[serde(default)]
    pub timestamp: u64,
    /// Tipo: "single", "pre" o "post".
    #[serde(rename = "type", default)]
    pub snapshot_type: String,
    /// Algoritmo di pulizia: "number", "timeline", "empty-pre-post"
    /// o vuoto. "number" = protetto dalla pulizia automatica.
    #[serde(default)]
    pub cleanup: String,
    /// Per gli snapshot "post": numero dello snapshot "pre" gemello.
    #[serde(default)]
    pub pre_number: Option<u32>,
}

impl Snapshot {
    /// `true` per lo pseudo-snapshot 0 ("current"): non si può
    /// eliminare né ripristinare.
    pub fn is_current(&self) -> bool {
        self.number == 0
    }

    /// `true` se è protetto dalla pulizia automatica
    /// (`cleanup-algorithm=number`).
    pub fn is_kept(&self) -> bool {
        self.cleanup == "number"
    }

    /// Data/ora locali leggibili, es. "1 dic 2026, 12:00".
    pub fn date_string(&self) -> String {
        crate::dates::format_timestamp(self.timestamp)
    }

    /// Etichetta mostrata in lista: descrizione se c'è, altrimenti numero.
    pub fn label(&self) -> String {
        if self.description.is_empty() {
            format!("#{}", self.number)
        } else {
            self.description.clone()
        }
    }
}

/// Stato di snapper sul sistema (per la UI onesta).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapperStatus {
    /// snapper installato e `snapper list` funziona.
    Ready,
    /// Il comando `snapper` non esiste.
    NotInstalled,
    /// snapper c'è ma `snapper list` non funziona (config `root`
    /// assente, permessi, …): il dettaglio è il messaggio di errore.
    NotConfigured(String),
}

/// Controlla se snapper è utilizzabile (installato + config `root`).
pub fn snapper_status() -> SnapperStatus {
    if !crate::system::command_exists("snapper") {
        return SnapperStatus::NotInstalled;
    }
    match list_snapshots() {
        Ok(_) => SnapperStatus::Ready,
        Err(detail) => SnapperStatus::NotConfigured(detail),
    }
}

/// Esegue `snapper list` e ritorna gli snapshot (il più recente
/// per primo, come li elenca snapper). Prova prima l'output JSON
/// (`--jsonout`), poi quello testuale; prova prima senza privilegi,
/// poi con pkexec (la config `root` di solito richiede root).
pub fn list_snapshots() -> Result<Vec<Snapshot>, String> {
    let attempts: [(&[&str], bool); 4] = [
        (&["--jsonout", "list"], false),
        (&["--jsonout", "list"], true),
        (&["list"], false),
        (&["list"], true),
    ];
    let mut last_error = "snapper list fallito".to_string();
    for (argv, privileged) in attempts {
        let out = if privileged {
            crate::system::run_privileged(&[&["snapper"], argv].concat())
        } else {
            crate::system::run(&[&["snapper"], argv].concat())
        };
        let Ok(out) = out else {
            continue;
        };
        if !out.success() {
            last_error = format!(
                "snapper list fallito (codice {:?}): {}",
                out.code,
                out.stderr.trim()
            );
            continue;
        }
        let parsed = if argv.contains(&"--jsonout") {
            snapshots_from_json(&out.stdout).or_else(|| snapshots_from_text(&out.stdout))
        } else {
            snapshots_from_text(&out.stdout)
        };
        if let Some(snaps) = parsed {
            let mut snaps = snaps;
            snaps.sort_by_key(|s| std::cmp::Reverse(s.number));
            return Ok(snaps);
        }
        last_error = "output di snapper list non riconosciuto".to_string();
    }
    Err(last_error)
}

/// Parsea l'output JSON di `snapper --jsonout list`: cerca
/// ricorsivamente il primo array di oggetti con campo `number`.
/// Ritorna `None` se il JSON non è valido o non contiene snapshot.
pub fn snapshots_from_json(text: &str) -> Option<Vec<Snapshot>> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let array = find_snapshot_array(&value)?;
    let mut out = Vec::new();
    for item in array {
        let number = item.get("number")?.as_u64()? as u32;
        let description = item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let timestamp = match item.get("timestamp") {
            Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0),
            Some(serde_json::Value::String(s)) => parse_snapper_date(s).unwrap_or(0),
            _ => 0,
        };
        let snapshot_type = item
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let cleanup = item
            .get("cleanup")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let pre_number = item
            .get("pre_number")
            .or_else(|| item.get("pre"))
            .and_then(|v| v.as_u64())
            .map(|n| n as u32);
        out.push(Snapshot {
            number,
            description,
            timestamp,
            snapshot_type,
            cleanup,
            pre_number,
        });
    }
    Some(out)
}

/// Cerca ricorsivamente il primo array i cui elementi sono oggetti
/// con un campo `number` numerico.
fn find_snapshot_array(value: &serde_json::Value) -> Option<&Vec<serde_json::Value>> {
    match value {
        serde_json::Value::Array(items) => {
            if !items.is_empty()
                && items
                    .iter()
                    .all(|i| i.get("number").is_some_and(|n| n.is_u64()))
            {
                return Some(items);
            }
            items.iter().find_map(find_snapshot_array)
        }
        serde_json::Value::Object(map) => map.values().find_map(find_snapshot_array),
        _ => None,
    }
}

/// Parsea l'output testuale di `snapper list` (tabella con colonne
/// separate da `|`). Ritorna `None` se non si trova l'intestazione.
pub fn snapshots_from_text(text: &str) -> Option<Vec<Snapshot>> {
    let mut out = Vec::new();
    let mut header: Option<Vec<String>> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('-') || trimmed.starts_with('+') {
            continue;
        }
        let cols: Vec<String> = line.split('|').map(|c| c.trim().to_string()).collect();
        if header.is_none() {
            // Riga di intestazione: prima colonna "#" (o "N").
            if cols.first().map(String::as_str) == Some("#")
                || cols.first().map(String::as_str) == Some("N")
            {
                header = Some(cols);
            }
            continue;
        }
        let Some(h) = &header else { continue };
        let get = |name: &str| -> String {
            h.iter()
                .position(|c| c.eq_ignore_ascii_case(name))
                .and_then(|i| cols.get(i).cloned())
                .unwrap_or_default()
        };
        let number: u32 = get("#").parse().ok().or_else(|| get("N").parse().ok())?;
        let description = get("Description");
        let timestamp = parse_snapper_date(&get("Date")).unwrap_or(0);
        let snapshot_type = get("Type");
        let cleanup = get("Cleanup");
        let pre_number = get("Pre #").parse().ok();
        out.push(Snapshot {
            number,
            description,
            timestamp,
            snapshot_type,
            cleanup,
            pre_number,
        });
    }
    header.as_ref()?;
    Some(out)
}

/// Giorni dal 1970-01-01 per (anno, mese, giorno) — algoritmo civile
/// di Howard Hinnant, inverso di `dates::civil_from_days`.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64; // [0, 399]
    let mp = if month > 2 { month - 3 } else { month + 9 } as u64; // [0, 11]
    let doy = (153 * mp + 2) / 5 + (day - 1) as u64; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146_097 + doe as i64 - 719_468
}

const MONTHS_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Parsea una data di snapper in timestamp unix. Formati provati:
/// `YYYY-MM-DD HH:MM:SS`, `DD Mon YYYY HH:MM:SS`,
/// `Mon DD YYYY HH:MM:SS` (giorno della settimana ignorato).
/// `None` se nessun formato torna.
pub fn parse_snapper_date(s: &str) -> Option<u64> {
    let s = s.trim();
    let parts: Vec<&str> = s.split_whitespace().collect();
    let (year, month, day, time): (i64, u32, u32, &str) = match parts.len() {
        2 => {
            // "2026-11-30 12:00:00"
            let d: Vec<&str> = parts[0].split('-').collect();
            if d.len() != 3 {
                return None;
            }
            (
                d[0].parse().ok()?,
                d[1].parse().ok()?,
                d[2].parse().ok()?,
                parts[1],
            )
        }
        4 => {
            // "30 Nov 2026 12:00:00"
            let month = MONTHS_EN
                .iter()
                .position(|m| *m == parts[1])
                .map(|i| i as u32 + 1)?;
            (
                parts[2].parse().ok()?,
                month,
                parts[0].parse().ok()?,
                parts[3],
            )
        }
        5 => {
            // "Mon 30 Nov 2026 12:00:00"
            let month = MONTHS_EN
                .iter()
                .position(|m| *m == parts[2])
                .map(|i| i as u32 + 1)?;
            (
                parts[3].parse().ok()?,
                month,
                parts[1].parse().ok()?,
                parts[4],
            )
        }
        _ => return None,
    };
    if !(1..=12).contains(&month) || day == 0 || day > 31 {
        return None;
    }
    let t: Vec<&str> = time.split(':').collect();
    if t.len() != 3 {
        return None;
    }
    let (hour, min, sec): (i64, i64, i64) =
        (t[0].parse().ok()?, t[1].parse().ok()?, t[2].parse().ok()?);
    if !(0..24).contains(&hour) || !(0..60).contains(&min) || !(0..60).contains(&sec) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some((days * 86_400 + hour * 3600 + min * 60 + sec) as u64)
}

/// Argv per creare uno snapshot (`snapper create -d <descrizione>`).
pub fn create_argv(description: &str) -> Vec<String> {
    vec![
        "snapper".to_string(),
        "create".to_string(),
        "-d".to_string(),
        description.to_string(),
    ]
}

/// Argv per eliminare uno snapshot (`snapper delete <numero>`).
pub fn delete_argv(number: u32) -> Vec<String> {
    vec![
        "snapper".to_string(),
        "delete".to_string(),
        number.to_string(),
    ]
}

/// Argv per tornare a uno snapshot (`snapper rollback <numero>`).
pub fn rollback_argv(number: u32) -> Vec<String> {
    vec![
        "snapper".to_string(),
        "rollback".to_string(),
        number.to_string(),
    ]
}

/// Argv per proteggere/togliere la protezione a uno snapshot
/// (`snapper modify --cleanup-algorithm number|timeline <numero>`).
pub fn set_keep_argv(number: u32, keep: bool) -> Vec<String> {
    vec![
        "snapper".to_string(),
        "modify".to_string(),
        "--cleanup-algorithm".to_string(),
        if keep { "number" } else { "timeline" }.to_string(),
        number.to_string(),
    ]
}

/// Crea uno snapshot con la descrizione data (pkexec). Ritorna il
/// numero del nuovo snapshot (stampato da snapper su stdout).
pub fn create_snapshot(description: &str) -> Result<u32, String> {
    let argv = create_argv(description);
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    let out = crate::system::run_privileged(&refs)?;
    if !out.success() {
        return Err(format!(
            "snapper create fallito (codice {:?}): {}",
            out.code,
            out.stderr.trim()
        ));
    }
    out.stdout.trim().parse().map_err(|_| {
        format!(
            "output di snapper create non numerico: {}",
            out.stdout.trim()
        )
    })
}

/// Elimina uno snapshot (pkexec).
pub fn delete_snapshot(number: u32) -> Result<(), String> {
    let argv = delete_argv(number);
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    let out = crate::system::run_privileged(&refs)?;
    if out.success() {
        Ok(())
    } else {
        Err(format!(
            "snapper delete {number} fallito (codice {:?}): {}",
            out.code,
            out.stderr.trim()
        ))
    }
}

/// Torna a uno snapshot (pkexec): al riavvio il sistema parte da
/// quello snapshot. Richiede il riavvio per avere effetto.
pub fn rollback_snapshot(number: u32) -> Result<(), String> {
    let argv = rollback_argv(number);
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    let out = crate::system::run_privileged(&refs)?;
    if out.success() {
        Ok(())
    } else {
        Err(format!(
            "snapper rollback {number} fallito (codice {:?}): {}",
            out.code,
            out.stderr.trim()
        ))
    }
}

/// Protegge (`keep = true`, cleanup-algorithm=number: mai cancellato
/// automaticamente) o toglie la protezione a uno snapshot (pkexec).
pub fn set_keep(number: u32, keep: bool) -> Result<(), String> {
    let argv = set_keep_argv(number, keep);
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    let out = crate::system::run_privileged(&refs)?;
    if out.success() {
        Ok(())
    } else {
        Err(format!(
            "snapper modify {number} fallito (codice {:?}): {}",
            out.code,
            out.stderr.trim()
        ))
    }
}

/// Lo snapshot a cui tornare con "Torna al precedente": il più
/// recente escludendo lo pseudo-snapshot 0 ("current").
pub fn previous(snapshots: &[Snapshot]) -> Option<&Snapshot> {
    snapshots
        .iter()
        .filter(|s| !s.is_current())
        .max_by_key(|s| s.number)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_JSON: &str = r#"{
        "root": {
            "snapshots": [
                {
                    "number": 12,
                    "type": "single",
                    "description": "prima degli aggiornamenti",
                    "timestamp": 1796040000,
                    "cleanup": "timeline",
                    "userdata": {}
                },
                {
                    "number": 11,
                    "type": "pre",
                    "description": "aggiornamento dnf",
                    "timestamp": 1795953600,
                    "cleanup": "number"
                }
            ]
        }
    }"#;

    const SAMPLE_TEXT: &str = " # | Type   | Pre # | Date                | User | Cleanup  | Description              | Userdata\n---+--------+-------+---------------------+------+----------+--------------------------+---------\n 0 | single |       | 2026-11-30 12:00:00 | root |          | current                  |\n12 | single |       | 2026-11-30 10:00:00 | root | timeline | prima degli aggiornamenti |\n11 | pre    |       | 2026-11-29 10:00:00 | root | number   | aggiornamento dnf        |\n";

    #[test]
    fn parses_sample_json() {
        let snaps = snapshots_from_json(SAMPLE_JSON).unwrap();
        assert_eq!(snaps.len(), 2);
        assert_eq!(snaps[0].number, 12);
        assert_eq!(snaps[0].description, "prima degli aggiornamenti");
        assert_eq!(snaps[0].timestamp, 1_796_040_000);
        assert_eq!(snaps[0].snapshot_type, "single");
        assert!(!snaps[0].is_kept());
        assert!(snaps[1].is_kept());
        assert_eq!(snaps[1].pre_number, None);
    }

    #[test]
    fn parses_sample_text() {
        let snaps = snapshots_from_text(SAMPLE_TEXT).unwrap();
        assert_eq!(snaps.len(), 3);
        assert_eq!(snaps[0].number, 0);
        assert!(snaps[0].is_current());
        assert_eq!(snaps[0].label(), "current");
        assert_eq!(snaps[1].number, 12);
        assert_eq!(snaps[1].description, "prima degli aggiornamenti");
        // "2026-11-30 10:00:00" UTC.
        assert_eq!(snaps[1].timestamp, 1_796_032_800);
        assert_eq!(
            snaps[1].date_string(),
            crate::dates::format_timestamp(1_796_032_800)
        );
        assert!(!snaps[1].is_kept());
        assert!(snaps[2].is_kept());
        assert_eq!(previous(&snaps).unwrap().number, 12);
        assert!(previous(&snaps[..1]).is_none());
    }

    #[test]
    fn invalid_inputs_return_none() {
        assert!(snapshots_from_json("non json").is_none());
        assert!(snapshots_from_json("{}").is_none());
        assert!(snapshots_from_text("niente intestazione qui\n").is_none());
        assert!(snapshots_from_text("").is_none());
    }

    #[test]
    fn date_parsing() {
        // 2026-11-30 12:00:00 UTC.
        assert_eq!(
            parse_snapper_date("2026-11-30 12:00:00"),
            Some(1_796_040_000)
        );
        assert_eq!(
            parse_snapper_date("30 Nov 2026 12:00:00"),
            Some(1_796_040_000)
        );
        assert_eq!(
            parse_snapper_date("Mon 30 Nov 2026 12:00:00"),
            Some(1_796_040_000)
        );
        assert_eq!(parse_snapper_date("2026-13-01 00:00:00"), None);
        assert_eq!(parse_snapper_date("non una data"), None);
        assert_eq!(parse_snapper_date(""), None);
    }

    #[test]
    fn argv_builders() {
        assert_eq!(
            create_argv("prima degli aggiornamenti"),
            vec!["snapper", "create", "-d", "prima degli aggiornamenti"]
        );
        assert_eq!(delete_argv(12), vec!["snapper", "delete", "12"]);
        assert_eq!(rollback_argv(12), vec!["snapper", "rollback", "12"]);
        assert_eq!(
            set_keep_argv(12, true),
            vec!["snapper", "modify", "--cleanup-algorithm", "number", "12"]
        );
        assert_eq!(
            set_keep_argv(12, false),
            vec!["snapper", "modify", "--cleanup-algorithm", "timeline", "12"]
        );
    }

    #[test]
    fn labels_and_flags() {
        let kept = Snapshot {
            number: 5,
            description: String::new(),
            timestamp: 0,
            snapshot_type: "single".to_string(),
            cleanup: "number".to_string(),
            pre_number: None,
        };
        assert_eq!(kept.label(), "#5");
        assert!(kept.is_kept());
        assert!(!kept.is_current());
    }
}
