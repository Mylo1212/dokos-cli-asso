//! Rapprochement des paiements : extrait de compte + factures à régler
//! (+ suivi de scolarité, facultatif) → fichier d'import Paiements pré-rempli.
//!
//! - [`releve`] : lecture de l'extrait de compte (PDF ou tableur).
//! - [`compta`] : règlements déjà passés en comptabilité (écritures au débit
//!   du journal REC dans l'extrait), rattachés aux virements qu'ils utilisent.
//! - [`controle`] : cohérence du compte client ERP de la comptabilité et de
//!   Dokos, sur le reste à payer (extrait de compte client, facultatif).
//! - [`existants`] : paiements déjà enregistrés dans Dokos (lignes du relevé
//!   déjà utilisées, clients déjà réglés par chaque payeur).
//! - [`factures`] : factures à rapprocher, valeurs toujours reprises de Dokos.
//! - [`suivi`] : lecture du suivi de scolarité (familles, parents, montants
//!   reçus par mois).
//! - [`scolarite`] : règles guidées par le suivi, pour le mois choisi.
//! - [`appariement`] : moteur d'ensemble (nom et montant, sans le suivi ou
//!   pour ce que le suivi n'explique pas) et résultat.
//! - [`fichier`] : classeur produit (modèle Paiements rempli + feuille Rapprochement).
//!
//! Rien n'est écrit dans Dokos : l'outil propose, l'utilisateur relit puis
//! importe le fichier. L'assistant IA peut corriger les cas à vérifier, après
//! des contrôles du logiciel ; ce qu'il change reste à vérifier.

pub mod appariement;
pub mod compta;
pub mod controle;
pub mod existants;
pub mod factures;
pub mod fichier;
pub mod noms;
pub mod releve;
pub mod scolarite;
pub mod suivi;

use dokos_core::date::Date;

pub use appariement::{AvisIa, Bilan, Rapprochement, Statut, StatutFacture};
pub use existants::PaiementExistant;
pub use factures::FactureARapprocher;
pub use releve::{Mouvement, Releve, Sens, lire_releve};
pub use suivi::{Suivi, lire_suivi};

const NOMS_DES_MOIS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// « octobre » pour 10 ; vide hors de 1 à 12.
pub fn nom_du_mois(mois: u8) -> &'static str {
    NOMS_DES_MOIS.get(usize::from(mois).wrapping_sub(1)).copied().unwrap_or_default()
}

/// « d'octobre », « de novembre » (élision devant une voyelle).
pub fn de(texte: &str) -> String {
    match texte.chars().next().and_then(|c| c.to_lowercase().next()) {
        Some('a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'é' | 'è' | 'â' | 'h') => format!("d'{texte}"),
        _ => format!("de {texte}"),
    }
}

/// « d'octobre 2026 ».
pub fn de_mois(date: Date) -> String {
    format!("{} {}", de(nom_du_mois(date.mois())), date.annee())
}

/// (année, mois) d'une date.
pub fn mois_de(date: Date) -> (u16, u8) {
    (date.annee(), date.mois())
}

/// « 29/10/2026 ».
pub fn date_courte(date: Date) -> String {
    format!("{:02}/{:02}/{}", date.jour(), date.mois(), date.annee())
}

/// « 1 440,00 € ».
pub fn euros(montant: f64) -> String {
    let centimes = (montant.abs() * 100.0).round() as u64;
    let entiers = (centimes / 100).to_string();
    let mut groupes = Vec::new();
    let mut fin = entiers.len();
    while fin > 3 {
        groupes.push(&entiers[fin - 3..fin]);
        fin -= 3;
    }
    groupes.push(&entiers[..fin]);
    groupes.reverse();
    let signe = if montant < 0.0 && centimes > 0 { "-" } else { "" };
    format!("{signe}{},{:02} €", groupes.join(" "), centimes % 100)
}

/// Mois réglé par défaut : le plus récent qui compte au moins trois factures,
/// sinon le plus fréquent (le plus récent à égalité).
pub fn mois_des_factures(factures: &[FactureARapprocher]) -> Option<u8> {
    let mut compte: std::collections::BTreeMap<(u16, u8), usize> = std::collections::BTreeMap::new();
    for d in factures.iter().filter_map(|f| f.date) {
        *compte.entry(mois_de(d)).or_default() += 1;
    }
    // Le plus récent qui compte assez de factures : des restes anciens plus nombreux
    // (adhésions de septembre…) ne l'emportent pas sur le mois en cours.
    compte
        .iter()
        .rev()
        .find(|&(_, &n)| n >= FACTURES_MOIS_MIN)
        .map(|(&(_, mois), _)| mois)
        .or_else(|| compte.into_iter().max_by_key(|&(cle, n)| (n, cle)).map(|((_, mois), _)| mois))
}

/// Factures qu'un mois doit compter pour être le mois réglé par défaut.
const FACTURES_MOIS_MIN: usize = 3;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(euros(4.0), "4,00 €");
        assert_eq!(euros(1440.5), "1 440,50 €");
        assert_eq!(euros(1_234_567.891), "1 234 567,89 €");
        assert_eq!(euros(-7796.0), "-7 796,00 €");
        let d: Date = "2026-10-29".parse().expect("date");
        assert_eq!(date_courte(d), "29/10/2026");
        assert_eq!(de_mois(d), "d'octobre 2026");
        assert_eq!(de(nom_du_mois(11)), "de novembre");
        assert_eq!(de(nom_du_mois(8)), "d'août");
        assert_eq!(nom_du_mois(0), "");
        assert_eq!(de("Anouk"), "d'Anouk");
    }

    #[test]
    fn mois_majoritaire() {
        let f = |date: &str| FactureARapprocher {
            id: String::new(),
            client: String::new(),
            nom_client: String::new(),
            date: date.parse().ok(),
            reste_du: 1.0,
        };
        assert_eq!(mois_des_factures(&[f("2026-10-31"), f("2026-10-01"), f("2026-11-30")]), Some(10));
        assert_eq!(mois_des_factures(&[f("2026-09-30"), f("2026-10-31")]), Some(10));
        assert_eq!(mois_des_factures(&[f("")]), None);
        // Cinq restes de septembre, trois factures de novembre : novembre, le mois en cours.
        let mut factures: Vec<FactureARapprocher> = (0..5).map(|_| f("2026-09-01")).collect();
        factures.extend((0..3).map(|_| f("2026-11-01")));
        assert_eq!(mois_des_factures(&factures), Some(11));
    }
}
