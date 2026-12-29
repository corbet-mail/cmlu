# cmlu

<!-- ccid:security:begin (rendered by ccid render; do not edit by hand) -->
**Security and dependencies:** watched by Renovate (with OSV vulnerability alerts); an update is merged only when its tests pass. See the [security policy](SECURITY.md).
<!-- ccid:security:end -->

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

## Where the addresses come from

Addresses of people are not stored. They are computed from the person's names
by fixed rules (`src/names.rs`); only what cannot be computed is stored, in
one list attribute. A person has `id`, `firstName`, `lastName`,
`displayName`, `email` (a contact address, never a mailbox and never used as
a mail address by cmlu), `groups`, and optionally the list attribute
(`mailalias`, a JSON array of address strings).

**Who gets an account.** Only a person who lists the mail group
(`mail_group`, default `mail`). Everyone else gets none; their teams follow
`members_without_mailbox`.

**Names.** A name is folded to `[a-z0-9-]`: `ä ö ü ß` become `ae oe ue ss`,
other Latin letters with diacritics map to their base letters (`é→e`,
`ø→o`, `æ→ae`, `ł→l`, ...), apostrophes are dropped, hyphens are kept. Any
other character (another script, punctuation) makes the name not computable.

| Field | Rule | Example |
|---|---|---|
| `firstName` | split at whitespace; a token that ends with `.` or has one letter is an initial and gives nothing; a hyphenated token gives the whole name, then each part (one-letter parts skipped); duplicates removed | `Alice B. Rose` gives alice, rose; `Lena-Marie` gives lena-marie, lena, marie |
| `lastName` | whitespace removed, hyphens kept; initials only counts as empty | `de la Cruz` gives delacruz; `Müller-Lüdenscheidt` gives mueller-luedenscheidt; `C.` is empty |

**Computed addresses** (all in `default_domain`, in this order):

| Surname | Addresses |
|---|---|
| in `[names] bare_surnames` | `<first>@` for every first name |
| other, not empty | `<first>.<surname>@` for every first name |
| empty, first names present | `<id>@` |
| empty fields (a handle such as `fennec`) | `<id>@` |
| first names empty (initials only, or surname only), or not computable | none; a problem for a person in the mail group ("no mail service until it is filled in"), silently nothing otherwise |

Then the stored extras (the list attribute) in declared order. They must be in
a configured domain, are not plus-forms, and must not repeat a computed
address ("already computed, remove it from the list"). The main address is the
person's mail address in the directory (`email`) when it is in the default
domain: which of several first names somebody goes by cannot be computed. Else
it is the first computed one, else the first extra, else the account's own
address.

**Account.** The user name and the mail account are two different things.
The user name is the LLDAP `id` (`noras`, `lenah`). The mail account is named
after the local part of the person's main address (else the `id`, as for a
handle such as `fennec`). The name is assigned when the person is created. A
plan never renames an account, so when the main address of a person changes
later, rename the account on the server first and keep the old name as a stored
extra: programs that sign in with it, and mail to it, still arrive, and
`no_sender` of `cmlu-identities-apply` keeps it off the list of senders. Or pin
the old account name in `[people.<id>] account_name`, which always wins (`cmlu
keep` reports an account that would vanish). The account's own address
`<account>@<default_domain>` is one of the person's addresses; `<id>@` is not,
unless it is the account's own address or a computed or stored one. In the
plan, a person's aliases are every address except the account's own, computed
first, then extras (with the default, the main address is the account, so it
is no alias). A team (group `<team_prefix>*` with the `mailbox` attribute)
keeps the same list attribute for its aliases.

**Booking names** (reported, not used in the plan): for a bare surname every
first name, for everyone else the `id`.

**Taken names.** Every person in the declaration takes its names, with or
without an account (a person is never removed from the declaration, only
stripped of groups): the computed addresses, the extras, the account address (when there is an
account or a pin) and the booking names. The id alone reserves nothing. An address claimed by two owners
(person, team) and a booking name claimed by two people are problems that
name both.

