# Journal des versions

Format : une section par version, les changements regroupés par nature. Les
versions suivent `MAJEUR.MINEUR.CORRECTIF` ; un tag `vX.Y.Z` déclenche la
construction des installateurs (voir `.github/workflows/release.yml`).

## Non publié

### Ajouté

- **Tutoriel : la marche à suivre dans chaque étape du circuit du mois.**
  Sous chaque case, les consignes concrètes : extrait Crédit Mutuel, menus de
  Cegid Loop (balance du 5123, grand livre du 5114, import des écritures
  personnalisées, lettrage du 5114 puis du 411 ERP par les références),
  fichiers Nextcloud (modèle d'import, suivi de scolarité), compte client ERP
  en PDF. L'étape 3 décrit les virements des parents réaffectés du compte
  d'attente 471 au 5114. Les étapes faites dans Dokos Asso (2, 4 et 5) se
  cliquent en entier pour ouvrir le bon endroit.

- **Rapprochement : contrôle du compte client ERP.** Le contrôle Dokos /
  comptabilité (règlements REC du grand livre) est remplacé par un contrôle
  de cohérence du **reste à payer** : l'extrait de compte du client ERP
  (compte 411) de Cegid Loop, en PDF ou tableur, troisième fichier
  facultatif du rapprochement, est comparé client par client aux factures à
  régler de Dokos (règlements lettrés à l'ancienneté, factures reconnues par
  le client, la date et le montant, la référence du PDF étant tronquée).
  Constats dans le panneau et l'onglet « Contrôle compte client » ; rien
  n'est corrigé.

- **Rapprochement : règlements déjà passés en comptabilité.** Les écritures au
  débit du journal REC d'un extrait de compte (règlements de factures) ne
  sont plus ignorées : chacune est rattachée au virement qu'elle utilise (par
  le paiement de Dokos correspondant, le nom à 7 jours près ou une somme
  exacte du même jour), et le virement n'est plus proposé que pour son reste.
  Un paiement de Dokos n'est jamais compté deux fois ; un règlement sans
  virement trouvé est à vérifier ; une facture réglée en comptabilité sans
  paiement dans Dokos est écartée. L'extrait en Excel est lu avec sa colonne
  Réf. (facture complète) et ses dates sous « Compte ».

- **Contrôle Dokos / comptabilité avant le rapprochement.** Avec l'export du
  grand livre du compte des virements (CSV en Windows-1252 accepté), le
  rapprochement vérifie d'abord que chaque règlement du journal REC a son
  paiement dans Dokos, que chaque paiement validé de Dokos est passé en
  comptabilité, et que chaque virement du grand livre est dans le relevé.
  Constats dans le panneau et l'onglet « Contrôle compta » ; rien n'est
  corrigé. Sur les fichiers réels : 18 règlements sur 18 retrouvés, 2 paiements
  de Dokos non comptabilisés.

