// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright (C) 2026 Julian Corbet

//! What the declaration cannot know: mail domains, attribute names, team
//! prefix, defaults and the accounts the generator must leave alone.

use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// What to do with a person without a mailbox who is a member of a team.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MembersWithoutMailbox {
    /// Emit an account named after the person's id in `default_domain`, so
    /// the membership has somewhere to live. The account name is an address:
    /// `<id>@<default_domain>` becomes deliverable. Opt-in only.
    Create,
    /// Emit nothing: no account, no address, the membership is not mirrored.
    /// The check output says so.
    #[default]
    Skip,
    /// Report a problem.
    Fail,
}

/// Where a user's description comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Description {
    /// The declared `displayName` (null when empty).
    #[default]
    DisplayName,
    /// Always null.
    None,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attributes {
    /// Attribute that gives a person or team its mailbox address.
    #[serde(default = "d_mailbox")]
    pub mailbox: String,
    /// Alias attributes are this prefix plus 1..=`alias_count`.
    #[serde(default = "d_alias_prefix")]
    pub alias_prefix: String,
    #[serde(default = "d_alias_count")]
    pub alias_count: usize,
}

impl Default for Attributes {
    fn default() -> Self {
        Attributes {
            mailbox: d_mailbox(),
            alias_prefix: d_alias_prefix(),
            alias_count: d_alias_count(),
        }
    }
}

fn d_mailbox() -> String {
    "mailbox".into()
}
fn d_alias_prefix() -> String {
    "mailalias".into()
}
fn d_alias_count() -> usize {
    12
}
fn d_team_prefix() -> String {
    "mailbox_".into()
}
fn d_domain_ref() -> String {
    "<ref:Domain:{domain}>".into()
}

