//! Règlements déjà passés en comptabilité, lus dans l'extrait de compte.
//!
//! Un extrait du compte de virements (511…) mêle deux sortes de lignes : les
//! virements reçus (journal de banque, au crédit) et les règlements de
//! factures (journal REC, au débit : « Clarisse DELATOUR ACC-SINV-… 142,00 »),
//! qui utilisent une partie d'un virement. Chaque règlement est rattaché au
//! virement qu'il utilise, pour que le rapprochement ne propose que le reste :
//!
//! 1. le paiement de Dokos qui lui correspond (même client, même montant, à
//!    [`ECART_JOURS_MAX`] jours près) : s'il est déjà rattaché à un virement,
//!    le règlement l'est aussi, sans rien compter deux fois ;
//! 2. sinon, le virement dont le libellé porte le nom du règlement, à
//!    [`ECART_JOURS_MAX`] jours près, dans la limite de ce qu'il en reste
//!    (le plus de mots du nom, puis le plus proche en date) ;
//! 3. sinon, des règlements du même jour dont la somme vaut exactement le
//!    reste d'un virement de ce jour (« Peretti 65 + Delobel 59 » pour
//!    « PERETTI 124 »).
//!
//! Un règlement sans paiement dans Dokos est noté « en comptabilité » sur le
//! virement qu'il utilise ; sa facture est écartée du rapprochement.

use super::date_courte;
use super::existants::{DejaSaisi, PaiementExistant};
use super::noms::{mots, mots_retrouves};
use super::releve::{Mouvement, Sens};

/// Journal des règlements de l'extrait (celui du grand livre exporté par l'appli).
pub const JOURNAL_REGLEMENTS: &str = "REC";
/// Écart maximal, en jours, entre un règlement et le virement qu'il utilise
/// (ou le paiement de Dokos qui lui correspond).
pub const ECART_JOURS_MAX: i64 = 7;
/// Règlements d'une même somme exacte, au plus.
const REGLEMENTS_PAR_SOMME_MAX: u32 = 4;
/// Règlements d'un même jour essayés pour une somme exacte, au plus.
const REGLEMENTS_DU_JOUR_MAX: usize = 10;
const TOLERANCE: f64 = 0.005;

/// Ligne de l'extrait qui est un règlement de facture, pas un virement reçu :
/// journal REC, ou référence de facture de vente (« ACC-SINV-… »).
pub fn est_reglement(mouvement: &Mouvement) -> bool {
    mouvement.sens != Sens::Inconnu
        && (mouvement.journal.trim().eq_ignore_ascii_case(JOURNAL_REGLEMENTS)
            || mouvement.reference.to_uppercase().contains("SINV"))
}

/// Comment le virement d'un règlement a été trouvé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rattachement {
    /// Par le paiement de Dokos correspondant, déjà rattaché à ce virement.
    PaiementDokos,
    /// Nom du règlement dans le libellé du virement.
    Nom,
    /// Somme exacte de règlements du même jour.
    Somme,
}

/// Règlement de l'extrait et ce qu'on en a tiré.
#[derive(Debug, Clone, PartialEq)]
pub struct Reglement {
    /// Indice de la ligne du règlement.
    pub mouvement: usize,
    /// Virement reçu qu'il utilise, s'il a été trouvé.
    pub ligne: Option<usize>,
    pub par: Option<Rattachement>,
    /// Paiement de Dokos qui lui correspond, s'il y en a un.
    pub paiement: Option<String>,
}

/// Le paiement de Dokos et le règlement désignent le même client : tous les
/// mots du nom du client (deux au moins s'il en a plus) dans le libellé.
fn meme_client(client: &[String], libelle: &[String]) -> bool {
    !client.is_empty() && mots_retrouves(client, libelle) >= client.len().min(2)
}

