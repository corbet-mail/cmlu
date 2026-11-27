# cmlu

The mail user tool. Our people and groups are declared in LLDAP declaration
files (`users.json`, `groups.json`). cmlu turns that declaration into the
account part of a mail-server plan, so the accounts are created and kept up to
date from one source. It sits in front of [cmlp](https://forge.sample.ch/sample-mail/cmlp):

```
cmlu render --users users.json --groups groups.json --config cmlu.toml --out plan/
stalwart-cli snapshot ... | cmlp diff -c cmlp.toml plan/       # drift report
cmlp render plan/ | stalwart-cli apply --stdin                 # plan -> server
```

cmlu never talks to a server and starts no process. Same input, same output:
stable ordering, no timestamps, byte-identical to the form `cmlp normalize`
writes.

## Commands

### `cmlu render --users F --groups F --config F --out DIR`

Writes `DIR/Account.json` (nothing else in `DIR` is touched). With `--prune-list FILE --server-plan DIR` it also writes the accounts in `DIR/Account.json` (cmlp normalized form) that are neither declared nor left alone, one per line: name, domain, type, tab separated. cmlu never deletes. Exit code `0`
written, `1` the declaration has problems (nothing is written, the problems go
to standard error), `2` error (unreadable or broken input).

### `cmlu check --users F --groups F --config F`

Validates without writing. Exit code `0` valid (one `ok:` line), `1` problems
(one line each on standard output, each naming the offending entry), `2`
error. It reports:

* an address outside the configured domains, a malformed address, a catch-all
  address (not supported),
* an address claimed twice (mailbox or alias, person or group, case
  insensitive),
* an account name+domain claimed twice, or one that is on the leave-alone list,
* alias attributes with a gap (`mailalias3` set, `mailalias2` empty), or
  outside `1..alias_count`,
* a person who is a member of a team group that is not declared,
* with `members_without_mailbox = "fail"`, a team member without a mailbox.

* a plus-form address in the declaration, or an extra alias that is not a
  plus-form of an address of its account.

Notes that are not errors (a team member skipped for lack of a mailbox, a
team group without mailbox, a created account) are lines `note: ...` on
standard output of `check` and standard error of `render`.

## Mapping

| Declaration | Plan (`Account.json`, key `name\|domain`) |
|---|---|
| person with `mailbox` | `User` account, `name` = local part of the mailbox, domain = domain of the mailbox: the primary address IS the mailbox, no id-named address exists. `[people.<id>] account_name` keeps an account that already exists under another name; then `<name>@<domain>` is an address too (a note says so) and the mailbox becomes alias 0 |
| `mailalias1..N` | the user's `aliases` (`0`, `1`, ...); each alias has its own `domainId` |
| `accounts."name@domain".extra_aliases` | server-only plus-form aliases, appended after the declared ones, never replacing them |
| `displayName` | `description` (`user_description = "none"` turns it off) |
| group `<team_prefix>x` with `mailbox` | `Group` account, `name` = local part of the mailbox, domain = its domain |
| the group's `mailalias1..N` | the group's `aliases`; the mailbox is the name, not an alias |
| the person's `groups` entries that are teams | `memberGroupIds` on the person's account (`{"<ref:Account:support\|example.org>": true}`), always present on users so a removal propagates |
| person without mailbox, member of a team | per `members_without_mailbox`: `skip` (default: no account, no address; `check` prints a note), `fail`, or `create` (account named after the id in `default_domain`: `<id>@<default_domain>` becomes a deliverable address, a note says so) |

Everything else in an account (`locale`, `roles`, `quotas`, ...) comes from
built-in defaults, then `[defaults.user]` / `[defaults.group]`, then
`[overrides."name@domain"]`; each replaces whole top-level fields (`aliases`, `name` and `domainId` cannot be overridden).

## Config

`examples/cmlu.toml` is a complete, synthetic example.

| Key | Meaning |
|---|---|
| `domains` | the mail domains (required) |
| `domain_ref` | how a domain is referenced in the plan; default `<ref:Domain:{domain}>` |
| `default_domain` | domain for members without a mailbox |
| `members_without_mailbox` | `skip` (default), `fail`, `create` |
| `people.<id>.account_name` | legacy account name for a person |
| `accounts."name@domain".extra_aliases` | server-only plus-form aliases (base must be an address of the account) |
| `user_description` | `display-name` (default) or `none` |
| `team_prefix` | default `mailbox_` |
| `attributes.mailbox`, `.alias_prefix`, `.alias_count` | defaults `mailbox`, `mailalias`, `12` |
| `defaults.user`, `defaults.group` | top-level account fields replacing the built-ins |
| `overrides."name@domain"` | per-account fields (facts only the server knows) |
| `leave_alone` | accounts (`name@domain`) that exist on the server but not in the declaration; never generated, and a declared account that would take their place is an error |

## What it deliberately does not do

* No network, no server contact, no secrets, no credentials.
* No pruning: an account removed from the declaration disappears from the
  plan, and cmlp does not delete on the server (`cmlp diff` reports it).
* No catch-all addresses (`@example.org`). Plus-forms (`a+x@example.org`) are
  rejected in the declaration; they are allowed only as server-only
  `extra_aliases` in the config.
* It does not read LDAP; the declaration files are the input.

## Build and test

```
cargo build --release
cargo fmt --check && cargo clippy -- -D warnings && cargo test
nix build .#default      # runs the tests in the sandbox
```

## License

LGPL-3.0-or-later. See `COPYING.LESSER` (the LGPL) and `COPYING` (the GPL it
builds on). Every source file carries an SPDX header.
