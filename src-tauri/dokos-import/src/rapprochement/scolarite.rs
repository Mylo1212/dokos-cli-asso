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
//! 4. un virement de la famille que le suivi n'explique pas (en particulier
//!    s'il est postérieur à la dernière date du suivi) est réparti sur les
//!    factures à régler des **deux parents** : la répartition dont la somme
//!    tombe juste (factures du payeur d'abord, le moins de factures, les plus
//!    anciennes), sinon les plus anciennes d'abord dans la limite du montant.
//!
//! Le suivi est rapproché de tous les encaissements, y compris ceux déjà
//! enregistrés dans Dokos : un mois noté dont le virement est déjà saisi est
//! expliqué. Ce qui ne colle pas est **signalé** (virements de la famille
//! absents du suivi avant sa dernière date, mois noté sans virement) : la
//! facture est alors à vérifier, avec la proposition s'il y en a une.

use std::collections::BTreeSet;

use dokos_core::date::Date;
use dokos_core::recherche::normaliser;

use super::factures::FactureARapprocher;
use super::noms::{mot_correspond, mots, mots_retrouves};
use super::releve::Mouvement;
use super::suivi::{Famille, MontantSuivi};
use super::{date_courte, de, euros, nom_du_mois};

/// Écart admis, en jours, entre la date notée dans le suivi et celle du relevé.
pub const TOLERANCE_JOURS: i64 = 5;
/// Virements d'une même date essayés dans tous les ordres, au plus.
const VIREMENTS_PAR_DATE_MAX: usize = 6;
const TOLERANCE: f64 = 0.005;
/// Factures d'une famille essayées pour une répartition exacte, au plus.
const FACTURES_FAMILLE_MAX: usize = 8;
/// Factures réglées par un même virement de la famille, au plus.
const FACTURES_PAR_VIREMENT_MAX: usize = 4;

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

/// Virement de la famille absent du suivi, réparti sur ses factures (règle 4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Familiale {
    pub famille: usize,
    /// Somme des factures égale au montant disponible.
    pub exacte: bool,
    /// Une autre répartition exacte, aussi bonne, concernait d'autres clients.
    pub ambigue: bool,
    /// Virement postérieur à la dernière date du suivi : son absence est normale.
    pub posterieure: bool,
    /// Part du virement restée sans facture.
    pub excedent: f64,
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
    /// Par mouvement : répartition sur les factures de la famille (règle 4).
    pub familiales: Vec<Option<Familiale>>,
}

/// Ce que le rapprochement par le suivi reçoit du relevé.
pub struct Encaissements<'a> {
    /// Montants d'origine du relevé.
    pub mouvements: &'a [Mouvement],
    /// Par mouvement : montant encore disponible (0 pour une ligne hors jeu).
    pub disponibles: &'a [f64],
    /// Par mouvement : encaissement, déjà enregistré dans Dokos ou non. Ce
    /// sont les virements que le suivi peut décrire.
    pub encaissements: &'a [bool],
}

