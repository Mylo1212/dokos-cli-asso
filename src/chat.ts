// Assistant : une barre de saisie en bas de chaque section, qui se déplie en
// feuille (Ctrl+J, Échap pour replier). Trois modes :
// - Discussion (IA) : explique le logiciel, indique l'onglet et la procédure,
//   et pré-remplit les formulaires (Ventes, Export, Import, Grand livre,
//   nouvel article) ;
// - Aide : le guide de l'utilisateur, sans IA ;
// - Rapprochement : fichier d'import des paiements à partir d'un relevé.
// Les réponses de l'IA ne passent jamais par innerHTML : seulement textContent.

import {
  api,
  type ArticleVue,
  type ClientVue,
  type FicheVue,
  type FormulaireVue,
  type MessageChat,
  type ReponseChat,
} from "./api";
import { creerAide } from "./aide";
import { blocRemarques, preRemplissage } from "./assistant";
import type { ValeursArticle } from "./catalogue";
import { alerteErreur, aujourdhui, bouton, h, lienDokos } from "./dom";
import {
  assistantActif,
  enregistrerPreference,
  ouvrirOnglet,
  preference,
  signaler,
  surChangementAssistant,
  type Onglet,
} from "./etat";
import type { ValeursGrandLivre } from "./grand-livre";
import type { DemandeImport } from "./import";
import { icone } from "./icones";
import { creerRapprochement } from "./rapprochement";

/** Mode du panneau. */
export type ModeChat = "discussion" | "aide" | "rapprochement";
const MODES: [ModeChat, string][] = [
  ["discussion", "Discussion"],
  ["aide", "Aide"],
  ["rapprochement", "Rapprochement"],
];

interface Piste {
  texte: string;
  /** Sans IA : bascule directement dans ce mode. */
  mode?: ModeChat;
}

const PISTES: [string, Piste[]][] = [
  [
    "Comprendre",
    [
      { texte: "Comment fonctionne l'application ?" },
      { texte: "Le circuit Dokos → Excel → Cegid Loop" },
      { texte: "Comment importer des paiements ?" },
      { texte: "Où voir les factures en retard ?" },
    ],
  ],
  [
    "Faire",
    [
      { texte: "Faire un devis" },
      { texte: "Grand livre des ventes du mois dernier" },
      { texte: "Créer un nouvel article" },
      { texte: "Coordonnées d'un client" },
      { texte: "Rapprocher des paiements", mode: "rapprochement" },
    ],
  ],
];

/** Feuille dépliée ou non ; repliée par défaut, la barre restant visible. */
const lireOuvert = () => preference("chat-ouvert", "non") === "oui";
const ecrireOuvert = (ouvert: boolean) => enregistrerPreference("chat-ouvert", ouvert ? "oui" : "non");
const lireMode = (): ModeChat => {
  const m = preference("chat-mode", "discussion");
  return MODES.some(([id]) => id === m) ? (m as ModeChat) : "discussion";
};

/** Ce que le reste de l'appli peut demander au panneau de l'assistant. */
export interface Chat {
  /** Affiche ou masque le panneau. */
  basculer: () => void;
  /** Ouvre le panneau en Discussion et envoie ce texte à l'assistant. */
  demander: (texte: string) => void;
  /** Ouvre le panneau dans ce mode. */
  ouvrir: (mode: ModeChat) => void;
}

