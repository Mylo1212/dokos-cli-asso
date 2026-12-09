//! Contrôle Dokos / comptabilité, avant le rapprochement.
//!
//! L'export du grand livre d'un compte de virements (colonnes Compte,
//! Journal, Date, Pièce, Libellé, Référence, Débit, Crédit) contient les
//! virements de la banque (journal BQ…, au crédit) et les règlements de
//! factures passés en comptabilité (journal REC, au débit, référence = la
//! facture). Ils sont confrontés à Dokos et au relevé :
//! - chaque règlement de la comptabilité a son paiement dans Dokos (même
//!   montant, même client, à quelques jours près ; un paiement de Dokos peut
//!   régler plusieurs factures du même jour) ;
//! - chaque paiement validé de Dokos sur le même compte, dans la période du
//!   grand livre, est passé en comptabilité ;
//! - chaque virement du grand livre est dans le relevé, au même montant et à
//!   la même date.
//!
//! Rien n'est corrigé : ce sont des constats, à regarder avant d'importer.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use dokos_core::date::Date;
use dokos_core::recherche::normaliser;

use super::existants::{self, PaiementExistant};
use super::factures::FactureARapprocher;
use super::noms::{mots, mots_retrouves};
use super::releve::{Mouvement, nombre};
use super::{date_courte, euros};
use crate::ErreurImport;
use crate::lecture::{Tableau, lire_fichier};

const TOLERANCE: f64 = 0.005;
/// Écart admis, en jours, entre un règlement de la comptabilité et le paiement de Dokos.
const ECART_JOURS: i64 = 3;

/// Règlement d'une facture passé en comptabilité (journal REC).
#[derive(Debug, Clone, PartialEq)]
pub struct ReglementCompta {
    pub date: Date,
    pub client: String,
    /// Facture réglée (colonne Référence).
    pub facture: String,
    pub montant: f64,
}

