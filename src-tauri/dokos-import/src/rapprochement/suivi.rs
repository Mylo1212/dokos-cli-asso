//! Suivi de scolarité tenu à la main : la clé du rapprochement.
//!
//! En-têtes reconnus (casse et accents ignorés) : une colonne « … enfant »,
//! une colonne « … parent » (prénom ; le nom de famille est dans la colonne
//! suivante), « Adhésion » et un nom de mois par colonne (« Septembre »,
//! « Octobre »…), chacun suivi d'une colonne « Date ». Une famille commence à
//! la ligne qui porte le prénom de l'enfant ; chaque ligne est un parent avec,
//! pour chaque mois, le montant reçu et sa date. La colonne « Frais
//! scolarité » donne la part mensuelle attendue de chaque parent (« 118/2 »
//! quand les deux parents partagent). Les lignes de totaux du bas (Bilan,
//! Total, Manquant…) sont ignorées.

use std::path::Path;

use dokos_core::date::Date;
use dokos_core::recherche::normaliser;

use super::releve::nombre;
use super::{date_courte, euros, nom_du_mois};
use crate::ErreurImport;
use crate::lecture::{Tableau, lire_fichier};

/// Texte du suivi transmis à l'assistant IA, au plus.
pub const TEXTE_MAX: usize = 15_000;
/// « Mois » réservé à l'adhésion ; les mois vont de 1 (janvier) à 12.
pub const ADHESION: u8 = 0;
const MOIS: [&str; 12] = [
    "janvier",
    "fevrier",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "aout",
    "septembre",
    "octobre",
    "novembre",
    "decembre",
];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Parent {
    pub prenom: String,
    pub nom: String,
    /// Part mensuelle attendue de ce parent (colonne « Frais scolarité »).
    pub part: Option<f64>,
}