- **Import d'articles avec le compte de produits.** Le modèle « Articles »
  reprend les colonnes de l'export des articles de Dokos : Code article,
  Groupe d'articles, Unité de mesure par défaut et Compte de produits
  (Paramètres par défaut de l'article), ce dernier enregistré dans les
  paramètres par défaut de l'article pour la société du compte. Le code sert
  aussi de nom ; les colonnes Libellé, Vendable et Description disparaissent
  (articles vendables). Les anciens modèles d'articles sont à régénérer.
- **Grand livre de banque (BQ) : factures dans REFINTERNE.** Pour le journal
  de banque (code BQ, ou de type Banque) seulement, la colonne REFINTERNE porte le numéro de la ou des factures réglées par le
  paiement (la ligne de tiers, sa facture ; la ligne de banque, toutes celles
  du paiement, séparées par une virgule) au lieu du numéro du paiement. Un
  paiement lié à aucune facture garde son numéro.
- **Arrêter les corrections de l'IA.** Pendant le rapprochement, le bouton
  « Arrêter l'IA » arrête les corrections entre deux factures ; le fichier est
  préparé avec celles déjà faites, et l'avertissement le signale.

### Modifié

- **Grand livre : nom sur les lignes de produits et de banque.** Une ligne
  sans tiers prend dans LIBELLE le tiers de sa pièce (le client de la ligne
  411), plusieurs séparés par une virgule : sur un compte de classe 7 (ligne
  de produit d'une facture), quel que soit le journal, et sur toute ligne du
  journal de banque (5114, banque…). La TVA et les autres comptes ne changent
  pas.

- **Export des écritures de dons : écritures de journal seulement.** Du
  journal `Dons_Adhesions`, le grand livre ne garde que les écritures de
  journal créées à la validation des reçus fiscaux (5116, 5114 ou 530 →
  758x). Les écritures de paiement rangées dans ce journal (règlements de
  factures, débit banque / crédit 4110000) ne sont plus exportées, dans
  l'appli comme dans la CLI.

- **Rapprochement à partir du grand livre et du suivi.** Le formulaire ne
  demande plus que deux fichiers, obligatoires : le **grand livre** du compte
  des virements (dont les virements BQ… sont les lignes à rapprocher, et les
  règlements REC ceux déjà passés en comptabilité) à la place de l'extrait de
  compte, et le **suivi de scolarité**. Le contrôle Dokos / comptabilité est
  donc toujours fait. Le fichier « Factures à rapprocher » disparaît : toutes
  les factures à régler de Dokos sont rapprochées.

- **Un virement règle la facture la plus ancienne.** Le moteur décide toujours
  quel client paie et combien ; ce que ses virements lui versent règle ensuite
  ses factures de la plus ancienne à la plus récente, les virements pris dans
  l'ordre des dates (lettrage à l'ancienneté). « DUCHIER 67 € » solde le reste
  de 10 € de septembre et verse 57 € sur novembre ; le virement de septembre de
  M. Mougin règle septembre, celui de novembre règle novembre. La ligne porte
  la note « lettré à l'ancienneté » quand la facture change. Un virement que
  le suivi attribue à un mois déjà réglé, sans facture du même montant, va à
  la plus ancienne facture ouverte du parent noté (à vérifier). Le lettrage
  est refait après les corrections de l'IA, et la part d'un virement restée
  sans facture (mois noté sans facture, avance) est signalée : la ligne est à
  vérifier.
- **Corrections de l'IA sur une facture réglée par plusieurs virements** :
  l'IA ne cite qu'un virement ; s'il règle déjà la facture, les autres restent
  (seule sa part peut changer). Auparavant, le virement de 20 € de M.
  Lacharnay était retiré de la facture de novembre et restait non rapproché.
- **Délai de réponse de l'IA porté à 5 minutes** (au lieu de 3). Mesuré sur les
  dossiers réels du rapprochement, le modèle local met de 9 s à plus de 2 min
  selon la longueur de son raisonnement ; au-delà de 3 min, l'appel échouait
  et arrêtait les corrections.

### Corrigé

- **Paiements de Dokos dont le virement est ailleurs** : un paiement dont la
  référence cite une pièce (« BQ3 538 … ») absente du grand livre ne prend
  plus, par son libellé, la place d'un autre virement du même payeur ; le
  contrôle le compte parmi les virements rangés dans un autre compte, au lieu
  d'un « paiement absent de la comptabilité », comme un paiement qu'aucun
  virement du grand livre n'explique. Sur le grand livre réel du compte
  51140000 : 2 constats au lieu de 69.

- **Suivi de scolarité, un virement du jour manquant** : quand les virements
  d'une date ne couvrent pas tous les montants notés ce jour-là (l'un est dans
  un autre compte), les montants sont associés parent par parent. Les 91 € de
  M. Mougin du 13/11 restent liés à son virement, même sans le virement de
  73 € de Mme Bussi du même jour.

- **Rapprochement, deux virements et deux factures du même montant** : chaque
  virement va à la facture la plus proche en date (l'écart total le plus
  petit), au lieu de la facture du mois du virement. Le virement du 3 novembre
  règle la facture du 31 octobre, celui du 2 décembre celle du 30 novembre.
  Seulement entre virements qui peuvent régler l'une et l'autre facture (même
  client, nom aussi bien reconnu) ; le suivi de scolarité n'est pas concerné.

