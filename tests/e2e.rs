// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright (C) 2026 Julian Corbet

//! End to end on invented people at example.org / example.net.

use cmlu::{build::build, build::Output, config::Config, decl, plan};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Command;

const USERS: &str = include_str!("fixtures/users.json");
const GROUPS: &str = include_str!("fixtures/groups.json");
const CONFIG: &str = include_str!("../examples/cmlu.toml");
const EXPECTED: &str = include_str!("fixtures/Account.expected.json");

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

#[test]
fn fixture_is_valid_and_matches_the_golden_file() {
    let out = fixture();
    assert_eq!(out.problems, Vec::<String>::new());
    assert_eq!((out.users, out.groups), (2, 2));
    assert_eq!(plan::account_file_text(&out.items), EXPECTED);
}

#[test]
fn people_and_teams_map_as_derived() {
    let out = fixture();
    let a = &out.items["alice|example.org"];
    assert_eq!(a["@type"], "User");
    assert_eq!(a["description"], "Alice Example");
    // named after the mailbox (lowercased), so the mailbox is not an alias
    assert_eq!(a["name"], "alice");
    let names: Vec<_> = (0..2)
        .map(|i| a["aliases"][i.to_string()]["name"].clone())
        .collect();
    assert_eq!(names, [json!("a.example"), json!("alice")]);
    assert_eq!(a["aliases"]["1"]["domainId"], "<ref:Domain:example.net>");
    assert_eq!(
        a["memberGroupIds"],
        json!({"<ref:Account:sales|example.net>": true, "<ref:Account:support|example.org>": true})
    );
    // a group is named after the local part; the mailbox is not an alias
    let g = &out.items["support|example.org"];
    assert_eq!(g["@type"], "Group");
    assert_eq!(g["description"], Value::Null);
    // declared alias first, then the server-only plus-forms, in config order
    let names: Vec<_> = (0..3)
        .map(|i| g["aliases"][i.to_string()]["name"].clone())
        .collect();
    assert_eq!(
        names,
        [json!("help"), json!("support+app1"), json!("help+app2")]
    );
    assert!(g.get("memberGroupIds").is_none());
    // legacy account name: kept, and the mailbox becomes alias 0
    let b = &out.items["bobby|example.net"];
    assert_eq!(b["aliases"]["0"]["name"], "bob");
    assert_eq!(
        b["memberGroupIds"],
        json!({"<ref:Account:support|example.org>": true})
    );
    assert!(!out.items.contains_key("bob|example.net"));
    assert_eq!(b["quotas"], json!({"maxAppPasswords": 20}));
}

#[test]
fn member_without_mailbox_follows_the_switch() {
    // default: skip, with a clear note, no account and no address
    let out = fixture();
    assert!(!out.items.keys().any(|k| k.starts_with("carol|")));
    assert!(out
        .notes
        .iter()
        .any(|n| n.contains("user carol") && n.contains("no account, no address")));
    assert!(!out.items.contains_key("dave|example.org"));
    // create is opt-in and says what it does
    let create = format!("{MINI}members_without_mailbox=\"create\"\n");
    let out = run(USERS, GROUPS, &create);
    let c = &out.items["carol|example.org"];
    assert_eq!(c["aliases"], json!({}));
    assert_eq!(
        c["memberGroupIds"],
        json!({"<ref:Account:sales|example.net>": true})
    );
    assert!(out
        .notes
        .iter()
        .any(|n| n.contains("carol@example.org is a deliverable address")));
    let fail = format!("{MINI}members_without_mailbox=\"fail\"\n");
    let p = problems(USERS, GROUPS, &fail);
    assert_eq!(p, ["user carol: member of a team but has no mailbox"]);
}

