//! Classeur produit par le rapprochement : le modèle d'import « Paiements »
//! (mêmes listes déroulantes et même marque qu'un modèle téléchargé) avec
//! l'onglet Données rempli, et un onglet « Rapprochement » qui explique chaque
//! ligne du relevé et chaque facture.
//!
//! Lignes de Données : une par part de virement affectée à une facture. Les
//! lignes à vérifier sont surlignées en orange, avec leur raison en note ;
//! elles peuvent aussi être laissées de côté. Celles que l'IA a changées sont
//! en violet, ici comme dans l'onglet Rapprochement.

use dokos_core::date::Date;
use rust_xlsxwriter::{Color, ExcelDateTime, Format, Workbook, Worksheet, XlsxError};

use super::appariement::{Rapprochement, Statut, StatutFacture};
use super::controle::{ControleCompta, GenreConstat};
use super::{date_courte, nom_du_mois};
use crate::ErreurImport;
use crate::cas::Cas;
use crate::modele::{COULEUR_A_VERIFIER, ContexteModele, LigneRemplie, classeur_modele};
use crate::referentiel::Referentiel;

pub const ONGLET_RAPPROCHEMENT: &str = "Rapprochement";
/// Onglet du contrôle Dokos / comptabilité, quand un grand livre est fourni.
pub const ONGLET_CONTROLE: &str = "Contrôle compta";
/// Longueur maximale de la référence d'un paiement.
const REFERENCE_MAX: usize = 140;
const COULEUR_SUR: u32 = 0xC8E6C9;
/// Fond des lignes changées par l'IA (violet clair).
pub const COULEUR_IA: u32 = 0xE1D5F5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Mode de paiement de Dokos écrit sur chaque ligne (« Virement »…).
    pub mode_de_paiement: String,
    /// Mettre aussi les propositions à vérifier dans Données (en orange).
    pub inclure_a_verifier: bool,
}

/// Référence du paiement : journal, pièce et libellé du relevé.
pub fn reference(r: &Rapprochement, m: usize) -> String {
    let v = &r.mouvements[m];
    let texte = [v.journal.trim(), v.piece.trim(), v.libelle.trim()]
        .into_iter()
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    texte.chars().take(REFERENCE_MAX).collect()
}

/// Lignes de l'onglet Données, par date puis pièce du relevé ; puis, avec les
/// lignes à vérifier, les règlements de la comptabilité à créer dans Dokos.
pub fn lignes_import(r: &Rapprochement, options: &Options) -> Vec<LigneRemplie> {
    let mut ordre: Vec<usize> = (0..r.mouvements.len()).collect();
    ordre.sort_by_key(|&m| {
        let v = &r.mouvements[m];
        (v.date, v.piece.parse::<u64>().unwrap_or(u64::MAX), m)
    });
    let mut lignes = Vec::new();
    for m in ordre {
        let ligne = &r.lignes[m];
        let a_verifier = match ligne.statut {
            Statut::Sur => false,
            Statut::AVerifier if options.inclure_a_verifier => true,
            _ => continue,
        };
        for a in &ligne.affectations {
            let facture = &r.factures[a.facture];
            let note = a_verifier.then(|| remarque(r, a.facture));
            lignes.push(LigneRemplie {
                valeurs: vec![
                    String::new(),
                    facture.id.clone(),
                    r.mouvements[m].date.to_string(),
                    format!("{:.2}", a.montant),
                    options.mode_de_paiement.clone(),
                    reference(r, m),
                ],
                remarque: note,
                couleur: r.modifiees_par_ia.get(a.facture).copied().unwrap_or(false).then_some(COULEUR_IA),
            });
        }
    }
    // Règlements déjà en comptabilité, sans paiement dans Dokos : à relire, comme les lignes à vérifier.
    if options.inclure_a_verifier {
        let mut a_saisir: Vec<_> = r.a_saisir.iter().collect();
        a_saisir.sort_by(|a, b| (a.date, &a.facture).cmp(&(b.date, &b.facture)));
        for s in a_saisir {
            let reference = match s.mouvement {
                Some(m) => reference(r, m),
                None => s.reference_compta().chars().take(REFERENCE_MAX).collect(),
            };
            lignes.push(LigneRemplie {
                valeurs: vec![
                    String::new(),
                    s.facture.clone(),
                    s.date.to_string(),
                    format!("{:.2}", s.montant),
                    options.mode_de_paiement.clone(),
                    reference,
                ],
                remarque: Some(s.remarque()),
                couleur: None,
            });
        }
    }
    lignes
}

