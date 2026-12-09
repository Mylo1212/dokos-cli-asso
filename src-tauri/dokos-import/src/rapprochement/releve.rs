//! Lecture d'un extrait de compte : PDF (« Extrait du compte » d'un logiciel
//! comptable, une ligne par écriture) ou tableur (colonnes Date, Libellé,
//! Débit/Crédit ou Montant).
//!
//! Ligne de PDF attendue, une fois le texte extrait :
//! `10/09/2026 BQ3 404 VIR INST M OU MME DUPONT THIB 158,00 -158,00`
//! (date, journal, pièce, libellé, montant, solde progressif). Les montants
//! ont des espaces entre les milliers (`1 440,00`) : la variation du solde
//! progressif tranche entre « 1 440,00 » et un libellé qui finirait par « 1 ».
//! Elle donne aussi le sens (débit ou crédit) de chaque ligne.

use std::path::Path;

use dokos_core::date::Date;
use dokos_core::recherche::normaliser;

use crate::lecture::{Tableau, lire_fichier};
use crate::{ErreurImport, TAILLE_MAX};

/// Écart toléré entre deux montants.
const TOLERANCE: f64 = 0.005;
/// Lignes de relevé lues au plus.
pub const MOUVEMENTS_MAX: usize = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sens {
    Debit,
    Credit,
    /// Le relevé ne permet pas de le savoir (pas de solde progressif).
    Inconnu,
}

impl Sens {
    pub fn libelle(self) -> &'static str {
        match self {
            Self::Debit => "débit",
            Self::Credit => "crédit",
            Self::Inconnu => "",
        }
    }
}

/// Ligne du relevé.
#[derive(Debug, Clone, PartialEq)]
pub struct Mouvement {
    /// Rang dans le relevé, à partir de 1.
    pub numero: usize,
    pub date: Date,
    pub journal: String,
    pub piece: String,
    pub libelle: String,
    /// Référence de l'écriture (colonne « Ref. » d'un extrait de compte), par
    /// exemple la facture réglée par une écriture du journal REC ; vide sinon.
    pub reference: String,
    /// Toujours positif ; le côté est donné par `sens`.
    pub montant: f64,
    pub sens: Sens,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Releve {
    pub mouvements: Vec<Mouvement>,
    pub avertissements: Vec<String>,
}

/// Lit le relevé d'après l'extension du fichier.
pub fn lire_releve(chemin: &Path) -> Result<Releve, ErreurImport> {
    let extension = chemin.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
    let releve = if extension == "pdf" {
        let taille =
            std::fs::metadata(chemin).map_err(|e| ErreurImport::Fichier(format!("{} : {e}", chemin.display())))?.len();
        if taille > TAILLE_MAX {
            return Err(ErreurImport::Fichier(format!("PDF trop gros (maximum {} Mo)", TAILLE_MAX >> 20)));
        }
        let octets = std::fs::read(chemin).map_err(|e| ErreurImport::Fichier(format!("{} : {e}", chemin.display())))?;
        analyser_texte(&texte_du_pdf(&octets)?)
    } else {
        releve_depuis_tableau(&lire_fichier(chemin)?)?
    };
    if releve.mouvements.is_empty() {
        return Err(ErreurImport::Fichier(
            "aucune ligne de relevé reconnue : il faut une date, un libellé et un montant par ligne".to_owned(),
        ));
    }
    Ok(releve)
}

/// Texte d'un PDF. La bibliothèque de lecture peut paniquer sur un fichier
/// abîmé : la panique devient une erreur.
pub fn texte_du_pdf(octets: &[u8]) -> Result<String, ErreurImport> {
    match std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(octets)) {
        Ok(Ok(texte)) => Ok(texte),
        Ok(Err(e)) => Err(ErreurImport::Fichier(format!("PDF illisible : {e}"))),
        Err(_) => Err(ErreurImport::Fichier("PDF illisible (structure non reconnue)".to_owned())),
    }
}

