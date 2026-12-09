//! Rapprochement des lignes du relevé avec les factures, sans IA.
//!
//! Avec le suivi de scolarité et un mois choisi, les règles de [`scolarite`]
//! passent d'abord. Ensuite (ou seul, sans suivi), un moteur par nom et
//! montant, chaque virement et chaque facture ne servant qu'une fois :
//! 1. nom retrouvé et montant égal au reste dû, en préférant le virement du
//!    mois de la facture, puis le plus proche ; deux virements et deux
//!    factures du même montant vont chacun à la facture la plus proche en
//!    date (l'écart total le plus petit l'emporte sur le mois) ;
//! 2. un virement pour deux ou trois factures dont la somme est exacte ;
//! 3. nom retrouvé, montant différent : affecté au plus le reste dû ;
//! 4. montant exact sans nom, seul candidat du mois des deux côtés.
//!
//! Ces règles disent quel client paie et combien. Pour finir, un virement
//! règle la facture la plus ancienne : ce que les virements versent à un
//! client règle ses factures de la plus ancienne à la plus récente, les
//! virements pris dans l'ordre des dates (lettrage à l'ancienneté).
//!
//! Sans suivi, un rapprochement n'est **sûr** que si le nom est dans le
//! libellé, le montant exact et le virement du mois de la facture. Avec le
//! suivi, un virement de la famille réparti exactement sur ses factures est
//! sûr si le payeur règle au moins une des siennes (ou s'il a déjà réglé
//! deux fois l'autre parent) ; ce que le moteur par nom et montant propose
//! hors du suivi est toujours **à vérifier**. Chaque doute est écrit en clair.
//!
//! L'avis de l'IA peut ensuite remplacer une proposition, après des
//! contrôles (virement lié à la famille ou au client, montant disponible,
//! reste dû) : la facture est alors marquée « modifiée par l'IA » et reste à
//! vérifier.
//!
//! Les paiements déjà enregistrés dans Dokos passent avant tout : la part
//! d'une ligne qu'ils ont utilisée n'est plus disponible, et une ligne
//! entièrement utilisée est « déjà dans Dokos ». Ils disent aussi quels
//! clients chaque payeur a déjà réglés : un nom absent du libellé est reconnu
//! si ce payeur a déjà réglé ce client (sûr à partir de deux fois). Un mot du
//! nom qui ne désigne pas ce client (« Nicolas » quand le libellé est celui de
//! Nicolas Chartier) ne suffit pas.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use dokos_core::date::Date;

use super::compta::{self, Reglement};
use super::controle::ReglementCompta;
use super::existants::{self, DejaSaisi, PaiementExistant, Payeur};
use super::factures::FactureARapprocher;
use super::noms::{mot_correspond, mots, mots_retrouves};
use super::releve::{Mouvement, Sens};
use super::scolarite::{self, ResultatSuivi};
use super::suivi::{Suivi, libelle_mois};
use super::{date_courte, de, de_mois, euros, mois_de, mois_des_factures, nom_du_mois};

const TOLERANCE: f64 = 0.005;
/// Candidats examinés pour les combinaisons d'un virement.
const CANDIDATS_COMBINAISON_MAX: usize = 12;
/// Écart maximal, en jours, entre un virement hors du mois et la facture (étape 3).
const ECART_JOURS_MAX: i64 = 45;
/// Même écart pour une facture antérieure au virement : un reste ancien se
/// règle souvent avec un paiement suivant.
const ECART_ANTERIEUR_MAX: i64 = 120;
/// Fois où un payeur doit avoir réglé un client pour qu'un nom absent du
/// libellé ne laisse pas de doute.
const PAYEUR_SUR: usize = 2;
/// Virements candidats montrés à l'assistant IA pour une facture sans famille.
const CANDIDATS_IA_MAX: usize = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Statut {
    Sur,
    AVerifier,
    NonRapproche,
    /// D'après le suivi, le virement règle un autre mois que celui choisi.
    AutreMois,
    /// Ligne de l'autre sens (sortie d'argent) : pas un encaissement.
    Ignore,
    /// Ligne entièrement utilisée par des paiements déjà enregistrés dans Dokos.
    DejaSaisi,
    /// Règlement de facture déjà passé en comptabilité (écriture REC de
    /// l'extrait) : il utilise une partie d'un virement, sans en être un.
    Reglement,
}

impl Statut {
    pub fn libelle(self) -> &'static str {
        match self {
            Self::Sur => "rapproché",
            Self::AVerifier => "à vérifier",
            Self::NonRapproche => "non rapproché",
            Self::AutreMois => "autre mois",
            Self::Ignore => "ignoré",
            Self::DejaSaisi => "déjà dans Dokos",
            Self::Reglement => "règlement comptabilisé",
        }
    }
}

/// Où en est une facture après le rapprochement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatutFacture {
    Reglee,
    AVerifier,
    Partielle,
    SansPaiement,
}

impl StatutFacture {
    pub fn libelle(self) -> &'static str {
        match self {
            Self::Reglee => "réglée",
            Self::AVerifier => "à vérifier",
            Self::Partielle => "réglée en partie",
            Self::SansPaiement => "sans paiement",
        }
    }
}

/// Part d'un virement affectée à une facture.
#[derive(Debug, Clone, PartialEq)]
pub struct Affectation {
    /// Indice dans [`Rapprochement::factures`].
    pub facture: usize,
    pub montant: f64,
}

/// Résultat pour une ligne du relevé.
#[derive(Debug, Clone, PartialEq)]
pub struct LigneRapprochee {
    pub statut: Statut,
    pub affectations: Vec<Affectation>,
    /// Ce que le suivi dit de ce virement (mois et parents), s'il en parle.
    pub suivi: Option<String>,
    /// Pourquoi la ligne est à vérifier ou non rapprochée.
    pub raisons: Vec<String>,
    /// Informations qui ne mettent pas en doute : part déjà enregistrée dans
    /// Dokos, payeur connu.
    pub notes: Vec<String>,
}

impl LigneRapprochee {
    fn libre() -> Self {
        Self {
            statut: Statut::NonRapproche,
            affectations: Vec::new(),
            suivi: None,
            raisons: Vec::new(),
            notes: Vec::new(),
        }
    }

    pub fn montant_affecte(&self) -> f64 {
        self.affectations.iter().map(|a| a.montant).sum()
    }

    /// Suivi, notes puis raisons, en une phrase.
    pub fn explication(&self) -> String {
        self.suivi.iter().chain(&self.notes).chain(&self.raisons).cloned().collect::<Vec<_>>().join(" ; ")
    }
}

/// Avis de l'assistant IA sur une facture à vérifier. Montré à côté de la
/// proposition ; appliqué au fichier s'il passe les contrôles
/// ([`Rapprochement::appliquer_avis`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AvisIa {
    /// Pièce du virement retenu par l'IA (aucune : pas de virement qui convienne).
    pub piece: Option<String>,
    pub montant: Option<f64>,
    pub explication: String,
    /// L'IA retient la même pièce que la proposition.
    pub accord: bool,
    /// L'avis a remplacé la proposition du logiciel.
    pub applique: bool,
    /// Pourquoi l'avis n'a pas été appliqué (contrôle refusé).
    pub refus: Option<String>,
}

/// Règlement de la comptabilité « en comptabilité, absent de Dokos » (contrôle
/// Dokos / comptabilité) dont la facture est encore à régler : proposé dans
/// l'import pour créer ce paiement dans Dokos, à relire (il est déjà en
/// comptabilité). Voir [`reglements_a_saisir`].
#[derive(Debug, Clone, PartialEq)]
pub struct ReglementASaisir {
    pub facture: String,
    pub nom_client: String,
    /// Date du règlement en comptabilité.
    pub date: Date,
    /// Montant du règlement, dans la limite du reste dû.
    pub montant: f64,
    /// Montant du règlement en comptabilité.
    pub montant_compta: f64,
    /// Libellé du règlement en comptabilité (le client).
    pub libelle: String,
    /// Virement du relevé que le règlement utilise, s'il a été trouvé : cité en référence.
    pub mouvement: Option<usize>,
}

/// Règlements « en comptabilité, absent de Dokos » dont la facture est encore
/// à régler dans Dokos : un paiement à créer chacun, dans la limite du reste
/// dû (plusieurs règlements d'une même facture se le partagent). Leurs
/// factures sont à retirer du rapprochement (voir [`Rapprochement::saisir`]).
pub fn reglements_a_saisir(absents: &[ReglementCompta], factures: &[FactureARapprocher]) -> Vec<ReglementASaisir> {
    let mut restes: BTreeMap<&str, f64> = BTreeMap::new();
    let mut a_saisir = Vec::new();
    for r in absents {
        let numero = r.facture.trim();
        let Some(facture) = factures.iter().find(|f| !numero.is_empty() && f.id.eq_ignore_ascii_case(numero)) else {
            continue;
        };
        let reste = restes.entry(facture.id.as_str()).or_insert(facture.reste_du);
        let montant = arrondi(r.montant.min(*reste));
        if montant < TOLERANCE {
            continue;
        }
        *reste = arrondi(*reste - montant);
        a_saisir.push(ReglementASaisir {
            facture: facture.id.clone(),
            nom_client: facture.nom_client.clone(),
            date: r.date,
            montant,
            montant_compta: r.montant,
            libelle: r.client.trim().to_owned(),
            mouvement: None,
        });
    }
    a_saisir
}

impl ReglementASaisir {
    /// Note de la ligne d'import.
    pub fn remarque(&self) -> String {
        let mut texte = format!(
            "À vérifier : règlement déjà en comptabilité (REC du {}, {}, {}) sans paiement dans Dokos : \
             cette ligne le crée dans Dokos. Ne le renvoyez pas à Cegid Loop par l'export du journal de banque, \
             il y serait en double.",
            date_courte(self.date),
            self.libelle,
            euros(self.montant_compta)
        );
        if self.montant < self.montant_compta - TOLERANCE {
            texte.push_str(&format!(" Montant ramené au reste dû de la facture ({}).", euros(self.montant)));
        }
        if self.mouvement.is_none() {
            texte.push_str(" Aucun virement trouvé pour ce règlement.");
        }
        texte
    }

    /// Référence quand aucun virement n'est cité : le règlement de la comptabilité.
    pub fn reference_compta(&self) -> String {
        format!("REC du {} {}", date_courte(self.date), self.libelle)
    }
}

/// Compteurs pour l'affichage.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bilan {
    pub surs: usize,
    pub a_verifier: usize,
    pub non_rapproches: usize,
    pub autre_mois: usize,
    pub ignores: usize,
    pub deja_saisis: usize,
    /// Règlements déjà passés en comptabilité (écritures REC de l'extrait).
    pub reglements: usize,
    pub factures_reglees: usize,
    pub factures_a_verifier: usize,
    pub factures_partielles: usize,
    pub factures_sans_paiement: usize,
    /// Factures dont l'affectation a été changée par l'IA.
    pub modifiees_par_ia: usize,
    pub montant_affecte: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rapprochement {
    pub mouvements: Vec<Mouvement>,
    pub factures: Vec<FactureARapprocher>,
    /// Une par mouvement, dans le même ordre.
    pub lignes: Vec<LigneRapprochee>,
    /// Sens retenu pour les encaissements.
    pub sens_encaissements: Sens,
    /// Mois réglé (1 à 12) : choisi, ou celui de la plupart des factures.
    pub mois: Option<u8>,
    /// Suivi utilisé, s'il y en a un.
    pub suivi: Option<Suivi>,
    /// Famille du suivi reconnue pour chaque mouvement (vide sans suivi).
    pub familles_mouvements: Vec<Option<usize>>,
    /// Famille et parent du suivi pour chaque facture (vide sans suivi).
    pub familles_factures: Vec<Option<(usize, usize)>>,
    /// Par facture : ce qui empêche d'être sûr, d'après le suivi.
    pub notes_factures: Vec<Vec<String>>,
    /// Par facture : second avis de l'assistant IA, s'il a été demandé.
    pub avis: Vec<Option<AvisIa>>,
    /// Par facture : affectation changée par l'IA (lignes en violet dans le fichier).
    pub modifiees_par_ia: Vec<bool>,
    /// Contrôle Dokos / comptabilité, si un grand livre a été fourni.
    pub controle: Option<super::controle::ControleCompta>,
    /// Par mouvement : paiements de Dokos qui l'utilisent déjà.
    pub deja: Vec<Vec<DejaSaisi>>,
    /// Par mouvement : clients que ce payeur a déjà réglés.
    pub payeurs: Vec<Vec<Payeur>>,
    /// Règlements de la comptabilité à créer dans Dokos (hors des factures rapprochées).
    pub a_saisir: Vec<ReglementASaisir>,
    pub avertissements: Vec<String>,
}

struct Contexte<'a> {
    /// Montants disponibles : ce que les paiements de Dokos n'utilisent pas déjà.
    mouvements: &'a [Mouvement],
    factures: &'a [FactureARapprocher],
    mots_mouvements: Vec<Vec<String>>,
    mots_factures: Vec<Vec<String>>,
    /// Mots du nom de chaque client retrouvés dans chaque libellé.
    directs: Vec<Vec<usize>>,
    payeurs: &'a [Vec<Payeur>],
}

impl<'a> Contexte<'a> {
    fn new(mouvements: &'a [Mouvement], factures: &'a [FactureARapprocher], payeurs: &'a [Vec<Payeur>]) -> Self {
        let mots_mouvements: Vec<Vec<String>> = mouvements.iter().map(|m| mots(&m.libelle)).collect();
        let mots_factures: Vec<Vec<String>> = factures.iter().map(|f| mots(&f.nom_client)).collect();
        let directs = mots_mouvements
            .iter()
            .map(|libelle| mots_factures.iter().map(|nom| mots_retrouves(nom, libelle)).collect())
            .collect();
        Self { mouvements, factures, mots_mouvements, mots_factures, directs, payeurs }
    }
}

