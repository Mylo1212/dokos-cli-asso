//! Dons : reçus fiscaux en brouillon et ce qu'il faut en faire avant de les
//! valider dans Dokos. Lecture seule : l'appli ne valide, ne rejette ni
//! n'annule aucun reçu.

use dokos_core::dons::{DOCTYPE_RECUS, Etat, RecusAValider, analyser, recus_a_valider};
use dokos_core::{Dokos, Transport};

use crate::erreurs::erreur as texte;
use crate::services::{Resultat, lien_desk};
use crate::vues::{RecuVue, RecusVue};

/// Reçus à valider, du plus urgent (ne pas valider) au plus simple (prêt), les
/// rejetés en dernier ; à état égal, du don le plus ancien au plus récent.
pub fn recus<T: Transport>(dokos: &Dokos<T>, base: &str) -> Resultat<RecusVue> {
    let lu = recus_a_valider(dokos).map_err(texte)?;
    Ok(vue(lu, base))
}

fn vue(lu: RecusAValider, base: &str) -> RecusVue {
    let RecusAValider { recus, contexte, avertissements } = lu;
    let mut analyses: Vec<_> = recus.into_iter().map(|r| (analyser(&r, &contexte), r)).collect();
    // Tri stable : l'ordre de Dokos (date du don) est gardé à état égal.
    analyses.sort_by_key(|(a, _)| a.etat);
    let mut v = RecusVue { avertissements, ..RecusVue::default() };
    for (a, r) in analyses {
        match a.etat {
            Etat::Pret => v.prets += 1,
            Etat::VerifierCegid => v.verifier_cegid += 1,
            Etat::AVerifier => v.a_verifier += 1,
            Etat::NePasValider => v.ne_pas_valider += 1,
            Etat::Rejete => v.rejetes += 1,
        }
        if a.etat != Etat::Rejete {
            v.total += r.montant_du_don;
        }
        v.recus.push(RecuVue {
            lien: lien_desk(base, DOCTYPE_RECUS, &r.id),
            donateur: r.donateur(),
            id: r.id,
            email: r.email,
            date: r.date_du_don,
            montant: r.montant_du_don,
            mode: r.mode_de_paiement,
            genre: if r.type_transaction.trim().is_empty() { "Don".to_owned() } else { r.type_transaction },
            type_donateur: r.type_de_donateur,
            etat_workflow: r.workflow_state,
            reference: r.transaction_reference,
            etat: a.etat.code().to_owned(),
            libelle_etat: a.etat.libelle().to_owned(),
            raisons: a.raisons,
        });
    }
    v
}

#[cfg(test)]
mod tests {
    use dokos_core::transport::faux::FauxTransport;
    use serde_json::json;

    use super::*;

    #[test]
    fn recus_tries_et_comptes() {
        let faux = FauxTransport::new();
        faux.repondre_json(
            200,
            &json!({"docs": [{"name": "Recus fiscaux", "fields": [
                {"fieldname": "workflow_state", "fieldtype": "Link"},
                {"fieldname": "nature_don", "fieldtype": "Select"},
            ]}]}),
        );
        let adresse = json!({"email": "a@example.org", "rue": "rue des Lilas", "code_postal": "26400",
            "ville": "Crest", "type_de_donateur": "Particulier", "type_transaction": "Don"});
        let recu = |extra: serde_json::Value| {
            let mut r = adresse.clone();
            if let (Some(r), Some(e)) = (r.as_object_mut(), extra.as_object()) {
                r.extend(e.clone());
            }
            r
        };
        faux.repondre_json(
            200,
            &json!({"data": [
                recu(json!({"name": "RF-1", "date_du_don": "2026-11-01", "montant_du_don": 20, "mode_de_paiement": "Virement",
                    "prenom": "Lou", "nom": "FONTANEL", "workflow_state": "En attente"})),
                recu(json!({"name": "RF-2", "date_du_don": "2026-11-02", "montant_du_don": 30, "mode_de_paiement": "CB",
                    "payment_gateway": "Helloasso", "workflow_state": "En attente"})),
                recu(json!({"name": "RF-3", "date_du_don": "2026-11-03", "montant_du_don": 40, "mode_de_paiement": "CB",
                    "payment_gateway": "Helloasso", "transaction_reference": "HA-2026-dons-a@example.org",
                    "workflow_state": "En attente"})),
                recu(json!({"name": "RF-4", "date_du_don": "2026-11-04", "montant_du_don": 10, "workflow_state": "Rejeté"})),
            ]}),
        );
        faux.repondre_json(200, &json!({"data": []}));
        faux.repondre_json(
            200,
            &json!({"data": [{"name": "RF-3", "transaction_reference": "HA-2026-dons-a@example.org"}]}),
        );
        let v = recus(&Dokos::new(&faux), "https://d.test").expect("reçus");
        let ordre: Vec<&str> = v.recus.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ordre, ["RF-2", "RF-1", "RF-3", "RF-4"]);
        assert_eq!((v.ne_pas_valider, v.verifier_cegid, v.prets, v.rejetes, v.a_verifier), (1, 1, 1, 1, 0));
        assert_eq!(v.total, 90.0);
        assert_eq!(v.recus[1].donateur, "Lou FONTANEL");
        assert_eq!(v.recus[1].lien, "https://d.test/app/recus-fiscaux/RF-1");
        assert_eq!(v.recus[0].etat, "ne_pas_valider");
    }
}
