// Rapprochement des paiements, dans le panneau de l'assistant : grand livre
// du compte des virements (les lignes à rapprocher) et suivi de scolarité,
// tous deux obligatoires, puis l'extrait du compte client ERP (facultatif,
// contrôle du reste à payer face à Dokos) ; les factures
// sont toutes celles à régler dans Dokos. Rust prépare un fichier d'import
// « Paiements » à relire ; rien n'est écrit dans Dokos ici. L'import se fait
// ensuite dans l'onglet Import.

import { api, type ControleCompteClient, type FactureRapprochee, type ResultatRapprochement } from "./api";
import { alerte, aujourdhui, bouton, caseACocher, champ, h, lienFichier, occupe, selection } from "./dom";
import {
  assistantActif,
  enregistrerPreference,
  ouvrirOnglet,
  preference,
  signaler,
  surChangementAssistant,
} from "./etat";
import type { DemandeImport } from "./import";
import { avecProgression, type EtapeProgression } from "./progression";
import { dossierDe, montant, pluriel } from "./valeurs";

const MOIS = [
  "janvier",
  "février",
  "mars",
  "avril",
  "mai",
  "juin",
  "juillet",
  "août",
  "septembre",
  "octobre",
  "novembre",
  "décembre",
];
const PREFERENCE_MODE = "rapprochement.mode";
/** Factures à vérifier montrées au plus dans le panneau (toutes sont dans le fichier). */
const FACTURES_MONTREES = 20;

/** Nom du mois réglé (1 à 12). */
export function nomDuMois(mois: number): string {
  return MOIS[mois - 1] ?? String(mois);
}

/** Dernier élément d'un chemin, pour l'afficher sans le dossier. */
export function nomDeFichier(chemin: string): string {
  return chemin.split(/[\\/]/).pop() || chemin;
}

/** Un choix de fichier : bouton, nom affiché, effacement si facultatif. */
function choixFichier(
  libelle: string,
  aide: string,
  choisir: () => Promise<string | null>,
  zone: HTMLElement,
  facultatif: boolean,
) {
  let chemin: string | null = null;
  const nom = h("span", { class: "chemin" }, facultatif ? "Aucun (facultatif)" : "Aucun fichier choisi");
  const effacer = h(
    "button",
    {
      type: "button",
      class: "bouton-icone",
      title: "Retirer ce fichier",
      "aria-label": "Retirer ce fichier",
      hidden: true,
    },
    "×",
  );
  const definir = (c: string | null) => {
    chemin = c;
    nom.textContent = c ? nomDeFichier(c) : facultatif ? "Aucun (facultatif)" : "Aucun fichier choisi";
    nom.title = c ?? "";
    effacer.hidden = !c || !facultatif;
  };
  effacer.addEventListener("click", () => definir(null));
  const b = bouton("Choisir…", "discret", async () => {
    const c = await occupe([b], zone, choisir);
    if (c) definir(c);
  });
  const racine = h(
    "div",
    { class: "choix-fichier" },
    h("strong", {}, libelle),
    h("p", { class: "note sans-marge" }, aide),
    h("div", { class: "actions" }, b, nom, effacer),
  );
  return { racine, chemin: () => chemin };
}