impl Contexte<'_> {
    /// Mots du libellé `m` qui correspondent à un mot du nom du client `f`.
    fn mots_du_libelle_pour(&self, m: usize, f: usize) -> Vec<usize> {
        let libelle = &self.mots_mouvements[m];
        (0..libelle.len()).filter(|&i| self.mots_factures[f].iter().any(|n| mot_correspond(n, &libelle[i]))).collect()
    }

    /// Le libellé désigne un autre client : le seul mot de ce nom qui y figure
    /// appartient aussi à un autre client dont deux mots au moins y sont
    /// (« Nicolas Maes » face à « VIR NICOLAS CHARTIER »). Deux parents dans
    /// un même libellé (« MME BLANC CHLOE OU M ROSS ») restent reconnus.
    fn libelle_d_un_autre(&self, m: usize, f: usize) -> bool {
        if self.directs[m][f] != 1 {
            return false;
        }
        let siens = self.mots_du_libelle_pour(m, f);
        (0..self.factures.len()).any(|g| {
            self.factures[g].client != self.factures[f].client
                && self.directs[m][g] >= 2
                && siens.iter().all(|i| self.mots_du_libelle_pour(m, g).contains(i))
        })
    }

    /// Le payeur de la ligne a déjà réglé ce client (paiements de Dokos).
    fn payeur(&self, m: usize, f: usize) -> Option<&Payeur> {
        let client = &self.factures[f].client;
        self.payeurs.get(m)?.iter().find(|p| !client.is_empty() && &p.client == client)
    }

    /// Nom du client reconnu dans le libellé, par ses mots (s'ils ne désignent
    /// pas un autre client) ou parce que ce payeur l'a déjà réglé.
    fn nom_reconnu_directement(&self, m: usize, f: usize) -> bool {
        self.directs[m][f] > 0 && !self.libelle_d_un_autre(m, f)
    }

    /// Mots du nom du client retrouvés dans le libellé (1 si seul le payeur le désigne).
    fn nom(&self, m: usize, f: usize) -> usize {
        if self.nom_reconnu_directement(m, f) { self.directs[m][f] } else { usize::from(self.payeur(m, f).is_some()) }
    }

    fn meme_mois(&self, m: usize, f: usize) -> bool {
        self.factures[f].date.is_some_and(|d| mois_de(d) == mois_de(self.mouvements[m].date))
    }

    fn ecart(&self, m: usize, f: usize) -> i64 {
        self.factures[f].date.map_or(0, |d| d.jours_jusqua(self.mouvements[m].date).abs())
    }

    fn egaux(&self, m: usize, f: usize) -> bool {
        (self.mouvements[m].montant - self.factures[f].reste_du).abs() < TOLERANCE
    }

    /// Raisons communes : nom absent (payeur peu connu), virement d'un autre mois.
    fn raisons(&self, m: usize, f: usize) -> Vec<String> {
        let facture = &self.factures[f];
        let mut raisons = Vec::new();
        if !self.nom_reconnu_directement(m, f) {
            match self.payeur(m, f) {
                Some(p) if p.fois >= PAYEUR_SUR => {}
                Some(_) => raisons.push(format!(
                    "{} : nom « {} » absent du libellé ; ce payeur n'a réglé ce client qu'une fois",
                    facture.id, facture.nom_client
                )),
                None => raisons.push(format!("{} : nom « {} » absent du libellé", facture.id, facture.nom_client)),
            }
        }
        if !self.meme_mois(m, f)
            && let Some(date) = facture.date
        {
            raisons.push(format!(
                "{} : virement du {} pour une facture {}",
                facture.id,
                date_courte(self.mouvements[m].date),
                de_mois(date)
            ));
        }
        raisons
    }
}

impl Rapprochement {
    /// Rapproche les lignes du relevé et les factures. Avec `suivi`, le mois
    /// réglé est `mois`, ou à défaut celui de la plupart des factures.
    pub fn calculer(
        mouvements: Vec<Mouvement>,
        factures: Vec<FactureARapprocher>,
        suivi: Option<Suivi>,
        mois: Option<u8>,
    ) -> Self {
        Self::calculer_avec(mouvements, factures, suivi, mois, &[])
    }

    /// Comme [`Self::calculer`], en tenant compte des paiements déjà
    /// enregistrés dans Dokos : lignes déjà utilisées, payeurs connus.
    pub fn calculer_avec(
        mouvements: Vec<Mouvement>,
        factures: Vec<FactureARapprocher>,
        suivi: Option<Suivi>,
        mois: Option<u8>,
        existants: &[PaiementExistant],
    ) -> Self {
        let mut factures = factures;
        let mois = mois.filter(|m| (1..=12).contains(m)).or_else(|| mois_des_factures(&factures));
        // Règlements de l'extrait (journal REC) : hors des virements, rattachés à ceux qu'ils utilisent.
        let sont_reglements: Vec<bool> = mouvements.iter().map(compta::est_reglement).collect();
        let mut deja = existants::rattacher_hors(&mouvements, existants, &sont_reglements);
        let reglements = compta::lettrer(&mouvements, &sont_reglements, existants, &mut deja);
        // Facture réglée en comptabilité sans paiement dans Dokos : écartée, pour ne pas la régler deux fois.
        let reglees_en_compta: Vec<&str> = reglements
            .iter()
            .filter(|r| r.paiement.is_none())
            .map(|r| mouvements[r.mouvement].reference.trim())
            .filter(|f| !f.is_empty())
            .collect();
        let ecartees: Vec<String> = factures
            .iter()
            .filter(|f| reglees_en_compta.iter().any(|x| x.eq_ignore_ascii_case(&f.id)))
            .map(|f| f.id.clone())
            .collect();
        factures.retain(|f| !ecartees.contains(&f.id));
        let payeurs = existants::carnet(&mouvements, existants, &deja);
        // Le moteur ne voit que ce qui reste disponible sur chaque ligne.
        let disponibles: Vec<Mouvement> = mouvements
            .iter()
            .zip(&deja)
            .map(|(m, d)| Mouvement {
                montant: arrondi(m.montant - d.iter().map(|s| s.montant).sum::<f64>()).max(0.0),
                ..m.clone()
            })
            .collect();
        let contexte = Contexte::new(&disponibles, &factures, &payeurs);
        let mut etat = Etat::new(&contexte);
        etat.deja_saisis(&deja);
        etat.reglements(&reglements);
        if !ecartees.is_empty() {
            etat.avertissements.push(format!(
                "{} facture(s) réglée(s) en comptabilité sans paiement dans Dokos, écartée(s) du rapprochement : {}",
                ecartees.len(),
                ecartees.join(", ")
            ));
        }

        etat.choisir_sens();
        let mut resultat_suivi = None;
        match (&suivi, mois) {
            (Some(s), Some(mois)) if !s.familles.is_empty() => {
                let libres: Vec<f64> = (0..disponibles.len())
                    .map(|m| if etat.actives[m] { disponibles[m].montant } else { 0.0 })
                    .collect();
                let encaissements: Vec<bool> = (0..disponibles.len())
                    .map(|m| etat.actives[m] || etat.lignes[m].statut == Statut::DejaSaisi)
                    .collect();
                let e = scolarite::Encaissements {
                    mouvements: &mouvements,
                    disponibles: &libres,
                    encaissements: &encaissements,
                };
                let r = scolarite::rapprocher(&e, &factures, &s.familles, mois, s.derniere_date);
                etat.suivre(&r, s, mois);
                etat.hors_suivi = true;
                etat.familles_m = r.familles_mouvements.clone();
                etat.familles_f = r.familles_factures.iter().map(|f| f.map(|(fi, _)| fi)).collect();
                resultat_suivi = Some(r);
            }
            (Some(_), None) => etat
                .avertissements
                .push("suivi non utilisé : mois des factures inconnu, choisissez le mois à rapprocher".to_owned()),
            (Some(_), Some(_)) => etat.avertissements.push("suivi non utilisé : aucune famille reconnue".to_owned()),
            (None, _) => {}
        }
        etat.exacts();
        etat.combinaisons();
        etat.montants_differents();
        etat.montants_seuls();
        etat.ambiguites();
        etat.anciennete();
        etat.noter_payeurs();
        let Etat { lignes, sens, avertissements, .. } = etat;
        let n = factures.len();
        let (suivi, familles_mouvements, familles_factures, notes_factures) = match resultat_suivi {
            Some(r) => (suivi, r.familles_mouvements, r.familles_factures, r.raisons),
            None => (None, Vec::new(), Vec::new(), vec![Vec::new(); n]),
        };
        Self {
            mouvements,
            factures,
            lignes,
            sens_encaissements: sens,
            mois,
            suivi,
            familles_mouvements,
            familles_factures,
            notes_factures,
            avis: vec![None; n],
            modifiees_par_ia: vec![false; n],
            controle: None,
            deja,
            payeurs,
            a_saisir: Vec::new(),
            avertissements,
        }
    }

    /// Ajoute les paiements à créer pour les règlements de la comptabilité
    /// absents de Dokos ([`reglements_a_saisir`], calculés avant le
    /// rapprochement, sans leurs factures). Chacun cite le virement que le
    /// règlement utilise, quand il a été trouvé.
    pub fn saisir(&mut self, mut a_saisir: Vec<ReglementASaisir>) {
        for s in &mut a_saisir {
            // Part notée par le lettrage des règlements (compta::lettrer) sur le virement utilisé.
            let part = format!("{} du {}", compta::JOURNAL_REGLEMENTS, date_courte(s.date));
            s.mouvement = (0..self.deja.len()).find(|&m| {
                self.deja[m].iter().any(|d| {
                    d.compta
                        && d.paiement.eq_ignore_ascii_case(&part)
                        && d.nom_client.trim() == s.libelle
                        && (d.montant - s.montant_compta).abs() < TOLERANCE
                })
            });
        }
        if !a_saisir.is_empty() {
            self.avertissements.push(format!(
                "{} règlement(s) « en comptabilité, absent de Dokos » proposé(s) dans l'import (en orange) : \
                 déjà en comptabilité, à ne pas renvoyer à Cegid Loop par l'export du journal de banque",
                a_saisir.len()
            ));
        }
        self.a_saisir = a_saisir;
    }

    /// Montant de la ligne `m` que les paiements de Dokos n'utilisent pas déjà.
    pub fn disponible(&self, m: usize) -> f64 {
        let deja: f64 = self.deja.get(m).map_or(0.0, |d| d.iter().map(|s| s.montant).sum());
        arrondi(self.mouvements[m].montant - deja).max(0.0)
    }

    /// Lignes du relevé qui règlent la facture `f`.
    pub fn lignes_de(&self, f: usize) -> Vec<usize> {
        (0..self.lignes.len()).filter(|&m| self.lignes[m].affectations.iter().any(|a| a.facture == f)).collect()
    }

    /// Montant affecté à la facture `f` par la ligne `m`.
    pub fn part(&self, m: usize, f: usize) -> f64 {
        self.lignes[m].affectations.iter().filter(|a| a.facture == f).map(|a| a.montant).sum()
    }

    pub fn statut_facture(&self, f: usize) -> StatutFacture {
        let lignes = self.lignes_de(f);
        let affecte: f64 = lignes.iter().map(|&m| self.part(m, f)).sum();
        if !self.notes_factures.get(f).is_none_or(Vec::is_empty)
            || lignes.iter().any(|&m| self.lignes[m].statut == Statut::AVerifier)
        {
            StatutFacture::AVerifier
        } else if affecte >= self.factures[f].reste_du - TOLERANCE {
            StatutFacture::Reglee
        } else if affecte > TOLERANCE {
            StatutFacture::Partielle
        } else {
            StatutFacture::SansPaiement
        }
    }

    /// Factures à vérifier, dans l'ordre.
    pub fn factures_a_verifier(&self) -> Vec<usize> {
        (0..self.factures.len()).filter(|&f| self.statut_facture(f) == StatutFacture::AVerifier).collect()
    }

    /// Ce qui rend la facture `f` douteuse : notes du suivi, puis raisons des
    /// lignes qui la règlent (celles d'une autre facture exceptées).
    pub fn problemes(&self, f: usize) -> Vec<String> {
        let id = &self.factures[f].id;
        let mut problemes: Vec<String> = self.notes_factures.get(f).cloned().unwrap_or_default();
        for m in self.lignes_de(f) {
            for raison in &self.lignes[m].raisons {
                let propre = raison.strip_prefix(&format!("{id} : ")).map(str::to_owned);
                let commune = !self.factures.iter().any(|g| raison.starts_with(&format!("{} : ", g.id)));
                if let Some(texte) = propre.or_else(|| commune.then(|| raison.clone()))
                    && !problemes.iter().any(|p| texte.contains(p.as_str()))
                {
                    problemes.push(texte);
                }
            }
        }
        problemes
    }

    /// Pièce du (premier) virement proposé pour la facture `f`.
    pub fn piece_proposee(&self, f: usize) -> Option<&str> {
        self.lignes_de(f).first().map(|&m| self.mouvements[m].piece.as_str())
    }

    /// Enregistre le second avis de l'IA ; `accord` est calculé ici.
    pub fn noter_avis(&mut self, f: usize, piece: Option<&str>, montant: Option<f64>, explication: &str) {
        // « BQ3 507 », « pièce 507 » : seul le numéro compte.
        let piece = piece.and_then(|p| {
            let fin: String = p.trim().chars().rev().take_while(char::is_ascii_digit).collect();
            (!fin.is_empty()).then(|| fin.chars().rev().collect::<String>())
        });
        let accord = piece.as_deref() == self.piece_proposee(f);
        if let Some(avis) = self.avis.get_mut(f) {
            *avis = Some(AvisIa {
                piece,
                montant: montant.filter(|m| m.is_finite()),
                explication: explication.trim().chars().take(500).collect(),
                accord,
                applique: false,
                refus: None,
            });
        }
    }

