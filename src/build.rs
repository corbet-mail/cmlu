// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
// Copyright (C) 2026 Julian Corbet

//! Declaration -> account objects, and the validation that goes with it.
//!
//! Rules (each one is checked against a real server snapshot, see README):
//!
//! * a person who lists the mail group gets a `User` account named after the
//!   person's main address (or the pinned `account_name`), in the default
//!   domain; the
//!   addresses of the person are computed from the names (see `names`), the
//!   stored extras follow; every address except the account's own becomes an
//!   alias,
//! * a team group (`team_prefix` + a mailbox attribute) gets a `Group`
//!   account named after the local part of its mailbox, in its domain; only
//!   the declared aliases are aliases (the mailbox is the name),
//! * a person's team memberships become `memberGroupIds` on the person's
//!   account (always present on users, so removals propagate),
//! * every person in the declaration, with or without an account, takes its
//!   names: computed and stored addresses, the account address when there is
//!   one, booking names. The id alone reserves nothing.
//!   Two owners of one name are a problem.

use crate::config::{Config, MembersWithoutMailbox};
use crate::decl::{Attrs, Group, Person};
use crate::names;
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
    /// Every declared person (with or without an account), sorted by id.
    pub people: Vec<PersonInfo>,
}

/// What follows from the declaration for one person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonInfo {
    pub id: String,
    /// The account name (pinned, else the main address's local part, else the id), whether or not an account exists.
    pub account: String,
    /// `<account>@<default domain>`, lowercase.
    pub account_addr: String,
    /// The person gets an account (mail group, or created for a team member).
    pub mail: bool,
    /// The computed addresses, in order.
    pub computed: Vec<String>,
    /// The stored extras, lowercase, in declared order.
    pub extras: Vec<String>,
    /// Computed, then extras, then the declared and the account address when not yet listed.
    pub addresses: Vec<String>,
    /// The directory's mail address when it is in the default domain, else the
    /// first computed address, else the first extra, else the account address.
    pub main: String,
    pub booking: Vec<String>,
}

/// A lowercase `local@domain` address split into its parts.
type Addr = (String, String);

fn parse_addr(raw: &str, cfg: &Config, at: &str, plus: bool) -> Result<Addr, String> {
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
    if !plus && local.contains('+') {
        return Err(format!(
            "{at}: {raw:?} is a plus-form; list it under accounts.\"name@domain\".extra_aliases, not in the declaration"
        ));
    }
    if !cfg.domains.iter().any(|d| d == domain) {
        return Err(format!("{at}: {raw:?} is not in a configured domain"));
    }
    Ok((local.to_string(), domain.to_string()))
}

fn numbered_problem(label: &str, alias: &str, keys: &[String]) -> String {
    format!(
        "{label}: numbered alias attributes are no longer read; use the list `{alias}` (found {})",
        keys.join(", ")
    )
}

