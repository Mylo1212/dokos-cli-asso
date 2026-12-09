//! Grand livre : écritures comptables (`GL Entry`) d'un journal comptable et
//! d'une période, mises au format d'import d'un logiciel de comptabilité.
//! **Lecture seule.**
//!
//! Les écritures sont lues directement, une ligne par écriture, plutôt que par
//! le rapport « Grand Livre » de Dokos : pas de lignes « Ouverture », « Total »
//! ni « Fermeture » à écarter, pas de libellés traduits à reconnaître. Les
//! réglages du rapport qu'on reproduit : écritures annulées et à-nouveaux
//! exclus, valeurs nettes dans les comptes de tiers.
//!
//! Format produit (une ligne par écriture) :
//!
//! | Colonne | Contenu |
//! |---|---|
//! | DATE | date de comptabilisation |
//! | JOURNAL | [`JournalFichier`] (`VEN` ou `REC`, au choix), quel que soit le journal lu |
//! | GENERAL | chiffres en tête du compte (`411 - Clients - SLA` → 411) |
//! | AUXILIAIRE | [`AUXILIAIRE_CLIENTS`] sur tout compte dont le numéro commence par [`COMPTE_CLIENTS`] |
//! | DEBIT, CREDIT | montants (0 si vide) |
//! | LIBELLE | tiers |
//! | REFINTERNE | numéro de la pièce ; journal de banque (BQ) : facture(s) réglée(s) |
//!
//! Dans le journal des dons ([`est_journal_des_dons`]), seules les écritures de
//! journal ([`TYPE_PIECE_DONS`]), celles que Dokos crée à la validation d'un
//! reçu fiscal, sont exportées : les autres pièces rangées dans ce journal
//! (paiements de factures, en 411) sont écartées et signalées.
//!
//! Dans le journal de banque ([`est_journal_de_banque`]), et lui seul, REFINTERNE
//! porte le numéro de la ou des factures (de vente ou d'achat) que la pièce
//! règle, plutôt que celui du paiement : la ligne de tiers liée à une facture
//! porte cette facture, les autres lignes (banque…) toutes les factures de la
//! pièce, séparées par [`SEPARATEUR_FACTURES`]. Une pièce liée à aucune
//! facture (avance, frais bancaires) garde son propre numéro.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer};

use crate::client::{Dokos, Filtre, Liste};
use crate::date::Date;
use crate::erreur::DokosError;
use crate::export::ErreurExport;
use crate::transport::Transport;
use crate::types::texte_ou_vide;

pub const DOCTYPE_JOURNAL: &str = "Accounting Journal";
pub const DOCTYPE_ECRITURE: &str = "GL Entry";
pub const DOCTYPE_COMPTE: &str = "Account";

/// Nombre maximal d'écritures d'un export : au-delà, il est refusé (jamais tronqué).
pub const ECRITURES_MAX: usize = 100_000;
/// Journaux comptables proposés au plus.
const JOURNAUX_MAX: usize = 500;
/// Comptes lus au plus (plan comptable).
const COMPTES_MAX: usize = 20_000;

/// Valeur de la colonne JOURNAL du fichier final : le journal du logiciel de
/// comptabilité qui reçoit l'import, au choix de l'utilisateur, quel que soit
/// le journal lu dans Dokos.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum JournalFichier {
    /// Journal des ventes.
    #[default]
    Ven,
    /// Journal des règlements (recettes).
    Rec,
}

impl JournalFichier {
    pub const TOUS: [JournalFichier; 2] = [Self::Ven, Self::Rec];

    /// Code écrit dans la colonne JOURNAL.
    pub fn code(self) -> &'static str {
        match self {
            Self::Ven => "VEN",
            Self::Rec => "REC",
        }
    }
}

impl std::fmt::Display for JournalFichier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::str::FromStr for JournalFichier {
    type Err = String;

