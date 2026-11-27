// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright (C) 2026 Julian Corbet

//! Declaration -> account objects, and the validation that goes with it.
//!
//! Rules (each one is checked against a real server snapshot, see README):
//!
//! * a person with a mailbox gets a `User` account named after the person's
//!   id, in the domain of the mailbox; the mailbox and the aliases become the
//!   account's alias list (mailbox first, then alias 1..N in order),
//! * a team group (`team_prefix` + a mailbox attribute) gets a `Group`
//!   account named after the local part of its mailbox, in its domain; only
//!   the declared aliases are aliases (the mailbox is the name),
//! * a person's team memberships become `memberGroupIds` on the person's
//!   account (always present on users, so removals propagate).

use crate::config::{Config, MembersWithoutMailbox};
use crate::decl::{Attrs, Group, Person};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The result of one run. `problems` is empty exactly when the declaration
/// is valid; `items` is then the complete `Account.json` content.
#[derive(Debug, Default)]
pub struct Output {
    /// Accounts keyed `name|domain`, as `cmlp normalize` keys them.
    pub items: BTreeMap<String, Value>,
    /// One line per error, naming the offending entry.
    pub problems: Vec<String>,
    /// Facts worth knowing that are not errors.
    pub notes: Vec<String>,
    pub users: usize,
    pub groups: usize,
}

/// A lowercase `local@domain` address split into its parts.
type Addr = (String, String);

fn parse_addr(raw: &str, cfg: &Config, at: &str) -> Result<Addr, String> {
    let s = raw.trim().to_ascii_lowercase();
    let Some((local, domain)) = s.split_once('@') else {
        return Err(format!("{at}: {raw:?} is not an address"));
    };
    if local.is_empty() {
        return Err(format!(
            "{at}: {raw:?} is a catch-all, which cmlu does not support"
        ));
    }
    if domain.contains('@') || s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("{at}: {raw:?} is not an address"));
    }
    if !cfg.domains.iter().any(|d| d == domain) {
        return Err(format!("{at}: {raw:?} is not in a configured domain"));
    }
    Ok((local.to_string(), domain.to_string()))
}

struct Ctx<'a> {
    cfg: &'a Config,
    out: Output,
    /// address -> who claims it
    addrs: BTreeMap<String, String>,
    /// `name@domain` -> who claims it
    accounts: BTreeMap<String, String>,
    leave_alone: BTreeSet<&'a str>,
}

impl<'a> Ctx<'a> {
    fn problem(&mut self, p: String) {
        self.out.problems.push(p);
    }

    fn claim_addr(&mut self, a: &Addr, owner: &str) {
        let text = format!("{}@{}", a.0, a.1);
        match self.addrs.get(&text) {
            Some(first) => {
                let msg = format!("address {text} is claimed twice: by {first} and by {owner}");
                self.problem(msg);
            }
            None => {
                self.addrs.insert(text, owner.to_string());
            }
        }
    }

    fn claim_account(&mut self, name: &str, domain: &str, owner: &str) {
        let key = format!("{name}@{domain}").to_ascii_lowercase();
        if self.leave_alone.contains(key.as_str()) {
            let msg = format!("account {key} ({owner}) is on the leave-alone list");
            self.problem(msg);
        }
        match self.accounts.get(&key) {
            Some(first) => {
                let msg = format!("account {key} is claimed twice: by {first} and by {owner}");
                self.problem(msg);
            }
            None => {
                self.accounts.insert(key, owner.to_string());
            }
        }
    }