#[test]
fn extra_aliases_merge_and_are_checked() {
    let users = r#"[{"id":"a","mailbox":"a@example.org","mailalias1":"b@example.org"}]"#;
    let cfg = |extra: &str| format!("{MINI}[accounts.\"a@example.org\"]\nextra_aliases={extra}\n");
    let out = run(
        users,
        "[]",
        &cfg(r#"["a+x@example.org","B+y@example.org"]"#),
    );
    assert_eq!(out.problems, Vec::<String>::new());
    let al = &out.items["a|example.org"]["aliases"];
    let names: Vec<_> = (0..3).map(|i| al[i.to_string()]["name"].clone()).collect();
    assert_eq!(names, [json!("b"), json!("a+x"), json!("b+y")]);
    // plus-forms in the declaration are rejected
    let p = problems(
        r#"[{"id":"a","mailbox":"a@example.org","mailalias1":"a+x@example.org"}]"#,
        "[]",
        MINI,
    );
    assert_eq!(p.len(), 1);
    assert!(p[0].contains("plus-form") && p[0].contains("extra_aliases"));
    let p = problems(r#"[{"id":"a","mailbox":"a+x@example.org"}]"#, "[]", MINI);
    assert!(p[0].contains("plus-form"));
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
fn account_name_defaults_to_the_mailbox_local_part() {
    let users = r#"[{"id":"uid1","mailbox":"first.last@example.net"}]"#;
    let out = run(users, "[]", MINI);
    assert!(out.items.contains_key("first.last|example.net"));
    assert_eq!(out.items["first.last|example.net"]["aliases"], json!({}));
    // no uid-named address exists
    assert!(!out.items.keys().any(|k| k.starts_with("uid1|")));
    // a legacy name is an address of its own and must not clash
    let cfg = format!("{MINI}[people.uid1]\naccount_name=\"old\"\n");
    let out = run(users, "[]", &cfg);
    assert!(out.items.contains_key("old|example.net"));
    assert_eq!(
        out.items["old|example.net"]["aliases"]["0"]["name"],
        "first.last"
    );
    let both = r#"[{"id":"uid1","mailbox":"first.last@example.net"},{"id":"u2","mailbox":"old@example.net"}]"#;
    assert!(!problems(both, "[]", &cfg).is_empty());
}

#[test]
fn prune_list_names_undeclared_accounts_only() {
    let server = r#"{"object":"Account","matchOn":["name","domainId"],"items":{
        "alice|example.org":{"@type":"User"},"gone|example.org":{"@type":"User"},
        "oldteam|example.net":{"@type":"Group"},"keep|example.org":{"@type":"User"}}}"#;
    let s = plan::server_accounts(server).unwrap();
    let out = fixture();
    let text = plan::prune_list(&s, &out.items, &["keep@example.org".to_string()]);
    assert_eq!(
        text,
        "gone\texample.org\tUser\noldteam\texample.net\tGroup\n"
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
fn duplicate_addresses_fail() {
    let users = r#"[{"id":"a","mailbox":"x@example.org"},{"id":"b","mailbox":"X@example.org"},
        {"id":"c","mailbox":"c@example.org","mailalias1":"x@example.org"}]"#;
    let p = problems(users, "[]", MINI);
    assert_eq!(p.len(), 3, "{p:?}");
    assert!(p[0].contains("x@example.org") && p[0].contains("user a") && p[0].contains("user b"));
    assert!(p[2].contains("user a mailbox") && p[2].contains("user c alias 1"));
    // person against group, alias against mailbox of the same entry
    let users = r#"[{"id":"a","mailbox":"t@example.org","mailalias1":"t@example.org"}]"#;
    assert_eq!(problems(users, "[]", MINI).len(), 1);
    let groups = r#"[{"name":"mailbox_t","mailbox":"a@example.org"}]"#;
    let users = r#"[{"id":"a","mailbox":"a@example.org"}]"#;
    let p = problems(users, groups, MINI);
    assert!(p.iter().any(|l| l.contains("claimed twice")), "{p:?}");
}

#[test]
fn unknown_domain_and_bad_addresses_fail() {
    let users = r#"[{"id":"a","mailbox":"a@example.com"},{"id":"b","mailbox":"nope"},
        {"id":"c","mailbox":"@example.org"},{"id":"d","mailbox":5}]"#;
    let p = problems(users, "[]", MINI);
    assert_eq!(p.len(), 4, "{p:?}");
    assert!(p[0].starts_with("user a mailbox") && p[0].contains("not in a configured domain"));
    assert!(p[1].contains("not an address"));
    assert!(p[2].contains("catch-all"));
    assert!(p[3].contains("not a string"));
}

#[test]
fn alias_gaps_and_range_fail() {
    let users = r#"[{"id":"a","mailbox":"a@example.org","mailalias1":"a1@example.org","mailalias3":"a3@example.org"}]"#;
    let p = problems(users, "[]", MINI);
    assert_eq!(
        p,
        ["user a: mailalias2 is empty or missing but mailalias3 is set"]
    );
    let users = r#"[{"id":"a","mailbox":"a@example.org","mailalias13":"a@example.net","mailalias0":"b@example.net"}]"#;
    let p = problems(users, "[]", MINI);
    assert_eq!(p.len(), 2, "{p:?}");
    assert!(p[0].contains("mailalias0") && p[1].contains("mailalias13"));
}

#[test]
fn team_members_must_exist() {
    let users = r#"[{"id":"a","mailbox":"a@example.org","groups":["mailbox_ghost","other"]}]"#;
    let p = problems(users, "[]", MINI);
    assert_eq!(p, ["user a: member of undeclared team group mailbox_ghost"]);
}

#[test]
fn leave_alone_accounts_are_protected() {
    let cfg = format!("{MINI}leave_alone=[\"Old@example.org\"]\n");
    let users = r#"[{"id":"old","mailbox":"old@example.org"}]"#;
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
fn account_key_collisions_fail() {
    // a person named like a team's local part in the same domain
    let users = r#"[{"id":"sales","mailbox":"sales@example.org"}]"#;
    let groups = r#"[{"name":"mailbox_sales","mailbox":"sales@example.org"}]"#;
    let p = problems(users, groups, MINI);
    assert!(p
        .iter()
        .any(|l| l.contains("account sales@example.org is claimed twice")));
    // same id, different domain is fine
    let users = r#"[{"id":"sales","mailbox":"sales@example.net"}]"#;
    assert!(problems(users, groups, MINI).is_empty());
}

#[test]
fn bad_input_is_an_error_not_a_panic() {
    for t in [
        "",
        "null",
        "[1]",
        "{\"id\":1}",
        "[{\"id\":\"a\",\"groups\":[null]}]",
    ] {
        assert!(decl::parse_users(t).is_err(), "{t}");
    }
}

fn cmlu() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cmlu"))
}

fn files(dir: &std::path::Path) -> (String, String, String) {
    for (n, t) in [
        ("users.json", USERS),
        ("groups.json", GROUPS),
        ("cmlu.toml", CONFIG),
    ] {
        std::fs::write(dir.join(n), t).unwrap();
    }
    let p = |n: &str| dir.join(n).display().to_string();
    (p("users.json"), p("groups.json"), p("cmlu.toml"))
}

#[test]
fn cli_check_and_render() {
    let d = scratch("cli");
    let (u, g, c) = files(&d);
    let o = cmlu()
        .args(["check", "--users", &u, "--groups", &g, "--config", &c])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&o.stdout).contains("ok: 2 user account(s), 2 group account(s)")
    );
    let out = d.join("plan");
    let o = cmlu()
        .args([
            "render", "--users", &u, "--groups", &g, "--config", &c, "--out",
        ])
        .arg(&out)
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(out.join("Account.json")).unwrap(),
        EXPECTED
    );
    // the same run again gives the same bytes
    let before = std::fs::read(out.join("Account.json")).unwrap();
    cmlu()
        .args([
            "render", "--users", &u, "--groups", &g, "--config", &c, "--out",
        ])
        .arg(&out)
        .output()
        .unwrap();
    assert_eq!(before, std::fs::read(out.join("Account.json")).unwrap());
}

