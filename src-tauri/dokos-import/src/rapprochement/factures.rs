//! Factures à rapprocher : celles d'un fichier (export d'une liste de factures
//! de Dokos, par exemple), ou toutes les factures à régler. Client, date et
//! reste dû viennent toujours de Dokos, jamais du fichier.

use std::collections::{BTreeMap, BTreeSet};

use dokos_core::date::Date;
use dokos_core::paiement::FactureARegler;

use crate::ErreurImport;
use crate::lecture::Tableau;

/// Facture validée avec un solde, telle que Dokos la donne.
#[derive(Debug, Clone, PartialEq)]
pub struct FactureARapprocher {
    pub id: String,
    /// Identifiant Dokos du client.
    pub client: String,
    /// Nom affiché du client (son identifiant à défaut).
    pub nom_client: String,
    pub date: Option<Date>,
    pub reste_du: f64,
}

impl FactureARapprocher {
    pub fn depuis_dokos(f: &FactureARegler) -> Self {
        Self {
            id: f.id.clone(),
            client: f.client.clone(),
            nom_client: if f.nom_client.trim().is_empty() { f.client.clone() } else { f.nom_client.clone() },
            date: f.date.parse().ok(),
            reste_du: f.reste_du,
        }
    }
}

/// Toutes les factures à régler de Dokos.
pub fn toutes(a_regler: &[FactureARegler]) -> Vec<FactureARapprocher> {
    a_regler.iter().map(FactureARapprocher::depuis_dokos).collect()
}

/// Factures du fichier : la colonne retenue est celle qui contient le plus de
/// numéros de factures à régler de Dokos. Renvoie aussi les remarques
/// (numéros inconnus ou déjà réglés).
pub fn du_fichier(
    tableau: &Tableau,
    a_regler: &[FactureARegler],
) -> Result<(Vec<FactureARapprocher>, Vec<String>), ErreurImport> {
    let par_id: BTreeMap<&str, &FactureARegler> = a_regler.iter().map(|f| (f.id.as_str(), f)).collect();
    let largeur = tableau.lignes.iter().map(|(_, l)| l.len()).chain([tableau.entetes.len()]).max().unwrap_or(0);
    let valeur = |l: &[String], c: usize| l.get(c).map(|v| v.trim()).unwrap_or_default().to_owned();
    let connues = |c: usize| tableau.lignes.iter().filter(|(_, l)| par_id.contains_key(valeur(l, c).as_str())).count();
    let (colonne, nombre) =
        (0..largeur).map(|c| (c, connues(c))).max_by_key(|&(c, n)| (n, usize::MAX - c)).unwrap_or((0, 0));
    if nombre == 0 {
        return Err(ErreurImport::Colonnes(
            "factures : aucun numéro de facture à régler de Dokos dans ce fichier (factures déjà réglées, ou numéros absents)"
                .to_owned(),
        ));
    }
    let mut vues = BTreeSet::new();
    let mut factures = Vec::new();
    let mut ignorees = Vec::new();
    for (numero, ligne) in &tableau.lignes {
        let id = valeur(ligne, colonne);
        if id.is_empty() || !vues.insert(id.clone()) {
            continue;
        }
        match par_id.get(id.as_str()) {
            Some(f) => factures.push(FactureARapprocher::depuis_dokos(f)),
            None => ignorees.push(format!("ligne {numero} : {id}")),
        }
    }
    let mut remarques = Vec::new();
    if !ignorees.is_empty() {
        remarques.push(format!(
            "{} facture(s) du fichier ignorée(s) : pas à régler dans Dokos (déjà soldée, annulée ou en brouillon) — {}",
            ignorees.len(),
            ignorees.iter().take(10).cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    Ok((factures, remarques))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facture(id: &str, nom: &str, reste: f64) -> FactureARegler {
        FactureARegler {
            id: id.into(),
            client: format!("C-{nom}"),
            nom_client: nom.into(),
            date: "2026-10-31".into(),
            reste_du: reste,
            devise: "EUR".into(),
            societe: "Les Amanins".into(),
        }
    }

    #[test]
    fn colonne_des_factures_reconnue() {
        let t = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
        let tableau = Tableau {
            marque: None,
            entetes: t(&["N°", "ID", "Nom du client", "Montant en suspens"]),
            lignes: vec![
                (2, t(&["1", "F-1", "Dupont", "999"])),
                (3, t(&["2", "F-2", "Durand", "10"])),
                (4, t(&["3", "F-9", "Martin", "5"])),
                (5, t(&["4", "F-1", "Dupont", "999"])),
            ],
        };
        let dokos = [facture("F-1", "Léa Dupont", 59.0), facture("F-2", "", 10.0)];
        let (factures, remarques) = du_fichier(&tableau, &dokos).expect("factures");
        assert_eq!(factures.len(), 2, "doublon du fichier ignoré");
        assert_eq!((factures[0].reste_du, factures[0].nom_client.as_str()), (59.0, "Léa Dupont"), "valeurs de Dokos");
        assert_eq!(factures[1].nom_client, "C-", "nom vide : identifiant du client");
        assert_eq!(remarques.len(), 1);
        assert!(remarques[0].contains("F-9"));
        assert!(du_fichier(&tableau, &[]).is_err());
    }
}
