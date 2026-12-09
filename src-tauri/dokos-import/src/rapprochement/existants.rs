//! Paiements déjà enregistrés dans Dokos (brouillons et validés) : quelles
//! lignes du relevé ils ont déjà utilisées, et quels clients chaque payeur a
//! déjà réglés.
//!
//! - [`rattacher`] : un paiement dont la référence porte le journal et la
//!   pièce du relevé (« BQ3 495 … », comme les fichiers produits ici) va à
//!   cette ligne ; si cette pièce manque au relevé, qui a pourtant ce journal,
//!   le virement est ailleurs et le paiement ne prend aucune ligne. Sinon, à
//!   la ligne dont le libellé ressemble à la référence,
//!   ou qui cite le client le même jour, dans la limite de ce qu'il reste sur
//!   la ligne : la même date d'abord, puis la plus proche (7 jours au plus).
//! - [`carnet`] : pour chaque ligne, les clients que ce payeur (même libellé)
//!   a déjà réglés. « ANTIA PARADI » paie les factures de Benoît Chauvel.

use std::collections::BTreeSet;

use dokos_core::date::Date;
use dokos_core::paiement::{PaiementRecu, lister_paiements_recus};
use dokos_core::{Dokos, DokosError, Transport};

use super::noms::{mot_correspond, mots};
use super::releve::Mouvement;

const TOLERANCE: f64 = 0.005;
/// Écart maximal, en jours, entre la date d'un paiement sans pièce citée et sa
/// ligne de relevé : au-delà, c'est plutôt une ligne d'un autre relevé.
const ECART_JOURS_MAX: i64 = 7;
/// Paiements lus avant la première ligne du relevé et après la dernière, en
/// jours : ceux de part et d'autre font connaître les payeurs.
const MARGE_LECTURE: i64 = 120;
/// Écart maximal pour reconnaître une ligne par le seul nom du client.
const ECART_JOURS_NOM: i64 = 3;

/// Paiement reçu déjà présent dans Dokos.
#[derive(Debug, Clone, PartialEq)]
pub struct PaiementExistant {
    pub id: String,
    pub date: Option<Date>,
    pub montant: f64,
    /// Identifiant du client.
    pub client: String,
    pub nom_client: String,
    pub reference: String,
    pub brouillon: bool,
    /// Compte d'encaissement dans Dokos (vide s'il n'est pas connu).
    pub compte: String,
}

impl From<PaiementRecu> for PaiementExistant {
    fn from(p: PaiementRecu) -> Self {
        Self {
            date: p.date.parse().ok(),
            brouillon: p.docstatus == 0,
            id: p.id,
            montant: p.montant,
            client: p.client,
            nom_client: p.nom_client,
            reference: p.reference,
            compte: p.compte,
        }
    }
}

/// Paiements reçus de Dokos (brouillons et validés) autour des dates du
/// relevé. Lecture seule.
pub fn lire<T: Transport>(dokos: &Dokos<T>, mouvements: &[Mouvement]) -> Result<Vec<PaiementExistant>, DokosError> {
    let dates = || mouvements.iter().map(|m| m.date);
    let (Some(debut), Some(fin)) = (dates().min(), dates().max()) else {
        return Ok(Vec::new());
    };
    let du = debut.plus_jours(-MARGE_LECTURE).unwrap_or(debut);
    let au = fin.plus_jours(MARGE_LECTURE).unwrap_or(fin);
    Ok(lister_paiements_recus(dokos, du, au)?.into_iter().map(PaiementExistant::from).collect())
}

/// Part d'une ligne du relevé déjà utilisée par un paiement de Dokos.
#[derive(Debug, Clone, PartialEq)]
pub struct DejaSaisi {
    pub paiement: String,
    pub montant: f64,
    pub nom_client: String,
    pub brouillon: bool,
    /// Règlement de l'extrait de compte (journal REC) absent de Dokos : `paiement`
    /// décrit alors l'écriture (« REC du 11/09/2026 »).
    pub compta: bool,
}

/// Client déjà réglé par le payeur d'une ligne.
#[derive(Debug, Clone, PartialEq)]
pub struct Payeur {
    pub client: String,
    pub nom_client: String,
    /// Lignes du relevé (ou dates, hors relevé) où ce payeur a réglé ce client.
    pub fois: usize,
}

