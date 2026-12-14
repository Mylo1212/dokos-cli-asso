// Onglet Tutoriel : pourquoi tout passe par Excel entre Dokos et Cegid Loop.
// Excel au centre (on prépare dans un tableau, Dokos Asso vérifie et
// transmet), le circuit du mois entre Cegid Loop et Dokos (rapprochement
// bancaire, factures, virements du 471 au 5114, rapprochement des paiements,
// grand livre, lettrage), un avant/après, puis un exemple suivi de bout en
// bout : le modèle Factures rempli, et les lignes du grand livre qu'il donne
// une fois les factures validées. Rien n'est lu dans Dokos : les exemples
// sont fixes.

import { bouton, h, tableau } from "./dom";
import { ouvrirOnglet, signaler } from "./etat";
import { icone, type NomIcone } from "./icones";
import type { DemandeImport } from "./import";

type Teinte = "dokos" | "excel" | "cegid";

const gras = (texte: string) => h("strong", {}, texte);

/** Pastille colorée qui porte un pictogramme. */
function vignette(nom: NomIcone, teinte: Teinte, grande = false): HTMLElement {
  return h("span", { class: `vignette ${teinte}${grande ? " grande" : ""}`, "aria-hidden": "true" }, icone(nom));
}

// --- Excel au centre ---

function acteur(nom: NomIcone, teinte: Teinte, titre: string, detail: string, central = false): HTMLElement {
  return h(
    "div",
    { class: `hero-acteur ${teinte}${central ? " central" : ""}` },
    vignette(nom, teinte, central),
    h("strong", {}, titre),
    h("span", {}, detail),
  );
}

function liaison(...fleches: { sens: "gauche" | "droite"; titre: string; detail: string }[]): HTMLElement {
  return h(
    "div",
    { class: "hero-liaison" },
    ...fleches.map((f) =>
      h(
        "div",
        { class: `hero-fleche ${f.sens}` },
        h("span", { class: "trait", "aria-hidden": "true" }, icone("fleche")),
        h("strong", {}, f.titre),
        h("span", {}, f.detail),
      ),
    ),
  );
}

function hero(): HTMLElement {
  return h(
    "div",
    { class: "tuto-hero" },
    h(
      "div",
      { class: "hero-schema" },
      acteur("base", "dokos", "Dokos", "ventes, clients, paiements"),
      liaison(
        { sens: "gauche", titre: "Import", detail: "vos lignes deviennent des documents" },
        { sens: "droite", titre: "Export", detail: "les écritures sortent en tableau" },
      ),
      acteur("tableau", "excel", "Excel", "le format que tout le monde sait remplir, relire et transmettre", true),
      liaison({ sens: "droite", titre: "Import", detail: "le fichier est déjà au bon format" }),
      acteur("livre", "cegid", "Cegid Loop", "la comptabilité"),
    ),
    h(
      "p",
      { class: "hero-message" },
      "On prépare dans un tableau, ",
      gras("Dokos Asso vérifie et transmet"),
      ". Dokos et Cegid Loop ne se parlent pas directement : Excel fait le lien, dans les deux sens.",
    ),
  );
}

// --- Le circuit du mois ---

/** Un bout de consigne : du texte, ou un chemin de menus (« A › B › C »). */
type Morceau = string | { chemin: string[] };

interface EtapeCircuit {
  outil: "Cegid Loop" | "Dokos Asso";
  icone: NomIcone;
  titre: string;
  texte: string;
  /** Comment faire, concrètement : une consigne par puce. */
  procedure: Morceau[][];
  action?: { libelle: string; faire: () => void };
}

const NEXTCLOUD_VENTES = ["RAF ASSO", "1 COMPTABILITE", "7 PRODUITS", "1 VENTES", "2026"];