    /// Casse et espaces ignorés ; texte vide : `VEN`.
    fn from_str(texte: &str) -> Result<Self, Self::Err> {
        let texte = texte.trim();
        if texte.is_empty() {
            return Ok(Self::default());
        }
        Self::TOUS
            .into_iter()
            .find(|j| j.code().eq_ignore_ascii_case(texte))
            .ok_or_else(|| format!("journal du fichier « {texte} » inconnu (attendu : VEN ou REC)"))
    }
}
/// Racine des comptes clients, seuls à porter un auxiliaire : 411, 4110,
/// 411000, 41100000… tous les comptes dont le numéro commence par 411.
pub const COMPTE_CLIENTS: &str = "411";
/// Valeur de la colonne AUXILIAIRE des lignes du compte clients.
pub const AUXILIAIRE_CLIENTS: &str = "ERP";
/// Types de compte dont les valeurs sont présentées nettes (un seul côté par écriture).
const TYPES_DE_TIERS: &[&str] = &["Receivable", "Payable"];
/// Code du journal de banque, dont REFINTERNE porte les factures réglées.
pub const CODE_JOURNAL_BANQUE: &str = "BQ";
/// Type Dokos d'un journal de banque, dont REFINTERNE porte les factures réglées.
pub const TYPE_JOURNAL_BANQUE: &str = "Bank";
/// Journal des dons de Dokos (code, libellé ou identifiant, casse ignorée).
pub const JOURNAL_DONS: &str = "Dons_Adhesions";
/// Seul type de pièce exporté du journal des dons : l'écriture de journal
/// créée à la validation du reçu fiscal (5116, 5114 ou 530 → 758x).
pub const TYPE_PIECE_DONS: &str = "Journal Entry";
/// Pièces liées à des factures : la facture réglée est dans `against_voucher`.
const TYPES_PIECES_REGLEMENTS: &[&str] = &["Payment Entry", "Journal Entry"];
/// Documents reportés dans REFINTERNE quand une pièce les règle.
const TYPES_FACTURES: &[&str] = &["Sales Invoice", "Purchase Invoice"];
/// Entre deux numéros de facture d'une même pièce, dans REFINTERNE.
pub const SEPARATEUR_FACTURES: &str = ", ";

/// Journal comptable de Dokos.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Journal {
    /// Identifiant Dokos (`name`), par exemple « VEN - SLA » : code et abréviation de la société.
    #[serde(rename = "name")]
    pub id: String,
    #[serde(default, deserialize_with = "texte_ou_vide")]
    pub journal_code: String,
    #[serde(default, deserialize_with = "texte_ou_vide")]
    pub journal_name: String,
    /// `Sales`, `Purchase`, `Cash`, `Bank`, `Opening` ou `Miscellaneous`.
    #[serde(rename = "type", default, deserialize_with = "texte_ou_vide")]
    pub type_journal: String,
}

/// Journal de banque : code [`CODE_JOURNAL_BANQUE`] (casse ignorée) ou type
/// [`TYPE_JOURNAL_BANQUE`]. Seul journal dont REFINTERNE porte les factures réglées.
pub fn est_journal_de_banque(journal: &Journal) -> bool {
    journal.journal_code.trim().eq_ignore_ascii_case(CODE_JOURNAL_BANQUE) || journal.type_journal == TYPE_JOURNAL_BANQUE
}

/// Journal des dons : identifiant, code ou libellé [`JOURNAL_DONS`] (casse ignorée).
pub fn est_journal_des_dons(journal: &Journal) -> bool {
    [&journal.id, &journal.journal_code, &journal.journal_name]
        .iter()
        .any(|valeur| valeur.trim().eq_ignore_ascii_case(JOURNAL_DONS))
}

/// Journaux comptables actifs, par code.
pub fn lister_journaux<T: Transport>(dokos: &Dokos<T>) -> Result<Vec<Journal>, DokosError> {
    dokos.lister_tout(
        DOCTYPE_JOURNAL,
        &Liste::new(&["name", "journal_code", "journal_name", "type"])
            .filtre(Filtre::egal("disabled", 0))
            .ordre("journal_code asc, name asc"),
        JOURNAUX_MAX,
    )
}

fn nombre_ou_zero<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(0.0))
}

/// Écriture comptable, telle que Dokos la renvoie.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Ecriture {
    #[serde(default, deserialize_with = "texte_ou_vide")]
    pub posting_date: String,
    #[serde(default, deserialize_with = "texte_ou_vide")]
    pub account: String,
    #[serde(default, deserialize_with = "nombre_ou_zero")]
    pub debit: f64,
    #[serde(default, deserialize_with = "nombre_ou_zero")]
    pub credit: f64,
    #[serde(default, deserialize_with = "texte_ou_vide")]
    pub party: String,
    #[serde(default, deserialize_with = "texte_ou_vide")]
    pub voucher_no: String,
    /// Type de la pièce (`Journal Entry`, `Payment Entry`, `Sales Invoice`…).
    #[serde(default, deserialize_with = "texte_ou_vide")]
    pub voucher_type: String,
    /// Type du document réglé par la ligne (`Sales Invoice`…), vide sinon.
    #[serde(default, deserialize_with = "texte_ou_vide")]
    pub against_voucher_type: String,
    /// Document réglé par la ligne, vide sinon.
    #[serde(default, deserialize_with = "texte_ou_vide")]
    pub against_voucher: String,
}

/// Facture réglée par une ligne de la pièce `piece` : `document`, si c'est une
/// facture et pas la pièce elle-même.
fn facture_reglee<'a>(piece: &str, type_document: &str, document: &'a str) -> Option<&'a str> {
    let document = document.trim();
    (TYPES_FACTURES.contains(&type_document) && !document.is_empty() && document != piece).then_some(document)
}

impl Ecriture {
    fn facture_reglee(&self) -> Option<&str> {
        facture_reglee(&self.voucher_no, &self.against_voucher_type, &self.against_voucher)
    }
}

