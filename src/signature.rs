// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
// Copyright (C) 2026 Julian Corbet

//! Signatures generated from the declaration. Nobody types one.
//!
//! Per mail address of the generated accounts (`build::Output`): the sender
//! name (when the configuration fixes one), a text signature and an HTML
//! signature. Both are made from ONE layout in the configuration
//! (`[signature]`) and the attributes of the person the address belongs to:
//!
//! * a team address (an address of a `Group` account) carries the data of
//!   the configured owner and the team name,
//! * a person's own address carries that person's data,
//! * an item appears only when all its attributes have a value, a line
//!   without an item is dropped, so a person with a bare username still gets
//!   a signature: the name line,
//! * the sender name of a person's own address is the name the configuration
//!   fixes for it; else, unless the address is `sign_in_only`, the first name
//!   field as it stands (several first names are not split) and the last
//!   name; when a part is missing the display name, else what there is of
//!   the names, else the username. The name line shows the sender name; a
//!   `sign_in_only` address has no sender name and shows the display name,
//!   else first and last name, else the username,
//! * the booking line comes from `signature.booking`: one link rule and the
//!   list of people who have a booking page.

use crate::build::{Output, PersonInfo};
use crate::config::{Config, Layout, SignatureCfg};
use crate::decl::{Attrs, Person};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// The attributes of a person that a layout may use (flat string attributes
/// of the declaration).
pub const ATTRS: [&str; 8] = [
    "phone", "place", "signal", "threema", "whatsapp", "telegram", "matrix", "linkedin",
];

/// Not stored: made from the link rule in the configuration.
const BOOKING: &str = "booking";

/// One address's signature. `name` is the sender name the configuration
/// fixes for the address; `None` leaves the sender name alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    pub name: Option<String>,
    pub text: String,
    pub html: String,
}

#[derive(Debug, Default)]
pub struct Signatures {
    /// Keyed by the lowercase address.
    pub items: BTreeMap<String, Signature>,
    pub problems: Vec<String>,
}

pub type Data = BTreeMap<&'static str, String>;

fn known(attr: &str) -> Option<&'static str> {
    ATTRS
        .iter()
        .chain([&BOOKING])
        .find(|a| **a == attr)
        .copied()
}

/// The format of a stored value. The links of the layout are built from it,
/// so a value that does not fit is a problem, never a broken link.
fn valid(attr: &str, v: &str) -> bool {
    let chars = v.chars().count();
    let all = |f: fn(char) -> bool| v.chars().all(f);
    match attr {
        "phone" | "signal" | "whatsapp" => {
            let Some(rest) = v.strip_prefix('+') else {
                return false;
            };
            (8..=20).contains(&rest.chars().count())
                && rest.starts_with(|c: char| c.is_ascii_digit())
                && rest.ends_with(|c: char| c.is_ascii_digit())
                && rest.chars().all(|c| c.is_ascii_digit() || c == ' ')
        }
        "place" => (1..=60).contains(&chars) && !v.contains(['<', '>', '{', '}', '\n', '\r']),
        "threema" => chars == 8 && all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()),
        "telegram" => (5..=32).contains(&chars) && all(|c| c.is_ascii_alphanumeric() || c == '_'),
        "matrix" => v
            .strip_prefix('@')
            .and_then(|r| r.split_once(':'))
            .is_some_and(|(local, host)| {
                !local.is_empty()
                    && !host.is_empty()
                    && local.chars().all(|c| {
                        c.is_ascii_lowercase() || c.is_ascii_digit() || "._=/+-".contains(c)
                    })
                    && host
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || ".-".contains(c))
            }),
        "linkedin" => {
            (3..=100).contains(&chars)
                && all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '%' || c == '-')
        }
        _ => false,
    }
}

/// A link made by the booking rule must be one plain https address.
fn valid_link(l: &str) -> bool {
    l.strip_prefix("https://").is_some_and(|r| {
        !r.is_empty() && !r.chars().any(|c| c.is_whitespace() || "<>\"{}".contains(c))
    })
}