const CIRCUIT: EtapeCircuit[] = [
  {
    outil: "Cegid Loop",
    icone: "valider",
    titre: "Rapprochement bancaire",
    texte:
      "Chaque mois, rapprochez le relevé de banque dans Cegid Loop : vous êtes sûr que tous les virements reçus sont présents.",
    procedure: [
      [
        "Téléchargez l'extrait de compte Crédit Mutuel : ",
        { chemin: ["Services", "Documents et contrats", "Extrait de compte"] },
        ".",
      ],
      [
        "Dans Cegid Loop : ",
        { chemin: ["Comptabilité", "État", "Balance", "Générale"] },
        ", compte de 5123 à 5123, date de fin = date de fin de l'extrait de compte.",
      ],
    ],
  },
  {
    outil: "Dokos Asso",
    icone: "import",
    titre: "Import des factures",
    texte:
      "Les factures du mois entrent dans Dokos par l'import Factures : un modèle rempli, vérifié ligne par ligne, créé en brouillon, puis validé dans Dokos.",
    procedure: [
      ["Importez les factures du mois dans Dokos avec Dokos Asso."],
      [
        "Modèle d'import sur Nextcloud : ",
        { chemin: [...NEXTCLOUD_VENTES, "Import dokos MM_AAAA.xlsx"] },
        " (MM_AAAA : mois et année des factures).",
      ],
    ],
    action: {
      libelle: "Import › Factures",
      faire: () => {
        ouvrirOnglet("import");
        signaler<DemandeImport>("dokos:importer", { cas: "factures" });
      },
    },
  },
  {
    outil: "Cegid Loop",
    icone: "archive",
    titre: "Virements : du compte d'attente 471 au 5114",
    texte:
      "Dans Cegid Loop, les virements des parents tombent par défaut dans le compte d'attente 471. On les regroupe sur le 5114, le temps de savoir quelle facture chacun règle.",
    procedure: [
      ["Réaffectez chaque virement des parents du 471 au 5114, ou créez une règle pour que ce soit automatique."],
    ],
  },
  {
    outil: "Dokos Asso",
    icone: "assistant",
    titre: "Rapprochement des paiements",
    texte:
      "L'assistant rapproche l'extrait du compte 5114 des factures (avec le suivi de scolarité si besoin) et génère le fichier d'import Paiements. Quand il n'est pas sûr, la ligne est en orange : vous la corrigez à la main avant d'importer.",
    procedure: [
      [
        "Extrayez le grand livre du compte 5114. Sur Cegid Loop : ",
        { chemin: ["Comptabilité", "Exports", "Grand livre général"] },
        ", compte de 5114 à 5114.",
      ],
      [
        "Récupérez le « Suivi scolarité » d'Elise sur Nextcloud : ",
        { chemin: [...NEXTCLOUD_VENTES, "Suivi Scolarité 2026 2027.ods"] },
        " (ou une version plus à jour).",
      ],
      [
        "Facultatif, pour une comparaison automatique avec Dokos : le compte client ERP. ",
        { chemin: ["Comptabilité", "Clients", "ERP"] },
        ", puis Imprimer en PDF (en haut à droite).",
      ],
    ],
    action: { libelle: "Ouvrir le rapprochement", faire: () => signaler<string>("dokos:assistant", "rapprochement") },
  },
  {
    outil: "Dokos Asso",
    icone: "livre",
    titre: "Export du grand livre",
    texte:
      "Factures et paiements validés dans Dokos sortent dans le grand livre, au format d'import : ils entrent dans Cegid Loop sans ressaisie.",
    procedure: [
      ["Dans Dokos Asso : onglet Export (factures de vente, règlements et dons)."],
      ["Import sur Cegid Loop : ", { chemin: ["Comptabilité", "Imports", "Écritures", "Personnalisées"] }, "."],
    ],
    action: {
      libelle: "Exporter le grand livre",
      faire: () => {
        ouvrirOnglet("export");
        signaler("dokos:grand-livre", null);
      },
    },
  },
  {
    outil: "Cegid Loop",
    icone: "bouclier",
    titre: "Lettrage par les références",
    texte:
      "Les comptes clients sont lettrés grâce aux références des paiements : chaque facture retrouve son virement. C'est la vérification ultime.",
    procedure: [
      [
        "Lettrez d'abord le 5114 : ",
        { chemin: ["Comptabilité", "Consultation des comptes généraux", "5114"] },
        ", sélectionnez les écritures puis lettrez.",
      ],
      [
        "Puis lettrez le 411 ERP par les références : ",
        { chemin: ["Comptabilité", "Clients", "ERP", "Compte"] },
        " (au milieu en haut), lettrer par référence.",
      ],
    ],
  },
];

