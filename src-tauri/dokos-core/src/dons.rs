//! Reçus fiscaux (`Recus fiscaux`) à valider, en lecture seule.
//!
//! La validation reste humaine et se fait dans Dokos, par le workflow : elle
//! crée l'écriture du journal des dons (Server Script). Ici, chaque reçu en
//! brouillon est seulement analysé pour dire s'il peut être validé :
//! - paiement en ligne (HelloAsso) : `transaction_reference` n'est remplie que
//!   si le paiement est allé jusqu'au bout ; vide, le reçu ne doit pas être
//!   validé ;
//! - virement ou chèque : à vérifier dans le rapprochement bancaire de Cegid
//!   Loop ;
//! - espèces, don en nature, abandon de frais, titres : justificatif à vérifier.
//!
//! Les contrôles qui feraient échouer la validation (combinaison type ×
//! donateur non comptabilisée, montant nul, champ obligatoire vide, écriture
//! déjà liée) sont signalés avant. Aucun libellé d'état du workflow n'est codé
//! en dur : il est affiché tel que Dokos le donne.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer};

use crate::client::{Dokos, Filtre, Liste};
use crate::erreur::DokosError;
use crate::meta::lire_meta;
use crate::transport::Transport;
use crate::types::texte_ou_vide;

pub const DOCTYPE_RECUS: &str = "Recus fiscaux";
pub const DOCTYPE_ECRITURE: &str = "Journal Entry";
/// Reçus en brouillon lus au plus.
pub const RECUS_MAX: u32 = 500;

/// Champs toujours présents (standard ou dans l'export du DocType).
const CHAMPS_BASE: &[&str] = &[
    "name",
    "docstatus",
    "owner",
    "type_de_donateur",
    "prenom",
    "nom",
    "nom_de_lentreprise",
    "email",
    "numero_rue",
    "rue",
    "code_postal",
    "ville",
    "date_du_don",
    "montant_du_don",
    "mode_de_paiement",
    "type_transaction",
    "payment_gateway",
    "transaction_reference",
];
/// Champs ajoutés plus tard : demandés seulement s'ils existent dans Dokos.
const CHAMPS_FACULTATIFS: &[&str] = &["workflow_state", "nature_don"];

fn nombre_ou_zero<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(0.0))
}

/// Reçu fiscal tel que Dokos le renvoie (champ absent ou nul : vide).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Recu {
    #[serde(rename = "name", deserialize_with = "texte_ou_vide")]
    pub id: String,
    pub docstatus: u8,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub owner: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub workflow_state: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub type_de_donateur: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub prenom: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub nom: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub nom_de_lentreprise: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub email: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub numero_rue: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub rue: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub code_postal: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub ville: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub date_du_don: String,
    #[serde(deserialize_with = "nombre_ou_zero")]
    pub montant_du_don: f64,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub mode_de_paiement: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub type_transaction: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub nature_don: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub payment_gateway: String,
    #[serde(deserialize_with = "texte_ou_vide")]
    pub transaction_reference: String,
}

impl Recu {
    /// Nom du donateur : l'entreprise, sinon « Prénom NOM », sinon l'e-mail.
    pub fn donateur(&self) -> String {
        let personne = format!("{} {}", self.prenom.trim(), self.nom.trim()).trim().to_owned();
        let entreprise = self.nom_de_lentreprise.trim();
        if self.type_de_donateur == "Entreprise" && !entreprise.is_empty() {
            entreprise.to_owned()
        } else if !personne.is_empty() {
            personne
        } else if !entreprise.is_empty() {
            entreprise.to_owned()
        } else {
            self.email.trim().to_owned()
        }
    }

    /// Paiement en ligne : passerelle renseignée, carte ou prélèvement, ou référence HelloAsso.
    pub fn en_ligne(&self) -> bool {
        !self.payment_gateway.trim().is_empty()
            || matches!(self.mode_de_paiement.trim(), "CB" | "Prélèvement SEPA")
            || self.transaction_reference.trim().starts_with("HA-")
    }