export function creerRapprochement(): HTMLElement {
  const zone = h("div", { "aria-live": "polite" });
  const grandLivre = choixFichier(
    "1. Grand livre de la comptabilité",
    "Export du grand livre du compte des virements (CSV ou tableur) : ses virements sont rapprochés des factures à régler dans Dokos.",
    () => api.choisirGrandLivre(),
    zone,
    false,
  );
  const suivi = choixFichier(
    "2. Suivi de scolarité",
    "Tableau tenu à la main (familles, mois, montants, dates). Il tranche entre parents et mois.",
    () => api.choisirFichier(),
    zone,
    false,
  );
  const compteClient = choixFichier(
    "3. Extrait du compte client ERP",
    "Extrait de compte du client ERP (compte 411) de Cegid Loop, en PDF ou tableur : le reste à payer de chaque client y est comparé à celui de Dokos.",
    () => api.choisirCompteClient(),
    zone,
    true,
  );

  const mois = h("select");
  mois.append(h("option", { value: "" }, "Le plus récent des factures"));
  MOIS.forEach((m, i) => mois.append(h("option", { value: String(i + 1) }, m)));

  const mode = selection(["Virement"]);
  let modesCharges = false;
  async function chargerModes() {
    if (modesCharges) return;
    try {
      const modes = await api.modesDePaiement();
      if (modes.length === 0) return;
      modesCharges = true;
      const voulu = preference(PREFERENCE_MODE, "Virement");
      mode.replaceChildren(...modes.map((m) => h("option", { value: m }, m)));
      mode.value = modes.find((m) => m === voulu) ?? modes.find((m) => /virement/i.test(m)) ?? modes[0] ?? "";
    } catch {
      // Liste lue plus tard ; « Virement » reste proposé et Rust le vérifie à l'import.
    }
  }
  mode.addEventListener("change", () => enregistrerPreference(PREFERENCE_MODE, mode.value));

  const inclure = caseACocher("Mettre aussi dans le fichier les lignes à vérifier (en orange)", true);
  const ia = caseACocher("Laisser l'IA corriger les cas à vérifier (lignes en violet dans le fichier)", false);
  const majIa = () => {
    ia.input.disabled = !assistantActif();
    if (!assistantActif()) ia.input.checked = false;
    ia.label.title = assistantActif() ? "" : "L'assistant IA est désactivé (Réglages).";
  };
  surChangementAssistant(majIa);
  majIa();

  const preparer = bouton("Préparer le fichier d'import", "principal", () => lancer());

  async function lancer() {
    const cheminGrandLivre = grandLivre.chemin();
    const cheminSuivi = suivi.chemin();
    if (!cheminGrandLivre || !cheminSuivi) {
      const manque = !cheminGrandLivre ? "le grand livre de la comptabilité" : "le suivi de scolarité";
      zone.replaceChildren(alerte("attention", "À compléter", h("p", {}, `Choisissez d'abord ${manque}.`)));
      return;
    }
    const avecIa = ia.input.checked;
    const etapes: EtapeProgression[] = [
      { id: "releve", libelle: "Lecture du grand livre" },
      { id: "factures", libelle: "Factures à régler dans Dokos" },
      { id: "existants", libelle: "Paiements déjà enregistrés" },
      ...(compteClient.chemin() ? [{ id: "controle", libelle: "Contrôle du compte client ERP" }] : []),
      { id: "appariement", libelle: "Appariement" },
      ...(avecIa ? [{ id: "ia", libelle: "Corrections de l'IA", unite: "facture", ia: true }] : []),
      { id: "fichier", libelle: "Écriture du fichier" },
    ];
    const note = avecIa
      ? "L'IA peut prendre quelques minutes : vous pouvez continuer dans les autres onglets."
      : undefined;
    // Arrêt des corrections de l'IA : le fichier est préparé avec celles déjà faites.
    const arreter = bouton("Arrêter l'IA", "discret", async () => {
      arreter.disabled = true;
      arreter.textContent = "Arrêt après la réponse en cours…";
      await api.annulerCorrectionsIa();
    });
    const actions = avecIa ? [arreter] : [];
    const r = await occupe([preparer], zone, () =>
      avecProgression(zone, etapes, { note, actions }, (canal) =>
        api.rapprocherPaiements(
          {
            grandLivre: cheminGrandLivre,
            suivi: cheminSuivi,
            compteClient: compteClient.chemin() ?? "",
            mois: mois.value ? Number(mois.value) : null,
            modeDePaiement: mode.value,
            inclureAVerifier: inclure.input.checked,
            ia: avecIa,
          },
          aujourdhui(),
          canal,
        ),
      ),
    );
    if (r) zone.replaceChildren(...resultat(r));
  }

  const racine = h(
    "div",
    { class: "rapprochement" },
    h(
      "p",
      { class: "note sans-marge" },
      "Prépare un fichier d'import « Paiements » à partir du grand livre et du suivi de scolarité, pour toutes les factures à régler dans Dokos. Rien n'est enregistré dans Dokos : vous relisez le fichier, puis l'importez.",
    ),
    grandLivre.racine,
    suivi.racine,
    compteClient.racine,
    h("div", { class: "grille-etroite" }, champ("Mois réglé", mois), champ("Mode de paiement", mode)),
    inclure.label,
    ia.label,
    h("div", { class: "actions" }, preparer),
    zone,
  );
  racine.addEventListener("rapprochement-affiche", () => void chargerModes());
  return racine;
}