    /// Mailbox and aliases of one entry; problems are recorded.
    fn addresses<E: Attrs>(&mut self, e: &E) -> (Option<Addr>, Vec<Addr>) {
        let cfg = self.cfg;
        let label = e.label();
        let mailbox = match e.attr(&cfg.attributes.mailbox) {
            Err(m) => {
                self.problem(m);
                None
            }
            Ok(None) => None,
            Ok(Some(raw)) => {
                let at = format!("{label} {}", cfg.attributes.mailbox);
                match parse_addr(raw, cfg, &at) {
                    Ok(a) => Some(a),
                    Err(m) => {
                        self.problem(m);
                        None
                    }
                }
            }
        };
        let prefix = &cfg.attributes.alias_prefix;
        let count = cfg.attributes.alias_count;
        if mailbox.is_none() {
            if !e.numbered(prefix).is_empty() {
                self.out.notes.push(format!(
                    "{label} has aliases but no mailbox; they are ignored"
                ));
            }
            return (None, Vec::new());
        }
        let nums = e.numbered(prefix);
        for n in nums.iter().filter(|n| **n == 0 || **n > count) {
            self.problem(format!(
                "{label}: attribute {prefix}{n} is outside {prefix}1..{prefix}{count}"
            ));
        }
        let top = nums
            .iter()
            .copied()
            .filter(|n| *n <= count)
            .max()
            .unwrap_or(0);
        let mut aliases = Vec::new();
        for n in 1..=top {
            let key = format!("{prefix}{n}");
            match e.attr(&key) {
                Err(m) => self.problem(m),
                Ok(None) => self.problem(format!(
                    "{label}: {key} is empty or missing but {prefix}{top} is set"
                )),
                Ok(Some(raw)) => match parse_addr(raw, cfg, &format!("{label} {key}")) {
                    Ok(a) => aliases.push(a),
                    Err(m) => self.problem(m),
                },
            }
        }
        (mailbox, aliases)
    }

    fn base(&self, user: bool) -> Map<String, Value> {
        let mut m = Map::new();
        let mut put = |k: &str, v: Value| {
            m.insert(k.to_string(), v);
        };
        put("description", Value::Null);
        put("externalId", Value::Null);
        put("locale", json!("en-US"));
        put("memberTenantId", Value::Null);
        put("permissions", json!({"@type": "Inherit"}));
        put("quotas", json!({}));
        put("timeZone", Value::Null);
        if user {
            put("@type", json!("User"));
            put("encryptionAtRest", json!({"@type": "Disabled"}));
            put("roles", json!({"@type": "User"}));
        } else {
            put("@type", json!("Group"));
            put("roles", json!({"@type": "Default"}));
        }
        let defaults = if user {
            &self.cfg.defaults.user
        } else {
            &self.cfg.defaults.group
        };
        for (k, v) in defaults {
            m.insert(k.clone(), v.clone());
        }
        m
    }

    fn alias_map(&self, mailbox: Option<&Addr>, aliases: &[Addr]) -> Value {
        let list: Vec<&Addr> = mailbox.into_iter().chain(aliases.iter()).collect();
        let m: Map<String, Value> = list
            .iter()
            .enumerate()
            .map(|(i, (local, domain))| {
                (
                    i.to_string(),
                    json!({
                        "description": null,
                        "domainId": self.cfg.domain_ref(domain),
                        "enable": true,
                        "name": local,
                    }),
                )
            })
            .collect();
        Value::Object(m)
    }

    fn insert(&mut self, name: &str, domain: &str, mut obj: Map<String, Value>) {
        obj.insert("name".into(), json!(name));
        obj.insert("domainId".into(), json!(self.cfg.domain_ref(domain)));
        let akey = format!("{name}@{domain}").to_ascii_lowercase();
        if let Some(o) = self.cfg.overrides.get(&akey) {
            for (k, v) in o {
                obj.insert(k.clone(), v.clone());
            }
        }
        self.out
            .items
            .insert(format!("{name}|{domain}"), Value::Object(obj));
    }
}

