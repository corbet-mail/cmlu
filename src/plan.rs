// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
// Copyright (C) 2026 Julian Corbet

//! The canonical plan file, byte-compatible with what `cmlp normalize` writes
//! for a collection: pretty JSON, sorted keys, trailing newline.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Serialize)]
struct PlanFile<'a> {
    object: &'a str,
    #[serde(rename = "matchOn")]
    match_on: &'a [&'a str],
    items: &'a BTreeMap<String, Value>,
}

/// The text of `Account.json`: items keyed `name|domain`.
pub fn account_file_text(items: &BTreeMap<String, Value>) -> String {
    let pf = PlanFile {
        object: "Account",
        match_on: &["name", "domainId"],
        items,
    };
    // serde_json maps are sorted (no `preserve_order`), so this is canonical.
    let mut text = serde_json::to_string_pretty(&pf).expect("plan serializes");
    text.push('\n');
    text
}

/// Write `Account.json` into `dir` (created when missing). Nothing else in
/// `dir` is touched.
pub fn write_accounts(dir: &Path, items: &BTreeMap<String, Value>) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let path = dir.join("Account.json");
    std::fs::write(&path, account_file_text(items))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[derive(Deserialize)]
struct ServerFile {
    object: String,
    items: BTreeMap<String, Value>,
}

/// An account that exists on the server (from a cmlp-normalized plan).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ServerAccount {
    pub name: String,
    pub domain: String,
    pub kind: String,
}

/// Read `Account.json` of a server plan directory.
pub fn read_server_accounts(dir: &Path) -> Result<Vec<ServerAccount>, String> {
    let path = dir.join("Account.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    server_accounts(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn server_accounts(text: &str) -> Result<Vec<ServerAccount>, String> {
    let f: ServerFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if f.object != "Account" {
        return Err(format!("object is {}, expected Account", f.object));
    }
    let mut out = Vec::new();
    for (key, v) in f.items {
        let Some((name, domain)) = key.split_once('|') else {
            return Err(format!("item {key:?} is not of the form name|domain"));
        };
        let kind = v.get("@type").and_then(Value::as_str).unwrap_or("?");
        out.push(ServerAccount {
            name: name.to_string(),
            domain: domain.to_string(),
            kind: kind.to_string(),
        });
    }
    out.sort();
    Ok(out)
}

/// Accounts on the server that are neither generated nor left alone, as
/// `name<TAB>domain<TAB>type` lines (sorted, one per account).
pub fn prune_list(
    server: &[ServerAccount],
    items: &BTreeMap<String, Value>,
    leave_alone: &[String],
) -> String {
    let mut text = String::new();
    for a in server {
        let key = format!("{}@{}", a.name, a.domain).to_ascii_lowercase();
        let declared = items
            .keys()
            .any(|k| k.replace('|', "@").to_ascii_lowercase() == key);
        if declared || leave_alone.contains(&key) {
            continue;
        }
        text.push_str(&format!("{}\t{}\t{}\n", a.name, a.domain, a.kind));
    }
    text
}

/// The domain of a `<ref:Domain:x>` reference, lowercased.
fn domain_of_ref(r: &str) -> Option<String> {
    let d = r.strip_prefix("<ref:Domain:")?.strip_suffix('>')?;
    (!d.is_empty()).then(|| d.to_ascii_lowercase())
}

/// Every address of every account in the text of an `Account.json`, mapped to
/// the account (`name@domain`, lowercase) that answers to it. An account
/// answers to `name@domain` and to each of its aliases.
pub fn account_addresses(text: &str) -> Result<BTreeMap<String, String>, String> {
    let f: ServerFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if f.object != "Account" {
        return Err(format!("object is {}, expected Account", f.object));
    }
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for (key, v) in f.items {
        let Some((name, domain)) = key.split_once('|') else {
            return Err(format!("item {key:?} is not of the form name|domain"));
        };
        let account = format!("{name}@{domain}").to_ascii_lowercase();
        let mut addrs = vec![account.clone()];
        if let Some(Value::Object(aliases)) = v.get("aliases") {
            for (i, a) in aliases {
                let n = a.get("name").and_then(Value::as_str);
                let d = a
                    .get("domainId")
                    .and_then(Value::as_str)
                    .and_then(domain_of_ref);
                let (Some(n), Some(d)) = (n, d) else {
                    return Err(format!(
                        "account {account}: alias {i} has no name or no <ref:Domain:x> domainId"
                    ));
                };
                addrs.push(format!("{n}@{d}").to_ascii_lowercase());
            }
        }
        for a in addrs {
            if let Some(other) = out.insert(a.clone(), account.clone()) {
                if other != account {
                    return Err(format!("address {a} belongs to both {other} and {account}"));
                }
            }
        }
    }
    Ok(out)
}

/// A plan given as a directory holding `Account.json`, or as the file.
pub fn read_account_addresses(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let file = if path.is_dir() {
        path.join("Account.json")
    } else {
        path.to_path_buf()
    };
    let text = std::fs::read_to_string(&file)
        .map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    account_addresses(&text).map_err(|e| format!("{}: {e}", file.display()))
}

/// The result of comparing two plans.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Keep {
    pub problems: Vec<String>,
    pub kept: usize,
    pub added: usize,
    pub released: usize,
}

/// Every address of `base` must still be on the same account in `new`,
/// unless it is in `release`. New addresses are fine.
pub fn keep(
    base: &BTreeMap<String, String>,
    new: &BTreeMap<String, String>,
    release: &[String],
) -> Keep {
    let release: Vec<String> = release
        .iter()
        .map(|r| r.trim().to_ascii_lowercase())
        .collect();
    let mut k = Keep::default();
    for (addr, account) in base {
        match new.get(addr) {
            Some(a) if a == account => k.kept += 1,
            _ if release.contains(addr) => k.released += 1,
            Some(a) => k.problems.push(format!(
                "address {addr} of account {account} moved to account {a}"
            )),
            None => k
                .problems
                .push(format!("address {addr} of account {account} is gone")),
        }
    }
    k.added = new.keys().filter(|a| !base.contains_key(*a)).count();
    k
}
