//! Contrôle de cohérence du compte client ERP de la comptabilité (Cegid Loop)
//! et de Dokos, sur le reste à payer.
//!
//! L'extrait de compte du client `ERP` (compte 411, PDF ou tableur : Date,
//! Jal, Libellé = client, Ref., Débit, Crédit, Solde progressif) donne, client
//! par client, les factures (au débit) et ce qui les a réglées (au crédit :
//! REC, OD…). Le PDF tronque la référence de la facture (« ACC-SINV-2026-01 ») :
//! les factures sont donc reconnues par le client, la date et le montant.
//!
//! Pour chaque client, les crédits règlent ses factures de la plus ancienne à
//! la plus récente (lettrage à l'ancienneté) ; ce qui reste dû est confronté
//! au reste dû des factures à régler de Dokos, total et facture par facture.
//! Les factures de Dokos postérieures à la dernière écriture de l'extrait ne
//! sont pas encore en comptabilité : elles ne sont pas contrôlées.
//!
//! Rien n'est corrigé : ce sont des constats, à regarder avant d'importer.

use std::collections::BTreeMap;
use std::path::Path;

use dokos_core::date::Date;

use super::factures::FactureARapprocher;
use super::noms::{mots, mots_retrouves};
use super::releve::{Mouvement, Releve, Sens, lire_releve};
use super::{date_courte, euros};
use crate::ErreurImport;

const TOLERANCE: f64 = 0.005;

/// Lit l'extrait de compte client (PDF ou tableur).
pub fn lire_compte_client(chemin: &Path) -> Result<Releve, ErreurImport> {
    let releve = lire_releve(chemin)?;
    if !releve.mouvements.iter().any(|m| m.sens == Sens::Debit) {
        return Err(ErreurImport::Fichier(
            "extrait de compte client : aucune facture (écriture au débit) reconnue ; il faut l'extrait du compte 411 avec son solde progressif"
                .to_owned(),
        ));
    }
    Ok(releve)
}

/// Nature d'un constat, dans l'ordre où ils sont montrés.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GenreConstat {
    /// Le client doit dans les deux, mais pas le même montant.
    ResteDifferent,
    /// Reste dû dans la comptabilité, rien à régler dans Dokos.
    DuEnComptaSoldeDansDokos,
    /// Reste dû dans Dokos, client soldé dans le compte ERP.
    DuDansDokosSoldeEnCompta,
    /// Même reste dû, mais pas sur les mêmes factures.
    FacturesDifferentes,
    /// Reste dû dans Dokos, client absent du compte ERP.
    HorsCompteErp,
}

