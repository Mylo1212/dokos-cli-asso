//! Rapprochement des paiements : grand livre du compte des virements + suivi
//! de scolarité + toutes les factures à régler de Dokos → fichier d'import
//! « Paiements » pré-rempli, à relire puis à importer. L'extrait du compte
//! client ERP, s'il est fourni, sert au contrôle du reste à payer. Dokos n'est
//! que lu ; rien n'y est écrit ici.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use assistant_core::OpenWebUi;
use assistant_core::rapprochement::avis;
use dokos_core::date::Date;
use dokos_core::{Dokos, Transport};
use dokos_import::modele::ContexteModele;
use dokos_import::rapprochement::controle::{self, GenreConstat};
use dokos_import::rapprochement::fichier::{self, Options};
use dokos_import::rapprochement::{Rapprochement, StatutFacture, existants, factures, lire_releve, lire_suivi};
use dokos_import::{Cas, Referentiel};

use crate::erreurs::{ErreurVue, erreur as texte};
use crate::services::Resultat;
use crate::vues::*;

pub const DOSSIER_RAPPROCHEMENTS: &str = "rapprochements";
/// Factures soumises à l'IA (corrections), au plus.
const AVIS_IA_MAX: usize = 30;
/// Échecs de suite de l'IA après lesquels on n'insiste plus.
const ECHECS_IA_MAX: usize = 2;

/// Demande d'arrêt des corrections de l'IA, posée par l'utilisateur. Elle prend
/// effet entre deux factures : une réponse déjà demandée à l'IA va à son terme.
static ARRET_IA: AtomicBool = AtomicBool::new(false);

/// Arrête les corrections de l'IA du rapprochement en cours.
pub fn arreter_corrections_ia() {
    ARRET_IA.store(true, Ordering::SeqCst);
}

fn arret_demande() -> bool {
    ARRET_IA.load(Ordering::SeqCst)
}

/// Fichier libre `paiements-AAAA-MM-JJ.xlsx`, `…-2.xlsx`, `…-3.xlsx`…
fn nom_libre(dossier: &Path, aujourdhui: Date) -> PathBuf {
    let base = format!("paiements-{aujourdhui}");
    (1..)
        .map(|i| dossier.join(if i == 1 { format!("{base}.xlsx") } else { format!("{base}-{i}.xlsx") }))
        .find(|p| !p.exists())
        .unwrap_or_else(|| dossier.join(format!("{base}.xlsx")))
}