Retired: a person with a `mailbox` attribute, or anyone with numbered
`mailalias1..N` attributes, is a problem; the config keys `alias_prefix` and
`alias_count` are gone.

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
  address (not supported), a plus-form in the declaration,
* an address claimed twice (person or team, case insensitive), a booking name
  claimed twice,
* an extra that is already computed, listed twice or the account's own address,
* a list attribute that is not an array of non-empty strings,
* a person with a `mailbox` attribute, numbered alias attributes,
* a person in the mail group whose first name is missing or not computable,
* an account name+domain claimed twice, or one that is on the leave-alone list,
* a person who is a member of a team group that is not declared,
* with `members_without_mailbox = "fail"`, a team member outside the mail group,
* an extra alias in the config that is not a plus-form of an address of its
  account.

Notes that are not errors (a team member skipped for lack of an account, a
team group without mailbox, a created account) are lines `note: ...` on
standard output of `check` and standard error of `render`.

### `cmlu names --users F --groups F --config F [--json]`

One tab-separated line per person, sorted by id: id, account (`-` when the
person has none), main address, all addresses (space separated), booking
names, and the marker `reserved` for people outside the mail group (the
addresses shown are then only reserved, not delivered). `--json` prints an
array of objects (`id`, `account`, `mail`, `main`, `addresses`, `booking`).
Problems go to standard error, exit code `1`.

### `cmlu claims --users F --groups F --config F [--claim mailbox] [--check FILE]`

Without `--check`, prints `{"claim": "<name>", "users": {"<id>": "<account>@<default domain>", ...}}`
for every person with a mail account. With `--check FILE` (the same shape) it
reports a person with an account and no entry, an entry of a person without an
account (or not declared), and an entry that is none of the person's
addresses. Exit code `1` on problems.

### `cmlu signatures --users F --groups F --config F [--out FILE | --check FILE [--sender-names FILE]]`

Makes the signature of every address of the generated accounts and prints
`{"<address>": {"name": ..., "text": ..., "html": ...}}` (sorted, two spaces of
indent, a final newline), or writes it to `--out`. `--check FILE` compares the
file with what the declaration generates, byte for byte (exit `1` when it
differs). With `--check`, `--sender-names FILE` also holds a sender-names file
(`{"default": ..., "names": {address: name}, "receive_only": [address]}`) against
the generated signatures: each name in `names` is that address's sender name, some
address carries the default name, no receive-only address has a signature (one
line per problem on standard output, exit `1`). Exit code `1` also for problems in the declaration or the layout
(on standard error), `2` for a config without a `[signature]` section.
`cmlu check` checks a configured layout too.

Nobody types a signature. See "Signatures" below.

### `cmlu keep --base-plan DIR_OR_FILE --plan DIR_OR_FILE [--release ADDRESS]...`

Compares two rendered `Account.json` files (or the directories holding them).
Every address of the base plan (an account's `name@domain` and each alias,
domain from its `<ref:Domain:x>`) must be on the same account in the new
plan, and every base account must still exist, unless the address is released.
One line per vanished or moved address (`address A of account X is gone`,
`... moved to account Y`), exit code `1`; otherwise one `ok:` line with the
counts of addresses kept, added and released. New addresses are fine.

### `cmlu add-person --users F --groups F --config F --first NAMES [--last NAME] [--id ID] [--display TEXT] [--email ADDRESS] [--group G]... [--dry-run]`

Adds a person to `users.json`. The id is `--id` (`^[a-z][a-z0-9]*$`, not an
existing id or account name), else the first of this ladder that is free,
with B the first first name up to its first hyphen, P the first letter of the
next first-name part (second part of a hyphenated name, else the second
token), L the surname (letters only): `B+L[0]`, `B+P+L[0]`, then `B+[P]+L[0..k]`
for k = 2.., then `B+L[0]+n` for n = 2.. A person without surname needs `--id`.
The display name defaults to first names and surname; the contact `email`
defaults to the main computed address when the person is in the mail group,
else `--email` is required. Every `--group` must exist. The whole declaration
is checked with the new person; on a problem nothing changes (exit `1`). The
file is not re-serialized: one line is inserted in the file's own style (one
person per line, non-ASCII as `\uXXXX`, sorted by id), the neighbouring comma
is fixed, every other byte stays, and the result is written atomically.

