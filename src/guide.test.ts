import { describe, expect, it } from "vitest";

import guideMarkdown from "../docs/guide-utilisateur.md?raw";

import { blocs, decouper, filtrer, morceaux, ongletDe } from "./guide";

const EXEMPLE = `# Guide

Introduction **importante**.

## Premier démarrage

1. Ouvrez **Réglages**. Renseignez l'adresse
   (\`https://…\`), puis enregistrez.
2. Testez.

## Ventes

- **Lignes** : un article.
  - **Prix vide** : Dokos applique ses listes de prix. Le prix
    indicatif s'affiche.
  - **Prix saisi** : c'est le prix.
- Catalogue.

### À partir d'un modèle

| Colonne | Contenu |
|---|---|
| DATE | date (\`jj/mm/aaaa\`) |
| JOURNAL | VEN |

Fin du texte.
`;

describe("guide de l'utilisateur", () => {
  it("découpe en sections de niveau 2, avec une présentation", () => {
    const sections = decouper(EXEMPLE);
    expect(sections.map((s) => s.titre)).toEqual(["Présentation", "Premier démarrage", "Ventes"]);
    expect(sections[0]?.recherche).toContain("introduction importante");
    expect(sections[1]?.recherche).toContain("reglages");
  });

  it("lit listes, sous-éléments, titres et tableaux", () => {
    const [, demarrage, ventes] = decouper(EXEMPLE);
    expect(blocs(demarrage?.lignes ?? [])).toEqual([
      {
        genre: "liste",
        ordonnee: true,
        debut: 1,
        elements: [
          { texte: "Ouvrez **Réglages**. Renseignez l'adresse (`https://…`), puis enregistrez.", sous: [] },
          { texte: "Testez.", sous: [] },
        ],
      },
    ]);
    const b = blocs(ventes?.lignes ?? []);
    expect(b.map((x) => x.genre)).toEqual(["liste", "titre", "tableau", "paragraphe"]);
    expect(b[0]).toEqual({
      genre: "liste",
      ordonnee: false,
      debut: 1,
      elements: [
        {
          texte: "**Lignes** : un article.",
          sous: [
            "**Prix vide** : Dokos applique ses listes de prix. Le prix indicatif s'affiche.",
            "**Prix saisi** : c'est le prix.",
          ],
        },
        { texte: "Catalogue.", sous: [] },
      ],
    });
    expect(b[2]).toEqual({
      genre: "tableau",
      entetes: ["Colonne", "Contenu"],
      lignes: [
        ["DATE", "date (`jj/mm/aaaa`)"],
        ["JOURNAL", "VEN"],
      ],
    });
  });

  it("découpe gras et code", () => {
    expect(morceaux("Cliquez **Créer**, puis `Ctrl+J`.")).toEqual([
      { genre: "texte", texte: "Cliquez " },
      { genre: "gras", texte: "Créer" },
      { genre: "texte", texte: ", puis " },
      { genre: "code", texte: "Ctrl+J" },
      { genre: "texte", texte: "." },
    ]);
    expect(morceaux("rien")).toEqual([{ genre: "texte", texte: "rien" }]);
  });

  it("cherche sans accents ni casse, tous les mots", () => {
    const sections = decouper(EXEMPLE);
    expect(filtrer(sections, "").length).toBe(3);
    expect(filtrer(sections, "PRIX catalogue").map((s) => s.titre)).toEqual(["Ventes"]);
    expect(filtrer(sections, "réglages").map((s) => s.titre)).toEqual(["Premier démarrage"]);
    expect(filtrer(sections, "introuvable")).toEqual([]);
  });

  it("relie une section à son onglet", () => {
    expect(ongletDe("Ventes")).toBe("ventes");
    expect(ongletDe("Premier démarrage")).toBe("reglages");
    expect(ongletDe("Tutoriel : de Dokos à Cegid Loop")).toBe("tutoriel");
    expect(ongletDe("Assistant IA")).toBeNull();
  });

  it("le vrai guide a ses sections principales", () => {
    const titres = decouper(guideMarkdown).map((s) => s.titre);
    for (const t of ["Ventes", "Import", "Export", "Assistant IA", "Rapprochement des paiements"]) {
      expect(titres).toContain(t);
    }
  });
});
