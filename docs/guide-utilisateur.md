# Guide de l'utilisateur — Dokos Asso

Dokos Asso prépare des documents dans Dokos sans jamais les valider à votre
place : tout ce qu'il crée est un **brouillon** que vous relisez et validez
dans Dokos. Il refuse de créer quand il
n'est pas sûr : client ou article ambigu, doublon, ligne d'import à corriger.

## Premier démarrage

1. Ouvrez **Réglages**. Renseignez l'adresse de votre Dokos
   (`https://…`, sans chemin) et la société si vous en avez plusieurs.
2. Pour chaque usage (Ventes, RH, Comptabilité), collez la clé et le secret de
   l'utilisateur API correspondant (voir `docs/utilisateurs-api.md`), puis
   **Enregistrer** : l'appli teste la connexion avant de garder quoi que ce soit.
   Le secret va dans le Gestionnaire d'identification Windows, jamais dans un
   fichier. Le profil RH ne sert qu'à exporter les employés, le profil
   Comptabilité qu'à exporter le grand livre : tous deux sont facultatifs et en
   lecture seule.
3. Assistant IA : laissez la case décochée si vous n'avez pas de serveur Open
   WebUI. Sinon, adresse Tailscale, modèle, clé, puis **Enregistrer et tester**.

## L'écran

- **Menu de gauche** : les onglets, rangés par usage. **Accueil** ; *Créer* :
  **Ventes** ; *En nombre* : **Import**, **Export** ;
  *Suivre* : **Suivi**, **Dons** ; en bas, l'état de la connexion à Dokos, l'**Assistant**,
  les **Réglages** et le **Tutoriel**. Le menu se réduit aux pictogrammes (bouton en haut du
  menu, ou d'office en fenêtre étroite). Un onglet grisé attend sa clé API dans
  Réglages ; le petit chiffre à droite d'un onglet est son raccourci (`Ctrl+chiffre`),
  la pastille orange de Suivi le nombre de brouillons en attente.
- **Accueil** : ce qui attend, en tuiles — brouillons à valider (avec leur
  répartition devis, commandes, factures), factures en retard, et reçus
  fiscaux si le profil compta est configuré ; un clic ouvre le bloc
  correspondant de Suivi ou l'onglet Dons —, les derniers brouillons et les
  créations en un clic (devis, commande, facture, import, export).
- **Barre de l'assistant**, en bas de chaque onglet : tapez une demande et
  Entrée. La barre se déplie en feuille pour la réponse ; Échap ou `Ctrl+J`
  la replie.
- **Listes déroulantes** : partout où l'on choisit un élément de Dokos (client,
  article, groupe, territoire), le champ s'ouvre au clic ou avec la flèche et
  montre **toutes** les valeurs ; taper quelques lettres filtre la liste (sans
  tenir compte des accents ni de la casse). Flèches et Entrée au clavier,
  Échap pour fermer. La liste est lue une fois dans Dokos puis gardée deux
  minutes.
- **Rechercher** (`Ctrl+K`) : tapez une action (« facture », « brouillons »,
  « thème sombre »…) ou le nom d'un client ou d'un article. Entrée sur un
  client ouvre Ventes avec ce client ; sur un article, l'ajoute à la vente en
  cours ; « Demander à l'assistant » envoie le texte au chatbot.
- **Raccourcis** : `Ctrl+1` à `Ctrl+7` changent d'onglet (ordre du menu),
  `Ctrl+Entrée` lance **Vérifier** (ou l'analyse, ou l'export) de l'onglet
  affiché — jamais une création —, `Ctrl+J` déplie ou replie l'assistant,
  `Ctrl+B` réduit le menu.
- Les chiffres de l'Accueil et de Suivi sont relus dans Dokos à l'ouverture,
  après chaque création, quand ils ont plus de deux minutes, ou avec
  **Actualiser**.

## Ventes

- Choisissez **Devis**, **Commande** ou **Facture**.
- **Client** : ouvrez la liste et choisissez, ou tapez quelques lettres pour la
  filtrer. Rien n'est créé si vous ne choisissez pas.
- **Lignes** : un article (liste déroulante), une quantité et, si vous le
  voulez, un **prix unitaire HT**.
  - **Aperçu** : à droite du formulaire, le document tel qu'il sera créé
    (client, dates, lignes, total HT estimé), mis à jour pendant la saisie.
    Un astérisque marque un prix indicatif ; le numéro, les taxes et les
    remises restent l'affaire de Dokos.
  - **Prix vide** : Dokos applique ses listes de prix. Le prix indicatif de
    l'article s'affiche en grisé dans le champ.
  - **Prix saisi** (0 : offert) : c'est le prix de la ligne. Dès qu'un prix est
    saisi dans un document, les règles de prix de Dokos (remises automatiques)
    ne s'appliquent plus à aucune de ses lignes ; les lignes sans prix gardent
    celui de la liste de prix. Les taxes restent calculées par Dokos.
