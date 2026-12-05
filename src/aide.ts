// Aide de l'assistant (barre en bas, dépliée), sans IA : le guide de l'utilisateur, en
// sections repliables avec une recherche. Le texte du guide est mis en page
// par textContent uniquement (jamais innerHTML).

import guideMarkdown from "../docs/guide-utilisateur.md?raw";
import { bouton, h, saisie } from "./dom";
import { assistantActif, ouvrirOnglet } from "./etat";
import { blocs, decouper, filtrer, morceaux, ongletDe, type Bloc, type SectionGuide } from "./guide";
import { libelleSection } from "./navigation";
import { pluriel } from "./valeurs";

function enLigne(texte: string): Node[] {
  return morceaux(texte).map((m) =>
    m.genre === "gras"
      ? h("strong", {}, m.texte)
      : m.genre === "code"
        ? h("code", {}, m.texte)
        : document.createTextNode(m.texte),
  );
}

function rendreBloc(b: Bloc): HTMLElement {
  switch (b.genre) {
    case "titre":
      return h("h4", {}, ...enLigne(b.texte));
    case "paragraphe":
      return h("p", {}, ...enLigne(b.texte));
    case "liste": {
      const elements = b.elements.map((e) =>
        h(
          "li",
          {},
          ...enLigne(e.texte),
          e.sous.length > 0 ? h("ul", {}, ...e.sous.map((s) => h("li", {}, ...enLigne(s)))) : null,
        ),
      );
      return b.ordonnee ? h("ol", { start: String(b.debut) }, ...elements) : h("ul", {}, ...elements);
    }
    case "tableau":
      return h(
        "div",
        { class: "defilement" },
        h(
          "table",
          {},
          h("thead", {}, h("tr", {}, ...b.entetes.map((c) => h("th", {}, ...enLigne(c))))),
          h("tbody", {}, ...b.lignes.map((l) => h("tr", {}, ...l.map((c) => h("td", {}, ...enLigne(c)))))),
        ),
      );
  }
}

export interface Aide {
  racine: HTMLElement;
  /** Montre les sections qui parlent de `texte` (vide : toutes, repliées). */
  chercher: (texte: string) => void;
}

export function creerAide(options: { demanderAssistant: (texte: string) => void }): Aide {
  const sections = decouper(guideMarkdown);
  const recherche = saisie({
    type: "search",
    placeholder: "Chercher dans le guide…",
    "aria-label": "Chercher dans le guide",
  });
  const compte = h("p", { class: "note sans-marge", "aria-live": "polite" });
  const liste = h("div", { class: "aide-sections" });
  const demander = bouton("Demander à l'assistant", "discret", () => {
    const texte = recherche.value.trim();
    if (texte) options.demanderAssistant(texte);
  });
  const rendues = new Map<SectionGuide, HTMLDetailsElement>();

  function rendre(s: SectionGuide): HTMLDetailsElement {
    const deja = rendues.get(s);
    if (deja) return deja;
    const corps = h("div", { class: "aide-corps" });
    const onglet = ongletDe(s.titre);
    const details = h("details", { class: "aide-section" }, h("summary", {}, s.titre), corps);
    // Contenu construit à la première ouverture : le guide entier n'est pas mis en page d'avance.
    details.addEventListener("toggle", () => {
      if (!details.open || corps.childElementCount > 0) return;
      corps.append(...blocs(s.lignes).map(rendreBloc));
      if (onglet) {
        corps.append(
          h(
            "div",
            { class: "actions" },
            bouton(`Ouvrir ${libelleSection(onglet)}`, "discret", () => ouvrirOnglet(onglet)),
          ),
        );
      }
    });
    rendues.set(s, details);
    return details;
  }

  function chercher(texte: string) {
    recherche.value = texte;
    const trouvees = filtrer(sections, texte);
    const avecTexte = texte.trim() !== "";
    liste.replaceChildren(
      ...trouvees.map((s) => {
        const d = rendre(s);
        d.open = avecTexte && trouvees.length <= 3;
        return d;
      }),
    );
    compte.textContent = avecTexte
      ? trouvees.length > 0
        ? `${pluriel(trouvees.length, "section")} sur ${sections.length}.`
        : "Rien trouvé dans le guide. Essayez un autre mot, ou demandez à l'assistant."
      : "";
    demander.hidden = !avecTexte || !assistantActif();
  }

  let minuteur: number | undefined;
  recherche.addEventListener("input", () => {
    window.clearTimeout(minuteur);
    minuteur = window.setTimeout(() => chercher(recherche.value), 150);
  });
  recherche.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing) {
      e.preventDefault();
      chercher(recherche.value);
    }
  });

  const racine = h(
    "div",
    { class: "aide" },
    h(
      "p",
      { class: "note sans-marge" },
      "Le guide de l'utilisateur, consultable sans connexion ni IA. Cliquez une section pour la déplier.",
    ),
    h("div", { class: "aide-recherche" }, recherche, demander),
    compte,
    liste,
  );
  chercher("");
  return { racine, chercher };
}
