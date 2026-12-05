//! Avis de l'IA sur une facture « à vérifier » du rapprochement des
//! paiements.
//!
//! Le rapprochement entier n'est jamais confié à l'IA : des règles
//! déterministes le font et signalent ce qui ne colle pas. Pour chaque cas
//! signalé, l'IA reçoit le dossier de la facture (proposition du logiciel,
//! suivi de la famille, virements reçus) et dit quel virement elle retiendrait.
//! Le logiciel contrôle son avis (virement lié à la famille ou au client,
//! montant disponible, reste dû) avant de l'appliquer au fichier, où la ligne
//! reste à vérifier et apparaît en violet.

use dokos_core::Transport;
use serde::Deserialize;
use serde_json::Value;

use crate::owui::{ErreurIa, OpenWebUi};

/// Dossier envoyé au plus, en caractères.
pub const DOSSIER_MAX: usize = 12_000;
const EXPLICATION_MAX: usize = 500;

/// Avis de l'IA, tel qu'elle l'a donné (la pièce est vérifiée par l'appelant).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AvisRapprochement {
    pub piece: Option<String>,
    pub montant: Option<f64>,
    pub explication: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Brut {
    piece: Option<Value>,
    montant: Option<Value>,
    explication: String,
}

const CONSIGNES: &str = "Tu corriges le rapprochement bancaire d'une association \
(une école associative : frais de scolarité payés chaque mois par virement). On te donne une facture que le \
logiciel n'a pas pu rapprocher avec certitude, ce qu'il propose, le suivi de la famille saisi à la main \
(il peut contenir des erreurs ou un décalage de mois) et les virements reçus.\n\
Dis quel virement règle cette facture pour le mois indiqué.\n\
- Si le suivi et le relevé ne concordent pas, impute les virements dans l'ordre chronologique : le premier règle \
l'adhésion et le premier mois dû, le suivant le mois d'après, et ainsi de suite.\n\
- Un virement peut venir de l'un ou l'autre parent de la famille (le suivi les liste, avec la part mensuelle \
de chacun) : il peut régler la facture de l'autre parent, celles des deux (somme des parts), ou plusieurs mois. \
Préfère la répartition dont la somme tombe juste, en réglant d'abord les factures les plus anciennes.\n\
- Un virement postérieur à la date jusqu'à laquelle le suivi est tenu n'y figure pas encore : ce n'est pas \
une anomalie.\n\
- Un virement déjà affecté à une autre facture ne peut servir que pour ce qui en reste.\n\
- Ce qui est « déjà enregistré dans Dokos » a déjà servi à régler d'autres factures : seul le montant \
indiqué comme disponible peut encore servir ; un virement sans montant disponible ne règle rien ici.\n\
- Un payeur qui « a déjà réglé » le client de la facture peut porter un autre nom (parent, enfant) : \
c'est un bon indice, pas une preuve.\n\
- Ta réponse remplace la proposition du logiciel dans le fichier, après contrôle : si tu n'es pas sûr, \
reprends la proposition du logiciel telle quelle.\n\
- Si aucun virement ne convient, \"piece\": null (la proposition du logiciel est alors retirée).\n\
- \"montant\" est la part affectée à CETTE facture, jamais plus que son reste dû.\n\
- \"explication\" : une phrase en français, sans mise en forme.\n\
Réponds uniquement par un objet JSON, sans aucun texte autour :\n\
{\"piece\": \"numéro de pièce\" | null, \"montant\": nombre | null, \"explication\": \"une phrase\"}";

/// Demande l'avis de l'IA sur un dossier (voir `Rapprochement::dossier` de `dokos-import`).
pub fn avis<T: Transport>(ia: &OpenWebUi<T>, dossier: &str) -> Result<AvisRapprochement, ErreurIa> {
    let dossier: String = dossier.trim().chars().take(DOSSIER_MAX).collect();
    if dossier.is_empty() {
        return Err(ErreurIa::Demande("dossier vide".to_owned()));
    }
    let brut = ia.demander_json::<Brut>(CONSIGNES, &dossier, &[])?.donnees;
    Ok(AvisRapprochement {
        piece: brut.piece.as_ref().and_then(texte_de).filter(|p| !p.eq_ignore_ascii_case("null")),
        montant: brut.montant.as_ref().and_then(nombre_de).filter(|m| m.is_finite() && *m >= 0.0),
        explication: brut.explication.trim().chars().take(EXPLICATION_MAX).collect(),
    })
}

fn texte_de(valeur: &Value) -> Option<String> {
    match valeur {
        Value::String(t) => Some(t.trim().to_owned()).filter(|t| !t.is_empty()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn nombre_de(valeur: &Value) -> Option<f64> {
    match valeur {
        Value::Number(n) => n.as_f64(),
        Value::String(t) => t.trim().replace(' ', "").replace(',', ".").trim_end_matches('€').parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use dokos_core::transport::faux::FauxTransport;

    use super::*;
    use crate::owui::tests::reponse_ia;

    #[test]
    fn avis_lu_et_borne() {
        let faux = FauxTransport::new();
        faux.repondre_json(
            200,
            &reponse_ia(r#"<think>…</think>{"piece": 586, "montant": "126,00", "explication": " Virement suivant. "}"#),
        );
        faux.repondre_json(200, &reponse_ia(r#"{"piece": "null", "montant": null, "explication": "Aucun."}"#));
        let ia = OpenWebUi::new(&faux, "m");
        let a = avis(&ia, "Facture d'octobre : F-1 — Jeanne DUVERNOY — reste dû 126,00 €").expect("avis");
        assert_eq!(
            a,
            AvisRapprochement {
                piece: Some("586".into()),
                montant: Some(126.0),
                explication: "Virement suivant.".into()
            }
        );
        let corps = faux.requetes()[0].corps.clone().unwrap_or_default();
        assert!(corps["messages"][0]["content"].as_str().is_some_and(|c| c.contains("Tu corriges le rapprochement")));
        assert!(corps["messages"][1]["content"].as_str().is_some_and(|c| c.starts_with("Facture d'octobre")));

        let b = avis(&ia, "dossier").expect("avis");
        assert_eq!((b.piece, b.montant), (None, None));
        assert!(avis(&ia, "  ").is_err());
    }
}