#[test]
fn cli_exit_codes() {
    let d = scratch("cli-bad");
    let (u, g, c) = files(&d);
    let bad = d.join("bad-users.json");
    std::fs::write(&bad, r#"[{"id":"a","mailbox":"a@example.com"}]"#).unwrap();
    let o = cmlu()
        .args(["check", "--users"])
        .arg(&bad)
        .args(["--groups", &g, "--config", &c])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter(|l| !l.starts_with("note:"))
            .count(),
        1
    );
    // render with problems writes nothing
    let out = d.join("no-plan");
    let o = cmlu()
        .args(["render", "--users"])
        .arg(&bad)
        .args(["--groups", &g, "--config", &c, "--out"])
        .arg(&out)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(!out.exists());
    // unreadable and broken input
    let o = cmlu()
        .args([
            "check",
            "--users",
            "/nonexistent",
            "--groups",
            &g,
            "--config",
            &c,
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    std::fs::write(&bad, "not json").unwrap();
    let o = cmlu()
        .args(["check", "--users"])
        .arg(&bad)
        .args(["--groups", &g, "--config", &c])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    let _ = u;
}

#[test]
fn cli_prune_list() {
    let d = scratch("cli-prune");
    let (u, g, c) = files(&d);
    let sp = d.join("server");
    std::fs::create_dir_all(&sp).unwrap();
    std::fs::write(
        sp.join("Account.json"),
        r#"{"object":"Account","matchOn":["name","domainId"],"items":{"alice|example.org":{"@type":"User"},"zed|example.org":{"@type":"User"}}}"#,
    )
    .unwrap();
    let (out, list) = (d.join("plan"), d.join("prune.txt"));
    let o = cmlu()
        .args([
            "render", "--users", &u, "--groups", &g, "--config", &c, "--out",
        ])
        .arg(&out)
        .arg("--prune-list")
        .arg(&list)
        .arg("--server-plan")
        .arg(&sp)
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(&list).unwrap(),
        "zed\texample.org\tUser\n"
    );
    // the two flags go together
    let o = cmlu()
        .args([
            "render", "--users", &u, "--groups", &g, "--config", &c, "--out",
        ])
        .arg(&out)
        .arg("--prune-list")
        .arg(&list)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
}