function ligneFacture(f: FactureRapprochee): HTMLElement {
  const genre = f.statut === "a_verifier" ? "attention" : f.statut === "partielle" ? "attention" : "erreur";
  return h(
    "div",
    { class: `facture-rapprochee ${genre}` },
    h(
      "div",
      { class: "fiche-titre" },
      h("strong", {}, f.client || f.id),
      h("span", { class: "id" }, f.id),
      h("span", { class: "puce" }, f.libelleStatut),
    ),
    h(
      "p",
      { class: "sans-marge" },
      `Reste dû ${montant(f.resteDu, "EUR")}` +
        (f.affecte > 0 ? ` · proposé ${montant(f.affecte, "EUR")}` : "") +
        (f.pieces.length > 0 ? ` · pièce${f.pieces.length > 1 ? "s" : ""} ${f.pieces.join(", ")}` : ""),
    ),
    ...f.problemes.map((p) => h("p", { class: "reference" }, p)),
    f.avis
      ? h(
          "p",
          { class: `avis-ia ${f.avis.applique ? "modifie" : f.avis.accord ? "accord" : "desaccord"}` },
          (f.avis.applique ? "Modifié par l'IA : " : `IA (${f.avis.accord ? "d'accord" : "pas d'accord"}) : `) +
            (f.avis.piece ? `pièce ${f.avis.piece}` : "aucun virement") +
            (f.avis.montant !== null ? `, ${montant(f.avis.montant, "EUR")}` : "") +
            (f.avis.explication ? ` — ${f.avis.explication}` : "") +
            (f.avis.refus ? ` (non appliqué : ${f.avis.refus})` : ""),
        )
      : null,
  );
}

/** Contrôle du compte client ERP : le résumé, puis chaque constat (dans le fichier aussi). */
function blocControle(c: ControleCompteClient): HTMLElement {
  const ecarts = c.restesDifferents + c.dusEnCompta + c.dusDansDokos + c.facturesDifferentes;
  const resume = [
    `${c.concordants} client${c.concordants > 1 ? "s" : ""} sur ${c.clients} au même reste à payer`,
    c.restesDifferents > 0
      ? `${c.restesDifferents} reste${c.restesDifferents > 1 ? "s" : ""} différent${c.restesDifferents > 1 ? "s" : ""}`
      : "",
    c.dusEnCompta > 0
      ? `${c.dusEnCompta} dû${c.dusEnCompta > 1 ? "s" : ""} en comptabilité, soldé${c.dusEnCompta > 1 ? "s" : ""} dans Dokos`
      : "",
    c.dusDansDokos > 0
      ? `${c.dusDansDokos} dû${c.dusDansDokos > 1 ? "s" : ""} dans Dokos, soldé${c.dusDansDokos > 1 ? "s" : ""} en comptabilité`
      : "",
    c.facturesDifferentes > 0 ? `${c.facturesDifferentes} au même reste sur des factures différentes` : "",
    c.horsCompte > 0
      ? `${c.horsCompte} client${c.horsCompte > 1 ? "s" : ""} de Dokos absent${c.horsCompte > 1 ? "s" : ""} du compte ERP (${montant(c.resteHorsCompte, "EUR")})`
      : "",
  ].filter(Boolean);
  const notes = [...c.avertissements];
  return h(
    "div",
    {},
    h("h3", {}, "Contrôle du compte client ERP"),
    h(
      "p",
      { class: "sans-marge" },
      `Reste à payer : ${montant(c.resteCompta, "EUR")} en comptabilité, ${montant(c.resteDokos, "EUR")} dans Dokos pour ces clients.`,
    ),
    h("p", { class: "sans-marge" }, resume.join(" · ") + "."),
    ecarts === 0 && c.constats.length === 0
      ? h("p", { class: "note" }, "Le compte client ERP et Dokos concordent.")
      : null,
    c.constats.length > 0
      ? h(
          "details",
          { class: "avertissements" },
          h(
            "summary",
            {},
            `${c.constats.length} constat${c.constats.length > 1 ? "s" : ""} (onglet « Contrôle compte client » du fichier)`,
          ),
          ...c.constats.map((k) => h("p", { class: "reference" }, `${k.genre} — ${k.texte}`)),
        )
      : null,
    ...notes.map((n) => h("p", { class: "note" }, n)),
  );
}