- **Catalogue** : « Parcourir le catalogue » montre les groupes d'articles de
  Dokos. Cliquez un groupe, puis « + Ajouter » sur un article. Quand un groupe
  est sélectionné, la liste des articles se limite à ce groupe.
- **Référence** (commande, facture) : numéro de bon de commande ou de lot,
  reporté dans « N° de commande client ».
- La **barre du bas** reste visible : elle résume le document (type, client,
  nombre de lignes, total hors taxes **indicatif** : prix saisis, sinon prix
  indicatifs) et porte **Vérifier** et **Créer**. Le total réel est calculé par
  Dokos.
- **Vérifier** montre les doublons (même client, même date, mêmes lignes) et
  les autres documents de ce client aux mêmes dates.
- **Créer en brouillon** ne crée rien si un document identique existe ; un
  bouton « Créer quand même » apparaît alors. Après la création, **Nouveau
  document** vide le formulaire pour le suivant.
- Une commande livrée avant aujourd'hui est signalée : Dokos la refusera.

### À partir d'un modèle

Un devis, une commande ou une facture de Dokos qui porte l'étiquette
**« Template »** sert de modèle pour les documents du même type.

1. Choisissez **Devis**, **Commande** ou **Facture**, puis **À partir d'un
   modèle**, et le modèle dans la liste.
2. Choisissez le **client**, la **date d'arrivée** et la **date de départ**
   (reportées dans les champs « custom_date_arrivee » et « custom_date_depart »).
3. Ajustez les **quantités** : elles sont reprises du modèle ; videz-en une ou
   mettez 0 pour retirer l'article.
4. **Vérifier**, puis **Créer en brouillon**.

Le document est une copie du modèle : prix et remises des lignes, taxes,
conditions de paiement, conditions générales et champs du modèle sont repris
tels quels (les règles de prix ne s'appliquent pas, et il n'y a pas de prix à
saisir). Sa date est celle du jour ; la date de livraison d'une commande est la
date de départ. Le modèle n'est jamais modifié, et les modèles ne comptent ni
comme doublons, ni dans les exports, ni dans « Mes brouillons ».

### Gérer le catalogue

Dans le panneau Catalogue, « Gérer le catalogue » permet de créer un article
(**désactivé**, à activer après relecture), un sous-groupe, ou de déplacer un
article (choisi dans la liste, ou son code tapé). Un code ou un libellé déjà
pris n'est jamais recréé.

## Import

Quatre cas d'usage : **Factures**, **Paiements**, **Articles** et **Clients**.

1. Choisissez le **cas d'usage** et **téléchargez le modèle**. Il est généré
   depuis votre Dokos : les listes déroulantes du classeur contiennent vos
   clients, articles, groupes, territoires… Régénérez-le si Dokos change.
2. Remplissez l'onglet **Données** à partir de la ligne 2. Elle contient un
   exemple, avec les mêmes listes déroulantes que les autres lignes : remplacez-le
   par votre première ligne (laissé tel quel, il est ignoré à l'import). Le mode
   d'emploi est dans le premier onglet du classeur.
3. **Choisir un fichier…** : l'appli analyse chaque ligne et affiche un statut :
   prêt, à préciser (plusieurs correspondances : cliquez la bonne),
   introuvable, invalide. Elle cherche aussi les doublons.
4. **Créer dans Dokos** : tout ou rien par défaut. Cochez « seulement les
   documents prêts » pour créer malgré des lignes à corriger. Un fichier
   résultat (`<nom>.resultat.xlsx`) reprend chaque ligne avec son statut.

Une analyse ou une création qui dure affiche ses étapes, le temps écoulé et,
pendant la création, une barre « document n sur N ».

- **Factures** : une ligne par article, donc **plusieurs articles par facture**
  en répétant la facture sur plusieurs lignes. Les lignes qui se suivent avec le
  même client, la même date de facture et la même échéance (et la même
  Référence, si elle est renseignée) forment **automatiquement une seule
  facture**. La colonne facultative **Lot** sert à regrouper des lignes qui ne se
  suivent pas (même Lot = même facture) ou à séparer deux factures du même
  client à la même date (deux Lots différents). Les factures sont des
  brouillons.
- **Paiements** : une ligne par **facture réglée**, avec le montant qui lui est
  affecté ; un même paiement peut régler **plusieurs factures d'un même client**.
  Colonnes : **Lot** (facultatif), **Facture** (liste des factures validées dont
  le solde n'est pas nul), **Date du paiement**, **Montant** (facultatif : vide,
  tout le reste dû de la facture), **Mode de paiement** (liste des modes actifs
  de Dokos) et **Référence** (numéro de chèque, de virement…).
  - Les lignes qui se suivent avec le même client, la même date, le même mode et
    la même référence forment **un seul paiement**, réparti entre leurs
    factures. Le **Lot** sert à regrouper des lignes qui ne se suivent pas (même
    Lot = même paiement) ou à séparer deux paiements identiques.
  - Dokos prépare l'écriture de paiement (client, comptes, lien vers chaque
    facture) et le mode de paiement détermine le compte d'encaissement ; la
    référence est **obligatoire** quand ce compte est bancaire.
  - Les montants d'une même facture sur tout le fichier (règlement en plusieurs
    fois) ne peuvent pas dépasser son reste dû ; une facture ne peut figurer
    qu'une fois dans un paiement ; une ligne à corriger bloque tout son
    paiement. Factures en devise étrangère : un paiement par facture.
  - Chaque paiement est créé en **brouillon** : les factures ne sont soldées
    qu'une fois le paiement validé dans Dokos. Le journal comptable est attribué
    par Dokos.