/// Virement de la banque inscrit au grand livre.
#[derive(Debug, Clone, PartialEq)]
pub struct VirementCompta {
    pub date: Date,
    pub journal: String,
    pub piece: String,
    pub libelle: String,
    pub montant: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct GrandLivre {
    /// Numéros de compte présents (« 51140000 »).
    pub comptes: BTreeSet<String>,
    pub reglements: Vec<ReglementCompta>,
    pub virements: Vec<VirementCompta>,
    pub avertissements: Vec<String>,
}

impl GrandLivre {
    /// Première et dernière date du grand livre.
    pub fn periode(&self) -> Option<(Date, Date)> {
        let dates = self.reglements.iter().map(|r| r.date).chain(self.virements.iter().map(|v| v.date));
        let (min, max) = dates.fold((None, None), |(min, max): (Option<Date>, Option<Date>), d| {
            (Some(min.map_or(d, |m| m.min(d))), Some(max.map_or(d, |m| m.max(d))))
        });
        min.zip(max)
    }
}

pub fn lire_grand_livre(chemin: &Path) -> Result<GrandLivre, ErreurImport> {
    depuis_tableau(&lire_fichier(chemin)?)
}

pub fn depuis_tableau(tableau: &Tableau) -> Result<GrandLivre, ErreurImport> {
    let mut rangees: Vec<&[String]> = vec![tableau.entetes.as_slice()];
    rangees.extend(tableau.lignes.iter().map(|(_, l)| l.as_slice()));
    let exacte = |r: &[String], noms: &[&str]| r.iter().position(|e| noms.contains(&normaliser(e).as_str()));
    let i_entetes = rangees
        .iter()
        .position(|r| exacte(r, &["journal", "jal"]).is_some() && exacte(r, &["date"]).is_some())
        .ok_or_else(|| {
            ErreurImport::Colonnes(
                "grand livre : il faut au moins les colonnes Journal, Date, Débit et Crédit (export du grand livre)"
                    .to_owned(),
            )
        })?;
    let e = rangees[i_entetes];
    let i_compte = exacte(e, &["compte", "numero de compte"]);
    let i_journal = exacte(e, &["journal", "jal"]);
    let i_date = exacte(e, &["date"]);
    let i_piece = exacte(e, &["piece", "n piece", "numero de piece"]);
    let i_libelle = exacte(e, &["libelle", "libelle ecriture"]);
    let i_reference = exacte(e, &["reference", "ref", "ref."]);
    let i_debit = exacte(e, &["debit"]);
    let i_credit = exacte(e, &["credit"]);
    if i_debit.is_none() || i_credit.is_none() {
        return Err(ErreurImport::Colonnes("grand livre : colonnes Débit et Crédit introuvables".to_owned()));
    }
    let cellule =
        |r: &[String], i: Option<usize>| i.and_then(|i| r.get(i)).map(|t| t.trim().to_owned()).unwrap_or_default();

    let mut gl = GrandLivre::default();
    let mut ignorees = 0;
    for rangee in rangees.iter().skip(i_entetes + 1) {
        let Some(date) = cellule(rangee, i_date).split_whitespace().next().and_then(|d| d.parse::<Date>().ok()) else {
            continue;
        };
        let compte = cellule(rangee, i_compte);
        if !compte.is_empty() {
            gl.comptes.insert(compte);
        }
        let journal = cellule(rangee, i_journal).to_uppercase();
        let debit = nombre(&cellule(rangee, i_debit)).unwrap_or(0.0);
        let credit = nombre(&cellule(rangee, i_credit)).unwrap_or(0.0);
        if journal == "REC" && debit > TOLERANCE {
            gl.reglements.push(ReglementCompta {
                date,
                client: cellule(rangee, i_libelle),
                facture: cellule(rangee, i_reference),
                montant: debit,
            });
        } else if journal.starts_with("BQ") && credit > TOLERANCE {
            gl.virements.push(VirementCompta {
                date,
                journal,
                piece: cellule(rangee, i_piece),
                libelle: cellule(rangee, i_libelle),
                montant: credit,
            });
        } else {
            ignorees += 1;
        }
    }
    if ignorees > 0 {
        gl.avertissements.push(format!(
            "grand livre : {ignorees} écriture(s) ni virement de banque au crédit ni règlement REC au débit, ignorée(s)"
        ));
    }
    if gl.reglements.is_empty() && gl.virements.is_empty() {
        return Err(ErreurImport::Colonnes(
            "grand livre : aucune écriture de banque (BQ) ni de règlement (REC) reconnue".to_owned(),
        ));
    }
    Ok(gl)
}

/// Nature d'un constat, dans l'ordre où ils sont montrés.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GenreConstat {
    /// Règlement de la comptabilité sans paiement dans Dokos.
    AbsentDeDokos,
    /// Règlement de la comptabilité dont le paiement de Dokos est encore en brouillon.
    Brouillon,
    /// Paiement validé de Dokos qui n'est pas passé en comptabilité.
    AbsentDeLaCompta,
    /// Virement du grand livre différent de la ligne du relevé (montant, date).
    Different,
    /// Virement du grand livre absent du relevé.
    HorsReleve,
}

