//! Rapprochement guidé par le suivi de scolarité, pour un mois donné.
//!
//! Règles déterministes (éprouvées sur un mois réel : aucune erreur cachée) :
//! 1. chaque virement est rattaché à la famille dont un nom de parent (ou le
//!    prénom d'un enfant) figure dans le libellé ;
//! 2. dans chaque famille, les montants notés dans le suivi sont associés aux
//!    virements de la même date dont les sommes tombent juste (sinon, un seul
//!    virement ce jour-là : paiement groupé), puis à ceux d'au plus
//!    [`TOLERANCE_JOURS`] d'écart ;
//! 3. chaque facture est rattachée à un parent ; le montant du mois choisi
//!    règle d'abord la facture du parent qui a payé, puis celle de l'autre
//!    parent s'il n'a rien payé lui-même.
//!
//! Ce qui ne colle pas est **signalé** (virements de la famille absents du
//! suivi, mois noté sans virement, facture sans famille) : la facture est
//! alors à vérifier, avec la proposition s'il y en a une.

use std::collections::BTreeSet;

use dokos_core::date::Date;
use dokos_core::recherche::normaliser;

use super::factures::FactureARapprocher;
use super::noms::{mot_correspond, mots};
use super::releve::Mouvement;
use super::suivi::{Famille, MontantSuivi};
use super::{date_courte, de, euros, nom_du_mois};

/// Écart admis, en jours, entre la date notée dans le suivi et celle du relevé.
pub const TOLERANCE_JOURS: i64 = 5;
/// Virements d'une même date essayés dans tous les ordres, au plus.
const VIREMENTS_PAR_DATE_MAX: usize = 6;
const TOLERANCE: f64 = 0.005;

/// Virement retenu pour un montant du suivi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lien {
    /// Indice du mouvement.
    pub mouvement: usize,
    /// Retenu sans que les montants tombent juste (paiement groupé de plusieurs mois).
    pub approx: bool,
}

/// Part d'un virement proposée pour une facture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Proposition {
    pub mouvement: usize,
    pub montant: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResultatSuivi {
    /// Famille reconnue dans le libellé de chaque mouvement.
    pub familles_mouvements: Vec<Option<usize>>,
    /// Famille et parent de chaque facture.
    pub familles_factures: Vec<Option<(usize, usize)>>,
    /// Par famille, le virement de chaque montant du suivi (ordre de [`Famille::montants`]).
    pub liens: Vec<Vec<Option<Lien>>>,
    /// Par facture.
    pub propositions: Vec<Option<Proposition>>,
    /// Par facture : ce qui empêche d'être sûr.
    pub raisons: Vec<Vec<String>>,
}