/// `{attr}`, `{attr:form}` and `{name}` inside a wording: (start, end, attr, form).
fn placeholders(t: &str) -> Vec<(usize, usize, &str, Option<&str>)> {
    let word = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_');
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = t[from..].find('{') {
        let start = from + i;
        let Some(j) = t[start..].find('}') else { break };
        let end = start + j + 1;
        let inner = &t[start + 1..end - 1];
        let (attr, form) = match inner.split_once(':') {
            Some((a, f)) => (a, Some(f)),
            None => (inner, None),
        };
        if word(attr) && form.map_or(true, word) {
            out.push((start, end, attr, form));
            from = end;
        } else {
            from = start + 1;
        }
    }
    out
}

fn layout_problems(kind: &str, l: &Layout, out: &mut Vec<String>) {
    let at = format!("signature.{kind}");
    if l.lines.is_empty() {
        out.push(format!("{at}: `lines` must not be empty"));
    }
    for line in &l.lines {
        if kind == "html" && !line.wrap.as_deref().is_some_and(|w| w.contains("{}")) {
            out.push(format!("{at}: every line needs a `wrap` with {{}}"));
        }
        for item in &line.items {
            for a in &item.attrs {
                if known(a).is_none() {
                    out.push(format!("{at}: item uses the unknown attribute {a:?}"));
                }
            }
            if item.t.trim().is_empty() {
                out.push(format!("{at}: an item has no wording `t`"));
            }
            if item.t.to_ascii_lowercase().contains("<img") {
                out.push(format!("{at}: an item carries an image"));
            }
            for (_, _, attr, form) in placeholders(&item.t) {
                if attr != "name" && known(attr).is_none() {
                    out.push(format!("{at}: wording uses {{{attr}}}, not an attribute"));
                } else if attr != "name" && !item.attrs.iter().any(|a| a == attr) {
                    out.push(format!(
                        "{at}: wording uses {{{attr}}} but the item does not list it in `attrs` (it would not drop)"
                    ));
                }
                if !matches!(form, None | Some("url") | Some("e164")) {
                    out.push(format!("{at}: wording uses the unknown form {form:?}"));
                }
            }
            if let Some(s) = &item.same {
                if kind != "text" || known(&s.with).is_none() || s.label.is_empty() {
                    out.push(format!(
                        "{at}: `same` is for text items, with `with` (an attribute) and a `label`"
                    ));
                }
                if item.attrs.is_empty() {
                    out.push(format!("{at}: a `same` item needs an attribute"));
                }
            }
        }
    }
}

/// Problems of the configuration alone: the layouts and the booking rule.
pub fn config_problems(c: &SignatureCfg) -> Vec<String> {
    let mut out = Vec::new();
    layout_problems("text", &c.text, &mut out);
    layout_problems("html", &c.html, &mut out);
    if !valid_link(&c.booking.link.replace("{booking}", "x")) {
        out.push(format!(
            "signature.booking.link {:?} is not an https link ({{booking}} is the only placeholder)",
            c.booking.link
        ));
    }
    out
}

fn e164(v: &str) -> String {
    format!(
        "+{}",
        v.chars().filter(char::is_ascii_digit).collect::<String>()
    )
}