    /// État de workflow « rejeté » (libellé lu dans Dokos, comparé sans casse).
    pub fn rejete(&self) -> bool {
        self.workflow_state.to_lowercase().contains("rejet")
    }

    /// Nature du don (`Numéraire` si le champ est vide ou absent).
    fn nature(&self) -> &str {
        match self.nature_don.trim() {
            "" => "Numéraire",
            n => n,
        }
    }
}

/// Ce qu'il faut faire d'un reçu, du plus urgent au plus simple.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Etat {
    /// Ne pas valider : paiement non abouti, ou la validation échouerait.
    NePasValider,
    /// Espèces, nature, abandon de frais, titres : justificatif à vérifier.
    AVerifier,
    /// Virement ou chèque : vérifier dans le rapprochement bancaire de Cegid Loop.
    VerifierCegid,
    /// Paiement en ligne abouti, contrôles bons : peut être validé.
    Pret,
    /// Rejeté dans le workflow : rappelé pour mémoire.
    Rejete,
}

impl Etat {
    pub fn code(self) -> &'static str {
        match self {
            Self::NePasValider => "ne_pas_valider",
            Self::AVerifier => "a_verifier",
            Self::VerifierCegid => "verifier_cegid",
            Self::Pret => "pret",
            Self::Rejete => "rejete",
        }
    }

    pub fn libelle(self) -> &'static str {
        match self {
            Self::NePasValider => "ne pas valider",
            Self::AVerifier => "à vérifier",
            Self::VerifierCegid => "à vérifier sur Cegid Loop",
            Self::Pret => "prêt à valider",
            Self::Rejete => "rejeté",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Analyse {
    pub etat: Etat,
    pub raisons: Vec<String>,
}

/// Ce que l'analyse d'un reçu doit savoir des autres documents.
#[derive(Debug, Clone, Default)]
pub struct Contexte {
    /// Reçus qui ont déjà une écriture validée (`Journal Entry.cheque_no`).
    pub avec_ecriture: BTreeSet<String>,
    /// Référence de transaction → reçus non annulés qui la portent.
    pub references: BTreeMap<String, Vec<String>>,
}

/// Combinaisons comptabilisées par le script de validation (`type_transaction|type_de_donateur`).
const COMBINAISONS: &[(&str, &str)] = &[("Don", "Particulier"), ("Adhesion", "Particulier"), ("Don", "Entreprise")];

/// Analyse un reçu en brouillon. Pure : les autres documents viennent du `contexte`.
pub fn analyser(recu: &Recu, contexte: &Contexte) -> Analyse {
    if recu.rejete() {
        return Analyse {
            etat: Etat::Rejete, raisons: vec![format!("état « {} » dans Dokos", recu.workflow_state)]
        };
    }
    let mut bloquantes = Vec::new();
    let mut raisons = Vec::new();

    // Contrôles qui feraient échouer la validation (script de l'écriture comptable).
    let transaction = match recu.type_transaction.trim() {
        "" => "Don",
        t => t,
    };
    let donateur = recu.type_de_donateur.trim();
    if !COMBINAISONS.iter().any(|&(t, d)| t == transaction && d == donateur) {
        bloquantes.push(format!(
            "{transaction} × {} : combinaison sans compte comptable, la validation serait refusée",
            if donateur.is_empty() { "donateur non précisé" } else { donateur }
        ));
    }
    if recu.nature() == "Abandon de frais" && donateur != "Particulier" {
        bloquantes.push("abandon de frais réservé aux particuliers".to_owned());
    }
    if recu.montant_du_don <= 0.0 {
        bloquantes.push("montant nul ou absent".to_owned());
    }
    let manquants: Vec<&str> = [
        ("e-mail", &recu.email),
        ("rue", &recu.rue),
        ("code postal", &recu.code_postal),
        ("ville", &recu.ville),
        ("date du don", &recu.date_du_don),
    ]
    .into_iter()
    .filter(|(_, v)| v.trim().is_empty())
    .map(|(nom, _)| nom)
    .collect();
    if !manquants.is_empty() {
        bloquantes.push(format!("à compléter : {}", manquants.join(", ")));
    }
    if contexte.avec_ecriture.contains(&recu.id) {
        bloquantes.push("une écriture comptable validée existe déjà pour ce reçu : à examiner".to_owned());
    }
    let reference = recu.transaction_reference.trim();
    if let Some(autres) = contexte.references.get(reference) {
        let autres: Vec<&str> = autres.iter().map(String::as_str).filter(|n| *n != recu.id).collect();
        if !reference.is_empty() && !autres.is_empty() {
            bloquantes.push(format!("même référence que {}", autres.join(", ")));
        }
    }

    // Preuve du paiement, selon son origine.
    let nature = recu.nature();
    let etat_paiement = if nature != "Numéraire" {
        raisons.push(match nature {
            "Titres" => "don de titres : justificatif à vérifier (aucune écriture ne sera créée)".to_owned(),
            n => format!("{} : justificatif à vérifier", n.to_lowercase()),
        });
        Etat::AVerifier
    } else if recu.en_ligne() {
        if reference.is_empty() {
            bloquantes.push(
                "paiement en ligne sans référence de transaction : le paiement n'est pas allé jusqu'au bout".to_owned(),
            );
            Etat::NePasValider
        } else {
            raisons.push(format!("paiement en ligne abouti (référence {reference})"));
            Etat::Pret
        }
    } else {
        match recu.mode_de_paiement.trim() {
            "Virement" | "Chèque" => {
                raisons.push(format!(
                    "{} : vérifiez dans le rapprochement bancaire de Cegid Loop qu'il est bien arrivé",
                    recu.mode_de_paiement.trim().to_lowercase()
                ));
                Etat::VerifierCegid
            }
            "Espèce" => {
                raisons.push("espèces : vérifiez la caisse".to_owned());
                Etat::AVerifier
            }
            "" => {
                raisons.push("mode de paiement non précisé : vérifiez le paiement".to_owned());
                Etat::AVerifier
            }
            m => {
                raisons.push(format!("{m} : vérifiez le paiement"));
                Etat::AVerifier
            }
        }
    };

    if bloquantes.is_empty() {
        Analyse { etat: etat_paiement, raisons }
    } else {
        bloquantes.extend(raisons);
        Analyse { etat: Etat::NePasValider, raisons: bloquantes }
    }
}

/// Reçus en brouillon et ce qu'il faut en savoir pour les analyser.
#[derive(Debug, Clone, Default)]
pub struct RecusAValider {
    pub recus: Vec<Recu>,
    pub contexte: Contexte,
    pub avertissements: Vec<String>,
}

/// Lit les reçus en brouillon (`docstatus = 0`), du don le plus ancien au
/// plus récent, puis les écritures déjà liées et les références partagées.
/// Lecture seule.
pub fn recus_a_valider<T: Transport>(dokos: &Dokos<T>) -> Result<RecusAValider, DokosError> {
    let meta = lire_meta(dokos, DOCTYPE_RECUS)?;
    let mut avertissements = Vec::new();
    let mut champs: Vec<&str> = CHAMPS_BASE.to_vec();
    for &champ in CHAMPS_FACULTATIFS {
        if meta.a_champ(champ) {
            champs.push(champ);
        } else {
            avertissements.push(format!("champ « {champ} » absent du DocType {DOCTYPE_RECUS} : non contrôlé"));
        }
    }
    let liste = Liste::new(&champs).filtre(Filtre::egal("docstatus", 0)).ordre("date_du_don asc").limite(RECUS_MAX);
    let recus: Vec<Recu> = dokos.lister(DOCTYPE_RECUS, &liste)?;
    if recus.len() as u32 >= RECUS_MAX {
        avertissements.push(format!("seuls les {RECUS_MAX} premiers reçus sont affichés"));
    }

    let mut contexte = Contexte::default();
    if recus.is_empty() {
        return Ok(RecusAValider { recus, contexte, avertissements });
    }
    let noms: Vec<&str> = recus.iter().map(|r| r.id.as_str()).collect();
    match ecritures_liees(dokos, &noms) {
        Ok(liees) => contexte.avec_ecriture = liees,
        Err(DokosError::Permission(_)) => avertissements
            .push(format!("lecture des écritures ({DOCTYPE_ECRITURE}) refusée : écritures déjà liées non contrôlées")),
        Err(e) => return Err(e),
    }
    let references: BTreeSet<&str> =
        recus.iter().map(|r| r.transaction_reference.trim()).filter(|r| !r.is_empty()).collect();
    if !references.is_empty() {
        contexte.references = reference_partagees(dokos, &references.into_iter().collect::<Vec<_>>())?;
    }
    Ok(RecusAValider { recus, contexte, avertissements })
}

/// Noms des reçus qui ont déjà une écriture validée (`cheque_no` = nom du reçu).
fn ecritures_liees<T: Transport>(dokos: &Dokos<T>, noms: &[&str]) -> Result<BTreeSet<String>, DokosError> {
    #[derive(Deserialize)]
    struct Ecriture {
        #[serde(default, deserialize_with = "texte_ou_vide")]
        cheque_no: String,
    }
    let liste = Liste::new(&["name", "cheque_no"])
        .filtre(Filtre::parmi("cheque_no", noms))
        .filtre(Filtre::egal("docstatus", 1))
        .limite(RECUS_MAX);
    let ecritures: Vec<Ecriture> = dokos.lister(DOCTYPE_ECRITURE, &liste)?;
    Ok(ecritures.into_iter().map(|e| e.cheque_no).collect())
}

/// Référence → reçus non annulés qui la portent (brouillons et validés).
fn reference_partagees<T: Transport>(
    dokos: &Dokos<T>,
    references: &[&str],
) -> Result<BTreeMap<String, Vec<String>>, DokosError> {
    #[derive(Deserialize)]
    struct Ligne {
        #[serde(default, deserialize_with = "texte_ou_vide")]
        name: String,
        #[serde(default, deserialize_with = "texte_ou_vide")]
        transaction_reference: String,
    }
    let liste = Liste::new(&["name", "transaction_reference"])
        .filtre(Filtre::parmi("transaction_reference", references))
        .filtre(Filtre::different("docstatus", 2))
        .limite(RECUS_MAX * 2);
    let lignes: Vec<Ligne> = dokos.lister(DOCTYPE_RECUS, &liste)?;
    let mut partagees: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for l in lignes {
        partagees.entry(l.transaction_reference.trim().to_owned()).or_default().push(l.name);
    }
    Ok(partagees)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::meta::tests::reponse_meta;
    use crate::transport::faux::FauxTransport;

    fn recu(id: &str) -> Recu {
        Recu {
            id: id.into(),
            workflow_state: "En attente".into(),
            type_de_donateur: "Particulier".into(),
            prenom: "Lou".into(),
            nom: "FONTANEL".into(),
            email: "lou@example.org".into(),
            numero_rue: "3".into(),
            rue: "rue des Lilas".into(),
            code_postal: "26400".into(),
            ville: "Crest".into(),
            date_du_don: "2026-11-12".into(),
            montant_du_don: 50.0,
            type_transaction: "Don".into(),
            ..Recu::default()
        }
    }

    fn etat(r: &Recu) -> Etat {
        analyser(r, &Contexte::default()).etat
    }

    #[test]
    fn paiement_en_ligne_selon_la_reference() {
        let mut r = recu("RF-1");
        r.payment_gateway = "Helloasso".into();
        r.mode_de_paiement = "CB".into();
        let a = analyser(&r, &Contexte::default());
        assert_eq!(a.etat, Etat::NePasValider);
        assert!(a.raisons[0].contains("pas allé jusqu'au bout"), "{:?}", a.raisons);

        r.transaction_reference = "HA-2026-dons-lou@example.org".into();
        assert_eq!(etat(&r), Etat::Pret);
        // Référence HelloAsso seule : en ligne aussi.
        let mut s = recu("RF-2");
        s.transaction_reference = "HA-2026-dons-x".into();
        assert!(s.en_ligne());
        assert_eq!(etat(&s), Etat::Pret);
    }

    #[test]
    fn virement_cheque_especes_et_nature() {
        let mut r = recu("RF-1");
        r.mode_de_paiement = "Virement".into();
        let a = analyser(&r, &Contexte::default());
        assert_eq!(a.etat, Etat::VerifierCegid);
        assert!(a.raisons[0].contains("Cegid Loop"));
        r.mode_de_paiement = "Chèque".into();
        assert_eq!(etat(&r), Etat::VerifierCegid);
        r.mode_de_paiement = "Espèce".into();
        assert_eq!(etat(&r), Etat::AVerifier);
        r.nature_don = "Nature".into();
        assert_eq!(etat(&r), Etat::AVerifier);
        r.mode_de_paiement = String::new();
        r.nature_don = String::new();
        assert_eq!(etat(&r), Etat::AVerifier);
    }

    #[test]
    fn controles_bloquants() {
        let mut r = recu("RF-1");
        r.mode_de_paiement = "Virement".into();
        r.type_de_donateur = "Entreprise".into();
        r.type_transaction = "Adhesion".into();
        let a = analyser(&r, &Contexte::default());
        assert_eq!(a.etat, Etat::NePasValider);
        assert!(a.raisons[0].contains("Adhesion × Entreprise"));
        // La raison du paiement reste donnée après les blocages.
        assert!(a.raisons.last().is_some_and(|x| x.contains("Cegid Loop")));

        let mut b = recu("RF-2");
        b.type_transaction = String::new();
        b.mode_de_paiement = "Virement".into();
        assert_eq!(etat(&b), Etat::VerifierCegid, "type vide : Don");
        b.montant_du_don = 0.0;
        b.ville = " ".into();
        let a = analyser(&b, &Contexte::default());
        assert_eq!(a.etat, Etat::NePasValider);
        assert!(a.raisons.iter().any(|x| x == "à compléter : ville"));

        let mut c = recu("RF-3");
        c.nature_don = "Abandon de frais".into();
        c.type_de_donateur = "Entreprise".into();
        assert_eq!(etat(&c), Etat::NePasValider);
    }

    #[test]
    fn ecriture_existante_reference_partagee_et_rejet() {
        let mut r = recu("RF-1");
        r.transaction_reference = "HA-2026-dons-lou@example.org".into();
        let mut contexte = Contexte::default();
        contexte.references.insert(r.transaction_reference.clone(), vec!["RF-1".into()]);
        assert_eq!(analyser(&r, &contexte).etat, Etat::Pret, "seul à porter la référence");
        contexte.references.insert(r.transaction_reference.clone(), vec!["RF-1".into(), "RF-9".into()]);
        let a = analyser(&r, &contexte);
        assert_eq!(a.etat, Etat::NePasValider);
        assert!(a.raisons[0].contains("RF-9"));

        let mut contexte = Contexte::default();
        contexte.avec_ecriture.insert("RF-1".into());
        assert_eq!(analyser(&r, &contexte).etat, Etat::NePasValider);

        r.workflow_state = "Rejeté".into();
        assert_eq!(analyser(&r, &contexte).etat, Etat::Rejete);
    }

    #[test]
    fn donateur_affiche() {
        let mut r = recu("RF-1");
        assert_eq!(r.donateur(), "Lou FONTANEL");
        r.type_de_donateur = "Entreprise".into();
        r.nom_de_lentreprise = "Boulangerie Brassac".into();
        assert_eq!(r.donateur(), "Boulangerie Brassac");
        r.nom_de_lentreprise.clear();
        r.prenom.clear();
        r.nom.clear();
        assert_eq!(r.donateur(), "lou@example.org");
    }

    #[test]
    fn lecture_des_recus() {
        let faux = FauxTransport::new();
        faux.repondre_json(
            200,
            &reponse_meta(
                DOCTYPE_RECUS,
                json!([
                    {"fieldname": "workflow_state", "fieldtype": "Link"},
                    {"fieldname": "email", "fieldtype": "Data"},
                ]),
            ),
        );
        faux.repondre_json(
            200,
            &json!({"data": [
                {"name": "RF-1", "docstatus": 0, "workflow_state": "En attente", "montant_du_don": 30,
                 "transaction_reference": "HA-2026-dons-a@example.org", "payment_gateway": "Helloasso"},
                {"name": "RF-2", "docstatus": 0, "workflow_state": "En attente", "montant_du_don": null,
                 "mode_de_paiement": "Virement", "transaction_reference": null},
            ]}),
        );
        faux.repondre_json(200, &json!({"data": [{"name": "ACC-JV-1", "cheque_no": "RF-2"}]}));
        faux.repondre_json(
            200,
            &json!({"data": [{"name": "RF-1", "transaction_reference": "HA-2026-dons-a@example.org"}]}),
        );

        let lu = recus_a_valider(&Dokos::new(&faux)).expect("reçus");
        assert_eq!(lu.recus.len(), 2);
        assert_eq!(lu.recus[1].montant_du_don, 0.0);
        assert!(lu.contexte.avec_ecriture.contains("RF-2"));
        assert_eq!(lu.contexte.references.get("HA-2026-dons-a@example.org").map(Vec::len), Some(1));
        assert!(lu.avertissements.iter().any(|a| a.contains("nature_don")), "{:?}", lu.avertissements);

        let requetes = faux.requetes();
        let champs = requetes[1].parametre("fields").unwrap_or_default().to_owned();
        assert!(champs.contains("workflow_state") && !champs.contains("nature_don"), "{champs}");
        assert!(requetes[1].parametre("filters").is_some_and(|f| f.contains(r#"["docstatus","=",0]"#)));
        assert!(requetes[2].chemin.contains("Journal%20Entry"), "{}", requetes[2].chemin);
        assert!(requetes[2].parametre("filters").is_some_and(|f| f.contains(r#"["cheque_no","in",["RF-1","RF-2"]]"#)));
        assert!(requetes[3].parametre("filters").is_some_and(|f| f.contains(r#"["docstatus","!=",2]"#)));
    }

    #[test]
    fn ecritures_illisibles_ne_bloquent_pas() {
        let faux = FauxTransport::new();
        faux.repondre_json(200, &reponse_meta(DOCTYPE_RECUS, json!([{"fieldname": "workflow_state", "fieldtype": "Link"}, {"fieldname": "nature_don", "fieldtype": "Select"}])));
        faux.repondre_json(200, &json!({"data": [{"name": "RF-1", "mode_de_paiement": "Virement"}]}));
        faux.repondre_json(403, &json!({"exc_type": "PermissionError"}));
        let lu = recus_a_valider(&Dokos::new(&faux)).expect("reçus");
        assert_eq!(lu.recus.len(), 1);
        assert!(lu.avertissements.iter().any(|a| a.contains("refusée")), "{:?}", lu.avertissements);
        assert_eq!(faux.requetes().len(), 3, "aucune référence : pas de troisième lecture");
    }
}