    /// Dossier d'une facture à vérifier, en texte, pour le second avis de l'IA.
    pub fn dossier(&self, f: usize) -> String {
        let facture = &self.factures[f];
        let mois = self.mois.map(|m| format!(" {}", de(nom_du_mois(m)))).unwrap_or_default();
        let mut texte = format!(
            "Facture{mois} : {} — {} — reste dû {}{}\n",
            facture.id,
            facture.nom_client,
            euros(facture.reste_du),
            facture.date.map(|d| format!(" — datée du {}", date_courte(d))).unwrap_or_default()
        );
        let famille = self.familles_factures.get(f).copied().flatten();
        if let Some((fi, _)) = famille {
            let autres: Vec<String> = (0..self.factures.len())
                .filter(|&g| g != f && self.familles_factures.get(g).copied().flatten().is_some_and(|(h, _)| h == fi))
                .map(|g| {
                    let autre = &self.factures[g];
                    format!("{} {} {}", autre.id, autre.nom_client, euros(autre.reste_du))
                })
                .collect();
            if !autres.is_empty() {
                texte.push_str(&format!("Autre(s) facture(s) de la même famille : {}\n", autres.join(", ")));
            }
        }
        let problemes = self.problemes(f);
        if !problemes.is_empty() {
            texte.push_str(&format!("Problème(s) détecté(s) : {}.\n", problemes.join(" ; ")));
        }
        let propositions: Vec<String> = self
            .lignes_de(f)
            .iter()
            .map(|&m| {
                let v = &self.mouvements[m];
                format!("pièce {} du {} pour {}", v.piece, date_courte(v.date), euros(self.part(m, f)))
            })
            .collect();
        texte.push_str(&format!(
            "Proposition du logiciel : {}.\n",
            if propositions.is_empty() { "aucune".to_owned() } else { propositions.join(", ") }
        ));
        if let (Some((fi, _)), Some(suivi)) = (famille, &self.suivi) {
            let fam = &suivi.familles[fi];
            texte.push_str(&format!(
                "\nSuivi de scolarité de la famille (enfant : {}), saisi à la main (peut contenir des erreurs ou un décalage de mois{}) :\n{}\n",
                fam.enfants,
                suivi
                    .derniere_date
                    .map(|d| format!(" ; tenu jusqu'au {}", date_courte(d)))
                    .unwrap_or_default(),
                fam.resume()
            ));
        }
        let (titre, mut candidats) = self.candidats(f);
        candidats.sort_by_key(|&m| (self.mouvements[m].date, m));
        texte.push_str(&format!("\n{titre} :\n"));
        if candidats.is_empty() {
            texte.push_str("- aucun\n");
        }
        for m in candidats {
            let v = &self.mouvements[m];
            let ligne = &self.lignes[m];
            let usage: Vec<String> = ligne
                .affectations
                .iter()
                .map(|a| format!("{} ({})", self.factures[a.facture].id, euros(a.montant)))
                .collect();
            let deja = self.deja.get(m).map(Vec::as_slice).unwrap_or_default();
            let montant = if deja.is_empty() {
                euros(v.montant)
            } else {
                let qui: Vec<String> = deja.iter().map(|s| format!("{} {}", s.nom_client, euros(s.montant))).collect();
                format!(
                    "{} dont {} disponibles (déjà enregistré dans Dokos : {})",
                    euros(v.montant),
                    euros(self.disponible(m)),
                    qui.join(", ")
                )
            };
            let payeur = self
                .payeur_connu(m, f)
                .map(|p| format!(" | ce payeur a déjà réglé {} ({} fois)", p.nom_client, p.fois))
                .unwrap_or_default();
            texte.push_str(&format!(
                "- pièce {} | {} | {} | {}{payeur} | {}{}\n",
                v.piece,
                date_courte(v.date),
                v.libelle,
                montant,
                ligne.statut.libelle(),
                if usage.is_empty() { String::new() } else { format!(" : {}", usage.join(", ")) }
            ));
        }
        texte
    }

    /// Virements à montrer pour la facture `f` : ceux de sa famille (avec le
    /// suivi), sinon ceux qui citent son nom, dont le payeur l'a déjà réglée
    /// ou dont le montant disponible égale son reste dû.
    fn candidats(&self, f: usize) -> (&'static str, Vec<usize>) {
        match self.famille_de_facture(f) {
            Some(fi) if self.suivi.is_some() => {
                let de_la_famille = (0..self.mouvements.len())
                    .filter(|&m| self.familles_mouvements.get(m) == Some(&Some(fi)))
                    .collect();
                ("Virements reçus de cette famille (l'un ou l'autre parent)", de_la_famille)
            }
            _ => {
                let reste_du = self.factures[f].reste_du;
                let candidats = (0..self.mouvements.len())
                    .filter(|&m| {
                        !matches!(self.lignes[m].statut, Statut::Ignore | Statut::DejaSaisi | Statut::Reglement)
                    })
                    .filter(|&m| self.lie(m, f) || (self.disponible(m) - reste_du).abs() < TOLERANCE)
                    .take(CANDIDATS_IA_MAX)
                    .collect();
                ("Virements candidats (nom, payeur connu ou montant)", candidats)
            }
        }
    }

    fn famille_de_facture(&self, f: usize) -> Option<usize> {
        self.familles_factures.get(f).copied().flatten().map(|(fi, _)| fi)
    }

    /// La ligne `m` peut concerner la facture `f` : même famille du suivi,
    /// nom du client dans le libellé, ou payeur qui l'a déjà réglé.
    fn lie(&self, m: usize, f: usize) -> bool {
        let meme_famille =
            self.famille_de_facture(f).is_some_and(|fi| self.familles_mouvements.get(m).copied().flatten() == Some(fi));
        meme_famille
            || mots_retrouves(&mots(&self.factures[f].nom_client), &mots(&self.mouvements[m].libelle)) > 0
            || self.payeur_connu(m, f).is_some()
    }

    /// Part de la ligne `m` qui n'est ni dans Dokos ni affectée ici.
    pub fn restant(&self, m: usize) -> f64 {
        arrondi(self.disponible(m) - self.lignes[m].montant_affecte()).max(0.0)
    }

    /// Factures à soumettre à l'IA : à vérifier, puis sans paiement (ou en
    /// partie) qu'un virement lié encore disponible pourrait régler.
    pub fn factures_pour_ia(&self) -> Vec<usize> {
        let mut liste = self.factures_a_verifier();
        liste.extend((0..self.factures.len()).filter(|&f| {
            matches!(self.statut_facture(f), StatutFacture::SansPaiement | StatutFacture::Partielle)
                && (0..self.mouvements.len()).any(|m| {
                    !matches!(self.lignes[m].statut, Statut::Ignore | Statut::DejaSaisi | Statut::Reglement)
                        && self.restant(m) > TOLERANCE
                        && self.lie(m, f)
                })
        }));
        liste
    }

    /// Refait le lettrage à l'ancienneté, après les corrections de l'IA : ce
    /// qu'un virement verse à un client règle toujours ses factures de la plus
    /// ancienne à la plus récente. Signale aussi la part d'un virement restée
    /// sans facture.
    pub fn lettrer_a_l_anciennete(&mut self) {
        let disponibles: Vec<f64> = (0..self.mouvements.len()).map(|m| self.disponible(m)).collect();
        lettrer_a_l_anciennete(&self.mouvements, &self.factures, &disponibles, &mut self.lignes);
    }

    /// Applique l'avis de l'IA sur la facture `f` s'il passe les contrôles :
    /// virement connu et lié à la famille ou au client, montant disponible,
    /// pas plus que le reste dû. Un virement qui règle déjà la facture garde
    /// les autres virements de la facture : seule sa part peut changer. Un
    /// autre virement remplace la proposition du logiciel. La ligne reste à
    /// vérifier. Renvoie vrai si le fichier change.
    pub fn appliquer_avis(&mut self, f: usize) -> bool {
        let Some(avis) = self.avis.get(f).cloned().flatten() else { return false };
        let actuelles: Vec<usize> = self.lignes_de(f);
        let id = self.factures[f].id.clone();
        let cible = match &avis.piece {
            None => None,
            Some(piece) => match self.controler_avis(f, piece, avis.montant) {
                Ok(cible) => Some(cible),
                Err(refus) => {
                    if let Some(Some(a)) = self.avis.get_mut(f) {
                        a.refus = Some(refus);
                    }
                    return false;
                }
            },
        };
        let inchange = match cible {
            None => actuelles.is_empty(),
            Some((m, montant)) => actuelles.contains(&m) && (self.part(m, f) - montant).abs() < TOLERANCE,
        };
        if inchange {
            return false;
        }
        // Virement qui règle déjà la facture, part différente : seule cette part change ; les
        // autres virements de la facture restent (l'IA n'en cite qu'un).
        let retirees: Vec<usize> = match cible {
            Some((m, montant)) if actuelles.contains(&m) => {
                let autres: f64 = actuelles.iter().filter(|&&n| n != m).map(|&n| self.part(n, f)).sum();
                if autres + montant > self.factures[f].reste_du + TOLERANCE {
                    let refus = format!(
                        "{} et les autres virements de la facture ({}) dépassent le reste dû ({})",
                        euros(montant),
                        euros(autres),
                        euros(self.factures[f].reste_du)
                    );
                    if let Some(Some(a)) = self.avis.get_mut(f) {
                        a.refus = Some(refus);
                    }
                    return false;
                }
                vec![m]
            }
            _ => actuelles,
        };
        let corrigee = cible.map(|(m, _)| m);
        for m in retirees {
            let ligne = &mut self.lignes[m];
            ligne.affectations.retain(|a| a.facture != f);
            if Some(m) == corrigee {
                // Même virement, part corrigée : la raison « affecté par l'IA » suit.
                continue;
            }
            if ligne.affectations.is_empty() {
                ligne.statut = Statut::NonRapproche;
                ligne.raisons.push(format!("{id} : proposition retirée par l'IA"));
            } else {
                ligne.statut = Statut::AVerifier;
                ligne.raisons.push(format!("{id} : répartition changée par l'IA"));
            }
        }
        if let Some((m, montant)) = cible {
            let ligne = &mut self.lignes[m];
            ligne.affectations.push(Affectation { facture: f, montant: arrondi(montant) });
            ligne.statut = Statut::AVerifier;
            ligne.raisons.push(format!("{id} : affecté par l'IA — {}", avis.explication));
        }
        self.modifiees_par_ia[f] = true;
        if let Some(Some(a)) = self.avis.get_mut(f) {
            a.applique = true;
        }
        true
    }

    /// Ligne et montant retenus par l'IA, ou la raison du refus.
    fn controler_avis(&self, f: usize, piece: &str, montant: Option<f64>) -> Result<(usize, f64), String> {
        let m = (0..self.mouvements.len())
            .find(|&m| {
                self.mouvements[m].piece == piece
                    && !matches!(self.lignes[m].statut, Statut::Ignore | Statut::Reglement)
            })
            .ok_or_else(|| format!("pièce {piece} absente du relevé"))?;
        if self.lignes[m].statut == Statut::DejaSaisi {
            return Err(format!("pièce {piece} déjà entièrement enregistrée dans Dokos"));
        }
        let autre_famille = match (self.familles_mouvements.get(m).copied().flatten(), self.famille_de_facture(f)) {
            (Some(a), Some(b)) => a != b,
            (Some(_), None) => true,
            _ => false,
        };
        if autre_famille || !self.lie(m, f) {
            return Err(format!("pièce {piece} sans lien avec ce client ni sa famille"));
        }
        let montant = montant.filter(|v| *v > TOLERANCE).ok_or_else(|| "montant absent".to_owned())?;
        let reste_du = self.factures[f].reste_du;
        if montant > reste_du + TOLERANCE {
            return Err(format!("{} dépasse le reste dû ({})", euros(montant), euros(reste_du)));
        }
        let libre = self.restant(m) + self.part(m, f);
        if montant > libre + TOLERANCE {
            return Err(format!(
                "{} dépasse ce qui reste disponible sur la pièce {piece} ({})",
                euros(montant),
                euros(libre)
            ));
        }
        Ok((m, montant))
    }

    /// Le payeur de la ligne `m` a déjà réglé le client de la facture `f`.
    pub fn payeur_connu(&self, m: usize, f: usize) -> Option<&Payeur> {
        let client = &self.factures[f].client;
        self.payeurs.get(m)?.iter().find(|p| !client.is_empty() && &p.client == client)
    }

    pub fn bilan(&self) -> Bilan {
        let mut bilan = Bilan::default();
        for ligne in &self.lignes {
            match ligne.statut {
                Statut::Sur => bilan.surs += 1,
                Statut::AVerifier => bilan.a_verifier += 1,
                Statut::NonRapproche => bilan.non_rapproches += 1,
                Statut::AutreMois => bilan.autre_mois += 1,
                Statut::Ignore => bilan.ignores += 1,
                Statut::DejaSaisi => bilan.deja_saisis += 1,
                Statut::Reglement => bilan.reglements += 1,
            }
            bilan.montant_affecte += ligne.montant_affecte();
        }
        bilan.montant_affecte = arrondi(bilan.montant_affecte);
        for f in 0..self.factures.len() {
            match self.statut_facture(f) {
                StatutFacture::Reglee => bilan.factures_reglees += 1,
                StatutFacture::AVerifier => bilan.factures_a_verifier += 1,
                StatutFacture::Partielle => bilan.factures_partielles += 1,
                StatutFacture::SansPaiement => bilan.factures_sans_paiement += 1,
            }
        }
        bilan.modifiees_par_ia = self.modifiees_par_ia.iter().filter(|&&m| m).count();
        bilan
    }
}

fn arrondi(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

struct Etat<'a> {
    c: &'a Contexte<'a>,
    lignes: Vec<LigneRapprochee>,
    /// Lignes prises en compte (encaissements).
    actives: Vec<bool>,
    /// Lignes que le suivi attribue à un autre usage : hors du moteur par nom et montant.
    reservees: Vec<bool>,
    /// Reste à affecter par facture.
    reste: Vec<f64>,
    /// Facture déjà touchée par un rapprochement.
    touchee: Vec<bool>,
    /// Rapprochements exacts (étape 1), pour signaler les doublons possibles.
    exacts: Vec<(usize, usize)>,
    /// Le suivi est passé : ce que propose le moteur par nom et montant est à vérifier.
    hors_suivi: bool,
    /// Famille du suivi de chaque ligne et de chaque facture (vide sans suivi) :
    /// une ligne d'une famille ne règle jamais la facture d'une autre.
    familles_m: Vec<Option<usize>>,
    familles_f: Vec<Option<usize>>,
    sens: Sens,
    avertissements: Vec<String>,
}