Exit codes of all commands: `0` fine, `1` problems, `2` error.

## Signatures

The data of a person is a set of flat string attributes next to the standard
ones in `users.json`: `phone`, `place`, `signal`, `threema`, `whatsapp`,
`telegram`, `matrix`, `linkedin`. A value that does not fit the format its
link needs (a phone number is `+` and digits with spaces, a Threema id is
eight capital letters or digits, a Matrix id is `@name:host`, ...) is a
problem, never a broken link. The attributes must be declared in the LLDAP
user schema as plain strings (that check belongs to the declaration's own
checker, cmlu does not read the schema).

The wording and the layout are ONE template in the configuration: lines of
items for the text form and for the HTML form (`[signature.text]`,
`[signature.html]`). An item appears only when all its `attrs` have a value; a
line without an item drops out. Placeholders: `{name}`, `{attr}`,
`{attr:url}` (percent-encoded), `{attr:e164}` (`+` and digits). A text item
with `same = { with = "phone", label = "Signal" }` merges with the other
items of its line that carry the same number: `Signal, WhatsApp: same
number`. An item that uses an attribute it does not list, an unknown
placeholder or form, an image, or an HTML line without `wrap` is a problem.

Who carries whose data:

* an address of a team (`Group`) account carries the data of
  `signature.owner` and the sender name `signature.team_name`;
* an address of a person's account carries that person's data;
* `signature.names` fixes a sender name for single addresses (the owner's
  personal ones); any other address of a person sends as the first name
  field as it stands (several first names are not split up) and the last
  name, and the name line shows the same; when a part is missing: the display
  name, else what there is of the names, else the username;
* `signature.sign_in_only` lists addresses that are no sending address: no
  sender name (`name` is `null`), the name line is the display name, else
  first and last name, else the username;
* `signature.receive_only` lists team addresses that get no signature.

The booking line comes from `signature.booking`: `link` is one https link in
which `{booking}` is the person's first booking name, and `people` lists who
has a booking page. One fixed link for one person today
(`link = "https://connect.example.org/time"`, `people = ["olivia"]`), the
computed link later (`link = "https://connect.{booking}.example.org/"`, more
people): only these two values change.

## Mapping

