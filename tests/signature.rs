// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
// Copyright (C) 2026 Julian Corbet

//! Signatures: the approved layout on the fixture people, sparse entries, the
//! booking rule, bad values, and the command line.

use cmlu::{build::build, config::Config, decl, signature};
use std::path::PathBuf;
use std::process::Command;

const USERS: &str = include_str!("fixtures/users-signature.json");
const GROUPS: &str = include_str!("fixtures/groups-signature.json");
const CONFIG: &str = include_str!("fixtures/signature.toml");

/// The approved signature of the owner, with the team name written in.
const OWNER_TEXT: &str = "Olivia M. Rose Marlowe\n+41 44 000 00 00 | Zürich, CH\nSignal, WhatsApp: same number | Threema: ABCD1234 | Telegram: @sample_owner | Matrix: @olivia:example.org\nlinkedin.com/in/olivia-marlowe\nLet's grab coffee: https://connect.example.org/time";
const OWNER_HTML: &str = "<div>Olivia M. Rose Marlowe</div><div style=\"color:#888888\"><a href=\"tel:+41440000000\" style=\"color:#888888\">+41 44 000 00 00</a> · Zürich, CH</div><div style=\"color:#888888\"><a href=\"https://signal.me/#p/+41440000000\" style=\"color:#888888\">Signal</a> · <a href=\"https://threema.id/ABCD1234\" style=\"color:#888888\">Threema</a> · <a href=\"https://wa.me/+41440000000\" style=\"color:#888888\">WhatsApp</a> · <a href=\"https://t.me/sample_owner\" style=\"color:#888888\">Telegram</a> · <a href=\"https://matrix.to/#/@olivia:example.org\" style=\"color:#888888\">Matrix</a> · <a href=\"https://www.linkedin.com/in/olivia-marlowe/\" style=\"color:#888888\">LinkedIn</a></div><div style=\"color:#888888\">Let's grab coffee: <a href=\"https://connect.example.org/time\" style=\"color:#888888\">connect.example.org</a></div>";

fn gen(users: &str, config: &str) -> signature::Signatures {
    let cfg = Config::parse(config).unwrap();
    let people = decl::parse_users(users).unwrap();
    let groups = decl::parse_groups(GROUPS).unwrap();
    let out = build(&people, &groups, &cfg);
    assert!(out.problems.is_empty(), "{:?}", out.problems);
    signature::generate(&people, &out, &cfg).unwrap()
}

fn fixture() -> signature::Signatures {
    gen(USERS, CONFIG)
}

#[test]
fn the_owner_on_a_team_address_has_the_approved_signature() {
    let s = fixture();
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    for a in [
        "sales@example.org",
        "sales+app@example.org",
        "ops@example.org",
    ] {
        let g = &s.items[a];
        assert_eq!(g.name.as_deref(), Some("Olivia M. Rose Marlowe"), "{a}");
        assert_eq!(g.text, OWNER_TEXT, "{a}");
        assert_eq!(g.html, OWNER_HTML, "{a}");
    }
}

#[test]
fn the_owners_personal_addresses_carry_their_own_names() {
    let s = fixture();
    for (a, n) in [
        ("olivia@example.org", "Olivia Marlowe"),
        ("marie@example.org", "Marie Marlowe"),
        ("rose@example.org", "Rose Marlowe"),
    ] {
        let g = &s.items[a];
        assert_eq!(g.name.as_deref(), Some(n), "{a}");
        assert_eq!(
            g.text,
            OWNER_TEXT.replace("Olivia M. Rose Marlowe", n),
            "{a}"
        );
        assert_eq!(
            g.html,
            OWNER_HTML.replace("Olivia M. Rose Marlowe", n),
            "{a}"
        );
    }
    // the sign-in name is no sending address: no sender name; its signature shows the display name
    let g = &s.items["oliviao@example.org"];
    assert_eq!(g.name, None);
    assert!(g.text.starts_with("Olivia Marlowe\n+41 44"), "{}", g.text);
}