impl<'a> Etat<'a> {
    fn new(c: &'a Contexte<'a>) -> Self {
        Self {
            c,
            lignes: vec![LigneRapprochee::libre(); c.mouvements.len()],
            actives: vec![true; c.mouvements.len()],
            reservees: vec![false; c.mouvements.len()],
            reste: c.factures.iter().map(|f| f.reste_du).collect(),
            touchee: vec![false; c.factures.len()],
            exacts: Vec::new(),
            hors_suivi: false,
            familles_m: Vec::new(),
            familles_f: Vec::new(),
            sens: Sens::Inconnu,
            avertissements: Vec::new(),
        }
    }

    fn libre(&self, m: usize) -> bool {
        self.actives[m] && !self.reservees[m] && self.lignes[m].affectations.is_empty()
    }

    /// La ligne `m` peut régler la facture `f` : sa famille du suivi, si elle
    /// en a une, est celle de la facture (le prénom « Julie » d'une autre
    /// famille ne suffit jamais).
    fn compatible(&self, m: usize, f: usize) -> bool {
        match self.familles_m.get(m).copied().flatten() {
            Some(fi) => self.familles_f.get(f).copied().flatten() == Some(fi),
            None => true,
        }
    }

    fn affecter(&mut self, m: usize, f: usize, montant: f64) {
        let montant = arrondi(montant);
        self.lignes[m].affectations.push(Affectation { facture: f, montant });
        self.reste[f] -= montant;
        self.touchee[f] = true;
    }

    fn marquer(&mut self, m: usize, sur: bool, mut raisons: Vec<String>) {
        if self.hors_suivi {
            raisons.push("proposé d'après le nom et le montant : le suivi ne l'explique pas".to_owned());
        }
        let ligne = &mut self.lignes[m];
        ligne.statut = if sur && raisons.is_empty() { Statut::Sur } else { Statut::AVerifier };
        ligne.raisons.extend(raisons);
    }

    /// Lignes déjà utilisées par des paiements de Dokos : entièrement, elles
    /// sortent du rapprochement ; en partie, seul le reste peut servir.
    fn deja_saisis(&mut self, deja: &[Vec<DejaSaisi>]) {
        let c = self.c;
        for (m, paiements) in deja.iter().enumerate().filter(|(_, d)| !d.is_empty()) {
            let qui = |compta: bool| -> Vec<String> {
                paiements
                    .iter()
                    .filter(|s| s.compta == compta)
                    .map(|s| {
                        let brouillon = if s.brouillon { ", brouillon" } else { "" };
                        format!("{} ({}, {}{brouillon})", s.paiement, s.nom_client, euros(s.montant))
                    })
                    .collect()
            };
            let (dans_dokos, en_compta) = (qui(false), qui(true));
            let mut parties = Vec::new();
            if !dans_dokos.is_empty() {
                parties.push(format!("déjà dans Dokos : {}", dans_dokos.join(", ")));
            }
            if !en_compta.is_empty() {
                parties.push(format!("réglé en comptabilité, absent de Dokos : {}", en_compta.join(", ")));
            }
            let texte = parties.join(" ; ");
            if c.mouvements[m].montant < TOLERANCE {
                self.actives[m] = false;
                self.lignes[m].statut = Statut::DejaSaisi;
                self.lignes[m].notes.push(texte);
            } else {
                self.lignes[m].notes.push(format!("{texte} ; reste {} disponible", euros(c.mouvements[m].montant)));
            }
        }
    }

    /// Règlements de l'extrait (journal REC) : hors du rapprochement, avec le
    /// virement qu'ils utilisent ; ceux sans virement trouvé sont signalés.
    fn reglements(&mut self, reglements: &[Reglement]) {
        let c = self.c;
        let mut sans_virement = 0;
        let mut absents_de_dokos = 0;
        for r in reglements {
            let m = r.mouvement;
            self.actives[m] = false;
            self.lignes[m].statut = Statut::Reglement;
            let reference = &c.mouvements[m].reference;
            let facture = if reference.is_empty() { String::new() } else { format!("{reference} : ") };
            let dokos = match &r.paiement {
                Some(p) => format!("paiement {p} dans Dokos"),
                None => {
                    absents_de_dokos += 1;
                    "absent de Dokos".to_owned()
                }
            };
            match r.ligne {
                Some(l) => {
                    let v = &c.mouvements[l];
                    let comment = match r.par {
                        Some(compta::Rattachement::Somme) => ", somme exacte du jour",
                        _ => "",
                    };
                    let piece = format!("{} {}", v.journal, v.piece);
                    self.lignes[m].notes.push(format!(
                        "{facture}virement {} du {}{comment} ; {dokos}",
                        piece.trim(),
                        date_courte(v.date)
                    ));
                }
                None => {
                    sans_virement += 1;
                    self.lignes[m].raisons.push(format!(
                        "{facture}aucun virement trouvé (nom à {} jours près, ou somme exacte le même jour) ; {dokos}",
                        compta::ECART_JOURS_MAX
                    ));
                }
            }
        }
        if !reglements.is_empty() {
            self.avertissements.push(format!(
                "{} règlement(s) déjà passé(s) en comptabilité (journal {}) : la part des virements qu'ils utilisent n'est plus proposée",
                reglements.len(),
                compta::JOURNAL_REGLEMENTS
            ));
        }
        if sans_virement > 0 {
            self.avertissements
                .push(format!("{sans_virement} règlement(s) de la comptabilité sans virement trouvé : à vérifier"));
        }
        if absents_de_dokos > 0 {
            self.avertissements.push(format!(
                "{absents_de_dokos} règlement(s) de la comptabilité sans paiement dans Dokos : à créer dans Dokos \
                 (proposés dans l'import quand leur facture est encore due)"
            ));
        }
    }

    /// Payeur connu (au moins deux fois) d'un client dont le nom est absent du
    /// libellé : noté, sans mettre en doute.
    fn noter_payeurs(&mut self) {
        let c = self.c;
        for m in 0..self.lignes.len() {
            let mut notes = Vec::new();
            for a in &self.lignes[m].affectations {
                if c.nom_reconnu_directement(m, a.facture) {
                    continue;
                }
                if let Some(p) = c.payeur(m, a.facture).filter(|p| p.fois >= PAYEUR_SUR) {
                    notes.push(format!("payeur connu : a déjà réglé {} ({} fois)", p.nom_client, p.fois));
                }
            }
            self.lignes[m].notes.extend(notes);
        }
    }

    /// Encaissements : le sens dont les libellés citent le plus de clients.
    /// Les lignes de l'autre sens, et celles sans montant, sont ignorées.
    fn choisir_sens(&mut self) {
        let c = self.c;
        let hors_reglements = |m: &usize| self.lignes[*m].statut != Statut::Reglement;
        let compte = |sens: Sens| {
            (0..c.mouvements.len())
                .filter(hors_reglements)
                .filter(|&m| c.mouvements[m].sens == sens)
                .filter(|&m| (0..c.factures.len()).any(|f| c.nom(m, f) > 0))
                .count()
        };
        let lignes = |sens: Sens| {
            (0..c.mouvements.len()).filter(hors_reglements).filter(|&m| c.mouvements[m].sens == sens).count()
        };
        let (credit, debit) = (compte(Sens::Credit), compte(Sens::Debit));
        self.sens = match (credit, debit) {
            (0, 0) if lignes(Sens::Credit) == 0 && lignes(Sens::Debit) == 0 => Sens::Inconnu,
            (0, 0) => {
                if lignes(Sens::Credit) >= lignes(Sens::Debit) {
                    Sens::Credit
                } else {
                    Sens::Debit
                }
            }
            (credit, debit) if credit >= debit => Sens::Credit,
            _ => Sens::Debit,
        };
        let mut ignorees = 0;
        for (m, mouvement) in c.mouvements.iter().enumerate() {
            if matches!(self.lignes[m].statut, Statut::DejaSaisi | Statut::Reglement) {
                continue;
            }
            let oppose = mouvement.sens != Sens::Inconnu && self.sens != Sens::Inconnu && mouvement.sens != self.sens;
            if oppose || mouvement.montant < TOLERANCE {
                self.actives[m] = false;
                self.lignes[m].statut = Statut::Ignore;
            }
            if oppose {
                self.lignes[m].raisons.push(format!(
                    "{} : sens opposé aux encaissements ({})",
                    mouvement.sens.libelle(),
                    self.sens.libelle()
                ));
                ignorees += 1;
            }
        }
        if ignorees > 0 {
            self.avertissements.push(format!(
                "{ignorees} ligne(s) au {} ignorée(s) : les encaissements du relevé sont au {}",
                if self.sens == Sens::Credit { "débit" } else { "crédit" },
                self.sens.libelle()
            ));
        }
    }

    /// Règles du suivi : propositions, statut et explication de chaque ligne.
    fn suivre(&mut self, r: &ResultatSuivi, suivi: &Suivi, mois: u8) {
        let c = self.c;
        for (f, proposition) in r.propositions.iter().enumerate() {
            if let Some(p) = proposition {
                self.affecter(p.mouvement, f, p.montant);
            }
        }
        // Ce que le suivi dit de chaque virement : (famille, parent, mois).
        let mut usages: Vec<Vec<(usize, usize, u8)>> = vec![Vec::new(); c.mouvements.len()];
        for (fi, famille) in suivi.familles.iter().enumerate() {
            for (i, lien) in r.liens[fi].iter().enumerate() {
                if let Some(lien) = lien {
                    let s = &famille.montants[i];
                    usages[lien.mouvement].push((fi, s.parent, s.mois));
                }
            }
        }
        for (m, usage) in usages.iter().enumerate() {
            if !self.actives[m] {
                continue;
            }
            if let Some(&(fi, _, _)) = usage.first() {
                let famille = &suivi.familles[fi];
                let parts: Vec<String> = usage
                    .iter()
                    .map(|&(_, p, mois)| {
                        let parent = &famille.parents[p];
                        format!("{} de {} {}", libelle_mois(mois), parent.prenom, parent.nom)
                    })
                    .collect();
                self.lignes[m].suivi = Some(format!("suivi (enfant {}) : {}", famille.enfants, parts.join(", ")));
            }
            let posterieur = suivi.derniere_date.is_none_or(|d| c.mouvements[m].date > d);
            if !self.lignes[m].affectations.is_empty() {
                let mut raisons = match r.familiales[m] {
                    Some(fam) => self.raisons_familiale(m, &fam, suivi),
                    None => Vec::new(),
                };
                let douteuses: Vec<usize> = self.lignes[m]
                    .affectations
                    .iter()
                    .map(|a| a.facture)
                    .filter(|&f| !r.raisons[f].is_empty())
                    .collect();
                for f in douteuses {
                    raisons.push(format!("{} : {}", c.factures[f].id, r.raisons[f].join(" ; ")));
                }
                self.lignes[m].statut = if raisons.is_empty() { Statut::Sur } else { Statut::AVerifier };
                self.lignes[m].raisons.extend(raisons);
            } else if let Some((f, juste)) = self.facture_decalee(m, usage, r) {
                // Le suivi le note pour un mois déjà réglé (décalage d'un paiement en retard) :
                // la facture ouverte de la famille du même montant, sinon la plus ancienne du
                // parent noté, à vérifier.
                self.affecter(m, f, c.factures[f].reste_du.min(c.mouvements[m].montant));
                self.lignes[m].statut = Statut::AVerifier;
                let mois_notes: Vec<String> = usage.iter().map(|&(_, _, mo)| libelle_mois(mo)).collect();
                let pour = if juste {
                    "cette facture ouverte de même montant (mois décalé ?)"
                } else {
                    "la facture ouverte la plus ancienne de ce parent"
                };
                self.lignes[m].raisons.push(format!(
                    "{} : le suivi note ce virement pour {} ; proposé pour {pour}",
                    c.factures[f].id,
                    mois_notes.join(", ")
                ));
            } else if !usage.is_empty() {
                self.reservees[m] = true;
                if usage.iter().all(|u| u.2 != mois) {
                    self.lignes[m].statut = Statut::AutreMois;
                } else {
                    let texte = format!("aucune facture à régler {} pour ce parent", de(nom_du_mois(mois)));
                    self.lignes[m].raisons.push(texte);
                }
            } else if let Some(fi) = r.familles_mouvements[m] {
                let texte = format!(
                    "famille {} : virement {} ; aucune facture de la famille à régler",
                    de(&suivi.familles[fi].enfants),
                    if posterieur { "postérieur au suivi" } else { "absent du suivi" }
                );
                self.lignes[m].raisons.push(texte);
            } else {
                self.lignes[m].raisons.push("aucune famille du suivi reconnue dans le libellé".to_owned());
            }
        }
    }

    /// Ligne que le suivi attribue à un mois sans facture ouverte (déjà réglé
    /// dans Dokos, ou noté avec un mois de décalage) : la facture ouverte de la
    /// même famille dont le reste dû égale ce qui reste disponible sur la ligne,
    /// sinon la plus ancienne du parent noté (le lettrage à l'ancienneté répartit
    /// ensuite). Le booléen dit si le montant tombe juste.
    fn facture_decalee(&self, m: usize, usage: &[(usize, usize, u8)], r: &ResultatSuivi) -> Option<(usize, bool)> {
        let c = self.c;
        let &(fi, parent, _) = usage.first()?;
        let disponible = c.mouvements[m].montant;
        if disponible < TOLERANCE {
            return None;
        }
        let de_la_famille =
            |f: usize| !self.touchee[f] && r.familles_factures.get(f).copied().flatten().is_some_and(|(g, _)| g == fi);
        if let Some(f) =
            (0..c.factures.len()).find(|&f| de_la_famille(f) && (c.factures[f].reste_du - disponible).abs() < TOLERANCE)
        {
            return Some((f, true));
        }
        (0..c.factures.len())
            .filter(|&f| de_la_famille(f) && r.familles_factures[f].is_some_and(|(_, p)| p == parent))
            .min_by_key(|&f| (c.factures[f].date.is_none(), c.factures[f].date, f))
            .map(|f| (f, false))
    }