/// `actifs` : mouvements à considérer (les encaissements).
pub fn rapprocher(
    mouvements: &[Mouvement],
    actifs: &[bool],
    factures: &[FactureARapprocher],
    familles: &[Famille],
    mois: u8,
) -> ResultatSuivi {
    let familles_mouvements: Vec<Option<usize>> =
        mouvements
            .iter()
            .enumerate()
            .map(|(m, mv)| {
                if actifs.get(m).copied().unwrap_or(false) { famille_du_virement(&mv.libelle, familles) } else { None }
            })
            .collect();
    let virements: Vec<Vec<usize>> = (0..familles.len())
        .map(|fi| (0..mouvements.len()).filter(|&m| familles_mouvements[m] == Some(fi)).collect())
        .collect();
    let liens: Vec<Vec<Option<Lien>>> =
        familles.iter().zip(&virements).map(|(f, v)| associer(f, v, mouvements)).collect();
    let familles_factures: Vec<Option<(usize, usize)>> =
        factures.iter().map(|fa| rattacher(&fa.nom_client, familles)).collect();

    let mut propositions = vec![None; factures.len()];
    let mut raisons = vec![Vec::new(); factures.len()];
    for (fi, famille) in familles.iter().enumerate() {
        let parent_de = |fa: usize| familles_factures[fa].filter(|&(g, _)| g == fi).map(|(_, p)| p);
        let de_la_famille: Vec<usize> = (0..factures.len()).filter(|&fa| parent_de(fa).is_some()).collect();
        if de_la_famille.is_empty() {
            continue;
        }
        let du_mois: Vec<usize> = (0..famille.montants.len()).filter(|&i| famille.montants[i].mois == mois).collect();
        let payeurs: BTreeSet<usize> = du_mois.iter().map(|&i| famille.montants[i].parent).collect();
        for &i in &du_mois {
            let Some(lien) = liens[fi][i] else { continue };
            let s = &famille.montants[i];
            let v = &mouvements[lien.mouvement];
            let mut reste = if lien.approx { v.montant } else { s.montant.min(v.montant) };
            // D'abord la facture du parent qui a payé, puis celle de l'autre parent s'il n'a rien payé.
            let cibles = de_la_famille
                .iter()
                .filter(|&&fa| parent_de(fa) == Some(s.parent))
                .chain(de_la_famille.iter().filter(|&&fa| parent_de(fa).is_some_and(|p| !payeurs.contains(&p))));
            for &fa in cibles {
                if propositions[fa].is_some() || reste <= TOLERANCE {
                    continue;
                }
                let part = arrondi(factures[fa].reste_du.min(reste));
                reste -= part;
                propositions[fa] = Some(Proposition { mouvement: lien.mouvement, montant: part });
            }
        }
        let expliques: BTreeSet<usize> = liens[fi].iter().flatten().map(|l| l.mouvement).collect();
        let orphelins: Vec<String> = virements[fi]
            .iter()
            .filter(|&&m| !expliques.contains(&m))
            .map(|&m| {
                let v = &mouvements[m];
                format!("{} {} du {} ({})", v.journal, v.piece, date_courte(v.date), euros(v.montant))
            })
            .collect();
        let mois_sans_virement = du_mois.iter().any(|&i| liens[fi][i].is_none());
        for &fa in &de_la_famille {
            if !orphelins.is_empty() {
                raisons[fa].push(format!("virements de la famille absents du suivi : {}", orphelins.join(", ")));
            }
            if mois_sans_virement {
                raisons[fa]
                    .push(format!("montant {} noté dans le suivi sans virement correspondant", de(nom_du_mois(mois))));
            }
        }
    }
    for (fa, famille) in familles_factures.iter().enumerate() {
        if famille.is_none() {
            raisons[fa].push("facture non rattachée à une famille du suivi".to_owned());
        }
    }
    ResultatSuivi { familles_mouvements, familles_factures, liens, propositions, raisons }
}