/// Compute everything that follows from the names of one person. Problems
/// (named after the person) are appended to `problems`.
pub fn person_info(p: &Person, cfg: &Config, mail: bool, problems: &mut Vec<String>) -> PersonInfo {
    let label = p.label();
    let dd = cfg.domain();
    let bare = &cfg.names.bare_surnames;
    let pinned = cfg.people.get(&p.id).and_then(|c| c.account_name.clone());
    let pinned_addr = pinned
        .as_ref()
        .map(|n| format!("{n}@{dd}").to_ascii_lowercase());

    if p.has_value(&cfg.attributes.mailbox) {
        problems.push(format!(
            "{label}: people no longer store `{}`; addresses are computed from the names",
            cfg.attributes.mailbox
        ));
    }
    let numbered = p.numbered_keys(&cfg.attributes.alias);
    if !numbered.is_empty() {
        problems.push(numbered_problem(&label, &cfg.attributes.alias, &numbered));
    }

    let in_mail_group = p.groups.contains(&cfg.mail_group);
    let computed: Vec<String> = match names::computed_locals(
        &p.id,
        &p.first_name,
        &p.last_name,
        bare,
    ) {
        Ok(v) => v.into_iter().map(|l| format!("{l}@{dd}")).collect(),
        Err(why) => {
            if in_mail_group {
                let detail = if why.contains("not computable") {
                    format!(" ({why})")
                } else {
                    String::new()
                };
                problems.push(format!(
                        "{label}: first name missing or not computable: no mail service until it is filled in{detail}"
                    ));
            }
            Vec::new()
        }
    };

    let mut extras: Vec<String> = Vec::new();
    match p.list(&cfg.attributes.alias) {
        Err(m) => problems.push(m),
        Ok(raws) => {
            for (i, raw) in raws.iter().enumerate() {
                let at = format!("{label} {} {}", cfg.attributes.alias, i + 1);
                let a = match parse_addr(raw, cfg, &at, false) {
                    Ok(a) => format!("{}@{}", a.0, a.1),
                    Err(m) => {
                        problems.push(m);
                        continue;
                    }
                };
                if computed.contains(&a) {
                    problems.push(format!(
                        "{at}: {a} is already computed, remove it from the list"
                    ));
                } else if pinned_addr.as_deref() == Some(a.as_str()) {
                    problems.push(format!(
                        "{at}: {a} is the account's own address, remove it from the list"
                    ));
                } else if extras.contains(&a) {
                    problems.push(format!("{at}: {a} is listed twice"));
                } else {
                    extras.push(a);
                }
            }
        }
    }

    // The directory's own mail address, when it is one of the default domain,
    // is the person's main address. Which of several first names somebody goes
    // by cannot be computed; the directory says it. Of a person without an
    // account it is only a contact address, possibly one of a team.
    let declared = p
        .email
        .as_deref()
        .filter(|_| mail)
        .map(|e| e.trim().to_ascii_lowercase())
        .filter(|e| {
            e.strip_suffix(&format!("@{dd}")).is_some_and(|local| {
                !local.is_empty()
                    && local
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            })
        });
    // The account is named after the main address, unless pinned; a person
    // without any address keeps the id.
    let account = pinned.unwrap_or_else(|| {
        declared
            .as_ref()
            .or(computed.first())
            .or(extras.first())
            .and_then(|a| a.strip_suffix(&format!("@{dd}")))
            .map(str::to_string)
            .unwrap_or_else(|| p.id.clone())
    });
    let account_addr = format!("{account}@{dd}").to_ascii_lowercase();
    let mut addresses: Vec<String> = computed.iter().chain(extras.iter()).cloned().collect();
    if let Some(d) = declared.as_ref().filter(|d| !addresses.contains(d)) {
        addresses.push(d.clone());
    }
    if !addresses.contains(&account_addr) {
        addresses.push(account_addr.clone());
    }
    let main = declared
        .as_ref()
        .or(computed.first())
        .or(extras.first())
        .cloned()
        .unwrap_or_else(|| account_addr.clone());
    PersonInfo {
        id: p.id.clone(),
        account,
        account_addr,
        mail,
        computed,
        extras,
        addresses,
        main,
        booking: names::booking_names(&p.id, &p.first_name, &p.last_name, bare),
    }
}