const CHAMPS_ECRITURE: &[&str] = &[
    "posting_date",
    "account",
    "debit",
    "credit",
    "party",
    "voucher_no",
    "voucher_type",
    "against_voucher_type",
    "against_voucher",
];

/// Lien entre une pièce et une facture qu'elle règle (ligne d'écriture lue pour ce seul lien).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct LienFacture {
    #[serde(default, deserialize_with = "texte_ou_vide")]
    voucher_no: String,
    #[serde(default, deserialize_with = "texte_ou_vide")]
    against_voucher_type: String,
    #[serde(default, deserialize_with = "texte_ou_vide")]
    against_voucher: String,
}

/// Factures réglées par chaque pièce, dans l'ordre de lecture, sans doublon.
type FacturesParPiece = BTreeMap<String, Vec<String>>;

fn factures_par_piece(liens: impl IntoIterator<Item = LienFacture>) -> FacturesParPiece {
    let mut par_piece = FacturesParPiece::new();
    for lien in liens {
        let Some(facture) = facture_reglee(&lien.voucher_no, &lien.against_voucher_type, &lien.against_voucher) else {
            continue;
        };
        let factures = par_piece.entry(lien.voucher_no.clone()).or_default();
        if !factures.iter().any(|f| f == facture) {
            factures.push(facture.to_owned());
        }
    }
    par_piece
}

/// REFINTERNE d'une ligne : sans `factures` (autre journal que celui de
/// banque), le numéro de la pièce ; sinon la facture réglée par la ligne,
/// à défaut toutes celles de la pièce, à défaut le numéro de la pièce.
fn reference(ecriture: &Ecriture, factures: Option<&FacturesParPiece>) -> String {
    let Some(factures) = factures else { return ecriture.voucher_no.clone() };
    if let Some(facture) = ecriture.facture_reglee() {
        return facture.to_owned();
    }
    match factures.get(&ecriture.voucher_no) {
        Some(liste) if !liste.is_empty() => liste.join(SEPARATEUR_FACTURES),
        _ => ecriture.voucher_no.clone(),
    }
}

/// Journal des dons : garde les écritures de journal ([`TYPE_PIECE_DONS`]) et
/// signale chaque autre pièce écartée, une phrase par pièce.
fn garder_ecritures_de_journal(ecritures: Vec<Ecriture>) -> (Vec<Ecriture>, Vec<String>) {
    let (gardees, autres): (Vec<Ecriture>, Vec<Ecriture>) =
        ecritures.into_iter().partition(|e| e.voucher_type == TYPE_PIECE_DONS);
    let pieces: BTreeSet<(String, String)> = autres.into_iter().map(|e| (e.voucher_no, e.voucher_type)).collect();
    let ecartees = pieces
        .into_iter()
        .map(|(piece, type_piece)| {
            let nature = match type_piece.as_str() {
                "Payment Entry" => "écriture de paiement",
                "" => "type inconnu",
                autre => autre,
            };
            format!("pièce {piece} ({nature}) : du journal des dons, seules les écritures de journal sont exportées")
        })
        .collect();
    (gardees, ecartees)
}

/// Compte du plan comptable : numéro et type, pour les valeurs nettes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct Compte {
    #[serde(rename = "name")]
    id: String,
    #[serde(default, deserialize_with = "texte_ou_vide")]
    account_number: String,
    #[serde(default, deserialize_with = "texte_ou_vide")]
    account_type: String,
}

/// Une ligne du fichier final.
#[derive(Debug, Clone, PartialEq)]
pub struct LigneGrandLivre {
    pub date: Date,
    pub general: u64,
    /// `ERP` sur tout compte clients (411…), vide ailleurs.
    pub auxiliaire: &'static str,
    pub debit: f64,
    pub credit: f64,
    pub libelle: String,
    pub reference: String,
}

/// Grand livre prêt à écrire.
#[derive(Debug, Clone, PartialEq)]
pub struct GrandLivre {
    pub lignes: Vec<LigneGrandLivre>,
    /// Écritures écartées (compte sans numéro, date illisible), une phrase par cas.
    pub ecartees: Vec<String>,
    pub total_debit: f64,
    pub total_credit: f64,
}

/// Vrai pour un compte clients : numéro commençant par 411, quelle que soit sa longueur.
pub fn est_compte_clients(general: u64) -> bool {
    general.to_string().starts_with(COMPTE_CLIENTS)
}

/// Chiffres en tête d'un compte (« 411 - Clients - SLA » → 411) ; `None` s'il n'y en a pas.
pub fn code_compte(compte: &str) -> Option<u64> {
    let chiffres: String = compte.trim().chars().take_while(char::is_ascii_digit).collect();
    if chiffres.is_empty() { None } else { chiffres.parse().ok() }
}

fn arrondi(montant: f64) -> f64 {
    (montant * 100.0).round() / 100.0
}