#[allow(clippy::too_many_arguments)]
pub fn rapprocher<D: Transport, I: Transport>(
    dokos: &Dokos<D>,
    ia: Option<&OpenWebUi<I>>,
    demande: &DemandeRapprochement,
    url_dokos: &str,
    societe: Option<&str>,
    dossier: &Path,
    aujourdhui: Date,
    mut avertissements: Vec<String>,
    progression: &mut dyn FnMut(ProgressionVue),
) -> Resultat<ResultatRapprochementVue> {
    let mode = demande.mode_de_paiement.trim();
    if mode.is_empty() {
        return Err(ErreurVue::validation("choisissez le mode de paiement des virements"));
    }
    let grand_livre = Path::new(demande.grand_livre.trim());
    if grand_livre.as_os_str().is_empty() {
        return Err(ErreurVue::validation("choisissez d'abord le grand livre de la comptabilité"));
    }
    let suivi_chemin = Path::new(demande.suivi.trim());
    if suivi_chemin.as_os_str().is_empty() {
        return Err(ErreurVue::validation("choisissez le suivi de scolarité"));
    }
    // Les lignes à rapprocher sont celles du grand livre : virements de la banque (BQ…) et
    // règlements déjà passés en comptabilité (REC), lus comme un extrait de compte.
    progression(ProgressionVue::etape("releve"));
    let releve = lire_releve(grand_livre).map_err(texte)?;
    avertissements.extend(releve.avertissements);
    // Extrait du compte client ERP (facultatif) : lu d'emblée, pour qu'un mauvais fichier
    // soit signalé avant de lire Dokos.
    let compte_client = Path::new(demande.compte_client.trim());
    let compte_client = if compte_client.as_os_str().is_empty() {
        None
    } else {
        let extrait = controle::lire_compte_client(compte_client).map_err(texte)?;
        avertissements.extend(extrait.avertissements);
        Some(extrait.mouvements)
    };

    progression(ProgressionVue::etape("factures"));
    let referentiel = Referentiel::lire(dokos, Cas::Paiements).map_err(texte)?;
    let a_rapprocher = factures::toutes(&referentiel.factures_a_regler);
    if a_rapprocher.is_empty() {
        return Err(ErreurVue::validation("aucune facture à régler dans Dokos : rien à rapprocher"));
    }
    let suivi = lire_suivi(suivi_chemin).map_err(texte)?;
    avertissements.extend(suivi.avertissements.iter().cloned());

    // Paiements déjà dans Dokos : sans eux, une ligne déjà importée serait proposée à nouveau.
    progression(ProgressionVue::etape("existants"));
    let existants = match existants::lire(dokos, &releve.mouvements) {
        Ok(p) => p,
        Err(e) => {
            avertissements.push(format!(
                "paiements déjà enregistrés dans Dokos non lus ({}) : des lignes déjà importées peuvent être proposées à nouveau",
                texte(e).message
            ));
            Vec::new()
        }
    };

    // D'abord, le contrôle du compte client : le reste à payer de la comptabilité face à Dokos.
    let controle = compte_client.map(|compte| {
        progression(ProgressionVue::etape("controle"));
        controle::controler(&compte, &a_rapprocher)
    });

    progression(ProgressionVue::etape("appariement"));
    let mut r = Rapprochement::calculer_avec(releve.mouvements, a_rapprocher, Some(suivi), demande.mois, &existants);
    r.controle = controle;
    let brouillons: Vec<&str> = r.deja.iter().flatten().filter(|s| s.brouillon).map(|s| s.paiement.as_str()).collect();
    if !brouillons.is_empty() {
        avertissements.push(format!(
            "{} paiement(s) en brouillon dans Dokos utilisent déjà des lignes du relevé : à valider ou à supprimer ({})",
            brouillons.len(),
            brouillons.join(", ")
        ));
    }
    if let Some(ia) = ia {
        let cas = r.factures_pour_ia();
        if cas.len() > AVIS_IA_MAX {
            avertissements
                .push(format!("corrections de l'IA limitées aux {AVIS_IA_MAX} premières factures sur {}", cas.len()));
        }
        // Une réponse trop lente ou en erreur ne coûte que sa facture ; deux échecs de
        // suite (serveur arrêté, modèle bloqué) arrêtent les corrections.
        let mut echecs_de_suite = 0;
        let total = cas.len().min(AVIS_IA_MAX);
        // Un nouveau rapprochement repart sans arrêt demandé.
        ARRET_IA.store(false, Ordering::SeqCst);
        for (i, f) in cas.into_iter().take(AVIS_IA_MAX).enumerate() {
            if arret_demande() {
                avertissements
                    .push(format!("corrections de l'IA arrêtées à la demande, après {i} facture(s) sur {total}"));
                break;
            }
            progression(ProgressionVue { etape: "ia", fait: i, total });
            match avis(ia, &r.dossier(f)) {
                Ok(a) => {
                    echecs_de_suite = 0;
                    r.noter_avis(f, a.piece.as_deref(), a.montant, &a.explication);
                    r.appliquer_avis(f);
                }
                Err(e) => {
                    echecs_de_suite += 1;
                    avertissements.push(format!("IA sans réponse pour {} : {e}", r.factures[f].id));
                    if echecs_de_suite >= ECHECS_IA_MAX {
                        avertissements.push("corrections de l'IA arrêtées après deux échecs de suite".to_owned());
                        break;
                    }
                }
            }
        }
    }
    // Après les corrections de l'IA, la facture réglée suit toujours l'ancienneté.
    r.lettrer_a_l_anciennete();
    // Dans le fichier aussi : sans cela, une IA muette passe inaperçue.
    r.avertissements.extend(avertissements);
    let avertissements: Vec<String> = r.avertissements.clone();

    progression(ProgressionVue::etape("fichier"));
    let contexte = ContexteModele {
        url_dokos: url_dokos.to_owned(),
        date: aujourdhui.to_string(),
        societe: societe.map(str::to_owned),
    };
    let options = Options { mode_de_paiement: mode.to_owned(), inclure_a_verifier: demande.inclure_a_verifier };
    let octets = fichier::classeur(&r, &referentiel, &contexte, &options).map_err(texte)?;
    let dossier = dossier.join(DOSSIER_RAPPROCHEMENTS);
    std::fs::create_dir_all(&dossier).map_err(|e| ErreurVue::fichier(format!("{} : {e}", dossier.display())))?;
    let destination = nom_libre(&dossier, aujourdhui);
    std::fs::write(&destination, octets).map_err(|e| ErreurVue::fichier(format!("{} : {e}", destination.display())))?;
    tracing::info!(chemin = %destination.display(), "rapprochement des paiements préparé");

    Ok(vue(&r, destination.display().to_string(), fichier::lignes_import(&r, &options).len(), avertissements))
}