struct Ctx<'a> {
    cfg: &'a Config,
    out: Output,
    /// address -> who claims it
    addrs: BTreeMap<String, String>,
    /// `name@domain` -> who claims it
    accounts: BTreeMap<String, String>,
    leave_alone: BTreeSet<&'a str>,
    /// `name@domain` of an account -> every address it answers to (without extras)
    own: BTreeMap<String, Vec<String>>,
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

    /// Mailbox and aliases of a group; problems are recorded.
    fn team_addresses(&mut self, g: &Group) -> (Option<Addr>, Vec<Addr>) {
        let cfg = self.cfg;
        let label = g.label();
        let numbered = g.numbered_keys(&cfg.attributes.alias);
        if !numbered.is_empty() {
            self.problem(numbered_problem(&label, &cfg.attributes.alias, &numbered));
        }
        let mailbox = match g.attr(&cfg.attributes.mailbox) {
            Err(m) => {
                self.problem(m);
                None
            }
            Ok(None) => None,
            Ok(Some(raw)) => {
                let at = format!("{label} {}", cfg.attributes.mailbox);
                match parse_addr(raw, cfg, &at, false) {
                    Ok(a) => Some(a),
                    Err(m) => {
                        self.problem(m);
                        None
                    }
                }
            }
        };
        let raws = match g.list(&cfg.attributes.alias) {
            Ok(v) => v,
            Err(m) => {
                self.problem(m);
                Vec::new()
            }
        };
        if mailbox.is_none() {
            if !raws.is_empty() {
                self.out.notes.push(format!(
                    "{label} has aliases but no mailbox; they are ignored"
                ));
            }
            return (None, Vec::new());
        }
        let mut aliases = Vec::new();
        for (i, raw) in raws.iter().enumerate() {
            let at = format!("{label} {} {}", cfg.attributes.alias, i + 1);
            match parse_addr(raw, cfg, &at, false) {
                Ok(a) => aliases.push(a),
                Err(m) => self.problem(m),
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

    /// Merge the server-only aliases after the declared ones.
    fn extras(&mut self) {
        let cfg = self.cfg;
        for (key, ac) in &cfg.accounts {
            let (n, d) = crate::config::split_key(key).unwrap_or((key, ""));
            let ikey = self
                .out
                .items
                .keys()
                .find(|k| k.to_ascii_lowercase() == format!("{n}|{d}"))
                .cloned();
            let Some(ikey) = ikey else {
                self.problem(format!(
                    "config accounts.{key:?}: no such generated account"
                ));
                continue;
            };
            let own = self.own.get(key).cloned().unwrap_or_default();
            let mut add: Vec<Addr> = Vec::new();
            for raw in &ac.extra_aliases {
                let at = format!("config accounts.{key:?} extra alias");
                let a = match parse_addr(raw, cfg, &at, true) {
                    Ok(a) => a,
                    Err(m) => {
                        self.problem(m);
                        continue;
                    }
                };
                let Some((base, _)) = a.0.split_once('+') else {
                    self.problem(format!("{at}: {raw:?} is not a plus-form"));
                    continue;
                };
                if base.is_empty() || a.0.ends_with('+') {
                    self.problem(format!("{at}: {raw:?} is not a plus-form"));
                    continue;
                }
                if !own.contains(&format!("{base}@{}", a.1)) {
                    self.problem(format!(
                        "{at}: {raw:?} is not a plus-form of an address of {key}"
                    ));
                    continue;
                }
                self.claim_addr(&a, &format!("config accounts.{key:?} extra alias"));
                add.push(a);
            }
            let Some(Value::Object(obj)) = self.out.items.get(&ikey).cloned() else {
                continue;
            };
            let mut obj = obj;
            let mut aliases = match obj.remove("aliases") {
                Some(Value::Object(m)) => m,
                _ => Map::new(),
            };
            for (local, domain) in add {
                let i = aliases.len();
                aliases.insert(
                    i.to_string(),
                    json!({"description": null, "domainId": cfg.domain_ref(&domain), "enable": true, "name": local}),
                );
            }
            obj.insert("aliases".into(), Value::Object(aliases));
            self.out.items.insert(ikey, Value::Object(obj));
        }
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
        own: BTreeMap::new(),
    };

    // Teams first: people refer to them.
    let mut teams: BTreeMap<&str, String> = BTreeMap::new();
    let mut group_names: BTreeSet<&str> = BTreeSet::new();
    for g in groups {
        group_names.insert(&g.name);
        let is_team = g.name.starts_with(&cfg.team_prefix);
        let (mailbox, aliases) = cx.team_addresses(g);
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
                let mut own = vec![format!("{}@{}", mb.0, mb.1)];
                own.extend(aliases.iter().map(|a| format!("{}@{}", a.0, a.1)));
                cx.own.insert(format!("{}@{}", mb.0, mb.1), own);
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

    let mut booking: BTreeMap<String, String> = BTreeMap::new();
    for p in people {
        let label = p.label();
        // Memberships first, so that a problem is reported even without an account.
        let mut member_of: BTreeSet<String> = BTreeSet::new();
        for g in p.groups.iter().filter(|g| g.starts_with(&cfg.team_prefix)) {
            if !group_names.contains(g.as_str()) {
                cx.problem(format!("{label}: member of undeclared team group {g}"));
            } else if let Some(t) = teams.get(g.as_str()) {
                member_of.insert(t.clone());
            }
        }
        let in_mail_group = p.groups.contains(&cfg.mail_group);
        let mut mail = in_mail_group;
        let mut created = false;
        if !in_mail_group && !member_of.is_empty() {
            match cfg.members_without_mailbox {
                MembersWithoutMailbox::Skip => cx.out.notes.push(format!(
                    "{label} is not in the mail group {}, but in a team: no account, no address, membership not mirrored",
                    cfg.mail_group
                )),
                MembersWithoutMailbox::Fail => cx.problem(format!(
                    "{label}: member of a team but not in the mail group {}",
                    cfg.mail_group
                )),
                MembersWithoutMailbox::Create => {
                    mail = true;
                    created = true;
                }
            }
        }
        let mut problems = Vec::new();
        let info = person_info(p, cfg, mail, &mut problems);
        for pr in problems {
            cx.problem(pr);
        }
        if created {
            cx.out.notes.push(format!(
                "{label} is not in the mail group {}; account created, so {} is a deliverable address",
                cfg.mail_group, info.account_addr
            ));
        }

        // Every person takes its names, whether or not an account exists.
        let mut mine: Vec<(String, String)> = Vec::new();
        let mut take = |a: &str, role: String| {
            if !mine.iter().any(|(x, _)| x == a) {
                mine.push((a.to_string(), role));
            }
        };
        // The id alone reserves nothing: the account address is taken when
        // there is an account, a pin, or it is a computed or stored address.
        let pinned = cfg
            .people
            .get(&p.id)
            .is_some_and(|c| c.account_name.is_some());
        if mail
            || pinned
            || info
                .computed
                .iter()
                .chain(&info.extras)
                .any(|a| *a == info.account_addr)
        {
            take(&info.account_addr, format!("{label} account name"));
        }
        for a in &info.computed {
            take(a, format!("{label} computed address"));
        }
        for (i, a) in info.extras.iter().enumerate() {
            take(a, format!("{label} alias {}", i + 1));
        }
        // the mail address of the directory, when none of the above
        for a in info.addresses.iter().filter(|a| **a != info.account_addr) {
            take(a, format!("{label} mail address"));
        }
        for (a, role) in mine {
            if let Some((l, d)) = a.split_once('@') {
                cx.claim_addr(&(l.to_string(), d.to_string()), &role);
            }
        }
        for b in &info.booking {
            match booking.get(b) {
                Some(first) => {
                    let msg =
                        format!("booking name {b} is claimed twice: by {first} and by {label}");
                    cx.problem(msg);
                }
                None => {
                    booking.insert(b.clone(), label.clone());
                }
            }
        }

        if mail {
            let dd = cfg.domain().to_string();
            let name = info.account.clone();
            cx.claim_account(&name, &dd, &label);
            let aliases: Vec<Addr> = info
                .addresses
                .iter()
                .filter(|a| **a != info.account_addr)
                .filter_map(|a| a.split_once('@'))
                .map(|(l, d)| (l.to_string(), d.to_string()))
                .collect();
            let mut obj = cx.base(true);
            obj.insert("@type".into(), json!("User"));
            obj.insert("aliases".into(), cx.alias_map(None, &aliases));
            let mut own = vec![info.account_addr.clone()];
            own.extend(aliases.iter().map(|a| format!("{}@{}", a.0, a.1)));
            cx.own.insert(info.account_addr.clone(), own);
            if let (crate::config::Description::DisplayName, Some(d)) =
                (cfg.user_description, &p.display_name)
            {
                obj.insert("description".into(), json!(d));
            }
            let ids: Map<String, Value> =
                member_of.iter().map(|k| (k.clone(), json!(true))).collect();
            obj.insert("memberGroupIds".into(), Value::Object(ids));
            cx.insert(&name, &dd, obj);
            cx.out.users += 1;
        }
        cx.out.people.push(info);
    }

    cx.extras();
    cx.out
}
