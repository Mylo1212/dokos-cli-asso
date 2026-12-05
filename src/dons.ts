// Onglet Dons : reçus fiscaux à valider et export des écritures de dons pour
// Cegid Loop. Lecture seule : la validation se fait dans Dokos (workflow
// « Approuver »), qui crée l'écriture du journal Dons_Adhesions.

import { api, type RecuVue, type RecusVue } from "./api";
import { alerte, bouton, h, lienDokos, montant, occupe, tableau } from "./dom";
import { ouvrirOnglet, signaler } from "./etat";
import type { ValeursGrandLivre } from "./grand-livre";
import { dateLisible, moisPrecedent, pluriel } from "./valeurs";

/** Journal comptable des dons dans Dokos, et journal écrit dans le fichier pour Cegid Loop. */
export const JOURNAL_DONS = "Dons_Adhesions";
export const JOURNAL_FICHIER_DONS = "REC";

/** Ouvre Export › Grand livre pré-rempli : journal des dons, mois précédent, REC. */
export function exporterEcrituresDons(): void {
  const periode = moisPrecedent(new Date());
  ouvrirOnglet("export");
  signaler<ValeursGrandLivre>("dokos:formulaire-grand-livre", {
    journal: JOURNAL_DONS,
    du: periode.du,
    au: periode.au,
    journalFichier: JOURNAL_FICHIER_DONS,
  });
}

const MARQUES: Record<RecuVue["etat"], [string, string]> = {
  pret: ["✓", "ok"],
  verifier_cegid: ["?", "alerte-etat"],
  a_verifier: ["?", "alerte-etat"],
  ne_pas_valider: ["✗", "ko"],
  rejete: ["·", ""],
};

function ligne(r: RecuVue): (string | Node)[] {
  const [marque, classe] = MARQUES[r.etat];
  return [
    h("span", { class: "etat-recu" }, h("span", { class: `marque-etat ${classe}` }, marque), " ", r.libelleEtat),
    h(
      "span",
      {},
      h("strong", {}, r.donateur || r.id),
      h("span", { class: "id" }, ` ${r.id}`),
      h("br"),
      h("span", { class: "note sans-marge" }, [r.genre, r.typeDonateur, r.etatWorkflow].filter(Boolean).join(" · ")),
    ),
    dateLisible(r.date),
    montant(r.montant, "EUR"),
    r.mode || "—",
    h("span", { class: "reference-recu" }, r.reference || "—"),
    h("ul", { class: "raisons-recu" }, ...r.raisons.map((x) => h("li", {}, x))),
    lienDokos(r.lien),
  ];
}

const ENTETES = ["État", "Donateur", "Date du don", "Montant", "Mode", "Référence", "À savoir", ""];

function afficher(v: RecusVue): (Node | string)[] {
  const aTraiter = v.recus.filter((r) => r.etat !== "rejete");
  const rejetes = v.recus.filter((r) => r.etat === "rejete");
  const compteurs = h(
    "div",
    { class: "puces" },
    h("span", { class: "puce compteur-ok" }, `${v.prets} prêt${v.prets > 1 ? "s" : ""} à valider`),
    h("span", { class: "puce compteur-attention" }, `${v.verifierCegid} à vérifier sur Cegid Loop`),
    h("span", { class: "puce compteur-attention" }, `${v.aVerifier} à vérifier`),
    h("span", { class: "puce compteur-erreur" }, `${v.nePasValider} à ne pas valider`),
  );
  const elements: (HTMLElement | null)[] = [
    aTraiter.length === 0
      ? alerte("succes", "Aucun reçu en attente de validation")
      : h(
          "p",
          { class: "sans-marge" },
          `${pluriel(aTraiter.length, "reçu")} en attente, ${montant(v.total, "EUR")} au total.`,
        ),
    aTraiter.length > 0 ? compteurs : null,
    ...v.avertissements.map((a) => h("p", { class: "reference" }, a)),
    aTraiter.length > 0 ? h("div", { class: "defilement" }, tableau(ENTETES, aTraiter.map(ligne), "recus")) : null,
    rejetes.length > 0
      ? h(
          "details",
          { class: "recus-rejetes" },
          h("summary", {}, `${pluriel(rejetes.length, "reçu rejeté", "reçus rejetés")} (non validés)`),
          h("div", { class: "defilement" }, tableau(ENTETES, rejetes.map(ligne), "recus")),
        )
      : null,
  ];
  return elements.filter((x): x is HTMLElement => x !== null);
}

export function initialiserDons(panneau: HTMLElement): void {
  const zone = h("div", { "aria-live": "polite" }, h("p", { class: "note sans-marge" }, "Lecture de Dokos…"));
  const actualiser = bouton("Actualiser", "discret", () => charger());

  async function charger() {
    const v = await occupe([actualiser], zone, () => api.recusFiscaux());
    if (v) zone.replaceChildren(...afficher(v));
  }

  panneau.append(
    h("h1", {}, "Dons"),
    h(
      "p",
      { class: "sous-titre" },
      "Reçus fiscaux à valider, et export des écritures de dons pour Cegid Loop. Lecture seule : la validation se fait dans Dokos.",
    ),
    h(
      "div",
      { class: "carte" },
      h("h2", {}, "Avant de valider"),
      h(
        "ul",
        { class: "tuto-liste" },
        h(
          "li",
          {},
          h("strong", {}, "HelloAsso et paiement en ligne : "),
          "la référence de transaction n'est remplie que si le paiement est allé jusqu'au bout. Référence présente : le reçu peut être validé ; absente : ne le validez pas.",
        ),
        h(
          "li",
          {},
          h("strong", {}, "Virement ou chèque : "),
          "vérifiez d'abord dans le rapprochement bancaire de Cegid Loop que le paiement est bien arrivé sur le compte.",
        ),
        h(
          "li",
          {},
          h("strong", {}, "Espèces, don en nature, abandon de frais, titres : "),
          "vérifiez la caisse ou le justificatif.",
        ),
        h(
          "li",
          {},
          h("strong", {}, "Valider : "),
          "« Ouvrir dans Dokos », puis l'action d'approbation du workflow. Dokos crée alors l'écriture du journal Dons_Adhesions ; un reçu validé ne se modifie plus (annuler puis modifier).",
        ),
      ),
    ),
    h(
      "div",
      { class: "carte" },
      h("div", { class: "titre-avec-action" }, h("h2", {}, "Reçus à valider"), actualiser),
      zone,
    ),
    h(
      "div",
      { class: "carte" },
      h("h2", {}, "Export pour Cegid Loop"),
      h(
        "p",
        { class: "note sans-marge" },
        `Les écritures des reçus validés sont dans le journal ${JOURNAL_DONS} de Dokos. Le grand livre s'ouvre pré-rempli : ce journal, le mois précédent, journal ${JOURNAL_FICHIER_DONS} dans le fichier. Ajustez la période puis créez le fichier.`,
      ),
      h("div", { class: "actions" }, bouton("Exporter les écritures de dons", "principal", exporterEcrituresDons)),
    ),
  );

  let charge = false;
  panneau.addEventListener("onglet-affiche", () => {
    if (charge) return;
    charge = true;
    void charger();
  });
}