fn arrondi(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn longueur(mot: &str) -> usize {
    mot.chars().count()
}

/// Famille dont les noms se lisent le mieux dans le libellé du virement.
pub fn famille_du_virement(libelle: &str, familles: &[Famille]) -> Option<usize> {
    let normalise = normaliser(libelle);
    let brut: Vec<&str> = normalise.split(' ').filter(|t| !t.is_empty()).collect();
    let du_libelle = mots(libelle);
    let mut meilleure = (0, None);
    for (fi, famille) in familles.iter().enumerate() {
        let mut score = 0;
        for parent in &famille.parents {
            let initiale = normaliser(&parent.prenom).chars().next();
            for k in mots(&parent.nom).iter().filter(|k| longueur(k) >= 3) {
                if du_libelle.iter().any(|t| mot_correspond(k, t)) {
                    score += longueur(k);
                } else if let [.., avant, dernier] = brut.as_slice()
                    && longueur(dernier) >= 2
                    && k.starts_with(dernier)
                    && longueur(avant) == 1
                    && avant.chars().next() == initiale
                {
                    // Libellé coupé en fin de ligne : « J. DU » = initiale du prénom + début du nom.
                    score += longueur(dernier);
                }
            }
        }
        // Prénom d'un enfant : mot exact seulement.
        score += mots(&famille.enfants.replace('/', " "))
            .iter()
            .filter(|k| longueur(k) >= 4 && du_libelle.contains(*k))
            .map(|k| k.chars().count())
            .sum::<usize>();
        if score > meilleure.0 {
            meilleure = (score, Some(fi));
        }
    }
    meilleure.1
}

/// Famille et parent du client d'une facture : le nom compte plus que le prénom.
pub fn rattacher(client: &str, familles: &[Famille]) -> Option<(usize, usize)> {
    let du_client = mots(client);
    let mut meilleur = (0, None);
    for (fi, famille) in familles.iter().enumerate() {
        for (pi, parent) in famille.parents.iter().enumerate() {
            let score = mots(&parent.nom)
                .iter()
                .filter(|k| du_client.iter().any(|t| mot_correspond(k, t)))
                .map(|k| 3 * longueur(k))
                .sum::<usize>()
                + mots(&parent.prenom).iter().filter(|k| du_client.contains(*k)).count();
            if score > meilleur.0 {
                meilleur = (score, Some((fi, pi)));
            }
        }
    }
    meilleur.1
}

/// Associe les montants du suivi d'une famille à ses virements.
fn associer(famille: &Famille, virements: &[usize], mouvements: &[Mouvement]) -> Vec<Option<Lien>> {
    let montants = &famille.montants;
    let mut liens: Vec<Option<Lien>> = vec![None; montants.len()];
    let dates: BTreeSet<Date> = montants.iter().map(|m| m.date).collect();
    for &d in &dates {
        let s: Vec<usize> = (0..montants.len()).filter(|&i| montants[i].date == d).collect();
        let v: Vec<usize> = virements.iter().copied().filter(|&m| mouvements[m].date == d).collect();
        let couverture = (!v.is_empty() && v.len() <= VIREMENTS_PAR_DATE_MAX)
            .then(|| couvrir(montants, &s, &v, mouvements))
            .flatten();
        if let Some(couverture) = couverture {
            for (i, m) in couverture {
                liens[i] = Some(Lien { mouvement: m, approx: false });
            }
        } else if let [m] = v.as_slice() {
            // Un seul virement ce jour-là : paiement groupé (l'année, plusieurs mois…).
            for &i in &s {
                liens[i] = Some(Lien { mouvement: *m, approx: true });
            }
        }
    }
    // Dates saisies avec un décalage.
    let restantes: BTreeSet<Date> =
        (0..montants.len()).filter(|&i| liens[i].is_none()).map(|i| montants[i].date).collect();
    for d in restantes {
        let s: Vec<usize> = (0..montants.len()).filter(|&i| liens[i].is_none() && montants[i].date == d).collect();
        let pris: BTreeSet<usize> = liens.iter().flatten().map(|l| l.mouvement).collect();
        let v: Vec<usize> = virements
            .iter()
            .copied()
            .filter(|m| !pris.contains(m))
            .filter(|&m| (1..=TOLERANCE_JOURS).contains(&d.jours_jusqua(mouvements[m].date).abs()))
            .collect();
        'tailles: for taille in 1..=v.len().min(3) {
            for choix in combinaisons(v.len(), taille) {
                let sous: Vec<usize> = choix.iter().map(|&i| v[i]).collect();
                if let Some(couverture) = couvrir(montants, &s, &sous, mouvements) {
                    for (i, m) in couverture {
                        liens[i] = Some(Lien { mouvement: m, approx: false });
                    }
                    break 'tailles;
                }
            }
        }
    }
    liens
}

/// Clé de tri des montants du suivi : (mois, parent) ou (parent, mois).
type OrdreMontants = fn(&MontantSuivi) -> (usize, usize);

/// Ordre des virements `v` qui couvre exactement les montants `s`, pris mois
/// par mois, ou parent par parent. Renvoie (montant, virement).
fn couvrir(
    montants: &[MontantSuivi],
    s: &[usize],
    v: &[usize],
    mouvements: &[Mouvement],
) -> Option<Vec<(usize, usize)>> {
    let ordres: [OrdreMontants; 2] = [|m| (usize::from(m.mois), m.parent), |m| (m.parent, usize::from(m.mois))];
    for ordre in ordres {
        let mut tries = s.to_vec();
        tries.sort_by_key(|&i| ordre(&montants[i]));
        'permutations: for permutation in permutations(v.len()) {
            let mut i = 0;
            let mut couverture = Vec::new();
            for p in permutation {
                let cible = mouvements[v[p]].montant;
                let debut = i;
                let mut total = 0.0;
                while i < tries.len() && total + TOLERANCE < cible {
                    total += montants[tries[i]].montant;
                    i += 1;
                }
                if (total - cible).abs() > TOLERANCE {
                    continue 'permutations;
                }
                couverture.extend(tries[debut..i].iter().map(|&x| (x, v[p])));
            }
            if i == tries.len() {
                return Some(couverture);
            }
        }
    }
    None
}