- **Suivi de scolarité** : un virement que le suivi attribue
  à un mois déjà réglé (paiement en retard, mois décalé) est proposé, à
  vérifier, pour la facture ouverte de la famille du même montant.

- **Rapprochement avec le suivi** : un virement dont la famille est reconnue
  ne règle plus la facture d'une autre famille (« MEYNIAL JULIE » n'est plus
  proposé pour Julie Rodriguez Malti) ; dans une famille, les montants exacts
  de tous les virements passent avant le reste (le virement de 20 € règle
  l'adhésion de 20 €, plus le gros virement plus ancien) ; le mois réglé par
  défaut est le plus récent qui compte au moins trois factures.
- **Corrections de l'IA** : une réponse trop lente ne coûte que sa facture
  (arrêt après deux échecs de suite), et l'avertissement est écrit dans le
  fichier.

### Ajouté

- **Progression des traitements longs.** Le rapprochement des paiements et
  l'import (analyse et création) affichent leurs étapes, le temps écoulé et une
  barre de progression : « facture n sur N » pour les corrections de l'IA,
  « document n sur N » pour la création dans Dokos. Rust envoie l'avancement
  pendant le calcul ; un message perdu ne fait jamais échouer le traitement.
- **Rapprochement des paiements : l'un ou l'autre parent.** Avec le suivi de
  scolarité, un virement que le suivi n'explique pas est réparti sur les
  factures à régler des deux parents de la famille : la somme exacte d'abord
  (le mois des deux parents, plusieurs mois, la facture de l'autre parent),
  sinon les plus anciennes dans la limite du virement. La part mensuelle de
  chaque parent (colonne « Frais scolarité ») est lue et montrée à l'IA. Un
  virement postérieur à la dernière date du suivi n'est plus une anomalie, et
  un mois noté dont le virement est déjà dans Dokos est expliqué. Sur un relevé
  réel avec un suivi tenu jusqu'au 18/11 : de 0 à 14 rapprochements sûrs (tous
  justes), 4 virements manqués retrouvés, les 47 factures traitées comme la
  référence faite à la main.
- **L'IA corrige le fichier du rapprochement.** Son avis remplace la
  proposition du logiciel s'il passe des contrôles (pièce liée au client ou à
  sa famille, montant disponible, reste dû) ; les lignes qu'elle change sont
  en violet et restent à vérifier. Elle voit aussi les factures sans paiement
  qu'un virement lié encore disponible pourrait régler.

- **Rapprochement des paiements : paiements déjà dans Dokos.** Les paiements
  reçus déjà enregistrés (brouillons et validés, lus en lecture seule) passent
  avant tout : la ligne du relevé qu'ils utilisent (pièce citée dans la
  référence, sinon libellé à quelques jours près) n'est plus proposée, ou
  seulement pour son reste. Nouvel état **déjà dans Dokos** ; les brouillons
  qui utilisent une ligne sont signalés. Les mêmes paiements font connaître les
  **payeurs** : un libellé qui a déjà réglé un client (enfant, autre parent)
  vaut son nom, sûr à partir de deux fois. Un seul mot du nom ne suffit plus
  s'il appartient au libellé d'un autre client, et un montant différent solde
  d'abord une facture plus ancienne. Le dossier envoyé à l'IA le dit aussi.
  Sur un relevé réel de septembre à novembre (113 lignes, 74 factures) : de
  38 à 74 factures traitées comme le ferait un comptable, sans plus aucun
  rapprochement « sûr » erroné (7 auparavant).

- **Onglet Dons** (`Ctrl+8`, profil `compta`, lecture seule) : les reçus
  fiscaux en attente de validation, chacun avec un état — **prêt** (paiement
  en ligne HelloAsso dont la référence de transaction est remplie : le paiement
  est allé jusqu'au bout), **à vérifier sur Cegid Loop** (virement, chèque :
  rapprochement bancaire), **à vérifier** (espèces, nature, abandon de frais,
  titres), **ne pas valider** (paiement en ligne sans référence, combinaison
  sans compte comme Adhésion × Entreprise, montant nul, champ obligatoire vide,
  écriture déjà liée, référence partagée) — et un lien vers Dokos pour valider.
  **Exporter les écritures de dons** ouvre le grand livre pré-rempli (journal
  `Dons_Adhesions`, mois précédent, `REC`). Dans `Ctrl+K` : « Reçus fiscaux à
  valider », « Exporter les écritures de dons ».

