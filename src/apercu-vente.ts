// Aperçu du document de vente pendant la saisie, comme une feuille de papier :
// type, client, dates, lignes et total HT indicatif. Il ne montre que ce qui
// est saisi : le numéro, les taxes et les remises restent l'affaire de Dokos.
// Lecture seule, tout passe par textContent (dom.ts).

import type { TypeVente } from "./api";
import { h } from "./dom";
import { dateLisible, LIBELLES_VENTE, montant, nombreDepuisTexte, resumeVente } from "./valeurs";

export interface LigneApercu {
  libelle: string;
  code: string;
  quantite: string;
  prix: { prix: number; devise: string } | null;
  /** Prix saisi par l'utilisateur ; sinon, prix indicatif de Dokos. */
  saisi: boolean;
}

export interface EtatApercu {
  type: TypeVente;
  client: string | null;
  date: string;
  echeance: string;
  reference: string;
  lignes: LigneApercu[];
}

const TITRES: Record<TypeVente, string> = {
  devis: "Devis",
  commande: "Commande client",
  facture: "Facture",
};

export function creerApercu(): { racine: HTMLElement; maj: (etat: EtatApercu) => void } {
  const titre = h("div", { class: "apercu-type" });
  const client = h("div", { class: "apercu-valeur" });
  const libelleDates = h("div", { class: "apercu-libelle" });
  const dates = h("div", { class: "apercu-valeur nombre" });
  const reference = h("div", { class: "apercu-reference" });
  const corps = h("tbody");
  const total = h("span", { class: "nombre" });
  const renvoi = h("p", { class: "apercu-renvoi" }, "* prix indicatif de la liste de prix Dokos");

  const racine = h(
    "aside",
    { class: "apercu", "aria-label": "Aperçu du document" },
    h(
      "div",
      { class: "apercu-feuille" },
      h(
        "div",
        { class: "apercu-tete" },
        h("div", {}, titre, h("div", { class: "apercu-numero" }, "numéro attribué par Dokos")),
        h("span", { class: "etiquette attention" }, "Brouillon"),
      ),
      h(
        "div",
        { class: "apercu-parties" },
        h("div", {}, h("div", { class: "apercu-libelle" }, "Client"), client),
        h("div", {}, libelleDates, dates),
      ),
      reference,
      h(
        "table",
        { class: "apercu-lignes" },
        h("thead", {}, h("tr", {}, h("th", {}, "Désignation"), h("th", {}, "Qté"), h("th", {}, "Montant HT"))),
        corps,
      ),
      h(
        "div",
        { class: "apercu-totaux" },
        h("div", {}, h("span", {}, "Taxes"), h("span", {}, "calculées par Dokos")),
        h("div", { class: "apercu-total" }, h("span", {}, "Total HT estimé"), total),
        renvoi,
      ),
    ),
  );

  function maj(etat: EtatApercu) {
    const type = LIBELLES_VENTE[etat.type];
    titre.textContent = TITRES[etat.type];
    client.textContent = etat.client ?? "Client à choisir";
    client.classList.toggle("a-remplir", etat.client === null);
    libelleDates.textContent = type.echeance ? `${type.date} · ${type.echeance}` : type.date;
    const morceaux = [etat.date, type.echeance ? etat.echeance : ""].map((d) => (d ? dateLisible(d) : "—"));
    dates.textContent = type.echeance ? morceaux.join(" · ") : morceaux[0];
    reference.textContent = etat.reference ? `Référence : ${etat.reference}` : "";
    reference.hidden = !etat.reference;

    const choisies = etat.lignes.filter((l) => l.code !== "");
    corps.replaceChildren(
      ...(choisies.length === 0
        ? [h("tr", {}, h("td", { class: "apercu-vide", colspan: "3" }, "Aucune ligne pour l'instant."))]
        : choisies.map((l) => {
            const quantite = nombreDepuisTexte(l.quantite);
            const lisible = quantite !== null && !Number.isNaN(quantite) && quantite > 0;
            const valeur =
              l.prix && lisible
                ? `${montant(quantite * l.prix.prix, l.prix.devise)}${l.saisi ? "" : "*"}`
                : "prix Dokos";
            return h(
              "tr",
              {},
              h("td", {}, l.libelle || l.code),
              h("td", { class: "nombre" }, lisible ? String(quantite) : "—"),
              h("td", { class: `nombre${l.prix && l.saisi ? "" : " indicatif"}` }, valeur),
            );
          })),
    );

    const r = resumeVente(choisies.map((l) => ({ article: l.code, quantite: l.quantite, prix: l.prix })));
    total.textContent = r.total === null ? "—" : `≈ ${montant(r.total, r.devise)}`;
    renvoi.hidden = !choisies.some((l) => l.prix && !l.saisi);
  }

  return { racine, maj };
}