/// Le libellé de banque et la référence désignent le même payeur : au moins
/// deux mots en commun, ou tous les mots du plus court (un seul mot : quatre
/// lettres au moins, « ORION », « ANTIA »).
pub fn meme_payeur(a: &[String], b: &[String]) -> bool {
    let (court, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if court.is_empty() {
        return false;
    }
    let communs: Vec<&String> =
        court.iter().filter(|x| long.iter().any(|y| mot_correspond(x, y) || mot_correspond(y, x))).collect();
    communs.len() >= 2 || (communs.len() == court.len() && communs.iter().any(|m| m.chars().count() >= 4))
}

/// Pièce du relevé citée en tête de référence : « BQ3 495 VIR… » → (« bq3 », « 495 »).
pub(crate) fn piece_citee(reference: &str) -> Option<(String, String)> {
    let mut jetons = reference.split_whitespace();
    let journal = jetons.next()?.to_lowercase();
    let piece = jetons.next()?;
    (piece.chars().all(|c| c.is_ascii_digit()) && journal.chars().any(|c| c.is_ascii_alphabetic()))
        .then(|| (journal, piece.to_owned()))
}

/// Part de chaque ligne du relevé déjà utilisée par les paiements de Dokos.
pub fn rattacher(mouvements: &[Mouvement], paiements: &[PaiementExistant]) -> Vec<Vec<DejaSaisi>> {
    rattacher_hors(mouvements, paiements, &vec![false; mouvements.len()])
}

/// Comme [`rattacher`], sans jamais utiliser les lignes `exclues` (règlements
/// de l'extrait de compte : ce ne sont pas des virements reçus).
pub fn rattacher_hors(
    mouvements: &[Mouvement],
    paiements: &[PaiementExistant],
    exclues: &[bool],
) -> Vec<Vec<DejaSaisi>> {
    let exclue = |m: usize| exclues.get(m).copied().unwrap_or(false);
    let mut deja: Vec<Vec<DejaSaisi>> = vec![Vec::new(); mouvements.len()];
    let mut reste: Vec<f64> = mouvements.iter().map(|m| m.montant).collect();
    let mots_mouvements: Vec<Vec<String>> = mouvements.iter().map(|m| mots(&m.libelle)).collect();
    fn noter(m: usize, p: &PaiementExistant, deja: &mut [Vec<DejaSaisi>], reste: &mut [f64]) {
        reste[m] -= p.montant;
        deja[m].push(DejaSaisi {
            paiement: p.id.clone(),
            montant: p.montant,
            nom_client: p.nom_client.clone(),
            brouillon: p.brouillon,
            compta: false,
        });
    }

    // 1. Journal et pièce du relevé cités dans la référence. Une pièce citée d'un journal
    //    présent dans le relevé, mais absente de celui-ci, désigne un virement d'ailleurs
    //    (grand livre d'un seul compte, autre période) : pas de rattachement par le libellé,
    //    qui prendrait la place d'un autre virement du même payeur.
    let journaux: BTreeSet<String> = mouvements.iter().map(|m| m.journal.to_lowercase()).collect();
    let mut restants = Vec::new();
    for p in paiements.iter().filter(|p| p.montant > TOLERANCE) {
        let citee = piece_citee(&p.reference);
        let cible = citee.as_ref().and_then(|(journal, piece)| {
            (0..mouvements.len()).find(|&m| {
                !exclue(m) && &mouvements[m].piece == piece && &mouvements[m].journal.to_lowercase() == journal
            })
        });
        match cible {
            Some(m) => noter(m, p, &mut deja, &mut reste),
            None if citee.is_some_and(|(journal, _)| journaux.contains(&journal)) => {}
            None => restants.push(p),
        }
    }

    // 2. Libellé semblable, ou nom du client le même jour, dans la place restante.
    restants.sort_by(|a, b| (a.date, &a.id).cmp(&(b.date, &b.id)));
    for p in restants {
        let mots_reference = mots(&p.reference);
        let mots_client = mots(&p.nom_client);
        let mut meilleur: Option<((bool, bool, bool, i64), usize)> = None;
        for (m, mouvement) in mouvements.iter().enumerate() {
            if exclue(m) || reste[m] < p.montant - TOLERANCE {
                continue;
            }
            let ecart = p.date.map_or(0, |d| d.jours_jusqua(mouvement.date).abs());
            if ecart > ECART_JOURS_MAX {
                continue;
            }
            let libelle = meme_payeur(&mots_reference, &mots_mouvements[m]);
            let nom = ecart <= ECART_JOURS_NOM
                && mots_client.iter().any(|n| mots_mouvements[m].iter().any(|l| mot_correspond(n, l)));
            if !libelle && !nom {
                continue;
            }
            // À égalité, la ligne dont le reste vaut exactement le paiement
            // (« PETERS » 130 € et 20 € le même jour, au libellé presque identique).
            let exact = (reste[m] - p.montant).abs() < TOLERANCE;
            let cle = (ecart == 0, libelle, exact, -ecart);
            if meilleur.as_ref().is_none_or(|(c, _)| cle > *c) {
                meilleur = Some((cle, m));
            }
        }
        if let Some((_, m)) = meilleur {
            noter(m, p, &mut deja, &mut reste);
        }
    }
    deja
}

/// Pour chaque ligne du relevé, les clients que son payeur a déjà réglés,
/// d'après les paiements validés de Dokos (les brouillons ne comptent pas).
pub fn carnet(mouvements: &[Mouvement], paiements: &[PaiementExistant], deja: &[Vec<DejaSaisi>]) -> Vec<Vec<Payeur>> {
    // Libellé du payeur de chaque paiement validé : celui de la ligne qu'il a
    // utilisée, sinon sa référence ; et où il a payé (ligne, sinon date).
    let ligne_de = |id: &str| deja.iter().position(|d| d.iter().any(|s| s.paiement == id));
    let connus: Vec<(&PaiementExistant, Vec<String>, String)> = paiements
        .iter()
        .filter(|p| !p.brouillon && !p.client.is_empty())
        .filter_map(|p| match ligne_de(&p.id) {
            Some(m) => Some((p, mots(&mouvements[m].libelle), format!("ligne {m}"))),
            None => {
                let mots_reference = mots(&p.reference);
                (!mots_reference.is_empty())
                    .then(|| (p, mots_reference, p.date.map(|d| d.to_string()).unwrap_or_default()))
            }
        })
        .collect();
    mouvements
        .iter()
        .map(|mouvement| {
            let mots_ligne = mots(&mouvement.libelle);
            let mut payeurs: Vec<(Payeur, Vec<String>)> = Vec::new();
            for (p, mots_payeur, lieu) in &connus {
                if !meme_payeur(&mots_ligne, mots_payeur) {
                    continue;
                }
                match payeurs.iter_mut().find(|(c, _)| c.client == p.client) {
                    Some((payeur, lieux)) => {
                        if !lieux.contains(lieu) {
                            lieux.push(lieu.clone());
                            payeur.fois += 1;
                        }
                    }
                    None => payeurs.push((
                        Payeur { client: p.client.clone(), nom_client: p.nom_client.clone(), fois: 1 },
                        vec![lieu.clone()],
                    )),
                }
            }
            payeurs.into_iter().map(|(p, _)| p).collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rapprochement::releve::Sens;

    fn jour(t: &str) -> Date {
        t.parse().expect("date")
    }

    fn ligne(piece: &str, date: &str, libelle: &str, montant: f64) -> Mouvement {
        Mouvement {
            numero: 1,
            date: jour(date),
            journal: "BQ3".into(),
            piece: piece.into(),
            libelle: libelle.into(),
            reference: String::new(),
            montant,
            sens: Sens::Credit,
        }
    }

    fn paiement(id: &str, date: &str, montant: f64, client: &str, reference: &str) -> PaiementExistant {
        PaiementExistant {
            id: id.into(),
            date: Some(jour(date)),
            montant,
            client: client.into(),
            nom_client: client.into(),
            reference: reference.into(),
            brouillon: false,
            compte: String::new(),
        }
    }

    fn parts(deja: &[Vec<DejaSaisi>]) -> Vec<Vec<(&str, f64)>> {
        deja.iter().map(|d| d.iter().map(|s| (s.paiement.as_str(), s.montant)).collect()).collect()
    }

    #[test]
    fn piece_puis_libelle_puis_nom() {
        let releve = vec![
            ligne("404", "2026-09-10", "VIR INST M OU MME LACOMBE THIB", 158.0),
            ligne("425", "2026-09-11", "VIR INST MME BLANC CHLOE OU M AG", 20.0),
            ligne("433", "2026-09-14", "VIR MME BLANC CHLOE OU M ROSSI", 260.0),
            ligne("407", "2026-09-10", "VIR INST MLLE NOEL ZOE", 79.0),
            ligne("495", "2026-10-12", "VIR M OU MME LACOMBE THIBAU", 158.0),
            ligne("507", "2026-10-20", "VIR INST M PETIT OU MME MARCHA", 130.0),
            ligne("508", "2026-10-20", "VIR M PETIT OU MME MARCHAL", 20.0),
        ];
        let paiements = vec![
            // Pièce citée : même si la date diffère.
            paiement("P-1", "2026-10-15", 158.0, "Julie Lacombe", "BQ3 495 VIR M OU MME LACOMBE THIBAU"),
            // Libellé sans pièce : la ligne du 11/09 n'a plus la place, celle du 14/09 si.
            paiement("P-2", "2026-09-11", 20.0, "Chloé Blanc", "VIR INST MME BLANC CHLOE OU M AG"),
            paiement("P-3", "2026-09-11", 130.0, "Julien Rossi", "VIR INST MME BLANC CHLOE OU M AG"),
            paiement("P-4", "2026-09-14", 126.0, "Chloé Blanc", "VIR INST MME BLANC CHLOE OU M AG"),
            // Référence sans libellé : le nom du client le même jour.
            paiement("P-5", "2026-09-10", 59.0, "Zoé NOEL", "ACC-SINV-2026-01267"),
            // Trop loin de toute ligne : un autre compte bancaire.
            paiement("P-6", "2026-12-20", 158.0, "Julie Lacombe", "VIR INST M OU MME LACOMBE THIB"),
            paiement("P-7", "2026-09-10", 158.0, "Julie Lacombe", "VIR INST M OU MME LACOMBE THIB"),
            // Même jour, libellés presque identiques : le montant exact départage.
            paiement("P-8", "2026-10-20", 20.0, "Hadrien Petit", "VIR M PETIT OU MME MARCHAL"),
            // Pièce BQ3 citée, absente du relevé (virement d'un autre compte) : ni la ligne 507
            // du même payeur ni aucune autre, malgré le libellé et la date.
            paiement("P-9", "2026-10-20", 130.0, "Hadrien Petit", "BQ3 506 VIR INST M PETIT OU MME MARCHA"),
        ];
        let deja = rattacher(&releve, &paiements);
        assert_eq!(
            parts(&deja),
            [
                vec![("P-7", 158.0)],
                vec![("P-2", 20.0)],
                vec![("P-3", 130.0), ("P-4", 126.0)],
                vec![("P-5", 59.0)],
                vec![("P-1", 158.0)],
                vec![],
                vec![("P-8", 20.0)],
            ]
        );
    }

    #[test]
    fn payeurs_connus() {
        let releve = vec![
            ligne("455", "2026-09-19", "ADHESION ET FRAIS SCO ANTIA PAR", 202.0),
            ligne("545", "2026-11-02", "FRAIS DE SCOLARITE ANTIA PARADI", 182.0),
            ligne("579", "2026-11-16", "FRAIS DE SCOLARITE ANTIA", 182.0),
            ligne("509", "2026-10-20", "VIR INST MELLE PERRET SOLANGE", 124.0),
            ligne("546", "2026-11-02", "VIR INST MELLE PERRET SOLANGE", 134.0),
        ];
        let paiements = vec![
            paiement("P-1", "2026-09-19", 202.0, "Benoît Chauvin", "ADHESION ET FRAIS SCO ANTIA PAR"),
            paiement("P-2", "2026-11-02", 182.0, "Benoît Chauvin", "BQ3 545 FRAIS DE SCOLARITE ANTIA PARADI"),
            paiement("P-3", "2026-10-20", 65.0, "Solange Perret", "BQ3 509 VIR INST MELLE PERRET SOLANGE"),
            paiement("P-4", "2026-10-20", 59.0, "Arnaud Delon", "BQ3 509 VIR INST MELLE PERRET SOLANGE"),
            PaiementExistant { brouillon: true, ..paiement("P-5", "2026-11-02", 69.0, "Autre", "BQ3 546 VIR") },
        ];
        let deja = rattacher(&releve, &paiements);
        let c = carnet(&releve, &paiements, &deja);
        let vus = |m: usize| c[m].iter().map(|p| (p.client.as_str(), p.fois)).collect::<Vec<_>>();
        assert_eq!(vus(2), [("Benoît Chauvin", 2)], "deux lignes différentes");
        assert_eq!(vus(4), [("Solange Perret", 1), ("Arnaud Delon", 1)], "brouillon ignoré");
        assert!(meme_payeur(&mots("FRAIS SCOLARITE ORION"), &mots("BQ3 471 FRAIS SCOLARITE ORION")));
        assert!(!meme_payeur(&mots("VIR INST NICOLAS CHARTIER"), &mots("VIR NICOLAS MAES")), "un prénom ne suffit pas");
    }
}
