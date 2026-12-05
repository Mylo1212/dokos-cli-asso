//! Comparaison d'un nom de client avec le libellé d'un virement : libellés
//! tronqués par la banque (« DUPONT THIB »), civilités et mots bancaires
//! (« VIR INST M OU MME »), fautes de frappe (« NOUVEAUX » / « MOUVEAUX »).

use dokos_core::recherche::normaliser;

/// Mots sans valeur pour reconnaître une personne : opérations bancaires,
/// civilités, liaisons, objets courants des virements.
const MOTS_IGNORES: &[&str] = &[
    "vir",
    "virement",
    "inst",
    "instantane",
    "sepa",
    "recu",
    "emis",
    "prlv",
    "prelevement",
    "cb",
    "carte",
    "chq",
    "cheque",
    "cheques",
    "remise",
    "ref",
    "reference",
    "motif",
    "de",
    "du",
    "des",
    "la",
    "le",
    "les",
    "l",
    "d",
    "au",
    "aux",
    "et",
    "ou",
    "par",
    "pour",
    "en",
    "a",
    "m",
    "mm",
    "mme",
    "mmes",
    "mr",
    "mrs",
    "mlle",
    "melle",
    "mle",
    "mlles",
    "monsieur",
    "madame",
    "mademoiselle",
    "messieurs",
    "dr",
    "famille",
    "fam",
    "frais",
    "scolarite",
    "scolaire",
    "scolarites",
    "adhesion",
    "adhesions",
    "cotisation",
    "facture",
    "fact",
    "fac",
    "paiement",
    "reglement",
    "regl",
    "solde",
    "acompte",
    "mois",
    "janvier",
    "fevrier",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "aout",
    "septembre",
    "octobre",
    "novembre",
    "decembre",
    "sept",
    "oct",
    "nov",
    "dec",
    "janv",
    "fev",
];

/// Mots significatifs d'un texte : normalisés (casse, accents), sans chiffres
/// ni mots ignorés, d'au moins deux lettres.
pub fn mots(texte: &str) -> Vec<String> {
    let mut sortie: Vec<String> = Vec::new();
    for mot in normaliser(texte).split(' ') {
        if mot.chars().count() < 2 || mot.chars().any(|c| c.is_ascii_digit()) || MOTS_IGNORES.contains(&mot) {
            continue;
        }
        if !sortie.iter().any(|m| m == mot) {
            sortie.push(mot.to_owned());
        }
    }
    sortie
}

/// Vrai si le mot du client `nom` et le mot du libellé `libelle` désignent la
/// même chose : identiques, libellé tronqué (au moins quatre lettres), ou une
/// faute de frappe sur un mot d'au moins cinq lettres.
pub fn mot_correspond(nom: &str, libelle: &str) -> bool {
    if nom == libelle {
        return true;
    }
    let (n, l) = (nom.chars().count(), libelle.chars().count());
    if l >= 4 && n > l && nom.starts_with(libelle) {
        return true;
    }
    n >= 5 && l >= 5 && une_faute_au_plus(nom, libelle)
}

/// Mots de `nom` retrouvés dans `libelle`.
pub fn mots_retrouves(nom: &[String], libelle: &[String]) -> usize {
    nom.iter().filter(|n| libelle.iter().any(|l| mot_correspond(n, l))).count()
}

/// Distance d'édition d'au plus 1 : une lettre changée, ajoutée, retirée, ou
/// deux lettres voisines inversées.
fn une_faute_au_plus(a: &str, b: &str) -> bool {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    match a.len().abs_diff(b.len()) {
        0 => {
            let ecarts: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
            match ecarts.as_slice() {
                [] | [_] => true,
                [i, j] => *j == i + 1 && a[*i] == b[*j] && a[*j] == b[*i],
                _ => false,
            }
        }
        1 => {
            let (long, court) = if a.len() > b.len() { (&a, &b) } else { (&b, &a) };
            let debut = long.iter().zip(court.iter()).take_while(|(x, y)| x == y).count();
            long[debut + 1..] == court[debut..]
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mots_du_libelle() {
        assert_eq!(mots("VIR INST M OU MME DUPONT THIB"), ["dupont", "thib"]);
        assert_eq!(mots("VIR M.OU MME FERRAND BENJAM"), ["ferrand", "benjam"]);
        assert_eq!(mots("FRAIS SCOLARITE J.DUVERNOY (OR"), ["duvernoy", "or"]);
        assert_eq!(mots("VIR INST MME MARTINEZ-RIVA JU"), ["martinez", "riva", "ju"]);
        assert_eq!(mots("Amélie GAUTHIER DE LA FERRIERE"), ["amelie", "gauthier", "ferriere"]);
        assert_eq!(mots("CE1 Timothée"), ["timothee"]);
    }

    #[test]
    fn correspondances() {
        assert!(mot_correspond("thibaut", "thib"), "libellé tronqué");
        assert!(mot_correspond("ferriere", "ferri"));
        assert!(!mot_correspond("julie", "ju"), "trop court pour être sûr");
        assert!(mot_correspond("nouveaux", "mouveaux"), "une lettre changée");
        assert!(mot_correspond("bernat", "benrat"), "deux lettres inversées");
        assert!(mot_correspond("fontanel", "fontanel"));
        assert!(!mot_correspond("anne", "anna"), "mot court : pas de faute tolérée");
        assert!(mot_correspond("martin", "martn"), "lettre oubliée");
        assert!(!mot_correspond("thib", "thibaut"), "le nom du client n'est pas tronqué");
        assert_eq!(mots_retrouves(&mots("julie dupont"), &mots("VIR M OU MME DUPONT THIB")), 1);
        assert_eq!(mots_retrouves(&mots("Leslie NOUVEAUX"), &mots("VIR MLE MOUVEAUX LESLIE")), 2);
    }
}