- **Assistant à trois modes** (en haut du panneau, dernier mode retenu) :
  - **Discussion** : explique le fonctionnement du logiciel (onglets, circuit
    Dokos → Excel → Cegid Loop) et pré-remplit en plus **Import** (cas d'usage),
    le **grand livre** (journal, période, `VEN`/`REC`) et un **nouvel article**
    (code, libellé, groupe, unité ; créé désactivé par l'utilisateur). Valeurs
    vérifiées en Rust ; journal, groupe et unité retrouvés dans les listes de
    Dokos, jamais créés. Accueil en deux groupes de suggestions, « Comprendre »
    et « Faire ».
  - **Aide** : le guide de l'utilisateur dans le panneau, sans IA, en sections
    repliables avec recherche (accents ignorés) et bouton vers l'onglet décrit.
    Proposée quand l'IA est désactivée.
  - **Rapprochement des paiements** : extrait de compte (PDF de la
    comptabilité, ou tableau), factures à rapprocher (facultatif : sinon toutes
    celles à régler dans Dokos) et suivi de scolarité (facultatif) → fichier
    d'import **Paiements** pré-rempli dans `Documents\Dokos\rapprochements`,
    lignes à vérifier en orange avec leur raison, feuille « Rapprochement »
    (état de chaque ligne du relevé et de chaque facture). Règles fixes
    (famille du suivi, parent payeur, mois, montants ; à défaut nom et montant) ;
    second avis facultatif de l'IA par facture à vérifier, affiché sans rien
    modifier. **Importer ce fichier** ouvre Import › Paiements, fichier chargé
    et analysé. Rien n'est écrit dans Dokos.
  - `Ctrl+K` : « Aide » et « Rapprocher des paiements ».

- **Onglet Tutoriel** (`Ctrl+7`, en bas du menu ; lien depuis l'Accueil ;
  « Tutoriel » dans `Ctrl+K`) : pourquoi tout passe par Excel entre Dokos et
  Cegid Loop. Schéma avec Excel au centre (import vers Dokos, export du grand
  livre, import dans Cegid Loop), le circuit du mois en six étapes
  (rapprochement bancaire dans Cegid Loop, import des factures, virements en
  compte d'attente 511X, rapprochement des paiements dans l'assistant, export du
  grand livre, lettrage par les références), un avant/après, et une
  facture suivie de bout en bout dans deux mini-feuilles (modèle Factures rempli,
  lignes du grand livre obtenues), avec un bouton vers l'onglet de chaque étape.
  Détails pratiques repliables : journaux VEN et REC, règles à retenir, colonnes
  du fichier. Aux couleurs du thème (clair ou sombre). Lecture seule.

### Modifié

- **Nouvelle interface « Atelier ».** Police Geist (embarquée, sans accès
  réseau), neutres teintés de vert, chiffres tabulaires pour les montants et
  identifiants Dokos en police à chasse fixe ; thème sombre revu.
  - Menu sombre dans les deux thèmes, avec le chiffre du raccourci de chaque
    onglet.
  - Accueil en tuiles : brouillons (répartition par genre et total), factures
    en retard (la plus ancienne), reçus fiscaux (profil compta) ; derniers
    brouillons et créations côte à côte.
  - Ventes : aperçu du document à droite du formulaire, mis à jour pendant la
    saisie.
  - Assistant : le panneau de droite devient une barre de saisie en bas de
    chaque onglet, qui se déplie en feuille (`Ctrl+J`, Échap pour replier).
    En Aide, Entrée cherche dans le guide.
  - « Pré-rempli par l'assistant » et les corrections de l'IA prennent le même
    violet.
  - Apparition des sections et survols animés en CSS, désactivés avec
    « réduire les animations » du système.

### Corrigé

- **Grand livre** : l'auxiliaire `ERP` est posé sur **tout** compte clients,
  c'est-à-dire tout compte dont le numéro commence par 411 (`411`, `4110`,
  `411000`, `41100000`…), et plus seulement sur le compte numéroté exactement 411.
- **« Dokos injoignable : error sending request »** : le message donne
  maintenant la vraie cause (certificat refusé, nom de domaine introuvable,
  connexion coupée par le serveur, délai dépassé…), au lieu de la seule
  enveloppe de reqwest.
- Une coupure passagère est retentée une fois : toujours pour une lecture, et
  pour une écriture seulement si la connexion n'a pas pu s'établir (aucun
  risque de doublon). Une connexion inutilisée n'est plus gardée que 55 s
  (au lieu de 5 min), sous le délai après lequel nginx la ferme : la première
  requête après un long passage dans le tableur ne part plus dans le vide.

## 0.3.0

### Ajouté

- **Import › Paiements** (`dokos modele paiements`, `dokos importer paiements`) :
  une ligne par paiement reçu en règlement d'une facture validée (facture, date,
  montant facultatif, mode de paiement, référence). Dokos prépare l'écriture de
  paiement (`get_payment_entry`) ; l'appli y pose date, mode de paiement et
  référence, puis la crée **en brouillon**, à valider dans Dokos. Contrôlés avant
  toute création : facture à régler, montant dans le reste dû (lignes précédentes
  du fichier déduites), mode de paiement actif et son compte d'encaissement,
  référence obligatoire sur un compte bancaire, doublon (même facture, date et
  montant). Listes déroulantes des factures à régler et des modes de paiement.
  Droits supplémentaires du profil `ventes` : `Payment Entry` (lire, créer),
  `Mode of Payment` et `Account` (lire).
