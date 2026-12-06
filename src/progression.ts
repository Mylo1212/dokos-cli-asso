// Avancement d'un traitement long (rapprochement, import) : les étapes, une
// barre (déterminée quand Rust donne « n sur N », défilante sinon) et le
// temps écoulé. Rust envoie l'avancement par un Channel Tauri ; un message
// perdu ne fait que laisser l'affichage en retard.

import { Channel } from "@tauri-apps/api/core";
import type { ProgressionVue } from "./api";
import { h } from "./dom";

export interface EtapeProgression {
  id: string;
  libelle: string;
  /** Ce qui est compté quand Rust donne « n sur N » : « facture », « document »… */
  unite?: string;
  /** Étape de l'IA : la barre prend le violet de l'assistant. */
  ia?: boolean;
}

export interface Progression {
  racine: HTMLElement;
  canal: Channel<ProgressionVue>;
  /** Coupe le chrono ; à appeler quand le traitement est fini, en erreur ou non. */
  arreter: () => void;
}

/** « 45 s », « 1 min 05 s ». */
export function dureeLisible(secondes: number): string {
  const s = Math.max(0, Math.floor(secondes));
  if (s < 60) return `${s} s`;
  return `${Math.floor(s / 60)} min ${String(s % 60).padStart(2, "0")} s`;
}

export function creerProgression(
  etapes: EtapeProgression[],
  options: { note?: string; actions?: HTMLElement[] } = {},
): Progression {
  const debut = Date.now();
  const elements = etapes.map((e) =>
    h(
      "li",
      { class: "progression-etape", "data-etat": "a-venir" },
      h("span", { class: "progression-marque" }),
      e.libelle,
    ),
  );
  const titre = h("strong", { class: "progression-titre" }, etapes[0]?.libelle ?? "Traitement…");
  const compte = h("span", { class: "progression-compte" });
  const remplissage = h("span", { class: "progression-remplissage" });
  const piste = h("div", { class: "progression-piste indeterminee", "aria-hidden": "true" }, remplissage);
  const chrono = h("span", { class: "progression-chrono" }, "0 s");
  const racine = h(
    "div",
    { class: "progression", role: "status", "aria-live": "polite" },
    h("div", { class: "progression-tete" }, titre, compte, chrono),
    piste,
    h("ol", { class: "progression-etapes" }, ...elements),
    options.note ? h("p", { class: "note sans-marge" }, options.note) : null,
    options.actions?.length ? h("div", { class: "progression-actions" }, ...options.actions) : null,
  );

  function montrer(p: ProgressionVue) {
    const index = etapes.findIndex((e) => e.id === p.etape);
    if (index < 0) return;
    const etape = etapes[index]!;
    elements.forEach((el, i) =>
      el.setAttribute("data-etat", i < index ? "fait" : i === index ? "en-cours" : "a-venir"),
    );
    titre.textContent = etape.libelle;
    piste.classList.toggle("ia", etape.ia === true);
    const connu = p.total > 0;
    piste.classList.toggle("indeterminee", !connu);
    remplissage.style.width = connu ? `${Math.round((100 * p.fait) / p.total)}%` : "";
    compte.textContent = connu ? `${etape.unite ?? "élément"} ${Math.min(p.fait + 1, p.total)} sur ${p.total}` : "";
  }

  const canal = new Channel<ProgressionVue>();
  canal.onmessage = montrer;
  const minuteur = window.setInterval(() => (chrono.textContent = dureeLisible((Date.now() - debut) / 1000)), 1000);
  const premiere = etapes[0];
  if (premiere) montrer({ etape: premiere.id, fait: 0, total: 0 });

  return { racine, canal, arreter: () => window.clearInterval(minuteur) };
}

/**
 * Lance `appel` en affichant sa progression dans `zone`. Avec `delai`, le bloc
 * n'apparaît que si le traitement dure plus longtemps : une analyse courte ne
 * fait pas clignoter l'écran. À appeler dans l'action d'`occupe()`, pour qu'un
 * « Réessayer » reparte avec un bloc neuf.
 */
export function avecProgression<T>(
  zone: HTMLElement,
  etapes: EtapeProgression[],
  options: { note?: string; delai?: number; actions?: HTMLElement[] },
  appel: (canal: Channel<ProgressionVue>) => Promise<T>,
): Promise<T> {
  const p = creerProgression(etapes, options);
  const minuteur = window.setTimeout(() => zone.replaceChildren(p.racine), options.delai ?? 0);
  return appel(p.canal).finally(() => {
    window.clearTimeout(minuteur);
    p.arreter();
  });
}