/// Débit et crédit d'une écriture. Sur un compte de tiers, valeurs nettes : la
/// différence va du côté qui l'emporte, l'autre est à zéro.
fn montants(ecriture: &Ecriture, compte_de_tiers: bool) -> (f64, f64) {
    if compte_de_tiers {
        let net = arrondi(ecriture.debit - ecriture.credit);
        if net >= 0.0 { (net, 0.0) } else { (0.0, -net) }
    } else {
        (ecriture.debit, ecriture.credit)
    }
}

/// Met les écritures au format du fichier. `comptes` : plan comptable lu dans
/// Dokos (pour les types de compte et, à défaut de chiffres dans le nom du
/// compte, son numéro). `factures` : factures réglées par pièce, pour le
/// journal de banque seulement (voir [`reference`]).
fn transformer(ecritures: &[Ecriture], comptes: &[Compte], factures: Option<&FacturesParPiece>) -> GrandLivre {
    let par_nom: BTreeMap<&str, &Compte> = comptes.iter().map(|c| (c.id.as_str(), c)).collect();
    let mut lignes = Vec::with_capacity(ecritures.len());
    let mut ecartees = BTreeSet::new();
    let (mut total_debit, mut total_credit) = (0.0, 0.0);
    for e in ecritures {
        let compte = par_nom.get(e.account.as_str());
        let general = code_compte(&e.account).or_else(|| compte.and_then(|c| code_compte(&c.account_number)));
        let Some(general) = general else {
            ecartees.insert(format!("compte « {} » sans numéro (pièce {})", e.account, e.voucher_no));
            continue;
        };
        let Ok(date) = e.posting_date.parse::<Date>() else {
            ecartees.insert(format!("date « {} » illisible (pièce {})", e.posting_date, e.voucher_no));
            continue;
        };
        let de_tiers = compte.is_some_and(|c| TYPES_DE_TIERS.contains(&c.account_type.as_str()));
        let (debit, credit) = montants(e, de_tiers);
        total_debit += debit;
        total_credit += credit;
        lignes.push(LigneGrandLivre {
            date,
            general,
            auxiliaire: if est_compte_clients(general) { AUXILIAIRE_CLIENTS } else { "" },
            debit,
            credit,
            libelle: e.party.trim().to_owned(),
            reference: reference(e, factures),
        });
    }
    GrandLivre {
        lignes,
        ecartees: ecartees.into_iter().collect(),
        total_debit: arrondi(total_debit),
        total_credit: arrondi(total_credit),
    }
}

/// Lit les écritures du journal sur la période (bornes comprises) et les met
/// au format du fichier. `journal` est l'identifiant Dokos du journal
/// (« VEN - SLA »). Refusé au-delà de [`ECRITURES_MAX`] écritures.
pub fn lire_grand_livre<T: Transport>(
    dokos: &Dokos<T>,
    journal: &str,
    du: Date,
    au: Date,
) -> Result<GrandLivre, ErreurExport> {
    let journal = journal.trim();
    if journal.is_empty() {
        return Err(ErreurExport::Filtre("choisissez un journal comptable".to_owned()));
    }
    if du > au {
        return Err(ErreurExport::Filtre(format!("période inversée : du {du} au {au}")));
    }
    let fiche: Journal = dokos.lire(DOCTYPE_JOURNAL, journal)?;
    let reglements = est_journal_de_banque(&fiche);
    let comptes: Vec<Compte> = dokos.lister_tout(
        DOCTYPE_COMPTE,
        &Liste::new(&["name", "account_number", "account_type"]).ordre("name asc"),
        COMPTES_MAX,
    )?;
    let liste = Liste::new(CHAMPS_ECRITURE)
        .filtre(Filtre::egal("accounting_journal", journal))
        .filtre(Filtre::entre("posting_date", du.to_string(), au.to_string()))
        // Écritures annulées et à-nouveaux : exclus, comme dans le rapport.
        .filtre(Filtre::egal("is_cancelled", 0))
        .filtre(Filtre::different("is_opening", "Yes"))
        .ordre("posting_date asc, voucher_no asc, creation asc, name asc");
    // Une de plus que le plafond, pour savoir s'il est dépassé sans rien tronquer.
    let ecritures: Vec<Ecriture> = dokos.lister_tout(DOCTYPE_ECRITURE, &liste, ECRITURES_MAX + 1)?;
    if ecritures.len() > ECRITURES_MAX {
        return Err(ErreurExport::Filtre(format!("plus de {ECRITURES_MAX} écritures sur cette période : réduisez-la")));
    }
    let (ecritures, pieces_ecartees) =
        if est_journal_des_dons(&fiche) { garder_ecritures_de_journal(ecritures) } else { (ecritures, Vec::new()) };
    let factures = if reglements { Some(lire_factures_reglees(dokos, du, au)?) } else { None };
    let mut grand_livre = transformer(&ecritures, &comptes, factures.as_ref());
    grand_livre.ecartees.extend(pieces_ecartees);
    Ok(grand_livre)
}