/// Lignes du relevé dans le texte extrait d'un PDF.
pub fn analyser_texte(texte: &str) -> Releve {
    let mut releve = Releve::default();
    let mut solde_precedent: Option<f64> = None;
    let mut sens_inconnu = 0;
    for ligne in texte.lines() {
        let Some(brute) = analyser_ligne(ligne, solde_precedent) else { continue };
        if brute.solde.is_some() {
            solde_precedent = brute.solde;
        }
        if brute.montant < TOLERANCE {
            continue;
        }
        if brute.sens == Sens::Inconnu {
            sens_inconnu += 1;
        }
        if releve.mouvements.len() >= MOUVEMENTS_MAX {
            releve.avertissements.push(format!("relevé tronqué à {MOUVEMENTS_MAX} lignes"));
            break;
        }
        releve.mouvements.push(Mouvement {
            numero: releve.mouvements.len() + 1,
            date: brute.date,
            journal: brute.journal,
            piece: brute.piece,
            libelle: brute.libelle,
            reference: brute.reference,
            montant: brute.montant,
            sens: brute.sens,
        });
    }
    if sens_inconnu > 0 {
        releve.avertissements.push(format!(
            "{sens_inconnu} ligne(s) du relevé sans débit ni crédit déterminable (solde progressif absent ou incohérent)"
        ));
    }
    releve
}

#[derive(Debug, Clone, PartialEq)]
struct LigneBrute {
    date: Date,
    journal: String,
    piece: String,
    libelle: String,
    reference: String,
    montant: f64,
    sens: Sens,
    solde: Option<f64>,
}

/// Journaux écrits sans numéro de pièce dans un extrait de compte : ceux des
/// règlements et des ventes exportés par l'appli (« 11/09/2026 REC Clarisse
/// DELATOUR ACC-SINV-… 142,00 -373,00 »).
const JOURNAUX_SANS_PIECE: &[&str] = &["REC", "VEN"];

/// Référence de facture en fin de libellé (« Clarisse DELATOUR ACC-SINV-2026-01 »),
/// séparée du libellé. Le PDF peut la tronquer : elle sert alors d'indice, pas d'identifiant.
fn separer_reference(libelle: &str) -> (String, String) {
    let mut jetons: Vec<&str> = libelle.split_whitespace().collect();
    match jetons.last() {
        Some(dernier) if dernier.to_uppercase().contains("SINV") && jetons.len() > 1 => {
            let reference = (*dernier).to_owned();
            jetons.pop();
            (jetons.join(" "), reference)
        }
        _ => (libelle.to_owned(), String::new()),
    }
}

/// Nombre à deux décimales (« 158,00 », « -7 796,00 » coupé en « -7 » et
/// « 796,00 ») : signe, partie entière, décimales.
fn montant_final(jeton: &str) -> Option<(bool, &str, &str)> {
    let (negatif, corps) = match jeton.strip_prefix('-') {
        Some(reste) => (true, reste),
        None => (false, jeton),
    };
    let (entier, decimales) = corps.split_once([',', '.'])?;
    let chiffres = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    (chiffres(entier) && decimales.len() == 2 && chiffres(decimales)).then_some((negatif, entier, decimales))
}

/// Tête d'un nombre à milliers séparés : un à trois chiffres, signe permis.
fn tete_de_milliers(jeton: &str) -> bool {
    let corps = jeton.strip_prefix('-').unwrap_or(jeton);
    (1..=3).contains(&corps.len()) && corps.bytes().all(|b| b.is_ascii_digit())
}

fn groupe_de_milliers(jeton: &str) -> bool {
    jeton.len() == 3 && jeton.bytes().all(|b| b.is_ascii_digit())
}

/// Valeur du nombre formé des jetons `groupes` (milliers) suivis du jeton final.
fn valeur(groupes: &[&str], final_: &str) -> Option<f64> {
    let (negatif_final, entier, decimales) = montant_final(final_)?;
    let mut negatif = negatif_final;
    let mut texte = String::new();
    for (i, g) in groupes.iter().enumerate() {
        let corps = if i == 0 {
            match g.strip_prefix('-') {
                Some(r) => {
                    negatif = true;
                    r
                }
                None => g,
            }
        } else {
            g
        };
        texte.push_str(corps);
    }
    texte.push_str(entier);
    let v: f64 = format!("{texte}.{decimales}").parse().ok()?;
    Some(if negatif { -v } else { v })
}