/// Rattache chaque règlement (`reglements[m]` vrai) au virement qu'il
/// utilise et ajoute à `deja` ce qui n'y était pas encore. `deja` vient des
/// paiements de Dokos, rattachés aux seuls virements.
pub fn lettrer(
    mouvements: &[Mouvement],
    reglements: &[bool],
    paiements: &[PaiementExistant],
    deja: &mut [Vec<DejaSaisi>],
) -> Vec<Reglement> {
    let est = |m: usize| reglements.get(m).copied().unwrap_or(false);
    let mut indices: Vec<usize> = (0..mouvements.len()).filter(|&m| est(m)).collect();
    indices.sort_by_key(|&m| (mouvements[m].date, m));
    let mut resultat: Vec<Reglement> =
        indices.iter().map(|&m| Reglement { mouvement: m, ligne: None, par: None, paiement: None }).collect();
    // Paiement de Dokos de chaque règlement (indice dans `paiements`).
    let mut paiement_de: Vec<Option<usize>> = vec![None; resultat.len()];
    let mut reste: Vec<f64> =
        mouvements.iter().zip(deja.iter()).map(|(m, d)| m.montant - d.iter().map(|s| s.montant).sum::<f64>()).collect();
    let mots_lignes: Vec<Vec<String>> = mouvements.iter().map(|m| mots(&m.libelle)).collect();
    // Un virement peut servir à un règlement de l'autre sens seulement.
    let candidat = |m: usize, r: &Mouvement| !est(m) && mouvements[m].sens != r.sens;

    // 1. Paiement de Dokos correspondant : le plus proche en date, chacun une fois.
    let mut utilises = vec![false; paiements.len()];
    for (k, r) in resultat.iter_mut().enumerate() {
        let mouvement = &mouvements[r.mouvement];
        let mots_r = &mots_lignes[r.mouvement];
        let trouve = paiements
            .iter()
            .enumerate()
            .filter(|&(i, p)| !utilises[i] && (p.montant - mouvement.montant).abs() < TOLERANCE)
            .filter_map(|(i, p)| {
                let ecart = p.date?.jours_jusqua(mouvement.date).abs();
                (ecart <= ECART_JOURS_MAX && meme_client(&mots(&p.nom_client), mots_r)).then_some((ecart, i))
            })
            .min();
        let Some((_, i)) = trouve else { continue };
        utilises[i] = true;
        paiement_de[k] = Some(i);
        r.paiement = Some(paiements[i].id.clone());
        let id = &paiements[i].id;
        if let Some(m) = deja.iter().position(|d| d.iter().any(|s| !s.compta && &s.paiement == id)) {
            r.ligne = Some(m);
            r.par = Some(Rattachement::PaiementDokos);
        }
    }

    let noter = |k: usize, m: usize, resultat: &[Reglement], deja: &mut [Vec<DejaSaisi>]| {
        let r = &mouvements[resultat[k].mouvement];
        let saisi = match paiement_de[k].map(|i| &paiements[i]) {
            Some(p) => DejaSaisi {
                paiement: p.id.clone(),
                montant: r.montant,
                nom_client: p.nom_client.clone(),
                brouillon: p.brouillon,
                compta: false,
            },
            None => DejaSaisi {
                paiement: format!("{} du {}", r.journal, date_courte(r.date)).trim().to_owned(),
                montant: r.montant,
                nom_client: r.libelle.clone(),
                brouillon: false,
                compta: true,
            },
        };
        deja[m].push(saisi);
    };

    // 2. Nom du règlement dans le libellé du virement.
    for k in 0..resultat.len() {
        if resultat[k].ligne.is_some() {
            continue;
        }
        let r = &mouvements[resultat[k].mouvement];
        let mots_r = &mots_lignes[resultat[k].mouvement];
        let mut meilleur: Option<((usize, i64, bool), usize)> = None;
        for m in (0..mouvements.len()).filter(|&m| candidat(m, r)) {
            if reste[m] < r.montant - TOLERANCE {
                continue;
            }
            let ecart = r.date.jours_jusqua(mouvements[m].date).abs();
            let communs = mots_retrouves(mots_r, &mots_lignes[m]);
            if ecart > ECART_JOURS_MAX || communs == 0 {
                continue;
            }
            let cle = (communs, -ecart, (reste[m] - r.montant).abs() < TOLERANCE);
            if meilleur.as_ref().is_none_or(|(c, _)| cle > *c) {
                meilleur = Some((cle, m));
            }
        }
        if let Some((_, m)) = meilleur {
            reste[m] -= r.montant;
            resultat[k].ligne = Some(m);
            resultat[k].par = Some(Rattachement::Nom);
            noter(k, m, &resultat, &mut *deja);
        }
    }

    // 3. Somme exacte de règlements du même jour pour le reste d'un virement de ce jour.
    let mut dates: Vec<_> =
        resultat.iter().filter(|r| r.ligne.is_none()).map(|r| mouvements[r.mouvement].date).collect();
    dates.dedup();
    for date in dates {
        for m in 0..mouvements.len() {
            if mouvements[m].date != date || reste[m] < TOLERANCE {
                continue;
            }
            let groupe: Vec<usize> = (0..resultat.len())
                .filter(|&k| {
                    let r = &mouvements[resultat[k].mouvement];
                    resultat[k].ligne.is_none() && r.date == date && candidat(m, r)
                })
                .take(REGLEMENTS_DU_JOUR_MAX)
                .collect();
            let Some(choix) = somme_exacte(&groupe, |k| mouvements[resultat[k].mouvement].montant, reste[m]) else {
                continue;
            };
            for k in choix {
                reste[m] -= mouvements[resultat[k].mouvement].montant;
                resultat[k].ligne = Some(m);
                resultat[k].par = Some(Rattachement::Somme);
                noter(k, m, &resultat, &mut *deja);
            }
        }
    }
    resultat
}