/// Note d'une ligne à vérifier : problèmes de la facture, puis avis de l'IA.
fn remarque(r: &Rapprochement, f: usize) -> String {
    let mut texte = format!("À vérifier : {}", r.problemes(f).join(" ; "));
    if let Some(avis) = r.avis.get(f).and_then(Option::as_ref) {
        let piece =
            avis.piece.as_deref().map(|p| format!("pièce {p}. ")).unwrap_or_else(|| "aucun virement. ".to_owned());
        if avis.applique {
            texte.push_str(&format!("\nModifié par l'IA : {piece}{}", avis.explication));
        } else {
            texte.push_str(&format!(
                "\nAvis de l'IA ({}) : {piece}{}",
                if avis.accord { "d'accord" } else { "pas d'accord" },
                avis.explication
            ));
            if let Some(refus) = &avis.refus {
                texte.push_str(&format!(" (non appliqué : {refus})"));
            }
        }
    }
    texte
}

/// Classeur complet, en mémoire.
pub fn classeur(
    r: &Rapprochement,
    referentiel: &Referentiel,
    contexte: &ContexteModele,
    options: &Options,
) -> Result<Vec<u8>, ErreurImport> {
    let lignes = lignes_import(r, options);
    let ecrire = || -> Result<Vec<u8>, XlsxError> {
        let mut classeur: Workbook = classeur_modele(Cas::Paiements, referentiel, contexte, Some(lignes.as_slice()))?;
        feuille_rapprochement(classeur.add_worksheet(), r, contexte)?;
        if let Some(c) = &r.controle {
            feuille_controle(classeur.add_worksheet(), c)?;
        }
        classeur.save_to_buffer()
    };
    ecrire().map_err(|e| ErreurImport::Fichier(format!("fichier du rapprochement : {e}")))
}

/// Contrôle Dokos / comptabilité : un constat par ligne, les plus graves d'abord.
fn feuille_controle(feuille: &mut Worksheet, c: &ControleCompta) -> Result<(), XlsxError> {
    feuille.set_name(ONGLET_CONTROLE)?;
    let titre = Format::new().set_bold().set_font_size(13);
    let gras = Format::new().set_bold().set_background_color(Color::RGB(0xEEEEEE));
    let date = Format::new().set_num_format("dd/mm/yyyy");
    let orange = Format::new().set_background_color(Color::RGB(COULEUR_A_VERIFIER));
    feuille.write_string_with_format(0, 0, "Contrôle Dokos / comptabilité", &titre)?;
    let periode = match (c.du, c.au) {
        (Some(du), Some(au)) => format!(" du {} au {}", date_courte(du), date_courte(au)),
        _ => String::new(),
    };
    feuille.write_string(
        1,
        0,
        format!(
            "Grand livre {}{periode} : {} virement(s), {} règlement(s) REC, dont {} retrouvé(s) dans Dokos. Rien n'est corrigé : ce sont des constats.",
            c.comptes.join(", "),
            c.virements,
            c.reglements,
            c.concordants
        ),
    )?;
    let mut ligne = 3;
    for (col, entete) in ["Constat", "Date", "Détail"].iter().enumerate() {
        feuille.write_string_with_format(ligne, col as u16, *entete, &gras)?;
    }
    ligne += 1;
    if c.constats.is_empty() {
        feuille.write_string(ligne, 0, "Aucun écart : Dokos et la comptabilité concordent.")?;
        ligne += 1;
    }
    for constat in &c.constats {
        let grave =
            matches!(constat.genre, GenreConstat::AbsentDeDokos | GenreConstat::Brouillon | GenreConstat::Different);
        if grave {
            feuille.write_string_with_format(ligne, 0, constat.genre.libelle(), &orange)?;
        } else {
            feuille.write_string(ligne, 0, constat.genre.libelle())?;
        }
        if let Some(d) = constat.date {
            ecrire_date(feuille, ligne, 1, d, &date)?;
        }
        feuille.write_string(ligne, 2, &constat.texte)?;
        ligne += 1;
    }
    if !c.avertissements.is_empty() {
        ligne += 1;
        for avertissement in &c.avertissements {
            feuille.write_string(ligne, 0, avertissement)?;
            ligne += 1;
        }
    }
    for (col, largeur) in [34.0, 12.0, 120.0].iter().enumerate() {
        feuille.set_column_width(col as u16, *largeur)?;
    }
    feuille.set_freeze_panes(4, 0)?;
    Ok(())
}