#[test]
fn sparse_entries_give_short_signatures() {
    let s = fixture();
    // first and last name win over the shorter display name, as sender name and in the name line
    let g = &s.items["dana.frost@example.org"];
    assert_eq!(g.name.as_deref(), Some("Dana Frost"));
    assert_eq!(g.text, "Dana Frost\n+41 44 111 11 11");
    assert_eq!(
        g.html,
        "<div>Dana Frost</div><div style=\"color:#888888\"><a href=\"tel:+41441111111\" style=\"color:#888888\">+41 44 111 11 11</a></div>"
    );
    // names only: the name line
    let g = &s.items["emil.quill@example.org"];
    assert_eq!(
        (g.name.as_deref(), g.text.as_str()),
        (Some("Emil Quill"), "Emil Quill")
    );
    assert_eq!(g.html, "<div>Emil Quill</div>");
    // no display name: nothing changes
    let users = USERS.replace("\"displayName\": \"Emil\", ", "");
    let s = gen(&users, CONFIG);
    assert_eq!(s.items["emil.quill@example.org"].text, "Emil Quill");
    // stacked first names are not split up
    let stacked = USERS.replace("\"firstName\": \"Emil\"", "\"firstName\": \"Emil Jan\"");
    let s = gen(&stacked, CONFIG);
    assert_eq!(
        s.items["emil.quill@example.org"].name.as_deref(),
        Some("Emil Jan Quill")
    );
    assert_eq!(s.items["jan.quill@example.org"].text, "Emil Jan Quill");
    // last name missing: the display name, then the names there are
    let users = USERS.replace("\"lastName\": \"Quill\", ", "");
    let c = CONFIG.replace(
        "[people.dana]",
        "[people.emil]\naccount_name = \"emil\"\n\n[people.dana]",
    );
    let s = gen(&users, &c);
    assert_eq!(s.items["emil@example.org"].name.as_deref(), Some("Emil"));
    let users = users.replace("\"displayName\": \"Emil\", ", "");
    assert_eq!(gen(&users, &c).items["emil@example.org"].text, "Emil");
}

#[test]
fn a_bare_username_still_has_a_name_line() {
    let c = Config::parse(CONFIG).unwrap();
    let sc = c.signature.as_ref().unwrap();
    let data = std::collections::BTreeMap::new();
    assert_eq!(signature::render_text(&sc.text, &data, "amy"), "amy");
    assert_eq!(
        signature::render_html(&sc.html, &data, "amy"),
        "<div>amy</div>"
    );
}

#[test]
fn the_booking_rule_is_one_setting() {
    // now: the owner's fixed link; nobody else has the line
    let s = fixture();
    assert!(s.items["olivia@example.org"]
        .text
        .ends_with("https://connect.example.org/time"));
    assert!(!s.items["emil.quill@example.org"].text.contains("coffee"));
    // later: the computed link, per person and per booking name
    let c = CONFIG.replace(
        "link = \"https://connect.example.org/time\"\npeople = [\"olivia\"]",
        "link = \"https://connect.{booking}.example.org/\"\npeople = [\"olivia\", \"dana\"]",
    );
    assert_ne!(c, CONFIG);
    let s = gen(USERS, &c);
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    let owner = &s.items["ops@example.org"];
    assert!(owner
        .text
        .ends_with("Let's grab coffee: https://connect.olivia.example.org/"));
    assert!(owner.html.contains("<a href=\"https://connect.olivia.example.org/\" style=\"color:#888888\">connect.example.org</a>"));
    let dana = &s.items["dana.frost@example.org"];
    assert!(
        dana.text
            .ends_with("Let's grab coffee: https://connect.dana.example.org/"),
        "{}",
        dana.text
    );
    assert!(!s.items["emil.quill@example.org"].text.contains("coffee"));
}

#[test]
fn receive_only_addresses_have_no_signature() {
    let c = CONFIG.replace(
        "receive_only = [\"catchall@example.org\"]",
        "receive_only = [\"ops@example.org\"]",
    );
    let s = gen(USERS, &c);
    assert!(!s.items.contains_key("ops@example.org"));
    assert!(s.items.contains_key("sales@example.org"));
}

fn problems(users: &str, config: &str) -> Vec<String> {
    gen(users, config).problems
}

