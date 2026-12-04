// Onglet Tutoriel : le circuit des données entre Dokos et Cegid Loop, en un
// schéma puis pas à pas. Import : fichier Excel → Dokos Asso → brouillons dans
// Dokos ; validation dans Dokos ; export : écritures de Dokos → grand livre au
// format d'import → Cegid Loop. Rien n'est lu ni écrit dans Cegid Loop par
// l'appli : le fichier Excel fait le lien.
//
// Le schéma est dessiné en SVG par le DOM (pas de HTML en chaîne), avec les
// couleurs du thème : il suit le mode clair ou sombre.

import { bouton, h, tableau } from "./dom";
import { ouvrirOnglet, signaler } from "./etat";

const SVG = "http://www.w3.org/2000/svg";

function s<K extends keyof SVGElementTagNameMap>(
  balise: K,
  attributs: Record<string, string | number> = {},
  ...enfants: (Node | string)[]
): SVGElementTagNameMap[K] {
  const element = document.createElementNS(SVG, balise);
  for (const [nom, valeur] of Object.entries(attributs)) element.setAttribute(nom, String(valeur));
  element.append(...enfants);
  return element;
}

// --- Géométrie du schéma (unités du viewBox) ---
const LARGEUR = 900;
const HAUTEUR = 460;
const COLONNE = 225;
const BOITE_L = 185;
const BOITE_H = 92;
/** Centre horizontal de chaque colonne. */
const X = [0, 1, 2, 3].map((i) => COLONNE * i + COLONNE / 2);
/** Haut des boîtes de l'import (ligne 1) et de l'export (ligne 2). */
const Y_IMPORT = 92;
const Y_EXPORT = 300;

type Acteur = "dokos" | "appli" | "excel" | "cegid";
const ACTEURS: { acteur: Acteur; titre: string; detail: string }[] = [
  { acteur: "dokos", titre: "Dokos", detail: "votre gestion" },
  { acteur: "appli", titre: "Dokos Asso", detail: "cette application" },
  { acteur: "excel", titre: "Fichier Excel", detail: "sur votre ordinateur" },
  { acteur: "cegid", titre: "Cegid Loop", detail: "la comptabilité" },
];

/** Boîte d'une étape : numéro, titre, deux lignes de détail. */
function boite(colonne: number, haut: number, acteur: Acteur, numero: number, lignes: [string, string, string]) {
  const cx = X[colonne]!;
  const gauche = cx - BOITE_L / 2;
  return s(
    "g",
    { class: `schema-boite ${acteur}` },
    s("rect", { x: gauche, y: haut, width: BOITE_L, height: BOITE_H, rx: 10 }),
    s("text", { x: cx, y: haut + 32, class: "schema-titre" }, lignes[0]),
    s("text", { x: cx, y: haut + 55, class: "schema-detail" }, lignes[1]),
    s("text", { x: cx, y: haut + 73, class: "schema-detail" }, lignes[2]),
    pastille(gauche + 2, haut + 2, numero),
  );
}

function pastille(cx: number, cy: number, numero: number) {
  return s(
    "g",
    { class: "schema-numero" },
    s("circle", { cx, cy, r: 11 }),
    s("text", { x: cx, y: cy + 4 }, String(numero)),
  );
}

function fleche(x1: number, y1: number, x2: number, y2: number) {
  return s("line", { x1, y1, x2, y2, class: "schema-fleche", "marker-end": "url(#schema-pointe)" });
}

/** Bande d'un circuit (import ou export), avec son intitulé. */
function bande(haut: number, intitule: string) {
  return s(
    "g",
    { class: "schema-bande" },
    s("rect", { x: 0, y: haut, width: LARGEUR, height: 150, rx: 12 }),
    s("text", { x: LARGEUR - 16, y: haut + 20 }, intitule),
  );
}