fn feuille_rapprochement(
    feuille: &mut Worksheet,
    r: &Rapprochement,
    contexte: &ContexteModele,
) -> Result<(), XlsxError> {
    feuille.set_name(ONGLET_RAPPROCHEMENT)?;
    let titre = Format::new().set_bold().set_font_size(13);
    let gras = Format::new().set_bold().set_background_color(Color::RGB(0xEEEEEE));
    let date = Format::new().set_num_format("dd/mm/yyyy");
    let euros = Format::new().set_num_format("#,##0.00 €");
    let fond = |couleur: Option<u32>| match couleur {
        Some(c) => Format::new().set_background_color(Color::RGB(c)),
        None => Format::new(),
    };

    let mois = r.mois.map(|m| format!(" — {}", nom_du_mois(m))).unwrap_or_default();
    feuille.write_string_with_format(0, 0, format!("Rapprochement des paiements{mois}"), &titre)?;
    let suivi = if r.suivi.is_some() { "avec le suivi de scolarité" } else { "sans suivi" };
    feuille.write_string(
        1,
        0,
        format!("Préparé le {}, {suivi}. Rien n'est enregistré dans Dokos avant l'import.", contexte.date),
    )?;
    let mut ligne = 3;

    feuille.write_string_with_format(ligne, 0, "Lignes du relevé", &titre)?;
    ligne += 1;
    let entetes = [
        "Ligne",
        "Date",
        "Pièce",
        "Libellé",
        "Montant",
        "Statut",
        "Facture(s)",
        "Client(s)",
        "Affecté",
        "Explication",
        "Origine",
    ];
    for (c, entete) in entetes.iter().enumerate() {
        feuille.write_string_with_format(ligne, c as u16, *entete, &gras)?;
    }
    ligne += 1;
    for (m, v) in r.mouvements.iter().enumerate() {
        let l = &r.lignes[m];
        let par_ia = l.affectations.iter().any(|a| r.modifiees_par_ia.get(a.facture).copied().unwrap_or(false));
        let couleur = match l.statut {
            _ if par_ia => Some(COULEUR_IA),
            Statut::Sur => Some(COULEUR_SUR),
            Statut::AVerifier => Some(COULEUR_A_VERIFIER),
            _ => None,
        };
        feuille.write_number(ligne, 0, v.numero as f64)?;
        ecrire_date(feuille, ligne, 1, v.date, &date)?;
        feuille.write_string(ligne, 2, format!("{} {}", v.journal, v.piece).trim())?;
        feuille.write_string(ligne, 3, &v.libelle)?;
        feuille.write_number_with_format(ligne, 4, v.montant, &euros)?;
        feuille.write_string_with_format(ligne, 5, l.statut.libelle(), &fond(couleur))?;
        let ids: Vec<&str> = l.affectations.iter().map(|a| r.factures[a.facture].id.as_str()).collect();
        let clients: Vec<&str> = l.affectations.iter().map(|a| r.factures[a.facture].nom_client.as_str()).collect();
        feuille.write_string(ligne, 6, ids.join(", "))?;
        feuille.write_string(ligne, 7, clients.join(", "))?;
        if !l.affectations.is_empty() {
            feuille.write_number_with_format(ligne, 8, l.montant_affecte(), &euros)?;
        }
        feuille.write_string(ligne, 9, l.explication())?;
        if par_ia {
            feuille.write_string_with_format(ligne, 10, "IA", &fond(Some(COULEUR_IA)))?;
        }
        ligne += 1;
    }

    ligne += 1;
    feuille.write_string_with_format(ligne, 0, "Factures", &titre)?;
    ligne += 1;
    let entetes = [
        "Facture",
        "Client",
        "Date",
        "Reste dû",
        "Statut",
        "Affecté",
        "Pièce(s)",
        "Problèmes",
        "Avis IA : pièce",
        "Avis IA : montant",
        "Avis IA d'accord ?",
        "Avis IA : explication",
        "Modifiée par l'IA ?",
    ];
    for (c, entete) in entetes.iter().enumerate() {
        feuille.write_string_with_format(ligne, c as u16, *entete, &gras)?;
    }
    ligne += 1;
    for (f, facture) in r.factures.iter().enumerate() {
        let statut = r.statut_facture(f);
        let par_ia = r.modifiees_par_ia.get(f).copied().unwrap_or(false);
        let couleur = match statut {
            _ if par_ia => Some(COULEUR_IA),
            StatutFacture::Reglee => Some(COULEUR_SUR),
            StatutFacture::AVerifier => Some(COULEUR_A_VERIFIER),
            _ => None,
        };
        let lignes = r.lignes_de(f);
        feuille.write_string(ligne, 0, &facture.id)?;
        feuille.write_string(ligne, 1, &facture.nom_client)?;
        if let Some(d) = facture.date {
            ecrire_date(feuille, ligne, 2, d, &date)?;
        }
        feuille.write_number_with_format(ligne, 3, facture.reste_du, &euros)?;
        feuille.write_string_with_format(ligne, 4, statut.libelle(), &fond(couleur))?;
        let affecte: f64 = lignes.iter().map(|&m| r.part(m, f)).sum();
        if affecte > 0.0 {
            feuille.write_number_with_format(ligne, 5, affecte, &euros)?;
        }
        let pieces: Vec<&str> = lignes.iter().map(|&m| r.mouvements[m].piece.as_str()).collect();
        feuille.write_string(ligne, 6, pieces.join(", "))?;
        feuille.write_string(ligne, 7, r.problemes(f).join(" ; "))?;
        if let Some(avis) = r.avis.get(f).and_then(Option::as_ref) {
            feuille.write_string(ligne, 8, avis.piece.as_deref().unwrap_or("aucune"))?;
            if let Some(montant) = avis.montant {
                feuille.write_number_with_format(ligne, 9, montant, &euros)?;
            }
            feuille.write_string(ligne, 10, if avis.accord { "oui" } else { "NON" })?;
            feuille.write_string(ligne, 11, &avis.explication)?;
            let modifiee = match (&avis.refus, avis.applique) {
                (_, true) => "oui".to_owned(),
                (Some(refus), false) => format!("non : {refus}"),
                (None, false) => "non".to_owned(),
            };
            feuille.write_string_with_format(ligne, 12, modifiee, &fond(par_ia.then_some(COULEUR_IA)))?;
        }
        ligne += 1;
    }

    if !r.avertissements.is_empty() {
        ligne += 1;
        feuille.write_string_with_format(ligne, 0, "Avertissements", &titre)?;
        for avertissement in &r.avertissements {
            ligne += 1;
            feuille.write_string(ligne, 0, avertissement)?;
        }
    }

    for (c, largeur) in [8.0, 12.0, 12.0, 40.0, 12.0, 14.0, 22.0, 30.0, 12.0, 80.0, 12.0, 60.0, 30.0].iter().enumerate()
    {
        feuille.set_column_width(c as u16, *largeur)?;
    }
    feuille.set_freeze_panes(5, 0)?;
    Ok(())
}