#[test]
fn bad_values_and_bad_layouts_are_problems() {
    let p = problems(&USERS.replace("+41 44 111 11 11", "0441111111"), CONFIG);
    assert!(
        p.iter().any(|m| m.starts_with("user dana: phone ")),
        "{p:?}"
    );
    let p = problems(&USERS.replace("ABCD1234", "x"), CONFIG);
    assert!(p.iter().any(|m| m.contains("threema")), "{p:?}");
    let p = problems(&USERS.replace("\"sample_owner\"", "5"), CONFIG);
    assert!(
        p.iter().any(|m| m.contains("telegram is not a string")),
        "{p:?}"
    );
    let p = problems(USERS, &CONFIG.replace("{phone:e164}", "{fax}"));
    assert!(p.iter().any(|m| m.contains("{fax}")), "{p:?}");
    let p = problems(USERS, &CONFIG.replace("{phone:e164}", "{phone:hex}"));
    assert!(p.iter().any(|m| m.contains("unknown form")), "{p:?}");
    let p = problems(
        USERS,
        &CONFIG.replace("t = \"{place}\"", "t = \"{place} {phone}\""),
    );
    assert!(p.iter().any(|m| m.contains("does not list it")), "{p:?}");
    let p = problems(
        USERS,
        &CONFIG.replace("t = \"{place}\"", "t = \"<img src=x>\""),
    );
    assert!(p.iter().any(|m| m.contains("image")), "{p:?}");
    let p = problems(USERS, &CONFIG.replace("wrap = \"<div>{}</div>\"\n", ""));
    assert!(p.iter().any(|m| m.contains("needs a `wrap`")), "{p:?}");
    let p = problems(
        USERS,
        &CONFIG.replace("https://connect.example.org/time", "http://x.ch"),
    );
    assert!(p.iter().any(|m| m.contains("not an https link")), "{p:?}");
    let p = problems(
        USERS,
        &CONFIG.replace("owner = \"olivia\"", "owner = \"nobody\""),
    );
    assert!(p.iter().any(|m| m.contains("signature.owner")), "{p:?}");
    let p = problems(
        USERS,
        &CONFIG.replace("people = [\"olivia\"]", "people = [\"nobody\"]"),
    );
    assert!(
        p.iter().any(|m| m.contains("signature.booking.people")),
        "{p:?}"
    );
}

#[test]
fn bad_signature_config_is_rejected() {
    for (from, to) in [
        ("owner = \"olivia\"", "owner = \" \""),
        (
            "\"olivia@example.org\" = \"Olivia Marlowe\"",
            "\"olivia\" = \"Olivia Marlowe\"",
        ),
        (
            "\"marie@example.org\" = \"Marie Marlowe\"",
            "\"marie@example.org\" = \" \"",
        ),
        (
            "receive_only = [\"catchall@example.org\"]",
            "receive_only = [\"catchall\"]",
        ),
        (
            "sign_in_only = [\"oliviao@example.org\"]",
            "sign_in_only = [\"oliviao\"]",
        ),
        ("[signature.booking]", "[signature.bookings]"),
    ] {
        assert!(Config::parse(&CONFIG.replace(from, to)).is_err(), "{from}");
    }
}

#[test]
fn the_output_is_stable() {
    let a = signature::to_json(&fixture().items);
    let b = signature::to_json(&fixture().items);
    assert_eq!(a, b);
    assert!(a.ends_with("}\n") && a.contains("Zürich, CH"), "{a}");
    let m: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&a).unwrap();
    let keys: Vec<&String> = m.keys().collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
}

// ---- the command line ----

fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&d).unwrap();
    for (n, t) in [
        ("users.json", USERS),
        ("groups.json", GROUPS),
        ("cmlu.toml", CONFIG),
    ] {
        std::fs::write(d.join(n), t).unwrap();
    }
    d
}