/// Un montant noté dans le suivi : adhésion ou mois, reçu à une date.
#[derive(Debug, Clone, PartialEq)]
pub struct MontantSuivi {
    /// Indice dans [`Famille::parents`].
    pub parent: usize,
    /// [`ADHESION`] ou numéro du mois (1 à 12).
    pub mois: u8,
    pub montant: f64,
    pub date: Date,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Famille {
    /// Ligne du fichier où commence la famille.
    pub ligne: u32,
    pub enfants: String,
    pub parents: Vec<Parent>,
    pub montants: Vec<MontantSuivi>,
}

impl Famille {
    /// Résumé pour l'assistant IA : ce que chaque parent a versé, et quand.
    pub fn resume(&self) -> String {
        self.parents
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let part = p.part.map(|v| format!(" (part mensuelle {})", euros(v))).unwrap_or_default();
                let versements = self
                    .montants
                    .iter()
                    .filter(|m| m.parent == i)
                    .map(|m| format!("{} {} reçu le {}", libelle_mois(m.mois), euros(m.montant), date_courte(m.date)))
                    .collect::<Vec<_>>();
                format!(
                    "- {} {}{part} : {}",
                    p.prenom,
                    p.nom,
                    if versements.is_empty() { "rien de noté".to_owned() } else { versements.join(", ") }
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// « adhésion », « octobre »…
pub fn libelle_mois(mois: u8) -> String {
    if mois == ADHESION { "adhésion".to_owned() } else { nom_du_mois(mois).to_owned() }
}

/// Numéro du mois d'après son nom (« Octobre », « décembre »).
pub fn mois_depuis_nom(texte: &str) -> Option<u8> {
    let n = normaliser(texte);
    MOIS.iter().position(|m| *m == n).map(|i| i as u8 + 1)
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Suivi {
    pub familles: Vec<Famille>,
    /// Date la plus récente notée dans le suivi : les virements postérieurs
    /// n'y sont pas encore, ce n'est pas une anomalie.
    pub derniere_date: Option<Date>,
    /// Le tableau en texte compact (une ligne par rangée, cellules séparées par « | »), borné.
    pub texte: String,
    pub avertissements: Vec<String>,
}

pub fn lire_suivi(chemin: &Path) -> Result<Suivi, ErreurImport> {
    let suivi = depuis_tableau(&lire_fichier(chemin)?);
    if suivi.familles.is_empty() {
        return Err(ErreurImport::Colonnes(
            "suivi : en-têtes non reconnus (il faut une colonne enfant, une colonne parent et des colonnes de mois suivies d'une colonne Date)"
                .to_owned(),
        ));
    }
    Ok(suivi)
}

/// Ce que donne la ligne d'en-têtes : colonnes de l'enfant, du prénom du
/// parent, et (mois, colonne du montant, colonne de la date).
struct Colonnes {
    enfant: usize,
    prenom: usize,
    /// Colonne « Frais scolarité » : part mensuelle de chaque parent.
    part: Option<usize>,
    mois: Vec<(u8, usize, usize)>,
}

fn colonnes(entetes: &[String]) -> Option<Colonnes> {
    let h: Vec<String> = entetes.iter().map(|e| normaliser(e)).collect();
    let enfant = h.iter().position(|e| e.contains("enfant"))?;
    let prenom = h.iter().position(|e| e.contains("parent"))?;
    let part = h.iter().position(|e| e.contains("frais"));
    let date_apres = |i: usize| (i + 1..=i + 3).find(|&j| h.get(j).is_some_and(|e| e == "date")).unwrap_or(i + 1);
    let mut mois = Vec::new();
    for (i, e) in h.iter().enumerate() {
        if e == "adhesion" {
            mois.push((ADHESION, i, date_apres(i)));
        } else if let Some(m) = mois_depuis_nom(e) {
            mois.push((m, i, date_apres(i)));
        }
    }
    (!mois.is_empty()).then_some(Colonnes { enfant, prenom, part, mois })
}

pub fn depuis_tableau(tableau: &Tableau) -> Suivi {
    let mut rangees: Vec<(u32, &[String])> = vec![(1, tableau.entetes.as_slice())];
    rangees.extend(tableau.lignes.iter().map(|(n, l)| (*n, l.as_slice())));
    let mut suivi = Suivi { texte: texte_compact(&rangees), ..Suivi::default() };

    // Ligne d'en-têtes : parmi les dix premières, celle qui nomme un mois.
    let Some((i_entetes, c)) = rangees.iter().take(10).enumerate().find_map(|(i, (_, r))| colonnes(r).map(|c| (i, c)))
    else {
        suivi.avertissements.push("suivi : aucune ligne d'en-têtes avec des noms de mois".to_owned());
        return suivi;
    };
    let vide = |t: &str| {
        let t = t.trim();
        t.is_empty() || t == "-"
    };
    let cellule = |r: &[String], i: usize| r.get(i).map(|v| v.trim().to_owned()).unwrap_or_default();
    for &(numero, rangee) in rangees.iter().skip(i_entetes + 1) {
        let nom = cellule(rangee, c.prenom + 1);
        let n = normaliser(&nom);
        if ["bilan", "total", "manquant", "dernier"].iter().any(|m| n.contains(m)) {
            continue;
        }
        let enfant = cellule(rangee, c.enfant);
        if !vide(&enfant) {
            suivi.familles.push(Famille { ligne: numero, enfants: enfant, ..Famille::default() });
        }
        let Some(famille) = suivi.familles.last_mut() else { continue };
        if vide(&nom) {
            continue;
        }
        let parent = famille.parents.len();
        let part = c.part.and_then(|i| nombre(&cellule(rangee, i))).filter(|v| *v > 0.005);
        famille.parents.push(Parent { prenom: cellule(rangee, c.prenom), nom, part });
        for &(mois, col_montant, col_date) in &c.mois {
            let montant = nombre(&cellule(rangee, col_montant)).filter(|m| m.abs() > 0.005);
            let date = cellule(rangee, col_date).split_whitespace().next().and_then(|d| d.parse::<Date>().ok());
            if let (Some(montant), Some(date)) = (montant, date) {
                famille.montants.push(MontantSuivi { parent, mois, montant, date });
            }
        }
    }
    suivi.derniere_date = suivi.familles.iter().flat_map(|f| &f.montants).map(|m| m.date).max();
    suivi
}

fn texte_compact(rangees: &[(u32, &[String])]) -> String {
    let mut texte = String::new();
    for (_, rangee) in rangees {
        let cellules: Vec<&str> = rangee.iter().map(|c| c.trim()).filter(|c| !c.is_empty()).collect();
        if cellules.is_empty() {
            continue;
        }
        let ligne = cellules.join(" | ");
        let place = TEXTE_MAX.saturating_sub(texte.chars().count());
        if place == 0 {
            break;
        }
        texte.extend(ligne.chars().take(place));
        texte.push('\n');
    }
    texte
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn t(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    /// Extrait anonymisé du suivi : en-têtes réels, deux familles.
    pub(crate) fn suivi_exemple() -> Tableau {
        Tableau {
            marque: None,
            entetes: t(&[
                "Prénom enfant",
                "Niveau",
                "Prénom et nom parent",
                "",
                "Frais scolarité",
                "Adhésion",
                "Date",
                "Septembre",
                "Date",
                "Octobre",
                "",
                "Date",
            ]),
            lignes: vec![
                (
                    2,
                    t(&[
                        "Lou",
                        "CE1",
                        "Clara",
                        "FONTANEL",
                        "174",
                        "20",
                        "2026-11-06",
                        "174",
                        "2026-11-06",
                        "174",
                        "",
                        "2026-11-06",
                    ]),
                ),
                (3, t(&["", "", "Yves", "BRASSAC"])),
                (
                    4,
                    t(&[
                        "Anouk",
                        "CE1",
                        "Jeanne",
                        "DUVERNOY",
                        "65",
                        "20",
                        "2026-09-10",
                        "134",
                        "2026-09-10",
                        "124",
                        "",
                        "2026-10-20",
                    ]),
                ),
                (5, t(&["", "", "Marc", "LEROY", "69", "10", "2026-09-13", "", "-", "", "", "-"])),
                (6, t(&["", "", "-", "-"])),
                (8, t(&["", "", "", "Total/mois", "1000", "", "", "2000"])),
            ],
        }
    }

    #[test]
    fn familles_du_suivi() {
        let suivi = depuis_tableau(&suivi_exemple());
        assert_eq!(suivi.familles.len(), 2, "{:?}", suivi.avertissements);
        let lou = &suivi.familles[0];
        assert_eq!((lou.ligne, lou.enfants.as_str()), (2, "Lou"));
        assert_eq!(
            lou.parents,
            [
                Parent { prenom: "Clara".into(), nom: "FONTANEL".into(), part: Some(174.0) },
                Parent { prenom: "Yves".into(), nom: "BRASSAC".into(), part: None }
            ]
        );
        // Octobre : montant en colonne J, date en colonne L (la colonne K vide est sautée).
        let octobre = lou.montants.iter().find(|m| m.mois == 10).expect("octobre");
        assert_eq!((octobre.montant, octobre.date.to_string().as_str()), (174.0, "2026-11-06"));
        assert_eq!(lou.montants.iter().filter(|m| m.mois == ADHESION).count(), 1);
        let anouk = &suivi.familles[1];
        assert_eq!(anouk.parents.len(), 2, "« - » n'est pas un parent ; les totaux sont ignorés");
        assert_eq!(anouk.montants.iter().filter(|m| m.parent == 1).count(), 1, "adhésion seule");
        assert!(
            anouk.resume().contains("- Jeanne DUVERNOY (part mensuelle 65,00 €) : adhésion 20,00 € reçu le 10/09/2026"),
            "{}",
            anouk.resume()
        );
        assert_eq!(anouk.parents[1].part, Some(69.0));
        assert_eq!(suivi.derniere_date, Some("2026-11-06".parse().expect("date")));
        assert!(suivi.texte.starts_with("Prénom enfant | Niveau"));
        assert_eq!(mois_depuis_nom("Décembre"), Some(12));
    }

    #[test]
    fn suivi_sans_mois() {
        let suivi = depuis_tableau(&Tableau { entetes: t(&["Nom", "Montant"]), ..Tableau::default() });
        assert!(suivi.familles.is_empty());
        assert_eq!(suivi.avertissements.len(), 1);
    }
}
