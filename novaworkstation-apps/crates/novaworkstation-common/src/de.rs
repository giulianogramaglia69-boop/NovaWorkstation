//! I cinque desktop di Nova Workstation e come installarli con dnf.
//!
//! Su Nova Workstation classica non c'è rebase: il cambio desktop
//! installa il desktop di destinazione con `dnf` e **lascia
//! installato** quello attuale (i desktop coesistono; la sessione si
//! sceglie da GDM al login). Alcuni desktop arrivano da repository di
//! terze parti (COPR, Terra): vanno abilitati prima dell'installazione
//! e restano abilitati, così i pacchetti continuano ad aggiornarsi.

/// I cinque desktop, nell'ordine in cui appaiono nella UI.
pub const DES: [&str; 5] = ["gnome", "cosmic", "hyprland", "mangowc", "niri"];

/// Etichetta leggibile del desktop.
pub fn label(de: &str) -> &str {
    match de {
        "gnome" => "GNOME",
        "cosmic" => "COSMIC",
        "hyprland" => "Hyprland",
        "mangowc" => "MangoWC",
        "niri" => "Niri",
        other => other,
    }
}

/// `true` se `de` è uno dei cinque desktop di Nova Workstation.
pub fn is_known_de(de: &str) -> bool {
    DES.contains(&de)
}

/// Come installare un desktop: argv dnf + repo di terze parti da
/// abilitare prima + nota per la UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeInstall {
    /// Argv completo, es. `["dnf", "group", "install", "-y", "@cosmic-desktop"]`.
    pub argv: Vec<String>,
    /// Repo COPR da abilitare prima (`dnf copr enable -y <repo>`),
    /// nell'ordine.
    pub copr_repos: &'static [&'static str],
    /// Nota aggiuntiva per la UI (repo manuale, conflitti noti, …).
    pub note: Option<&'static str>,
}

/// Installazione dnf di un desktop (`None` se il DE è sconosciuto).
pub fn install_target(de: &str) -> Option<DeInstall> {
    match de {
        "gnome" => Some(DeInstall {
            argv: vec![
                "dnf".into(),
                "group".into(),
                "install".into(),
                "-y".into(),
                "Fedora Workstation".into(),
            ],
            copr_repos: &[],
            note: Some("Gruppo Fedora Workstation (GNOME)."),
        }),
        "cosmic" => Some(DeInstall {
            argv: vec![
                "dnf".into(),
                "group".into(),
                "install".into(),
                "-y".into(),
                "@cosmic-desktop".into(),
            ],
            copr_repos: &[],
            note: Some("Gruppo cosmic-desktop dai repo ufficiali Fedora."),
        }),
        "hyprland" => Some(DeInstall {
            argv: vec![
                "dnf".into(),
                "install".into(),
                "-y".into(),
                "hyprland".into(),
                "hyprlock".into(),
                "hypridle".into(),
                "hyprpaper".into(),
                "xdg-desktop-portal-hyprland".into(),
                "dms".into(),
                "quickshell".into(),
                "matugen".into(),
            ],
            copr_repos: &["sdegler/hyprland", "duxlabs/dms"],
            note: Some("Hyprland dal COPR sdegler/hyprland, Dux Shell dal COPR duxlabs/dms."),
        }),
        "mangowc" => Some(DeInstall {
            argv: vec![
                "dnf".into(),
                "install".into(),
                "-y".into(),
                "mangowm".into(),
                "dms".into(),
                "quickshell".into(),
                "matugen".into(),
            ],
            copr_repos: &["duxlabs/dms"],
            note: Some(
                "mangowm richiede il repo Terra (https://repos.fyralabs.com/terra45): \
                 abilitalo prima con `dnf install -y terra-release` oppure aggiungi il \
                 repo a mano; Dux Shell arriva dal COPR duxlabs/dms.",
            ),
        }),
        "niri" => Some(DeInstall {
            argv: vec![
                "dnf".into(),
                "install".into(),
                "-y".into(),
                "niri".into(),
                "alacritty".into(),
                "fuzzel".into(),
                "swaylock".into(),
                "swaybg".into(),
                "waybar".into(),
                "gnome-software".into(),
                "xdg-desktop-portal-gnome".into(),
                "xdg-desktop-portal-gtk".into(),
                "xwayland-satellite".into(),
                "dms".into(),
                "quickshell".into(),
                "matugen".into(),
            ],
            copr_repos: &["duxlabs/dms"],
            note: Some("Niri dai repo ufficiali Fedora, Dux Shell dal COPR duxlabs/dms."),
        }),
        _ => None,
    }
}

/// Riga descrittiva per la UI: cosa verrà installato.
pub fn install_summary(de: &str) -> Option<String> {
    let target = install_target(de)?;
    let mut s = target.argv.join(" ");
    if !target.copr_repos.is_empty() {
        s.push_str(&format!(" (COPR: {})", target.copr_repos.join(", ")));
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_are_dnf() {
        for de in DES {
            let t = install_target(de).unwrap_or_else(|| panic!("{de} senza target"));
            assert_eq!(t.argv[0], "dnf", "{de}");
            assert!(!t.argv.iter().any(|a| a.contains("ghcr.io")), "{de}");
            assert!(is_known_de(de));
        }
        assert!(install_target("cinnamon").is_none());
        assert!(!is_known_de("kde"));
        assert_eq!(label("mangowc"), "MangoWC");
    }

    #[test]
    fn gnome_uses_the_workstation_group() {
        let t = install_target("gnome").unwrap();
        assert_eq!(
            t.argv,
            vec!["dnf", "group", "install", "-y", "Fedora Workstation"]
        );
        assert!(t.copr_repos.is_empty());
    }

    #[test]
    fn cosmic_uses_its_group() {
        let t = install_target("cosmic").unwrap();
        assert_eq!(
            t.argv,
            vec!["dnf", "group", "install", "-y", "@cosmic-desktop"]
        );
    }

    #[test]
    fn hyprland_needs_both_coprs() {
        let t = install_target("hyprland").unwrap();
        assert_eq!(t.copr_repos, &["sdegler/hyprland", "duxlabs/dms"]);
        assert!(t.argv.contains(&"hyprland".to_string()));
        assert!(t.argv.contains(&"dms".to_string()));
    }

    #[test]
    fn mangowc_needs_terra_and_dms() {
        let t = install_target("mangowc").unwrap();
        assert_eq!(t.copr_repos, &["duxlabs/dms"]);
        assert!(t.argv.contains(&"mangowm".to_string()));
        assert!(t.note.unwrap().contains("Terra"));
    }

    #[test]
    fn niri_is_fedora_plus_dms() {
        let t = install_target("niri").unwrap();
        assert_eq!(t.copr_repos, &["duxlabs/dms"]);
        assert!(t.argv.contains(&"niri".to_string()));
        assert!(
            install_summary("niri")
                .unwrap()
                .starts_with("dnf install -y niri")
        );
    }
}