/// Plus petit choix (au plus [`REGLEMENTS_PAR_SOMME_MAX`] éléments) dont la somme vaut `cible`.
fn somme_exacte(elements: &[usize], montant: impl Fn(usize) -> f64, cible: f64) -> Option<Vec<usize>> {
    let n = elements.len();
    (1..(1u32 << n))
        .filter(|masque| masque.count_ones() <= REGLEMENTS_PAR_SOMME_MAX)
        .filter(|masque| {
            let somme: f64 = (0..n).filter(|i| masque & (1 << i) != 0).map(|i| montant(elements[i])).sum();
            (somme - cible).abs() < TOLERANCE
        })
        .min_by_key(|masque| (masque.count_ones(), *masque))
        .map(|masque| (0..n).filter(|i| masque & (1 << i) != 0).map(|i| elements[i]).collect())
}

#[cfg(test)]
mod tests {
    use dokos_core::date::Date;

    use super::*;
    use crate::rapprochement::existants::rattacher_hors;

    fn jour(t: &str) -> Date {
        t.parse().expect("date")
    }

    fn virement(piece: &str, date: &str, libelle: &str, montant: f64) -> Mouvement {
        Mouvement {
            numero: 0,
            date: jour(date),
            journal: "BQ3".into(),
            piece: piece.into(),
            libelle: libelle.into(),
            reference: String::new(),
            montant,
            sens: Sens::Credit,
        }
    }

