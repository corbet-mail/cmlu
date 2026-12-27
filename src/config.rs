// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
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
    /// Give the person an account anyway (named as for a mail person, with
    /// the same computed addresses), so the membership has somewhere to
    /// live. Opt-in only.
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
    /// Attribute that gives a team its mailbox address. People do not store a
    /// mailbox: their addresses are computed from their names.
    #[serde(default = "d_mailbox")]
    pub mailbox: String,
    /// The list attribute (array of address strings) with the addresses that
    /// cannot be computed: extras of a person, aliases of a team.
    #[serde(default = "d_alias")]
    pub alias: String,
}

impl Default for Attributes {
    fn default() -> Self {
        Attributes {
            mailbox: d_mailbox(),
            alias: d_alias(),
        }
    }
}

/// The name rules' configuration.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamesCfg {
    /// People with one of these surnames get addresses made of the first
    /// name alone. Compared in normalized form (see `names::surname`).
    #[serde(default)]
    pub bare_surnames: Vec<String>,
}

fn d_mailbox() -> String {
    "mailbox".into()
}
fn d_alias() -> String {
    "mailalias".into()
}
fn d_mail_group() -> String {
    "mail".into()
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
    /// Keeps an account that already exists under another name. Default: the
    /// local part of the person's main address. `<name>@<default_domain>` is
    /// an address of the person.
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

/// How a signature is built, see `signature`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignatureCfg {
    /// The id of the person whose data the team addresses carry.
    pub owner: String,
    /// The sender name of a team address that has no entry in `names`.
    pub team_name: String,
    /// Sender names of single addresses (also personal ones).
    #[serde(default)]
    pub names: BTreeMap<String, String>,
    /// Team addresses that only receive: no signature is made for them.
    #[serde(default)]
    pub receive_only: Vec<String>,
    /// Addresses of a person that are no sending addresses (a sign-in name):
    /// no sender name is set for them and their name line is the display name.
    #[serde(default)]
    pub sign_in_only: Vec<String>,
    /// The booking link rule.
    pub booking: BookingCfg,
    /// The plain text layout.
    pub text: Layout,
    /// The HTML layout.
    pub html: Layout,
}

/// The booking link: one rule, one list of people.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookingCfg {
    /// An https link. `{booking}` is replaced by the person's first booking
    /// name (`olivia`), so the rule can be one fixed link today and
    /// `https://connect.{booking}.example.org/` later.
    pub link: String,
    /// The people (declared ids) whose signature has the booking line.
    #[serde(default)]
    pub people: Vec<String>,
}