- **Grand livre : journal du fichier** au choix, `VEN` (par défaut) ou `REC`,
  écrit dans la colonne JOURNAL (liste « Journal du fichier » dans Export ›
  Grand livre, dernier choix retenu ; `dokos grand-livre --journal-fichier REC`).

### Modifié

- **Import › Factures** : les lignes qui se suivent avec le même client, la même
  date de facture et la même échéance (et la même référence, si elle est
  renseignée) forment automatiquement **une seule facture à plusieurs articles**,
  sans qu'il soit nécessaire de remplir le Lot. Le Lot reste utile pour regrouper
  des lignes éloignées ou séparer deux factures du même client à la même date.
  Avant, deux lignes sans Lot donnaient deux factures.
- **Modèles d'import** : la ligne d'exemple est une ligne comme les autres —
  mêmes listes déroulantes (et Oui/Non), dates et nombres au format d'Excel, sans
  style à part — à remplacer par sa première ligne (laissée telle quelle, elle
  reste ignorée). Les nombres (quantités, montants, prix) s'affichent sans
  virgule en trop (`1` au lieu de `1,`). Les modèles déjà téléchargés ne changent
  pas : il faut en télécharger un nouveau.
- **Import › Paiements : plusieurs factures par paiement.** Une ligne par
  facture réglée, avec le montant qui lui est affecté ; les lignes qui se
  suivent avec le même client, la même date, le même mode et la même référence
  forment un seul paiement (nouvelle colonne facultative **Lot** pour regrouper
  des lignes éloignées ou séparer deux paiements identiques). Dokos prépare
  l'écriture de chaque facture, l'appli les réunit en une seule écriture de
  paiement en brouillon. Factures en devise étrangère : un paiement par facture.

### Retiré

- **Événements et formulaires d'inscription** : onglet Formulaires (création et
  publication d'un événement et de son formulaire), inscrits d'un événement
  dans Suivi, événements non publiés dans « Mes brouillons », assistant IA des
  formulaires (et sa base de connaissance), profil `evenements` des Réglages,
  commandes `dokos evenement`. Les raccourcis d'onglet vont de `Ctrl+1` à
  `Ctrl+6`. Un fichier de configuration qui contient encore la clé du profil
  `evenements` ou la base `formulaires` reste lisible : ces réglages sont
  ignorés puis effacés à la prochaine sauvegarde ; le secret du profil reste
  dans le Gestionnaire d'identification Windows, à supprimer à la main si on
  le souhaite (service `dokos-cli-asso`).
