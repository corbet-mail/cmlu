// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
// Copyright (C) 2026 Julian Corbet

//! End to end on the fixture people at example.org, and on invented people at
//! example.org / example.net.

use cmlu::{build::build, build::Output, config::Config, decl, plan};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

const USERS: &str = include_str!("fixtures/users.json");
const GROUPS: &str = include_str!("fixtures/groups.json");
const CONFIG: &str = include_str!("fixtures/cmlu.toml");
const EXPECTED: &str = include_str!("fixtures/Account.expected.json");
const EXAMPLE: &str = include_str!("../examples/cmlu.toml");

fn run(users: &str, groups: &str, config: &str) -> Output {
    let cfg = Config::parse(config).unwrap();
    build(
        &decl::parse_users(users).unwrap(),
        &decl::parse_groups(groups).unwrap(),
        &cfg,
    )
}

fn fixture() -> Output {
    run(USERS, GROUPS, CONFIG)
}

fn scratch(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn problems(users: &str, groups: &str, config: &str) -> Vec<String> {
    run(users, groups, config).problems
}

const MINI: &str = "domains=[\"example.org\",\"example.net\"]\ndefault_domain=\"example.org\"\n";

fn alias_names(item: &Value) -> Vec<String> {
    let a = item["aliases"].as_object().unwrap();
    (0..a.len())
        .map(|i| a[&i.to_string()]["name"].as_str().unwrap().to_string())
        .collect()
}

fn info<'a>(out: &'a Output, id: &str) -> &'a cmlu::build::PersonInfo {
    out.people.iter().find(|p| p.id == id).unwrap()
}

#[test]
fn fixture_is_valid_and_matches_the_golden_file() {
    let out = fixture();
    assert_eq!(out.problems, Vec::<String>::new());
    assert_eq!((out.users, out.groups), (5, 2));
    assert_eq!(plan::account_file_text(&out.items), EXPECTED);
}

#[test]
fn acceptance_case_of_the_fixture() {
    let out = fixture();
    let a = |k: &str| alias_names(&out.items[k]);
    assert_eq!(
        a("noras|example.org"),
        ["alice", "beth", "rose"],
        "noras: account noras, aliases in this order"
    );
    assert_eq!(info(&out, "noras").booking, ["alice", "beth", "rose"]);
    assert_eq!(
        a("lena.hoefli|example.org"),
        ["lena-marie.hoefli", "marie.hoefli"]
    );
    assert_eq!(info(&out, "lenah").booking, ["lenah"]);
    assert_eq!(a("carol.example|example.org"), Vec::<String>::new());
    assert_eq!(a("testuser|example.org"), ["test.user", "test"]);
    // no pin needed: the account follows the main address
    assert_eq!(info(&out, "carole").account, "carol.example");
    assert_eq!(info(&out, "hansm").account, "hans-paul.mueller");
    assert_eq!(
        alias_names(&out.items["hans-paul.mueller|example.org"]),
        ["hans.mueller", "paul.mueller"]
    );
    assert!(!info(&out, "hansm")
        .addresses
        .contains(&"hansm@example.org".to_string()));
    // the others have no account but their names are taken
    for id in ["admin", "cyrils", "fennec", "jonass"] {
        assert!(!info(&out, id).mail, "{id}");
    }
    assert_eq!(info(&out, "cyrils").computed, ["cyril@example.org"]);
    assert_eq!(info(&out, "cyrils").booking, ["cyril"]);
    assert_eq!(info(&out, "jonass").computed, ["jonas.stone@example.org"]);
    assert_eq!(info(&out, "fennec").computed, ["fennec@example.org"]);
    assert!(info(&out, "admin").computed.is_empty());
    // main addresses
    assert_eq!(info(&out, "noras").main, "alice@example.org");
    assert_eq!(info(&out, "lenah").main, "lena-marie.hoefli@example.org");
    assert_eq!(info(&out, "carole").main, "carol.example@example.org");
    assert_eq!(info(&out, "testuser").main, "test.user@example.org");
}

#[test]
fn people_and_teams_map_as_derived() {
    let out = fixture();
    let r = &out.items["noras|example.org"];
    assert_eq!(r["@type"], "User");
    assert_eq!(r["description"], "Alice Sample");
    assert_eq!(r["name"], "noras");
    assert_eq!(r["memberGroupIds"], json!({}));
    let c = &out.items["carol.example|example.org"];
    assert_eq!(
        c["memberGroupIds"],
        json!({"<ref:Account:sales|example.org>": true, "<ref:Account:ops|example.org>": true})
    );
    // a group is named after the local part; the mailbox is not an alias;
    // declared aliases first, then the server-only plus-forms
    let g = &out.items["sales|example.org"];
    assert_eq!(g["@type"], "Group");
    assert_eq!(g["description"], Value::Null);
    assert_eq!(alias_names(g), ["info", "sales+app"]);
    assert!(g.get("memberGroupIds").is_none());
    assert_eq!(
        r["aliases"]["0"]["domainId"],
        "<ref:Domain:example.org>".to_string()
    );
}

#[test]
fn only_the_mail_group_gets_an_account() {
    let users = r#"[{"id":"ann","firstName":"Ann","lastName":"Lee","groups":["mail"]},
        {"id":"ben","firstName":"Ben","lastName":"Lee","groups":["staff"]}]"#;
    let out = run(users, "[]", MINI);
    assert_eq!(out.problems, Vec::<String>::new());
    assert!(out.items.contains_key("ann.lee|example.org"));
    assert!(!out.items.contains_key("ben.lee|example.org"));
    // another mail group name
    let cfg = format!("{MINI}mail_group=\"post\"\n");
    let out = run(users, "[]", &cfg);
    assert!(out.items.is_empty());
}

#[test]
fn member_without_account_follows_the_switch() {
    let users = r#"[{"id":"ann","firstName":"Ann","lastName":"Lee","groups":["mail"]},
        {"id":"ben","firstName":"Ben","lastName":"Lee","groups":["mailbox_t"]}]"#;
    let groups = r#"[{"name":"mailbox_t","mailbox":"t@example.org"}]"#;
    // default: skip, with a clear note, no account and no address
    let out = run(users, groups, MINI);
    assert!(!out.items.contains_key("ben.lee|example.org"));
    assert!(out
        .notes
        .iter()
        .any(|n| n.contains("user ben") && n.contains("no account, no address")));
    // create is opt-in and says what it does
    let create = format!("{MINI}members_without_mailbox=\"create\"\n");
    let out = run(users, groups, &create);
    let b = &out.items["ben.lee|example.org"];
    assert_eq!(alias_names(b), Vec::<String>::new());
    assert_eq!(
        b["memberGroupIds"],
        json!({"<ref:Account:t|example.org>": true})
    );
    assert!(out
        .notes
        .iter()
        .any(|n| n.contains("ben.lee@example.org is a deliverable address")));
    let fail = format!("{MINI}members_without_mailbox=\"fail\"\n");
    assert_eq!(
        problems(users, groups, &fail),
        ["user ben: member of a team but not in the mail group mail"]
    );
}