function resultat(r: ResultatRapprochement): HTMLElement[] {
  const b = r.bilan;
  const aRelire = b.aVerifier + b.nonRapproches > 0 || b.facturesAVerifier + b.facturesPartielles > 0;
  const importer = bouton("Importer ce fichier", "principal", () => {
    ouvrirOnglet("import");
    signaler<DemandeImport>("dokos:importer", { cas: "paiements", chemin: r.fichier });
  });
  const lignesReleve = [
    `${pluriel(b.surs, "virement rapproché", "virements rapprochés")}`,
    b.aVerifier > 0 ? `${b.aVerifier} à vérifier` : "",
    b.nonRapproches > 0 ? `${b.nonRapproches} non rapproché${b.nonRapproches > 1 ? "s" : ""}` : "",
    b.autreMois > 0 ? `${b.autreMois} d'un autre mois` : "",
    b.ignores > 0 ? `${b.ignores} ignoré${b.ignores > 1 ? "s" : ""} (débits)` : "",
    b.dejaSaisis > 0 ? `${b.dejaSaisis} déjà dans Dokos` : "",
    b.reglements > 0 ? `${b.reglements} règlement${b.reglements > 1 ? "s" : ""} de la comptabilité (débits REC)` : "",
  ].filter(Boolean);
  const lignesFactures = [
    `${b.facturesReglees} réglée${b.facturesReglees > 1 ? "s" : ""} sur ${b.factures}`,
    b.facturesAVerifier > 0 ? `${b.facturesAVerifier} à vérifier` : "",
    b.facturesPartielles > 0 ? `${b.facturesPartielles} réglée${b.facturesPartielles > 1 ? "s" : ""} en partie` : "",
    b.facturesSansPaiement > 0 ? `${b.facturesSansPaiement} sans paiement` : "",
    b.modifieesParIa > 0 ? `${b.modifieesParIa} modifiée${b.modifieesParIa > 1 ? "s" : ""} par l'IA` : "",
  ].filter(Boolean);
  const montrees = r.factures.slice(0, FACTURES_MONTREES);
  return [
    alerte(
      aRelire ? "attention" : "succes",
      b.lignesImport > 0
        ? `${pluriel(b.lignesImport, "ligne")} de paiement prête${b.lignesImport > 1 ? "s" : ""} à relire`
        : "Aucune ligne de paiement à importer",
      h(
        "p",
        {},
        (r.mois ? `Mois réglé : ${nomDuMois(r.mois)}. ` : "") +
          (r.avecSuivi ? "Rapproché avec le suivi de scolarité." : "Rapproché sans suivi (nom et montant)."),
      ),
      h("p", {}, `Relevé : ${lignesReleve.join(", ")}.`),
      h("p", {}, `Factures : ${lignesFactures.join(", ")}. Montant affecté : ${montant(b.montantAffecte, "EUR")}.`),
      h("p", { class: "chemin" }, nomDeFichier(r.fichier)),
      h(
        "div",
        { class: "actions" },
        lienFichier(r.fichier, "Ouvrir le fichier"),
        lienFichier(dossierDe(r.fichier), "Ouvrir le dossier"),
        b.lignesImport > 0 ? importer : null,
      ),
      h(
        "p",
        { class: "note sans-marge" },
        "Relisez l'onglet « Données » (lignes orange : à vérifier) et la feuille « Rapprochement » avant d'importer.",
      ),
    ),
    ...(montrees.length > 0
      ? [
          h("h3", {}, "Factures à regarder"),
          ...montrees.map(ligneFacture),
          ...(r.factures.length > montrees.length
            ? [h("p", { class: "note" }, `… et ${r.factures.length - montrees.length} autres, dans le fichier.`)]
            : []),
        ]
      : []),
    ...(r.controle ? [blocControle(r.controle)] : []),
    ...(r.avertissements.length > 0
      ? [
          h(
            "details",
            { class: "avertissements" },
            h("summary", {}, pluriel(r.avertissements.length, "remarque")),
            ...r.avertissements.map((a) => h("p", { class: "reference" }, a)),
          ),
        ]
      : []),
  ];
}