- **Import › Factures à partir d'un modèle** (et l'option `--modele` de
  `dokos modele`). Le mode « À partir d'un modèle » de l'onglet Ventes reste. Un
  ancien fichier de ce cas est refusé.

## 0.2.0

### Ajouté

- **Export du grand livre** (Export › Grand livre, ou `dokos grand-livre`) : le
  journal comptable se choisit dans une liste déroulante des journaux de Dokos,
  avec une période (le mois précédent est proposé). Le fichier Excel est
  directement au format d'import (DATE, JOURNAL, GENERAL, AUXILIAIRE, DEBIT,
  CREDIT, LIBELLE, REFINTERNE), ce qui remplace l'export du rapport suivi de la
  macro `Dokos_to_CL` : JOURNAL vaut toujours `VEN`, GENERAL est le numéro du
  compte, AUXILIAIRE vaut `ERP` sur le compte 411, LIBELLE le tiers et
  REFINTERNE la pièce. Écritures annulées et à-nouveaux exclus, comptes de
  tiers en valeurs nettes, écritures sans numéro de compte signalées, export
  refusé au-delà de 100 000 écritures. Lecture seule.
- **Profil « Comptabilité »** (clé `compta`, lecture de GL Entry, Accounting
  Journal et Account) pour le grand livre. `dokos journaux` liste les journaux.

### Retiré

- **Alertes RH** : bloc de Suivi, tuiles « Fins de contrat » et « CDD sans date
  de fin » de l'Accueil, commande de la palette, `dokos contrat alertes`. Le
  profil RH ne sert plus qu'à l'export des employés.

## 0.1.0

Première version de **dokos-asso**, tirée de dokos-cli (commit `6b4269f`, 0.2.3)
avec le même fonctionnement sous-jacent et un périmètre réduit.

### Conservé tel quel

- **Ventes** (devis, commandes, factures en brouillon, doublons, catalogue,
  « À partir d'un modèle »), **Formulaires** (événement et formulaire
  d'inscription non publiés, publication séparée), **Suivi** (brouillons,
  « Commander » / « Facturer », inscrits, échéances des contrats de travail,
  factures en retard), Accueil, palette `Ctrl+K`, Réglages, assistant IA.
- Ligne de commande `dokos`, réduite aux mêmes fonctions.

### Ajouté

- **Prix unitaire HT par ligne** en saisie libre (Ventes, `--ligne
  ARTICLE=QTE*PRIX` en ligne de commande). Vide : prix de la liste de prix de
  Dokos ; saisi : prix de la ligne (0 : offert), et les règles de prix de
  Dokos (remises) ne s'appliquent alors à aucune ligne du document. Le total de
  la barre du bas prend le prix saisi, sinon le prix indicatif.
- **Listes déroulantes** pour tout ce qui se cherche dans Dokos : client et
  article (Ventes), client, groupe et territoire (Export), article à déplacer
  (catalogue). Elles s'ouvrent au clic ou à la flèche, montrent toutes les
  valeurs, se filtrent à la frappe (accents et casse ignorés) et sont lues une
  fois dans Dokos puis gardées deux minutes.
- **Export** (ancien onglet « Listes »), fichiers dans
  `Documents\Dokos\exports`, et commande `dokos exporter <liste> [filtres]`.

### Retiré

- Contrats de travail, création d'employés, contrôle et rédaction des formats
  d'impression, liste des mentions obligatoires (crate `conformite`), PDF de contrat.
- Import : devis, commandes, inscriptions, employés, programme d'événements et
  les copies de modèles pour devis et commandes. Restent **Factures**,
  **Factures à partir d'un modèle**, **Articles**, **Clients**.
- Suivi : le profil RH ne sert plus qu'à lire les échéances de contrats et à
  exporter les employés.

### Séparé de dokos-cli

- Dossier de configuration `%APPDATA%\dokos-cli-asso`, service du trousseau
  `dokos-cli-asso`, identifiant d'appli `com.lesamanins.dokos-asso`, signature
  des modèles Excel `dokos-asso` : les deux applis cohabitent sans se mélanger.
