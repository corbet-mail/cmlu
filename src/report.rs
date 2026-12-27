// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
// Copyright (C) 2026 Julian Corbet

//! Reports over the people of a declaration: the `names` table and the
//! `claims` file. Pure: they take the result of `build::build`.

use crate::build::PersonInfo;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// What `names` shows for a person without an account: the computed and the
/// stored addresses, which are reserved.
fn shown(p: &PersonInfo) -> (Option<&str>, Vec<&str>) {
    if p.mail {
        (
            Some(p.main.as_str()),
            p.addresses.iter().map(String::as_str).collect(),
        )
    } else {
        let all: Vec<&str> = p
            .computed
            .iter()
            .chain(p.extras.iter())
            .map(String::as_str)
            .collect();
        (all.first().copied(), all)
    }
}

/// One tab-separated line per person: id, account (`-` without), main
/// address (`-` without), all addresses (space separated, `-` without),
/// booking names (space separated), and `reserved` for a person without an
/// account (the addresses shown are then only reserved).
pub fn names_text(people: &[PersonInfo]) -> String {
    let mut out = String::new();
    for p in people {
        let (main, all) = shown(p);
        let account = if p.mail { p.account.as_str() } else { "-" };
        let all = if all.is_empty() {
            "-".to_string()
        } else {
            all.join(" ")
        };
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}",
            p.id,
            account,
            main.unwrap_or("-"),
            all,
            p.booking.join(" ")
        ));
        if !p.mail {
            out.push_str("\treserved");
        }
        out.push('\n');
    }
    out
}

/// The same as [`names_text`], as a JSON array (`id`, `account`, `mail`,
/// `main`, `addresses`, `booking`); `account` and `main` are null when absent.
pub fn names_json(people: &[PersonInfo]) -> String {
    #[derive(serde::Serialize)]
    struct Row<'a> {
        id: &'a str,
        account: Option<&'a str>,
        mail: bool,
        main: Option<&'a str>,
        addresses: Vec<&'a str>,
        booking: &'a [String],
    }
    let items: Vec<Row> = people
        .iter()
        .map(|p| {
            let (main, addresses) = shown(p);
            Row {
                id: &p.id,
                account: p.mail.then_some(p.account.as_str()),
                mail: p.mail,
                main,
                addresses,
                booking: &p.booking,
            }
        })
        .collect();
    let mut text = serde_json::to_string_pretty(&items).expect("names serialize");
    text.push('\n');
    text
}

/// The claims file: for every person with an account, the address that is
/// claimed under `claim`.
pub fn claims_json(claim: &str, people: &[PersonInfo]) -> String {
    let users: Map<String, Value> = people
        .iter()
        .filter(|p| p.mail)
        .map(|p| (p.id.clone(), json!(p.account_addr)))
        .collect();
    let mut text =
        serde_json::to_string_pretty(&json!({"claim": claim, "users": users})).expect("claims");
    text.push('\n');
    text
}

/// Compare a claims file with the people. One problem per mismatch.
pub fn claims_check(claim: &str, text: &str, people: &[PersonInfo]) -> Result<Vec<String>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("claims file: {e}"))?;
    let name = v.get("claim").and_then(Value::as_str);
    let Some(Value::Object(users)) = v.get("users") else {
        return Err("claims file: `users` is not an object".into());
    };
    let mut entries: BTreeMap<&str, &Value> = users.iter().map(|(k, v)| (k.as_str(), v)).collect();
    let mut problems = Vec::new();
    if name != Some(claim) {
        problems.push(format!(
            "claims file is for claim {:?}, expected {claim:?}",
            name.unwrap_or("")
        ));
    }
    for p in people {
        let entry = entries.remove(p.id.as_str());
        match (p.mail, entry) {
            (true, None) => problems.push(format!(
                "user {} has an account but no entry in the claims file",
                p.id
            )),
            (false, Some(_)) => problems.push(format!(
                "claims entry {} belongs to a person without an account",
                p.id
            )),
            (true, Some(val)) => match val.as_str() {
                Some(s) if p.addresses.contains(&s.to_ascii_lowercase()) => {}
                Some(s) => problems.push(format!(
                    "claims entry {}: {s} is not an address of the person",
                    p.id
                )),
                None => problems.push(format!("claims entry {}: not a string", p.id)),
            },
            (false, None) => {}
        }
    }
    for id in entries.keys() {
        problems.push(format!(
            "claims entry {id} belongs to a person who is not declared"
        ));
    }
    Ok(problems)
}