/// Permutations de 0..n, dans l'ordre lexicographique.
fn permutations(n: usize) -> Vec<Vec<usize>> {
    fn suite(n: usize, courant: &mut Vec<usize>, sortie: &mut Vec<Vec<usize>>) {
        if courant.len() == n {
            sortie.push(courant.clone());
            return;
        }
        for i in 0..n {
            if !courant.contains(&i) {
                courant.push(i);
                suite(n, courant, sortie);
                courant.pop();
            }
        }
    }
    let mut sortie = Vec::new();
    suite(n, &mut Vec::with_capacity(n), &mut sortie);
    sortie
}

/// Combinaisons de `k` éléments parmi 0..n, dans l'ordre lexicographique.
fn combinaisons(n: usize, k: usize) -> Vec<Vec<usize>> {
    fn suite(n: usize, k: usize, debut: usize, courant: &mut Vec<usize>, sortie: &mut Vec<Vec<usize>>) {
        if courant.len() == k {
            sortie.push(courant.clone());
            return;
        }
        for i in debut..n {
            courant.push(i);
            suite(n, k, i + 1, courant, sortie);
            courant.pop();
        }
    }
    let mut sortie = Vec::new();
    suite(n, k, 0, &mut Vec::with_capacity(k), &mut sortie);
    sortie
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rapprochement::releve::Sens;
    use crate::rapprochement::suivi::Parent;

    fn jour(t: &str) -> Date {
        t.parse().expect("date")
    }

    fn virement(piece: u32, date: &str, libelle: &str, montant: f64) -> Mouvement {
        Mouvement {
            numero: piece as usize,
            date: jour(date),
            journal: "BQ3".into(),
            piece: piece.to_string(),
            libelle: libelle.into(),
            montant,
            sens: Sens::Debit,
        }
    }

    fn facture(id: &str, nom: &str, reste: f64) -> FactureARapprocher {
        FactureARapprocher {
            id: id.into(),
            client: nom.into(),
            nom_client: nom.into(),
            date: Some(jour("2026-10-31")),
            reste_du: reste,
        }
    }

    fn famille(enfants: &str, parents: &[(&str, &str)], montants: &[(usize, u8, f64, &str)]) -> Famille {
        Famille {
            ligne: 2,
            enfants: enfants.into(),
            parents: parents.iter().map(|(p, n)| Parent { prenom: (*p).into(), nom: (*n).into() }).collect(),
            montants: montants
                .iter()
                .map(|&(parent, mois, montant, date)| MontantSuivi { parent, mois, montant, date: jour(date) })
                .collect(),
        }
    }

    fn proposition(r: &ResultatSuivi, mouvements: &[Mouvement], fa: usize) -> Option<(String, f64)> {
        r.propositions[fa].map(|p| (mouvements[p.mouvement].piece.clone(), p.montant))
    }

    #[test]
    fn familles_des_libelles() {
        let familles = [
            famille("Lou", &[("Clara", "FONTANEL"), ("Yves", "BRASSAC")], &[]),
            famille("Anouk", &[("Jeanne", "DUVERNOY")], &[]),
            famille("Timothée", &[("Paul", "ROUX")], &[]),
        ];
        assert_eq!(famille_du_virement("VIR INST MME FONTANEL OU M BRAS", &familles), Some(0));
        assert_eq!(famille_du_virement("VIR M BRASSAC YVES", &familles), Some(0));
        assert_eq!(famille_du_virement("FRAIS SCOLARITE J. DU", &familles), Some(1), "initiale + début du nom");
        assert_eq!(famille_du_virement("VIR SCOLARITE TIMOTHEE", &familles), Some(2), "prénom de l'enfant");
        assert_eq!(famille_du_virement("VIR INST AUTRE PERSONNE", &familles), None);
        assert_eq!(rattacher("Yves Brassac", &familles), Some((0, 1)));
        assert_eq!(rattacher("Inconnu", &familles), None);
    }

    #[test]
    fn deux_parents_un_virement_et_mois_suivant() {
        // Octobre noté le 20/10 pour les deux parents, payé par un seul virement ;
        // le virement du 14/11 règle novembre, pas octobre.
        let familles = [famille(
            "Lou",
            &[("Clara", "FONTANEL"), ("Yves", "BRASSAC")],
            &[(0, 10, 65.0, "2026-10-20"), (1, 10, 59.0, "2026-10-20"), (0, 11, 124.0, "2026-11-14")],
        )];
        let mouvements = [
            virement(509, "2026-10-20", "VIR INST MME FONTANEL CLARA", 124.0),
            virement(560, "2026-11-14", "VIR INST MME FONTANEL CLARA", 124.0),
        ];
        let factures = [facture("F-1", "Yves BRASSAC", 59.0), facture("F-2", "Clara Fontanel", 65.0)];
        let r = rapprocher(&mouvements, &[true, true], &factures, &familles, 10);
        assert_eq!(proposition(&r, &mouvements, 0), Some(("509".into(), 59.0)));
        assert_eq!(proposition(&r, &mouvements, 1), Some(("509".into(), 65.0)));
        assert!(r.raisons.iter().all(Vec::is_empty), "{:?}", r.raisons);
        assert_eq!(r.liens[0][2], Some(Lien { mouvement: 1, approx: false }));
    }

    #[test]
    fn decalage_de_date_et_anomalies() {
        let familles = [
            // Noté le 06/10, reçu le 08/10 ; un virement de la famille n'est pas dans le suivi.
            famille("Anouk", &[("Jeanne", "DUVERNOY")], &[(0, 10, 81.0, "2026-10-06")]),
            // Octobre noté sans virement.
            famille("Timothée", &[("Paul", "ROUX")], &[(0, 10, 70.0, "2026-10-03")]),
        ];
        let mouvements = [
            virement(480, "2026-10-08", "VIR DUVERNOY JEANNE", 81.0),
            virement(507, "2026-10-20", "VIR DUVERNOY JEANNE", 130.0),
        ];
        let factures =
            [facture("F-1", "Jeanne DUVERNOY", 81.0), facture("F-2", "Paul ROUX", 70.0), facture("F-3", "Nul", 5.0)];
        let r = rapprocher(&mouvements, &[true, true], &factures, &familles, 10);
        assert_eq!(proposition(&r, &mouvements, 0), Some(("480".into(), 81.0)));
        assert_eq!(r.raisons[0], ["virements de la famille absents du suivi : BQ3 507 du 20/10/2026 (130,00 €)"]);
        assert_eq!(proposition(&r, &mouvements, 1), None);
        assert_eq!(r.raisons[1], ["montant d'octobre noté dans le suivi sans virement correspondant"]);
        assert_eq!(r.raisons[2], ["facture non rattachée à une famille du suivi"]);
    }

    #[test]
    fn paiement_groupe_et_sens_ignore() {
        // Septembre à décembre payés d'un coup ; la facture d'octobre prend sa part.
        let familles = [famille(
            "Lou",
            &[("Clara", "FONTANEL")],
            &[(0, 9, 100.0, "2026-09-05"), (0, 10, 100.0, "2026-09-05"), (0, 11, 100.0, "2026-09-05")],
        )];
        let mouvements = [
            virement(400, "2026-09-05", "VIR FONTANEL ANNEE", 290.0),
            virement(401, "2026-09-05", "VIR FONTANEL ANNEE", 290.0),
        ];
        let r = rapprocher(&mouvements, &[true, false], &[facture("F-1", "Clara Fontanel", 100.0)], &familles, 10);
        assert_eq!(r.familles_mouvements, [Some(0), None]);
        assert_eq!(proposition(&r, &mouvements, 0), Some(("400".into(), 100.0)));
        assert!(r.liens[0].iter().all(|l| l.is_some_and(|l| l.approx)));
    }

    #[test]
    fn outils() {
        assert_eq!(permutations(3).len(), 6);
        assert_eq!(permutations(3)[1], [0, 2, 1]);
        assert_eq!(combinaisons(4, 2), [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]]);
        assert!(combinaisons(2, 3).is_empty());
    }
}
