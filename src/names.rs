// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright (C) 2026 Julian Corbet

//! The name rules: how the mail addresses, the booking names and the user
//! name of a person follow from the names of the person. Pure functions, no
//! I/O; everything else in cmlu goes through here.
//!
//! * [`slug`] folds one name to `[a-z0-9-]` or says which character cannot
//!   be folded,
//! * [`first_names`] and [`surname`] split the two name fields,
//! * [`computed_locals`] gives the local parts of the computed addresses,
//! * [`booking_names`] gives the names under which a person is booked,
//! * [`ladder`] proposes a user name for a new person.

/// Fold a name to lowercase ASCII letters, digits and `-`.
///
/// `ä ö ü ß` become `ae oe ue ss`; other Latin letters with diacritics map to
/// their base letters by an explicit table (Latin-1 Supplement, Latin
/// Extended-A, and the comma-below letters of Latin Extended-B). Apostrophes
/// and similar marks are dropped. Any other character (another script,
/// punctuation, whitespace) is an error naming the character.
pub fn slug(s: &str) -> Result<String, String> {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            continue;
        }
        if c == '-' {
            out.push('-');
            continue;
        }
        if matches!(
            c,
            '\'' | '\u{2019}' | '\u{2018}' | '`' | '\u{b4}' | '\u{2bc}'
        ) {
            continue;
        }
        let lower: Vec<char> = if c == '\u{130}' {
            vec!['i']
        } else {
            c.to_lowercase().collect()
        };
        for l in lower {
            if l.is_ascii_alphanumeric() {
                out.push(l);
            } else if let Some(t) = fold(l) {
                out.push_str(t);
            } else {
                return Err(format!(
                    "character {c:?} (U+{:04X}) is not computable",
                    c as u32
                ));
            }
        }
    }
    Ok(out)
}

/// Lowercase non-ASCII Latin letters to ASCII.
fn fold(c: char) -> Option<&'static str> {
    Some(match c {
        // Latin-1 Supplement
        'ä' => "ae",
        'ö' => "oe",
        'ü' => "ue",
        'ß' => "ss",
        'à' | 'á' | 'â' | 'ã' | 'å' => "a",
        'æ' => "ae",
        'ç' => "c",
        'è' | 'é' | 'ê' | 'ë' => "e",
        'ì' | 'í' | 'î' | 'ï' => "i",
        'ð' => "d",
        'ñ' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ø' => "o",
        'ù' | 'ú' | 'û' => "u",
        'ý' | 'ÿ' => "y",
        'þ' => "th",
        // Latin Extended-A
        'ā' | 'ă' | 'ą' => "a",
        'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' => "d",
        'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĳ' => "ij",
        'ĵ' => "j",
        'ķ' | 'ĸ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ń' | 'ņ' | 'ň' | 'ŉ' => "n",
        'ŋ' => "ng",
        'ō' | 'ŏ' | 'ő' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ſ' => "s",
        'ţ' | 'ť' | 'ŧ' => "t",
        'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        // Latin Extended-B: comma-below letters
        'ș' => "s",
        'ț' => "t",
        _ => return None,
    })
}

/// An initial: a token that ends with `.`, or has exactly one letter.
fn is_initial(token: &str) -> bool {
    token.ends_with('.') || token.chars().filter(|c| c.is_alphabetic()).count() == 1
}

fn has_alnum(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_alphanumeric())
}

/// The first names of a `firstName` field, in order, without duplicates.
/// Initials give nothing; a hyphenated name gives the whole name and then
/// each part (a part of one letter is skipped).
pub fn first_names(first: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    let add = |s: String, out: &mut Vec<String>| {
        // a stray hyphen at either end ("Anna-") is not part of the name
        let s = s.trim_matches('-').to_string();
        if has_alnum(&s) && !out.contains(&s) {
            out.push(s);
        }
    };
    for tok in first.split_whitespace() {
        if is_initial(tok) {
            continue;
        }
        add(slug(tok)?, &mut out);
        if tok.contains('-') {
            for part in tok.split('-') {
                if part.chars().count() <= 1 {
                    continue;
                }
                add(slug(part)?, &mut out);
            }
        }
    }
    Ok(out)
}