    /// Virement de la famille réparti sur ses factures (règle 4 du suivi) :
    /// note sur son origine, et ce qui empêche d'être sûr.
    fn raisons_familiale(&mut self, m: usize, fam: &scolarite::Familiale, suivi: &Suivi) -> Vec<String> {
        let c = self.c;
        let enfants = de(&suivi.familles[fam.famille].enfants);
        let mut raisons = Vec::new();
        if fam.posterieure {
            let jusqua = suivi.derniere_date.map(|d| format!(", tenu jusqu'au {}", date_courte(d))).unwrap_or_default();
            self.lignes[m].suivi =
                Some(format!("famille {enfants} : virement postérieur au suivi{jusqua}, réparti sur ses factures"));
        } else {
            raisons.push(format!("famille {enfants} : virement absent du suivi"));
        }
        if fam.ambigue {
            raisons.push("une autre répartition entre les factures des parents était possible".to_owned());
        }
        let affectations = self.lignes[m].affectations.clone();
        if fam.excedent > TOLERANCE {
            raisons.push(format!(
                "virement de {} pour {} affecté(s) : {} non affecté(s) (avance ?)",
                euros(c.mouvements[m].montant),
                euros(affectations.iter().map(|a| a.montant).sum::<f64>()),
                euros(fam.excedent)
            ));
        }
        for a in &affectations {
            let facture = &c.factures[a.facture];
            if a.montant < facture.reste_du - TOLERANCE {
                raisons.push(format!(
                    "{} : paiement partiel, {} sur un reste dû de {}",
                    facture.id,
                    euros(a.montant),
                    euros(facture.reste_du)
                ));
            }
        }
        // Le payeur règle au moins une de ses factures : les autres sont celles de l'autre parent.
        if !affectations.iter().any(|a| c.nom_reconnu_directement(m, a.facture)) {
            for a in &affectations {
                let facture = &c.factures[a.facture];
                match c.payeur(m, a.facture) {
                    Some(p) if p.fois >= PAYEUR_SUR => {}
                    Some(_) => raisons.push(format!(
                        "{} : payé par l'autre parent (« {} » absent du libellé) ; ce payeur ne l'a réglé qu'une fois",
                        facture.id, facture.nom_client
                    )),
                    None => raisons.push(format!(
                        "{} : payé par l'autre parent (« {} » absent du libellé)",
                        facture.id, facture.nom_client
                    )),
                }
            }
        }
        raisons
    }

    /// Étape 1 : nom et montant exacts.
    fn exacts(&mut self) {
        let c = self.c;
        let mut candidats = Vec::new();
        for m in (0..c.mouvements.len()).filter(|&m| self.libre(m)) {
            for f in (0..c.factures.len()).filter(|&f| !self.touchee[f] && c.egaux(m, f) && self.compatible(m, f)) {
                let nom = c.nom(m, f);
                if nom == 0 {
                    continue;
                }
                candidats.push(((c.meme_mois(m, f), nom.min(2), Reverse(c.ecart(m, f)), Reverse(m), Reverse(f)), m, f));
            }
        }
        candidats.sort_by_key(|a| Reverse(a.0));
        let mut pris_m = vec![false; c.mouvements.len()];
        let mut pris_f = vec![false; c.factures.len()];
        let mut paires = Vec::new();
        for (_, m, f) in candidats {
            if pris_m[m] || pris_f[f] {
                continue;
            }
            pris_m[m] = true;
            pris_f[f] = true;
            paires.push((m, f));
        }
        self.plus_proches_en_date(&mut paires);
        for (m, f) in paires {
            self.affecter(m, f, c.factures[f].reste_du);
            self.marquer(m, c.meme_mois(m, f), c.raisons(m, f));
            self.exacts.push((m, f));
        }
    }

    /// Deux virements et deux factures du même montant : chaque virement va
    /// à la facture la plus proche en date. Deux paires sont échangées si
    /// l'écart total en jours diminue, que chaque virement peut régler
    /// l'autre facture (même montant, nom au moins aussi bien reconnu,
    /// famille compatible) et que les deux factures sont datées.
    fn plus_proches_en_date(&self, paires: &mut [(usize, usize)]) {
        let c = self.c;
        let niveau = |m: usize, f: usize| c.nom(m, f).min(2);
        let echangeable = |(m1, f1): (usize, usize), (m2, f2): (usize, usize)| {
            c.factures[f1].date.is_some()
                && c.factures[f2].date.is_some()
                && c.egaux(m1, f2)
                && c.egaux(m2, f1)
                && self.compatible(m1, f2)
                && self.compatible(m2, f1)
                && niveau(m1, f2) > 0
                && niveau(m2, f1) > 0
                && niveau(m1, f2) >= niveau(m1, f1)
                && niveau(m2, f1) >= niveau(m2, f2)
                && c.ecart(m1, f2) + c.ecart(m2, f1) < c.ecart(m1, f1) + c.ecart(m2, f2)
        };
        // L'écart total diminue à chaque échange : la boucle s'arrête.
        let n = paires.len();
        let mut change = true;
        while change {
            change = false;
            for (i, j) in (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j))) {
                if echangeable(paires[i], paires[j]) {
                    let (f_i, f_j) = (paires[i].1, paires[j].1);
                    paires[i].1 = f_j;
                    paires[j].1 = f_i;
                    change = true;
                }
            }
        }
    }

    /// Étape 2 : un virement pour plusieurs factures (somme exacte).
    fn combinaisons(&mut self) {
        let c = self.c;
        for m in 0..c.mouvements.len() {
            if !self.libre(m) {
                continue;
            }
            let montant = c.mouvements[m].montant;
            let mut candidats: Vec<(usize, usize)> = (0..c.factures.len())
                .filter(|&f| !self.touchee[f] && c.factures[f].reste_du < montant - TOLERANCE && self.compatible(m, f))
                .map(|f| (f, c.nom(m, f)))
                .filter(|&(_, nom)| nom > 0)
                .collect();
            if candidats.len() < 2 {
                continue;
            }
            candidats.sort_by_key(|&(f, nom)| (Reverse(nom), Reverse(c.meme_mois(m, f)), c.ecart(m, f)));
            candidats.truncate(CANDIDATS_COMBINAISON_MAX);
            let Some(choix) = meilleure_combinaison(
                &candidats,
                |f| c.factures[f].reste_du,
                montant,
                |f| usize::from(c.meme_mois(m, f)),
            ) else {
                continue;
            };
            let mut raisons = Vec::new();
            let mut sur = true;
            for &(f, _) in &choix {
                self.affecter(m, f, c.factures[f].reste_du);
                sur &= c.meme_mois(m, f);
                raisons.extend(c.raisons(m, f));
            }
            self.lignes[m].raisons.push(format!("un virement pour {} factures, somme exacte", choix.len()));
            self.marquer(m, sur, raisons);
        }
    }

    /// Étape 3 : nom retrouvé, montant différent. Un virement plus grand
    /// que la facture peut en régler d'autres du même nom.
    fn montants_differents(&mut self) {
        let c = self.c;
        let libres_avant: Vec<bool> = (0..c.mouvements.len()).map(|m| self.libre(m)).collect();
        let mut candidats = Vec::new();
        for m in (0..c.mouvements.len()).filter(|&m| libres_avant[m]) {
            for f in (0..c.factures.len()).filter(|&f| !self.touchee[f] && self.compatible(m, f)) {
                let anterieure = c.factures[f].date.is_some_and(|d| d <= c.mouvements[m].date);
                let limite = if anterieure { ECART_ANTERIEUR_MAX } else { ECART_JOURS_MAX };
                if !c.meme_mois(m, f) && c.ecart(m, f) > limite {
                    continue;
                }
                let nom = c.nom(m, f);
                if nom == 0 {
                    continue;
                }
                // Une facture que le virement solde entièrement passe avant un paiement partiel.
                let soldee = c.factures[f].reste_du <= c.mouvements[m].montant + TOLERANCE;
                candidats.push(((c.meme_mois(m, f), nom.min(2), soldee, Reverse(c.ecart(m, f)), Reverse(m)), m, f));
            }
        }
        candidats.sort_by_key(|a| Reverse(a.0));
        for (_, m, f) in candidats {
            let dispo = c.mouvements[m].montant - self.lignes[m].montant_affecte();
            if self.touchee[f] || dispo < TOLERANCE {
                continue;
            }
            let montant = dispo.min(self.reste[f]);
            self.affecter(m, f, montant);
            let mut raisons = c.raisons(m, f);
            if montant < c.factures[f].reste_du - TOLERANCE {
                raisons.push(format!(
                    "{} : paiement partiel, {} sur un reste dû de {}",
                    c.factures[f].id,
                    euros(montant),
                    euros(c.factures[f].reste_du)
                ));
            }
            self.marquer(m, false, raisons);
        }
        // Excédent des virements de cette étape, signalé une fois toutes les factures servies.
        for m in (0..c.mouvements.len()).filter(|&m| libres_avant[m]) {
            let ligne = &self.lignes[m];
            if ligne.affectations.is_empty() {
                continue;
            }
            let affecte = ligne.montant_affecte();
            let excedent = c.mouvements[m].montant - affecte;
            if excedent > TOLERANCE {
                let texte = format!(
                    "virement de {} pour {} affecté(s) : {} non affecté(s)",
                    euros(c.mouvements[m].montant),
                    euros(affecte),
                    euros(excedent)
                );
                self.lignes[m].raisons.push(texte);
            }
        }
    }

    /// Étape 4 : montant exact sans nom, seul candidat du mois des deux côtés.
    fn montants_seuls(&mut self) {
        let c = self.c;
        let libres: Vec<usize> = (0..c.mouvements.len()).filter(|&m| self.libre(m)).collect();
        let restantes: Vec<usize> = (0..c.factures.len()).filter(|&f| !self.touchee[f]).collect();
        let mut paires = Vec::new();
        for &f in &restantes {
            let pour_f: Vec<usize> = libres
                .iter()
                .copied()
                .filter(|&m| c.egaux(m, f) && c.meme_mois(m, f) && self.compatible(m, f))
                .collect();
            if let [m] = pour_f.as_slice() {
                let pour_m = restantes
                    .iter()
                    .filter(|&&g| c.egaux(*m, g) && c.meme_mois(*m, g) && self.compatible(*m, g))
                    .count();
                if pour_m == 1 {
                    paires.push((*m, f));
                }
            }
        }
        for (m, f) in paires {
            self.affecter(m, f, c.factures[f].reste_du);
            let raisons = vec![format!(
                "{} : seul montant égal du mois, mais nom « {} » absent du libellé",
                c.factures[f].id, c.factures[f].nom_client
            )];
            self.marquer(m, false, raisons);
        }
    }

    /// Lettrage à l'ancienneté : le moteur dit qui paie et combien ; ici, pour
    /// chaque client, ce que ses virements lui versent règle ses factures de la
    /// plus ancienne à la plus récente, les virements pris dans l'ordre des
    /// dates. Un virement de 67 € face à un reste de 10 € de septembre et à la
    /// facture de 67 € de novembre solde septembre et verse 57 € sur novembre.
    fn anciennete(&mut self) {
        let c = self.c;
        let disponibles: Vec<f64> = c.mouvements.iter().map(|m| m.montant).collect();
        lettrer_a_l_anciennete(c.mouvements, c.factures, &disponibles, &mut self.lignes);
    }

    /// Un rapprochement exact reste à vérifier si un autre virement libre
    /// (même mois, même nom, même montant) pouvait servir.
    fn ambiguites(&mut self) {
        let c = self.c;
        let libres: Vec<usize> = (0..c.mouvements.len()).filter(|&m| self.libre(m)).collect();
        for &(m, f) in &self.exacts.clone() {
            let autres: Vec<&Mouvement> = libres
                .iter()
                .copied()
                .filter(|&n| c.egaux(n, f) && c.meme_mois(n, f) == c.meme_mois(m, f) && c.nom(n, f) > 0)
                .map(|n| &c.mouvements[n])
                .collect();
            if autres.is_empty() {
                continue;
            }
            let liste = autres
                .iter()
                .take(3)
                .map(|o| format!("pièce {} du {}", o.piece, date_courte(o.date)))
                .collect::<Vec<_>>()
                .join(", ");
            let ligne = &mut self.lignes[m];
            ligne.statut = Statut::AVerifier;
            ligne.raisons.push(format!("{} : autre virement identique possible ({liste})", c.factures[f].id));
        }
    }
}

/// Début de la note du lettrage à l'ancienneté, sur une ligne dont la facture change.
const NOTE_ANCIENNETE: &str = "lettré à l'ancienneté";

/// Lettrage à l'ancienneté (voir [`Etat::anciennete`]), puis signalement de la
/// part d'un virement restée sans facture : la ligne passe à vérifier.
/// `disponibles` : par ligne, ce qui n'est pas déjà dans Dokos.
fn lettrer_a_l_anciennete(
    mouvements: &[Mouvement],
    factures: &[FactureARapprocher],
    disponibles: &[f64],
    lignes: &mut [LigneRapprochee],
) {
    let mut clients: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (f, facture) in factures.iter().enumerate() {
        let cle = if facture.client.is_empty() { facture.nom_client.as_str() } else { facture.client.as_str() };
        clients.entry(cle).or_default().push(f);
    }
    for mut du_client_par_date in clients.into_values() {
        let du_client: BTreeSet<usize> = du_client_par_date.iter().copied().collect();
        let verse = |ligne: &LigneRapprochee| -> f64 {
            ligne.affectations.iter().filter(|a| du_client.contains(&a.facture)).map(|a| a.montant).sum()
        };
        let mut versements: Vec<usize> = (0..lignes.len()).filter(|&m| verse(&lignes[m]) > TOLERANCE).collect();
        if versements.is_empty() {
            continue;
        }
        versements.sort_by_key(|&m| (mouvements[m].date, m));
        du_client_par_date.sort_by_key(|&f| (factures[f].date.is_none(), factures[f].date, f));
        let mut reste: Vec<f64> = du_client_par_date.iter().map(|&f| factures[f].reste_du).collect();
        let mut i = 0;
        for m in versements {
            let mut montant = arrondi(verse(&lignes[m]));
            let mut nouvelles = Vec::new();
            while montant > TOLERANCE && i < du_client_par_date.len() {
                let part = arrondi(montant.min(reste[i]));
                if part > TOLERANCE {
                    nouvelles.push(Affectation { facture: du_client_par_date[i], montant: part });
                }
                montant = arrondi(montant - part);
                reste[i] = arrondi(reste[i] - part);
                if reste[i] <= TOLERANCE {
                    i += 1;
                }
            }
            let ligne = &mut lignes[m];
            let anciennes: Vec<Affectation> =
                ligne.affectations.iter().filter(|a| du_client.contains(&a.facture)).cloned().collect();
            if anciennes == nouvelles {
                continue;
            }
            let detail = |v: &[Affectation]| {
                v.iter().map(|a| format!("{} ({})", factures[a.facture].id, euros(a.montant))).collect::<Vec<_>>()
            };
            // Une seule note par ligne : la dernière répartition (après l'IA, s'il y en a une).
            ligne.notes.retain(|n| !n.starts_with(NOTE_ANCIENNETE));
            ligne.notes.push(format!(
                "{NOTE_ANCIENNETE} : {} au lieu de {}",
                detail(&nouvelles).join(", "),
                detail(&anciennes).join(", ")
            ));
            ligne.affectations.retain(|a| !du_client.contains(&a.facture));
            ligne.affectations.extend(nouvelles);
        }
    }
    // Part restée sans facture (un mois noté sans facture, une avance…) : jamais en silence.
    for (m, ligne) in lignes.iter_mut().enumerate() {
        if ligne.affectations.is_empty() {
            continue;
        }
        let affecte = ligne.montant_affecte();
        let libre = arrondi(disponibles.get(m).copied().unwrap_or(0.0) - affecte);
        if libre <= TOLERANCE || ligne.raisons.iter().any(|r| r.contains("non affecté")) {
            continue;
        }
        ligne.raisons.push(format!(
            "virement de {} pour {} affecté(s) : {} non affecté(s) (avance ?)",
            euros(disponibles[m]),
            euros(affecte),
            euros(libre)
        ));
        if ligne.statut == Statut::Sur {
            ligne.statut = Statut::AVerifier;
        }
    }
}