pub fn rapprocher(
    e: &Encaissements<'_>,
    factures: &[FactureARapprocher],
    familles: &[Famille],
    mois: u8,
    derniere_date: Option<Date>,
) -> ResultatSuivi {
    let mouvements = e.mouvements;
    let disponible = |m: usize| e.disponibles.get(m).copied().unwrap_or(0.0);
    let familles_mouvements: Vec<Option<usize>> = mouvements
        .iter()
        .enumerate()
        .map(|(m, mv)| {
            if e.encaissements.get(m).copied().unwrap_or(false) {
                famille_du_virement(&mv.libelle, familles)
            } else {
                None
            }
        })
        .collect();
    let virements: Vec<Vec<usize>> = (0..familles.len())
        .map(|fi| (0..mouvements.len()).filter(|&m| familles_mouvements[m] == Some(fi)).collect())
        .collect();
    let liens: Vec<Vec<Option<Lien>>> =
        familles.iter().zip(&virements).map(|(f, v)| associer(f, v, mouvements)).collect();
    let familles_factures: Vec<Option<(usize, usize)>> =
        factures.iter().map(|fa| rattacher(&fa.nom_client, familles)).collect();

    let mut propositions: Vec<Option<Proposition>> = vec![None; factures.len()];
    let mut raisons = vec![Vec::new(); factures.len()];
    // Part de chaque virement déjà proposée.
    let mut utilise = vec![0.0; mouvements.len()];
    let posterieur = |m: usize| derniere_date.is_none_or(|d| mouvements[m].date > d);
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
            let libre = disponible(lien.mouvement) - utilise[lien.mouvement];
            let mut reste = if lien.approx { libre } else { s.montant.min(libre) };
            // D'abord la facture du parent qui a payé, puis celle de l'autre parent s'il n'a rien payé ;
            // dans chacune, celle dont le reste dû égale le montant noté passe avant un vieux reste.
            // Quelle facture du client est réglée : le lettrage à l'ancienneté, à la fin du moteur.
            let mut cibles: Vec<(bool, bool, usize)> = de_la_famille
                .iter()
                .filter_map(|&fa| {
                    let autre = match parent_de(fa) {
                        Some(p) if p == s.parent => false,
                        Some(p) if !payeurs.contains(&p) => true,
                        _ => return None,
                    };
                    Some((autre, (factures[fa].reste_du - s.montant).abs() > TOLERANCE, fa))
                })
                .collect();
            cibles.sort_by_key(|&(autre, pas_egale, _)| (autre, pas_egale));
            for fa in cibles.into_iter().map(|(_, _, fa)| fa) {
                if propositions[fa].is_some() || reste <= TOLERANCE {
                    continue;
                }
                let part = arrondi(factures[fa].reste_du.min(reste));
                reste -= part;
                utilise[lien.mouvement] += part;
                propositions[fa] = Some(Proposition { mouvement: lien.mouvement, montant: part });
            }
        }
        let expliques: BTreeSet<usize> = liens[fi].iter().flatten().map(|l| l.mouvement).collect();
        // Absents du suivi avant sa dernière date : une anomalie (après, il n'est pas encore à jour ;
        // une ligne entièrement saisie dans Dokos est expliquée par Dokos).
        let orphelins: Vec<String> = virements[fi]
            .iter()
            .filter(|&&m| !expliques.contains(&m) && disponible(m) > TOLERANCE && !posterieur(m))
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
    // Règle 4 : virements de la famille que le suivi n'explique pas, par date.
    let mut familiales = vec![None; mouvements.len()];
    let mut orphelins: Vec<usize> = (0..mouvements.len())
        .filter(|&m| familles_mouvements[m].is_some())
        .filter(|&m| !liens.iter().flatten().flatten().any(|l| l.mouvement == m))
        .filter(|&m| disponible(m) - utilise[m] > TOLERANCE)
        .collect();
    orphelins.sort_by_key(|&m| (mouvements[m].date, m));
    // Deux passes : les répartitions exactes de tous les virements d'abord (le virement de
    // 20 € règle l'adhésion de 20 €), puis le reste, sans quoi un gros virement plus ancien
    // prendrait la petite facture.
    for exactes_seulement in [true, false] {
        for &m in &orphelins {
            if familiales[m].is_some() {
                continue;
            }
            let Some(fi) = familles_mouvements[m] else { continue };
            let mut candidates: Vec<usize> = (0..factures.len())
                .filter(|&fa| familles_factures[fa].is_some_and(|(g, _)| g == fi))
                .filter(|&fa| propositions[fa].is_none() && factures[fa].reste_du > TOLERANCE)
                .collect();
            if candidates.is_empty() {
                continue;
            }
            let du_libelle = mots(&mouvements[m].libelle);
            let siens: Vec<bool> = (0..factures.len())
                .map(|fa| mots_retrouves(&mots(&factures[fa].nom_client), &du_libelle) > 0)
                .collect();
            // Factures du payeur d'abord, puis les plus anciennes.
            candidates.sort_by_key(|&fa| (!siens[fa], factures[fa].date, fa));
            candidates.truncate(FACTURES_FAMILLE_MAX);
            let montant = disponible(m) - utilise[m];
            let exacte = repartition_exacte(&candidates, factures, &siens, montant);
            if exactes_seulement && exacte.is_none() {
                continue;
            }
            let (parts, exacte, ambigue) = match exacte {
                Some((choix, ambigue)) => {
                    (choix.iter().map(|&fa| (fa, factures[fa].reste_du)).collect(), true, ambigue)
                }
                None => {
                    // Les plus anciennes d'abord, dans la limite du montant.
                    let mut par_date = candidates.clone();
                    par_date.sort_by_key(|&fa| (factures[fa].date, fa));
                    let mut reste = montant;
                    let mut parts = Vec::new();
                    for fa in par_date {
                        if reste <= TOLERANCE {
                            break;
                        }
                        let part = arrondi(factures[fa].reste_du.min(reste));
                        reste -= part;
                        parts.push((fa, part));
                    }
                    (parts, false, false)
                }
            };
            let affecte: f64 = parts.iter().map(|&(_, p)| p).sum();
            for (fa, part) in parts {
                utilise[m] += part;
                propositions[fa] = Some(Proposition { mouvement: m, montant: part });
            }
            familiales[m] = Some(Familiale {
                famille: fi,
                exacte,
                ambigue,
                posterieure: posterieur(m),
                excedent: arrondi((montant - affecte).max(0.0)),
            });
        }
    }
    ResultatSuivi { familles_mouvements, familles_factures, liens, propositions, raisons, familiales }
}