impl GenreConstat {
    pub fn libelle(self) -> &'static str {
        match self {
            Self::ResteDifferent => "reste à payer différent",
            Self::DuEnComptaSoldeDansDokos => "dû en comptabilité, soldé dans Dokos",
            Self::DuDansDokosSoldeEnCompta => "dû dans Dokos, soldé en comptabilité",
            Self::FacturesDifferentes => "même reste, factures différentes",
            Self::HorsCompteErp => "dû dans Dokos, absent du compte ERP",
        }
    }

    /// Écart à regarder en premier (surligné dans le fichier).
    pub fn grave(self) -> bool {
        matches!(self, Self::ResteDifferent | Self::DuEnComptaSoldeDansDokos | Self::DuDansDokosSoldeEnCompta)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Constat {
    pub genre: GenreConstat,
    pub date: Option<Date>,
    pub client: String,
    pub texte: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ControleCompteClient {
    /// Première et dernière écriture de l'extrait.
    pub du: Option<Date>,
    pub au: Option<Date>,
    pub ecritures: usize,
    /// Clients du compte ERP.
    pub clients: usize,
    /// Clients au même reste à payer dans les deux (soldés compris).
    pub concordants: usize,
    /// Solde du compte ERP : reste à payer en comptabilité.
    pub reste_compta: f64,
    /// Reste dû dans Dokos des clients du compte ERP.
    pub reste_dokos: f64,
    /// Reste dû dans Dokos des clients absents du compte ERP.
    pub reste_hors_compte: f64,
    /// Factures de Dokos postérieures à l'extrait, non contrôlées.
    pub posterieures: usize,
    pub constats: Vec<Constat>,
    pub avertissements: Vec<String>,
}

impl ControleCompteClient {
    pub fn nombre(&self, genre: GenreConstat) -> usize {
        self.constats.iter().filter(|c| c.genre == genre).count()
    }
}

/// Facture du compte ERP et ce qu'il en reste après lettrage à l'ancienneté.
#[derive(Debug, Clone, PartialEq)]
struct FactureCompta {
    date: Date,
    montant: f64,
    reste: f64,
}

/// Client du compte ERP : ses écritures, réunies par le nom.
#[derive(Debug, Clone, PartialEq)]
struct ClientCompta {
    nom: String,
    mots: Vec<String>,
    lignes: Vec<usize>,
}

/// Regroupe les écritures par client. Un libellé dont tous les mots sont ceux
/// d'un seul autre client plus complet (« VESPER » d'une OD, « Cédric VESPER »)
/// lui est rattaché.
fn clients_du_compte(ecritures: &[&Mouvement]) -> (Vec<ClientCompta>, usize) {
    let mut par_cle: BTreeMap<String, usize> = BTreeMap::new();
    let mut clients: Vec<ClientCompta> = Vec::new();
    let mut sans_nom = 0;
    for (i, m) in ecritures.iter().enumerate() {
        let mut mots_client = mots(&m.libelle);
        if mots_client.is_empty() {
            sans_nom += 1;
            continue;
        }
        mots_client.sort();
        let cle = mots_client.join(" ");
        let k = *par_cle.entry(cle).or_insert_with(|| {
            clients.push(ClientCompta { nom: m.libelle.clone(), mots: mots_client.clone(), lignes: Vec::new() });
            clients.len() - 1
        });
        clients[k].lignes.push(i);
    }
    // Rattachement des libellés partiels, du plus court au plus long.
    let mut ordre: Vec<usize> = (0..clients.len()).collect();
    ordre.sort_by_key(|&c| clients[c].mots.len());
    let mut absorbe = vec![false; clients.len()];
    for &c in &ordre {
        let plus_complets: Vec<usize> = (0..clients.len())
            .filter(|&d| d != c && !absorbe[d] && clients[d].mots.len() > clients[c].mots.len())
            .filter(|&d| mots_retrouves(&clients[c].mots, &clients[d].mots) == clients[c].mots.len())
            .collect();
        if let [d] = plus_complets.as_slice() {
            let lignes = std::mem::take(&mut clients[c].lignes);
            clients[*d].lignes.extend(lignes);
            absorbe[c] = true;
        }
    }
    let clients = clients.into_iter().zip(absorbe).filter(|(_, a)| !a).map(|(c, _)| c).collect();
    (clients, sans_nom)
}

/// Factures du client (au débit), réglées par ses crédits de la plus ancienne
/// à la plus récente. Renvoie aussi l'avance (crédits au-delà des factures).
fn lettrer(client: &ClientCompta, ecritures: &[&Mouvement]) -> (Vec<FactureCompta>, f64) {
    let mut factures: Vec<FactureCompta> = client
        .lignes
        .iter()
        .map(|&i| ecritures[i])
        .filter(|m| m.sens == Sens::Debit)
        .map(|m| FactureCompta { date: m.date, montant: m.montant, reste: m.montant })
        .collect();
    factures.sort_by_key(|f| f.date);
    let mut credits: f64 =
        client.lignes.iter().map(|&i| ecritures[i]).filter(|m| m.sens == Sens::Credit).map(|m| m.montant).sum();
    for f in &mut factures {
        let regle = credits.min(f.reste);
        f.reste -= regle;
        credits -= regle;
    }
    (factures.into_iter().filter(|f| f.reste > TOLERANCE).collect(), credits.max(0.0))
}

/// Client du compte ERP qui correspond au client de Dokos : tous les mots du
/// nom de Dokos s'y retrouvent (ou tous les siens dans celui de Dokos, s'il en
/// a au moins deux). Le mieux noté, s'il est seul.
fn client_correspondant(nom_dokos: &str, clients: &[ClientCompta]) -> Option<usize> {
    let mots_dokos = mots(nom_dokos);
    if mots_dokos.is_empty() {
        return None;
    }
    let notes: Vec<(usize, usize)> = clients
        .iter()
        .enumerate()
        .filter_map(|(c, client)| {
            let trouves = mots_retrouves(&mots_dokos, &client.mots);
            let inverses = mots_retrouves(&client.mots, &mots_dokos);
            let complet = trouves == mots_dokos.len() || (client.mots.len() >= 2 && inverses == client.mots.len());
            complet.then_some((c, trouves.max(inverses)))
        })
        .collect();
    let meilleure = notes.iter().map(|&(_, n)| n).max()?;
    let meilleurs: Vec<usize> = notes.iter().filter(|&&(_, n)| n == meilleure).map(|&(c, _)| c).collect();
    match meilleurs.as_slice() {
        [c] => Some(*c),
        _ => None,
    }
}

fn detail_compta(factures: &[FactureCompta], avance: f64) -> String {
    let mut parties: Vec<String> = factures
        .iter()
        .map(|f| {
            if (f.montant - f.reste).abs() < TOLERANCE {
                format!("facture du {} de {}", date_courte(f.date), euros(f.montant))
            } else {
                format!("facture du {} de {}, reste {}", date_courte(f.date), euros(f.montant), euros(f.reste))
            }
        })
        .collect();
    if avance > TOLERANCE {
        parties.push(format!("avance de {}", euros(avance)));
    }
    if parties.is_empty() { "soldé".to_owned() } else { parties.join(" ; ") }
}

fn detail_dokos(factures: &[&FactureARapprocher]) -> String {
    if factures.is_empty() {
        return "rien à régler".to_owned();
    }
    factures
        .iter()
        .map(|f| match f.date {
            Some(d) => format!("{} du {}, reste {}", f.id, date_courte(d), euros(f.reste_du)),
            None => format!("{}, reste {}", f.id, euros(f.reste_du)),
        })
        .collect::<Vec<_>>()
        .join(" ; ")
}

/// Mêmes factures restant dues : mêmes dates et mêmes restes, au centime.
fn memes_factures(compta: &[FactureCompta], dokos: &[&FactureARapprocher]) -> bool {
    let centimes = |v: f64| (v * 100.0).round() as i64;
    let mut a: Vec<(Option<Date>, i64)> = compta.iter().map(|f| (Some(f.date), centimes(f.reste))).collect();
    let mut b: Vec<(Option<Date>, i64)> = dokos.iter().map(|f| (f.date, centimes(f.reste_du))).collect();
    a.sort();
    b.sort();
    a == b
}

/// Confronte le compte client ERP aux factures à régler de Dokos.
pub fn controler(compte: &[Mouvement], factures: &[FactureARapprocher]) -> ControleCompteClient {
    let ecritures: Vec<&Mouvement> = compte.iter().filter(|m| m.sens != Sens::Inconnu).collect();
    let mut controle = ControleCompteClient {
        du: ecritures.iter().map(|m| m.date).min(),
        au: ecritures.iter().map(|m| m.date).max(),
        ecritures: ecritures.len(),
        ..ControleCompteClient::default()
    };
    let inconnues = compte.len() - ecritures.len();
    if inconnues > 0 {
        controle.avertissements.push(format!(
            "extrait de compte client : {inconnues} écriture(s) sans débit ni crédit déterminable (solde progressif absent), ignorée(s)"
        ));
    }
    let (clients, sans_nom) = clients_du_compte(&ecritures);
    if sans_nom > 0 {
        controle
            .avertissements
            .push(format!("extrait de compte client : {sans_nom} écriture(s) sans nom de client, ignorée(s)"));
    }
    controle.clients = clients.len();
    controle.reste_compta = ecritures
        .iter()
        .map(|m| match m.sens {
            Sens::Debit => m.montant,
            _ => -m.montant,
        })
        .sum();

    // Factures de Dokos contrôlées : jusqu'à la dernière écriture de l'extrait.
    let controlees: Vec<&FactureARapprocher> = factures
        .iter()
        .filter(|f| match (f.date, controle.au) {
            (Some(d), Some(au)) => d <= au,
            _ => true,
        })
        .collect();
    controle.posterieures = factures.len() - controlees.len();
    if controle.posterieures > 0
        && let Some(au) = controle.au
    {
        controle.avertissements.push(format!(
            "{} facture(s) de Dokos postérieure(s) au {} (dernière écriture de l'extrait) : pas encore en comptabilité, non contrôlée(s)",
            controle.posterieures,
            date_courte(au)
        ));
    }

    // Factures de Dokos par client, rattachées à un client du compte ERP.
    let mut par_client: BTreeMap<&str, Vec<&FactureARapprocher>> = BTreeMap::new();
    for f in &controlees {
        par_client.entry(f.client.as_str()).or_default().push(f);
    }
    let mut dokos_du_client: Vec<Vec<&FactureARapprocher>> = vec![Vec::new(); clients.len()];
    let mut hors_compte: Vec<(String, Vec<&FactureARapprocher>)> = Vec::new();
    for liste in par_client.into_values() {
        let nom = liste[0].nom_client.clone();
        match client_correspondant(&nom, &clients) {
            Some(c) => dokos_du_client[c].extend(liste),
            None => hors_compte.push((nom, liste)),
        }
    }

    for (c, client) in clients.iter().enumerate() {
        let (ouvertes, avance) = lettrer(client, &ecritures);
        let mut dokos = std::mem::take(&mut dokos_du_client[c]);
        dokos.sort_by(|a, b| (a.date, &a.id).cmp(&(b.date, &b.id)));
        let reste_compta: f64 = ouvertes.iter().map(|f| f.reste).sum::<f64>() - avance;
        let reste_dokos: f64 = dokos.iter().map(|f| f.reste_du).sum();
        controle.reste_dokos += reste_dokos;
        let genre = if (reste_compta - reste_dokos).abs() < TOLERANCE {
            if memes_factures(&ouvertes, &dokos) { None } else { Some(GenreConstat::FacturesDifferentes) }
        } else if reste_dokos < TOLERANCE {
            Some(GenreConstat::DuEnComptaSoldeDansDokos)
        } else if reste_compta < TOLERANCE {
            Some(GenreConstat::DuDansDokosSoldeEnCompta)
        } else {
            Some(GenreConstat::ResteDifferent)
        };
        let Some(genre) = genre else {
            controle.concordants += 1;
            continue;
        };
        let nom = dokos.first().map_or_else(|| client.nom.clone(), |f| f.nom_client.clone());
        let date = ouvertes.iter().map(|f| Some(f.date)).chain(dokos.iter().map(|f| f.date)).flatten().min();
        controle.constats.push(Constat {
            genre,
            date,
            client: nom.clone(),
            texte: format!(
                "{nom} — comptabilité : {} ({}) ; Dokos : {} ({})",
                euros(reste_compta),
                detail_compta(&ouvertes, avance),
                euros(reste_dokos),
                detail_dokos(&dokos)
            ),
        });
    }

    for (nom, mut liste) in hors_compte {
        liste.sort_by(|a, b| (a.date, &a.id).cmp(&(b.date, &b.id)));
        let reste: f64 = liste.iter().map(|f| f.reste_du).sum();
        controle.reste_hors_compte += reste;
        controle.constats.push(Constat {
            genre: GenreConstat::HorsCompteErp,
            date: liste.iter().filter_map(|f| f.date).min(),
            client: nom.clone(),
            texte: format!(
                "{nom} — Dokos : {} ({}) ; aucune écriture à ce nom dans le compte ERP",
                euros(reste),
                detail_dokos(&liste)
            ),
        });
    }
    controle.constats.sort_by(|a, b| (a.genre, &a.client).cmp(&(b.genre, &b.client)));
    controle
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rapprochement::releve::analyser_texte;

    /// Extrait de compte client anonymisé, tel que le texte sort du PDF.
    const EXTRAIT: &str = "
Extrait de compte de ERP
Compte Jal N°pièce Libellé Ref. Débit Crédit Solde progressif
41100000 ERP
01/09/2026 VEN Claire PETIT ACC-SINV-2026-01 384,00 384,00
01/09/2026 VEN ANNE GARNIER ACC-SINV-2026-01 73,00 457,00
30/09/2026 REC ANNE GARNIER ACC-SINV-2026-01 10,00 447,00
30/09/2026 REC ANNE GARNIER ACC-SINV-2026-01 63,00 384,00
30/09/2026 REC Claire PETIT ACC-SINV-2026-01 364,00 20,00
01/11/2026 VEN Claire PETIT ACC-SINV-2026-01 364,00 384,00
01/11/2026 VEN Cédric VESPA ACC-SINV-2026-01 91,00 475,00
06/11/2026 ODI 3 VESPA ACC-SINV-2026-01 79,00 396,00
01/11/2026 VEN Julie MARTIN ACC-SINV-2026-01 142,00 538,00
01/11/2026 VEN Paul ROUX ACC-SINV-2026-01 150,00 688,00
Total 41100000 1 204,00 516,00 688,00
";

    fn facture(id: &str, nom: &str, date: &str, reste: f64) -> FactureARapprocher {
        FactureARapprocher {
            id: id.into(),
            client: format!("C-{nom}"),
            nom_client: nom.into(),
            date: Some(date.parse().expect("date")),
            reste_du: reste,
        }
    }

    #[test]
    fn lecture_et_lettrage() {
        let releve = analyser_texte(EXTRAIT);
        assert_eq!(releve.mouvements.len(), 10, "{:?}", releve.mouvements);
        let ecritures: Vec<&Mouvement> = releve.mouvements.iter().collect();
        let (clients, sans_nom) = clients_du_compte(&ecritures);
        assert_eq!(sans_nom, 0);
        // « VESPA » de l'OD rejoint « Cédric VESPA ».
        assert_eq!(clients.len(), 5, "{clients:?}");
        let vespa = clients.iter().find(|c| c.nom == "Cédric VESPA").expect("Vespa");
        assert_eq!(vespa.lignes.len(), 2);
        let (ouvertes, avance) = lettrer(vespa, &ecritures);
        assert_eq!((ouvertes.len(), ouvertes[0].reste, avance), (1, 12.0, 0.0));
        let petit = clients.iter().find(|c| c.nom == "Claire PETIT").expect("Petit");
        let (ouvertes, _) = lettrer(petit, &ecritures);
        assert_eq!(ouvertes.iter().map(|f| f.reste).collect::<Vec<_>>(), [20.0, 364.0], "la plus ancienne d'abord");
    }

    #[test]
    fn constats() {
        let releve = analyser_texte(EXTRAIT);
        let factures = [
            // Même reste, mêmes factures : concordant.
            facture("F-1", "Claire Petit", "2026-09-01", 20.0),
            facture("F-2", "Claire Petit", "2026-11-01", 364.0),
            // Soldée dans les deux : Anne Garnier n'est pas dans Dokos, concordant aussi.
            // Reste différent : 12 € en comptabilité, 91 € dans Dokos.
            facture("F-3", "Cédric Vespa", "2026-11-01", 91.0),
            // Paul Roux doit 150 € en comptabilité, rien dans Dokos.
            // Dû dans Dokos, absent du compte ERP.
            facture("F-4", "Lucie Durand", "2026-10-01", 59.0),
            // Postérieure à l'extrait : non contrôlée.
            facture("F-5", "Lucie Durand", "2026-12-01", 59.0),
            // Même reste, mais pas la même facture (date).
            facture("F-6", "Julie Martin", "2026-10-31", 142.0),
        ];
        let c = controler(&releve.mouvements, &factures);
        assert_eq!((c.clients, c.concordants, c.posterieures), (5, 2, 1));
        assert_eq!(c.reste_compta, 688.0);
        assert_eq!(c.reste_dokos, 20.0 + 364.0 + 91.0 + 142.0);
        assert_eq!(c.reste_hors_compte, 59.0);
        let genres: Vec<GenreConstat> = c.constats.iter().map(|k| k.genre).collect();
        assert_eq!(
            genres,
            [
                GenreConstat::ResteDifferent,
                GenreConstat::DuEnComptaSoldeDansDokos,
                GenreConstat::FacturesDifferentes,
                GenreConstat::HorsCompteErp
            ]
        );
        assert!(c.constats[0].texte.starts_with("Cédric Vespa — comptabilité : 12,00 €"), "{}", c.constats[0].texte);
        assert!(c.constats[0].texte.contains("Dokos : 91,00 € (F-3 du 01/11/2026"), "{}", c.constats[0].texte);
        assert!(c.constats[1].texte.starts_with("Paul ROUX — comptabilité : 150,00 €"), "{}", c.constats[1].texte);
        assert!(c.constats[3].texte.contains("F-4") && !c.constats[3].texte.contains("F-5"));
        assert!(c.avertissements.iter().any(|a| a.contains("postérieure(s) au 06/11/2026")));
    }

    #[test]
    fn homonymes_non_rattaches() {
        let clients = |noms: &[&str]| -> Vec<ClientCompta> {
            noms.iter().map(|n| ClientCompta { nom: (*n).into(), mots: mots(n), lignes: Vec::new() }).collect()
        };
        let compte = clients(&["Julie MARTIN", "Julie Rodriguez Malti"]);
        assert_eq!(client_correspondant("Julie Martin", &compte), Some(0));
        assert_eq!(client_correspondant("Julie RODRIGUEZ MALTI", &compte), Some(1));
        // Un prénom seul ne suffit pas.
        assert_eq!(client_correspondant("Julie", &compte), None);
    }
}