impl GenreConstat {
    pub fn libelle(self) -> &'static str {
        match self {
            Self::AbsentDeDokos => "en comptabilité, absent de Dokos",
            Self::Brouillon => "en comptabilité, brouillon dans Dokos",
            Self::AbsentDeLaCompta => "dans Dokos, absent de la comptabilité",
            Self::Different => "virement différent du relevé",
            Self::HorsReleve => "virement absent du relevé",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Constat {
    pub genre: GenreConstat,
    pub date: Option<Date>,
    pub texte: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ControleCompta {
    pub comptes: Vec<String>,
    pub du: Option<Date>,
    pub au: Option<Date>,
    pub virements: usize,
    pub reglements: usize,
    /// Règlements de la comptabilité retrouvés dans Dokos (paiement validé).
    pub concordants: usize,
    /// Paiements de Dokos sur un virement que la comptabilité range dans un
    /// autre compte que celui du grand livre : non contrôlés ici.
    pub autre_compte: usize,
    pub constats: Vec<Constat>,
    /// Règlements « en comptabilité, absent de Dokos », dans l'ordre des constats.
    pub absents: Vec<ReglementCompta>,
    pub avertissements: Vec<String>,
}

impl ControleCompta {
    pub fn nombre(&self, genre: GenreConstat) -> usize {
        self.constats.iter().filter(|c| c.genre == genre).count()
    }
}

/// Même client : un mot du nom se retrouve de part et d'autre (casse et accents ignorés).
fn meme_client(a: &str, b: &str) -> bool {
    mots_retrouves(&mots(a), &mots(b)) > 0
}

/// Numéro de compte en tête d'un compte de Dokos (« 51140000 - VIREMENTS CLIENTS - ALA »).
fn numero_de_compte(compte: &str) -> &str {
    compte.split([' ', '-']).next().unwrap_or_default()
}

pub fn controler(
    gl: &GrandLivre,
    paiements: &[PaiementExistant],
    mouvements: &[Mouvement],
    factures: &[FactureARapprocher],
) -> ControleCompta {
    let periode = gl.periode();
    let mut controle = ControleCompta {
        comptes: gl.comptes.iter().cloned().collect(),
        du: periode.map(|p| p.0),
        au: periode.map(|p| p.1),
        virements: gl.virements.len(),
        reglements: gl.reglements.len(),
        avertissements: gl.avertissements.clone(),
        ..ControleCompta::default()
    };
    let ecart = |a: Option<Date>, b: Date| a.map_or(0, |a| a.jours_jusqua(b).abs());

    // 1. Règlements de la comptabilité face aux paiements de Dokos : un à un, puis
    //    groupés par client et par jour (un paiement de Dokos pour plusieurs factures).
    let mut pris = vec![false; paiements.len()];
    let mut jumeau: Vec<Option<usize>> = vec![None; gl.reglements.len()];
    let mut ordre: Vec<usize> = (0..gl.reglements.len()).collect();
    ordre.sort_by_key(|&i| (gl.reglements[i].date, i));
    for &i in &ordre {
        let r = &gl.reglements[i];
        jumeau[i] = (0..paiements.len())
            .filter(|&j| !pris[j] && (paiements[j].montant - r.montant).abs() < TOLERANCE)
            .filter(|&j| {
                ecart(paiements[j].date, r.date) <= ECART_JOURS && meme_client(&r.client, &paiements[j].nom_client)
            })
            .min_by_key(|&j| (ecart(paiements[j].date, r.date), paiements[j].brouillon, j));
        if let Some(j) = jumeau[i] {
            pris[j] = true;
        }
    }
    let mut groupes: BTreeMap<(Date, String), Vec<usize>> = BTreeMap::new();
    for &i in ordre.iter().filter(|&&i| jumeau[i].is_none()) {
        let r = &gl.reglements[i];
        groupes.entry((r.date, normaliser(&r.client))).or_default().push(i);
    }
    for ((date, _), membres) in groupes.into_iter().filter(|(_, m)| m.len() > 1) {
        let total: f64 = membres.iter().map(|&i| gl.reglements[i].montant).sum();
        let client = &gl.reglements[membres[0]].client;
        let trouve = (0..paiements.len())
            .filter(|&j| !pris[j] && (paiements[j].montant - total).abs() < TOLERANCE)
            .filter(|&j| ecart(paiements[j].date, date) <= ECART_JOURS && meme_client(client, &paiements[j].nom_client))
            .min_by_key(|&j| (ecart(paiements[j].date, date), j));
        if let Some(j) = trouve {
            pris[j] = true;
            for i in membres {
                jumeau[i] = Some(j);
            }
        }
    }
    for &i in &ordre {
        let r = &gl.reglements[i];
        let quoi = format!("REC du {} — {} — {} — {}", date_courte(r.date), r.client, r.facture, euros(r.montant));
        match jumeau[i] {
            Some(j) if paiements[j].brouillon => controle.constats.push(Constat {
                genre: GenreConstat::Brouillon,
                date: Some(r.date),
                texte: format!("{quoi} : le paiement {} est encore en brouillon dans Dokos", paiements[j].id),
            }),
            Some(_) => controle.concordants += 1,
            None => {
                let due = factures
                    .iter()
                    .find(|f| !r.facture.is_empty() && f.id == r.facture)
                    .map(|f| format!(" ; la facture est encore due dans Dokos (reste {})", euros(f.reste_du)))
                    .unwrap_or_default();
                controle.constats.push(Constat {
                    genre: GenreConstat::AbsentDeDokos,
                    date: Some(r.date),
                    texte: format!("{quoi} : aucun paiement de ce montant pour ce client dans Dokos{due}"),
                });
                controle.absents.push(r.clone());
            }
        }
    }

    // 2. Paiements validés de Dokos, sur un compte du grand livre et dans sa période, sans règlement REC.
    //    Un paiement dont le virement (pièce citée, ou ligne du relevé) n'est pas au grand livre,
    //    ou qu'aucune ligne n'explique, est rangé par la comptabilité dans un autre compte : il
    //    n'est pas contrôlé ici.
    let pieces_du_grand_livre: BTreeSet<&str> = gl.virements.iter().map(|v| v.piece.as_str()).collect();
    let journaux_du_grand_livre: BTreeSet<String> = gl.virements.iter().map(|v| v.journal.to_lowercase()).collect();
    // Pièce citée dans la référence du paiement (« BQ3 538 … »), d'un journal du grand livre.
    let piece_citee = |p: &PaiementExistant| {
        existants::piece_citee(&p.reference)
            .filter(|(journal, _)| journaux_du_grand_livre.contains(journal))
            .map(|(_, piece)| piece)
    };
    let mut piece_du_paiement: BTreeMap<&str, &str> = BTreeMap::new();
    let rattaches = existants::rattacher(mouvements, paiements);
    for (m, utilises) in rattaches.iter().enumerate() {
        for s in utilises {
            piece_du_paiement.insert(s.paiement.as_str(), mouvements[m].piece.as_str());
        }
    }
    if let Some((du, au)) = periode
        && !gl.comptes.is_empty()
    {
        for (j, p) in paiements.iter().enumerate() {
            let dans_la_periode = p.date.is_some_and(|d| du <= d && d <= au);
            let meme_compte = gl.comptes.contains(numero_de_compte(&p.compte));
            if pris[j] || p.brouillon || !dans_la_periode || !meme_compte {
                continue;
            }
            // Pièce citée absente du grand livre, ou paiement qu'aucune ligne n'explique : son
            // virement est ailleurs (le grand livre est le relevé du rapprochement).
            let ailleurs = match piece_citee(p) {
                Some(piece) => !pieces_du_grand_livre.contains(piece.as_str()),
                None => piece_du_paiement.get(p.id.as_str()).is_none_or(|piece| !pieces_du_grand_livre.contains(piece)),
            };
            if ailleurs {
                controle.autre_compte += 1;
                continue;
            }
            controle.constats.push(Constat {
                genre: GenreConstat::AbsentDeLaCompta,
                date: p.date,
                texte: format!(
                    "{} du {} — {} — {}{} : validé dans Dokos, pas de règlement REC au grand livre",
                    p.id,
                    p.date.map(date_courte).unwrap_or_default(),
                    p.nom_client,
                    euros(p.montant),
                    if p.reference.is_empty() { String::new() } else { format!(" (réf. {})", p.reference) }
                ),
            });
        }
    }

    // 3. Virements du grand livre face au relevé (même pièce).
    for v in &gl.virements {
        let quoi =
            format!("{} {} du {} — {} — {}", v.journal, v.piece, date_courte(v.date), v.libelle, euros(v.montant));
        let ligne = mouvements.iter().find(|m| {
            !v.piece.is_empty()
                && m.piece == v.piece
                && (m.journal.is_empty() || m.journal.eq_ignore_ascii_case(&v.journal))
        });
        match ligne {
            None => controle.constats.push(Constat {
                genre: GenreConstat::HorsReleve,
                date: Some(v.date),
                texte: format!("{quoi} : dans le grand livre, absent du relevé"),
            }),
            Some(m) if (m.montant - v.montant).abs() > TOLERANCE || m.date != v.date => {
                controle.constats.push(Constat {
                    genre: GenreConstat::Different,
                    date: Some(v.date),
                    texte: format!("{quoi} : le relevé indique {} le {}", euros(m.montant), date_courte(m.date)),
                });
            }
            Some(_) => {}
        }
    }
    if controle.autre_compte > 0 {
        controle.avertissements.push(format!(
            "{} paiement(s) de Dokos portent sur des virements que la comptabilité range dans un autre compte que {} : non contrôlés ici",
            controle.autre_compte,
            gl.comptes.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    controle.constats.sort_by_key(|a| (a.genre, a.date));
    controle
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lecture::lire_csv;
    use crate::rapprochement::releve::Sens;

    fn jour(t: &str) -> Date {
        t.parse().expect("date")
    }

    /// Extrait du grand livre réel (anonymisé), au format de l'export CSV.
    const EXPORT: &str = "Compte;Journal;Date;Piece;Libelle;RefLibelle;Reference;Debit;Credit;Solde
51140000;REC;11/09/2026;;Clara FONTANEL;VIREMENTS CLIENTS;ACC-SINV-1;142;0;142
51140000;REC;11/09/2026;;Clara FONTANEL;VIREMENTS CLIENTS;ACC-SINV-2;162;0;304
51140000;BQ3;11/09/2026;421;VIR MLLE FONTANEL CLARA;VIREMENTS CLIENTS;;0;446;-142
51140000;REC;15/09/2026;;Yves BRASSAC;VIREMENTS CLIENTS;ACC-SINV-3;126;0;-16
51140000;REC;20/10/2026;;Jeanne DUVERNOY;VIREMENTS CLIENTS;ACC-SINV-4;65;0;49
51140000;BQ3;23/09/2026;460;VIR INST SARL EXEMPLE;VIREMENTS CLIENTS;;0;5000;-4951
51140000;BQ3;14/09/2026;433;VIR MME BRASSAC;VIREMENTS CLIENTS;;0;260;-5211
";

    fn paiement(id: &str, date: &str, montant: f64, client: &str, brouillon: bool) -> PaiementExistant {
        PaiementExistant {
            id: id.into(),
            date: Some(jour(date)),
            montant,
            client: client.into(),
            nom_client: client.into(),
            reference: String::new(),
            brouillon,
            compte: "51140000 - VIREMENTS CLIENTS - ALA".into(),
        }
    }

    fn ligne(piece: &str, date: &str, montant: f64) -> Mouvement {
        Mouvement {
            numero: 1,
            date: jour(date),
            journal: "BQ3".into(),
            piece: piece.into(),
            libelle: String::new(),
            reference: String::new(),
            montant,
            sens: Sens::Credit,
        }
    }

    #[test]
    fn lecture_de_l_export() {
        let gl = depuis_tableau(&lire_csv(EXPORT).expect("csv")).expect("grand livre");
        assert_eq!(gl.comptes.iter().collect::<Vec<_>>(), ["51140000"]);
        assert_eq!((gl.reglements.len(), gl.virements.len()), (4, 3));
        assert_eq!(gl.reglements[1].facture, "ACC-SINV-2");
        assert_eq!((gl.virements[0].piece.as_str(), gl.virements[0].montant), ("421", 446.0));
        assert_eq!(gl.periode(), Some((jour("2026-09-11"), jour("2026-10-20"))));
    }

    #[test]
    fn constats() {
        let gl = depuis_tableau(&lire_csv(EXPORT).expect("csv")).expect("grand livre");
        let paiements = [
            // Un paiement de Dokos pour les deux factures du 11/09.
            paiement("P-1", "2026-09-11", 304.0, "Clara Fontanel", false),
            // Un jour d'écart : retrouvé.
            paiement("P-2", "2026-09-14", 126.0, "Yves Brassac", false),
            // En brouillon dans Dokos.
            paiement("P-3", "2026-10-20", 65.0, "Jeanne Duvernoy", true),
            // Validé dans Dokos sur un virement du grand livre, absent de la comptabilité.
            PaiementExistant {
                reference: "BQ3 433 VIR MME BRASSAC".into(),
                ..paiement("P-4", "2026-09-14", 50.0, "Paul Roux", false)
            },
            // Aucune ligne du grand livre ne l'explique : son virement est dans un autre compte.
            paiement("P-8", "2026-10-01", 59.0, "Paul Roux", false),
            // Hors de la période du grand livre : pas un constat.
            paiement("P-5", "2026-12-01", 59.0, "Paul Roux", false),
            // Son virement (pièce 471) est rangé dans un autre compte par la comptabilité.
            PaiementExistant {
                reference: "BQ3 471 FRAIS SCOLARITE".into(),
                ..paiement("P-6", "2026-10-01", 75.0, "Mora", false)
            },
            // Pièce 538 citée, ni au grand livre ni au relevé (le grand livre sert de relevé) :
            // virement d'un autre compte, pas un constat.
            PaiementExistant {
                reference: "BQ3 538 VIR INST AXEL".into(),
                ..paiement("P-7", "2026-10-02", 292.0, "Axel", false)
            },
        ];
        let mouvements =
            [ligne("421", "2026-09-11", 446.0), ligne("433", "2026-09-14", 250.0), ligne("471", "2026-10-01", 75.0)];
        let factures = [FactureARapprocher {
            id: "ACC-SINV-9".into(),
            client: "X".into(),
            nom_client: "X".into(),
            date: None,
            reste_du: 1.0,
        }];
        let c = controler(&gl, &paiements, &mouvements, &factures);
        assert_eq!(c.concordants, 3);
        assert_eq!(c.autre_compte, 3);
        assert!(c.avertissements.iter().any(|t| t.starts_with("3 paiement(s) de Dokos portent sur des virements")));
        let genres: Vec<GenreConstat> = c.constats.iter().map(|c| c.genre).collect();
        assert_eq!(
            genres,
            [
                GenreConstat::Brouillon,
                GenreConstat::AbsentDeLaCompta,
                GenreConstat::Different,
                GenreConstat::HorsReleve
            ]
        );
        assert!(c.constats[0].texte.contains("P-3 est encore en brouillon"), "{}", c.constats[0].texte);
        assert!(c.constats[1].texte.starts_with("P-4 du 14/09/2026 — Paul Roux — 50,00 €"), "{}", c.constats[1].texte);
        assert!(c.constats[2].texte.contains("le relevé indique 250,00 €"), "{}", c.constats[2].texte);
        assert!(c.constats[3].texte.starts_with("BQ3 460 du 23/09/2026"), "{}", c.constats[3].texte);
    }

    #[test]
    fn reglement_absent_de_dokos_et_facture_encore_due() {
        let gl = depuis_tableau(&lire_csv(EXPORT).expect("csv")).expect("grand livre");
        let factures = [FactureARapprocher {
            id: "ACC-SINV-3".into(),
            client: "C-3".into(),
            nom_client: "Yves BRASSAC".into(),
            date: None,
            reste_du: 126.0,
        }];
        let c = controler(&gl, &[], &[], &factures);
        assert_eq!(c.nombre(GenreConstat::AbsentDeDokos), 4);
        assert!(c.constats.iter().any(|c| c.texte.contains("ACC-SINV-3") && c.texte.contains("encore due dans Dokos")));
        assert_eq!(c.nombre(GenreConstat::HorsReleve), 3);
    }
}