/// Factures dont les restes dus font exactement `montant` : celle qui compte
/// le plus de factures du payeur, puis le moins de factures, puis les plus
/// anciennes (`candidates` est déjà dans cet ordre). Ambiguë si une autre
/// répartition aussi bonne concerne d'autres clients.
fn repartition_exacte(
    candidates: &[usize],
    factures: &[FactureARapprocher],
    siens: &[bool],
    montant: f64,
) -> Option<(Vec<usize>, bool)> {
    type Cle = (usize, std::cmp::Reverse<usize>, std::cmp::Reverse<usize>);
    let mut meilleures: Vec<(Cle, Vec<usize>)> = Vec::new();
    for taille in 1..=candidates.len().min(FACTURES_PAR_VIREMENT_MAX) {
        for choix in combinaisons(candidates.len(), taille) {
            let somme: f64 = choix.iter().map(|&i| factures[candidates[i]].reste_du).sum();
            if (somme - montant).abs() > TOLERANCE {
                continue;
            }
            let du_payeur = choix.iter().filter(|&&i| siens[candidates[i]]).count();
            let cle = (du_payeur, std::cmp::Reverse(taille), std::cmp::Reverse(choix.iter().sum::<usize>()));
            meilleures.push((cle, choix.iter().map(|&i| candidates[i]).collect()));
        }
    }
    meilleures.sort_by_key(|a| std::cmp::Reverse(a.0));
    let (cle, choix) = meilleures.first()?.clone();
    let clients = |v: &[usize]| -> BTreeSet<String> { v.iter().map(|&fa| factures[fa].client.clone()).collect() };
    let ambigue =
        meilleures.iter().skip(1).any(|(c, autre)| c.0 == cle.0 && c.1 == cle.1 && clients(autre) != clients(&choix));
    Some((choix, ambigue))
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
        } else if v.len() <= VIREMENTS_PAR_DATE_MAX {
            // Pas de couverture d'ensemble (un virement du jour est dans un autre compte, ou
            // déjà absent du relevé) : parent par parent, les virements dont la somme tombe juste,
            // les siens d'abord.
            let mut pris: BTreeSet<usize> = BTreeSet::new();
            let parents: BTreeSet<usize> = s.iter().map(|&i| montants[i].parent).collect();
            for p in parents {
                let sp: Vec<usize> = s.iter().copied().filter(|&i| montants[i].parent == p).collect();
                let nom = famille.parents.get(p).map(|parent| mots(&parent.nom)).unwrap_or_default();
                let sien = |m: usize| !nom.is_empty() && mots_retrouves(&nom, &mots(&mouvements[m].libelle)) > 0;
                let libres: Vec<usize> = v.iter().copied().filter(|m| !pris.contains(m)).collect();
                let siens: Vec<usize> = libres.iter().copied().filter(|&m| sien(m)).collect();
                for candidats in [siens, libres] {
                    if let Some(c) = couverture_partielle(montants, &sp, &candidats, mouvements) {
                        for (i, m) in c {
                            liens[i] = Some(Lien { mouvement: m, approx: false });
                            pris.insert(m);
                        }
                        break;
                    }
                }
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

/// Le moins de virements parmi `v` (trois au plus) qui couvrent exactement les montants `s`.
fn couverture_partielle(
    montants: &[MontantSuivi],
    s: &[usize],
    v: &[usize],
    mouvements: &[Mouvement],
) -> Option<Vec<(usize, usize)>> {
    (1..=v.len().min(3)).find_map(|taille| {
        combinaisons(v.len(), taille).into_iter().find_map(|choix| {
            let sous: Vec<usize> = choix.iter().map(|&i| v[i]).collect();
            couvrir(montants, s, &sous, mouvements)
        })
    })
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
            reference: String::new(),
            montant,
            sens: Sens::Debit,
        }
    }

    fn facture(id: &str, nom: &str, reste: f64) -> FactureARapprocher {
        facture_du(id, nom, reste, "2026-10-31")
    }

    fn facture_du(id: &str, nom: &str, reste: f64, date: &str) -> FactureARapprocher {
        FactureARapprocher {
            id: id.into(),
            client: nom.into(),
            nom_client: nom.into(),
            date: Some(jour(date)),
            reste_du: reste,
        }
    }

    fn famille(enfants: &str, parents: &[(&str, &str)], montants: &[(usize, u8, f64, &str)]) -> Famille {
        Famille {
            ligne: 2,
            enfants: enfants.into(),
            parents: parents
                .iter()
                .map(|(p, n)| Parent { prenom: (*p).into(), nom: (*n).into(), part: None })
                .collect(),
            montants: montants
                .iter()
                .map(|&(parent, mois, montant, date)| MontantSuivi { parent, mois, montant, date: jour(date) })
                .collect(),
        }
    }

    fn proposition(r: &ResultatSuivi, mouvements: &[Mouvement], fa: usize) -> Option<(String, f64)> {
        r.propositions[fa].map(|p| (mouvements[p.mouvement].piece.clone(), p.montant))
    }

    /// `disponibles` : montant libre de chaque ligne (`None` : tout le virement ;
    /// 0 : déjà entièrement saisi dans Dokos). Toutes sont des encaissements.
    fn calculer(
        mouvements: &[Mouvement],
        disponibles: &[Option<f64>],
        factures: &[FactureARapprocher],
        familles: &[Famille],
        mois: u8,
        derniere_date: &str,
    ) -> ResultatSuivi {
        let libres: Vec<f64> = mouvements.iter().zip(disponibles).map(|(m, d)| d.unwrap_or(m.montant)).collect();
        let encaissements = vec![true; mouvements.len()];
        let e = Encaissements { mouvements, disponibles: &libres, encaissements: &encaissements };
        rapprocher(&e, factures, familles, mois, Some(jour(derniere_date)))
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
        let r = calculer(&mouvements, &[None, None], &factures, &familles, 10, "2026-11-30");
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
        // Suivi tenu jusqu'au 31/10 : le virement du 20/10 aurait dû y être.
        let r = calculer(&mouvements, &[None, None], &factures, &familles, 10, "2026-10-31");
        assert_eq!(proposition(&r, &mouvements, 0), Some(("480".into(), 81.0)));
        assert_eq!(r.raisons[0], ["virements de la famille absents du suivi : BQ3 507 du 20/10/2026 (130,00 €)"]);
        assert_eq!(proposition(&r, &mouvements, 1), None);
        assert_eq!(r.raisons[1], ["montant d'octobre noté dans le suivi sans virement correspondant"]);
        assert!(r.raisons[2].is_empty(), "une facture sans famille n'est pas une anomalie du suivi");
        // Suivi arrêté au 06/10 : le virement du 20/10 n'y est pas encore, ce n'est pas une anomalie.
        let r = calculer(&mouvements, &[None, None], &factures, &familles, 10, "2026-10-06");
        assert!(r.raisons[0].is_empty(), "{:?}", r.raisons[0]);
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
        let libres = [290.0, 290.0];
        let e = Encaissements { mouvements: &mouvements, disponibles: &libres, encaissements: &[true, false] };
        let r = rapprocher(&e, &[facture("F-1", "Clara Fontanel", 100.0)], &familles, 10, None);
        assert_eq!(r.familles_mouvements, [Some(0), None]);
        assert_eq!(proposition(&r, &mouvements, 0), Some(("400".into(), 100.0)));
        assert!(r.liens[0].iter().all(|l| l.is_some_and(|l| l.approx)));
    }

    #[test]
    fn mois_deja_saisi_dans_dokos() {
        // Novembre noté le 16/11 ; le virement est déjà enregistré dans Dokos (rien de disponible) :
        // le mois est expliqué, le reste d'adhésion n'a pas de virement.
        let familles = [famille("Luce", &[("Anne", "GARCIN")], &[(0, 11, 63.0, "2026-11-16")])];
        let mouvements = [virement(581, "2026-11-16", "VIR MME GARCIN ANNE", 63.0)];
        let factures = [facture("F-1", "ANNE GARCIN", 10.0)];
        let r = calculer(&mouvements, &[Some(0.0)], &factures, &familles, 11, "2026-11-18");
        assert_eq!(r.familles_mouvements, [Some(0)]);
        assert!(r.raisons[0].is_empty(), "{:?}", r.raisons[0]);
        assert_eq!(proposition(&r, &mouvements, 0), None);
        assert_eq!(r.familiales, [None]);
    }

    #[test]
    fn virement_de_l_autre_parent_apres_le_suivi() {
        // Rien de noté pour la famille ; le second parent paie trois mois d'un coup, avec une avance.
        let familles = [famille("Gaia", &[("Dorota", "WALCZAK"), ("David", "LEREBOURS")], &[])];
        let mouvements = [virement(593, "2026-11-24", "VIR MONSIEUR DAVID LEREBOURS", 616.0)];
        let factures = [
            facture_du("F-11", "Dorota WALCZAK", 154.0, "2026-11-30"),
            facture_du("F-9", "Dorota WALCZAK", 174.0, "2026-09-30"),
            facture_du("F-10", "Dorota WALCZAK", 154.0, "2026-10-31"),
        ];
        let r = calculer(&mouvements, &[None], &factures, &familles, 11, "2026-11-18");
        assert_eq!(proposition(&r, &mouvements, 1), Some(("593".into(), 174.0)));
        assert_eq!(proposition(&r, &mouvements, 2), Some(("593".into(), 154.0)));
        assert_eq!(proposition(&r, &mouvements, 0), Some(("593".into(), 154.0)));
        assert_eq!(
            r.familiales[0],
            Some(Familiale { famille: 0, exacte: false, ambigue: false, posterieure: true, excedent: 134.0 })
        );
        assert!(r.raisons.iter().all(Vec::is_empty), "{:?}", r.raisons);
    }

    #[test]
    fn un_parent_paie_pour_les_deux() {
        let familles = [famille("Mélanie", &[("Sonia", "IMBERT"), ("Jean-Philippe", "SAUZIER")], &[])];
        let mouvements = [virement(610, "2026-12-01", "VIR INST MONSIEUR SAUZIER HENRI", 134.0)];
        let factures = [facture("F-1", "Sonia IMBERT", 65.0), facture("F-2", "Henri Jean-Philippe Sauzier", 69.0)];
        let r = calculer(&mouvements, &[None], &factures, &familles, 11, "2026-11-18");
        assert_eq!(proposition(&r, &mouvements, 0), Some(("610".into(), 65.0)));
        assert_eq!(proposition(&r, &mouvements, 1), Some(("610".into(), 69.0)));
        assert!(r.familiales[0].is_some_and(|f| f.exacte && !f.ambigue && f.excedent == 0.0));
    }

    #[test]
    fn deux_mois_puis_l_adhesion_par_l_autre_parent() {
        let familles = [famille("Maël", &[("Virginie", "MICHEL"), ("Romain", "LACHARNAY")], &[])];
        let mouvements = [
            virement(595, "2026-11-24", "VIR INST M LACHARNAY ROMAIN", 680.0),
            virement(596, "2026-11-24", "VIR INST M LACHARNAY ROMAIN", 20.0),
        ];
        let factures = [
            facture_du("F-9", "Virginie Michel", 20.0, "2026-09-30"),
            facture_du("F-10", "Virginie Michel", 340.0, "2026-10-31"),
            facture_du("F-11", "Virginie Michel", 340.0, "2026-11-30"),
        ];
        let r = calculer(&mouvements, &[None, None], &factures, &familles, 11, "2026-11-18");
        assert_eq!(proposition(&r, &mouvements, 0), Some(("596".into(), 20.0)));
        assert_eq!(proposition(&r, &mouvements, 1), Some(("595".into(), 340.0)));
        assert_eq!(proposition(&r, &mouvements, 2), Some(("595".into(), 340.0)));
        assert!(r.familiales.iter().all(|f| f.is_some_and(|f| f.exacte)));
    }

    #[test]
    fn repartition_ambigue_entre_parents() {
        // 59 € sans nom de parent : la facture de l'un ou de l'autre.
        let familles = [famille("Alma", &[("Aurélia", "GAULTIER"), ("Khwezi", "STRYDOM")], &[])];
        let mouvements = [virement(700, "2026-11-25", "FRAIS SCOLARITE ALMA", 59.0)];
        let factures = [facture("F-1", "Aurélia GAULTIER", 59.0), facture("F-2", "Khwezi STRYDOM", 59.0)];
        let r = calculer(&mouvements, &[None], &factures, &familles, 11, "2026-11-18");
        assert_eq!(proposition(&r, &mouvements, 0), Some(("700".into(), 59.0)));
        assert!(r.familiales[0].is_some_and(|f| f.exacte && f.ambigue));
    }

    #[test]
    fn montants_exacts_d_abord() {
        // Le virement de 292 € (plus ancien) ne prend pas l'adhésion de 20 € : celui de 20 € la règle.
        let familles = [famille("Côme", &[("Soizic", "LALANDE"), ("Axel", "VENDEUVRE")], &[])];
        let mouvements = [
            virement(589, "2026-11-21", "VIR INST AXEL VENDEUVRE", 292.0),
            virement(607, "2026-11-29", "VIR INST AXEL VENDEUVRE", 20.0),
        ];
        let factures = [facture_du("F-9", "AXEL VENDEUVRE", 20.0, "2026-09-01")];
        let r = calculer(&mouvements, &[None, None], &factures, &familles, 11, "2026-11-18");
        assert_eq!(proposition(&r, &mouvements, 0), Some(("607".into(), 20.0)));
        assert_eq!(r.familiales[0], None, "rien à régler pour le virement de 292 €");
    }

    #[test]
    fn montant_note_sur_la_facture_du_meme_montant() {
        // Novembre 67 € noté pour Mme Duchier : il règle la facture de 67 €, pas l'ancien reste de 10 €.
        let familles = [famille("Anna", &[("Céline", "DUCHIER")], &[(0, 11, 67.0, "2026-11-11")])];
        let mouvements = [virement(573, "2026-11-11", "VIR MME DUCHIER CELINE", 67.0)];
        let factures = [
            facture_du("F-9", "Céline Duchier", 10.0, "2026-09-01"),
            facture_du("F-11", "Céline Duchier", 67.0, "2026-11-01"),
        ];
        let r = calculer(&mouvements, &[None], &factures, &familles, 11, "2026-11-18");
        assert_eq!(proposition(&r, &mouvements, 0), None);
        assert_eq!(proposition(&r, &mouvements, 1), Some(("573".into(), 67.0)));
    }

    #[test]
    fn un_virement_du_jour_dans_un_autre_compte() {
        // Le 13/11, le suivi note 10 + 73 × 3 € pour Mme Bussi et 91 € pour M. Mougin ; le virement
        // de 73 € de Mme Bussi manque (rangé dans un autre compte) : les 91 € de M. Mougin restent
        // associés à son virement, qui règle sa facture la plus ancienne.
        let familles = [famille(
            "Marceau",
            &[("Clémence", "BUSSI"), ("Benjamin", "MOUGIN")],
            &[
                (0, 0, 10.0, "2026-11-13"),
                (0, 9, 73.0, "2026-11-13"),
                (0, 10, 73.0, "2026-11-13"),
                (0, 11, 73.0, "2026-11-13"),
                (1, 11, 91.0, "2026-11-13"),
            ],
        )];
        let mouvements = [
            virement(575, "2026-11-13", "VIR M. BENJAMIN MOUGIN", 91.0),
            virement(576, "2026-11-13", "VIR INST MME CLEMENCE BUSSI", 83.0),
            virement(578, "2026-11-13", "VIR INST MME CLEMENCE BUSSI", 73.0),
        ];
        let factures = [
            facture_du("F-9", "Benjamin Mougin", 91.0, "2026-09-01"),
            facture_du("F-11", "Benjamin Mougin", 91.0, "2026-11-01"),
            facture_du("F-B", "Clémence Bussi", 83.0, "2026-09-01"),
            facture_du("F-B11", "Clémence Bussi", 73.0, "2026-11-01"),
        ];
        let r = calculer(&mouvements, &[None, None, None], &factures, &familles, 11, "2026-11-18");
        assert_eq!(r.liens[0][4], Some(Lien { mouvement: 0, approx: false }));
        assert_eq!(proposition(&r, &mouvements, 0), Some(("575".into(), 91.0)));
        assert_eq!(proposition(&r, &mouvements, 1), None);
    }

    #[test]
    fn outils() {
        assert_eq!(permutations(3).len(), 6);
        assert_eq!(permutations(3)[1], [0, 2, 1]);
        assert_eq!(combinaisons(4, 2), [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]]);
        assert!(combinaisons(2, 3).is_empty());
    }
}
