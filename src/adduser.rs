// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
// Copyright (C) 2026 Julian Corbet

//! Adding a person to the declaration: the id, the checks and the one new
//! line in `users.json`. The file is hand-formatted (one person per line), so
//! it is never re-serialized: exactly one line is inserted.

use crate::build::{self, PersonInfo};
use crate::config::Config;
use crate::decl::{self, Group, Person};
use crate::names;
use std::collections::BTreeSet;
use std::path::Path;

/// What the caller typed.
#[derive(Debug, Default, Clone)]
pub struct NewPerson {
    pub first: String,
    pub last: Option<String>,
    pub id: Option<String>,
    pub display: Option<String>,
    pub email: Option<String>,
    pub groups: Vec<String>,
}

/// A checked new person.
#[derive(Debug)]
pub struct Added {
    pub person: Person,
    pub info: PersonInfo,
    /// The line for `users.json`, without indent and comma.
    pub line: String,
}

fn valid_id(id: &str) -> bool {
    let mut c = id.chars();
    c.next().is_some_and(|f| f.is_ascii_lowercase())
        && c.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// A JSON string, with every non-ASCII character as `\uXXXX`.
pub fn json_string(s: &str) -> String {
    let plain = serde_json::to_string(s).expect("string serializes");
    let mut out = String::with_capacity(plain.len());
    for c in plain.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut b = [0u16; 2];
            for u in c.encode_utf16(&mut b) {
                out.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    out
}

/// The `users.json` line of a person, in the file's style.
pub fn person_line(p: &Person) -> String {
    let groups: Vec<String> = p.groups.iter().map(|g| json_string(g)).collect();
    format!(
        "{{\"id\": {}, \"email\": {}, \"displayName\": {}, \"firstName\": {}, \"lastName\": {}, \"groups\": [{}]}}",
        json_string(&p.id),
        json_string(p.email.as_deref().unwrap_or("")),
        json_string(p.display_name.as_deref().unwrap_or("")),
        json_string(&p.first_name),
        json_string(&p.last_name),
        groups.join(", ")
    )
}

/// Check a new person against the declaration. `Err` holds every problem
/// (the declaration is not touched either way).
pub fn prepare(
    people: &[Person],
    groups: &[Group],
    cfg: &Config,
    new: &NewPerson,
) -> Result<Added, Vec<String>> {
    let mut problems: Vec<String> = Vec::new();
    let first = new.first.trim().to_string();
    let last = new.last.as_deref().unwrap_or("").trim().to_string();

    let mut gs: Vec<String> = new.groups.clone();
    gs.sort();
    gs.dedup();
    for g in &gs {
        if !groups.iter().any(|x| &x.name == g) {
            problems.push(format!("group {g} does not exist in the groups file"));
        }
    }

    // Ids and account names that are taken.
    let before = build::build(people, groups, cfg);
    let mut taken: BTreeSet<String> = BTreeSet::new();
    for p in &before.people {
        taken.insert(p.id.to_ascii_lowercase());
        taken.insert(p.account.to_ascii_lowercase());
    }
    let id = match &new.id {
        Some(id) => {
            if !valid_id(id) {
                problems.push(format!("id {id:?} does not match ^[a-z][a-z0-9]*$"));
            } else if taken.contains(id) {
                problems.push(format!(
                    "id {id} is already taken (an id or an account name)"
                ));
            }
            id.clone()
        }
        None => {
            if last.is_empty() {
                problems.push("--last may be omitted only together with --id".into());
                String::new()
            } else {
                match names::ladder(&first, &last, &|c| taken.contains(c)) {
                    Ok(id) => id,
                    Err(e) => {
                        problems.push(format!("no user name can be derived: {e}; give --id"));
                        String::new()
                    }
                }
            }
        }
    };

    let display = match &new.display {
        Some(d) => d.clone(),
        None if last.is_empty() => first.clone(),
        None => format!("{first} {last}"),
    };

    let mail = gs.contains(&cfg.mail_group);
    let email = match (&new.email, mail) {
        (Some(e), _) => Some(e.clone()),
        (None, true) => {
            match names::computed_locals(&id, &first, &last, &cfg.names.bare_surnames) {
                Ok(l) => Some(format!("{}@{}", l[0], cfg.domain())),
                Err(_) => {
                    problems.push(
                        "no contact address can be derived from the names; give --email".into(),
                    );
                    None
                }
            }
        }
        (None, false) => {
            problems.push(format!(
                "--email is required unless the person is in the mail group {}",
                cfg.mail_group
            ));
            None
        }
    };

    if id.is_empty() {
        return Err(problems);
    }
    let person = Person::new(
        &id,
        &first,
        &last,
        Some(&display).filter(|d| !d.is_empty()).map(String::as_str),
        email.as_deref(),
        &gs,
    );
    let mut all: Vec<Person> = people.to_vec();
    all.push(person.clone());
    all.sort_by(|a, b| a.id.cmp(&b.id));
    let out = build::build(&all, groups, cfg);
    problems.extend(out.problems);
    if !problems.is_empty() {
        return Err(problems);
    }
    let info = out
        .people
        .into_iter()
        .find(|p| p.id == id)
        .expect("the new person is in the output");
    Ok(Added {
        line: person_line(&person),
        person,
        info,
    })
}

/// Insert one person line into the text of `users.json`, keeping the lines
/// sorted by id and every other byte unchanged (except that the comma of
/// the neighbouring line moves when the new line becomes the last one).
pub fn insert_line(text: &str, id: &str, line: &str) -> Result<String, String> {
    if text.trim() == "[]" {
        return Ok(format!("[\n  {line}\n]\n"));
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let shape = "users file is not in the one-person-per-line form";
    let open = lines
        .iter()
        .position(|l| !l.trim().is_empty())
        .filter(|i| lines[*i].trim() == "[")
        .ok_or(shape)?;
    let close = lines
        .iter()
        .rposition(|l| !l.trim().is_empty())
        .filter(|i| *i > open && lines[*i].trim() == "]")
        .ok_or(shape)?;
    let eol = if lines[open].ends_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut ids: Vec<String> = Vec::new();
    for l in &lines[open + 1..close] {
        let body = l.trim().trim_end_matches(',');
        let v: serde_json::Value = serde_json::from_str(body).map_err(|_| shape)?;
        let id = v.get("id").and_then(|v| v.as_str()).ok_or(shape)?;
        ids.push(id.to_string());
    }
    let n = ids.len();
    let pos = ids.iter().position(|x| x.as_str() > id).unwrap_or(n);
    let mut out = String::with_capacity(text.len() + line.len() + 8);
    for l in &lines[..=open] {
        out.push_str(l);
    }
    for (i, l) in lines[open + 1..close].iter().enumerate() {
        if i == pos {
            out.push_str(&format!("  {line},{eol}"));
        }
        if pos == n && i + 1 == n {
            // the old last line gets a comma
            let body = l.trim_end_matches(['\r', '\n']);
            out.push_str(&format!("{body},{eol}"));
        } else {
            out.push_str(l);
        }
    }
    if pos == n {
        out.push_str(&format!("  {line}{eol}"));
    }
    for l in &lines[close..] {
        out.push_str(l);
    }
    // Verify by re-parsing: one more person, the new one among them.
    let old = decl::parse_users(text)?;
    let new = decl::parse_users(&out)?;
    if new.len() != old.len() + 1 || !new.iter().any(|p| p.id == id) {
        return Err("internal error: the inserted line did not parse as expected".into());
    }
    Ok(out)
}

/// Write `text` to `path` atomically: a temp file in the same directory,
/// then a rename. The file mode is kept.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty());
    let dir = dir.unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| format!("{} is not a file path", path.display()))?
        .to_string_lossy();
    let tmp = dir.join(format!(".{name}.cmlu-{}.tmp", std::process::id()));
    let res = (|| -> std::io::Result<()> {
        std::fs::write(&tmp, text)?;
        std::fs::set_permissions(&tmp, std::fs::metadata(path)?.permissions())?;
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("cannot write {}: {e}", path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str =
        "[\n  {\"id\": \"b\", \"groups\": []},\n  {\"id\": \"d\", \"groups\": [\"x\"]}\n]\n";

    #[test]
    fn json_strings_are_ascii() {
        assert_eq!(json_string("Höfli"), "\"H\\u00f6fli\"");
        assert_eq!(json_string("a\"b"), "\"a\\\"b\"");
        assert_eq!(json_string("\u{1F600}"), "\"\\ud83d\\ude00\"");
    }

    #[test]
    fn inserts_at_start_middle_and_end() {
        let l = "{\"id\": \"X\", \"groups\": []}";
        let at = |id| insert_line(FILE, id, &l.replace('X', id)).unwrap();
        assert_eq!(
            at("a"),
            "[\n  {\"id\": \"a\", \"groups\": []},\n  {\"id\": \"b\", \"groups\": []},\n  {\"id\": \"d\", \"groups\": [\"x\"]}\n]\n"
        );
        assert_eq!(
            at("c"),
            "[\n  {\"id\": \"b\", \"groups\": []},\n  {\"id\": \"c\", \"groups\": []},\n  {\"id\": \"d\", \"groups\": [\"x\"]}\n]\n"
        );
        assert_eq!(
            at("e"),
            "[\n  {\"id\": \"b\", \"groups\": []},\n  {\"id\": \"d\", \"groups\": [\"x\"]},\n  {\"id\": \"e\", \"groups\": []}\n]\n"
        );
    }

    #[test]
    fn empty_and_odd_files() {
        let l = "{\"id\": \"a\", \"groups\": []}";
        assert_eq!(
            insert_line("[]\n", "a", l).unwrap(),
            "[\n  {\"id\": \"a\", \"groups\": []}\n]\n"
        );
        assert!(insert_line("{}", "a", l).is_err());
        // two persons on one line are not the supported form
        assert!(insert_line("[\n  {\"id\": \"b\"}, {\"id\": \"c\"}\n]\n", "a", l).is_err());
    }

    #[test]
    fn crlf_is_kept() {
        let f = "[\r\n  {\"id\": \"b\", \"groups\": []}\r\n]\r\n";
        let out = insert_line(f, "c", "{\"id\": \"c\", \"groups\": []}").unwrap();
        assert_eq!(
            out,
            "[\r\n  {\"id\": \"b\", \"groups\": []},\r\n  {\"id\": \"c\", \"groups\": []}\r\n]\r\n"
        );
    }
}