fn ecrire_date(feuille: &mut Worksheet, ligne: u32, colonne: u16, d: Date, format: &Format) -> Result<(), XlsxError> {
    match ExcelDateTime::from_ymd(d.annee(), d.mois(), d.jour()) {
        Ok(excel) => feuille.write_datetime_with_format(ligne, colonne, &excel, format)?,
        Err(_) => feuille.write_string(ligne, colonne, date_courte(d))?,
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use calamine::Reader;
    use dokos_core::date::Date;

    use super::*;
    use crate::lecture::lire_octets;
    use crate::rapprochement::factures::FactureARapprocher;
    use crate::rapprochement::releve::{Mouvement, Sens};

    fn virement(numero: usize, date: &str, libelle: &str, montant: f64) -> Mouvement {
        Mouvement {
            numero,
            date: date.parse::<Date>().expect("date"),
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
            date: "2026-10-31".parse().ok(),
            reste_du: reste,
        }
    }

    fn exemple() -> Rapprochement {
        let mouvements = vec![
            virement(2, "2026-10-14", "VIR MME BLANC CHLOE OU M ROSS", 260.0),
            virement(1, "2026-10-12", "VIR GARNIER NADEGE", 81.0),
            virement(3, "2026-10-20", "VIR INCONNU", 12.0),
        ];
        let factures = vec![
            facture("F-1", "Nadège GARNIER", 81.0),
            facture("F-2", "Chloé BLANC", 126.0),
            facture("F-3", "Julien Rossignol", 130.0),
        ];
        Rapprochement::calculer(mouvements, factures, None, None)
    }

    fn options(inclure_a_verifier: bool) -> Options {
        Options { mode_de_paiement: "Virement".into(), inclure_a_verifier }
    }

    #[test]
    fn lignes_dans_l_ordre_du_releve() {
        let r = exemple();
        let lignes = lignes_import(&r, &options(true));
        let factures: Vec<&str> = lignes.iter().map(|l| l.valeurs[1].as_str()).collect();
        assert_eq!(factures, ["F-1", "F-2", "F-3"]);
        assert_eq!(lignes[0].valeurs, ["", "F-1", "2026-10-12", "81.00", "Virement", "BQ3 401 VIR GARNIER NADEGE"]);
        assert_eq!(lignes[0].remarque, None);
        let note = lignes[1].remarque.as_deref().expect("à vérifier");
        assert!(note.starts_with("À vérifier : virement de 260,00 €"), "{note}");
        assert_eq!(lignes_import(&r, &options(false)).len(), 1, "lignes à vérifier laissées de côté");
    }

    #[test]
    fn lignes_changees_par_l_ia_en_violet() {
        let mut r = exemple();
        r.noter_avis(1, Some("402"), Some(120.0), "6 € réglés à part");
        assert!(r.appliquer_avis(1));
        let lignes = lignes_import(&r, &options(true));
        let blanc = lignes.iter().find(|l| l.valeurs[1] == "F-2").expect("F-2");
        assert_eq!((blanc.valeurs[3].as_str(), blanc.couleur), ("120.00", Some(COULEUR_IA)));
        assert!(
            blanc.remarque.as_deref().is_some_and(|t| t.contains("Modifié par l'IA : pièce 402. 6 € réglés à part"))
        );
        assert!(lignes.iter().filter(|l| l.valeurs[1] != "F-2").all(|l| l.couleur.is_none()));
    }

    #[test]
    fn classeur_relu_comme_un_modele() {
        let mut r = exemple();
        r.noter_avis(1, Some("402"), Some(126.0), "même famille");
        let contexte =
            ContexteModele { url_dokos: "https://dokos.exemple.fr".into(), date: "2026-11-03".into(), societe: None };
        let octets = classeur(&r, &Referentiel::default(), &contexte, &options(true)).expect("classeur");
        let tableau = lire_octets(&octets, "xlsx").expect("relecture");
        assert_eq!(tableau.marque.as_ref().map(|m| m.cas), Some(Cas::Paiements));
        assert_eq!(tableau.lignes.len(), 3);
        assert_eq!(tableau.lignes[0].1[1], "F-1");
        let mut lu = calamine::open_workbook_auto_from_rs(Cursor::new(octets)).expect("classeur");
        assert!(lu.sheet_names().iter().any(|n| n == ONGLET_RAPPROCHEMENT));
        let feuille = lu.worksheet_range(ONGLET_RAPPROCHEMENT).expect("onglet");
        let textes: Vec<String> = feuille.cells().map(|(_, _, c)| c.to_string()).collect();
        assert!(textes.iter().any(|t| t == "non rapproché"));
        assert!(textes.iter().any(|t| t == "même famille"));
    }
}