    fn reglement(date: &str, nom: &str, facture: &str, montant: f64) -> Mouvement {
        Mouvement {
            numero: 0,
            date: jour(date),
            journal: "REC".into(),
            piece: String::new(),
            libelle: nom.into(),
            reference: facture.into(),
            montant,
            sens: Sens::Debit,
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

    fn lettrer_tout(mouvements: &[Mouvement], paiements: &[PaiementExistant]) -> (Vec<Reglement>, Vec<Vec<DejaSaisi>>) {
        let masque: Vec<bool> = mouvements.iter().map(est_reglement).collect();
        let mut deja = rattacher_hors(mouvements, paiements, &masque);
        let r = lettrer(mouvements, &masque, paiements, &mut deja);
        (r, deja)
    }

    fn utilise(deja: &[Vec<DejaSaisi>], m: usize) -> f64 {
        deja[m].iter().map(|s| s.montant).sum()
    }

    #[test]
    fn reconnaissance_des_reglements() {
        assert!(est_reglement(&reglement("2026-09-11", "Clarisse DELATOUR", "", 142.0)));
        assert!(est_reglement(&Mouvement {
            journal: "OD".into(),
            ..reglement("2026-09-11", "X", "ACC-SINV-2026-00012", 1.0)
        }));
        assert!(!est_reglement(&virement("421", "2026-09-11", "VIR MLLE DELATOUR CLARISSE", 446.0)));
        let mut inconnu = reglement("2026-09-11", "X", "", 1.0);
        inconnu.sens = Sens::Inconnu;
        assert!(!est_reglement(&inconnu));
    }

    #[test]
    fn reglements_sans_paiement_dans_dokos() {
        let mouvements = vec![
            virement("421", "2026-09-11", "VIR MLLE DELATOUR CLARISSE", 446.0),
            reglement("2026-09-11", "Clarisse DELATOUR", "ACC-SINV-2026-00101", 142.0),
            reglement("2026-09-11", "Clarisse DELATOUR", "ACC-SINV-2026-00102", 162.0),
            reglement("2026-09-11", "Julian Agostini", "ACC-SINV-2026-00103", 130.0),
            virement("433", "2026-09-14", "VIR MME TEIL CHLOE OU M AGOS", 260.0),
            reglement("2026-09-15", "Chloé TEIL", "ACC-SINV-2026-00104", 126.0),
            virement("509", "2026-10-20", "VIR INST MELLE PERETTI SOLANGE", 124.0),
            reglement("2026-10-20", "Solange Peretti", "ACC-SINV-2026-00105", 65.0),
            reglement("2026-10-20", "Arnaud DELOBEL", "ACC-SINV-2026-00106", 59.0),
            reglement("2026-10-20", "Lydia Riahi", "ACC-SINV-2026-00107", 142.0),
        ];
        let (r, deja) = lettrer_tout(&mouvements, &[]);
        let ligne = |m: usize| r.iter().find(|x| x.mouvement == m).and_then(|x| x.ligne);
        assert_eq!((ligne(1), ligne(2)), (Some(0), Some(0)));
        assert_eq!(utilise(&deja, 0), 304.0, "reste 142 € sur le virement DELATOUR");
        assert_eq!(ligne(3), Some(4), "AGOS(TINI), trois jours après");
        assert_eq!(ligne(5), Some(4));
        assert_eq!(utilise(&deja, 4), 256.0);
        assert_eq!(ligne(7), Some(6), "nom");
        let delobel = r.iter().find(|x| x.mouvement == 8).expect("Delobel");
        assert_eq!((delobel.ligne, delobel.par), (Some(6), Some(Rattachement::Somme)), "somme exacte du jour");
        assert_eq!(ligne(9), None, "aucun virement pour Lydia Riahi");
        assert!(deja[0].iter().all(|s| s.compta && s.paiement == "REC du 11/09/2026"));
        assert!(r.iter().all(|x| x.paiement.is_none()));
    }

    #[test]
    fn paiement_de_dokos_compte_une_fois() {
        let mouvements = vec![
            virement("424", "2026-09-11", "VIR INST M CAMILLE BOKHOBZA", 69.0),
            reglement("2026-09-11", "Camille BOKHOBZA", "ACC-SINV-2026-00110", 59.0),
            virement("508", "2026-10-20", "VIR M PETERS OU MME MARCHAL", 20.0),
            reglement("2026-10-20", "Arnaud DELOBEL", "ACC-SINV-2026-00111", 20.0),
        ];
        let paiements = [
            // Rattaché au virement par sa référence : le règlement le retrouve.
            paiement("ACC-PAY-1", "2026-09-11", 59.0, "Camille BOKHOBZA", "BQ3 424 VIR INST M CAMILLE BOKHOBZA"),
            // Dans Dokos, mais rattaché à aucun virement : le règlement le place.
            paiement("ACC-PAY-2", "2026-10-21", 20.0, "Arnaud DELOBEL", ""),
        ];
        let (r, deja) = lettrer_tout(&mouvements, &paiements);
        assert_eq!(r[0].paiement.as_deref(), Some("ACC-PAY-1"));
        assert_eq!((r[0].ligne, r[0].par), (Some(0), Some(Rattachement::PaiementDokos)));
        assert_eq!(utilise(&deja, 0), 59.0, "pas de double compte");
        assert_eq!(r[1].paiement.as_deref(), Some("ACC-PAY-2"));
        assert_eq!((r[1].ligne, r[1].par), (Some(2), Some(Rattachement::Somme)));
        assert_eq!(deja[2][0].paiement, "ACC-PAY-2");
        assert!(!deja[2][0].compta);
        assert!(deja[1].is_empty() && deja[3].is_empty(), "rien sur les lignes de règlement");
    }

    #[test]
    fn plus_de_mots_du_nom_puis_plus_proche() {
        let mouvements = vec![
            virement("555", "2026-11-03", "VIR M. SWAN BENOIT", 91.0),
            virement("568", "2026-11-10", "VIR INST M BENOIT MESTRALLET", 91.0),
            reglement("2026-11-10", "Benoit Mestrallet", "ACC-SINV-2026-00120", 91.0),
        ];
        let (r, _) = lettrer_tout(&mouvements, &[]);
        assert_eq!(r[0].ligne, Some(1));
    }
}