| Declaration | Plan (`Account.json`, key `name\|domain`) |
|---|---|
| person in the mail group | `User` account, `name` = pinned `account_name`, else the local part of the main address, domain = `default_domain`; the other addresses are its `aliases` (`0`, `1`, ...), each with its own `domainId` |
| `accounts."name@domain".extra_aliases` | server-only plus-form aliases, appended after the declared ones, never replacing them |
| `displayName` | `description` (`user_description = "none"` turns it off) |
| group `<team_prefix>x` with `mailbox` | `Group` account, `name` = local part of the mailbox, domain = its domain |
| the group's list attribute | the group's `aliases`; the mailbox is the name, not an alias |
| the person's `groups` entries that are teams | `memberGroupIds` on the person's account (`{"<ref:Account:support\|example.org>": true}`), always present on users so a removal propagates |
| person outside the mail group, member of a team | per `members_without_mailbox`: `skip` (default: no account, no address; `check` prints a note), `fail`, or `create` (an account like a mail person's) |

Everything else in an account (`locale`, `roles`, `quotas`, ...) comes from
built-in defaults, then `[defaults.user]` / `[defaults.group]`, then
`[overrides."name@domain"]`; each replaces whole top-level fields (`aliases`, `name` and `domainId` cannot be overridden).

## Config

`examples/cmlu.toml` is a complete, synthetic example.

| Key | Meaning |
|---|---|
| `domains` | the mail domains (required) |
| `domain_ref` | how a domain is referenced in the plan; default `<ref:Domain:{domain}>` |
| `default_domain` | domain of computed addresses and account names; one of `domains` (optional with a single domain) |
| `mail_group` | only a person who lists this group gets an account; default `mail` |
| `names.bare_surnames` | surnames (compared normalized) whose people get addresses from the first name alone; default none |
| `members_without_mailbox` | `skip` (default), `fail`, `create` |
| `people.<id>.account_name` | pinned account name of a person (default: the local part of the main address) |
| `accounts."name@domain".extra_aliases` | server-only plus-form aliases (base must be an address of the account) |
| `user_description` | `display-name` (default) or `none` |
| `team_prefix` | default `mailbox_` |
| `attributes.mailbox`, `attributes.alias` | team mailbox attribute and the list attribute; defaults `mailbox`, `mailalias` |
| `defaults.user`, `defaults.group` | top-level account fields replacing the built-ins |
| `overrides."name@domain"` | per-account fields (facts only the server knows) |
| `signature` | the signatures: `owner`, `team_name`, `names."name@domain"`, `receive_only`, `booking.link`, `booking.people`, `text` and `html` layouts (see Signatures; optional) |
| `leave_alone` | accounts (`name@domain`) that exist on the server but not in the declaration; never generated, and a declared account that would take their place is an error |

## What it deliberately does not do

* No network, no server contact, no secrets, no credentials.
* No pruning: an account removed from the declaration disappears from the
  plan, and cmlp does not delete on the server (`cmlp diff` reports it).
* No catch-all addresses (`@example.org`). Plus-forms (`a+x@example.org`) are
  rejected in the declaration; they are allowed only as server-only
  `extra_aliases` in the config.
* It does not read LDAP; the declaration files are the input.

## The appliers: `cmlu-*-apply`

The `cmlu` binary itself never contacts a server. The package also ships four stdlib-only Python programs (`tools/`, `bin/cmlu-*`) that apply the directory part of a Stalwart server through its JMAP registry API, run by a deploy hook after a sync:

| Program | What it applies | Extra environment |
|---|---|---|
| `cmlu-members-apply` | creates missing User and Group accounts from the account plan, sets `memberGroupIds`, adds aliases and the description; never deletes or renames, never removes an address | `MEMBERS_PLAN` (plan file, default `/plan/Account.json`), `MEMBERS_APPLY_DRY_RUN=1` |
| `cmlu-identities-apply` | sender names and signatures of the identities of team addresses | `SENDER_NAMES_FILE`, `SIGNATURE_FILE`, `IDENTITIES_APPLY_DRY_RUN=1` |
| `cmlu-oidc-directory-apply` | the OIDC directory object, and nothing else | `OIDC_DIRECTORY_FILE`, `OIDC_DIRECTORY_APPLY_DRY_RUN=1` |
| `cmlu-authentication-apply` | `Authentication.directoryId` (which directory signs people in), then ReloadSettings | `AUTHENTICATION_FILE`, `AUTHENTICATION_APPLY_DRY_RUN=1` |

All four read the admin credential from `STALWART_RECOVERY_ADMIN` (`user:password`), reach the server at `STALWART_URL` (base URL, no default), and trust the CA file `STALWART_CA` (default `/ca/ca.crt`). Each is idempotent, prints names and counts only (never a secret) and exits 1 on any problem.

Offline tests: `tests/*.test.py` (run by the flake check `apply-tools`).

## Build and test

```
cargo build --release
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
nix build .#default      # runs the tests in the sandbox
```

## Releases

Each release on this forge (`https://git.corbet.ch/corbet-mail/cmlu/releases`) holds `SHA256SUMS` and two files: `cmlu-v<version>-x86_64-unknown-linux-musl`,
the tool as one static executable, and `cmlu-tools-v<version>.tar.gz`, its appliers (`cmlu-*-apply`) under `bin/`. They are built only when a release is
dispatched (`ccid release`), and packagers fetch them by version and checksum; the appliers need python3 where they run.

## License

`LGPL-3.0-only WITH LGPL-3.0-linking-exception`; see `LICENSE`. Every source file carries an SPDX header.
