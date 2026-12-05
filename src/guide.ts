// Lecture du guide de l'utilisateur (Markdown) pour l'Aide du panneau :
// sections, blocs (titres, paragraphes, listes, tableaux) et mise en valeur
// (`**gras**`, `` `code` ``). Fonctions pures : l'affichage (aide.ts) ne
// passe que par textContent.

import type { Onglet } from "./etat";
import { sansAccents } from "./valeurs";

export interface SectionGuide {
  titre: string;
  /** Lignes Markdown de la section, sans son titre. */
  lignes: string[];
  /** Titre et contenu, minuscules sans accents : pour la recherche. */
  recherche: string;
}

export interface ElementListe {
  texte: string;
  /** Sous-éléments (un seul niveau d'imbrication). */
  sous: string[];
}

export type Bloc =
  | { genre: "titre"; texte: string }
  | { genre: "paragraphe"; texte: string }
  | { genre: "liste"; ordonnee: boolean; debut: number; elements: ElementListe[] }
  | { genre: "tableau"; entetes: string[]; lignes: string[][] };

export interface Morceau {
  genre: "texte" | "gras" | "code";
  texte: string;
}

/** Découpe le guide en sections de niveau 2 ; le texte avant la première forme « Présentation ». */
export function decouper(markdown: string): SectionGuide[] {
  const sections: SectionGuide[] = [];
  let courante: { titre: string; lignes: string[] } = { titre: "Présentation", lignes: [] };
  const fermer = () => {
    if (courante.lignes.some((l) => l.trim() !== "")) {
      sections.push({
        titre: courante.titre,
        lignes: courante.lignes,
        recherche: sansAccents(`${courante.titre}\n${courante.lignes.join("\n")}`.replace(/[*`]/g, "")),
      });
    }
  };
  for (const ligne of markdown.replace(/\r\n?/g, "\n").split("\n")) {
    if (/^#\s/.test(ligne)) continue;
    const titre = /^##\s+(.+)$/.exec(ligne);
    if (titre) {
      fermer();
      courante = { titre: (titre[1] ?? "").trim(), lignes: [] };
    } else {
      courante.lignes.push(ligne);
    }
  }
  fermer();
  return sections;
}

const ELEMENT = /^(\s*)([-*]|\d+\.)\s+(.*)$/;

function cellules(ligne: string): string[] {
  return ligne
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((c) => c.trim());
}

/** Blocs d'une section. */
export function blocs(lignes: string[]): Bloc[] {
  const resultat: Bloc[] = [];
  let paragraphe: string[] = [];
  let liste: Extract<Bloc, { genre: "liste" }> | null = null;
  let tableau: Extract<Bloc, { genre: "tableau" }> | null = null;
  const fermer = () => {
    if (paragraphe.length > 0) resultat.push({ genre: "paragraphe", texte: paragraphe.join(" ") });
    paragraphe = [];
    liste = null;
    tableau = null;
  };

  for (const brute of lignes) {
    const ligne = brute.trimEnd();
    if (ligne.trim() === "") {
      fermer();
      continue;
    }
    const titre = /^#{3,6}\s+(.+)$/.exec(ligne);
    if (titre) {
      fermer();
      resultat.push({ genre: "titre", texte: (titre[1] ?? "").trim() });
      continue;
    }
    if (ligne.trimStart().startsWith("|")) {
      if (!tableau) {
        fermer();
        tableau = { genre: "tableau", entetes: cellules(ligne), lignes: [] };
        resultat.push(tableau);
      } else if (!/^\|?[\s:|-]+$/.test(ligne.trim())) {
        tableau.lignes.push(cellules(ligne));
      }
      continue;
    }
    const element = ELEMENT.exec(ligne);
    if (element) {
      const retrait = (element[1] ?? "").length;
      const marque = element[2] ?? "-";
      const texte = (element[3] ?? "").trim();
      const derniere: ElementListe | undefined = liste?.elements[liste.elements.length - 1];
      if (retrait >= 2 && liste && derniere) {
        derniere.sous.push(texte);
        continue;
      }
      const ordonnee = /\d/.test(marque);
      if (!liste || liste.ordonnee !== ordonnee) {
        fermer();
        liste = { genre: "liste", ordonnee, debut: ordonnee ? Number.parseInt(marque, 10) : 1, elements: [] };
        resultat.push(liste);
      }
      liste.elements.push({ texte, sous: [] });
      continue;
    }
    // Suite d'un élément de liste (ligne en retrait), sinon d'un paragraphe.
    const derniere: ElementListe | undefined = liste?.elements[liste.elements.length - 1];
    if (liste && derniere && /^\s/.test(ligne)) {
      const sous = derniere.sous;
      const retrait = ligne.length - ligne.trimStart().length;
      const dernierSous = sous.at(-1);
      if (retrait >= 4 && dernierSous !== undefined) sous[sous.length - 1] = `${dernierSous} ${ligne.trim()}`;
      else derniere.texte += ` ${ligne.trim()}`;
      continue;
    }
    if (tableau || liste) fermer();
    paragraphe.push(ligne.trim());
  }
  fermer();
  return resultat;
}

/** Texte découpé en morceaux simples, gras et code. */
export function morceaux(texte: string): Morceau[] {
  const resultat: Morceau[] = [];
  const motif = /\*\*(.+?)\*\*|`([^`]+)`/g;
  let debut = 0;
  for (const m of texte.matchAll(motif)) {
    const position = m.index ?? 0;
    if (position > debut) resultat.push({ genre: "texte", texte: texte.slice(debut, position) });
    if (m[1] !== undefined) resultat.push({ genre: "gras", texte: m[1] });
    else resultat.push({ genre: "code", texte: m[2] ?? "" });
    debut = position + m[0].length;
  }
  if (debut < texte.length) resultat.push({ genre: "texte", texte: texte.slice(debut) });
  return resultat;
}

/** Sections qui contiennent tous les mots cherchés (accents et casse ignorés). */
export function filtrer(sections: SectionGuide[], recherche: string): SectionGuide[] {
  const mots = sansAccents(recherche).split(/\s+/).filter(Boolean);
  if (mots.length === 0) return sections;
  return sections.filter((s) => mots.every((m) => s.recherche.includes(m)));
}

const ONGLETS: [RegExp, Onglet][] = [
  [/^ventes/, "ventes"],
  [/^import/, "import"],
  [/^export/, "export"],
  [/^suivi/, "suivi"],
  [/^dons/, "dons"],
  [/^tutoriel/, "tutoriel"],
  [/^premier demarrage|^reglages/, "reglages"],
];

/** Onglet dont parle une section, pour le bouton « Ouvrir l'onglet ». */
export function ongletDe(titre: string): Onglet | null {
  const t = sansAccents(titre);
  return ONGLETS.find(([motif]) => motif.test(t))?.[1] ?? null;
}