#[test]
fn extra_aliases_merge_and_are_checked() {
    let users = r#"[{"id":"a","firstName":"Al","lastName":"Bee","groups":["mail"],"mailalias":["b@example.org"]}]"#;
    let cfg = |extra: &str| {
        format!("{MINI}[people.a]\naccount_name=\"a\"\n[accounts.\"a@example.org\"]\nextra_aliases={extra}\n")
    };
    let out = run(
        users,
        "[]",
        &cfg(r#"["a+x@example.org","B+y@example.org"]"#),
    );
    assert_eq!(out.problems, Vec::<String>::new());
    assert_eq!(
        alias_names(&out.items["a|example.org"]),
        ["al.bee", "b", "a+x", "b+y"]
    );
    // plus-forms in the declaration are rejected
    let p = problems(
        r#"[{"id":"a","firstName":"Al","lastName":"Bee","mailalias":["a+x@example.org"]}]"#,
        "[]",
        MINI,
    );
    assert_eq!(p.len(), 1);
    assert!(p[0].contains("plus-form") && p[0].contains("extra_aliases"));
    // extras must be plus-forms of an address of that account, unique, in a domain, on an existing account
    for (extra, what) in [
        (r#"["c+x@example.org"]"#, "not a plus-form of an address"),
        (r#"["b@example.org"]"#, "not a plus-form"),
        (r#"["a+x@example.com"]"#, "not in a configured domain"),
        (r#"["a+x@example.org","a+x@example.org"]"#, "claimed twice"),
    ] {
        let p = problems(users, "[]", &cfg(extra));
        assert!(p.iter().any(|l| l.contains(what)), "{extra}: {p:?}");
    }
    let p = problems(
        users,
        "[]",
        &format!("{MINI}[accounts.\"ghost@example.org\"]\nextra_aliases=[]\n"),
    );
    assert!(p[0].contains("no such generated account"));
    // an override must not replace aliases
    assert!(Config::parse(&format!(
        "{MINI}[overrides.\"a@example.org\"]\naliases={{}}\n"
    ))
    .is_err());
}

#[test]
fn stored_extras_are_validated() {
    let one = |extra: &str| {
        problems(
            &format!(
                r#"[{{"id":"a","firstName":"Al","lastName":"Bee","groups":["mail"],"mailalias":{extra}}}]"#
            ),
            "[]",
            &format!("{MINI}[people.a]\naccount_name=\"a\"\n"),
        )
    };
    assert_eq!(one(r#"["x@example.net"]"#), Vec::<String>::new());
    assert!(one(r#"["x@example.com"]"#)[0].contains("not in a configured domain"));
    assert!(one(r#"["nope"]"#)[0].contains("not an address"));
    let p = one(r#"["al.bee@example.org"]"#);
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(p[0].contains("user a") && p[0].contains("already computed, remove it from the list"));
    assert!(one(r#"["a@example.org"]"#)[0].contains("account's own address"));
    assert!(one(r#"["x@example.org","X@example.org"]"#)[0].contains("listed twice"));
    for (v, what) in [
        (r#""x@example.org""#, "not an array"),
        (r#"[5]"#, "non-string element"),
        (r#"[""]"#, "empty element"),
    ] {
        let p = one(v);
        assert!(p[0].starts_with("user a:") && p[0].contains(what), "{p:?}");
    }
}

#[test]
fn retired_attributes_are_problems() {
    let p = problems(
        r#"[{"id":"a","firstName":"Al","lastName":"Bee","mailbox":"a@example.org"}]"#,
        "[]",
        MINI,
    );
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(p[0].starts_with("user a:") && p[0].contains("people no longer store `mailbox`"));
    let p = problems(
        r#"[{"id":"a","firstName":"Al","lastName":"Bee","mailalias1":"x@example.org","mailalias12":"y@example.org"}]"#,
        "[]",
        MINI,
    );
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(p[0].contains("numbered alias attributes are no longer read; use the list `mailalias`"));
    assert!(p[0].contains("mailalias1") && p[0].contains("mailalias12"));
    // groups too
    let p = problems(
        "[]",
        r#"[{"name":"mailbox_t","mailbox":"t@example.org","mailalias1":"x@example.org"}]"#,
        MINI,
    );
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(p[0].starts_with("group mailbox_t:") && p[0].contains("numbered alias"));
    // blank values are not carried
    assert!(problems(
        r#"[{"id":"a","firstName":"Al","lastName":"Bee","mailbox":"","mailalias1":null}]"#,
        "[]",
        MINI
    )
    .is_empty());
    // removed config keys are rejected
    assert!(Config::parse(&format!("{MINI}[attributes]\nalias_count=3\n")).is_err());
    assert!(Config::parse(&format!("{MINI}[attributes]\nalias_prefix=\"x\"\n")).is_err());
}

#[test]
fn team_aliases_come_from_the_list() {
    let groups = r#"[{"name":"mailbox_t","mailbox":"t@example.org","mailalias":["a@example.org","b@example.net"]}]"#;
    let out = run("[]", groups, MINI);
    assert_eq!(out.problems, Vec::<String>::new());
    assert_eq!(alias_names(&out.items["t|example.org"]), ["a", "b"]);
    assert_eq!(
        out.items["t|example.org"]["aliases"]["1"]["domainId"],
        "<ref:Domain:example.net>"
    );
    let bad = r#"[{"name":"mailbox_t","mailbox":"t@example.org","mailalias":"a@example.org"}]"#;
    assert!(problems("[]", bad, MINI)[0].contains("not an array"));
}

#[test]
fn names_that_cannot_be_computed() {
    let users = |first: &str, last: &str, groups: &str| {
        format!(r#"[{{"id":"x","firstName":"{first}","lastName":"{last}","groups":{groups}}}]"#)
    };
    // in the mail group: a problem naming the person
    for (f, l) in [("", "Lee"), ("J.", "Lee"), ("Иван", "Lee"), ("Ann", "Ли")] {
        let p = problems(&users(f, l, r#"["mail"]"#), "[]", MINI);
        assert_eq!(p.len(), 1, "{f} {l}: {p:?}");
        assert!(
            p[0].starts_with("user x: first name missing or not computable: no mail service until it is filled in"),
            "{p:?}"
        );
    }
    // outside: silently nothing
    for (f, l) in [("", "Lee"), ("J.", "Lee"), ("Иван", "Lee")] {
        let out = run(&users(f, l, "[]"), "[]", MINI);
        assert_eq!(out.problems, Vec::<String>::new());
        assert!(out.people[0].computed.is_empty());
    }
    // the same problem without a surname is not one: the id is the address
    let out = run(&users("Ann", "", r#"["mail"]"#), "[]", MINI);
    assert_eq!(out.problems, Vec::<String>::new());
    assert_eq!(out.people[0].computed, ["x@example.org"]);
    assert_eq!(out.people[0].main, "x@example.org");
    assert!(out.items.contains_key("x|example.org"));
}

#[test]
fn main_address_falls_back_to_extras_then_the_account() {
    let users = r#"[{"id":"x","firstName":"","lastName":"Lee","groups":["mail"],"mailalias":["e@example.net"]},
        {"id":"y","firstName":"","lastName":"Lee","groups":["staff"]}]"#;
    let out = run(users, "[]", MINI);
    // x is in the mail group without a computable name: a problem, but the
    // info is still there
    assert_eq!(out.problems.len(), 1);
    assert_eq!(info(&out, "x").main, "e@example.net");
    assert_eq!(info(&out, "y").main, "y@example.org");
}

#[test]
fn account_name_is_the_main_address() {
    let users = r#"[{"id":"uid1","firstName":"First","lastName":"Last","groups":["mail"]}]"#;
    let out = run(users, "[]", MINI);
    // named after the main address, not the id; the main address is no alias
    assert!(out.items.contains_key("first.last|example.org"));
    assert!(!out.items.contains_key("uid1|example.org"));
    assert_eq!(
        alias_names(&out.items["first.last|example.org"]),
        Vec::<String>::new()
    );
    // the directory's own mail address says which one is the main one, computed
    // or not; one of another domain, or none that a mailbox can have, does not
    for (email, account, aliases) in [
        ("Second.Last@example.org", "second.last", vec!["first.last"]),
        (
            "nick@example.org",
            "nick",
            vec!["first.last", "second.last"],
        ),
        ("first@elsewhere.invalid", "first.last", vec!["second.last"]),
        ("first+x@example.org", "first.last", vec!["second.last"]),
        ("@example.org", "first.last", vec!["second.last"]),
        ("a b@example.org", "first.last", vec!["second.last"]),
        ("a|b@example.org", "first.last", vec!["second.last"]),
    ] {
        let users = format!(
            r#"[{{"id":"uid1","firstName":"First Second","lastName":"Last","email":"{email}","groups":["mail"]}}]"#
        );
        let out = run(&users, "[]", MINI);
        let account = format!("{account}|example.org");
        assert!(out.problems.is_empty(), "{:?}", out.problems);
        assert_eq!(alias_names(&out.items[&account]), aliases, "{email}");
        assert_eq!(info(&out, "uid1").main, account.replace('|', "@"));
    }
    // it is taken like every other address: a team or another person cannot
    // have it too, whether it names the account or a pinned name does
    let team = r#"[{"name":"mailbox_sales","mailbox":"sales@example.org"}]"#;
    let sales = r#"[{"id":"uid1","firstName":"First","lastName":"Last","email":"sales@example.org","groups":["mail"]}]"#;
    let pin = format!("{MINI}[people.uid1]\naccount_name=\"old\"\n");
    for cfg in [MINI, &pin] {
        assert!(problems(sales, team, cfg)
            .iter()
            .any(|l| l.contains("sales@example.org is claimed twice")));
    }
    // for a person without an account it is only where to reach them
    let outside = sales.replace("[\"mail\"]", "[\"staff\"]");
    assert!(problems(&outside, team, MINI).is_empty());
    // a pinned name wins and is an address of its own
    let cfg = format!("{MINI}[people.uid1]\naccount_name=\"old\"\n");
    let out = run(users, "[]", &cfg);
    assert_eq!(alias_names(&out.items["old|example.org"]), ["first.last"]);
    // two accounts of one name
    let two = r#"[{"id":"uid1","firstName":"First","lastName":"Last","groups":["mail"]},
        {"id":"x","firstName":"Ol","lastName":"Dee","groups":["mail"]}]"#;
    let cfg2 = format!("{cfg}[people.x]\naccount_name=\"old\"\n");
    assert!(problems(two, "[]", &cfg2)
        .iter()
        .any(|l| l.contains("old@example.org")));
    // without any address the id is the account name
    let h = r#"[{"id":"fox","firstName":"","lastName":"","groups":["mail"]}]"#;
    assert!(run(h, "[]", MINI).items.contains_key("fox|example.org"));
    // a first extra gives the name when nothing is computable
    let e = r#"[{"id":"zed","firstName":"J.","lastName":"","groups":["staff"],"mailalias":["z.x@example.org"]}]"#;
    let out = run(e, "[]", MINI);
    assert_eq!(out.people[0].account, "z.x");
}

#[test]
fn the_id_alone_reserves_nothing() {
    // an id equal to another person's main-address local part is no collision
    let users = r#"[{"id":"al","firstName":"Zoe","lastName":"Bee","groups":[]},
        {"id":"b","firstName":"Al","lastName":"Bee","groups":["mail"],"mailalias":["al@example.org"]}]"#;
    assert_eq!(problems(users, "[]", MINI), Vec::<String>::new());
    let users = r#"[{"id":"ben","firstName":"Zoe","lastName":"Bee","groups":["mail"]},
        {"id":"zed","firstName":"Ben","lastName":"Bee","groups":["mail"]}]"#;
    let out = run(users, "[]", MINI);
    assert_eq!(out.problems, Vec::<String>::new());
    assert_eq!(out.people[0].addresses, ["zoe.bee@example.org"]);
    // a person without any address reserves nothing
    let out = run(
        r#"[{"id":"admin","firstName":"J.","lastName":"C."}]"#,
        "[]",
        MINI,
    );
    assert!(out.people[0].computed.is_empty());
}

#[test]
fn bare_surnames_use_the_first_name_alone() {
    let users = r#"[{"id":"a","firstName":"Ann Beth","lastName":"Sample","groups":["mail"]},
        {"id":"b","firstName":"Cid","lastName":"SAMPLE"}]"#;
    let cfg = format!("{MINI}[names]\nbare_surnames=[\"sample\"]\n");
    let out = run(users, "[]", &cfg);
    assert_eq!(out.problems, Vec::<String>::new());
    assert_eq!(
        info(&out, "a").computed,
        ["ann@example.org", "beth@example.org"]
    );
    assert_eq!(info(&out, "b").computed, ["cid@example.org"]);
    assert_eq!(info(&out, "b").booking, ["cid"]);
    // without the setting the surname is part of the address
    let out = run(users, "[]", MINI);
    assert_eq!(
        info(&out, "a").computed,
        ["ann.sample@example.org", "beth.sample@example.org"]
    );
    assert_eq!(info(&out, "a").booking, ["a"]);
}

#[test]
fn taken_names_of_people_without_an_account() {
    // c has no account, but its computed address stays taken
    let users = r#"[{"id":"c","firstName":"Cy","lastName":"Doe","groups":[]},
        {"id":"d","firstName":"Di","lastName":"Doe","groups":["mail"],"mailalias":["cy.doe@example.net"]}]"#;
    // same local part in another domain is another address
    assert!(problems(users, "[]", MINI).is_empty());
    let users = r#"[{"id":"c","firstName":"Cy","lastName":"Doe","groups":[]},
        {"id":"d","firstName":"Di","lastName":"Doe","groups":["mail"],"mailalias":["cy.doe@example.org"]}]"#;
    let p = problems(users, "[]", MINI);
    assert!(
        p.len() == 1
            && p[0].contains("address cy.doe@example.org is claimed twice")
            && p[0].contains("user c")
            && p[0].contains("user d"),
        "{p:?}"
    );
}

#[test]
fn taken_names_person_against_person_and_team() {
    // two people with the same computed address
    let users = r#"[{"id":"a","firstName":"Al","lastName":"Bee","groups":["mail"]},
        {"id":"b","firstName":"Al","lastName":"Bee","groups":["mail"]}]"#;
    let p = problems(users, "[]", MINI);
    assert!(
        p.iter().any(
            |l| l.contains("address al.bee@example.org is claimed twice")
                && l.contains("user a")
                && l.contains("user b")
        ),
        "{p:?}"
    );
    // person against a team mailbox or alias
    let groups = r#"[{"name":"mailbox_t","mailbox":"al.bee@example.org"}]"#;
    let users = r#"[{"id":"a","firstName":"Al","lastName":"Bee","groups":["mail"]}]"#;
    let p = problems(users, groups, MINI);
    assert!(
        p.iter().any(|l| l.contains("al.bee@example.org")
            && l.contains("group mailbox_t")
            && l.contains("user a")),
        "{p:?}"
    );
    let groups =
        r#"[{"name":"mailbox_t","mailbox":"t@example.org","mailalias":["al.bee@example.org"]}]"#;
    assert!(!problems(users, groups, MINI).is_empty());
    // a person account name against a team account
    let users = r#"[{"id":"sales","firstName":"Zoe","lastName":"","groups":["mail"]}]"#;
    let groups = r#"[{"name":"mailbox_sales","mailbox":"sales@example.org"}]"#;
    let p = problems(users, groups, MINI);
    assert!(
        p.iter()
            .any(|l| l.contains("account sales@example.org is claimed twice")),
        "{p:?}"
    );
    // same id, different domain is fine
    let groups = r#"[{"name":"mailbox_sales","mailbox":"sales@example.net"}]"#;
    assert!(problems(users, groups, MINI).is_empty());
}

#[test]
fn taken_names_booking_names() {
    let cfg = format!("{MINI}[names]\nbare_surnames=[\"Sample\"]\n");
    // two bare people with one first name
    let users = r#"[{"id":"a","firstName":"Cy","lastName":"Sample","groups":[]},
        {"id":"b","firstName":"Cy Di","lastName":"Sample","groups":["mail"]}]"#;
    let p = problems(users, "[]", &cfg);
    assert!(
        p.iter()
            .any(|l| l.contains("booking name cy is claimed twice")
                && l.contains("user a")
                && l.contains("user b")),
        "{p:?}"
    );
    // a booking name against an id
    let users = r#"[{"id":"cy","firstName":"Zoe","lastName":"X","groups":[]},
        {"id":"b","firstName":"Cy","lastName":"Sample","groups":[]}]"#;
    let p = problems(users, "[]", &cfg);
    assert!(p.iter().any(|l| l.contains("booking name cy")), "{p:?}");
}

#[test]
fn prune_list_names_undeclared_accounts_only() {
    let server = r#"{"object":"Account","matchOn":["name","domainId"],"items":{
        "noras|example.org":{"@type":"User"},"gone|example.org":{"@type":"User"},
        "oldteam|example.org":{"@type":"Group"},"keep|example.org":{"@type":"User"}}}"#;
    let s = plan::server_accounts(server).unwrap();
    let out = fixture();
    let text = plan::prune_list(&s, &out.items, &["keep@example.org".to_string()]);
    assert_eq!(
        text,
        "gone\texample.org\tUser\noldteam\texample.org\tGroup\n"
    );
    assert!(plan::server_accounts("{}").is_err());
    assert!(plan::server_accounts(r#"{"object":"Domain","items":{}}"#).is_err());
}

#[test]
fn output_is_stable() {
    let a = plan::account_file_text(&fixture().items);
    assert_eq!(a, plan::account_file_text(&fixture().items));
    // the order of the input files does not matter
    let rev = |t: &str| {
        let mut v: Vec<Value> = serde_json::from_str(t).unwrap();
        v.reverse();
        serde_json::to_string(&v).unwrap()
    };
    let b = run(&rev(USERS), &rev(GROUPS), CONFIG);
    assert_eq!(a, plan::account_file_text(&b.items));
    let mut n1 = fixture().notes;
    let mut n2 = b.notes;
    n1.sort();
    n2.sort();
    assert_eq!(n1, n2);
}

#[test]
fn unknown_domain_and_bad_addresses_fail() {
    let users = r#"[{"id":"a","firstName":"A","lastName":"Ay","mailalias":["a@example.com","nope","@example.org",5]}]"#;
    let p = problems(users, "[]", MINI);
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(p[0].contains("non-string"));
    let users = r#"[{"id":"a","firstName":"A","lastName":"Ay","mailalias":["a@example.com","nope","@example.org"]}]"#;
    let p = problems(users, "[]", MINI);
    assert_eq!(p.len(), 3, "{p:?}");
    assert!(p[0].starts_with("user a mailalias 1") && p[0].contains("not in a configured domain"));
    assert!(p[1].contains("not an address"));
    assert!(p[2].contains("catch-all"));
}

#[test]
fn team_members_must_exist() {
    let users = r#"[{"id":"a","firstName":"Al","lastName":"Bee","groups":["mail","mailbox_ghost","other"]}]"#;
    let p = problems(users, "[]", MINI);
    assert_eq!(p, ["user a: member of undeclared team group mailbox_ghost"]);
}

#[test]
fn leave_alone_accounts_are_protected() {
    let cfg =
        format!("{MINI}leave_alone=[\"Old@example.org\"]\n[people.old]\naccount_name=\"old\"\n");
    let users = r#"[{"id":"old","firstName":"Ol","lastName":"Dee","groups":["mail"]}]"#;
    let p = problems(users, "[]", &cfg);
    assert_eq!(
        p,
        ["account old@example.org (user old) is on the leave-alone list"]
    );
    // never emitted when not declared
    let out = run("[]", "[]", &cfg);
    assert!(out.items.is_empty() && out.problems.is_empty());
}

#[test]
fn bad_input_is_an_error_not_a_panic() {
    for t in [
        "",
        "null",
        "[1]",
        "{\"id\":1}",
        "[{\"id\":\"a\",\"groups\":[null]}]",
        "[{\"id\":\"a\",\"firstName\":5}]",
    ] {
        assert!(decl::parse_users(t).is_err(), "{t}");
    }
}

#[test]
fn the_example_config_works() {
    let users = r#"[{"id":"bob","firstName":"Bob","lastName":"Sample","groups":["mail","mailbox_support"]},
        {"id":"eve","firstName":"Eve","lastName":"Example","groups":["mail"]}]"#;
    let groups = r#"[{"name":"mailbox_support","mailbox":"support@example.org","mailalias":["help@example.org"]}]"#;
    let out = run(users, groups, EXAMPLE);
    assert_eq!(out.problems, Vec::<String>::new());
    assert_eq!(
        out.items["bobby|example.org"]["quotas"],
        json!({"maxAppPasswords": 20})
    );
    assert_eq!(info(&out, "eve").computed, ["eve@example.org"]);
    assert_eq!(
        alias_names(&out.items["support|example.org"]),
        ["help", "support+app1", "help+app2"]
    );
}

// ---- the command line ----

fn cmlu() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cmlu"))
}

struct Run {
    code: i32,
    out: String,
    err: String,
}

fn exec(args: &[&str]) -> Run {
    let o = cmlu().args(args).output().unwrap();
    Run {
        code: o.status.code().unwrap(),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
        err: String::from_utf8_lossy(&o.stderr).into_owned(),
    }
}

struct Files {
    dir: PathBuf,
    users: String,
    groups: String,
    config: String,
}

fn files(name: &str) -> Files {
    let dir = scratch(name);
    for (n, t) in [
        ("users.json", USERS),
        ("groups.json", GROUPS),
        ("cmlu.toml", CONFIG),
    ] {
        std::fs::write(dir.join(n), t).unwrap();
    }
    let p = |n: &str| dir.join(n).display().to_string();
    Files {
        users: p("users.json"),
        groups: p("groups.json"),
        config: p("cmlu.toml"),
        dir,
    }
}

impl Files {
    fn cmd(&self, sub: &str, extra: &[&str]) -> Run {
        let mut a = vec![
            sub,
            "--users",
            &self.users,
            "--groups",
            &self.groups,
            "--config",
            &self.config,
        ];
        a.extend_from_slice(extra);
        exec(&a)
    }
}

#[test]
fn cli_check_and_render() {
    let f = files("cli");
    let o = f.cmd("check", &[]);
    assert_eq!(o.code, 0, "{}", o.out);
    assert!(o.out.contains("ok: 5 user account(s), 2 group account(s)"));
    let out = f.dir.join("plan");
    let out_s = out.display().to_string();
    let o = f.cmd("render", &["--out", &out_s]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(
        std::fs::read_to_string(out.join("Account.json")).unwrap(),
        EXPECTED
    );
    // the same run again gives the same bytes
    let before = std::fs::read(out.join("Account.json")).unwrap();
    f.cmd("render", &["--out", &out_s]);
    assert_eq!(before, std::fs::read(out.join("Account.json")).unwrap());
}

#[test]
fn cli_exit_codes() {
    let f = files("cli-bad");
    let bad = f.dir.join("bad-users.json");
    let bad_s = bad.display().to_string();
    std::fs::write(
        &bad,
        r#"[{"id":"a","firstName":"Ann","lastName":"Bee","groups":["mail"],"mailbox":"a@example.org"}]"#,
    )
    .unwrap();
    let o = exec(&[
        "check", "--users", &bad_s, "--groups", &f.groups, "--config", &f.config,
    ]);
    assert_eq!(o.code, 1);
    assert_eq!(o.out.lines().filter(|l| !l.starts_with("note:")).count(), 1);
    // render with problems writes nothing
    let out = f.dir.join("no-plan");
    let o = exec(&[
        "render",
        "--users",
        &bad_s,
        "--groups",
        &f.groups,
        "--config",
        &f.config,
        "--out",
        &out.display().to_string(),
    ]);
    assert_eq!(o.code, 1);
    assert!(!out.exists());
    // unreadable and broken input
    let o = exec(&[
        "check",
        "--users",
        "/nonexistent",
        "--groups",
        &f.groups,
        "--config",
        &f.config,
    ]);
    assert_eq!(o.code, 2);
    std::fs::write(&bad, "not json").unwrap();
    let o = exec(&[
        "check", "--users", &bad_s, "--groups", &f.groups, "--config", &f.config,
    ]);
    assert_eq!(o.code, 2);
}

#[test]
fn cli_prune_list() {
    let f = files("cli-prune");
    let sp = f.dir.join("server");
    std::fs::create_dir_all(&sp).unwrap();
    std::fs::write(
        sp.join("Account.json"),
        r#"{"object":"Account","matchOn":["name","domainId"],"items":{"noras|example.org":{"@type":"User"},"zed|example.org":{"@type":"User"}}}"#,
    )
    .unwrap();
    let (out, list) = (f.dir.join("plan"), f.dir.join("prune.txt"));
    let (out_s, list_s, sp_s) = (
        out.display().to_string(),
        list.display().to_string(),
        sp.display().to_string(),
    );
    let o = f.cmd(
        "render",
        &[
            "--out",
            &out_s,
            "--prune-list",
            &list_s,
            "--server-plan",
            &sp_s,
        ],
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(
        std::fs::read_to_string(&list).unwrap(),
        "zed\texample.org\tUser\n"
    );
    // the two flags go together
    let o = f.cmd("render", &["--out", &out_s, "--prune-list", &list_s]);
    assert_eq!(o.code, 2);
}

const NAMES_TEXT: &str = "\
admin\t-\t-\t-\tadmin\treserved
carole\tcarol.example\tcarol.example@example.org\tcarol.example@example.org\tcarole
cyrils\t-\tcyril@example.org\tcyril@example.org\tcyril\treserved
fennec\t-\tfennec@example.org\tfennec@example.org\tfennec\treserved
hansm\thans-paul.mueller\thans-paul.mueller@example.org\thans-paul.mueller@example.org hans.mueller@example.org paul.mueller@example.org\thansm
jonass\t-\tjonas.stone@example.org\tjonas.stone@example.org\tjonass\treserved
lenah\tlena.hoefli\tlena-marie.hoefli@example.org\tlena-marie.hoefli@example.org lena.hoefli@example.org marie.hoefli@example.org\tlenah
noras\tnoras\talice@example.org\talice@example.org beth@example.org rose@example.org noras@example.org\talice beth rose
testuser\ttestuser\ttest.user@example.org\ttest.user@example.org test@example.org testuser@example.org\ttestuser
";

#[test]
fn cli_names() {
    let f = files("cli-names");
    let o = f.cmd("names", &[]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(o.out, NAMES_TEXT);
    let o = f.cmd("names", &["--json"]);
    assert_eq!(o.code, 0);
    let v: Value = serde_json::from_str(&o.out).unwrap();
    assert_eq!(v.as_array().unwrap().len(), 9);
    assert_eq!(
        v[7],
        json!({"id":"noras","account":"noras","mail":true,"main":"alice@example.org",
        "addresses":["alice@example.org","beth@example.org","rose@example.org","noras@example.org"],
        "booking":["alice","beth","rose"]})
    );
    assert_eq!(
        v[2],
        json!({"id":"cyrils","account":null,"mail":false,"main":"cyril@example.org",
        "addresses":["cyril@example.org"],"booking":["cyril"]})
    );
    assert_eq!(v[0]["main"], Value::Null);
    assert_eq!(v[0]["addresses"], json!([]));
    // the keys keep the documented order
    assert!(o.out.find("\"id\"").unwrap() < o.out.find("\"account\"").unwrap());
    assert!(o.out.find("\"main\"").unwrap() < o.out.find("\"addresses\"").unwrap());
    // problems: stderr, exit 1, nothing on stdout
    std::fs::write(
        f.dir.join("users.json"),
        r#"[{"id":"a","firstName":"","lastName":"X","groups":["mail"]}]"#,
    )
    .unwrap();
    let o = f.cmd("names", &[]);
    assert_eq!(o.code, 1);
    assert!(o.out.is_empty() && o.err.contains("user a: first name missing"));
}

#[test]
fn cli_claims_print() {
    let f = files("cli-claims");
    let o = f.cmd("claims", &[]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(
        o.out,
        "{\n  \"claim\": \"mailbox\",\n  \"users\": {\n    \"carole\": \"carol.example@example.org\",\n    \"hansm\": \"hans-paul.mueller@example.org\",\n    \"lenah\": \"lena.hoefli@example.org\",\n    \"noras\": \"noras@example.org\",\n    \"testuser\": \"testuser@example.org\"\n  }\n}\n"
    );
    let o = f.cmd("claims", &["--claim", "login"]);
    assert!(o.out.starts_with("{\n  \"claim\": \"login\""));
    // problems: nothing printed
    std::fs::write(
        f.dir.join("users.json"),
        r#"[{"id":"a","firstName":"","lastName":"X","groups":["mail"]}]"#,
    )
    .unwrap();
    let o = f.cmd("claims", &[]);
    assert_eq!((o.code, o.out.as_str()), (1, ""));
}

#[test]
fn cli_claims_check() {
    let f = files("cli-claims-check");
    let printed = f.cmd("claims", &[]).out;
    let file = f.dir.join("claims.json");
    let file_s = file.display().to_string();
    let check = |text: &str| {
        std::fs::write(&file, text).unwrap();
        f.cmd("claims", &["--check", &file_s])
    };
    let o = check(&printed);
    assert_eq!((o.code, o.out.as_str()), (0, "ok: claims file matches\n"));
    // any address of the person is accepted
    let o = check(&printed.replace("noras@example.org", "Alice@example.org"));
    assert_eq!(o.code, 0, "{}", o.out);
    // a person with an account has no entry
    let o = check(&printed.replace("    \"lenah\": \"lena.hoefli@example.org\",\n", ""));
    assert_eq!(o.code, 1);
    assert!(
        o.out.contains("user lenah has an account but no entry"),
        "{}",
        o.out
    );
    // an entry belongs to a person without an account (or no one)
    let o = check(&printed.replace(
        "\"carole\"",
        "\"cyrils\": \"cyril@example.org\", \"nobody\": \"x@example.org\", \"carole\"",
    ));
    assert_eq!(o.code, 1);
    assert!(o
        .out
        .contains("entry cyrils belongs to a person without an account"));
    assert!(o
        .out
        .contains("entry nobody belongs to a person who is not declared"));
    // an entry's value is not an address of the person
    let o = check(&printed.replace("testuser@example.org", "other@example.org"));
    assert_eq!(o.code, 1);
    assert!(o
        .out
        .contains("entry testuser: other@example.org is not an address"));
    // another claim name
    let o = check(&printed.replace("mailbox", "login"));
    assert_eq!(o.code, 1);
    assert!(o.out.contains("expected \"mailbox\""));
    // a broken file is an error
    assert_eq!(check("nope").code, 2);
    assert_eq!(check("{}").code, 2);
}

fn acct(items: &[(&str, &[&str])]) -> String {
    let mut m = serde_json::Map::new();
    for (key, aliases) in items {
        let al: serde_json::Map<String, Value> = aliases
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let (n, d) = a.split_once('@').unwrap();
                (
                    i.to_string(),
                    json!({"name": n, "domainId": format!("<ref:Domain:{d}>")}),
                )
            })
            .collect();
        m.insert(key.to_string(), json!({"@type": "User", "aliases": al}));
    }
    json!({"object":"Account","matchOn":["name","domainId"],"items":m}).to_string()
}

#[test]
fn cli_keep() {
    let d = scratch("cli-keep");
    let put = |name: &str, text: String| -> String {
        let dir = d.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Account.json"), text).unwrap();
        dir.display().to_string()
    };
    let base = put(
        "base",
        acct(&[
            ("a|x.org", &["a.one@x.org", "A.Two@X.org"]),
            ("b|x.org", &["b.one@x.org"]),
        ]),
    );
    let keep = |new: &str, rel: &[&str]| {
        let mut a = vec!["keep", "--base-plan", &base, "--plan", new];
        for r in rel {
            a.push("--release");
            a.push(r);
        }
        exec(&a)
    };
    // kept, and new addresses are fine; the file itself is accepted
    let same = put(
        "same",
        acct(&[
            ("a|x.org", &["a.one@x.org", "a.two@x.org", "a.new@y.org"]),
            ("b|x.org", &["b.one@x.org"]),
            ("c|x.org", &[]),
        ]),
    );
    let o = keep(&same, &[]);
    assert_eq!(
        (o.code, o.out.as_str()),
        (0, "ok: 5 address(es) kept, 2 added, 0 released\n"),
        "{}",
        o.out
    );
    let o = keep(&format!("{same}/Account.json"), &[]);
    assert_eq!(o.code, 0);
    // an address is gone
    let gone = put(
        "gone",
        acct(&[("a|x.org", &["a.one@x.org"]), ("b|x.org", &["b.one@x.org"])]),
    );
    let o = keep(&gone, &[]);
    assert_eq!(o.code, 1);
    assert_eq!(o.out, "address a.two@x.org of account a@x.org is gone\n");
    // released: fine, and counted
    let o = keep(&gone, &["A.Two@x.org"]);
    assert_eq!(
        (o.code, o.out.as_str()),
        (0, "ok: 4 address(es) kept, 0 added, 1 released\n")
    );
    // an address moved to another account
    let moved = put(
        "moved",
        acct(&[
            ("a|x.org", &["a.one@x.org"]),
            ("b|x.org", &["b.one@x.org", "a.two@x.org"]),
        ]),
    );
    let o = keep(&moved, &[]);
    assert_eq!(o.code, 1);
    assert_eq!(
        o.out,
        "address a.two@x.org of account a@x.org moved to account b@x.org\n"
    );
    assert_eq!(keep(&moved, &["a.two@x.org"]).code, 0);
    // an account is gone: all its addresses, its own one included
    let nob = put("nob", acct(&[("a|x.org", &["a.one@x.org", "a.two@x.org"])]));
    let o = keep(&nob, &[]);
    assert_eq!(o.code, 1);
    assert_eq!(
        o.out,
        "address b.one@x.org of account b@x.org is gone\naddress b@x.org of account b@x.org is gone\n"
    );
    let o = keep(&nob, &["b@x.org", "b.one@x.org"]);
    assert_eq!(
        (o.code, o.out.as_str()),
        (0, "ok: 3 address(es) kept, 0 added, 2 released\n")
    );
    // the same address on the same name in another domain is another account
    let dom = put(
        "dom",
        acct(&[
            ("a|y.org", &["a.one@x.org", "a.two@x.org"]),
            ("b|x.org", &["b.one@x.org"]),
        ]),
    );
    assert_eq!(keep(&dom, &[]).code, 1);
    // unreadable
    assert_eq!(keep("/nonexistent", &[]).code, 2);
}

const ADD: &[&str] = &["add-person"];

fn add(f: &Files, extra: &[&str]) -> Run {
    let mut a = vec![ADD[0]];
    a.extend_from_slice(extra);
    f.cmd(a[0], &a[1..])
}

fn lines_of(t: &str) -> Vec<String> {
    t.lines().map(str::to_string).collect()
}

#[test]
fn cli_add_person_dry_run_and_summary() {
    let f = files("cli-add-dry");
    let o = add(
        &f,
        &[
            "--first",
            "Dora",
            "--last",
            "Meier",
            "--group",
            "mail",
            "--dry-run",
        ],
    );
    assert_eq!(o.code, 0, "{}{}", o.out, o.err);
    assert!(o.out.contains("id: doram\n"));
    assert!(o.out.contains("account: dora.meier@example.org\n"));
    assert!(o.out.contains("addresses: dora.meier@example.org\n"));
    assert!(o.out.contains("booking: doram\n"));
    assert!(o.out.contains("dry run"));
    assert_eq!(std::fs::read_to_string(&f.users).unwrap(), USERS);
}

#[test]
fn cli_add_person_writes_one_line_and_nothing_else() {
    let f = files("cli-add-write");
    let orig = lines_of(USERS);
    // middle
    let o = add(
        &f,
        &[
            "--first", "Dora", "--last", "Meier", "--group", "mail", "--group", "staff",
        ],
    );
    assert_eq!(o.code, 0, "{}{}", o.out, o.err);
    let t = std::fs::read_to_string(&f.users).unwrap();
    let l = lines_of(&t);
    assert_eq!(l.len(), orig.len() + 1);
    let at = l.iter().position(|x| x.contains("\"doram\"")).unwrap();
    assert!(l[at - 1].contains("\"cyrils\"") && l[at + 1].contains("\"fennec\""));
    assert_eq!(
        l[at],
        "  {\"id\": \"doram\", \"email\": \"dora.meier@example.org\", \"displayName\": \"Dora Meier\", \"firstName\": \"Dora\", \"lastName\": \"Meier\", \"groups\": [\"mail\", \"staff\"]},"
    );
    let mut rest = l.clone();
    rest.remove(at);
    assert_eq!(rest, orig);
    decl_ok(&t, 10);
    // start
    let o = add(
        &f,
        &[
            "--first",
            "Aaron",
            "--last",
            "Abel",
            "--email",
            "aaron@contact.example",
        ],
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let t = std::fs::read_to_string(&f.users).unwrap();
    let l2 = lines_of(&t);
    assert!(l2[1].contains("\"id\": \"aarona\"") && l2[1].ends_with("},"));
    assert!(l2[1].contains("\"groups\": []"));
    assert_eq!(l2[2], l[1]);
    decl_ok(&t, 11);
    // end: the old last line gets a comma, the new one has none
    let o = add(
        &f,
        &[
            "--first",
            "Zoe",
            "--last",
            "Zimmer",
            "--email",
            "zoe@contact.example",
        ],
    );
    assert_eq!(o.code, 0, "{}", o.err);
    let t = std::fs::read_to_string(&f.users).unwrap();
    let l3 = lines_of(&t);
    let n = l3.len();
    assert_eq!(l3[n - 1], "]");
    assert!(l3[n - 2].contains("\"id\": \"zoez\""));
    assert!(!l3[n - 2].ends_with(','));
    assert_eq!(
        l3[n - 3],
        format!("{},", l2[l2.len() - 2].trim_end_matches(','))
    );
    decl_ok(&t, 12);
    // a file without trailing newline damage: ends with "]\n" as before
    assert!(t.ends_with("]\n"));
}

fn decl_ok(text: &str, n: usize) {
    assert_eq!(decl::parse_users(text).unwrap().len(), n);
}

#[test]
fn cli_add_person_escapes_non_ascii() {
    let f = files("cli-add-utf8");
    let o = add(
        &f,
        &["--first", "Jürgen", "--last", "Müller", "--group", "mail"],
    );
    assert_eq!(o.code, 0, "{}{}", o.out, o.err);
    let t = std::fs::read_to_string(&f.users).unwrap();
    assert!(t.is_ascii());
    let line = t.lines().find(|l| l.contains("\"juergenm\"")).unwrap();
    assert!(line.contains("\"displayName\": \"J\\u00fcrgen M\\u00fcller\""));
    assert!(line.contains("\"email\": \"juergen.mueller@example.org\""));
}

#[test]
fn cli_add_person_walks_the_ladder() {
    let f = files("cli-add-ladder");
    // lenah is taken: no second first name, so the surname grows
    let o = add(
        &f,
        &[
            "--first",
            "Lena",
            "--last",
            "Hohl",
            "--email",
            "x@contact.example",
            "--dry-run",
        ],
    );
    assert!(o.out.contains("id: lenaho\n"), "{}{}", o.out, o.err);
    // with a second name P comes in
    let o = add(
        &f,
        &[
            "--first",
            "Lena-Marie",
            "--last",
            "Hohl",
            "--email",
            "x@contact.example",
            "--dry-run",
        ],
    );
    assert!(o.out.contains("id: lenamh\n"), "{}{}", o.out, o.err);
    // a derived id whose computed address is taken is reported, not hidden
    let o = add(
        &f,
        &[
            "--first",
            "Lena",
            "--last",
            "Hoefli",
            "--email",
            "x@contact.example",
            "--dry-run",
        ],
    );
    assert_eq!(o.code, 1, "{}{}", o.out, o.err);
    assert!(
        o.err
            .contains("address lena.hoefli@example.org is claimed twice"),
        "{}",
        o.err
    );
    // an explicit id must be valid and free
    for id in ["lenah", "lena.hoefli", "Bad", "1x", "x_y"] {
        let o = add(
            &f,
            &[
                "--first",
                "Lena",
                "--last",
                "Hohl",
                "--id",
                id,
                "--email",
                "x@contact.example",
                "--dry-run",
            ],
        );
        assert_eq!(o.code, 1, "{id}: {}", o.out);
        assert!(
            o.err.contains(&format!("id {id:?}")) || o.err.contains(&format!("id {id} ")),
            "{}",
            o.err
        );
    }
    // a handle: --id without --last
    let o = add(
        &f,
        &[
            "--first",
            "Fox",
            "--id",
            "fox2",
            "--email",
            "x@contact.example",
            "--dry-run",
        ],
    );
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.out.contains("id: fox2\n"));
    // --last may be omitted only with --id
    let o = add(
        &f,
        &[
            "--first",
            "Fox",
            "--email",
            "x@contact.example",
            "--dry-run",
        ],
    );
    assert_eq!(o.code, 1);
    assert!(o
        .err
        .contains("--last may be omitted only together with --id"));
}

#[test]
fn cli_add_person_problems_change_nothing() {
    let f = files("cli-add-bad");
    let bad = |extra: &[&str], what: &str| {
        let mut a = vec!["--first", "Dora", "--last", "Meier"];
        a.extend_from_slice(extra);
        let o = add(&f, &a);
        assert_eq!(o.code, 1, "{what}: {}{}", o.out, o.err);
        assert!(o.err.contains(what), "{what}: {}", o.err);
        assert_eq!(std::fs::read_to_string(&f.users).unwrap(), USERS);
    };
    bad(
        &["--group", "nope", "--email", "x@contact.example"],
        "group nope does not exist",
    );
    bad(&[], "--email is required");
    bad(&["--group", "staff"], "--email is required");
    // an address collides with an existing person (carole's account)
    let o = add(
        &f,
        &["--first", "Carol", "--last", "Example", "--group", "mail"],
    );
    assert_eq!(o.code, 1);
    assert!(o
        .err
        .contains("address carol.example@example.org is claimed twice"));
    assert!(o.err.contains("user carole "), "{}", o.err);
    assert!(o.err.contains("user carolex "), "{}", o.err);
    assert_eq!(std::fs::read_to_string(&f.users).unwrap(), USERS);
    // a bare surname's first name that is already booked
    let o = add(
        &f,
        &[
            "--first",
            "Cyril",
            "--last",
            "Sample",
            "--email",
            "c@contact.example",
        ],
    );
    assert_eq!(o.code, 1);
    assert!(
        o.err.contains("booking name cyril is claimed twice"),
        "{}",
        o.err
    );
    // a mail person without a computable first name
    let o = add(
        &f,
        &[
            "--first",
            "J.",
            "--last",
            "Doe",
            "--id",
            "jdoe",
            "--group",
            "mail",
            "--email",
            "x@contact.example",
        ],
    );
    assert_eq!(o.code, 1);
    assert!(o.err.contains("first name missing or not computable"));
    // unreadable input is an error
    let o = exec(&[
        "add-person",
        "--users",
        "/nonexistent",
        "--groups",
        &f.groups,
        "--config",
        &f.config,
        "--first",
        "A",
        "--id",
        "a",
        "--email",
        "e@x.example",
    ]);
    assert_eq!(o.code, 2);
}

#[test]
fn the_four_new_subcommands_have_help() {
    for c in ["names", "claims", "keep", "add-person"] {
        let o = exec(&[c, "--help"]);
        assert_eq!(o.code, 0, "{c}");
        assert!(o.out.contains("Usage:"), "{c}");
    }
    let _ = Path::new("");
}

#[test]
fn keep_catches_a_default_account_that_changes() {
    let d = scratch("cli-keep-rename");
    let put = |name: &str, users: &str, cfg: &str| -> String {
        let dir = d.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        for (n, t) in [
            ("users.json", users),
            ("groups.json", "[]"),
            ("cmlu.toml", cfg),
        ] {
            std::fs::write(dir.join(n), t).unwrap();
        }
        let p = |n: &str| dir.join(n).display().to_string();
        let o = exec(&[
            "render",
            "--users",
            &p("users.json"),
            "--groups",
            &p("groups.json"),
            "--config",
            &p("cmlu.toml"),
            "--out",
            &p("plan"),
        ]);
        assert_eq!(o.code, 0, "{}", o.err);
        p("plan")
    };
    let user = |first: &str| {
        format!(r#"[{{"id":"u","firstName":"{first}","lastName":"Lee","groups":["mail"]}}]"#)
    };
    let base = put("base", &user("Ann"), MINI);
    // the first name changes: the default account would change, the old one is gone
    let changed = put("changed", &user("Anna"), MINI);
    let o = exec(&["keep", "--base-plan", &base, "--plan", &changed]);
    assert_eq!(o.code, 1, "{}", o.out);
    assert!(o
        .out
        .contains("address ann.lee@example.org of account ann.lee@example.org is gone"));
    // pinning the old account name keeps everything
    let pinned = put(
        "pinned",
        &user("Anna"),
        &format!("{MINI}[people.u]\naccount_name=\"ann.lee\"\n"),
    );
    let o = exec(&["keep", "--base-plan", &base, "--plan", &pinned]);
    assert_eq!(o.code, 0, "{}", o.out);
    assert!(o.out.contains("1 added"), "{}", o.out);
}