export function schemaCircuit(): SVGSVGElement {
  const bordDroit = (c: number) => X[c]! + BOITE_L / 2;
  const bordGauche = (c: number) => X[c]! - BOITE_L / 2;
  const milieuImport = Y_IMPORT + BOITE_H / 2;
  const milieuExport = Y_EXPORT + BOITE_H / 2;
  const marge = 3;

  return s(
    "svg",
    {
      viewBox: `0 0 ${LARGEUR} ${HAUTEUR}`,
      class: "schema",
      role: "img",
      "aria-labelledby": "schema-titre schema-description",
    },
    s("title", { id: "schema-titre" }, "Circuit des données entre Dokos et Cegid Loop"),
    s(
      "desc",
      { id: "schema-description" },
      "Import : un modèle Excel rempli est analysé par Dokos Asso, qui crée des brouillons dans Dokos. " +
        "Vous validez ces brouillons dans Dokos, ce qui produit les écritures comptables. " +
        "Export : Dokos Asso lit les écritures d'un journal sur une période et écrit un fichier Excel au format " +
        "d'import (journal VEN ou REC), que vous importez dans Cegid Loop. Rien n'est lu dans Cegid Loop.",
    ),
    s(
      "defs",
      {},
      s(
        "marker",
        {
          id: "schema-pointe",
          viewBox: "0 0 10 10",
          refX: 9,
          refY: 5,
          markerWidth: 9,
          markerHeight: 9,
          markerUnits: "userSpaceOnUse",
          orient: "auto",
        },
        s("path", { d: "M0 0 10 5 0 10z", class: "schema-pointe" }),
      ),
    ),
    // En-têtes des colonnes
    ...ACTEURS.map((a, i) =>
      s(
        "g",
        { class: `schema-entete ${a.acteur}` },
        s("text", { x: X[i]!, y: 18, class: "schema-acteur" }, a.titre),
        s("text", { x: X[i]!, y: 36, class: "schema-detail" }, a.detail),
      ),
    ),
    bande(50, "IMPORT · du fichier Excel vers Dokos"),
    bande(258, "EXPORT · de Dokos vers Cegid Loop"),
    // Import : de droite à gauche
    boite(2, Y_IMPORT, "excel", 1, ["Modèle d'import", "téléchargé dans Import,", "rempli par vous"]),
    boite(1, Y_IMPORT, "appli", 2, ["Import", "analyse et contrôles,", "création tout ou rien"]),
    boite(0, Y_IMPORT, "dokos", 3, ["Brouillons", "factures, paiements,", "articles, clients"]),
    fleche(bordGauche(2) - marge, milieuImport, bordDroit(1) + marge, milieuImport),
    fleche(bordGauche(1) - marge, milieuImport, bordDroit(0) + marge, milieuImport),
    s(
      "g",
      { class: "schema-absent" },
      s("text", { x: X[3]!, y: milieuImport - 4 }, "Aucune donnée"),
      s("text", { x: X[3]!, y: milieuImport + 14 }, "n'est lue dans Cegid Loop"),
    ),
    // Validation dans Dokos, entre les deux circuits
    fleche(X[0]!, Y_IMPORT + BOITE_H + marge, X[0]!, Y_EXPORT - marge),
    s(
      "g",
      { class: "schema-validation" },
      s("rect", { x: X[0]! - 105, y: 213, width: 210, height: 32, rx: 16 }),
      s("text", { x: X[0]! + 14, y: 234 }, "Vous validez dans Dokos"),
      pastille(X[0]! - 88, 229, 4),
    ),
    // Export : de gauche à droite
    boite(0, Y_EXPORT, "dokos", 5, ["Écritures comptables", "des documents validés,", "par journal comptable"]),
    boite(1, Y_EXPORT, "appli", 6, ["Export › Grand livre", "journal Dokos, période,", "journal VEN ou REC"]),
    boite(2, Y_EXPORT, "excel", 7, ["grand-livre-….xlsx", "8 colonnes, de DATE", "à REFINTERNE"]),
    boite(3, Y_EXPORT, "cegid", 8, ["Import des écritures", "dans le journal VEN", "ou REC"]),
    fleche(bordDroit(0) + marge, milieuExport, bordGauche(1) - marge, milieuExport),
    fleche(bordDroit(1) + marge, milieuExport, bordGauche(2) - marge, milieuExport),
    fleche(bordDroit(2) + marge, milieuExport, bordGauche(3) - marge, milieuExport),
    // Légende
    s(
      "g",
      { class: "schema-legende" },
      fleche(16, 440, 56, 440),
      s("text", { x: 66, y: 444 }, "sens des données"),
      s("rect", { x: 220, y: 430, width: 34, height: 20, rx: 10, class: "schema-legende-validation" }),
      s("text", { x: 264, y: 444 }, "à faire vous-même dans Dokos : l'application ne valide jamais rien"),
    ),
  );
}