/// Meilleure combinaison de deux ou trois candidats dont la somme vaut
/// `cible` : celle qui a le plus de factures du mois (`bonus`), puis le moins
/// de factures.
fn meilleure_combinaison<T: Copy>(
    candidats: &[(usize, T)],
    montant: impl Fn(usize) -> f64,
    cible: f64,
    bonus: impl Fn(usize) -> usize,
) -> Option<Vec<(usize, T)>> {
    let n = candidats.len();
    let mut meilleure: Option<(usize, Vec<usize>)> = None;
    let mut essayer = |indices: Vec<usize>| {
        let somme: f64 = indices.iter().map(|&i| montant(candidats[i].0)).sum();
        if (somme - cible).abs() >= TOLERANCE {
            return;
        }
        let score = indices.iter().map(|&i| bonus(candidats[i].0)).sum::<usize>() * 10 + (10 - indices.len());
        if meilleure.as_ref().is_none_or(|(s, _)| score > *s) {
            meilleure = Some((score, indices));
        }
    };
    for i in 0..n {
        for j in i + 1..n {
            essayer(vec![i, j]);
            for k in j + 1..n {
                essayer(vec![i, j, k]);
            }
        }
    }
    meilleure.map(|(_, indices)| indices.into_iter().map(|i| candidats[i]).collect())
}

#[cfg(test)]
mod tests {
    use dokos_core::date::Date;

    use super::*;
    use crate::rapprochement::suivi::{Famille, MontantSuivi, Parent};

    fn jour(t: &str) -> Date {
        t.parse().expect("date")
    }