/// Top-level fields that replace the built-in account defaults.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    #[serde(default)]
    pub user: Map<String, Value>,
    #[serde(default)]
    pub group: Map<String, Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonCfg {
    /// Keeps an account that already exists under another name. Default:
    /// the local part of the person's mailbox. The name is an address in the
    /// mailbox's domain, so a name that differs from the mailbox local part
    /// keeps `<name>@<domain>` deliverable.
    pub account_name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountCfg {
    /// Plus-form aliases that exist on the server only (apps send from them).
    /// Merged after the declared aliases, in this order; never replacing.
    #[serde(default)]
    pub extra_aliases: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The mail domains. Every address must belong to one of them.
    pub domains: Vec<String>,
    /// How a domain is referenced in the plan; `{domain}` is replaced.
    #[serde(default = "d_domain_ref")]
    pub domain_ref: String,
    /// Domain of accounts created for members without a mailbox.
    pub default_domain: Option<String>,
    #[serde(default)]
    pub attributes: Attributes,
    /// Groups with this prefix and a mailbox attribute are team mailboxes.
    #[serde(default = "d_team_prefix")]
    pub team_prefix: String,
    #[serde(default)]
    pub members_without_mailbox: MembersWithoutMailbox,
    #[serde(default)]
    pub user_description: Description,
    #[serde(default)]
    pub defaults: Defaults,
    /// Per person (by declared id): facts about an existing account.
    #[serde(default)]
    pub people: BTreeMap<String, PersonCfg>,
    /// Per account (`name@domain`): server-only additions.
    #[serde(default)]
    pub accounts: BTreeMap<String, AccountCfg>,
    /// Per-account top-level fields, keyed `name@domain`, replacing the
    /// defaults (for facts only the server knows, e.g. a quota).
    #[serde(default)]
    pub overrides: BTreeMap<String, Map<String, Value>>,
    /// Accounts (`name@domain`) that exist on the server but are not in the
    /// declaration. The generator never emits them and reports a declared
    /// account that would take their place.
    #[serde(default)]
    pub leave_alone: Vec<String>,
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, String> {
        let mut cfg: Config = toml::from_str(text).map_err(|e| format!("config: {e}"))?;
        cfg.normalize();
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn load(path: &std::path::Path) -> Result<Config, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read config {}: {e}", path.display()))?;
        Config::parse(&text)
    }

    fn normalize(&mut self) {
        for d in &mut self.domains {
            *d = d.to_ascii_lowercase();
        }
        if let Some(d) = &mut self.default_domain {
            *d = d.to_ascii_lowercase();
        }
        for k in &mut self.leave_alone {
            *k = k.to_ascii_lowercase();
        }
        self.accounts = std::mem::take(&mut self.accounts)
            .into_iter()
            .map(|(k, v)| (k.to_ascii_lowercase(), v))
            .collect();
        self.overrides = std::mem::take(&mut self.overrides)
            .into_iter()
            .map(|(k, v)| (k.to_ascii_lowercase(), v))
            .collect();
    }

    fn validate(&self) -> Result<(), String> {
        if self.domains.is_empty() {
            return Err("config: `domains` must list at least one domain".into());
        }
        for d in &self.domains {
            if !valid_domain(d) {
                return Err(format!("config: invalid domain {d:?}"));
            }
        }
        if !self.domain_ref.contains("{domain}") {
            return Err("config: `domain_ref` must contain {domain}".into());
        }
        if self.attributes.alias_count == 0 {
            return Err("config: `attributes.alias_count` must be at least 1".into());
        }
        if self.attributes.mailbox.is_empty() || self.attributes.alias_prefix.is_empty() {
            return Err("config: attribute names must not be empty".into());
        }
        if self.team_prefix.is_empty() {
            return Err("config: `team_prefix` must not be empty".into());
        }
        match (&self.default_domain, self.members_without_mailbox) {
            (Some(d), _) if !self.domains.contains(d) => {
                return Err(format!(
                    "config: `default_domain` {d:?} is not in `domains`"
                ));
            }
            (None, MembersWithoutMailbox::Create) => {
                return Err(
                    "config: `members_without_mailbox = \"create\"` needs a `default_domain`"
                        .into(),
                );
            }
            _ => {}
        }
        for (id, p) in &self.people {
            if let Some(n) = &p.account_name {
                if n.is_empty() || n.contains('@') || n.chars().any(char::is_whitespace) {
                    return Err(format!(
                        "config: people.{id}.account_name {n:?} is not a name"
                    ));
                }
            }
        }
        for (k, o) in &self.overrides {
            for f in ["aliases", "name", "domainId"] {
                if o.contains_key(f) {
                    return Err(format!(
                        "config: overrides.{k:?} must not set {f}; use accounts.{k:?}.extra_aliases for aliases"
                    ));
                }
            }
        }
        for k in self
            .leave_alone
            .iter()
            .chain(self.overrides.keys())
            .chain(self.accounts.keys())
        {
            if split_key(k).is_none() {
                return Err(format!("config: {k:?} is not of the form name@domain"));
            }
        }
        Ok(())
    }

    /// The plan reference text of a domain.
    pub fn domain_ref(&self, domain: &str) -> String {
        self.domain_ref.replace("{domain}", domain)
    }
}

/// `name@domain` split at the last `@`; both parts non-empty.
pub fn split_key(k: &str) -> Option<(&str, &str)> {
    let (n, d) = k.rsplit_once('@')?;
    (!n.is_empty() && valid_domain(d)).then_some((n, d))
}

pub fn valid_domain(d: &str) -> bool {
    !d.is_empty()
        && !d.starts_with('.')
        && !d.ends_with('.')
        && !d.contains("..")
        && d.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_config_has_defaults() {
        let c = Config::parse("domains=[\"Example.ORG\"]").unwrap();
        assert_eq!(c.members_without_mailbox, MembersWithoutMailbox::Skip);
        assert_eq!(c.domains, ["example.org"]);
        assert_eq!(c.attributes.mailbox, "mailbox");
        assert_eq!(c.attributes.alias_count, 12);
        assert_eq!(c.team_prefix, "mailbox_");
        assert_eq!(c.domain_ref("example.org"), "<ref:Domain:example.org>");
    }

    #[test]
    fn bad_configs_are_rejected() {
        for t in [
            "domains=[]",
            "domains=[\"a b\"]",
            "domains=[\"example.org\"]\nmembers_without_mailbox=\"create\"",
            "domains=[\"example.org\"]\ndefault_domain=\"example.net\"",
            "domains=[\"example.org\"]\n[people.a]\naccount_name=\"x@y\"",
            "domains=[\"example.org\"]\nmembers_without_mailbox=\"skip\"\ndomain_ref=\"x\"",
            "domains=[\"example.org\"]\nmembers_without_mailbox=\"skip\"\nleave_alone=[\"nodomain\"]",
            "domains=[\"example.org\"]\nmembers_without_mailbox=\"skip\"\nunknown=1",
            "not toml [",
        ] {
            assert!(Config::parse(t).is_err(), "{t}");
        }
    }
}