- **Articles** : les colonnes sont celles de l'export des articles de Dokos,
  toutes obligatoires : **Code article** (sert aussi de nom), **Groupe
  d'articles**, **Unité de mesure par défaut** et **Compte de produits
  (Paramètres par défaut de l'article)** (liste des comptes de produits de
  Dokos ; il est enregistré dans les paramètres par défaut de l'article, pour
  la société du compte). Les articles sont créés **désactivés** et vendables,
  à activer depuis le catalogue ou dans Dokos. Un code déjà présent n'est pas
  recréé.
- **Clients** : un client de même nom n'est pas recréé ; contacts et adresses
  détaillés se saisissent ensuite dans Dokos.

**Prix unitaire HT** (factures) : colonne facultative. Vide, Dokos applique sa
liste de prix ; rempli, ce prix est celui de la ligne (0 : offert). Dès qu'un
prix est saisi dans un document, les règles de prix de Dokos (remises
automatiques) ne s'appliquent à aucune de ses lignes. Les taxes restent
calculées par Dokos.

**Tarif du client** (factures, colonne facultative Oui/Non) : à « Oui », le
prix unitaire saisi est aussi enregistré dans la liste de prix de Dokos comme
prix de cet article **pour ce client seulement** — dans la liste de prix du
client s'il en a une, sinon dans la liste de vente par défaut. Un prix déjà
enregistré pour ce client est remplacé ; le prix des autres clients ne change
pas. C'est la seule écriture de l'import qui ne soit pas un brouillon : elle a
lieu à la création du document, et le fichier résultat l'indique.

Règles : un nom approximatif est une ambiguïté, jamais une devinette ;
2 000 lignes et 5 Mo au plus ; les classeurs à macros sont refusés.

## Export

Un fichier Excel de vos **clients**, **articles**, **devis**, **commandes**,
**factures** ou **employés**, lu dans Dokos sans rien y modifier.

- **Avec l'assistant** (barre en bas de l'écran) : écrivez par exemple « la liste des
  clients du groupe Collectivités », « les articles vendables du groupe Repas »
  ou « les factures impayées de la mairie de Crest en octobre », puis
  **Pré-remplir dans Export**. Quand la liste et chaque filtre sont retrouvés
  dans Dokos, le fichier est créé tout de suite ; sinon l'assistant pose une
  question (client ambigu, groupe inconnu…) et vous complétez les filtres.
- **Sans l'assistant** : choisissez la liste, les filtres, puis **Créer le
  fichier Excel**.

Filtres selon la liste, tous en listes déroulantes quand ils désignent un
élément de Dokos : client (devis, commandes, factures), groupe (clients,
articles, sous-groupes compris), territoire (clients), période (date du
document, de facture ou d'entrée), statut (par exemple impayées, en retard,
payées), texte contenu dans le nom. Par défaut, les éléments désactivés,
annulés ou partis sont exclus ; une case permet de les inclure.

Le fichier est enregistré dans `Documents\Dokos\exports\<liste>-<date>.xlsx`
(un nouveau fichier à chaque export), avec les dates et montants au format
Excel, un filtre sur l'en-tête, et une feuille « À propos » qui rappelle les
filtres. 10 000 lignes au plus : au-delà, précisez les filtres. Les employés
demandent la clé du profil RH, les autres listes celle du profil Ventes.

### Grand livre