/// The surname of a `lastName` field: whitespace removed, hyphens kept. A
/// surname made of initials only is empty.
pub fn surname(last: &str) -> Result<String, String> {
    let toks: Vec<&str> = last.split_whitespace().collect();
    if toks.iter().all(|t| is_initial(t)) {
        return Ok(String::new());
    }
    let s = slug(&toks.concat())?;
    let s = s.trim_matches('-').to_string();
    Ok(if has_alnum(&s) { s } else { String::new() })
}

/// Normalize a configured bare surname the way a declared one is.
pub fn normalize_surname(s: &str) -> Result<String, String> {
    slug(&s.split_whitespace().collect::<String>())
}

fn blank(s: &str) -> bool {
    s.trim().is_empty()
}

/// The local parts of the computed addresses of a person, in order. `bare`
/// holds normalized surnames. `Err` says why nothing is computable.
///
/// A person whose two name fields are both blank (a handle) gets the id. A
/// person with first names but no surname gets the id. A person whose fields
/// hold only initials, or only a surname, or a name that cannot be folded,
/// gets nothing.
pub fn computed_locals(
    id: &str,
    first: &str,
    last: &str,
    bare: &[String],
) -> Result<Vec<String>, String> {
    let id = id.to_ascii_lowercase();
    if blank(first) && blank(last) {
        return Ok(vec![id]);
    }
    let names = first_names(first)?;
    let sur = surname(last)?;
    if names.is_empty() {
        return Err("no first name".into());
    }
    if sur.is_empty() {
        return Ok(vec![id]);
    }
    if bare.contains(&sur) {
        return Ok(names);
    }
    Ok(names.iter().map(|n| format!("{n}.{sur}")).collect())
}

/// The names under which a person is booked: every first name for a bare
/// surname, the id for everyone else.
pub fn booking_names(id: &str, first: &str, last: &str, bare: &[String]) -> Vec<String> {
    let id = id.to_ascii_lowercase();
    match (first_names(first), surname(last)) {
        (Ok(names), Ok(sur)) if !names.is_empty() && !sur.is_empty() && bare.contains(&sur) => {
            names
        }
        _ => vec![id],
    }
}

fn letters(s: &str) -> String {
    s.chars().filter(char::is_ascii_lowercase).collect()
}