/// Generate the accounts of a declaration and validate it on the way.
/// Deterministic: the same input gives the same output.
pub fn build(people: &[Person], groups: &[Group], cfg: &Config) -> Output {
    let mut cx = Ctx {
        cfg,
        out: Output::default(),
        addrs: BTreeMap::new(),
        accounts: BTreeMap::new(),
        leave_alone: cfg.leave_alone.iter().map(String::as_str).collect(),
    };

    // Teams first: people refer to them.
    let mut teams: BTreeMap<&str, String> = BTreeMap::new();
    let mut group_names: BTreeSet<&str> = BTreeSet::new();
    for g in groups {
        group_names.insert(&g.name);
        let is_team = g.name.starts_with(&cfg.team_prefix);
        let (mailbox, aliases) = cx.addresses(g);
        match (is_team, mailbox) {
            (true, Some(mb)) => {
                let owner = g.label();
                cx.claim_addr(&mb, &format!("{owner} mailbox"));
                for (i, a) in aliases.iter().enumerate() {
                    cx.claim_addr(a, &format!("{owner} alias {}", i + 1));
                }
                cx.claim_account(&mb.0, &mb.1, &owner);
                let key = format!("<ref:Account:{}|{}>", mb.0, mb.1);
                let mut obj = cx.base(false);
                obj.insert("@type".into(), json!("Group"));
                obj.insert("aliases".into(), cx.alias_map(None, &aliases));
                cx.insert(&mb.0, &mb.1, obj);
                cx.out.groups += 1;
                teams.insert(&g.name, key);
            }
            (true, None) => cx.out.notes.push(format!(
                "{} has the team prefix but no mailbox; not a team mailbox",
                g.label()
            )),
            (false, Some(_)) => cx.out.notes.push(format!(
                "{} has a mailbox but not the team prefix {:?}; ignored",
                g.label(),
                cfg.team_prefix
            )),
            (false, None) => {}
        }
    }

    for p in people {
        let label = p.label();
        // Memberships first, so that a problem is reported even without a mailbox.
        let mut member_of: BTreeSet<String> = BTreeSet::new();
        for g in p.groups.iter().filter(|g| g.starts_with(&cfg.team_prefix)) {
            if !group_names.contains(g.as_str()) {
                cx.problem(format!("{label}: member of undeclared team group {g}"));
            } else if let Some(t) = teams.get(g.as_str()) {
                member_of.insert(t.clone());
            }
        }
        let (mailbox, aliases) = cx.addresses(p);
        let (domain, mailbox) = match mailbox {
            Some(mb) => (mb.1.clone(), Some(mb)),
            None if member_of.is_empty() => continue,
            None => match cfg.members_without_mailbox {
                MembersWithoutMailbox::Skip => {
                    cx.out.notes.push(format!(
                        "{label} has no mailbox; its team membership is not mirrored"
                    ));
                    continue;
                }
                MembersWithoutMailbox::Fail => {
                    cx.problem(format!("{label}: member of a team but has no mailbox"));
                    continue;
                }
                MembersWithoutMailbox::Create => {
                    let d = cfg.default_domain.clone().unwrap_or_default();
                    cx.out.notes.push(format!(
                        "{label} has no mailbox; account created in the default domain"
                    ));
                    (d, None)
                }
            },
        };
        if let Some(mb) = &mailbox {
            cx.claim_addr(mb, &format!("{label} mailbox"));
        }
        for (i, a) in aliases.iter().enumerate() {
            cx.claim_addr(a, &format!("{label} alias {}", i + 1));
        }
        cx.claim_account(&p.id, &domain, &label);
        let mut obj = cx.base(true);
        obj.insert("@type".into(), json!("User"));
        obj.insert("aliases".into(), cx.alias_map(mailbox.as_ref(), &aliases));
        if let (crate::config::Description::DisplayName, Some(d)) =
            (cfg.user_description, &p.display_name)
        {
            obj.insert("description".into(), json!(d));
        }
        let ids: Map<String, Value> = member_of.iter().map(|k| (k.clone(), json!(true))).collect();
        obj.insert("memberGroupIds".into(), Value::Object(ids));
        cx.insert(&p.id, &domain, obj);
        cx.out.users += 1;
    }

    cx.out
}