Le bouton **Grand livre**, à côté des listes, exporte les écritures comptables
d'un journal sur une période, **directement au format d'import** : il remplace
l'export du rapport « Grand livre » de Dokos suivi de la macro de mise en forme.
Il demande la clé du profil Comptabilité.

1. **Journal comptable (Dokos)** : liste déroulante des journaux actifs de Dokos
   (code, nom, type). Le dernier journal choisi est retenu.
2. **Journal du fichier** : `VEN` (par défaut) ou `REC`, écrit dans la colonne
   JOURNAL de toutes les lignes. Le dernier choix est retenu.
3. **Du** et **Au** : dates de comptabilisation, comprises ; le mois précédent
   est proposé.
4. **Créer le fichier Excel**.

Le fichier `Documents\Dokos\exports\grand-livre-<journal>-<du>-<au>.xlsx` a une
feuille, une ligne par écriture, et les colonnes :

| Colonne | Contenu |
|---|---|
| DATE | date de comptabilisation (`jj/mm/aaaa`) |
| JOURNAL | `VEN` ou `REC`, au choix, quel que soit le journal de Dokos exporté |
| GENERAL | chiffres en tête du compte (`411 - Clients - SLA` → 411) |
| AUXILIAIRE | `ERP` sur tout compte clients (numéro commençant par 411 : 411, 4110, 41100000…), vide ailleurs |
| DEBIT, CREDIT | montants (0 si vide) |
| LIBELLE | tiers ; sur une ligne sans tiers, celui de la pièce pour un compte de classe 7 (produit d'une facture) et, dans le journal de banque (BQ), pour toute ligne (banque, 5114…) |
| REFINTERNE | numéro de la pièce (document de référence) ; journal de banque (BQ) : numéro de la ou des factures réglées |

Dans le journal de banque (code `BQ`, ou de type Banque dans Dokos), et lui
seul, REFINTERNE porte le numéro de la
facture réglée plutôt que celui du paiement : la ligne du compte client (ou
fournisseur) porte la facture qu'elle solde, la ligne de banque toutes les
factures du paiement, séparées par une virgule (`ACC-SINV-2026-00012,
ACC-SINV-2026-00013`). Un paiement lié à aucune facture (avance, frais
bancaires) garde son propre numéro. Les autres journaux (ventes, caisse,
opérations diverses) gardent le numéro de la pièce.

Les écritures annulées et les à-nouveaux sont exclus, et les comptes de tiers
(clients, fournisseurs) sont en valeurs nettes, comme dans le rapport réglé de
la même façon. Une écriture dont le compte n'a pas de numéro est écartée et
signalée après l'export ; au-delà de 100 000 écritures, l'export est refusé :
réduisez la période. Rien n'est modifié dans Dokos.

## Suivi

Un seul bouton **Actualiser**, en haut, relit tout ; l'heure de la dernière
lecture est affichée à côté.

- **Mes brouillons** : devis, commandes et factures créés par l'outil qui
  attendent une validation, avec lien vers
  Dokos. « Commander » (sur un devis validé) et « Facturer » (sur une commande
  validée) créent le document suivant en brouillon.
- **Factures en retard** : échéance dépassée et solde non nul, par client. La
  relance se fait dans Dokos.

## Dons

L'onglet **Dons** (`Ctrl+8`, profil `compta`) liste les **reçus fiscaux en
attente de validation** et dit, pour chacun, s'il peut être validé. Il ne
valide, ne rejette et n'annule rien : la validation se fait dans Dokos, par le
workflow des reçus (bouton **Ouvrir dans Dokos**, puis l'action
d'approbation). C'est elle qui crée l'écriture du journal `Dons_Adhesions`.

Chaque reçu reçoit un état :

| État | Pourquoi | Que faire |
|---|---|---|
| **prêt à valider** | paiement en ligne (HelloAsso) avec sa référence de transaction | valider dans Dokos |
| **à vérifier sur Cegid Loop** | virement ou chèque | vérifier dans le rapprochement bancaire de Cegid Loop que le paiement est arrivé, puis valider |
| **à vérifier** | espèces, don en nature, abandon de frais, titres, mode non précisé | vérifier la caisse ou le justificatif |
| **ne pas valider** | paiement en ligne **sans** référence, ou validation qui échouerait | voir « À savoir » |
| **rejeté** | rejeté dans le workflow (rappelé en bas, replié) | rien |

- **HelloAsso** : la référence de transaction (`HA-…`) n'est remplie que si le
  paiement est allé jusqu'au bout. Sans elle, le donateur n'a pas payé : ne
  validez pas le reçu.
- Bloquent aussi la validation (le script comptable la refuserait) :
  **Adhésion × Entreprise** (aucun compte prévu), abandon de frais d'une
  entreprise, montant nul, e-mail, adresse ou date du don manquants. Sont
  signalés en plus : un reçu qui a **déjà une écriture** validée, une
  **référence partagée** avec un autre reçu.
- **Exporter les écritures de dons** ouvre Export › Grand livre pré-rempli :
  journal `Dons_Adhesions`, mois précédent, `REC` dans le fichier, prêt pour
  Cegid Loop. Ajustez la période puis **Créer le fichier Excel**.
- Du journal `Dons_Adhesions`, l'export ne garde que les **écritures de
  journal** (celles que Dokos crée à la validation d'un reçu) ; les écritures
  de paiement rangées dans ce journal (règlements de factures, en 411) n'y
  sont pas.

## Tutoriel : de Dokos à Cegid Loop

L'onglet **Tutoriel** (en bas du menu, `Ctrl+7`, ou lien en bas de l'Accueil)
explique pourquoi tout passe par Excel : Dokos et Cegid Loop ne se parlent pas
directement, le tableau fait le lien dans les deux sens. On y trouve un schéma
avec Excel au centre, **le circuit du mois** (ci-dessous), un avant/après, puis
**une facture suivie de bout en bout** :
le modèle Factures rempli (3 lignes qui donnent 2 factures), la validation dans
Dokos, et les lignes du grand livre qu'elles produisent.

Le circuit du mois, en six étapes :

1. **Rapprochement bancaire dans Cegid Loop** : tous les virements reçus sont
   bien présents.
2. **Import des factures** du mois dans Dokos, avec Import › Factures.
3. Dans Cegid Loop, les virements des parents, qui tombent par défaut dans le
   **compte d'attente 471**, sont réaffectés au **5114** (ou par une règle).
4. **Rapprochement des paiements** dans l'assistant de Dokos Asso : le grand
   livre du compte 5114 et le suivi de scolarité donnent le fichier d'import
   Paiements. Quand l'outil n'est pas sûr
   (ligne orange), vous corrigez l'import à la main.
5. **Export du grand livre** : factures et paiements entrent dans Cegid Loop.
6. **Lettrage par les références** dans Cegid Loop : chaque facture retrouve
   son paiement ; c'est la vérification ultime.

Chaque étape donne aussi la marche à suivre : téléchargement de l'extrait
Crédit Mutuel, menus de Cegid Loop (balance du 5123, grand livre du 5114,
import des écritures, lettrage du 5114 puis du 411 ERP), fichiers sur
Nextcloud (modèle d'import, suivi de scolarité). Les étapes 2, 4 et 5, faites
dans Dokos Asso, se cliquent : elles ouvrent Import › Factures, le
rapprochement de l'assistant et l'export du grand livre.

Le détail de l'export et de l'import :

1. **Import** (du fichier Excel vers Dokos) : modèle téléchargé dans Import et
   rempli, analysé par l'appli, qui crée des **brouillons** dans Dokos.
2. **Validation dans Dokos**, par vous : c'est elle qui crée les écritures
   comptables. Un brouillon n'est jamais dans le grand livre.
3. **Export** (de Dokos vers Cegid Loop) : Export › Grand livre lit les
   écritures d'un journal de Dokos sur une période et écrit le fichier Excel au
   format d'import ; vous l'importez dans Cegid Loop.

| Exporté de Dokos | Journal du fichier | Dans Cegid Loop |
|---|---|---|
| journal des ventes (factures validées) | `VEN` | journal des ventes |
| journal de banque ou de caisse (paiements validés) | `REC` | journal des règlements |

Points à retenir : un export par journal et par période ; une période n'est
importée qu'une fois dans Cegid Loop (sinon, écritures en double) ; ordre
d'import conseillé : clients et articles, puis factures, puis paiements une fois
les factures validées ; le compte 411 arrive avec l'auxiliaire `ERP`, le tiers
dans LIBELLE et la pièce dans REFINTERNE (pour le journal de banque, la ou
les factures réglées). L'appli ne se connecte pas à Cegid
Loop : elle n'y lit et n'y écrit rien, le fichier du grand livre fait le lien.
Le format d'import de Cegid Loop qui reprend ces colonnes se met en place une
fois, avec votre comptable.

## Assistant IA

L'**Assistant** est une barre de saisie en bas de chaque onglet. Elle se
déplie en feuille au-dessus d'elle quand vous envoyez une demande, cliquez un
mode, appuyez sur `Ctrl+J` ou sur **Assistant** dans le menu. Trois modes,
choisis à droite de la barre (le dernier est retenu) : **Discussion**,
**Aide** et **Rapprochement**. En Aide, Entrée cherche le texte dans le guide.
Dans `Ctrl+K` : « Aide » et « Rapprocher des paiements ».

### Discussion

Une discussion avec l'IA (Open WebUI), qui a deux rôles :

- **Expliquer le logiciel** : ce que fait chaque onglet, le circuit
  Dokos → Excel → Cegid Loop, les étapes d'un import ou d'un export, d'après
  ce guide. Les suggestions « Comprendre » de l'accueil en donnent des exemples.
- **Pré-remplir un formulaire** : devis, commande ou facture (Ventes), liste à
  exporter (Export), cas d'import (Import), grand livre (journal, période,
  `VEN` ou `REC`) et nouvel article (code, libellé, groupe, unité).

1. Écrivez ce que vous voulez faire (« faire un devis », « le grand livre des
   ventes d'octobre », « créer l'article Atelier poterie »…), ou cliquez une
   suggestion. **Entrée** envoie, **Maj + Entrée** va à la ligne.
2. L'assistant pose une question si la demande est floue (devis ou facture ?
   quel client ? quelles dates ?), indique l'onglet où la faire et explique la
   procédure étape par étape.
3. Quand il a l'essentiel, il propose un bouton : **Pré-remplir dans …**,
   **Pré-remplir le grand livre**, **Pré-remplir le nouvel article** ou
   **Ouvrir l'import**. L'onglet s'ouvre et son formulaire se remplit. Les
   clients, articles, journaux, groupes et unités sont recherchés dans Dokos ;
   introuvable ou ambigu → la remarque s'affiche et vous choisissez dans la
   liste. Il ne remplit jamais de prix.
4. Relisez le formulaire, puis créez vous-même : l'assistant ne crée et ne
   valide rien (un article pré-rempli est créé **désactivé**, par vous).

Il peut aussi **chercher un client ou un article** dans Dokos (« le téléphone
de la mairie de Crest », « avez-vous une salle de réunion ? ») : les fiches
trouvées s'affichent avec toutes leurs informations, un lien vers Dokos et un
bouton **Utiliser dans Ventes** (client) ou **Ajouter à une vente** (article).
Le stock n'est pas affiché.

**+** recommence une discussion ; la flèche vers le bas, Échap, le bouton
**Assistant** du menu ou `Ctrl+J` replient la feuille. Les messages partent vers votre serveur Open WebUI ;
si l'assistant est désactivé dans Réglages, la Discussion le signale et propose
l'Aide, qui fonctionne sans IA.

### Aide

Ce guide, consultable dans le panneau sans connexion ni IA : une section par
partie, à déplier, et un champ de recherche (accents et majuscules ignorés).
Une section qui parle d'un onglet a un bouton pour l'ouvrir ; **Demander à
l'assistant** envoie la recherche à la Discussion.

## Rapprochement des paiements

Dans le panneau **Assistant › Rapprochement**. Il prépare un **fichier
d'import Paiements** à partir du grand livre de la comptabilité et du suivi
de scolarité, pour **toutes les factures à régler** de Dokos : vous le
relisez, puis l'importez dans **Import › Paiements**. Rien n'est enregistré
dans Dokos à cette étape.

1. **Grand livre de la comptabilité** (obligatoire) : l'export du grand livre
   du compte des virements (CSV, en Windows-1252 accepté, ou tableur :
   Compte, Journal, Date, Pièce, Libellé, Référence, Débit, Crédit). Ses
   virements de la banque (journal BQ…, au crédit) sont les lignes à
   rapprocher ; ses écritures du journal REC (au débit) sont les règlements
   déjà passés en comptabilité.
2. **Suivi de scolarité** (obligatoire) : le tableau tenu à la main, une ligne
   par famille (enfants, parents, puis pour chaque mois le montant et la date
   de réception). La colonne **Frais scolarité** donne la part mensuelle de
   chaque parent (« 118/2 » quand ils partagent). Il tranche : quel parent
   paie quoi, quel mois un virement règle, virement commun à deux parents. Il
   n'a pas besoin d'être à jour : un virement postérieur à la dernière date
   notée n'est pas une anomalie.
3. **Extrait du compte client ERP** (facultatif) : l'extrait de compte du
   client ERP (compte 411) imprimé depuis Cegid Loop, en PDF tel quel ou en
   tableur (Date, Jal, Libellé, Réf., Débit, Crédit, Solde progressif). Il
   sert au **contrôle du reste à payer** : pour chaque client du compte, ses
   règlements (REC, OD…) soldent ses factures de la plus ancienne à la plus
   récente, et ce qui reste dû est comparé au reste dû de ses factures dans
   Dokos, au total puis facture par facture (même date, même reste). Le PDF
   coupe la référence de la facture (« ACC-SINV-2026-01 ») : les factures
   sont reconnues par le nom du client, la date et le montant ; un libellé
   partiel (« VESPER » d'une OD) rejoint le client complet. Constats, du plus
   grave au moins grave : **reste à payer différent**, **dû en comptabilité,
   soldé dans Dokos**, **dû dans Dokos, soldé en comptabilité**, **même
   reste, factures différentes**, puis **dû dans Dokos, absent du compte
   ERP** (client sans écriture sur ce compte : ses factures peuvent être
   passées sur un autre compte 411). Les factures de Dokos postérieures à la
   dernière écriture de l'extrait ne sont pas encore en comptabilité : elles
   ne sont pas contrôlées. Rien n'est corrigé : les constats sont dans le
   panneau et l'onglet « Contrôle compte client » du fichier.
4. **Mode de paiement** : celui des paiements créés (« Virement » par défaut).
   Le mois réglé est le plus récent qui compte au moins trois factures (de
   vieux restes plus nombreux ne l'emportent pas sur le mois en cours).
5. **Préparer le fichier d'import**. Les étapes s'affichent au fur et à
   mesure, avec le temps écoulé ; les corrections de l'IA ont leur barre
   (« facture n sur N ») et peuvent prendre quelques minutes : vous pouvez
   aller dans les autres onglets en attendant.

Le rapprochement suit des **règles fixes**, sans IA :

- les **règlements déjà passés en comptabilité** : dans le grand livre du
  compte de virements, les écritures au débit du journal **REC** (« Clarisse
  DELATOUR, ACC-SINV-…, 142,00 ») règlent des factures avec une partie d'un
  virement. Chacune est rattachée au virement qu'elle utilise : par le
  paiement de Dokos correspondant (même client, même montant, à 7 jours près),
  sinon par le nom dans le libellé du virement (à 7 jours près), sinon par une
  somme exacte de règlements du même jour (« Peretti 65 + Delobel 59 » pour
  « PERETTI 124 »). Le virement n'est plus proposé que pour son reste, et un
  paiement de Dokos n'est jamais compté deux fois. Ces lignes ont le statut
  « règlement comptabilisé » ; un règlement sans virement trouvé est à
  vérifier, et une facture réglée en comptabilité sans paiement dans Dokos est
  écartée du rapprochement (avertissement). La colonne Référence du grand
  livre donne le numéro complet de la facture ;
- d'abord, les **paiements déjà enregistrés dans Dokos** (brouillons et
  validés) : un paiement dont la référence cite le journal et la pièce du
  grand livre (« BQ3 495 … », comme les fichiers préparés ici) utilise cette
  ligne, et aucune autre si cette pièce n'y est pas ; sans pièce citée, la
  ligne au libellé semblable à quelques jours près. Ce qu'ils utilisent n'est
  plus proposé : vous pouvez donc rapprocher un grand livre de
  plusieurs mois sans qu'un virement déjà importé ne règle une seconde facture.
  Une ligne en partie utilisée (un virement pour plusieurs mois) ne sert plus
  que pour son reste ;
- avec le suivi : chaque virement est rattaché à une famille (nom d'un parent,
  libellés tronqués compris, ou prénom d'un enfant), puis aux montants notés
  dans le suivi à la même date (ou à quelques jours près ; si un virement du
  jour manque, parent par parent) ; le montant du mois choisi va au parent
  concerné. Si le suivi attribue le virement à un mois déjà réglé (mois
  décalé), il va à la facture ouverte de la famille du même montant, sinon à
  la plus ancienne du parent noté, à vérifier. Un mois noté dont le virement
  est déjà enregistré dans Dokos est considéré comme expliqué ;
- un virement de la famille que le suivi n'explique pas (le plus souvent parce
  qu'il est arrivé après la dernière date notée) peut venir de **l'un ou
  l'autre parent** : il est réparti sur les factures à régler des deux
  parents. La répartition dont la somme tombe juste passe d'abord, pour tous
  les virements de la famille avant le reste (factures du payeur, puis le
  moins de factures, puis les plus anciennes) : « SAUZIER
  134 € » règle les 69 € de M. Sauzier et les 65 € de Mme Imbert. Sinon, les
  factures les plus anciennes d'abord, dans la limite du virement (le reste
  est signalé comme une avance possible). C'est **sûr** si le payeur règle au
  moins une de ses propres factures et que la somme tombe juste ; un virement
  qui ne règle que les factures de l'autre parent reste à vérifier, sauf si
  ce payeur l'a déjà réglé deux fois dans Dokos. Un virement dont la famille
  est reconnue ne règle jamais la facture d'une autre famille, même avec un
  prénom commun ;
- sans suivi, ou pour ce que le suivi n'explique pas : nom du client dans le
  libellé et montant égal au reste dû (ou somme exacte de plusieurs factures).
  Un **payeur connu** compte comme le nom : quand le libellé (« FRAIS DE
  SCOLARITE ANTIA ») a déjà réglé ce client dans Dokos, le rapprochement est
  sûr à partir de deux fois, à vérifier après une seule. Un seul mot du nom ne
  suffit pas s'il appartient au libellé d'un autre client (« Nicolas » quand le
  libellé est « NICOLAS CHARTIER »). Un montant différent solde d'abord une
  facture plus ancienne (jusqu'à 4 mois) plutôt que de laisser un acompte ;
- enfin, **un virement règle la facture la plus ancienne** : les règles
  ci-dessus disent quel client paie et combien ; ce que ses virements lui
  versent règle ses factures de la plus ancienne à la plus récente, les
  virements pris dans l'ordre des dates (lettrage à l'ancienneté). « DUCHIER
  67 € » solde le reste de 10 € de septembre et verse 57 € sur novembre, qui
  reste dû pour 10 € ; deux virements de 91 € règlent septembre puis novembre,
  dans l'ordre. Quand la facture change, la ligne le note (« lettré à
  l'ancienneté »). Le lettrage est refait après les corrections de l'IA. La
  part d'un virement qui reste sans facture (un mois noté dont la facture
  n'existe pas encore, une avance) est signalée et la ligne est à vérifier.

Chaque ligne du relevé reçoit un état : **rapproché**, **à vérifier** (avec la
raison), **non rapproché**, **autre mois** (réglé, mais pour un autre mois que
celui choisi), **ignoré** (débits) ou **déjà dans Dokos** (paiements déjà
enregistrés : lesquels, dans l'explication). Un paiement encore en
**brouillon** qui utilise une ligne est signalé : validez-le ou supprimez-le
dans Dokos.

Le fichier, enregistré dans `Documents\Dokos\rapprochements`, est le modèle
**Paiements** habituel avec l'onglet **Données** rempli : une ligne par
facture réglée (facture, date du virement, montant, mode, référence =
journal, pièce et libellé du relevé). Les lignes **à vérifier** sont en
**orange**, avec une note qui dit pourquoi ; décochez « Mettre aussi dans le
fichier les lignes à vérifier » pour ne garder que les lignes sûres. La feuille
**Rapprochement** reprend chaque ligne du relevé avec son état, puis chaque
facture avec ce qui lui est affecté.

Le panneau résume le résultat et liste les factures à regarder (à vérifier,
réglées en partie, sans paiement). **Ouvrir le fichier** pour le relire ;
**Importer ce fichier** ouvre Import › Paiements avec le fichier chargé et
analysé : la création reste à lancer, tout ou rien.

**Corrections de l'IA** (case facultative, assistant actif) : pour chaque
facture à vérifier, puis chaque facture sans paiement qu'un virement lié
encore disponible pourrait régler (30 au plus), l'IA reçoit son dossier
(proposition du logiciel, suivi de la famille avec la part de chaque parent,
virements reçus avec ce qui en est déjà enregistré dans Dokos et les payeurs
connus) et dit quel virement règle la facture, et pour combien. Son avis
**remplace la proposition** dans le fichier s'il passe des contrôles : la
pièce existe, n'est pas déjà dans Dokos, est liée au client ou à sa famille,
le montant ne dépasse ni le reste dû ni ce qui reste disponible sur la pièce.
Sinon, il s'affiche à côté avec la raison du refus. Pendant ce traitement,
le bouton **Arrêter l'IA** demande l'arrêt : les corrections déjà faites sont
gardées, le fichier est préparé, et l'avertissement l'indique. L'arrêt prend
effet après la réponse en cours (une réponse peut prendre quelques minutes). Une IA lente ou en
erreur ne coûte que la facture en cours ; après deux échecs de suite, les
corrections s'arrêtent, et l'avertissement figure aussi dans le fichier. Les lignes changées par
l'IA sont en **violet** (onglets Données et Rapprochement, colonne « Origine »
= IA) et restent **à vérifier**.

## En cas de problème

- Une alerte rouge propose **Réessayer** (Dokos injoignable) ou **Ouvrir
  Réglages** (clé refusée, droit manquant, réglage à revoir).
- **Réglages › Diagnostic › Préparer le diagnostic**, puis **Copier** : versions,
  réglages sans secret et dernières lignes du journal, à coller dans votre
  demande d'aide. Les journaux sont dans `%APPDATA%\dokos-cli-asso\logs` (30 jours).
- Ce que l'outil a créé est noté dans `Documents\Dokos\journal-actions.csv`.