/// The user name for a new person: the first candidate of the ladder that
/// `taken` does not reject. Needs a surname.
///
/// With B the first first-name token up to its first hyphen, P the first
/// letter of the next first-name part (second part of a hyphenated first
/// token, else the second token) and L the surname (letters only):
/// `B+L0`, `B+P+L0`, then `B+[P]+L[..k]` for k = 2.., then `B+L0+n`, n = 2...
pub fn ladder(first: &str, last: &str, taken: &dyn Fn(&str) -> bool) -> Result<String, String> {
    let toks: Vec<&str> = first.split_whitespace().collect();
    let Some(t0) = toks.first() else {
        return Err("no first name".into());
    };
    let mut parts = t0.split('-');
    let b = letters(&slug(parts.next().unwrap_or(""))?);
    if b.is_empty() {
        return Err("first name is empty or not computable".into());
    }
    let next_part = match parts.next().filter(|p| !p.is_empty()) {
        Some(p) => Some(p),
        None => toks.get(1).copied(),
    };
    let p = next_part
        .and_then(|t| slug(t.trim_end_matches('.')).ok())
        .and_then(|s| letters(&s).chars().next());
    let l = letters(&surname(last)?);
    let Some(l0) = l.chars().next() else {
        return Err("no surname: give an id".into());
    };
    let mut cands = vec![format!("{b}{l0}")];
    if let Some(p) = p {
        cands.push(format!("{b}{p}{l0}"));
    }
    let pre = format!("{b}{}", p.map(String::from).unwrap_or_default());
    for k in 2..=l.len() {
        cands.push(format!("{pre}{}", &l[..k]));
    }
    for c in cands {
        if !taken(&c) {
            return Ok(c);
        }
    }
    let mut n = 2u64;
    loop {
        let c = format!("{b}{l0}{n}");
        if !taken(&c) {
            return Ok(c);
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }
    fn bare() -> Vec<String> {
        s(&["corbet"])
    }

    #[test]
    fn slug_folds_umlauts_and_sharp_s() {
        assert_eq!(slug("Müller").unwrap(), "mueller");
        assert_eq!(slug("Hörle").unwrap(), "hoerle");
        assert_eq!(slug("ÄÖÜ").unwrap(), "aeoeue");
        assert_eq!(slug("Strauß").unwrap(), "strauss");
        assert_eq!(
            slug("Müller-Lüdenscheidt").unwrap(),
            "mueller-luedenscheidt"
        );
    }

    #[test]
    fn slug_folds_accents() {
        for (i, o) in [
            ("é", "e"),
            ("Çelik", "celik"),
            ("Núñez", "nunez"),
            ("Åberg", "aberg"),
            ("Øster", "oster"),
            ("Æther", "aether"),
            ("Cœur", "coeur"),
            ("Łukasz", "lukasz"),
            ("Đorđe", "dorde"),
            ("Šimek", "simek"),
            ("Žižek", "zizek"),
            ("Erdős", "erdos"),
            ("Ürgüplü", "uergueplue"),
            ("Balğ", "balg"),
            ("ırmak", "irmak"),
            ("İstanbul", "istanbul"),
            ("Mircea Ș", "mircea s"),
            ("Ţară", "tara"),
            ("Þór", "thor"),
            ("Ÿ", "y"),
            ("Ĳ", "ij"),
        ] {
            let i = i.replace(' ', "");
            let o = o.replace(' ', "");
            assert_eq!(slug(&i).unwrap(), o, "{i}");
        }
    }

    #[test]
    fn slug_drops_apostrophes_and_keeps_hyphens() {
        assert_eq!(slug("O'Brien").unwrap(), "obrien");
        assert_eq!(slug("O’Brien").unwrap(), "obrien");
        assert_eq!(slug("D`Arc").unwrap(), "darc");
        assert_eq!(slug("D´Arc").unwrap(), "darc");
        assert_eq!(slug("Lisa-Marie").unwrap(), "lisa-marie");
        assert_eq!(slug("R2D2").unwrap(), "r2d2");
    }

    #[test]
    fn stray_hyphens_are_not_part_of_a_name() {
        assert_eq!(first_names("Anna- -Lena").unwrap(), s(&["anna", "lena"]));
        assert_eq!(surname("Meier-").unwrap(), "meier");
        assert_eq!(surname("-").unwrap(), "");
    }

    #[test]
    fn slug_rejects_other_characters() {
        let e = slug("Иван").unwrap_err();
        assert!(e.contains("И") && e.contains("U+0418"), "{e}");
        assert!(slug("a.b").unwrap_err().contains("'.'"));
        assert!(slug("a b").is_err());
        assert!(slug("李").is_err());
    }

    #[test]
    fn first_names_examples() {
        assert_eq!(
            first_names("Julian Yves Richard").unwrap(),
            s(&["julian", "yves", "richard"])
        );
        assert_eq!(
            first_names("Julian Y. Richard").unwrap(),
            s(&["julian", "richard"])
        );
        assert_eq!(
            first_names("Lisa-Marie").unwrap(),
            s(&["lisa-marie", "lisa", "marie"])
        );
        assert_eq!(
            first_names("Hans-Peter").unwrap(),
            s(&["hans-peter", "hans", "peter"])
        );
        assert_eq!(first_names("J.").unwrap(), Vec::<String>::new());
        assert_eq!(first_names("").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn first_names_initials_duplicates_and_parts() {
        // a bare letter is an initial too
        assert_eq!(first_names("Anna B Carla").unwrap(), s(&["anna", "carla"]));
        // duplicates keep the first occurrence
        assert_eq!(
            first_names("Anna Marie Anna-Marie").unwrap(),
            s(&["anna", "marie", "anna-marie"])
        );
        assert_eq!(first_names("Jo Jo").unwrap(), s(&["jo"]));
        // single-letter parts of a hyphenated name are skipped
        assert_eq!(first_names("Jean-P").unwrap(), s(&["jean-p", "jean"]));
        // umlauts and accents
        assert_eq!(
            first_names("Jürgen Éloïse").unwrap(),
            s(&["juergen", "eloise"])
        );
        // whitespace of any kind and length
        assert_eq!(first_names("  Ann \t Bea ").unwrap(), s(&["ann", "bea"]));
    }

    #[test]
    fn first_names_non_latin_is_an_error() {
        assert!(first_names("Иван").is_err());
        // an initial in another script gives nothing and no error
        assert_eq!(first_names("Ж.").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn surname_rules() {
        assert_eq!(surname("de la Cruz").unwrap(), "delacruz");
        assert_eq!(surname("von Arx").unwrap(), "vonarx");
        assert_eq!(
            surname("Müller-Lüdenscheidt").unwrap(),
            "mueller-luedenscheidt"
        );
        assert_eq!(surname("O'Brien").unwrap(), "obrien");
        assert_eq!(surname("C.").unwrap(), "");
        assert_eq!(surname("").unwrap(), "");
        assert_eq!(surname("  ").unwrap(), "");
        assert_eq!(surname("Smith Jones").unwrap(), "smithjones");
        assert!(surname("Иванов").is_err());
    }

    #[test]
    fn computed_for_the_known_people() {
        let c = |id, f, l| computed_locals(id, f, l, &bare());
        assert_eq!(
            c("richc", "Julian Yves Richard", "Corbet").unwrap(),
            s(&["julian", "yves", "richard"])
        );
        assert_eq!(
            c("lisah", "Lisa-Marie", "Hörle").unwrap(),
            s(&["lisa-marie.hoerle", "lisa.hoerle", "marie.hoerle"])
        );
        assert_eq!(
            c("carmenb", "Carmen", "Barmettler").unwrap(),
            s(&["carmen.barmettler"])
        );
        assert_eq!(c("testuser", "Test", "User").unwrap(), s(&["test.user"]));
        assert_eq!(
            c("cornelc", "Cornelius", "Corbet").unwrap(),
            s(&["cornelius"])
        );
    }

    #[test]
    fn computed_for_handles_and_gaps() {
        let c = |id, f, l| computed_locals(id, f, l, &bare());
        // a handle
        assert_eq!(c("foxgirl", "", "").unwrap(), s(&["foxgirl"]));
        assert_eq!(c("FoxGirl", " ", "").unwrap(), s(&["foxgirl"]));
        // first names but no surname (or initials only)
        assert_eq!(c("cm", "Cher", "").unwrap(), s(&["cm"]));
        assert_eq!(c("cm", "Cher", "C.").unwrap(), s(&["cm"]));
        // no first name: initials only, or surname only
        assert!(c("admin", "J.", "C.").is_err());
        assert!(c("x", "", "Corbet").is_err());
        assert!(c("x", "J.", "Corbet").is_err());
        // not computable
        let e = c("x", "Иван", "Иванов").unwrap_err();
        assert!(e.contains("not computable"), "{e}");
        assert!(c("x", "Ivan", "Иванов").is_err());
        // bare is compared in normalized form, particles included
        let b = s(&["delacruz"]);
        assert_eq!(
            computed_locals("a", "Ana", "de la Cruz", &b).unwrap(),
            s(&["ana"])
        );
        assert_eq!(
            computed_locals("a", "Ana", "de la Cruz", &[]).unwrap(),
            s(&["ana.delacruz"])
        );
        assert_eq!(
            computed_locals("a", "Hans Peter", "von Arx", &[]).unwrap(),
            s(&["hans.vonarx", "peter.vonarx"])
        );
        assert_eq!(
            computed_locals("a", "Pat", "O'Brien", &[]).unwrap(),
            s(&["pat.obrien"])
        );
    }

    #[test]
    fn bare_surname_normalization() {
        assert_eq!(normalize_surname("Corbet").unwrap(), "corbet");
        assert_eq!(normalize_surname("de la Cruz").unwrap(), "delacruz");
        assert_eq!(normalize_surname("Müller").unwrap(), "mueller");
        assert!(normalize_surname("Иванов").is_err());
    }

    #[test]
    fn booking_names_rules() {
        let b = |id, f, l| booking_names(id, f, l, &bare());
        assert_eq!(
            b("richc", "Julian Yves Richard", "Corbet"),
            s(&["julian", "yves", "richard"])
        );
        assert_eq!(b("cornelc", "Cornelius", "Corbet"), s(&["cornelius"]));
        assert_eq!(b("lisah", "Lisa-Marie", "Hörle"), s(&["lisah"]));
        assert_eq!(b("admin", "J.", "C."), s(&["admin"]));
        assert_eq!(b("foxgirl", "", ""), s(&["foxgirl"]));
        // a bare surname without a first name falls back to the id
        assert_eq!(b("zed", "", "Corbet"), s(&["zed"]));
    }

    fn free(taken: &'static [&'static str]) -> impl Fn(&str) -> bool {
        move |c| taken.contains(&c)
    }

    #[test]
    fn ladder_free_and_taken() {
        let l = |f, la, t: &'static [&'static str]| ladder(f, la, &free(t)).unwrap();
        assert_eq!(l("Hans-Peter", "Müller", &[]), "hansm");
        assert_eq!(l("Hans-Peter", "Müller", &["hansm"]), "hanspm");
        assert_eq!(l("Hans-Peter", "Müller", &["hansm", "hanspm"]), "hanspmu");
        assert_eq!(
            l("Hans-Peter", "Müller", &["hansm", "hanspm", "hanspmu"]),
            "hanspmue"
        );
        // the second token gives P too, an initial counts
        assert_eq!(l("Hans Peter", "Müller", &["hansm"]), "hanspm");
        assert_eq!(l("Hans Y.", "Müller", &["hansm"]), "hansym");
        // a single first name has no P: the surname grows
        assert_eq!(l("Hans", "Müller", &["hansm"]), "hansmu");
        assert_eq!(l("Hans", "Müller", &["hansm", "hansmu"]), "hansmue");
    }

    #[test]
    fn ladder_numbers_when_the_surname_is_used_up() {
        let l = |t: &'static [&'static str]| ladder("Al", "Xu", &free(t)).unwrap();
        assert_eq!(l(&[]), "alx");
        assert_eq!(l(&["alx"]), "alxu");
        assert_eq!(l(&["alx", "alxu"]), "alx2");
        assert_eq!(l(&["alx", "alxu", "alx2", "alx3"]), "alx4");
        // with P the numbers still go without it
        assert_eq!(
            ladder("Al Bo", "Xu", &free(&["alx", "albx", "albxu"])).unwrap(),
            "alx2"
        );
    }

    #[test]
    fn ladder_letters_only_and_errors() {
        // hyphens and apostrophes of the surname are dropped, accents folded
        assert_eq!(
            ladder("Åsa", "O'Brien-Lüdenscheidt", &free(&["asao"])).unwrap(),
            "asaob"
        );
        assert_eq!(ladder("Anne", "d'Arc", &free(&[])).unwrap(), "anned");
        // the first token's first hyphen part only
        assert_eq!(ladder("Lisa-Marie", "Hörle", &free(&[])).unwrap(), "lisah");
        assert!(ladder("", "X", &free(&[])).is_err());
        assert!(ladder("Иван", "X", &free(&[])).is_err());
        assert!(ladder("Ivan", "", &free(&[])).is_err());
        assert!(ladder("Ivan", "C.", &free(&[])).is_err());
        // a non-computable second token is no P
        assert_eq!(
            ladder("Ivan Иван", "Xu", &free(&["ivanx"])).unwrap(),
            "ivanxu"
        );
    }
}