function circuit(): HTMLElement {
  return h(
    "ol",
    { class: "circuit" },
    ...CIRCUIT.map((e, i) => {
      const teinte: Teinte = e.outil === "Cegid Loop" ? "cegid" : "excel";
      const classes = [
        "circuit-etape",
        teinte,
        i === CIRCUIT.length - 1 ? "ultime" : "",
        e.action ? "cliquable" : "",
      ].filter(Boolean);
      const etape = h(
        "li",
        { class: classes.join(" "), title: e.action ? `Ouvrir : ${e.action.libelle}` : undefined },
        h(
          "div",
          { class: "circuit-entete" },
          h("span", { class: "exemple-numero" }, String(i + 1)),
          vignette(e.icone, teinte),
          h("span", { class: "circuit-outil" }, e.outil),
        ),
        h("h3", {}, e.titre),
        h("p", {}, e.texte),
        h(
          "ul",
          { class: "circuit-procedure" },
          ...e.procedure.map((consigne) =>
            h(
              "li",
              {},
              ...consigne.map((m) =>
                typeof m === "string" ? m : h("span", { class: "parcours" }, m.chemin.join(" › ")),
              ),
            ),
          ),
        ),
        e.action ? h("div", { class: "actions" }, bouton(e.action.libelle, "discret", e.action.faire)) : null,
      );
      // Une étape faite dans Dokos Asso se clique en entier : elle mène au
      // bon endroit, comme son bouton (le seul accessible au clavier). Un
      // clic qui termine une sélection (copier un chemin) ne déclenche rien.
      const action = e.action;
      if (action) {
        etape.addEventListener("click", (ev) => {
          if ((ev.target as HTMLElement).closest("button")) return;
          if (window.getSelection()?.toString()) return;
          action.faire();
        });
      }
      return etape;
    }),
  );
}

// --- Avant / après ---

function comparaison(): HTMLElement {
  const sans = (texte: string) => h("span", { class: "sans" }, texte);
  const avec = (texte: string) => h("span", { class: "avec" }, texte);
  return h(
    "div",
    { class: "carte sans-rembourrage" },
    tableau(
      ["Pour…", "Sans Excel", "Avec Excel et Dokos Asso"],
      [
        [
          gras("Facturer un mois de prestations"),
          sans("Un formulaire par facture dans Dokos, client et articles cherchés à chaque fois"),
          avec("Un tableau rempli, un import : toutes les factures en brouillon"),
        ],
        [
          gras("Enregistrer les paiements reçus"),
          sans("Chaque paiement créé depuis sa facture, un par un"),
          avec("Une ligne par facture réglée, un import"),
        ],
        [
          gras("Passer en comptabilité"),
          sans("Exporter le rapport, passer la macro, remettre en forme, puis importer"),
          avec("Un clic : le fichier est prêt pour Cegid Loop"),
        ],
      ],
      "comparaison",
    ),
  );
}

// --- Exemple de bout en bout ---

/** Mini-feuille de calcul : lettres de colonnes, numéros de lignes, en-têtes en ligne 1. */
function feuille(
  onglet: string,
  entetes: string[],
  lignes: { cellules: string[]; groupe?: 1 | 2 }[],
  options: { listes?: number[]; nombres?: number[] } = {},
): HTMLElement {
  const lettres = entetes.map((_, i) => String.fromCharCode(65 + i));
  const classe = (i: number) =>
    [options.listes?.includes(i) ? "a-liste" : "", options.nombres?.includes(i) ? "nombre" : ""]
      .filter(Boolean)
      .join(" ") || undefined;
  return h(
    "div",
    { class: "feuille" },
    h(
      "div",
      { class: "feuille-defilement" },
      h(
        "table",
        {},
        h("thead", {}, h("tr", {}, h("th", { class: "coin" }), ...lettres.map((l) => h("th", {}, l)))),
        h(
          "tbody",
          {},
          h("tr", { class: "entetes" }, h("th", {}, "1"), ...entetes.map((e, i) => h("td", { class: classe(i) }, e))),
          ...lignes.map((l, n) =>
            h(
              "tr",
              { class: l.groupe ? `groupe-${l.groupe}` : undefined },
              h("th", {}, String(n + 2)),
              ...l.cellules.map((c, i) => h("td", { class: classe(i) }, c)),
            ),
          ),
        ),
      ),
    ),
    h("div", { class: "feuille-onglets" }, h("span", { class: "actif" }, onglet)),
  );
}

