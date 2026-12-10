//! Données échangées avec l'interface. L'interface n'envoie que des demandes
//! (`Demande…`) ; Rust les valide avec les types de `dokos-core` et construit
//! lui-même toutes les requêtes vers Dokos.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilVue {
    pub profil: String,
    pub libelle: String,
    pub cle: Option<String>,
    pub roles: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EtatConfig {
    pub configure: bool,
    pub url: String,
    pub autoriser_http: bool,
    pub societe: String,
    pub profils: Vec<ProfilVue>,
    pub chemin_config: String,
}

/// État de la connexion d'un profil à Dokos.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnexionVue {
    pub profil: String,
    pub libelle: String,
    /// `ok`, `erreur` ou `non_configure`.
    pub etat: String,
    /// Utilisateur API connecté (si `ok`).
    pub utilisateur: String,
    /// Genre et message de l'erreur (si `erreur`).
    pub genre: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientVue {
    pub id: String,
    pub nom: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArticleVue {
    pub code: String,
    pub libelle: String,
    pub unite: String,
    pub groupe: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LigneDemande {
    /// Code article Dokos, choisi dans les suggestions.
    pub article: String,
    pub quantite: f64,
    pub livraison: Option<String>,
    /// Prix unitaire hors taxes saisi ; sans lui, Dokos applique ses listes de prix.
    #[serde(default)]
    pub prix: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandeVente {
    /// `devis`, `commande` ou `facture`.
    pub type_vente: String,
    /// Identifiant Dokos du client, choisi dans les suggestions.
    pub client: String,
    pub date: String,
    pub echeance: Option<String>,
    pub lignes: Vec<LigneDemande>,
    /// Référence externe facultative (commande, facture) : « N° de commande client ».
    #[serde(default)]
    pub reference: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentVue {
    pub id: String,
    pub statut: String,
    pub date: String,
    pub total: f64,
    pub devise: String,
    pub lien: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApercuVente {
    pub identiques: Vec<DocumentVue>,
    pub similaires: Vec<DocumentVue>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultatVente {
    /// Faux : un document identique existait, rien n'a été créé.
    pub cree: bool,
    pub document: DocumentVue,
    pub autres: Vec<DocumentVue>,
}

// --- Assistant IA ---------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EtatIa {
    pub active: bool,
    pub url: String,
    pub modele: String,
    pub bases_ventes: String,
    pub cle_enregistree: bool,
}

/// Élément nommé par l'IA, après recherche dans Dokos.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChoixVue<T> {
    /// `non_precise`, `trouve`, `a_preciser` ou `introuvable`.
    pub statut: String,
    /// Texte de la demande.
    pub texte: String,
    pub valeur: Option<T>,
    pub candidats: Vec<T>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LigneProposeeVue {
    pub texte: String,
    pub article: ChoixVue<ArticleVue>,
    pub quantite: Option<f64>,
    pub livraison: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PropositionVenteVue {
    pub type_vente: Option<String>,
    pub client: ChoixVue<ClientVue>,
    pub date: Option<String>,
    pub echeance: Option<String>,
    pub lignes: Vec<LigneProposeeVue>,
    pub questions: Vec<String>,
    pub avertissements: Vec<String>,
}

// --- Catalogue --------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoeudVue {
    pub id: String,
    pub groupe: bool,
    pub enfants: Vec<NoeudVue>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueVue {
    pub arbre: Vec<NoeudVue>,
    pub liste_de_prix: Option<String>,
    pub unites: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrixVue {
    pub article: String,
    pub prix: f64,
    pub devise: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandeArticle {
    pub code: String,
    pub libelle: String,
    pub groupe: String,
    pub unite: String,
    pub vendable: bool,
    #[serde(default)]
    pub stocke: bool,
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultatArticle {
    pub cree: bool,
    pub code: String,
    pub libelle: String,
    pub actif: bool,
    pub lien: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultatGroupe {
    pub cree: bool,
    pub id: String,
}

// --- Mes brouillons, transformation ----------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrouillonVue {
    /// `devis`, `commande` ou `facture`.
    pub genre: String,
    pub id: String,
    pub tiers: String,
    pub date: String,
    pub total: f64,
    pub devise: String,
    pub modifie: String,
    pub lien: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrouillonsVue {
    pub ventes: Vec<BrouillonVue>,
    pub avertissements: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultatTransformationVue {
    pub cree: bool,
    pub document: DocumentVue,
}

// --- Suivi : factures en retard -------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FactureRetardVue {
    pub id: String,
    pub client: String,
    pub date: String,
    pub echeance: String,
    pub total: f64,
    pub solde: f64,
    pub devise: String,
    pub retard: i64,
    pub lien: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoldeVue {
    pub client: String,
    pub solde: f64,
    pub nombre: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpayesVue {
    pub factures: Vec<FactureRetardVue>,
    pub par_client: Vec<SoldeVue>,
    pub total: f64,
    pub devise: String,
}

// --- Dons --------------------------------------------------------------------------

/// Reçu fiscal en brouillon et ce qu'il faut en faire.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecuVue {
    pub id: String,
    pub lien: String,
    pub donateur: String,
    pub email: String,
    pub date: String,
    pub montant: f64,
    pub mode: String,
    /// `Don` ou `Adhesion` (vide : Don).
    pub genre: String,
    pub type_donateur: String,
    /// État du workflow, tel que Dokos le donne.
    pub etat_workflow: String,
    pub reference: String,
    /// `ne_pas_valider`, `a_verifier`, `verifier_cegid`, `pret`, `rejete`.
    pub etat: String,
    pub libelle_etat: String,
    pub raisons: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecusVue {
    pub recus: Vec<RecuVue>,
    pub prets: usize,
    pub verifier_cegid: usize,
    pub a_verifier: usize,
    pub ne_pas_valider: usize,
    pub rejetes: usize,
    /// Montant des reçus à valider (rejetés exclus).
    pub total: f64,
    pub avertissements: Vec<String>,
}

// --- Import -----------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColonneVue {
    pub nom: String,
    pub obligatoire: bool,
    pub aide: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CasVue {
    pub nom: String,
    pub libelle: String,
    pub resultat: String,
    pub profil: String,
    pub colonnes: Vec<ColonneVue>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChoixImport {
    pub champ: String,
    pub texte: String,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidatVue {
    pub id: String,
    pub libelle: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LigneImportVue {
    pub numero: u32,
    pub valeurs: Vec<String>,
    /// `pret`, `a_preciser`, `introuvable` ou `invalide`.
    pub statut: String,
    pub message: String,
    pub champ: String,
    pub texte: String,
    pub candidats: Vec<CandidatVue>,
    pub document: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentImportVue {
    pub cle: String,
    pub libelle: String,
    pub pret: bool,
    pub doublon: Option<String>,
    pub lignes: Vec<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyseVue {
    pub cas: String,
    pub fichier: String,
    pub entetes: Vec<String>,
    pub avertissements: Vec<String>,
    pub lignes: Vec<LigneImportVue>,
    pub documents: Vec<DocumentImportVue>,
    pub prets: usize,
    pub bloquantes: usize,
    pub doublons: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentCreeVue {
    pub cle: String,
    pub libelle: String,
    /// `cree`, `existant`, `ignore` ou `erreur`.
    pub statut: String,
    pub id: String,
    pub lien: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultatImportVue {
    pub documents: Vec<DocumentCreeVue>,
    pub crees: usize,
    pub existants: usize,
    pub erreurs: usize,
    pub ignores: usize,
    pub rapport: String,
}

// --- Diagnostic ---------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticVue {
    pub texte: String,
    pub dossier_journaux: String,
    pub dossier_documents: String,
}

// --- Listes Excel ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatutVue {
    pub cle: String,
    pub libelle: String,
}

/// Liste exportable et filtres qu'elle accepte.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeVue {
    pub nom: String,
    pub libelle: String,
    pub client: bool,
    pub groupe: bool,
    pub territoire: bool,
    /// Libellé de la date filtrée, si la liste a un filtre de période.
    pub dates: Option<String>,
    pub statuts: Vec<StatutVue>,
    pub vendables: bool,
    /// Ce que « inclure les inactifs » ajoute : désactivés, annulés…
    pub inactifs: String,
    pub colonnes: Vec<String>,
}

/// Export demandé par l'interface ; Rust vérifie chaque filtre.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DemandeListe {
    pub liste: String,
    pub client: Option<String>,
    pub groupe: Option<String>,
    pub territoire: Option<String>,
    pub du: Option<String>,
    pub au: Option<String>,
    pub statut: Option<String>,
    pub texte: Option<String>,
    pub inclure_inactifs: bool,
    pub vendables_seulement: bool,
}

/// Journal comptable proposé dans la liste déroulante du grand livre.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalVue {
    /// Identifiant Dokos (« VEN - SLA »).
    pub id: String,
    pub code: String,
    pub libelle: String,
    /// Type en français (Ventes, Achats, Caisse, Banque…).
    pub type_journal: String,
}

/// Grand livre demandé par l'interface : journal Dokos, dates (`AAAA-MM-JJ`) et
/// journal écrit dans le fichier.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DemandeGrandLivre {
    pub journal: String,
    pub du: String,
    pub au: String,
    /// Valeur de la colonne JOURNAL du fichier : `VEN` ou `REC` (vide : `VEN`).
    pub journal_fichier: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultatGrandLivreVue {
    /// Fichier enregistré dans Documents\Dokos\exports.
    pub chemin: String,
    pub lignes: usize,
    pub total_debit: f64,
    pub total_credit: f64,
    /// Écritures non exportées (compte sans numéro, date illisible), une phrase par cas.
    pub ecartees: Vec<String>,
}

/// Valeurs possibles des filtres « groupe » et « territoire » d'une liste.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferencesExportVue {
    pub groupes: Vec<String>,
    pub territoires: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PropositionListeVue {
    pub liste: Option<String>,
    pub client: ChoixVue<ClientVue>,
    pub groupe: Option<String>,
    pub territoire: Option<String>,
    pub du: Option<String>,
    pub au: Option<String>,
    pub statut: Option<String>,
    pub texte: Option<String>,
    pub inclure_inactifs: bool,
    pub vendables_seulement: bool,
    pub description: String,
    /// Vrai si le fichier peut être produit tel quel.
    pub pret: bool,
    pub questions: Vec<String>,
    pub avertissements: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultatListeVue {
    /// Fichier enregistré dans Documents\Dokos\listes.
    pub chemin: String,
    pub lignes: usize,
    pub description: String,
    pub tronque: bool,
    pub avertissements: Vec<String>,
}

// --- Chatbot ----------------------------------------------------------------------------

/// Message de la conversation : `utilisateur` ou `assistant`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageChatVue {
    pub auteur: String,
    pub texte: String,
    /// Fiches Dokos (JSON) reçues par une réponse de l'assistant.
    #[serde(default)]
    pub donnees: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampFicheVue {
    pub libelle: String,
    pub valeur: String,
}

/// Fiche client ou article trouvée par le chatbot.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FicheVue {
    /// `client` ou `article`.
    pub genre: String,
    pub id: String,
    pub titre: String,
    pub desactive: bool,
    pub champs: Vec<ChampFicheVue>,
    pub lien: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReponseChatVue {
    pub texte: String,
    pub etapes: Vec<String>,
    pub onglet: Option<String>,
    pub libelle_onglet: Option<String>,
    /// Demande reformulée à pré-remplir dans `onglet`.
    pub pre_remplir: Option<String>,
    /// Formulaire simple à remplir tel quel (import, grand livre, nouvel article).
    pub formulaire: Option<FormulaireVue>,
    /// `rapprochement` ou `aide` : bouton proposé sous la réponse.
    pub action: Option<String>,
    pub fiches: Vec<FicheVue>,
    /// Fiches en JSON, à renvoyer avec ce message dans l'historique.
    pub donnees: Option<String>,
    pub avertissements: Vec<String>,
}

/// Formulaire pré-rempli par l'assistant. `genre` : `import`, `grandLivre` ou `article`.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormulaireVue {
    pub genre: String,
    /// Import : nom du cas.
    pub cas: Option<String>,
    /// Grand livre : nom du journal Dokos (à retrouver dans la liste), dates `AAAA-MM-JJ`, `VEN` ou `REC`.
    pub journal: Option<String>,
    pub du: Option<String>,
    pub au: Option<String>,
    pub journal_fichier: Option<String>,
    /// Nouvel article.
    pub code: Option<String>,
    pub libelle: Option<String>,
    pub groupe: Option<String>,
    pub unite: Option<String>,
}

// --- Rapprochement des paiements ----------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandeRapprochement {
    /// Export du grand livre du compte des virements (CSV ou tableur) : les
    /// virements de la banque (journal BQ…) sont les lignes à rapprocher, les
    /// règlements REC ce qui est déjà passé en comptabilité.
    pub grand_livre: String,
    /// Suivi de scolarité. Les factures rapprochées sont toutes celles à régler dans Dokos.
    pub suivi: String,
    /// Extrait du compte client ERP de la comptabilité (PDF ou tableur), facultatif :
    /// contrôle du reste à payer face à Dokos. Vide : pas de contrôle.
    #[serde(default)]
    pub compte_client: String,
    /// Mois réglé (1 à 12) ; aucun : celui de la plupart des factures.
    #[serde(default)]
    pub mois: Option<u8>,
    pub mode_de_paiement: String,
    pub inclure_a_verifier: bool,
    /// Laisser l'IA corriger les cas à vérifier (après contrôle).
    pub ia: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BilanRapprochementVue {
    pub surs: usize,
    pub a_verifier: usize,
    pub non_rapproches: usize,
    pub autre_mois: usize,
    pub ignores: usize,
    /// Lignes entièrement utilisées par des paiements déjà enregistrés dans Dokos.
    pub deja_saisis: usize,
    /// Règlements déjà passés en comptabilité (écritures REC de l'extrait).
    pub reglements: usize,
    /// Factures dont l'affectation a été changée par l'IA (en violet dans le fichier).
    pub modifiees_par_ia: usize,
    pub factures: usize,
    pub factures_reglees: usize,
    pub factures_a_verifier: usize,
    pub factures_partielles: usize,
    pub factures_sans_paiement: usize,
    pub montant_affecte: f64,
    /// Lignes écrites dans l'onglet Données du fichier.
    pub lignes_import: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvisIaVue {
    pub piece: Option<String>,
    pub montant: Option<f64>,
    pub explication: String,
    pub accord: bool,
    /// L'avis a remplacé la proposition dans le fichier.
    pub applique: bool,
    /// Pourquoi il n'a pas été appliqué.
    pub refus: Option<String>,
}

/// Facture restée à vérifier ou non réglée.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FactureRapprocheeVue {
    pub id: String,
    pub client: String,
    pub reste_du: f64,
    /// `a_verifier`, `partielle`, `sans_paiement` ou `reglee`.
    pub statut: String,
    pub libelle_statut: String,
    pub affecte: f64,
    pub pieces: Vec<String>,
    pub problemes: Vec<String>,
    pub avis: Option<AvisIaVue>,
}

/// Contrôle du compte client ERP de la comptabilité face à Dokos, sur le reste à payer.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControleCompteClientVue {
    pub du: Option<String>,
    pub au: Option<String>,
    pub ecritures: usize,
    /// Clients du compte ERP.
    pub clients: usize,
    /// Clients au même reste à payer dans les deux.
    pub concordants: usize,
    pub reste_compta: f64,
    /// Reste dû dans Dokos des clients du compte ERP.
    pub reste_dokos: f64,
    /// Reste dû dans Dokos des clients absents du compte ERP.
    pub reste_hors_compte: f64,
    /// Factures de Dokos postérieures à l'extrait, non contrôlées.
    pub posterieures: usize,
    pub restes_differents: usize,
    pub dus_en_compta: usize,
    pub dus_dans_dokos: usize,
    pub factures_differentes: usize,
    pub hors_compte: usize,
    pub constats: Vec<ConstatVue>,
    pub avertissements: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConstatVue {
    pub genre: String,
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultatRapprochementVue {
    /// Contrôle du compte client ERP, si son extrait a été fourni.
    pub controle: Option<ControleCompteClientVue>,
    pub fichier: String,
    pub mois: Option<u8>,
    pub avec_suivi: bool,
    pub bilan: BilanRapprochementVue,
    /// Factures à vérifier d'abord, puis réglées en partie, puis sans paiement.
    pub factures: Vec<FactureRapprocheeVue>,
    pub avertissements: Vec<String>,
}

// --- Ventes à partir d'un modèle ----------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeModeleVue {
    pub id: String,
    pub titre: String,
    pub total: f64,
    pub devise: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LigneModeleVue {
    pub index: usize,
    pub code: String,
    pub libelle: String,
    pub quantite: f64,
    pub prix: f64,
    pub unite: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeleVenteVue {
    pub id: String,
    pub titre: String,
    pub devise: String,
    /// Version du modèle, renvoyée à la création pour détecter un modèle changé entre-temps.
    pub modifie: String,
    pub lignes: Vec<LigneModeleVue>,
    pub lien: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuantiteModele {
    pub index: usize,
    pub quantite: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandeVenteModele {
    /// `devis`, `commande` ou `facture`.
    pub type_vente: String,
    pub modele: String,
    pub modifie: String,
    /// Identifiant Dokos du client.
    pub client: String,
    pub arrivee: String,
    pub depart: String,
    pub quantites: Vec<QuantiteModele>,
}

/// Avancement d'un traitement long (rapprochement, import), envoyé à
/// l'interface pendant le calcul. `etape` est un identifiant court, le libellé
/// est choisi côté interface ; `total == 0` : avancement inconnu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ProgressionVue {
    pub etape: &'static str,
    pub fait: usize,
    pub total: usize,
}

impl ProgressionVue {
    /// Début d'une étape dont on ne connaît pas la durée.
    pub fn etape(etape: &'static str) -> Self {
        Self { etape, fait: 0, total: 0 }
    }
}