/// One layout: lines of items, joined by `sep` inside a line.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub sep: String,
    pub lines: Vec<Line>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    /// HTML only: the markup around the joined items; `{}` is the content.
    pub wrap: Option<String>,
    /// Text only: appended to the merged label of `same` items.
    pub same_suffix: Option<String>,
    pub items: Vec<Item>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// The item appears only when all of these attributes have a value.
    #[serde(default)]
    pub attrs: Vec<String>,
    /// The wording: `{name}`, `{attr}`, `{attr:url}`, `{attr:e164}`.
    pub t: String,
    /// Text only: when `with` has the same number as the item's first
    /// attribute, the item is merged into one `label, label: same number`.
    pub same: Option<Same>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Same {
    pub with: String,
    pub label: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The mail domains. Every address must belong to one of them.
    pub domains: Vec<String>,
    /// How a domain is referenced in the plan; `{domain}` is replaced.
    #[serde(default = "d_domain_ref")]
    pub domain_ref: String,
    /// Domain of the computed addresses and of the account names. Must be one
    /// of `domains`; may be left out when there is exactly one domain.
    pub default_domain: Option<String>,
    /// Only a person who lists this group gets a mail account.
    #[serde(default = "d_mail_group")]
    pub mail_group: String,
    #[serde(default)]
    pub names: NamesCfg,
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
    /// Signatures; without this section `cmlu signatures` has nothing to do.
    pub signature: Option<SignatureCfg>,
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
        } else if self.domains.len() == 1 {
            self.default_domain = Some(self.domains[0].clone());
        }
        for s in &mut self.names.bare_surnames {
            if let Ok(n) = crate::names::normalize_surname(s) {
                *s = n;
            }
        }
        for k in &mut self.leave_alone {
            *k = k.to_ascii_lowercase();
        }
        if let Some(s) = &mut self.signature {
            s.names = std::mem::take(&mut s.names)
                .into_iter()
                .map(|(k, v)| (k.to_ascii_lowercase(), v))
                .collect();
            for k in s.receive_only.iter_mut().chain(&mut s.sign_in_only) {
                *k = k.to_ascii_lowercase();
            }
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
        if self.attributes.mailbox.is_empty() || self.attributes.alias.is_empty() {
            return Err("config: attribute names must not be empty".into());
        }
        if self.attributes.mailbox == self.attributes.alias {
            return Err("config: `attributes.mailbox` and `attributes.alias` must differ".into());
        }
        if self.mail_group.trim().is_empty() {
            return Err("config: `mail_group` must not be empty".into());
        }
        if self.team_prefix.is_empty() {
            return Err("config: `team_prefix` must not be empty".into());
        }
        match &self.default_domain {
            Some(d) if !self.domains.contains(d) => {
                return Err(format!(
                    "config: `default_domain` {d:?} is not in `domains`"
                ));
            }
            None => return Err("config: `default_domain` is required (several domains)".into()),
            _ => {}
        }
        for s in &self.names.bare_surnames {
            crate::names::normalize_surname(s)
                .map_err(|e| format!("config: names.bare_surnames {s:?}: {e}"))?;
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
        if let Some(s) = &self.signature {
            if s.owner.trim().is_empty() || s.team_name.trim().is_empty() {
                return Err(
                    "config: signature.owner and signature.team_name must not be empty".into(),
                );
            }
            for (k, v) in &s.names {
                if split_key(k).is_none() || v.trim().is_empty() {
                    return Err(format!(
                        "config: signature.names.{k:?} must be name@domain = a name"
                    ));
                }
            }
            for k in s.receive_only.iter().chain(&s.sign_in_only) {
                if split_key(k).is_none() {
                    return Err(format!(
                        "config: signature.receive_only and sign_in_only: {k:?} is not of the form name@domain"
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

    /// The default mail domain (always set after `parse`).
    pub fn domain(&self) -> &str {
        self.default_domain.as_deref().unwrap_or_default()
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
        assert_eq!(c.attributes.alias, "mailalias");
        assert_eq!(c.mail_group, "mail");
        assert_eq!(c.default_domain.as_deref(), Some("example.org"));
        assert!(c.names.bare_surnames.is_empty());
        assert_eq!(c.team_prefix, "mailbox_");
        assert_eq!(c.domain_ref("example.org"), "<ref:Domain:example.org>");
    }

    #[test]
    fn names_config_is_normalized() {
        let c = Config::parse(
            "domains=[\"a.org\"]\n[names]\nbare_surnames=[\"Sample\",\"von Arx\",\"M\u{fc}ller\"]",
        )
        .unwrap();
        assert_eq!(c.names.bare_surnames, ["sample", "vonarx", "mueller"]);
        assert_eq!(c.domain(), "a.org");
    }

    #[test]
    fn bad_configs_are_rejected() {
        for t in [
            "domains=[]",
            "domains=[\"a b\"]",
            "domains=[\"example.org\",\"example.net\"]",
            "domains=[\"example.org\"]\nmail_group=\" \"",
            "domains=[\"example.org\"]\n[attributes]\nalias_prefix=\"x\"",
            "domains=[\"example.org\"]\n[attributes]\nalias_count=3",
            "domains=[\"example.org\"]\n[attributes]\nalias=\"mailbox\"",
            "domains=[\"example.org\"]\n[names]\nbare_surnames=[\"\u{418}\"]",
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