export function initialiserChat(options: {
  panneau: HTMLElement;
  boutonEntete: HTMLButtonElement;
  ongletCourant: () => Onglet;
}): Chat {
  const { panneau, boutonEntete, ongletCourant } = options;
  const historique: MessageChat[] = [];

  const fil = h("div", { class: "fil-chat", role: "log", "aria-live": "polite" });
  const saisie = h("textarea", { rows: "1", "aria-label": "Message pour l'assistant" });
  const envoyer = h(
    "button",
    { type: "button", class: "chat-envoyer", title: "Envoyer (Entrée)", "aria-label": "Envoyer" },
    icone("fleche"),
  );
  envoyer.addEventListener("click", () => envoyerSaisie());
  const nouvelle = h(
    "button",
    { type: "button", class: "bouton-icone", title: "Nouvelle conversation", "aria-label": "Nouvelle conversation" },
    icone("nouveau"),
  );
  const replier = h(
    "button",
    {
      type: "button",
      class: "bouton-icone",
      title: "Replier l'assistant (Échap)",
      "aria-label": "Replier l'assistant",
    },
    icone("replier"),
  );
  const desactive = h(
    "div",
    { class: "chat-desactive" },
    h("p", {}, "L'assistant IA est désactivé : la discussion n'est pas disponible."),
    h("p", {}, "L'Aide (le guide de l'utilisateur) et le Rapprochement des paiements fonctionnent sans IA."),
    h(
      "div",
      { class: "actions" },
      bouton("Ouvrir l'Aide", "principal", () => choisirMode("aide")),
      bouton("Ouvrir Réglages", "", () => ouvrirOnglet("reglages")),
    ),
  );
  const noteEnvoi = h(
    "p",
    { class: "note chat-note" },
    "Envoyé à votre serveur Open WebUI. Rien n'est créé sans vous.",
  );

  // --- Modes de l'assistant ---
  const aide = creerAide({
    demanderAssistant: (texte) => {
      choisirMode("discussion");
      void soumettre(texte);
    },
  });
  const rapprochement = creerRapprochement();
  const corps: Record<ModeChat, HTMLElement> = {
    discussion: h("div", { class: "chat-mode" }, fil, noteEnvoi, desactive),
    aide: h("div", { class: "chat-mode chat-mode-page" }, aide.racine),
    rapprochement: h("div", { class: "chat-mode chat-mode-page" }, rapprochement),
  };
  const segments = h("div", { class: "segments chat-modes", role: "group", "aria-label": "Mode de l'assistant" });
  for (const [id, libelle] of MODES) {
    const b = h("button", { type: "button", "aria-pressed": "false", "data-mode": id }, libelle);
    b.addEventListener("click", () => {
      choisirMode(id);
      afficherPanneau(true);
    });
    segments.append(b);
  }
  let mode: ModeChat = lireMode();

  /** Texte d'invite de la barre : ce que fera Entrée dans le mode affiché. */
  function majInvite() {
    saisie.placeholder =
      mode === "discussion" && assistantActif()
        ? "Demandez à l'assistant : « facture 3 h d'atelier pour la mairie »"
        : mode === "rapprochement"
          ? "Une question ? Entrée pour passer en Discussion"
          : "Chercher dans le guide…";
  }

  function choisirMode(m: ModeChat) {
    mode = m;
    enregistrerPreference("chat-mode", m);
    for (const b of segments.querySelectorAll<HTMLButtonElement>("button")) {
      b.setAttribute("aria-pressed", String(b.dataset.mode === m));
    }
    for (const [id, element] of Object.entries(corps)) element.hidden = id !== m;
    nouvelle.hidden = m !== "discussion" || !assistantActif();
    majInvite();
    if (m === "rapprochement") rapprochement.dispatchEvent(new Event("rapprochement-affiche"));
  }

  // Feuille dépliée au-dessus de la barre : le fil et les trois modes.
  const feuille = h(
    "section",
    { class: "chat-feuille", "aria-label": "Assistant" },
    h(
      "div",
      { class: "chat-entete" },
      h("h2", {}, h("span", { class: "etincelle", "aria-hidden": "true" }, "✦"), "Assistant"),
      nouvelle,
      replier,
    ),
    corps.discussion,
    corps.aide,
    corps.rapprochement,
  );
  // Barre toujours visible en bas de chaque section.
  const barre = h(
    "div",
    { class: "chat-barre" },
    h("span", { class: "etincelle", "aria-hidden": "true" }, "✦"),
    saisie,
    segments,
    envoyer,
  );
  panneau.append(h("div", { class: "chat-dock" }, feuille, barre));

  // --- Dépliage ---
  const deplie = () => !panneau.classList.contains("chat-replie");
  function afficherPanneau(ouvert: boolean) {
    panneau.classList.toggle("chat-replie", !ouvert);
    boutonEntete.setAttribute("aria-expanded", String(ouvert));
    ecrireOuvert(ouvert);
    if (ouvert) saisie.focus();
  }
  boutonEntete.addEventListener("click", () => afficherPanneau(!deplie()));
  replier.addEventListener("click", () => afficherPanneau(false));
  panneau.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || !deplie()) return;
    e.preventDefault();
    afficherPanneau(false);
  });
  const ouvertAuDepart = lireOuvert();
  panneau.classList.toggle("chat-replie", !ouvertAuDepart);
  boutonEntete.setAttribute("aria-expanded", String(ouvertAuDepart));

  // La barre grandit avec le texte, jusqu'à quatre lignes.
  saisie.addEventListener("input", () => {
    saisie.style.height = "auto";
    saisie.style.height = `${Math.min(saisie.scrollHeight, 104)}px`;
  });

  /** Entrée dans la barre : la discussion, ou le guide quand l'IA ne répond pas. */
  function envoyerSaisie() {
    const texte = saisie.value.trim();
    if (!texte) return afficherPanneau(true);
    if (mode === "aide" || !assistantActif()) {
      if (mode !== "aide") choisirMode("aide");
      afficherPanneau(true);
      aide.chercher(texte);
      return;
    }
    if (mode !== "discussion") choisirMode("discussion");
    afficherPanneau(true);
    void soumettre();
  }

  const majActivation = () => {
    const actif = assistantActif();
    fil.hidden = noteEnvoi.hidden = !actif;
    nouvelle.hidden = !actif || mode !== "discussion";
    desactive.hidden = actif;
    majInvite();
  };
  surChangementAssistant(majActivation);
  majActivation();

  // --- Fil de discussion ---
  function bulle(auteur: "utilisateur" | "assistant", ...enfants: (Node | string | null)[]): HTMLDivElement {
    const b = h("div", { class: `bulle ${auteur}` }, ...enfants);
    fil.append(b);
    fil.scrollTop = fil.scrollHeight;
    return b;
  }

  function accueil() {
    fil.replaceChildren();
    const groupes = PISTES.map(([titre, pistes]) =>
      h(
        "div",
        { class: "groupe-pistes" },
        h("p", { class: "titre-pistes" }, titre),
        h(
          "div",
          { class: "pistes" },
          ...pistes.map((p) =>
            bouton(p.texte, "puce-bouton", () => (p.mode ? choisirMode(p.mode) : void soumettre(p.texte))),
          ),
        ),
      ),
    );
    bulle(
      "assistant",
      h(
        "p",
        { class: "texte" },
        "Bonjour ! Je peux vous expliquer le fonctionnement de l'application (ce que fait chaque onglet, le circuit Dokos → Excel → Cegid Loop) et pré-remplir un formulaire : devis, facture, import, export, grand livre, nouvel article. Rien n'est créé sans vous.",
      ),
      ...groupes,
    );
  }

  nouvelle.addEventListener("click", () => {
    historique.length = 0;
    accueil();
    saisie.focus();
  });

  async function soumettre(texteImpose?: string) {
    const texte = (texteImpose ?? saisie.value).trim();
    if (!texte || envoyer.disabled) return;
    if (texteImpose === undefined) {
      saisie.value = "";
      saisie.style.height = "";
    }
    historique.push({ auteur: "utilisateur", texte });
    bulle("utilisateur", texte);
    await demander();
  }

  /** Envoie la conversation ; en cas d'erreur, le dernier message reste à renvoyer. */
  async function demander() {
    const attente = bulle("assistant", h("span", { class: "attente", "aria-label": "L'assistant écrit" }));
    envoyer.disabled = true;
    try {
      const r = await api.discuter(historique, ongletCourant(), aujourdhui());
      attente.remove();
      historique.push({ auteur: "assistant", texte: r.texte, donnees: r.donnees });
      afficherReponse(r);
    } catch (e) {
      attente.remove();
      bulle(
        "assistant",
        alerteErreur(e),
        h(
          "div",
          { class: "actions" },
          bouton("Réessayer", "discret", (): void => {
            void demander();
          }),
        ),
      );
    } finally {
      envoyer.disabled = false;
    }
  }

  function afficherReponse(r: ReponseChat) {
    const actions = h("div", { class: "actions" });
    const onglet = r.onglet as Onglet | null;
    const libelle = r.libelleOnglet ?? "";
    if (r.formulaire) {
      actions.append(boutonFormulaire(r.formulaire));
    } else if (onglet && r.preRemplir) {
      const demande = r.preRemplir;
      actions.append(bouton(`Pré-remplir dans ${libelle}`, "principal", () => void preRemplir(onglet, demande)));
    }
    if (r.action === "rapprochement") {
      actions.append(
        bouton("Ouvrir le rapprochement", r.formulaire ? "discret" : "principal", () => choisirMode("rapprochement")),
      );
    } else if (r.action === "aide") {
      actions.append(bouton("Ouvrir l'aide", "discret", () => choisirMode("aide")));
    }
    if (onglet && onglet !== ongletCourant() && !r.formulaire) {
      actions.append(bouton(`Ouvrir ${libelle}`, "discret", () => ouvrirOnglet(onglet)));
    }
    bulle(
      "assistant",
      h("p", { class: "texte" }, r.texte),
      r.etapes.length > 0 ? h("ol", { class: "etapes-chat" }, ...r.etapes.map((e) => h("li", {}, e))) : null,
      r.fiches.length > 0 ? h("div", { class: "fiches" }, ...r.fiches.map(carteFiche)) : null,
      r.preRemplir ? h("p", { class: "citation" }, `Demande transmise : « ${r.preRemplir} »`) : null,
      ...r.avertissements.map((a) => h("p", { class: "reference" }, a)),
      actions.childElementCount > 0 ? actions : null,
    );
  }

  /** Bouton qui ouvre l'onglet et remplit un formulaire simple (valeurs vérifiées par Rust). */
  function boutonFormulaire(f: FormulaireVue): HTMLButtonElement {
    switch (f.genre) {
      case "import":
        return bouton("Ouvrir l'import", "principal", () => {
          ouvrirOnglet("import");
          signaler<DemandeImport>("dokos:importer", { cas: f.cas ?? "" });
        });
      case "grandLivre":
        return bouton("Pré-remplir le grand livre", "principal", () => {
          ouvrirOnglet("export");
          signaler<ValeursGrandLivre>("dokos:formulaire-grand-livre", {
            journal: f.journal,
            du: f.du,
            au: f.au,
            journalFichier: f.journalFichier,
          });
        });
      case "article":
        return bouton("Pré-remplir le nouvel article", "principal", () => {
          ouvrirOnglet("ventes");
          signaler<ValeursArticle>("dokos:nouvel-article", {
            code: f.code,
            libelle: f.libelle,
            groupe: f.groupe,
            unite: f.unite,
          });
        });
    }
  }

  /** Fiche client ou article lue dans Dokos : tous ses champs, un lien, et son usage dans Ventes. */
  function carteFiche(f: FicheVue): HTMLElement {
    const valeur = (libelle: string) => f.champs.find((c) => c.libelle === libelle)?.valeur ?? "";
    const actions = h("div", { class: "actions" }, lienDokos(f.lien));
    if (f.genre === "client" && !f.desactive) {
      actions.append(
        bouton("Utiliser dans Ventes", "discret", () => {
          ouvrirOnglet("ventes");
          signaler<ClientVue>("dokos:choisir-client", { id: f.id, nom: f.titre });
        }),
      );
    }
    if (f.genre === "article" && !f.desactive && valeur("Vendable") !== "non") {
      actions.append(
        bouton("Ajouter à une vente", "discret", () => {
          ouvrirOnglet("ventes");
          signaler<ArticleVue>("dokos:ajouter-article", {
            code: f.id,
            libelle: f.titre,
            unite: valeur("Unité"),
            groupe: valeur("Groupe"),
          });
        }),
      );
    }
    return h(
      "div",
      { class: "fiche" },
      h(
        "div",
        { class: "fiche-titre" },
        h("strong", {}, f.titre),
        h("span", { class: "id" }, f.id),
        f.desactive ? h("span", { class: "puce" }, "désactivé") : null,
      ),
      f.champs.length > 0
        ? h("dl", {}, ...f.champs.flatMap((c) => [h("dt", {}, c.libelle), h("dd", {}, c.valeur)]))
        : null,
      actions,
    );
  }

  /** Ouvre l'onglet et pré-remplit son formulaire ; le résultat s'affiche dans le fil. */
  async function preRemplir(onglet: Onglet, demande: string) {
    ouvrirOnglet(onglet);
    const extras = h("div");
    const resultat = bulle("assistant", h("p", { class: "note sans-marge" }, "Pré-remplissage du formulaire…"));
    try {
      const p = await preRemplissage(onglet);
      const remarques = await p.lancer(demande, aujourdhui(), (element) => extras.append(element));
      resultat.replaceChildren(blocRemarques(remarques, p), extras);
    } catch (e) {
      resultat.replaceChildren(
        alerteErreur(e),
        h(
          "div",
          { class: "actions" },
          bouton("Réessayer", "discret", () => void preRemplir(onglet, demande)),
        ),
      );
    }
    fil.scrollTop = fil.scrollHeight;
  }

  saisie.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      envoyerSaisie();
    }
  });

  accueil();
  choisirMode(mode);
  // Tutoriel, accueil… : « Ouvrir le rapprochement », « Aide ».
  document.addEventListener("dokos:assistant", (e) => {
    const m = (e as CustomEvent<ModeChat>).detail;
    if (!MODES.some(([id]) => id === m)) return;
    afficherPanneau(true);
    choisirMode(m);
  });
  return {
    basculer: () => afficherPanneau(!deplie()),
    demander: (texte) => {
      afficherPanneau(true);
      if (assistantActif()) {
        choisirMode("discussion");
        void soumettre(texte);
      } else {
        // Sans IA : la question est cherchée dans le guide.
        choisirMode("aide");
        aide.chercher(texte);
      }
    },
    ouvrir: (m) => {
      afficherPanneau(true);
      choisirMode(m);
    },
  };
}