fn vue(
    r: &Rapprochement,
    fichier: String,
    lignes_import: usize,
    avertissements: Vec<String>,
) -> ResultatRapprochementVue {
    let b = r.bilan();
    let mut factures: Vec<(usize, FactureRapprocheeVue)> = (0..r.factures.len())
        .filter_map(|f| {
            let statut = r.statut_facture(f);
            let rang = match statut {
                StatutFacture::AVerifier => 0,
                StatutFacture::Partielle => 1,
                StatutFacture::SansPaiement => 2,
                StatutFacture::Reglee => return None,
            };
            let facture = &r.factures[f];
            let lignes = r.lignes_de(f);
            Some((
                rang,
                FactureRapprocheeVue {
                    id: facture.id.clone(),
                    client: facture.nom_client.clone(),
                    reste_du: facture.reste_du,
                    statut: match statut {
                        StatutFacture::AVerifier => "a_verifier",
                        StatutFacture::Partielle => "partielle",
                        StatutFacture::SansPaiement => "sans_paiement",
                        StatutFacture::Reglee => "reglee",
                    }
                    .to_owned(),
                    libelle_statut: statut.libelle().to_owned(),
                    affecte: lignes.iter().map(|&m| r.part(m, f)).sum(),
                    pieces: lignes.iter().map(|&m| r.mouvements[m].piece.clone()).collect(),
                    problemes: r.problemes(f),
                    avis: r.avis.get(f).and_then(Option::as_ref).map(|a| AvisIaVue {
                        piece: a.piece.clone(),
                        montant: a.montant,
                        explication: a.explication.clone(),
                        accord: a.accord,
                        applique: a.applique,
                        refus: a.refus.clone(),
                    }),
                },
            ))
        })
        .collect();
    factures.sort_by_key(|(rang, _)| *rang);
    ResultatRapprochementVue {
        controle: r.controle.as_ref().map(vue_controle),
        fichier,
        mois: r.mois,
        avec_suivi: r.suivi.is_some(),
        bilan: BilanRapprochementVue {
            surs: b.surs,
            a_verifier: b.a_verifier,
            non_rapproches: b.non_rapproches,
            autre_mois: b.autre_mois,
            ignores: b.ignores,
            deja_saisis: b.deja_saisis,
            reglements: b.reglements,
            modifiees_par_ia: b.modifiees_par_ia,
            factures: r.factures.len(),
            factures_reglees: b.factures_reglees,
            factures_a_verifier: b.factures_a_verifier,
            factures_partielles: b.factures_partielles,
            factures_sans_paiement: b.factures_sans_paiement,
            montant_affecte: b.montant_affecte,
            lignes_import,
        },
        factures: factures.into_iter().map(|(_, f)| f).collect(),
        avertissements,
    }
}

fn vue_controle(c: &controle::ControleCompteClient) -> ControleCompteClientVue {
    ControleCompteClientVue {
        du: c.du.map(|d| d.to_string()),
        au: c.au.map(|d| d.to_string()),
        ecritures: c.ecritures,
        clients: c.clients,
        concordants: c.concordants,
        reste_compta: c.reste_compta,
        reste_dokos: c.reste_dokos,
        reste_hors_compte: c.reste_hors_compte,
        posterieures: c.posterieures,
        restes_differents: c.nombre(GenreConstat::ResteDifferent),
        dus_en_compta: c.nombre(GenreConstat::DuEnComptaSoldeDansDokos),
        dus_dans_dokos: c.nombre(GenreConstat::DuDansDokosSoldeEnCompta),
        factures_differentes: c.nombre(GenreConstat::FacturesDifferentes),
        hors_compte: c.nombre(GenreConstat::HorsCompteErp),
        constats: c
            .constats
            .iter()
            .map(|k| ConstatVue { genre: k.genre.libelle().to_owned(), texte: k.texte.clone() })
            .collect(),
        avertissements: c.avertissements.clone(),
    }
}