/// Jetons de milliers valides juste avant `fin` (exclu) : tous les nombres
/// possibles en absorbant 0, 1, 2… jetons. Renvoie (jetons absorbés, valeur).
fn lectures_possibles(jetons: &[&str], fin: usize, debut_min: usize) -> Vec<(usize, f64)> {
    let final_ = jetons[fin];
    let mut lectures = Vec::new();
    if let Some(v) = valeur(&[], final_) {
        lectures.push((0, v));
    }
    let Some((_, entier, _)) = montant_final(final_) else { return lectures };
    if entier.len() != 3 || final_.starts_with('-') {
        return lectures;
    }
    for k in 1..=4 {
        if fin < debut_min + k {
            break;
        }
        let groupes = &jetons[fin - k..fin];
        let valide = tete_de_milliers(groupes[0]) && groupes[1..].iter().all(|g| groupe_de_milliers(g));
        if !valide {
            break;
        }
        if let Some(v) = valeur(groupes, final_) {
            lectures.push((k, v));
        }
    }
    lectures
}

fn analyser_ligne(ligne: &str, solde_precedent: Option<f64>) -> Option<LigneBrute> {
    let jetons: Vec<&str> = ligne.split_whitespace().collect();
    let date: Date = jetons.first()?.parse().ok()?;
    if jetons.len() < 2 {
        return None;
    }
    // Journal et pièce, s'il y en a : « BQ3 404 », ou une pièce seule.
    let chiffres = |t: &str| !t.is_empty() && t.len() <= 12 && t.bytes().all(|b| b.is_ascii_digit());
    let code_journal = |t: &str| {
        t.len() <= 6
            && t.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            && t.chars().any(|c| c.is_ascii_uppercase())
    };
    let (journal, piece, debut_libelle) = match (jetons.get(1), jetons.get(2)) {
        (Some(j), Some(p)) if code_journal(j) && chiffres(p) && jetons.len() > 4 => {
            ((*j).to_owned(), (*p).to_owned(), 3)
        }
        (Some(p), _) if chiffres(p) && jetons.len() > 3 => (String::new(), (*p).to_owned(), 2),
        (Some(j), _) if JOURNAUX_SANS_PIECE.contains(j) && jetons.len() > 3 => ((*j).to_owned(), String::new(), 2),
        _ => (String::new(), String::new(), 1),
    };

    // Montants, par la droite : le dernier nombre est le solde s'il y en a un autre avant.
    let derniers: Vec<usize> = (debut_libelle..jetons.len()).filter(|&i| montant_final(jetons[i]).is_some()).collect();
    let i_dernier = *derniers.last()?;
    if i_dernier != jetons.len() - 1 {
        return None;
    }
    let avant = derniers.iter().rev().nth(1).copied();
    // Le solde occupe les jetons entre le montant et son dernier jeton : tous doivent être des milliers.
    let solde_et_montant = avant.and_then(|i_montant| {
        let entre = &jetons[i_montant + 1..i_dernier];
        let valide = entre.is_empty()
            || (tete_de_milliers(entre[0])
                && entre[1..].iter().all(|g| groupe_de_milliers(g))
                && montant_final(jetons[i_dernier]).is_some_and(|(_, e, _)| e.len() == 3));
        if !valide {
            return None;
        }
        let solde = valeur(entre, jetons[i_dernier])?;
        Some((i_montant, solde))
    });

    let (fin_montant, solde) = match solde_et_montant {
        Some((i, s)) => (i, Some(s)),
        None => (i_dernier, None),
    };
    let lectures = lectures_possibles(&jetons, fin_montant, debut_libelle);
    let ((absorbes, montant), sens) = match solde {
        Some(solde) => {
            let precedent = solde_precedent.unwrap_or(0.0);
            lectures
                .iter()
                .find_map(|&(k, v)| {
                    let v = v.abs();
                    if (precedent - v - solde).abs() < TOLERANCE {
                        Some(((k, v), Sens::Credit))
                    } else if (precedent + v - solde).abs() < TOLERANCE {
                        Some(((k, v), Sens::Debit))
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| (lectures.first().map_or((0, 0.0), |&(k, v)| (k, v.abs())), Sens::Inconnu))
        }
        // Sans solde : la lecture la plus longue (les milliers sont plus fréquents qu'un libellé chiffré).
        None => (lectures.last().map_or((0, 0.0), |&(k, v)| (k, v.abs())), Sens::Inconnu),
    };
    let fin_libelle = fin_montant - absorbes;
    let libelle = jetons.get(debut_libelle..fin_libelle).map(|j| j.join(" ")).unwrap_or_default();
    let (libelle, reference) = separer_reference(&libelle);
    let mot = normaliser(&libelle);
    if mot.starts_with("total") || mot.starts_with("report") || mot.starts_with("solde") {
        return Some(LigneBrute { date, journal, piece, libelle, reference, montant: 0.0, sens, solde });
    }
    Some(LigneBrute { date, journal, piece, libelle, reference, montant, sens, solde })
}

/// Relevé en tableur : la ligne d'en-têtes est la première qui a une colonne
/// « Date » et une colonne de montants (Débit, Crédit ou Montant).
pub fn releve_depuis_tableau(tableau: &Tableau) -> Result<Releve, ErreurImport> {
    let mut rangees: Vec<&[String]> = vec![tableau.entetes.as_slice()];
    rangees.extend(tableau.lignes.iter().map(|(_, l)| l.as_slice()));
    let est_une_date = |texte: &str| texte.split_whitespace().next().is_some_and(|d| d.parse::<Date>().is_ok());
    // Colonne des dates sans en-tête « Date » (extrait de compte de Cegid : sous « Compte ») :
    // la première dont une cellule des lignes suivantes est une date.
    let colonne_des_dates = |i: usize| {
        colonne(rangees[i], &["date"]).or_else(|| {
            (0..rangees[i].len()).find(|&c| rangees[i + 1..].iter().any(|r| est_une_date(&cellule(r, Some(c)))))
        })
    };
    let i_entetes = (0..rangees.len())
        .find(|&i| colonne(rangees[i], &["debit", "credit", "montant"]).is_some() && colonne_des_dates(i).is_some())
        .ok_or_else(|| {
            ErreurImport::Colonnes(
                "relevé : il faut une colonne de dates et une colonne Débit, Crédit ou Montant".to_owned(),
            )
        })?;
    let entetes = rangees[i_entetes];
    let i_date = colonne_des_dates(i_entetes).unwrap_or(0);
    let i_libelle = colonne(entetes, &["libelle", "intitule", "description", "motif", "nature"]);
    let i_piece = colonne(entetes, &["piece", "reference"]);
    let i_journal = entetes.iter().position(|e| ["jal", "journal", "code journal"].contains(&normaliser(e).as_str()));
    // « Ref. » d'un extrait de compte, « Référence » d'un grand livre quand la pièce a sa
    // propre colonne : la facture réglée par une écriture REC.
    let i_reference = entetes
        .iter()
        .position(|e| {
            let e = normaliser(e);
            ["ref", "ref interne", "refinterne"].contains(&e.trim_end_matches('.').trim())
        })
        .or_else(|| entetes.iter().position(|e| normaliser(e).trim() == "reference").filter(|&i| Some(i) != i_piece));
    let i_debit = colonne(entetes, &["debit"]);
    let i_credit = colonne(entetes, &["credit"]);
    let i_montant = colonne(entetes, &["montant"]);

    let mut releve = Releve::default();
    for rangee in rangees.iter().skip(i_entetes + 1) {
        let texte_date = cellule(rangee, Some(i_date));
        let Some(date) = texte_date.split_whitespace().next().and_then(|d| d.parse::<Date>().ok()) else { continue };
        let debit = nombre(&cellule(rangee, i_debit)).unwrap_or(0.0);
        let credit = nombre(&cellule(rangee, i_credit)).unwrap_or(0.0);
        let montant = nombre(&cellule(rangee, i_montant)).unwrap_or(0.0);
        let (montant, sens) = if credit.abs() >= TOLERANCE {
            (credit.abs(), Sens::Credit)
        } else if debit.abs() >= TOLERANCE {
            (debit.abs(), Sens::Debit)
        } else if montant <= -TOLERANCE {
            (-montant, Sens::Debit)
        } else {
            (montant, Sens::Credit)
        };
        if montant < TOLERANCE {
            continue;
        }
        if releve.mouvements.len() >= MOUVEMENTS_MAX {
            releve.avertissements.push(format!("relevé tronqué à {MOUVEMENTS_MAX} lignes"));
            break;
        }
        releve.mouvements.push(Mouvement {
            numero: releve.mouvements.len() + 1,
            date,
            journal: cellule(rangee, i_journal),
            piece: cellule(rangee, i_piece),
            libelle: cellule(rangee, i_libelle),
            reference: cellule(rangee, i_reference),
            montant,
            sens,
        });
    }
    Ok(releve)
}

/// Première colonne dont l'en-tête contient l'un des mots (casse et accents ignorés).
fn colonne(entetes: &[String], mots: &[&str]) -> Option<usize> {
    entetes.iter().position(|e| {
        let e = normaliser(e);
        mots.iter().any(|m| e.contains(m))
    })
}

fn cellule(rangee: &[String], indice: Option<usize>) -> String {
    indice.and_then(|i| rangee.get(i)).map(|v| v.trim().to_owned()).unwrap_or_default()
}

/// Nombre écrit à la française ou non : « 1 440,00 », « 1440.00 », « -59 € ».
pub fn nombre(texte: &str) -> Option<f64> {
    let net: String = texte.chars().filter(|c| !c.is_whitespace() && *c != '€').collect();
    if net.is_empty() {
        return None;
    }
    net.replace(',', ".").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Extrait anonymisé, tel que le texte sort du PDF.
    const EXTRAIT: &str = "
                                   Les Amanins
Période du 01/01/2026 au 31/12/2026 (Bilan)
Compte Jal N°pièce Libellé Ref. Débit Crédit Solde progressif

51132000 CHEQUE VACANCES A ENCAISSER
10/09/2026 BQ3 404 VIR INST M OU MME DUPONT THIB 158,00 -158,00

10/09/2026 BQ3 405 VIR INST MME DURAND CELINE 10,00 -168,00
11/09/2026 REC Céline DURAND ACC-SINV-2026-01 10,00 -158,00
14/10/2026 BQ3 498 VIR MR NADIR MARTIN 1 440,00 -1 598,00
14/10/2026 BQ3 499 FACTURE 12 999,00 -2 597,00
15/10/2026 BQ3 500 REMBOURSEMENT 7,00 -2 590,00
                                         Total 51132000 10,00 2 614,00 -2 590,00
                                   04/12/2026 23:14:16 Page : 1 / 2
";

    #[test]
    fn lignes_du_pdf() {
        let mut r = analyser_texte(EXTRAIT);
        assert_eq!(r.mouvements.len(), 6, "{:?}", r.mouvements);
        // Règlement REC : journal sans pièce, référence de facture séparée du nom.
        let rec = r.mouvements.remove(2);
        assert_eq!((rec.journal.as_str(), rec.piece.as_str()), ("REC", ""));
        assert_eq!((rec.libelle.as_str(), rec.reference.as_str()), ("Céline DURAND", "ACC-SINV-2026-01"));
        assert_eq!((rec.montant, rec.sens), (10.0, Sens::Debit));
        let m = &r.mouvements[0];
        assert_eq!((m.numero, m.date.to_string().as_str()), (1, "2026-09-10"));
        assert_eq!((m.journal.as_str(), m.piece.as_str()), ("BQ3", "404"));
        assert_eq!(m.libelle, "VIR INST M OU MME DUPONT THIB");
        assert_eq!((m.montant, m.sens), (158.0, Sens::Credit));
        assert_eq!((r.mouvements[2].montant, r.mouvements[2].libelle.as_str()), (1440.0, "VIR MR NADIR MARTIN"));
        // « FACTURE 12 999,00 » : le solde tranche, 999 et non 12 999.
        assert_eq!((r.mouvements[3].montant, r.mouvements[3].libelle.as_str()), (999.0, "FACTURE 12"));
        assert_eq!((r.mouvements[4].montant, r.mouvements[4].sens), (7.0, Sens::Debit));
        assert!(r.avertissements.is_empty(), "{:?}", r.avertissements);
    }

    #[test]
    fn montants_a_milliers() {
        assert_eq!(valeur(&["-7"], "796,00"), Some(-7796.0));
        assert_eq!(valeur(&["1", "234"], "567,89"), Some(1_234_567.89));
        assert_eq!(valeur(&[], "59,00"), Some(59.0));
        assert_eq!(montant_final("59"), None);
        assert_eq!(nombre("1 440,00 €"), Some(1440.0));
        assert_eq!(nombre("-59"), Some(-59.0));
        assert_eq!(nombre(""), None);
    }

    #[test]
    fn sans_solde_progressif() {
        let r = analyser_texte("05/10/2026 VIR MME GARCIN ANNE 1 063,00\n");
        assert_eq!(r.mouvements[0].montant, 1063.0);
        assert_eq!(r.mouvements[0].sens, Sens::Inconnu);
        assert_eq!(r.avertissements.len(), 1);
    }

    #[test]
    fn releve_en_tableur() {
        let t = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
        let tableau = Tableau {
            marque: None,
            entetes: t(&["Relevé de compte", "", "", ""]),
            lignes: vec![
                (2, t(&["Date opération", "Libellé", "Débit", "Crédit"])),
                (3, t(&["2026-10-12", "VIR GARNIER NADEGE", "", "81"])),
                (4, t(&["13/10/2026", "PRLV EDF", "45,10", ""])),
                (5, t(&["Total", "", "45,10", "81"])),
            ],
        };
        let r = releve_depuis_tableau(&tableau).expect("relevé");
        assert_eq!(r.mouvements.len(), 2);
        assert_eq!((r.mouvements[0].montant, r.mouvements[0].sens), (81.0, Sens::Credit));
        assert_eq!((r.mouvements[1].montant, r.mouvements[1].sens), (45.1, Sens::Debit));
        assert_eq!(r.mouvements[1].libelle, "PRLV EDF");
        assert!(releve_depuis_tableau(&Tableau { entetes: t(&["Nom"]), ..Tableau::default() }).is_err());
    }

    #[test]
    fn extrait_de_compte_en_tableur() {
        let t = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
        // Mise en page de l'extrait de compte de Cegid : les dates sous « Compte ».
        let tableau = Tableau {
            marque: None,
            entetes: t(&["Compte", "Jal", "N°pièce", "Libellé", "Ref.", "Débit", "Crédit", "Solde progressif"]),
            lignes: vec![
                (2, t(&["51140000", "", "", "VIREMENTS CLIENTS", "", "", "", ""])),
                (3, t(&["11/09/2026", "BQ3", "421", "VIR MLLE DELATOUR CLARISSE", "", "", "446,00", "-446,00"])),
                (4, t(&["11/09/2026", "REC", "", "Clarisse DELATOUR", "ACC-SINV-2026-01234", "142,00", "", "-304,00"])),
            ],
        };
        let r = releve_depuis_tableau(&tableau).expect("relevé");
        assert_eq!(r.mouvements.len(), 2);
        let (virement, reglement) = (&r.mouvements[0], &r.mouvements[1]);
        assert_eq!((virement.journal.as_str(), virement.piece.as_str(), virement.sens), ("BQ3", "421", Sens::Credit));
        assert_eq!((reglement.journal.as_str(), reglement.reference.as_str()), ("REC", "ACC-SINV-2026-01234"));
        assert_eq!((reglement.montant, reglement.sens), (142.0, Sens::Debit));
    }

    #[test]
    fn grand_livre_et_sa_colonne_reference() {
        let t = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
        // Export du grand livre : la facture réglée est dans « Reference », la pièce dans « Piece ».
        let tableau = Tableau {
            marque: None,
            entetes: t(&[
                "Compte",
                "Journal",
                "Date",
                "Piece",
                "Libelle",
                "RefLibelle",
                "Reference",
                "Debit",
                "Credit",
                "Solde",
            ]),
            lignes: vec![
                (2, t(&["51140000", "BQ3", "11/09/2026", "421", "VIR MLLE DELATOUR", "", "", "", "446,00", ""])),
                (3, t(&["51140000", "REC", "11/09/2026", "", "Clarisse DELATOUR", "", "ACC-SINV-1", "142,00", "", ""])),
            ],
        };
        let r = releve_depuis_tableau(&tableau).expect("relevé");
        assert_eq!((r.mouvements[0].piece.as_str(), r.mouvements[0].reference.as_str()), ("421", ""));
        assert_eq!((r.mouvements[1].journal.as_str(), r.mouvements[1].reference.as_str()), ("REC", "ACC-SINV-1"));
    }
}
