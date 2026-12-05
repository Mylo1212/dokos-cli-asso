// Accueil : ce qui attend dans Dokos (brouillons, factures en retard, reçus
// fiscaux) en tuiles chiffrées, les derniers brouillons et les créations en
// un clic. Lecture seule ; les mêmes données que Suivi et Dons (donnees.ts).

import type { BrouillonVue } from "./api";
import { bouton, h, lienDokos, montant, tableau } from "./dom";
import { chargerSuivi, donnees } from "./donnees";
import { ouvrirOnglet, signaler, type Onglet } from "./etat";
import { icone, type NomIcone } from "./icones";
import { resumeConnexions } from "./navigation";
import type { EtatRessource } from "./ressource";
import { actionPourErreur, dateLisible, erreurVue, heureCourte, pluriel, titreErreur } from "./valeurs";

const GENRES: Record<BrouillonVue["genre"], string> = {
  devis: "Devis",
  commande: "Commande",
  facture: "Facture",
};

/** Ce qu'une tuile montre quand la valeur est connue. */
interface Lecture {
  nombre: number;
  /** À côté du grand chiffre (montant…). */
  complement?: string;
  /** Sous le chiffre : barre, lignes de détail. */
  visuel?: Node[];
  detail: string;
}

/**
 * Tuile chiffrée : un libellé, un grand chiffre, une zone visuelle et une
 * ligne de détail ; ouvre le bloc correspondant (suivi, dons).
 */
function tuile(libelle: string, ouvrir: () => void, classe = "") {
  const valeur = h("span", { class: "tuile-valeur" }, "…");
  const complement = h("span", { class: "tuile-complement" });
  const visuel = h("div", { class: "tuile-visuel" });
  const detail = h("span", { class: "tuile-detail" }, "Lecture de Dokos…");
  let action = ouvrir;
  const racine = h(
    "button",
    { type: "button", class: `tuile ${classe}`.trim() },
    h("span", { class: "tuile-libelle" }, libelle, icone("fleche")),
    h("span", { class: "tuile-chiffre" }, valeur, complement),
    visuel,
    detail,
  );
  racine.addEventListener("click", () => action());

  /** Affiche l'état d'une ressource ; `lire` donne ce qu'il faut montrer quand elle est connue. */
  function montrer<T>(etat: EtatRessource<T>, recharger: () => void, lire: (v: T) => Lecture) {
    racine.classList.toggle("en-cours", etat.enCours);
    if (etat.valeur !== undefined) {
      const r = lire(etat.valeur);
      valeur.textContent = String(r.nombre);
      complement.textContent = r.complement ?? "";
      visuel.replaceChildren(...(r.visuel ?? []));
      detail.textContent = r.detail;
      racine.classList.toggle("vide", r.nombre === 0);
      racine.classList.remove("indisponible");
      racine.removeAttribute("title");
      action = ouvrir;
      return;
    }
    racine.classList.remove("vide");
    racine.classList.toggle("indisponible", etat.erreur !== undefined);
    complement.textContent = "";
    visuel.replaceChildren();
    if (etat.erreur === undefined) {
      valeur.textContent = "…";
      detail.textContent = "Lecture de Dokos…";
      return;
    }
    const e = erreurVue(etat.erreur);
    valeur.textContent = "—";
    const versReglages = actionPourErreur(e.genre) === "reglages";
    const raison = e.genre === "configuration" ? "À configurer" : titreErreur(e.genre);
    detail.textContent = `${raison} · ${versReglages ? "ouvrir Réglages" : "réessayer"}`;
    racine.title = e.message;
    action = versReglages ? () => ouvrirOnglet("reglages") : recharger;
  }
  return { racine, montrer };
}

/** Barre empilée : une part par genre, proportionnelle à son nombre. */
function barreEmpilee(parts: { nombre: number; classe: string }[]): HTMLElement {
  return h(
    "div",
    { class: "barre-empilee", "aria-hidden": "true" },
    ...parts
      .filter((p) => p.nombre > 0)
      .map((p) => {
        const s = h("span", { class: p.classe });
        s.style.flexGrow = String(p.nombre);
        return s;
      }),
  );
}

/** Ligne libellé / valeur d'une tuile. */
function ligneTuile(libelle: string, valeur: string, classe = ""): HTMLElement {
  return h("span", { class: `tuile-ligne ${classe}`.trim() }, h("span", {}, libelle), h("b", {}, valeur));
}

function raccourci(titre: string, detail: string, nom: NomIcone, action: () => void): HTMLButtonElement {
  const b = h(
    "button",
    { type: "button", class: "raccourci" },
    icone(nom),
    h("span", { class: "raccourci-titre" }, titre),
    h("span", { class: "raccourci-detail" }, detail),
  );
  b.addEventListener("click", action);
  return b;
}