function etapeExemple(
  numero: number,
  teinte: Teinte,
  titre: string,
  action: HTMLElement | null,
  ...contenu: Node[]
): HTMLElement {
  return h(
    "div",
    { class: `exemple-etape ${teinte}` },
    h(
      "div",
      { class: "exemple-titre" },
      h("span", { class: "exemple-numero" }, String(numero)),
      h("h3", {}, titre),
      action,
    ),
    ...contenu,
  );
}

function passage(texte: string): HTMLElement {
  return h(
    "div",
    { class: "exemple-passage" },
    h("span", { class: "trait", "aria-hidden": "true" }, icone("fleche")),
    h("span", {}, texte),
  );
}

function exemple(): HTMLElement {
  const factures = feuille(
    "Données",
    ["Client", "Date de facture", "Article", "Quantité", "Prix unitaire HT"],
    [
      { cellules: ["Mairie de Crest", "31/10/2026", "REPAS", "25", "6,00"], groupe: 1 },
      { cellules: ["Mairie de Crest", "31/10/2026", "GOUTER", "25", "2,50"], groupe: 1 },
      { cellules: ["Collège de Crest", "31/10/2026", "REPAS", "40", "6,00"], groupe: 2 },
    ],
    { listes: [0, 2], nombres: [3, 4] },
  );
  const grandLivre = feuille(
    "Grand livre",
    ["DATE", "JOURNAL", "GENERAL", "AUXILIAIRE", "DEBIT", "CREDIT", "LIBELLE", "REFINTERNE"],
    [
      {
        cellules: ["31/10/2026", "VEN", "411", "ERP", "212,50", "0", "Mairie de Crest", "ACC-SINV-2026-00012"],
        groupe: 1,
      },
      { cellules: ["31/10/2026", "VEN", "706", "", "0", "212,50", "", "ACC-SINV-2026-00012"], groupe: 1 },
      {
        cellules: ["31/10/2026", "VEN", "411", "ERP", "240,00", "0", "Collège de Crest", "ACC-SINV-2026-00013"],
        groupe: 2,
      },
      { cellules: ["31/10/2026", "VEN", "706", "", "0", "240,00", "", "ACC-SINV-2026-00013"], groupe: 2 },
    ],
    { nombres: [4, 5] },
  );

  return h(
    "div",
    { class: "exemple" },
    etapeExemple(
      1,
      "excel",
      "Vous remplissez le modèle « Factures »",
      bouton("Ouvrir Import", "discret", () => ouvrirOnglet("import")),
      factures,
      h(
        "p",
        { class: "note" },
        h("span", { class: "legende-liste" }, "▾"),
        " liste déroulante tirée de votre Dokos. Les lignes qui se suivent avec le même client et la même date forment ",
        gras("une seule facture"),
        " : ici, 3 lignes donnent 2 factures (une par couleur).",
      ),
    ),
    passage("Dokos Asso vérifie chaque ligne, puis crée les 2 factures en brouillon dans Dokos"),
    etapeExemple(
      2,
      "dokos",
      "Vous relisez et validez les factures dans Dokos",
      bouton("Ouvrir Mes brouillons", "discret", () => ouvrirOnglet("suivi", "suivi-brouillons")),
      h(
        "p",
        { class: "sans-marge" },
        "C'est la validation qui crée les écritures comptables. Un brouillon n'apparaît jamais dans le grand livre.",
      ),
    ),
    passage("En fin de mois : Export › Grand livre, journal des ventes, période d'octobre"),
    etapeExemple(
      3,
      "excel",
      "Dokos Asso écrit le fichier pour Cegid Loop",
      bouton("Ouvrir le grand livre", "discret", () => {
        ouvrirOnglet("export");
        signaler("dokos:grand-livre", null);
      }),
      grandLivre,
      h(
        "p",
        { class: "note" },
        "Les mêmes factures, devenues écritures : le client au débit du 411 (auxiliaire ERP), la vente au crédit. Exemple simplifié, sans TVA ; les comptes sont ceux de votre Dokos.",
      ),
    ),
    passage("Vous importez ce fichier dans Cegid Loop"),
    etapeExemple(
      4,
      "cegid",
      "Les écritures arrivent dans le journal VEN de Cegid Loop",
      null,
      h(
        "p",
        { class: "sans-marge" },
        "Les paiements suivent le même chemin : modèle « Paiements », validation dans Dokos, puis grand livre du journal de banque avec le journal ",
        gras("REC"),
        ".",
      ),
    ),
  );
}

