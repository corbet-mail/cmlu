// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright (C) 2026 Julian Corbet

//! The canonical plan file, byte-compatible with what `cmlp normalize` writes
//! for a collection: pretty JSON, sorted keys, trailing newline.

use serde::Serialize;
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