/// Factures réglées par les paiements et écritures de journal de la période,
/// tous journaux confondus : la ligne de tiers qui porte le lien peut être
/// rangée dans un autre journal que la ligne de banque.
fn lire_factures_reglees<T: Transport>(dokos: &Dokos<T>, du: Date, au: Date) -> Result<FacturesParPiece, ErreurExport> {
    let liste = Liste::new(&["voucher_no", "against_voucher_type", "against_voucher"])
        .filtre(Filtre::entre("posting_date", du.to_string(), au.to_string()))
        .filtre(Filtre::egal("is_cancelled", 0))
        .filtre(Filtre::parmi("voucher_type", TYPES_PIECES_REGLEMENTS))
        .filtre(Filtre::parmi("against_voucher_type", TYPES_FACTURES))
        .ordre("voucher_no asc, creation asc, name asc");
    let liens: Vec<LienFacture> = dokos.lister_tout(DOCTYPE_ECRITURE, &liste, ECRITURES_MAX + 1)?;
    if liens.len() > ECRITURES_MAX {
        return Err(ErreurExport::Filtre(format!(
            "plus de {ECRITURES_MAX} règlements sur cette période : réduisez-la"
        )));
    }
    Ok(factures_par_piece(liens))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::transport::faux::FauxTransport;

    fn jour(texte: &str) -> Date {
        texte.parse().expect("date")
    }

    fn compte(id: &str, numero: &str, type_compte: &str) -> Compte {
        Compte { id: id.into(), account_number: numero.into(), account_type: type_compte.into() }
    }

    fn ecriture(date: &str, compte: &str, debit: f64, credit: f64, tiers: &str, piece: &str) -> Ecriture {
        Ecriture {
            posting_date: date.into(),
            account: compte.into(),
            debit,
            credit,
            party: tiers.into(),
            voucher_no: piece.into(),
            voucher_type: String::new(),
            against_voucher_type: String::new(),
            against_voucher: String::new(),
        }
    }

    fn reglant(mut e: Ecriture, type_document: &str, document: &str) -> Ecriture {
        e.against_voucher_type = type_document.into();
        e.against_voucher = document.into();
        e
    }

    fn lien(piece: &str, type_document: &str, document: &str) -> LienFacture {
        LienFacture {
            voucher_no: piece.into(),
            against_voucher_type: type_document.into(),
            against_voucher: document.into(),
        }
    }

    #[test]
    fn refinterne_des_reglements_avec_les_factures() {
        let factures = factures_par_piece([
            lien("ACC-PAY-1", "Sales Invoice", "F-1"),
            lien("ACC-PAY-1", "Sales Invoice", "F-2"),
            lien("ACC-PAY-1", "Sales Invoice", "F-1"),
            lien("ACC-PAY-2", "Purchase Invoice", "FA-9"),
            lien("ACC-PAY-3", "Sales Order", "CMD-1"),
            lien("ACC-JV-1", "Sales Invoice", "ACC-JV-1"),
        ]);
        let ecritures = [
            ecriture("2026-10-05", "51200000 - Banque - SLA", 150.0, 0.0, "", "ACC-PAY-1"),
            reglant(
                ecriture("2026-10-05", "411 - Clients - SLA", 0.0, 100.0, "A", "ACC-PAY-1"),
                "Sales Invoice",
                "F-1",
            ),
            reglant(ecriture("2026-10-05", "411 - Clients - SLA", 0.0, 50.0, "A", "ACC-PAY-1"), "Sales Invoice", "F-2"),
            ecriture("2026-10-06", "51200000 - Banque - SLA", 0.0, 80.0, "", "ACC-PAY-2"),
            ecriture("2026-10-07", "51200000 - Banque - SLA", 30.0, 0.0, "", "ACC-PAY-3"),
            ecriture("2026-10-08", "62700000 - Frais bancaires - SLA", 2.0, 0.0, "", "ACC-JV-1"),
        ];
        let gl = transformer(&ecritures, &[], Some(&factures));
        let references: Vec<&str> = gl.lignes.iter().map(|l| l.reference.as_str()).collect();
        assert_eq!(references, ["F-1, F-2", "F-1", "F-2", "FA-9", "ACC-PAY-3", "ACC-JV-1"]);

        let hors_banque = transformer(&ecritures, &[], None);
        assert_eq!(hors_banque.lignes[1].reference, "ACC-PAY-1", "autres journaux : numéro de la pièce");
    }

    #[test]
    fn lecture_d_un_journal_de_banque() {
        let faux = FauxTransport::new();
        faux.repondre_json(200, &json!({"data": {"name": "BQ - SLA", "journal_code": "BQ", "type": "Bank"}}));
        faux.repondre_json(200, &json!({"data": []}));
        faux.repondre_json(
            200,
            &json!({"data": [{"posting_date": "2026-10-05", "account": "51200000 - Banque - SLA", "debit": 150.0,
                              "credit": 0.0, "party": null, "voucher_no": "ACC-PAY-1",
                              "against_voucher_type": null, "against_voucher": null}]}),
        );
        faux.repondre_json(
            200,
            &json!({"data": [
                {"voucher_no": "ACC-PAY-1", "against_voucher_type": "Sales Invoice", "against_voucher": "F-1"},
                {"voucher_no": "ACC-PAY-1", "against_voucher_type": "Sales Invoice", "against_voucher": "F-2"},
            ]}),
        );
        let gl = lire_grand_livre(&Dokos::new(&faux), "BQ - SLA", jour("2026-10-01"), jour("2026-10-31"))
            .expect("grand livre");
        assert_eq!(gl.lignes[0].reference, "F-1, F-2");

        let requetes = faux.requetes();
        assert_eq!(requetes[0].chemin, "/api/resource/Accounting%20Journal/BQ%20-%20SLA");
        assert_eq!(requetes[3].chemin, "/api/resource/GL%20Entry");
        let filtres = requetes[3].parametre("filters").unwrap_or_default().to_owned();
        for attendu in [
            r#"["posting_date","between",["2026-10-01","2026-10-31"]]"#,
            r#"["is_cancelled","=",0]"#,
            r#"["voucher_type","in",["Payment Entry","Journal Entry"]]"#,
            r#"["against_voucher_type","in",["Sales Invoice","Purchase Invoice"]]"#,
        ] {
            assert!(filtres.contains(attendu), "{attendu} absent de {filtres}");
        }
        assert!(!filtres.contains("accounting_journal"), "tous journaux confondus : {filtres}");
    }

    #[test]
    fn code_des_comptes() {
        assert_eq!(code_compte("411 - Clients - SLA"), Some(411));
        assert_eq!(code_compte(" 44571100 - TVA collectée - SLA"), Some(44_571_100));
        assert_eq!(code_compte("Clients - SLA"), None);
        assert_eq!(code_compte(""), None);
        assert_eq!(code_compte("99999999999999999999999 - trop long"), None);
    }

    #[test]
    fn format_du_fichier() {
        let comptes =
            [compte("411 - Clients - SLA", "411", "Receivable"), compte("706 - Ventes - SLA", "706", "Income Account")];
        let ecritures = [
            ecriture("2026-10-31", "411 - Clients - SLA", 120.0, 0.0, " Mairie de Crest ", "ACC-SINV-1"),
            ecriture("2026-10-31", "706 - Ventes - SLA", 0.0, 100.0, "", "ACC-SINV-1"),
            ecriture("2026-10-31", "44571100 - TVA collectée - SLA", 0.0, 20.0, "", "ACC-SINV-1"),
        ];
        let gl = transformer(&ecritures, &comptes, None);
        assert_eq!(gl.lignes.len(), 3);
        let clients = &gl.lignes[0];
        assert_eq!((clients.general, clients.auxiliaire), (411, "ERP"));
        assert_eq!(clients.libelle, "Mairie de Crest");
        assert_eq!(clients.reference, "ACC-SINV-1");
        assert_eq!(clients.date, jour("2026-10-31"));
        assert_eq!((gl.lignes[1].general, gl.lignes[1].auxiliaire, gl.lignes[1].credit), (706, "", 100.0));
        assert_eq!(gl.lignes[2].general, 44_571_100, "code tel quel, comptes inconnus du plan compris");
        assert_eq!((gl.total_debit, gl.total_credit), (120.0, 120.0));
        assert!(gl.ecartees.is_empty());
    }

    #[test]
    fn journal_de_banque() {
        let j = |code: &str, type_journal: &str| Journal {
            id: format!("{code} - SLA"),
            journal_code: code.into(),
            journal_name: String::new(),
            type_journal: type_journal.into(),
        };
        assert!(est_journal_de_banque(&j("BQ", "Miscellaneous")), "code BQ, quel que soit le type");
        assert!(est_journal_de_banque(&j(" bq ", "")));
        assert!(est_journal_de_banque(&j("BNQ", "Bank")), "type Banque");
        assert!(!est_journal_de_banque(&j("CAI", "Cash")), "caisse : pièce inchangée");
        assert!(!est_journal_de_banque(&j("VEN", "Sales")));
        assert!(!est_journal_de_banque(&j("OD", "Miscellaneous")));
    }

    #[test]
    fn journal_du_fichier() {
        assert_eq!("VEN".parse(), Ok(JournalFichier::Ven));
        assert_eq!(" rec ".parse(), Ok(JournalFichier::Rec));
        assert_eq!("".parse(), Ok(JournalFichier::Ven), "vide : VEN");
        assert!("ACH".parse::<JournalFichier>().expect_err("inconnu").contains("VEN ou REC"));
        assert_eq!((JournalFichier::Ven.code(), JournalFichier::Rec.to_string().as_str()), ("VEN", "REC"));
    }

    #[test]
    fn auxiliaire_sur_tous_les_comptes_411() {
        let ecritures = [
            ecriture("2026-10-01", "411 - Clients - SLA", 1.0, 0.0, "", "P"),
            ecriture("2026-10-01", "4110 - Clients douteux - SLA", 1.0, 0.0, "", "P"),
            ecriture("2026-10-01", "41100000 - Clients - SLA", 1.0, 0.0, "", "P"),
            ecriture("2026-10-01", "4191 - Avances - SLA", 0.0, 1.0, "", "P"),
            ecriture("2026-10-01", "41 - Tiers - SLA", 0.0, 1.0, "", "P"),
            ecriture("2026-10-01", "51132000 - Banque - SLA", 0.0, 1.0, "", "P"),
        ];
        let gl = transformer(&ecritures, &[], None);
        let auxiliaires: Vec<&str> = gl.lignes.iter().map(|l| l.auxiliaire).collect();
        assert_eq!(auxiliaires, ["ERP", "ERP", "ERP", "", "", ""]);
    }

    #[test]
    fn valeurs_nettes_sur_les_comptes_de_tiers() {
        let comptes = [
            compte("411 - Clients - SLA", "411", "Receivable"),
            compte("658 - Charges - SLA", "658", "Expense Account"),
        ];
        let ecritures = [
            ecriture("2026-10-01", "411 - Clients - SLA", 150.0, 50.0, "A", "P1"),
            ecriture("2026-10-01", "411 - Clients - SLA", 10.0, 30.0, "A", "P2"),
            ecriture("2026-10-01", "658 - Charges - SLA", 10.0, 3.0, "", "P3"),
        ];
        let gl = transformer(&ecritures, &comptes, None);
        assert_eq!((gl.lignes[0].debit, gl.lignes[0].credit), (100.0, 0.0));
        assert_eq!((gl.lignes[1].debit, gl.lignes[1].credit), (0.0, 20.0));
        assert_eq!((gl.lignes[2].debit, gl.lignes[2].credit), (10.0, 3.0), "hors tiers : valeurs brutes");
    }

    #[test]
    fn numero_du_plan_comptable_a_defaut_de_chiffres_dans_le_nom() {
        let comptes = [compte("Clients", "411", "Receivable")];
        let gl = transformer(&[ecriture("2026-10-01", "Clients", 5.0, 0.0, "", "P")], &comptes, None);
        assert_eq!((gl.lignes[0].general, gl.lignes[0].auxiliaire), (411, "ERP"));
    }

    #[test]
    fn ecritures_ecartees_et_signalees() {
        let ecritures = [
            ecriture("2026-10-01", "Sans numéro", 1.0, 0.0, "", "P1"),
            ecriture("2026-10-01", "Sans numéro", 2.0, 0.0, "", "P1"),
            ecriture("hier", "706 - Ventes - SLA", 0.0, 1.0, "", "P2"),
            ecriture("2026-10-01", "706 - Ventes - SLA", 0.0, 1.0, "", "P3"),
        ];
        let gl = transformer(&ecritures, &[], None);
        assert_eq!(gl.lignes.len(), 1);
        assert_eq!(gl.ecartees.len(), 2, "une phrase par cas, sans doublon : {:?}", gl.ecartees);
        assert!(gl.ecartees.iter().any(|e| e.contains("Sans numéro")));
        assert!(gl.ecartees.iter().any(|e| e.contains("hier")));
    }

    #[test]
    fn lecture_avec_filtres_de_dokos() {
        let faux = FauxTransport::new();
        faux.repondre_json(200, &json!({"data": {"name": "VEN - SLA", "journal_code": "VEN", "type": "Sales"}}));
        faux.repondre_json(
            200,
            &json!({"data": [{"name": "411 - Clients - SLA", "account_number": "411", "account_type": "Receivable"}]}),
        );
        faux.repondre_json(
            200,
            &json!({"data": [
                {"posting_date": "2026-10-31", "account": "411 - Clients - SLA", "debit": 120.0, "credit": null,
                 "party": "Mairie", "voucher_no": "ACC-SINV-1"},
            ]}),
        );
        let gl = lire_grand_livre(&Dokos::new(&faux), " VEN - SLA ", jour("2026-10-01"), jour("2026-10-31"))
            .expect("grand livre");
        assert_eq!(gl.lignes.len(), 1);
        assert_eq!((gl.lignes[0].debit, gl.lignes[0].credit), (120.0, 0.0), "crédit nul lu comme zéro");

        let requetes = faux.requetes();
        assert_eq!(requetes.len(), 3, "journal des ventes : pas de lecture des factures réglées");
        assert_eq!(requetes[0].chemin, "/api/resource/Accounting%20Journal/VEN%20-%20SLA");
        assert_eq!(requetes[1].chemin, "/api/resource/Account");
        assert_eq!(requetes[2].chemin, "/api/resource/GL%20Entry");
        let filtres = requetes[2].parametre("filters").unwrap_or_default().to_owned();
        for attendu in [
            r#"["accounting_journal","=","VEN - SLA"]"#,
            r#"["posting_date","between",["2026-10-01","2026-10-31"]]"#,
            r#"["is_cancelled","=",0]"#,
            r#"["is_opening","!=","Yes"]"#,
        ] {
            assert!(filtres.contains(attendu), "{attendu} absent de {filtres}");
        }
        assert_eq!(requetes[2].parametre("order_by"), Some("posting_date asc, voucher_no asc, creation asc, name asc"));
        assert!(requetes.iter().all(|r| r.methode == crate::transport::Methode::Get));
    }

    #[test]
    fn journal_des_dons_limite_aux_ecritures_de_journal() {
        let faux = FauxTransport::new();
        faux.repondre_json(
            200,
            &json!({"data": {"name": "Dons_Adhesions", "journal_code": "DON", "type": "Miscellaneous"}}),
        );
        faux.repondre_json(200, &json!({"data": []}));
        faux.repondre_json(
            200,
            &json!({"data": [
                {"posting_date": "2026-11-03", "account": "51160000 - HELLO ASSO - ALA", "debit": 50.0,
                 "credit": 0.0, "party": null, "voucher_no": "ACC-JV-1", "voucher_type": "Journal Entry"},
                {"posting_date": "2026-11-03", "account": "75870000 - DONS - ALA", "debit": 0.0,
                 "credit": 50.0, "party": null, "voucher_no": "ACC-JV-1", "voucher_type": "Journal Entry"},
                {"posting_date": "2026-11-04", "account": "51140000 - VIREMENTS CLIENTS - ALA", "debit": 30.0,
                 "credit": 0.0, "party": null, "voucher_no": "ACC-PAY-7", "voucher_type": "Payment Entry"},
                {"posting_date": "2026-11-04", "account": "4110000 - Clients - ALA", "debit": 0.0,
                 "credit": 30.0, "party": "Dupont", "voucher_no": "ACC-PAY-7", "voucher_type": "Payment Entry"},
            ]}),
        );
        let gl = lire_grand_livre(&Dokos::new(&faux), "Dons_Adhesions", jour("2026-11-01"), jour("2026-11-30"))
            .expect("grand livre");
        let generaux: Vec<u64> = gl.lignes.iter().map(|l| l.general).collect();
        assert_eq!(generaux, [51_160_000, 75_870_000], "paiement en 411 écarté");
        assert_eq!((gl.total_debit, gl.total_credit), (50.0, 50.0));
        assert_eq!(gl.ecartees.len(), 1, "une phrase par pièce : {:?}", gl.ecartees);
        assert!(gl.ecartees[0].contains("ACC-PAY-7") && gl.ecartees[0].contains("écriture de paiement"));
        let filtres = faux.requetes()[2].parametre("filters").unwrap_or_default().to_owned();
        assert!(!filtres.contains("voucher_type"), "filtré après lecture, pour signaler : {filtres}");
    }

    #[test]
    fn journal_des_dons_reconnu() {
        let j = |id: &str, code: &str, nom: &str| Journal {
            id: id.into(),
            journal_code: code.into(),
            journal_name: nom.into(),
            type_journal: "Miscellaneous".into(),
        };
        assert!(est_journal_des_dons(&j("Dons_Adhesions", "", "")));
        assert!(est_journal_des_dons(&j("DON - ALA", " dons_adhesions ", "")));
        assert!(est_journal_des_dons(&j("DON - ALA", "DON", "Dons_Adhesions")));
        assert!(!est_journal_des_dons(&j("BQ - ALA", "BQ", "Banque")));
    }

    #[test]
    fn periode_et_journal_verifies_avant_toute_lecture() {
        let faux = FauxTransport::new();
        let dokos = Dokos::new(&faux);
        assert!(matches!(
            lire_grand_livre(&dokos, "VEN - SLA", jour("2026-11-01"), jour("2026-10-01")),
            Err(ErreurExport::Filtre(m)) if m.contains("inversée")
        ));
        assert!(matches!(
            lire_grand_livre(&dokos, "  ", jour("2026-10-01"), jour("2026-10-31")),
            Err(ErreurExport::Filtre(m)) if m.contains("journal")
        ));
        assert!(faux.requetes().is_empty());
    }

    #[test]
    fn liste_des_journaux() {
        let faux = FauxTransport::new();
        faux.repondre_json(
            200,
            &json!({"data": [{"name": "VEN - SLA", "journal_code": "VEN", "journal_name": "Ventes", "type": "Sales"}]}),
        );
        let journaux = lister_journaux(&Dokos::new(&faux)).expect("journaux");
        assert_eq!(journaux[0].id, "VEN - SLA");
        assert_eq!((journaux[0].journal_code.as_str(), journaux[0].type_journal.as_str()), ("VEN", "Sales"));
        let requete = &faux.requetes()[0];
        assert_eq!(requete.chemin, "/api/resource/Accounting%20Journal");
        assert_eq!(requete.parametre("filters"), Some(r#"[["disabled","=",0]]"#));
    }
}