// --- Détails pratiques ---

function details(): HTMLElement {
  return h(
    "details",
    { class: "carte tuto-details" },
    h("summary", {}, "Les détails pratiques"),
    h("h3", {}, "Quel journal pour quoi ?"),
    tableau(
      ["Exporté de Dokos", "Journal du fichier", "Dans Cegid Loop"],
      [
        ["Journal des ventes : factures validées", "VEN", "journal des ventes"],
        ["Journal de banque ou de caisse : paiements validés", "REC", "journal des règlements"],
      ],
    ),
    h("h3", {}, "À retenir"),
    h(
      "ul",
      { class: "tuto-liste" },
      h(
        "li",
        {},
        gras("Un export par journal et par période."),
        " Le journal du fichier est écrit sur toutes les lignes.",
      ),
      h(
        "li",
        {},
        gras("Une période n'est importée qu'une fois"),
        " dans Cegid Loop : réimporter le même fichier ferait des écritures en double.",
      ),
      h(
        "li",
        {},
        gras("Ordre des imports :"),
        " clients et articles, puis factures ; les paiements une fois les factures validées.",
      ),
      h(
        "li",
        {},
        gras("Contrôle :"),
        " après l'export, le total des débits égale celui des crédits. Une écriture écartée (compte sans numéro) se corrige dans Dokos avant de refaire l'export.",
      ),
      h(
        "li",
        {},
        gras("Première fois :"),
        " le format d'import de Cegid Loop qui reprend ces colonnes se met en place une fois, avec votre comptable, ainsi que l'auxiliaire ERP du compte 411.",
      ),
      h(
        "li",
        {},
        gras("Sens unique :"),
        " l'application ne se connecte pas à Cegid Loop, elle n'y lit et n'y écrit rien. Elle ne modifie rien dans Dokos à l'export.",
      ),
    ),
    h("h3", {}, "Les colonnes du grand livre"),
    tableau(
      ["Colonne", "Contenu"],
      [
        ["DATE", "date de comptabilisation (jj/mm/aaaa)"],
        ["JOURNAL", "VEN ou REC, au choix"],
        ["GENERAL", "numéro du compte (« 411 - Clients - SLA » → 411)"],
        ["AUXILIAIRE", "ERP sur tout compte 411… (411, 4110, 41100000…), vide ailleurs"],
        ["DEBIT, CREDIT", "montants ; comptes de tiers en valeurs nettes"],
        ["LIBELLE", "le tiers (client, fournisseur)"],
        ["REFINTERNE", "le numéro de la pièce dans Dokos ; journal de banque (BQ) : la ou les factures réglées"],
      ],
    ),
    h(
      "p",
      { class: "note" },
      "Fichier : ",
      h("span", { class: "chemin" }, "Documents\\Dokos\\exports\\grand-livre-<journal>-<du>-<au>.xlsx"),
      ". Écritures annulées et à-nouveaux exclus.",
    ),
    h(
      "div",
      { class: "actions" },
      bouton("Ouvrir Réglages", "discret", () => ouvrirOnglet("reglages")),
    ),
  );
}

export function creerTutoriel(panneau: HTMLElement): void {
  panneau.append(
    h("h1", {}, "Excel, le trait d'union entre Dokos et Cegid Loop"),
    h(
      "p",
      { class: "sous-titre" },
      "Pourquoi tout passe par des tableaux, et comment une facture va de votre tableau jusqu'à la comptabilité.",
    ),
    hero(),
    h("h2", { class: "titre-bloc" }, "Le circuit du mois"),
    circuit(),
    h("h2", { class: "titre-bloc" }, "Avant, après"),
    comparaison(),
    h("h2", { class: "titre-bloc" }, "Une facture de bout en bout"),
    exemple(),
    details(),
  );
}