export function creerAccueil(panneau: HTMLElement): void {
  const jour = new Intl.DateTimeFormat("fr-FR", { weekday: "long", day: "numeric", month: "long" }).format(new Date());
  const fraicheur = h("span", { class: "fraicheur" });
  const actualiser = bouton("Actualiser", "", async () => {
    void donnees.connexions.charger(true);
    if (comptaPret()) void donnees.recus.charger(true);
    await chargerSuivi(true);
  });
  const nouvelleVente = bouton("Nouvelle vente", "principal", () => ouvrirOnglet("ventes"));
  const enAttente = h("span", { class: "titre-doux" });
  const zoneConnexion = h("div", { "aria-live": "polite" });

  const brouillons = tuile("Brouillons à valider dans Dokos", () => ouvrirOnglet("suivi", "suivi-brouillons"), "large");
  const impayes = tuile("Factures en retard", () => ouvrirOnglet("suivi", "suivi-impayes"), "moyenne");
  const recus = tuile("Reçus fiscaux", () => ouvrirOnglet("dons"), "etroite sombre");
  recus.racine.hidden = true;
  const zoneDerniers = h("section", { class: "accueil-derniers", "aria-live": "polite" });

  const vente = (type: "devis" | "commande" | "facture") => () => {
    ouvrirOnglet("ventes");
    signaler("dokos:nouvelle-vente", type);
  };
  const vers = (onglet: Onglet) => () => ouvrirOnglet(onglet);
  const lienTutoriel = h("button", { type: "button", class: "lien-texte" }, "Tutoriel");
  lienTutoriel.addEventListener("click", vers("tutoriel"));

  /** Le profil compta est configuré et répond : la tuile des reçus a un sens. */
  function comptaPret(): boolean {
    const c = donnees.connexions.etat().valeur?.find((x) => x.profil === "compta");
    return c !== undefined && c.etat !== "non_configure";
  }

  function majBrouillons() {
    const etat = donnees.brouillons.etat();
    brouillons.montrer(
      etat,
      () => void donnees.brouillons.charger(true),
      (v) => {
        const tous = v.ventes;
        const parGenre = (Object.keys(GENRES) as BrouillonVue["genre"][]).map((g) => ({
          genre: g,
          nombre: tous.filter((b) => b.genre === g).length,
        }));
        const devises = new Set(tous.map((b) => b.devise));
        const devise = devises.size === 1 ? [...devises][0] : undefined;
        const total = tous.reduce((somme, b) => somme + b.total, 0);
        return {
          nombre: tous.length,
          complement: devise !== undefined ? `pour ${montant(total, devise)}` : "",
          visuel: tous.length > 0 ? [barreEmpilee(parGenre.map((g) => ({ nombre: g.nombre, classe: g.genre })))] : [],
          detail:
            tous.length === 0
              ? "Rien à valider dans Dokos"
              : parGenre
                  .filter((g) => g.nombre > 0)
                  .map((g) => pluriel(g.nombre, GENRES[g.genre].toLowerCase()))
                  .join(" · "),
        };
      },
    );
    const v = etat.valeur;
    if (!v) return zoneDerniers.replaceChildren();
    const derniers = [...v.ventes].sort((a, b) => b.modifie.localeCompare(a.modifie)).slice(0, 5);
    const lien = bouton("Tout voir dans Suivi", "discret", () => ouvrirOnglet("suivi", "suivi-brouillons"));
    zoneDerniers.replaceChildren(
      h("div", { class: "accueil-titre" }, h("h2", { class: "titre-bloc" }, "Derniers brouillons"), lien),
      derniers.length === 0
        ? h("p", { class: "note sans-marge" }, "Aucun brouillon créé par l'outil n'attend de validation.")
        : h(
            "div",
            { class: "carte sans-rembourrage defilement" },
            tableau(
              ["Document", "Client", "Date", "Total", ""],
              derniers.map((b) => [
                h(
                  "span",
                  { class: "document" },
                  h("span", { class: `genre ${b.genre}` }, GENRES[b.genre]),
                  h("span", { class: "id" }, b.id),
                ),
                b.tiers,
                dateLisible(b.date),
                h("span", { class: "nombre" }, montant(b.total, b.devise)),
                lienDokos(b.lien),
              ]),
              "derniers",
            ),
          ),
    );
  }

  function majImpayes() {
    impayes.montrer(
      donnees.impayes.etat(),
      () => void donnees.impayes.charger(true),
      (v) => {
        const plusAncienne = [...v.factures].sort((a, b) => b.retard - a.retard)[0];
        return {
          nombre: v.factures.length,
          complement: v.factures.length > 0 ? `${montant(v.total, v.devise)} à encaisser` : "",
          visuel: plusAncienne
            ? [
                h(
                  "span",
                  { class: "tuile-encart", title: plusAncienne.id },
                  h("span", {}, plusAncienne.client),
                  h("span", { class: "etiquette attention" }, `${plusAncienne.retard} j de retard`),
                ),
              ]
            : [],
          detail: v.factures.length === 0 ? "Aucune échéance dépassée" : pluriel(v.parClient.length, "client"),
        };
      },
    );
  }

  function majRecus() {
    recus.racine.hidden = !comptaPret();
    recus.montrer(
      donnees.recus.etat(),
      () => void donnees.recus.charger(true),
      (v) => ({
        nombre: v.prets + v.verifierCegid + v.aVerifier + v.nePasValider,
        visuel: [
          ligneTuile("Prêts à valider", String(v.prets), "ok"),
          ligneTuile("À vérifier sur Cegid Loop", String(v.verifierCegid + v.aVerifier), "attention"),
        ],
        detail: v.nePasValider > 0 ? `${v.nePasValider} à ne pas valider` : "",
      }),
    );
  }

  /** « 5 choses attendent votre validation », quand les deux nombres sont connus. */
  function majEnAttente() {
    const b = donnees.brouillons.etat().valeur;
    const i = donnees.impayes.etat().valeur;
    if (!b || !i) return void (enAttente.textContent = "");
    const n = b.ventes.length + i.factures.length;
    enAttente.textContent =
      n === 0 ? " Rien n'attend dans Dokos." : ` ${n} ${n > 1 ? "choses attendent" : "chose attend"} votre attention.`;
  }

  function majFraicheur() {
    const suivies = [donnees.brouillons, donnees.impayes];
    const dates = suivies.map((r) => r.etat().date);
    const enCours = suivies.some((r) => r.etat().enCours);
    const connues = dates.filter((d): d is number => d !== null);
    fraicheur.textContent = enCours
      ? `${jour} · lecture de Dokos…`
      : connues.length > 0
        ? `${jour} · actualisé à ${heureCourte(Math.min(...connues))}`
        : jour;
    actualiser.disabled = enCours;
  }

  function majConnexion() {
    const resume = resumeConnexions(donnees.connexions.etat().valeur);
    zoneConnexion.replaceChildren(
      ...(resume.niveau === "erreur"
        ? [
            h(
              "div",
              { class: "alerte attention", role: "status" },
              h("strong", {}, resume.texte),
              h("p", { class: "pre" }, resume.detail),
              h(
                "div",
                { class: "actions" },
                bouton("Ouvrir Réglages", "", () => ouvrirOnglet("reglages")),
              ),
            ),
          ]
        : []),
    );
    majRecus();
    // Les connexions arrivent après le premier affichage : la tuile des reçus se charge alors.
    if (comptaPret() && !panneau.hidden) void donnees.recus.charger();
  }

  donnees.brouillons.abonner(() => (majBrouillons(), majFraicheur(), majEnAttente()));
  donnees.impayes.abonner(() => (majImpayes(), majFraicheur(), majEnAttente()));
  donnees.recus.abonner(majRecus);
  donnees.connexions.abonner(majConnexion);

  panneau.append(
    h(
      "div",
      { class: "entete-page entete-accueil" },
      h(
        "div",
        {},
        h("p", { class: "surtitre" }, fraicheur),
        h("h1", { class: "titre-accueil" }, "Bonjour.", enAttente),
      ),
      h("div", { class: "entete-actions" }, actualiser, nouvelleVente),
    ),
    zoneConnexion,
    h(
      "div",
      { class: "tuiles", role: "group", "aria-label": "À traiter" },
      brouillons.racine,
      impayes.racine,
      recus.racine,
    ),
    h(
      "div",
      { class: "accueil-bas" },
      zoneDerniers,
      h(
        "section",
        { class: "accueil-creer" },
        h("h2", { class: "titre-bloc" }, "Créer"),
        h(
          "div",
          { class: "raccourcis" },
          raccourci("Devis", "Une proposition chiffrée", "ventes", vente("devis")),
          raccourci("Commande", "Une prestation confirmée", "ventes", vente("commande")),
          raccourci("Facture", "À valider ensuite dans Dokos", "ventes", vente("facture")),
          raccourci("Import Excel", "Factures, paiements, articles, clients", "import", vers("import")),
          raccourci("Export Excel", "Clients, articles, ventes, employés", "export", vers("export")),
        ),
      ),
    ),
    h(
      "p",
      { class: "note astuce" },
      h("kbd", {}, "Ctrl"),
      " ",
      h("kbd", {}, "K"),
      " : chercher un client, un article ou une action, depuis n'importe quelle section. Le circuit des données entre Dokos et Cegid Loop est expliqué dans le ",
      lienTutoriel,
      ".",
    ),
  );

  majBrouillons();
  majImpayes();
  majFraicheur();
  majEnAttente();
  majConnexion();
  panneau.addEventListener("onglet-affiche", () => {
    void chargerSuivi();
    if (comptaPret()) void donnees.recus.charger();
  });
}