/// Percent-encoding that keeps what a link may carry.
fn url_form(v: &str) -> String {
    let mut s = String::new();
    for b in v.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~@:+/?=&#%".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

fn escape(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

/// The attribute values of the placeholders of one item; `{name}` is `name`.
fn fill(t: &str, data: &Data, name: &str, html: bool) -> String {
    let mut out = String::new();
    let mut at = 0;
    for (start, end, attr, form) in placeholders(t) {
        out.push_str(&t[at..start]);
        at = end;
        if attr == "name" {
            out.push_str(&if html { escape(name) } else { name.to_string() });
            continue;
        }
        let v = data.get(attr).map(String::as_str).unwrap_or_default();
        let v = match form {
            Some("url") => url_form(v),
            Some("e164") => e164(v),
            _ => v.to_string(),
        };
        out.push_str(&if html { escape(&v) } else { v });
    }
    out.push_str(&t[at..]);
    out
}

fn present(attrs: &[String], data: &Data) -> bool {
    attrs.iter().all(|a| data.contains_key(a.as_str()))
}

pub fn render_html(l: &Layout, data: &Data, name: &str) -> String {
    let mut out = String::new();
    for line in &l.lines {
        let parts: Vec<String> = line
            .items
            .iter()
            .filter(|i| present(&i.attrs, data))
            .map(|i| fill(&i.t, data, name, true))
            .collect();
        if !parts.is_empty() {
            let wrap = line.wrap.as_deref().unwrap_or("{}");
            out.push_str(&wrap.replace("{}", &parts.join(&l.sep)));
        }
    }
    out
}

pub fn render_text(l: &Layout, data: &Data, name: &str) -> String {
    let mut lines = Vec::new();
    for line in &l.lines {
        // None stands for the merged item, where the first merged one was
        let mut parts: Vec<Option<String>> = Vec::new();
        let mut same: Vec<&str> = Vec::new();
        for i in line.items.iter().filter(|i| present(&i.attrs, data)) {
            let merge = i.same.as_ref().filter(|s| {
                data.get(s.with.as_str())
                    .zip(i.attrs.first().and_then(|a| data.get(a.as_str())))
                    .is_some_and(|(w, v)| e164(w) == e164(v))
            });
            match merge {
                Some(s) => {
                    if same.is_empty() {
                        parts.push(None);
                    }
                    same.push(&s.label);
                }
                None => parts.push(Some(fill(&i.t, data, name, false))),
            }
        }
        if parts.is_empty() {
            continue;
        }
        let merged = format!(
            "{}{}",
            same.join(", "),
            line.same_suffix.as_deref().unwrap_or("")
        );
        let parts: Vec<String> = parts
            .into_iter()
            .map(|p| p.unwrap_or_else(|| merged.clone()))
            .collect();
        lines.push(parts.join(&l.sep));
    }
    lines.join("\n")
}

/// The name a person's own address sends as: the first name field as it
/// stands, then the last name; when either is missing the display name, else
/// the names there are, else the username.
pub fn sender_name(p: &Person) -> String {
    let (first, last) = (p.first_name.trim(), p.last_name.trim());
    if !first.is_empty() && !last.is_empty() {
        return format!("{first} {last}");
    }
    person_name(p)
}

/// The shown name of a person: display name, else first and last name, else
/// the username.
pub fn person_name(p: &Person) -> String {
    let shown = p.display_name.as_deref().unwrap_or("").trim();
    if !shown.is_empty() {
        return shown.to_string();
    }
    let full = [p.first_name.trim(), p.last_name.trim()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    if full.is_empty() {
        p.id.clone()
    } else {
        full
    }
}

/// The stored attributes of a person (problems for a value that does not
/// fit its format), plus the booking link when the person has a page.
fn data_of(
    p: &Person,
    info: Option<&PersonInfo>,
    c: &SignatureCfg,
    problems: &mut Vec<String>,
) -> Data {
    let mut d = Data::new();
    for a in ATTRS {
        match p.attr(a) {
            Err(m) => problems.push(m),
            Ok(None) => {}
            Ok(Some(v)) if valid(a, v) => {
                d.insert(a, v.to_string());
            }
            Ok(Some(v)) => problems.push(format!(
                "{}: {a} {v:?} does not have the format of a {a}",
                p.label()
            )),
        }
    }
    if c.booking.people.contains(&p.id) {
        if let Some(name) = info.and_then(|i| i.booking.first()) {
            let link = c.booking.link.replace("{booking}", name);
            if valid_link(&link) {
                d.insert(BOOKING, link);
            } else {
                problems.push(format!(
                    "{}: the booking link {link:?} is not an https link",
                    p.label()
                ));
            }
        }
    }
    d
}

/// The addresses of an account object: its name plus its enabled aliases.
fn addresses(cfg: &Config, key: &str, v: &Value) -> Vec<String> {
    let (name, domain) = key.split_once('|').unwrap_or((key, ""));
    let mut out = vec![format!("{name}@{domain}").to_ascii_lowercase()];
    let (pre, post) = cfg.domain_ref.split_once("{domain}").unwrap_or(("", ""));
    if let Some(Value::Object(aliases)) = v.get("aliases") {
        let mut list: Vec<(&String, &Value)> = aliases.iter().collect();
        list.sort_by_key(|(k, _)| k.parse::<u64>().unwrap_or(u64::MAX));
        for (_, a) in list {
            if a.get("enable").and_then(Value::as_bool) == Some(false) {
                continue;
            }
            let local = a.get("name").and_then(Value::as_str).unwrap_or_default();
            let dref = a
                .get("domainId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let dom = dref
                .strip_prefix(pre)
                .and_then(|r| r.strip_suffix(post))
                .unwrap_or(dref);
            out.push(format!("{local}@{dom}").to_ascii_lowercase());
        }
    }
    out
}

/// Every signature of the generated accounts. `people` and `out` are the
/// declaration and the result of `build::build` for it; the layout comes
/// from `cfg.signature` (an error when there is none).
pub fn generate(people: &[Person], out: &Output, cfg: &Config) -> Result<Signatures, String> {
    let c = cfg
        .signature
        .as_ref()
        .ok_or("config: there is no [signature] section")?;
    let mut res = Signatures {
        problems: config_problems(c),
        ..Default::default()
    };
    let by_id = |id: &str| people.iter().find(|p| p.id == id);
    let info_of = |id: &str| out.people.iter().find(|i| i.id == id);
    for id in &c.booking.people {
        if by_id(id).is_none() {
            res.problems.push(format!(
                "signature.booking.people: {id:?} is not a declared person"
            ));
        }
    }
    let Some(owner) = by_id(&c.owner) else {
        res.problems.push(format!(
            "signature.owner: {:?} is not a declared person",
            c.owner
        ));
        return Ok(res);
    };
    // every person's data is checked once, also when nobody shows it
    let mut data: BTreeMap<&str, Data> = BTreeMap::new();
    for p in people {
        let d = data_of(p, info_of(&p.id), c, &mut res.problems);
        data.insert(&p.id, d);
    }
    if !res.problems.is_empty() {
        return Ok(res);
    }
    for (key, v) in &out.items {
        let team = match v.get("@type").and_then(Value::as_str) {
            Some("Group") => true,
            Some("User") => false,
            _ => continue,
        };
        let addrs = addresses(cfg, key, v);
        // the person of a personal account: the one whose account address it is
        let person = if team {
            owner
        } else {
            match out
                .people
                .iter()
                .find(|i| i.mail && i.account_addr == addrs[0])
            {
                Some(i) => by_id(&i.id).unwrap_or(owner),
                None => {
                    res.problems
                        .push(format!("account {}: no declared person owns it", addrs[0]));
                    continue;
                }
            }
        };
        for a in addrs {
            if team && c.receive_only.contains(&a) {
                continue;
            }
            let name = c.names.get(&a).cloned().or_else(|| {
                if team {
                    Some(c.team_name.clone())
                } else if c.sign_in_only.contains(&a) {
                    None
                } else {
                    Some(sender_name(person))
                }
            });
            let shown = name.clone().unwrap_or_else(|| person_name(person));
            let d = &data[person.id.as_str()];
            res.items.insert(
                a,
                Signature {
                    name,
                    text: render_text(&c.text, d, &shown),
                    html: render_html(&c.html, d, &shown),
                },
            );
        }
    }
    Ok(res)
}

/// The signatures file: address -> {name, text, html}, sorted, two spaces of
/// indent, a final newline. Same input, same bytes.
pub fn to_json(items: &BTreeMap<String, Signature>) -> String {
    let m: Map<String, Value> = items
        .iter()
        .map(|(a, s)| {
            (
                a.clone(),
                json!({"name": s.name, "text": s.text, "html": s.html}),
            )
        })
        .collect();
    let mut text = serde_json::to_string_pretty(&Value::Object(m)).unwrap_or_default();
    text.push('\n');
    text
}

/// The sender-names file of the mail files (`{default, names, receive_only}`)
/// against the generated signatures: every address of `names` carries exactly
/// that sender name, some address carries the `default` name, and no
/// `receive_only` address has a signature. One line per problem.
pub fn check_sender_names(
    items: &BTreeMap<String, Signature>,
    text: &str,
) -> Result<Vec<String>, String> {
    let v: Value =
        serde_json::from_str(text).map_err(|e| format!("the sender names file is no JSON: {e}"))?;
    let mut problems = Vec::new();
    if let Some(Value::Object(names)) = v.get("names") {
        for (addr, want) in names {
            let want = want
                .as_str()
                .ok_or(format!("the sender names file: {addr} is no string"))?;
            let have = items.get(addr).and_then(|s| s.name.as_deref());
            if have != Some(want) {
                problems.push(format!(
                    "{addr}: {} here, {want} in the sender names file",
                    have.unwrap_or("no name")
                ));
            }
        }
    }
    if let Some(def) = v.get("default").and_then(Value::as_str) {
        if !items.values().any(|s| s.name.as_deref() == Some(def)) {
            problems.push(format!(
                "no address has the default name of the sender names file: {def}"
            ));
        }
    }
    if let Some(Value::Array(only)) = v.get("receive_only") {
        for a in only.iter().filter_map(Value::as_str) {
            if items.contains_key(a) {
                problems.push(format!(
                    "{a}: receive-only in the sender names file, but has a signature"
                ));
            }
        }
    }
    Ok(problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        for (a, v, ok) in [
            ("phone", "+41 44 000 00 00", true),
            ("phone", "+4179", false),
            ("phone", "0440000000", false),
            ("phone", "+41 44 000 00 0a", false),
            ("threema", "ABCD1234", true),
            ("threema", "abcd1234", false),
            ("telegram", "sample_owner", true),
            ("telegram", "abc", false),
            ("matrix", "@olivia:example.org", true),
            ("matrix", "olivia:example.org", false),
            ("matrix", "@:example.org", false),
            ("linkedin", "olivia-marlowe", true),
            ("linkedin", "a b c", false),
            ("place", "Zürich, CH", true),
            ("place", "<b>", false),
            ("unknown", "x", false),
        ] {
            assert_eq!(valid(a, v), ok, "{a} {v}");
        }
    }

    #[test]
    fn links_are_plain_https() {
        assert!(valid_link("https://connect.example.org/time"));
        assert!(!valid_link("http://connect.example.org"));
        assert!(!valid_link("https://x.ch/\"onclick"));
        assert!(!valid_link("https://"));
    }

    #[test]
    fn placeholders_are_found() {
        let p = placeholders("a {name} b {phone:e164} {} {x y} {z}");
        let found: Vec<(&str, Option<&str>)> = p.iter().map(|(_, _, a, f)| (*a, *f)).collect();
        assert_eq!(
            found,
            [("name", None), ("phone", Some("e164")), ("z", None)]
        );
    }

    #[test]
    fn forms() {
        assert_eq!(e164("+41 44 000 00 00"), "+41440000000");
        assert_eq!(url_form("@olivia:example.org"), "@olivia:example.org");
        assert_eq!(url_form("a b"), "a%20b");
        assert_eq!(
            escape("<a href=\"x\">&'"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#x27;"
        );
    }

    #[test]
    fn the_shown_name_ladder() {
        let g: [String; 0] = [];
        let p = |disp, first, last| Person::new("amy", first, last, disp, None, &g);
        assert_eq!(person_name(&p(Some("Amy Lee"), "A", "L")), "Amy Lee");
        assert_eq!(person_name(&p(None, "Amy", "Lee")), "Amy Lee");
        assert_eq!(person_name(&p(Some(" "), "Amy", "")), "Amy");
        assert_eq!(person_name(&p(None, "", "")), "amy");
    }

    #[test]
    fn the_sender_name_is_first_then_last_name_as_they_stand() {
        let g: [String; 0] = [];
        let p = |disp, first, last| Person::new("amy", first, last, disp, None, &g);
        assert_eq!(sender_name(&p(Some("Am"), "Amy", "Lee")), "Amy Lee");
        assert_eq!(
            sender_name(&p(Some("Am"), "Amy Ann Rose", "Lee")),
            "Amy Ann Rose Lee"
        );
        assert_eq!(sender_name(&p(Some("Am"), "Amy", "")), "Am");
        assert_eq!(sender_name(&p(None, "Amy", "")), "Amy");
        assert_eq!(sender_name(&p(None, "", "Lee")), "Lee");
        assert_eq!(sender_name(&p(None, "", "")), "amy");
    }

    #[test]
    fn addresses_of_an_account() {
        let cfg = Config::parse("domains=[\"a.org\"]").unwrap();
        let v = json!({"aliases": {
            "1": {"name": "b", "domainId": "<ref:Domain:a.org>", "enable": true},
            "0": {"name": "c", "domainId": "<ref:Domain:a.org>"},
            "2": {"name": "off", "domainId": "<ref:Domain:a.org>", "enable": false}
        }});
        assert_eq!(
            addresses(&cfg, "Main|a.org", &v),
            ["main@a.org", "c@a.org", "b@a.org"]
        );
    }
}