fn cmd(d: &std::path::Path, sub: &str, extra: &[&str]) -> (i32, String, String) {
    let p = |n: &str| d.join(n).display().to_string();
    let o = Command::new(env!("CARGO_BIN_EXE_cmlu"))
        .args([
            sub,
            "--users",
            &p("users.json"),
            "--groups",
            &p("groups.json"),
            "--config",
            &p("cmlu.toml"),
        ])
        .args(extra)
        .output()
        .unwrap();
    (
        o.status.code().unwrap(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn cli_signatures_write_check_and_print() {
    let d = dir("sig-cli");
    let file = d.join("Signatures.json");
    let f = file.display().to_string();
    let (code, out, err) = cmd(&d, "signatures", &["--out", &f]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.starts_with("wrote "), "{out}");
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text, signature::to_json(&fixture().items));
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["ops@example.org"]["text"], OWNER_TEXT);
    // printing gives the same bytes
    let (code, out, _) = cmd(&d, "signatures", &[]);
    assert_eq!((code, out), (0, text.clone()));
    // check: matches, then does not
    let (code, out, _) = cmd(&d, "signatures", &["--check", &f]);
    assert_eq!(code, 0, "{out}");
    std::fs::write(&file, text.replace("Threema", "Threem")).unwrap();
    let (code, out, _) = cmd(&d, "signatures", &["--check", &f]);
    assert_eq!(code, 1);
    assert!(
        out.contains("is not what the declaration generates"),
        "{out}"
    );
}

#[test]
fn cli_check_covers_the_layout_and_the_section_is_required() {
    let d = dir("sig-cli-check");
    let (code, out, _) = cmd(&d, "check", &[]);
    assert_eq!(code, 0, "{out}");
    std::fs::write(d.join("users.json"), USERS.replace("ABCD1234", "x")).unwrap();
    let (code, out, _) = cmd(&d, "check", &[]);
    assert_eq!(code, 1);
    assert!(out.contains("user olivia: threema"), "{out}");
    let (code, _, err) = cmd(&d, "signatures", &[]);
    assert_eq!(code, 1);
    assert!(err.contains("user olivia: threema"), "{err}");
    // no [signature] section: exit 2
    let d = dir("sig-cli-none");
    let plain = CONFIG.split("\n[signature]").next().unwrap().to_string();
    std::fs::write(d.join("cmlu.toml"), plain).unwrap();
    let (code, _, err) = cmd(&d, "signatures", &[]);
    assert_eq!(code, 2);
    assert!(err.contains("no [signature] section"), "{err}");
}

// ---- the sender names file against the signatures ----

#[test]
fn sender_names_agree_or_name_the_problem() {
    let items = fixture().items;
    let owner = "Olivia M. Rose Marlowe";
    let good = format!(
        "{{\"default\":\"{owner}\",\"names\":{{\"ops@example.org\":\"{owner}\"}},\"receive_only\":[\"catchall@example.org\"]}}"
    );
    assert_eq!(
        signature::check_sender_names(&items, &good).unwrap(),
        Vec::<String>::new()
    );
    // a name that differs, an address without a signature, the default nobody carries, a receive-only address that has one
    let bad = "{\"default\":\"Nobody\",\"names\":{\"ops@example.org\":\"Other\",\"gone@example.org\":\"X\"},\"receive_only\":[\"sales@example.org\"]}";
    let p = signature::check_sender_names(&items, bad).unwrap();
    assert_eq!(
        p,
        [
            "gone@example.org: no name here, X in the sender names file",
            "ops@example.org: Olivia M. Rose Marlowe here, Other in the sender names file",
            "no address has the default name of the sender names file: Nobody",
            "sales@example.org: receive-only in the sender names file, but has a signature",
        ]
    );
    assert!(signature::check_sender_names(&items, "[").is_err());
}

#[test]
fn cli_check_holds_the_sender_names_too() {
    let d = dir("sig-cli-names");
    let file = d.join("Signatures.json");
    let f = file.display().to_string();
    let (code, _, _) = cmd(&d, "signatures", &["--out", &f]);
    assert_eq!(code, 0);
    let names = d.join("sender-names.json");
    let n = names.display().to_string();
    std::fs::write(
        &names,
        "{\"default\":\"Olivia M. Rose Marlowe\",\"names\":{},\"receive_only\":[\"catchall@example.org\"]}",
    )
    .unwrap();
    let (code, out, _) = cmd(&d, "signatures", &["--check", &f, "--sender-names", &n]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("agree"), "{out}");
    std::fs::write(
        &names,
        "{\"default\":\"Nobody\",\"names\":{},\"receive_only\":[]}",
    )
    .unwrap();
    let (code, out, _) = cmd(&d, "signatures", &["--check", &f, "--sender-names", &n]);
    assert_eq!(code, 1);
    assert!(out.contains("no address has the default name"), "{out}");
    // --sender-names without --check is a usage error
    let (code, _, _) = cmd(&d, "signatures", &["--sender-names", &n]);
    assert_eq!(code, 2);
}