    fn virement(numero: usize, date: &str, libelle: &str, montant: f64) -> Mouvement {
        Mouvement {
            numero,
            date: jour(date),
            journal: "BQ3".into(),
            piece: (400 + numero).to_string(),
            libelle: libelle.into(),
            reference: String::new(),
            montant,
            sens: Sens::Credit,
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

    fn statuts(r: &Rapprochement) -> Vec<Statut> {
        r.lignes.iter().map(|l| l.statut).collect()
    }

    fn factures_de(r: &Rapprochement, m: usize) -> Vec<&str> {
        r.lignes[m].affectations.iter().map(|a| r.factures[a.facture].id.as_str()).collect()
    }

    fn calculer(mouvements: Vec<Mouvement>, factures: Vec<FactureARapprocher>) -> Rapprochement {
        Rapprochement::calculer(mouvements, factures, None, None)
    }

    #[test]
    fn virement_du_mois_prefere() {
        let mouvements = vec![
            virement(1, "2026-09-14", "VIR GARNIER NADEGE", 81.0),
            virement(2, "2026-10-12", "VIR GARNIER NADEGE", 81.0),
            virement(3, "2026-11-11", "VIR GARNIER NADEGE", 81.0),
            virement(4, "2026-10-12", "VIR M OU MME LACOMBE THIBAU", 158.0),
        ];
        let factures = vec![facture("F-1", "Nadège GARNIER", 81.0), facture("F-2", "julie lacombe", 158.0)];
        let r = calculer(mouvements, factures);
        assert_eq!(statuts(&r), [Statut::NonRapproche, Statut::Sur, Statut::NonRapproche, Statut::Sur]);
        assert_eq!(factures_de(&r, 1), ["F-1"]);
        assert_eq!(factures_de(&r, 3), ["F-2"]);
        assert_eq!(r.mois, Some(10));
        let b = r.bilan();
        assert_eq!((b.surs, b.non_rapproches, b.factures_reglees, b.montant_affecte), (2, 2, 2, 239.0));
        assert!(r.factures_a_verifier().is_empty());
    }

    fn facture_datee(id: &str, nom: &str, reste: f64, date: &str) -> FactureARapprocher {
        FactureARapprocher { date: Some(jour(date)), ..facture(id, nom, reste) }
    }

    #[test]
    fn lettrage_a_l_anciennete() {
        // 67 € face à un reste de 10 € de septembre et à novembre (67 €) : septembre d'abord.
        let mouvements = vec![virement(573, "2026-11-11", "VIR MME DUCHIER CELINE", 67.0)];
        let factures = vec![
            facture_datee("F-11", "Céline Duchier", 67.0, "2026-11-01"),
            facture_datee("F-9", "Céline Duchier", 10.0, "2026-09-01"),
        ];
        let r = calculer(mouvements, factures);
        let parts: Vec<(&str, f64)> =
            r.lignes[0].affectations.iter().map(|a| (r.factures[a.facture].id.as_str(), a.montant)).collect();
        assert_eq!(parts, [("F-9", 10.0), ("F-11", 57.0)]);
        assert!(r.lignes[0].notes.iter().any(|n| n.starts_with("lettré à l'ancienneté")), "{:?}", r.lignes[0].notes);
        assert_eq!(r.statut_facture(0), StatutFacture::Partielle);

        // Deux virements de 91 €, septembre et novembre ouverts : le plus ancien virement règle la plus
        // ancienne facture.
        let mouvements = vec![
            virement(575, "2026-11-13", "VIR M. BENJAMIN MOUGIN", 91.0),
            virement(431, "2026-09-14", "VIR M. BENJAMIN MOUGIN", 91.0),
        ];
        let factures = vec![
            facture_datee("F-11", "Benjamin Mougin", 91.0, "2026-11-01"),
            facture_datee("F-9", "Benjamin Mougin", 91.0, "2026-09-01"),
        ];
        let r = calculer(mouvements, factures);
        assert_eq!(factures_de(&r, 1), ["F-9"]);
        assert_eq!(factures_de(&r, 0), ["F-11"]);
    }

    #[test]
    fn avis_de_l_ia_sur_une_facture_reglee_par_deux_virements() {
        // 81 € et 20 € le même jour, factures de 20 € (septembre) et 81 € (octobre) : à
        // l'ancienneté, octobre reçoit 61 € du premier virement et 20 € du second.
        let mouvements = vec![
            virement(1, "2026-10-12", "VIR GARNIER NADEGE", 81.0),
            virement(2, "2026-10-12", "VIR GARNIER NADEGE", 20.0),
        ];
        let factures = vec![
            facture_datee("F-9", "Nadège GARNIER", 20.0, "2026-09-01"),
            facture_datee("F-10", "Nadège GARNIER", 81.0, "2026-10-01"),
        ];
        let mut r = calculer(mouvements, factures);
        assert_eq!((r.part(0, 1), r.part(1, 1)), (61.0, 20.0));
        // L'IA ne cite qu'un des deux virements, avec sa part : accord, rien ne change.
        r.noter_avis(1, Some("401"), Some(61.0), "comme le logiciel");
        assert!(!r.appliquer_avis(1));
        assert_eq!(r.part(1, 1), 20.0, "l'autre virement reste");
        // Part corrigée sur ce virement : seule elle change.
        r.noter_avis(1, Some("401"), Some(50.0), "11 € réglés à part");
        assert!(r.appliquer_avis(1));
        assert_eq!((r.part(0, 1), r.part(1, 1)), (50.0, 20.0));
        assert!(!r.lignes[0].raisons.iter().any(|t| t.contains("retirée")), "{:?}", r.lignes[0].raisons);
        // Plus que ce que le virement et le reste dû permettent : refusé, l'autre virement reste.
        r.noter_avis(1, Some("401"), Some(70.0), "trop");
        assert!(!r.appliquer_avis(1));
        assert!(r.avis[1].as_ref().is_some_and(|a| a.refus.as_deref().is_some_and(|t| t.contains("dépasse"))));
        assert_eq!((r.part(0, 1), r.part(1, 1)), (50.0, 20.0));
    }

    #[test]
    fn part_restee_libre_signalee() {
        // 252 € pour novembre et décembre, seule la facture de novembre existe : 126 € libres.
        let mouvements = vec![virement(1, "2026-11-12", "VIR M BOUCHARD OU MME JACQUELINE", 252.0)];
        let factures = vec![facture_datee("F-11", "marie lou jacqueline", 126.0, "2026-11-01")];
        let mut r = calculer(mouvements, factures);
        assert_eq!(r.part(0, 0), 126.0);
        assert_eq!(r.lignes[0].statut, Statut::AVerifier);
        assert!(r.lignes[0].raisons.iter().any(|t| t.contains("126,00 € non affecté")), "{:?}", r.lignes[0].raisons);
        // Refaire le lettrage (après l'IA) ne double pas la raison.
        r.lettrer_a_l_anciennete();
        assert_eq!(r.lignes[0].raisons.iter().filter(|t| t.contains("non affecté")).count(), 1);
    }

    #[test]
    fn deux_virements_deux_factures_du_meme_montant_au_plus_proche() {
        // Le virement du 03/11 est du mois de la facture de novembre, mais à
        // 3 jours de celle d'octobre : chacun va à la facture la plus proche.
        let mouvements = vec![
            virement(1, "2026-11-03", "VIR MME DUMAS CELINE", 67.0),
            virement(2, "2026-12-02", "VIR MME DUMAS CELINE", 67.0),
        ];
        let factures = vec![
            facture_datee("F-OCT", "Céline Dumas", 67.0, "2026-10-31"),
            facture_datee("F-NOV", "Céline Dumas", 67.0, "2026-11-30"),
        ];
        let r = calculer(mouvements, factures);
        assert_eq!(factures_de(&r, 0), ["F-OCT"]);
        assert_eq!(factures_de(&r, 1), ["F-NOV"]);
        assert_eq!(statuts(&r), [Statut::AVerifier, Statut::AVerifier], "virements hors du mois de leur facture");

        // Factures du 1er, virements en fin de mois : l'écart total le plus
        // petit garde l'ordre des dates.
        let mouvements = vec![
            virement(1, "2026-10-30", "VIR MME DUMAS CELINE", 67.0),
            virement(2, "2026-11-30", "VIR MME DUMAS CELINE", 67.0),
        ];
        let factures = vec![
            facture_datee("F-NOV", "Céline Dumas", 67.0, "2026-11-01"),
            facture_datee("F-OCT", "Céline Dumas", 67.0, "2026-10-01"),
        ];
        let r = calculer(mouvements, factures);
        assert_eq!((factures_de(&r, 0), factures_de(&r, 1)), (vec!["F-OCT"], vec!["F-NOV"]));
        assert_eq!(statuts(&r), [Statut::Sur, Statut::Sur]);
    }

    #[test]
    fn pas_d_echange_entre_deux_clients() {
        let mouvements = vec![
            virement(1, "2026-11-03", "VIR MME DUMAS CELINE", 67.0),
            virement(2, "2026-12-02", "VIR M DURAND PAUL", 67.0),
        ];
        let factures = vec![
            facture_datee("F-1", "Paul Durand", 67.0, "2026-10-31"),
            facture_datee("F-2", "Céline Dumas", 67.0, "2026-11-30"),
        ];
        let r = calculer(mouvements, factures);
        assert_eq!((factures_de(&r, 0), factures_de(&r, 1)), (vec!["F-2"], vec!["F-1"]));
    }

    #[test]
    fn virement_pour_deux_clients() {
        let mouvements = vec![virement(1, "2026-10-21", "VIR INST MME MOREL OU M. VASSE", 134.0)];
        let factures = vec![
            facture("F-1", "Sonia MOREL", 65.0),
            facture("F-2", "Henri Jean-Pierre Vasseur", 69.0),
            facture("F-3", "Dora PELLETIER", 69.0),
        ];
        let r = calculer(mouvements, factures);
        assert_eq!(statuts(&r), [Statut::Sur]);
        assert_eq!(factures_de(&r, 0), ["F-1", "F-2"]);
        assert_eq!(r.statut_facture(2), StatutFacture::SansPaiement);
    }

    #[test]
    fn montant_different_et_excedent() {
        let mouvements = vec![virement(1, "2026-10-14", "VIR MME BLANC CHLOE OU M ROSS", 260.0)];
        let factures = vec![facture("F-1", "Chloé BLANC", 126.0), facture("F-2", "Julien Rossignol", 130.0)];
        let r = calculer(mouvements, factures);
        assert_eq!(statuts(&r), [Statut::AVerifier]);
        assert_eq!(factures_de(&r, 0), ["F-1", "F-2"]);
        assert!(r.lignes[0].raisons.iter().any(|t| t.contains("4,00 € non affecté")), "{:?}", r.lignes[0].raisons);
        assert_eq!(r.statut_facture(0), StatutFacture::AVerifier);
        assert!(r.problemes(0).iter().any(|p| p.contains("4,00 € non affecté")));
    }

    #[test]
    fn doublon_possible_signale() {
        let mouvements = vec![
            virement(1, "2026-10-29", "VIR INST AXEL VERDIER", 292.0),
            virement(2, "2026-10-29", "VIR INST AXEL VERDIER", 292.0),
        ];
        let r = calculer(mouvements, vec![facture("F-1", "AXEL VERDIER", 292.0)]);
        assert_eq!(statuts(&r), [Statut::AVerifier, Statut::NonRapproche]);
        assert!(r.lignes[0].raisons[0].contains("pièce 402 du 29/10/2026"));
    }

    #[test]
    fn hors_du_mois_et_sens_oppose() {
        let mut sortie = virement(3, "2026-11-02", "PRLV EDF", 45.0);
        sortie.sens = Sens::Debit;
        let mouvements = vec![virement(1, "2026-11-11", "VIR MME DUMAS CELINE", 67.0), sortie];
        let r = calculer(mouvements, vec![facture("F-1", "Céline Dumas", 67.0)]);
        assert_eq!(statuts(&r), [Statut::AVerifier, Statut::Ignore]);
        assert!(r.lignes[0].raisons[0].contains("pour une facture d'octobre 2026"), "{:?}", r.lignes[0].raisons);
        assert_eq!(r.avertissements.len(), 1);
    }

    #[test]
    fn avec_le_suivi() {
        let parent = |prenom: &str, nom: &str| Parent { prenom: prenom.into(), nom: nom.into(), part: None };
        let montant = |parent, mois, montant, date: &str| MontantSuivi { parent, mois, montant, date: jour(date) };
        let suivi = Suivi {
            familles: vec![
                Famille {
                    ligne: 2,
                    enfants: "Lou".into(),
                    parents: vec![parent("Clara", "FONTANEL"), parent("Yves", "BRASSAC")],
                    montants: vec![
                        montant(0, 9, 124.0, "2026-09-12"),
                        montant(0, 10, 65.0, "2026-10-20"),
                        montant(1, 10, 59.0, "2026-10-20"),
                    ],
                },
                Famille {
                    ligne: 4,
                    enfants: "Anouk".into(),
                    parents: vec![parent("Jeanne", "DUVERNOY")],
                    montants: vec![montant(0, 10, 81.0, "2026-10-06")],
                },
            ],
            // Tenu jusqu'au 31/10 : un virement d'octobre absent est une anomalie.
            derniere_date: Some(jour("2026-10-31")),
            ..Suivi::default()
        };
        let mouvements = vec![
            virement(1, "2026-09-12", "VIR INST MME FONTANEL CLARA", 124.0),
            virement(2, "2026-10-20", "VIR INST MME FONTANEL CLARA", 124.0),
            virement(3, "2026-10-06", "VIR DUVERNOY JEANNE", 81.0),
            virement(4, "2026-10-21", "VIR DUVERNOY JEANNE", 130.0),
            virement(5, "2026-10-25", "VIR LEROY MARC", 70.0),
        ];
        let factures = vec![
            facture("F-1", "Yves BRASSAC", 59.0),
            facture("F-2", "Clara Fontanel", 65.0),
            facture("F-3", "Jeanne DUVERNOY", 81.0),
            facture("F-4", "Marc Leroy", 70.0),
        ];
        let r = Rapprochement::calculer(mouvements, factures, Some(suivi), Some(10));
        assert_eq!(
            statuts(&r),
            [Statut::AutreMois, Statut::Sur, Statut::AVerifier, Statut::NonRapproche, Statut::AVerifier]
        );
        assert_eq!(factures_de(&r, 1), ["F-1", "F-2"]);
        assert_eq!(
            r.lignes[1].suivi.as_deref(),
            Some("suivi (enfant Lou) : octobre de Clara FONTANEL, octobre de Yves BRASSAC")
        );
        assert!(r.lignes[2].raisons.iter().any(|t| t.contains("absents du suivi : BQ3 404 du 21/10/2026")));
        assert_eq!(
            r.lignes[3].raisons,
            ["famille d'Anouk : virement absent du suivi ; aucune facture de la famille à régler"]
        );
        // Facture sans famille : le moteur par nom et montant propose, à vérifier.
        assert_eq!(factures_de(&r, 4), ["F-4"]);
        assert!(r.lignes[4].raisons.iter().any(|t| t.contains("le suivi ne l'explique pas")));
        let b = r.bilan();
        assert_eq!((b.factures_reglees, b.factures_a_verifier, b.autre_mois), (2, 2, 1));
        assert_eq!(r.factures_a_verifier(), [2, 3]);
        assert_eq!(r.problemes(2), ["virements de la famille absents du suivi : BQ3 404 du 21/10/2026 (130,00 €)"]);
        let dossier = r.dossier(2);
        assert!(dossier.starts_with("Facture d'octobre : F-3 — Jeanne DUVERNOY — reste dû 81,00 €"), "{dossier}");
        assert!(dossier.contains("- Jeanne DUVERNOY : octobre 81,00 € reçu le 06/10/2026"), "{dossier}");
        assert!(dossier.contains("Proposition du logiciel : pièce 403 du 06/10/2026 pour 81,00 €."), "{dossier}");
        assert!(dossier.contains("- pièce 404 | 21/10/2026 | VIR DUVERNOY JEANNE | 130,00 € | non rapproché"));
    }

    /// Suivi tenu jusqu'au 18/11 ; virements de fin novembre, payés par l'un ou l'autre parent.
    fn apres_le_suivi() -> Rapprochement {
        let parent =
            |prenom: &str, nom: &str, part: Option<f64>| Parent { prenom: prenom.into(), nom: nom.into(), part };
        let famille =
            |ligne, enfants: &str, parents| Famille { ligne, enfants: enfants.into(), parents, montants: vec![] };
        let mut gaia =
            famille(2, "Gaia", vec![parent("Dorota", "WALCZAK", Some(154.0)), parent("David", "LEREBOURS", None)]);
        gaia.montants.push(MontantSuivi { parent: 0, mois: 9, montant: 154.0, date: jour("2026-11-18") });
        let suivi = Suivi {
            familles: vec![
                famille(
                    4,
                    "Mélanie",
                    vec![parent("Sonia", "IMBERT", Some(65.0)), parent("Jean-Philippe", "SAUZIER", Some(69.0))],
                ),
                gaia,
                famille(
                    6,
                    "Alma",
                    vec![parent("Aurélia", "GAULTIER", Some(59.0)), parent("Khwezi", "STRYDOM", Some(59.0))],
                ),
            ],
            derniere_date: Some(jour("2026-11-18")),
            ..Suivi::default()
        };
        let mouvements = vec![
            virement(193, "2026-11-24", "VIR MONSIEUR DAVID LEREBOURS", 616.0),
            virement(194, "2026-11-24", "VIR INST M. STRYDOM KHWEZI", 118.0),
            virement(210, "2026-12-01", "VIR INST MONSIEUR SAUZIER HENRI", 134.0),
        ];
        let du = |id: &str, nom: &str, reste: f64, date: &str| FactureARapprocher {
            id: id.into(),
            client: nom.into(),
            nom_client: nom.into(),
            date: Some(jour(date)),
            reste_du: reste,
        };
        let factures = vec![
            du("IMB-11", "Sonia IMBERT", 65.0, "2026-11-30"),
            du("SAU-11", "Henri Jean-Philippe Sauzier", 69.0, "2026-11-30"),
            du("WAL-9", "Dorota WALCZAK", 174.0, "2026-09-30"),
            du("WAL-10", "Dorota WALCZAK", 154.0, "2026-10-31"),
            du("WAL-11", "Dorota WALCZAK", 154.0, "2026-11-30"),
            du("STR-10", "Khwezi STRYDOM", 59.0, "2026-10-31"),
            du("STR-11", "Khwezi STRYDOM", 59.0, "2026-11-30"),
        ];
        Rapprochement::calculer(mouvements, factures, Some(suivi), Some(11))
    }

    #[test]
    fn l_un_ou_l_autre_parent() {
        let r = apres_le_suivi();
        assert_eq!(statuts(&r), [Statut::AVerifier, Statut::Sur, Statut::Sur]);
        // Le second parent règle les trois mois de l'autre, avec une avance : à vérifier.
        assert_eq!(factures_de(&r, 0), ["WAL-9", "WAL-10", "WAL-11"]);
        let raisons = r.lignes[0].raisons.join(" | ");
        assert!(raisons.contains("134,00 € non affecté(s) (avance ?)"), "{raisons}");
        assert!(raisons.contains("WAL-9 : payé par l'autre parent"), "{raisons}");
        assert!(!raisons.contains("absent du suivi"), "postérieur au suivi : {raisons}");
        assert!(
            r.lignes[0].suivi.as_deref().is_some_and(|t| t.contains("postérieur au suivi, tenu jusqu'au 18/11/2026"))
        );
        // Octobre et novembre du même parent, somme exacte.
        assert_eq!(factures_de(&r, 1), ["STR-10", "STR-11"]);
        // Un parent paie pour les deux : sûr, puisqu'il règle aussi sa propre facture.
        assert_eq!(factures_de(&r, 2), ["IMB-11", "SAU-11"]);
        assert!(r.notes_factures.iter().all(Vec::is_empty), "{:?}", r.notes_factures);
        let dossier = r.dossier(2);
        assert!(dossier.contains("- Dorota WALCZAK (part mensuelle 154,00 €)"), "{dossier}");
        assert!(dossier.contains("tenu jusqu'au 18/11/2026"), "{dossier}");
        assert!(dossier.contains("Virements reçus de cette famille (l'un ou l'autre parent)"), "{dossier}");
    }

    #[test]
    fn avis_de_l_ia_applique_ou_refuse() {
        let mut r = apres_le_suivi();
        let imbert = 0;
        // Même pièce, même montant : rien ne change.
        r.noter_avis(imbert, Some("BQ3 610"), Some(65.0), "comme le logiciel");
        assert!(!r.appliquer_avis(imbert));
        // Pièce d'une autre famille : refusé.
        r.noter_avis(imbert, Some("594"), Some(59.0), "autre famille");
        assert!(!r.appliquer_avis(imbert));
        assert_eq!(
            r.avis[imbert].as_ref().and_then(|a| a.refus.as_deref()),
            Some("pièce 594 sans lien avec ce client ni sa famille")
        );
        // Plus que le reste dû : refusé.
        r.noter_avis(imbert, Some("610"), Some(80.0), "trop");
        assert!(!r.appliquer_avis(imbert));
        assert!(
            r.avis[imbert]
                .as_ref()
                .is_some_and(|a| a.refus.as_deref().is_some_and(|t| t.contains("dépasse le reste dû")))
        );
        // Montant corrigé : appliqué, la ligne passe à vérifier.
        r.noter_avis(imbert, Some("610"), Some(60.0), "5 € déjà réglés en espèces");
        assert!(r.appliquer_avis(imbert));
        assert!(r.avis[imbert].as_ref().is_some_and(|a| a.applique && a.refus.is_none()));
        assert_eq!(r.part(2, imbert), 60.0);
        assert_eq!(r.lignes[2].statut, Statut::AVerifier);
        assert!(r.lignes[2].raisons.iter().any(|t| t == "IMB-11 : affecté par l'IA — 5 € déjà réglés en espèces"));
        assert_eq!(r.bilan().modifiees_par_ia, 1);
        // Aucun virement : la proposition est retirée.
        let wal_11 = 4;
        r.noter_avis(wal_11, None, None, "novembre pas encore payé");
        assert!(r.appliquer_avis(wal_11));
        assert_eq!(factures_de(&r, 0), ["WAL-9", "WAL-10"]);
        assert_eq!(r.statut_facture(wal_11), StatutFacture::SansPaiement);
        assert_eq!(r.bilan().modifiees_par_ia, 2);
        // Facture sans paiement avec un virement lié encore disponible (l'avance) : soumise à l'IA.
        assert!(r.factures_pour_ia().contains(&wal_11));
    }

    #[test]
    fn jamais_la_facture_d_une_autre_famille() {
        // Le libellé est celui de la famille de Mia, qui n'a rien à régler : le prénom « Julie »
        // ne suffit pas à le donner à la famille d'Ada.
        let parent = |prenom: &str, nom: &str| Parent { prenom: prenom.into(), nom: nom.into(), part: None };
        let suivi = Suivi {
            familles: vec![
                Famille {
                    ligne: 2,
                    enfants: "Mia".into(),
                    parents: vec![parent("Julie", "MEYNIAL"), parent("Mathieu", "VEDEL")],
                    montants: vec![],
                },
                Famille {
                    ligne: 4,
                    enfants: "Ada".into(),
                    parents: vec![parent("Julie", "RODRIGUEZ MALTI")],
                    montants: vec![],
                },
            ],
            derniere_date: Some(jour("2026-11-18")),
            ..Suivi::default()
        };
        let mouvements = vec![virement(191, "2026-11-23", "VIR INST MEYNIAL JULIE VEDEL MA", 138.0)];
        let factures = vec![facture("ADA-10", "Julie Rodriguez Malti", 142.0)];
        let r = Rapprochement::calculer(mouvements, factures, Some(suivi), Some(11));
        assert_eq!(statuts(&r), [Statut::NonRapproche]);
        assert_eq!(r.statut_facture(0), StatutFacture::SansPaiement);
        // L'IA ne peut pas non plus le lui donner.
        let mut r = r;
        r.noter_avis(0, Some("591"), Some(138.0), "même prénom");
        assert!(!r.appliquer_avis(0));
        assert!(r.avis[0].as_ref().is_some_and(|a| a.refus.is_some()));
    }

    #[test]
    fn suivi_decale_d_un_mois() {
        // Le suivi note le virement du 16/11 pour octobre (septembre payé en retard) ; seule la
        // facture de novembre, du même montant, est encore ouverte : proposée, à vérifier.
        let suivi = Suivi {
            familles: vec![Famille {
                ligne: 2,
                enfants: "Antïa".into(),
                parents: vec![Parent { prenom: "Benoît".into(), nom: "CHAUVEL".into(), part: None }],
                montants: vec![MontantSuivi { parent: 0, mois: 10, montant: 182.0, date: jour("2026-11-16") }],
            }],
            derniere_date: Some(jour("2026-11-18")),
            ..Suivi::default()
        };
        let mouvements = vec![virement(179, "2026-11-16", "FRAIS DE SCOLARITE ANTIA", 182.0)];
        let factures = vec![facture("CHA-11", "BENOIT CHAUVEL", 182.0)];
        let r = Rapprochement::calculer(mouvements, factures, Some(suivi), Some(11));
        assert_eq!(statuts(&r), [Statut::AVerifier]);
        assert_eq!(factures_de(&r, 0), ["CHA-11"]);
        assert!(
            r.lignes[0].raisons.iter().any(|t| t.contains("le suivi note ce virement pour octobre")),
            "{:?}",
            r.lignes[0].raisons
        );
    }

    fn deja(id: &str, date: &str, montant: f64, client: &str, reference: &str) -> PaiementExistant {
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

    #[test]
    fn reglements_de_la_comptabilite() {
        let reglement = |date: &str, facture: &str, montant: f64| Mouvement {
            journal: "REC".into(),
            piece: String::new(),
            reference: facture.into(),
            sens: Sens::Debit,
            ..virement(0, date, "Clarisse DELATOUR", montant)
        };
        let mouvements = vec![
            virement(1, "2026-10-11", "VIR MLLE DELATOUR CLARISSE", 446.0),
            reglement("2026-10-11", "ACC-SINV-1", 142.0),
            reglement("2026-10-11", "ACC-SINV-2", 162.0),
        ];
        let factures =
            vec![facture("ACC-SINV-2", "Clarisse DELATOUR", 162.0), facture("F-3", "Clarisse DELATOUR", 142.0)];
        // Le règlement de 142 € est aussi dans Dokos ; celui de 162 € ne l'est pas.
        let existants = [deja("ACC-PAY-1", "2026-10-11", 142.0, "Clarisse DELATOUR", "")];
        let r = Rapprochement::calculer_avec(mouvements, factures, None, None, &existants);
        assert_eq!(statuts(&r), [Statut::Sur, Statut::Reglement, Statut::Reglement]);
        assert_eq!(factures_de(&r, 0), ["F-3"], "reste 142 € sur le virement");
        assert_eq!(r.deja[0].iter().map(|s| s.montant).sum::<f64>(), 304.0, "paiement de Dokos compté une fois");
        assert!(r.lignes[0].notes.iter().any(|n| n.contains("réglé en comptabilité, absent de Dokos")));
        assert!(r.lignes[1].notes[0].contains("paiement ACC-PAY-1 dans Dokos"), "{:?}", r.lignes[1].notes);
        assert!(r.factures.iter().all(|f| f.id != "ACC-SINV-2"), "facture réglée en comptabilité écartée");
        assert!(r.avertissements.iter().any(|a| a.contains("écartée(s) du rapprochement : ACC-SINV-2")));
        assert_eq!(r.bilan().reglements, 2);

    }

    fn absent(date: &str, client: &str, facture: &str, montant: f64) -> ReglementCompta {
        ReglementCompta { date: jour(date), client: client.into(), facture: facture.into(), montant }
    }

    #[test]
    fn reglements_absents_de_dokos_a_saisir() {
        // Deux règlements de 100 € pour une facture dont il reste 150 €, un pour une facture inconnue.
        let absents = [
            absent("2026-10-11", "Clarisse DELATOUR", "acc-sinv-1", 100.0),
            absent("2026-10-12", "Clarisse DELATOUR", "ACC-SINV-1", 100.0),
            absent("2026-10-12", "Clarisse DELATOUR", "ACC-SINV-9", 50.0),
            absent("2026-10-13", "Clarisse DELATOUR", "ACC-SINV-1", 30.0),
        ];
        let factures = [facture("ACC-SINV-1", "Clarisse DELATOUR", 150.0)];
        let a_saisir = reglements_a_saisir(&absents, &factures);
        let montants: Vec<f64> = a_saisir.iter().map(|s| s.montant).collect();
        assert_eq!(montants, [100.0, 50.0], "facture inconnue ou soldée : rien à créer");
        assert_eq!(a_saisir[0].facture, "ACC-SINV-1", "numéro de Dokos");
        assert!(a_saisir[1].remarque().contains("ramené au reste dû"));
        assert!(a_saisir[0].remarque().contains("Aucun virement trouvé"));
        assert_eq!(a_saisir[0].reference_compta(), "REC du 11/10/2026 Clarisse DELATOUR");
    }

    #[test]
    fn reglement_absent_de_dokos_dans_l_import() {
        let reglement = |date: &str, facture: &str, montant: f64| Mouvement {
            journal: "REC".into(),
            piece: String::new(),
            reference: facture.into(),
            sens: Sens::Debit,
            ..virement(0, date, "Clarisse DELATOUR", montant)
        };
        let mouvements = vec![
            virement(1, "2026-10-11", "VIR MLLE DELATOUR CLARISSE", 304.0),
            reglement("2026-10-11", "ACC-SINV-1", 142.0),
            reglement("2026-10-11", "ACC-SINV-2", 162.0),
        ];
        let factures =
            vec![facture("ACC-SINV-1", "Clarisse DELATOUR", 142.0), facture("ACC-SINV-2", "Clarisse DELATOUR", 162.0)];
        let absents = [
            absent("2026-10-11", "Clarisse DELATOUR", "ACC-SINV-1", 142.0),
            absent("2026-10-11", "Clarisse DELATOUR", "ACC-SINV-2", 162.0),
        ];
        let a_saisir = reglements_a_saisir(&absents, &factures);
        let mut r = Rapprochement::calculer_avec(mouvements, Vec::new(), None, None, &[]);
        r.saisir(a_saisir);
        assert_eq!(r.a_saisir.iter().map(|s| s.mouvement).collect::<Vec<_>>(), [Some(0), Some(0)]);
        assert!(r.avertissements.iter().any(|a| a.contains("2 règlement(s) « en comptabilité, absent de Dokos »")));

        let options = |inclure_a_verifier| super::super::fichier::Options {
            mode_de_paiement: "Virement".into(),
            inclure_a_verifier,
        };
        let lignes = super::super::fichier::lignes_import(&r, &options(true));
        assert_eq!(lignes.len(), 2, "{lignes:?}");
        assert_eq!(lignes[1].valeurs[1..4], ["ACC-SINV-2", "2026-10-11", "162.00"]);
        let reference = &lignes[1].valeurs[5];
        assert!(reference.starts_with("BQ3 401 VIR MLLE DELATOUR"), "référence du virement : {reference}");
        assert!(lignes[1].remarque.as_deref().is_some_and(|n| n.contains("en double")), "en orange, avec sa note");
        assert!(super::super::fichier::lignes_import(&r, &options(false)).is_empty(), "avec les lignes à vérifier");
    }

    #[test]
    fn lignes_deja_dans_dokos() {
        // Octobre déjà importé : la ligne 402 a réglé la facture d'octobre, la 403
        // (446 €, trois mois d'avance) en partie. Reste la facture de novembre.
        let mouvements = vec![
            virement(1, "2026-11-02", "VIR INST MLLE LISE MERLOT OU M", 150.0),
            virement(2, "2026-09-11", "VIR MLLE DELORME CLARISSE", 446.0),
            virement(3, "2026-11-13", "VIR INST MME CLEMENCE BUSSY", 73.0),
            virement(4, "2026-11-13", "VIR INST MME CLEMENCE BUSSY", 73.0),
        ];
        let novembre = |id: &str, nom: &str, reste: f64| FactureARapprocher {
            date: Some(jour("2026-11-01")),
            ..facture(id, nom, reste)
        };
        let factures = vec![
            novembre("F-1", "Lise MERLOT", 150.0),
            novembre("F-2", "Clarisse DELORME", 142.0),
            novembre("F-3", "Clémence Bussy", 73.0),
        ];
        let existants = [
            deja("P-1", "2026-11-02", 150.0, "Lise MERLOT", "BQ3 401 VIR INST MLLE LISE MERLOT OU M"),
            deja("P-2", "2026-09-11", 162.0, "Clarisse DELORME", "VIR MLLE DELORME CLARISSE"),
            deja("P-3", "2026-09-11", 142.0, "Clarisse DELORME", "BQ3 402 VIR MLLE DELORME CLARISSE"),
            deja("P-4", "2026-11-13", 73.0, "Clémence Bussy", "BQ3 403 VIR INST MME CLEMENCE BUSSY"),
        ];
        let r = Rapprochement::calculer_avec(mouvements, factures, None, None, &existants);
        assert_eq!(statuts(&r), [Statut::DejaSaisi, Statut::AVerifier, Statut::DejaSaisi, Statut::Sur]);
        assert_eq!(r.statut_facture(0), StatutFacture::SansPaiement, "la ligne de novembre a déjà servi");
        assert_eq!(factures_de(&r, 1), ["F-2"]);
        assert_eq!(r.disponible(1), 142.0);
        assert!(
            r.lignes[1].explication().contains("P-2 (Clarisse DELORME, 162,00 €) ; reste 142,00 € disponible"),
            "{}",
            r.lignes[1].explication()
        );
        assert_eq!(factures_de(&r, 3), ["F-3"], "plus d'autre virement identique possible");
        assert_eq!(r.bilan().deja_saisis, 2);
        r.dossier(1);
        let dossier = r.dossier(1);
        assert!(dossier.contains("446,00 € dont 142,00 € disponibles"), "{dossier}");
        assert!(!dossier.contains("pièce 401"), "ligne entièrement utilisée : pas candidate");
    }

    #[test]
    fn payeur_connu_et_prenom_d_un_autre() {
        let mouvements = vec![
            virement(1, "2026-11-16", "FRAIS DE SCOLARITE ANTIA", 182.0),
            virement(2, "2026-11-09", "VIR INST NICOLAS CHARTON", 138.0),
            virement(3, "2026-11-02", "VIR INST MELLE PERRET SOLANGE", 134.0),
            virement(4, "2026-11-02", "VIR LOOS MARTIN", 174.0),
        ];
        let novembre = |id: &str, client: &str, reste: f64| FactureARapprocher {
            date: Some(jour("2026-11-01")),
            ..facture(id, client, reste)
        };
        let factures = vec![
            novembre("F-1", "BENOIT CHAUVIN", 182.0),
            novembre("F-2", "Nicolas  Mazet", 20.0),
            novembre("F-3", "Nicolas CHARTON", 138.0),
            novembre("F-4", "Solange Perret", 65.0),
            novembre("F-5", "Arnaud DELON", 69.0),
            novembre("F-6", "Hermine Vidal", 174.0),
        ];
        let existants = [
            deja("P-1", "2026-09-19", 202.0, "BENOIT CHAUVIN", "ADHESION ET FRAIS SCO ANTIA PAR"),
            deja("P-2", "2026-10-02", 182.0, "BENOIT CHAUVIN", "FRAIS DE SCOLARITE ANTIA PARADI"),
            deja("P-3", "2026-09-10", 69.0, "Arnaud DELON", "VIR INST MELLE PERRET SOLANGE"),
            deja("P-4", "2026-10-20", 59.0, "Arnaud DELON", "VIR INST MELLE PERRET SOLANGE"),
            deja("P-5", "2026-10-06", 174.0, "Hermine Vidal", "VIR LOOS MARTIN"),
        ];
        let r = Rapprochement::calculer_avec(mouvements, factures, None, None, &existants);
        // Payeur vu deux fois : sûr, avec une note.
        assert_eq!(factures_de(&r, 0), ["F-1"]);
        assert_eq!(r.lignes[0].statut, Statut::Sur, "{}", r.lignes[0].explication());
        assert!(r.lignes[0].notes.iter().any(|n| n.contains("payeur connu : a déjà réglé BENOIT CHAUVIN (2 fois)")));
        // « Nicolas » désigne Nicolas Charton, pas Nicolas Mazet.
        assert_eq!(factures_de(&r, 1), ["F-3"]);
        assert_eq!(r.statut_facture(1), StatutFacture::SansPaiement);
        // Un virement pour deux factures, l'une au nom absent mais au payeur connu.
        assert_eq!(factures_de(&r, 2), ["F-4", "F-5"]);
        assert_eq!(r.lignes[2].statut, Statut::Sur);
        // Payeur vu une seule fois : à vérifier, en le disant.
        assert_eq!(factures_de(&r, 3), ["F-6"]);
        assert_eq!(r.lignes[3].statut, Statut::AVerifier);
        assert!(r.problemes(5).iter().any(|p| p.contains("ce payeur n'a réglé ce client qu'une fois")));
    }

    #[test]
    fn reste_ancien_solde_d_abord() {
        // 20 € le 20/10 : solde le reste de septembre plutôt qu'un acompte sur novembre.
        let mouvements = vec![virement(1, "2026-10-20", "VIR INST MME DIDIOT LISON", 20.0)];
        let factures = vec![
            FactureARapprocher { date: Some(jour("2026-09-01")), ..facture("F-1", "Lison Didiot", 10.0) },
            FactureARapprocher { date: Some(jour("2026-11-01")), ..facture("F-2", "Lison Didiot", 134.0) },
        ];
        let r = calculer(mouvements, factures);
        assert_eq!(r.lignes[0].affectations[0], Affectation { facture: 0, montant: 10.0 });
        assert_eq!(r.statut_facture(0), StatutFacture::AVerifier);
    }

    #[test]
    fn avis_de_l_ia() {
        let mouvements = vec![virement(1, "2026-10-14", "VIR MR NADIR", 1440.0)];
        let mut r = calculer(mouvements, vec![facture("F-1", "Lina Morin", 142.0)]);
        assert!(r.factures_a_verifier().is_empty());
        assert!(r.dossier(0).contains("Virements candidats (nom, payeur connu ou montant) :\n- aucun"));
        r.noter_avis(0, Some("BQ3 401"), Some(142.0), " paiement annuel ");
        let avis = r.avis[0].as_ref().expect("avis");
        assert_eq!(
            (avis.piece.as_deref(), avis.accord, avis.explication.as_str()),
            (Some("401"), false, "paiement annuel")
        );
        r.noter_avis(0, None, None, "");
        assert!(r.avis[0].as_ref().is_some_and(|a| a.accord), "ni l'un ni l'autre ne propose de virement");
    }
}