function etape(numero: number, titre: string, ...contenu: (Node | null)[]): HTMLElement {
  return h("div", { class: "carte" }, h("h2", {}, h("span", { class: "etape" }, String(numero)), titre), ...contenu);
}

function liste(...elements: (string | Node)[][]): HTMLOListElement {
  return h("ol", { class: "tuto-liste" }, ...elements.map((e) => h("li", {}, ...e)));
}

const gras = (texte: string) => h("strong", {}, texte);

export function creerTutoriel(panneau: HTMLElement): void {
  panneau.append(
    h(
      "div",
      { class: "entete-page" },
      h(
        "div",
        {},
        h("h1", {}, "Tutoriel"),
        h(
          "p",
          { class: "sous-titre" },
          "Le circuit des données entre Dokos et Cegid Loop : entrer des données dans Dokos, puis transmettre la comptabilité.",
        ),
      ),
    ),
    h("div", { class: "carte schema-carte" }, h("div", { class: "schema-cadre" }, schemaCircuit())),
    h(
      "div",
      { class: "carte" },
      h("h2", {}, "Quel journal pour quoi ?"),
      tableau(
        ["Ce que vous exportez de Dokos", "Journal du fichier", "Où cela arrive dans Cegid Loop"],
        [
          ["Le journal des ventes : factures validées", "VEN", "le journal des ventes (VEN)"],
          ["Le journal de banque ou de caisse : paiements validés", "REC", "le journal des règlements (REC)"],
        ],
      ),
      h(
        "p",
        { class: "note" },
        "Le journal du fichier est écrit sur toutes les lignes, quel que soit le journal lu dans Dokos : faites un export par journal et par période.",
      ),
    ),

    h("h2", { class: "titre-bloc" }, "Pas à pas"),
    etape(
      1,
      "Avant de commencer",
      liste(
        [
          "Dans ",
          gras("Réglages"),
          ", renseignez la clé du profil ",
          gras("Ventes"),
          " (import) et celle du profil ",
          gras("Comptabilité"),
          " (export du grand livre, en lecture seule).",
        ],
        [
          "Le compte clients ",
          gras("411"),
          " de Dokos arrive dans Cegid Loop avec l'auxiliaire ",
          gras("ERP"),
          " : vérifiez avec votre comptable qu'il existe dans Cegid Loop.",
        ],
      ),
      h(
        "div",
        { class: "actions" },
        bouton("Ouvrir Réglages", "discret", () => ouvrirOnglet("reglages")),
      ),
    ),
    etape(
      2,
      "Importer vos données dans Dokos",
      liste(
        ["Ouvrez ", gras("Import"), ", choisissez le cas d'usage et ", gras("téléchargez le modèle"), "."],
        [
          "Remplissez l'onglet « Données » à partir de la ligne 2. Les listes déroulantes viennent de votre Dokos : régénérez le modèle si Dokos a changé.",
        ],
        [
          gras("Choisir un fichier…"),
          " : chaque ligne est analysée (prête, à préciser, introuvable, invalide). Corrigez, puis ",
          gras("Créer dans Dokos"),
          ".",
        ],
      ),
      h(
        "p",
        { class: "note" },
        "Ordre conseillé : clients et articles d'abord, puis factures ; les paiements, une fois les factures validées (seules les factures validées avec un reste dû sont proposées).",
      ),
      h(
        "div",
        { class: "actions" },
        bouton("Ouvrir Import", "discret", () => ouvrirOnglet("import")),
      ),
    ),
    etape(
      3,
      "Valider dans Dokos",
      liste(
        [
          "Tout ce que l'appli crée est un ",
          gras("brouillon"),
          " : il n'a encore aucune écriture comptable, il n'apparaît donc pas dans le grand livre.",
        ],
        [
          "Relisez et validez chaque document dans Dokos (lien depuis ",
          gras("Suivi › Mes brouillons"),
          "). La validation crée les écritures comptables.",
        ],
      ),
      h(
        "div",
        { class: "actions" },
        bouton("Ouvrir Mes brouillons", "discret", () => ouvrirOnglet("suivi", "suivi-brouillons")),
      ),
    ),
    etape(
      4,
      "Exporter le grand livre",
      liste(
        ["Ouvrez ", gras("Export › Grand livre"), "."],
        ["Choisissez le ", gras("journal comptable de Dokos"), " (ventes, ou banque et caisse)."],
        ["Choisissez le ", gras("journal du fichier"), " : VEN pour les ventes, REC pour les règlements."],
        [
          "Indiquez la ",
          gras("période"),
          " (le mois précédent est proposé), puis ",
          gras("Créer le fichier Excel"),
          ".",
        ],
        [
          "Contrôlez le résultat : le total des débits doit égaler celui des crédits. Une écriture écartée (compte sans numéro) est à corriger dans Dokos avant de refaire l'export.",
        ],
      ),
      h(
        "div",
        { class: "actions" },
        bouton("Ouvrir le grand livre", "discret", () => {
          ouvrirOnglet("export");
          signaler("dokos:grand-livre", null);
        }),
      ),
    ),
    etape(
      5,
      "Importer le fichier dans Cegid Loop",
      h(
        "p",
        { class: "sans-marge" },
        "Le fichier est dans ",
        h("span", { class: "chemin" }, "Documents\\Dokos\\exports\\grand-livre-<journal>-<du>-<au>.xlsx"),
        ". Une ligne par écriture :",
      ),
      tableau(
        ["Colonne", "Contenu"],
        [
          ["DATE", "date de comptabilisation (jj/mm/aaaa)"],
          ["JOURNAL", "VEN ou REC, le même sur toutes les lignes"],
          ["GENERAL", "numéro du compte (« 411 - Clients - SLA » → 411)"],
          ["AUXILIAIRE", "ERP sur le compte 411, vide ailleurs"],
          ["DEBIT, CREDIT", "montants (0 si vide)"],
          ["LIBELLE", "le tiers (client, fournisseur)"],
          ["REFINTERNE", "le numéro de la pièce dans Dokos"],
        ],
      ),
      liste(
        [
          "Dans Cegid Loop, importez le fichier dans le journal indiqué par la colonne JOURNAL, avec un format d'import qui reprend ces colonnes (à mettre en place une fois, avec votre comptable).",
        ],
        [
          gras("Une période n'est importée qu'une fois"),
          " : réimporter le même fichier ferait des écritures en double dans Cegid Loop.",
        ],
      ),
    ),

    h("h2", { class: "titre-bloc" }, "Bon à savoir"),
    h(
      "div",
      { class: "carte" },
      h(
        "ul",
        { class: "tuto-liste" },
        h(
          "li",
          {},
          gras("Sens unique."),
          " L'appli ne se connecte pas à Cegid Loop : elle n'y lit et n'y écrit rien. Le fichier Excel du grand livre fait le lien.",
        ),
        h(
          "li",
          {},
          gras("Rien n'est modifié dans Dokos par l'export."),
          " Les écritures annulées et les à-nouveaux sont exclus ; les comptes de tiers (clients, fournisseurs) sont en valeurs nettes.",
        ),
        h(
          "li",
          {},
          gras("Les paiements se saisissent dans Dokos"),
          " (Import › Paiements, puis validation) : c'est ainsi qu'ils arrivent dans le journal REC.",
        ),
        h(
          "li",
          {},
          gras("Le détail par client reste dans Dokos."),
          " Dans Cegid Loop, tous les clients sont sur l'auxiliaire ERP ; le nom du tiers est dans LIBELLE et la pièce dans REFINTERNE.",
        ),
      ),
    ),
  );
}