#[cfg(test)]
mod tests {
    use dokos_core::transport::faux::FauxTransport;
    use serde_json::json;

    use super::*;

    fn demande(grand_livre: &Path, suivi: &Path) -> DemandeRapprochement {
        DemandeRapprochement {
            grand_livre: grand_livre.display().to_string(),
            suivi: suivi.display().to_string(),
            compte_client: String::new(),
            mois: None,
            mode_de_paiement: "Virement".into(),
            inclure_a_verifier: true,
            ia: false,
        }
    }

    #[test]
    fn fichier_prepare_depuis_le_grand_livre() {
        let dossier = std::env::temp_dir().join(format!("dokos-asso-rapprochement-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).expect("dossier");
        let grand_livre = dossier.join("grand-livre.csv");
        std::fs::write(
            &grand_livre,
            "Compte;Journal;Date;Piece;Libelle;RefLibelle;Reference;Debit;Credit;Solde\n\
             51140000;BQ3;12/10/2026;495;VIR GARNIER NADEGE;VIREMENTS CLIENTS;;0;81;-81\n\
             51140000;BQ3;13/10/2026;496;VIR INCONNU;VIREMENTS CLIENTS;;0;5;-86\n\
             51140000;BQ3;14/10/2026;497;VIR GARNIER NADEGE;VIREMENTS CLIENTS;;0;81;-167\n",
        )
        .expect("grand livre");
        // Suivi : octobre de Mme Garnier, reçu le 12/10.
        let suivi = dossier.join("suivi.csv");
        std::fs::write(
            &suivi,
            "Prénom enfant;Niveau;Prénom et nom parent;;Frais scolarité;Adhésion;Date;Octobre;Date\n\
             Lilou;CE1;Nadège;GARNIER;81;;;81;12/10/2026\n",
        )
        .expect("suivi");

        let faux = FauxTransport::new();
        // Référentiel des paiements : factures à régler, puis modes de paiement.
        faux.repondre_json(
            200,
            &json!({"data": [{"name": "F-1", "customer": "CUST-1", "customer_name": "Nadège Garnier",
                "posting_date": "2026-10-31", "outstanding_amount": 81.0, "currency": "EUR", "company": "Asso"}]}),
        );
        faux.repondre_json(200, &json!({"data": [{"name": "Virement"}]}));
        // Paiements déjà dans Dokos : la ligne du 14/10 a déjà servi (brouillon).
        faux.repondre_json(
            200,
            &json!({"data": [{"name": "ACC-PAY-9", "docstatus": 0, "posting_date": "2026-10-14", "paid_amount": 81.0,
                "party": "CUST-1", "party_name": "Nadège Garnier", "reference_no": "497 VIR GARNIER NADEGE"}]}),
        );
        let jour: Date = "2026-11-03".parse().expect("date");
        let vue = rapprocher(
            &Dokos::new(&faux),
            None::<&OpenWebUi<&FauxTransport>>,
            &demande(&grand_livre, &suivi),
            "https://d.test",
            None,
            &dossier,
            jour,
            Vec::new(),
            &mut |_| {},
        )
        .expect("rapprochement");
        assert!(vue.fichier.ends_with("paiements-2026-11-03.xlsx"), "{}", vue.fichier);
        assert_eq!(
            (vue.bilan.surs, vue.bilan.non_rapproches, vue.bilan.deja_saisis, vue.bilan.lignes_import),
            (1, 1, 1, 1),
            "la ligne déjà en brouillon ne fait pas doublon"
        );
        assert!(vue.factures.is_empty(), "facture réglée : pas listée");
        assert!(vue.avertissements.iter().any(|a| a.contains("1 paiement(s) en brouillon") && a.contains("ACC-PAY-9")));
        assert_eq!(
            nom_libre(&dossier.join(DOSSIER_RAPPROCHEMENTS), jour).file_name().and_then(|n| n.to_str()),
            Some("paiements-2026-11-03-2.xlsx")
        );
        let _ = std::fs::remove_dir_all(&dossier);
    }
}
