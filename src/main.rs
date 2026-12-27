// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
// Copyright (C) 2026 Julian Corbet

use clap::{Args, Parser, Subcommand};
use cmlu::{adduser, build, config::Config, decl, plan, report, signature};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// `println!` that ends the program quietly when stdout is closed
/// (`cmlu names | head`) instead of panicking. Nothing is ever written to a
/// file after a line is printed for it, so ending here loses nothing.
macro_rules! println {
    ($($t:tt)*) => {{
        use std::io::Write as _;
        if writeln!(std::io::stdout(), $($t)*).is_err() {
            std::process::exit(0);
        }
    }};
}
macro_rules! print {
    ($($t:tt)*) => {{
        use std::io::Write as _;
        if write!(std::io::stdout(), $($t)*).is_err() {
            std::process::exit(0);
        }
    }};
}

/// Mail user tool: turns declared people and groups into the account part of
/// a mail-server plan.
///
/// cmlu never talks to a server. Its output is a plan directory that
/// `cmlp diff` and `cmlp render` read: `cmlu render ... --out plan/`.
#[derive(Parser)]
#[command(name = "cmlu", version)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Args)]
struct Input {
    /// LLDAP declaration of the people (`users.json`).
    #[arg(long)]
    users: PathBuf,
    /// LLDAP declaration of the groups (`groups.json`).
    #[arg(long)]
    groups: PathBuf,
    /// Generator config (TOML).
    #[arg(short, long, env = "CMLU_CONFIG")]
    config: PathBuf,
}

#[derive(Subcommand)]
enum Cmd {
    /// Write `Account.json` into a plan directory.
    /// Exit code 0 = written, 1 = the declaration has problems (nothing
    /// written), 2 = error.
    Render {
        #[command(flatten)]
        input: Input,
        /// Plan directory to write.
        #[arg(short, long)]
        out: PathBuf,
        /// Also write the accounts that exist in `--server-plan` but are
        /// neither declared nor left alone (name, domain, type; tab
        /// separated) so that a human can destroy them. cmlu deletes nothing.
        #[arg(long, requires = "server_plan")]
        prune_list: Option<PathBuf>,
        /// Server plan directory (cmlp normalized form) for `--prune-list`.
        #[arg(long, requires = "prune_list")]
        server_plan: Option<PathBuf>,
    },
    /// Show the names of every person: account, addresses, booking names.
    /// One tab-separated line per person, sorted by id: id, account (`-`
    /// without), main address, all addresses (space separated), booking
    /// names, and `reserved` for a person without a mail account (the
    /// addresses shown are then only reserved). Exit code 0 = shown, 1 =
    /// problems (on standard error, nothing shown), 2 = error.
    Names {
        #[command(flatten)]
        input: Input,
        /// Print a JSON array instead (id, account, mail, main, addresses,
        /// booking).
        #[arg(long)]
        json: bool,
    },
    /// Print the claims file (`{"claim": ..., "users": {id: address}}`) of the
    /// people with a mail account, or check a claims file against them.
    /// Exit code 0 = printed / matches, 1 = problems, 2 = error.
    Claims {
        #[command(flatten)]
        input: Input,
        /// The name of the claim.
        #[arg(long, default_value = "mailbox")]
        claim: String,
        /// Check this claims file instead of printing one: every person with
        /// an account has an entry, no one else has, and each entry is one of
        /// the person's addresses.
        #[arg(long, value_name = "FILE")]
        check: Option<PathBuf>,
    },
    /// Print the signature file (`{address: {name, text, html}}`) of every
    /// address of the generated accounts, made from the people's attributes
    /// and the one layout in the configuration (`[signature]`), or check a
    /// signature file against it. Exit code 0 = printed / written / matches,
    /// 1 = problems (nothing written), 2 = error.
    Signatures {
        #[command(flatten)]
        input: Input,
        /// Write the file here instead of printing it.
        #[arg(short, long, conflicts_with = "check")]
        out: Option<PathBuf>,
        /// Check this signature file instead: it must be what the
        /// declaration generates, byte for byte.
        #[arg(long, value_name = "FILE")]
        check: Option<PathBuf>,
        /// With --check: also hold this sender-names file (`{default, names,
        /// receive_only}`) against the generated signatures: each name in
        /// `names` is the sender name of its address, some address carries
        /// the default name, no receive-only address has a signature.
        #[arg(long, value_name = "FILE", requires = "check")]
        sender_names: Option<PathBuf>,
    },
    /// Compare two rendered plans: every address of the base plan must still
    /// be on the same account in the new plan, unless it is released.
    /// New addresses are fine. Exit code 0 = kept, 1 = problems (one line per
    /// vanished or moved address), 2 = error.
    Keep {
        /// The plan so far: a directory with `Account.json`, or the file.
        #[arg(long)]
        base_plan: PathBuf,
        /// The new plan: a directory with `Account.json`, or the file.
        #[arg(long)]
        plan: PathBuf,
        /// An address that may go away or move (repeatable).
        #[arg(long = "release", value_name = "ADDRESS")]
        release: Vec<String>,
    },
    /// Add a person to the users file: checks the whole declaration with the
    /// new person, then inserts exactly one line. Exit code 0 = added (or
    /// fine with `--dry-run`), 1 = problems (nothing changed), 2 = error.
    AddPerson {
        #[command(flatten)]
        input: Input,
        /// The first names, as typed (`"Alice Beth Rose"`).
        #[arg(long)]
        first: String,
        /// The surname, as typed. May be left out only together with `--id`.
        #[arg(long)]
        last: Option<String>,
        /// The id (`^[a-z][a-z0-9]*$`, free). Default: derived from the names.
        #[arg(long)]
        id: Option<String>,
        /// The display name. Default: first names and surname joined by a space.
        #[arg(long)]
        display: Option<String>,
        /// The contact address (not a mailbox). Default: the main computed
        /// address when the person is in the mail group; else required.
        #[arg(long)]
        email: Option<String>,
        /// A group of the person (repeatable); it must exist.
        #[arg(long = "group", value_name = "GROUP")]
        group: Vec<String>,
        /// Check and print, change nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Validate the declaration without writing anything.
    /// Exit code 0 = valid, 1 = problems (one line each), 2 = error.
    Check {
        #[command(flatten)]
        input: Input,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("cmlu: {e}");
            ExitCode::from(2)
        }
    }
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn load(i: &Input) -> Result<(Config, Vec<decl::Person>, build::Output), String> {
    let cfg = Config::load(&i.config)?;
    let people = decl::parse_users(&read(&i.users)?)?;
    let groups = decl::parse_groups(&read(&i.groups)?)?;
    let out = build::build(&people, &groups, &cfg);
    Ok((cfg, people, out))
}

fn generate(i: &Input) -> Result<build::Output, String> {
    Ok(load(i)?.2)
}

/// Problems on standard error; exit code 1.
fn fail(problems: &[String]) -> u8 {
    for p in problems {
        eprintln!("{p}");
    }
    1
}

fn run(cli: Cli) -> Result<u8, String> {
    match cli.cmd {
        Cmd::Names { input, json } => {
            let out = generate(&input)?;
            if !out.problems.is_empty() {
                return Ok(fail(&out.problems));
            }
            if json {
                print!("{}", report::names_json(&out.people));
            } else {
                print!("{}", report::names_text(&out.people));
            }
            Ok(0)
        }
        Cmd::Claims {
            input,
            claim,
            check,
        } => {
            let out = generate(&input)?;
            if !out.problems.is_empty() {
                return Ok(fail(&out.problems));
            }
            let Some(file) = check else {
                print!("{}", report::claims_json(&claim, &out.people));
                return Ok(0);
            };
            let problems = report::claims_check(&claim, &read(&file)?, &out.people)
                .map_err(|e| format!("{}: {e}", file.display()))?;
            if problems.is_empty() {
                println!("ok: claims file matches");
                return Ok(0);
            }
            for p in &problems {
                println!("{p}");
            }
            Ok(1)
        }
        Cmd::Signatures {
            input,
            out,
            check,
            sender_names,
        } => {
            let (cfg, people, built) = load(&input)?;
            if !built.problems.is_empty() {
                return Ok(fail(&built.problems));
            }
            let sigs = signature::generate(&people, &built, &cfg)?;
            if !sigs.problems.is_empty() {
                return Ok(fail(&sigs.problems));
            }
            let text = signature::to_json(&sigs.items);
            if let Some(file) = check {
                let mut code = 0;
                if read(&file)? == text {
                    println!("ok: {} signature(s) match", sigs.items.len());
                } else {
                    println!(
                        "{} is not what the declaration generates (cmlu signatures --out)",
                        file.display()
                    );
                    code = 1;
                }
                if let Some(names) = sender_names {
                    let problems = signature::check_sender_names(&sigs.items, &read(&names)?)?;
                    for p in &problems {
                        println!("{p}");
                    }
                    if problems.is_empty() {
                        println!("ok: the sender names of {} agree", names.display());
                    } else {
                        println!(
                            "{} and the signature configuration disagree (names, default, receive_only)",
                            names.display()
                        );
                        code = 1;
                    }
                }
                return Ok(code);
            }
            match out {
                Some(f) => {
                    std::fs::write(&f, &text)
                        .map_err(|e| format!("cannot write {}: {e}", f.display()))?;
                    println!("wrote {} signature(s)", sigs.items.len());
                }
                None => print!("{text}"),
            }
            Ok(0)
        }
        Cmd::Keep {
            base_plan,
            plan: new_plan,
            release,
        } => {
            let base = plan::read_account_addresses(&base_plan)?;
            let new = plan::read_account_addresses(&new_plan)?;
            let k = plan::keep(&base, &new, &release);
            if !k.problems.is_empty() {
                for p in &k.problems {
                    println!("{p}");
                }
                return Ok(1);
            }
            println!(
                "ok: {} address(es) kept, {} added, {} released",
                k.kept, k.added, k.released
            );
            Ok(0)
        }
        Cmd::AddPerson {
            input,
            first,
            last,
            id,
            display,
            email,
            group,
            dry_run,
        } => {
            let cfg = Config::load(&input.config)?;
            let users_text = read(&input.users)?;
            let people = decl::parse_users(&users_text)?;
            let groups = decl::parse_groups(&read(&input.groups)?)?;
            let new = adduser::NewPerson {
                first,
                last,
                id,
                display,
                email,
                groups: group,
            };
            let added = match adduser::prepare(&people, &groups, &cfg, &new) {
                Ok(a) => a,
                Err(problems) => return Ok(fail(&problems)),
            };
            let text = adduser::insert_line(&users_text, &added.person.id, &added.line)?;
            let i = &added.info;
            // the file first: a closed stdout must not leave the person unwritten
            if !dry_run {
                adduser::write_atomic(&input.users, &text)?;
            }
            println!("id: {}", i.id);
            println!(
                "account: {}",
                if i.mail { i.account_addr.as_str() } else { "-" }
            );
            println!("addresses: {}", i.addresses.join(" "));
            println!("booking: {}", i.booking.join(" "));
            if dry_run {
                println!("dry run: {} not changed", input.users.display());
            } else {
                println!("added to {}", input.users.display());
            }
            Ok(0)
        }
        Cmd::Check { input } => {
            let (cfg, people, mut out) = load(&input)?;
            for n in &out.notes {
                println!("note: {n}");
            }
            // a configured layout is part of the declaration: check it too
            if out.problems.is_empty() && cfg.signature.is_some() {
                out.problems = signature::generate(&people, &out, &cfg)?.problems;
            }
            if out.problems.is_empty() {
                println!(
                    "ok: {} user account(s), {} group account(s)",
                    out.users, out.groups
                );
                return Ok(0);
            }
            for p in &out.problems {
                println!("{p}");
            }
            Ok(1)
        }
        Cmd::Render {
            input,
            out: dir,
            prune_list,
            server_plan,
        } => {
            let out = generate(&input)?;
            for n in &out.notes {
                eprintln!("note: {n}");
            }
            if !out.problems.is_empty() {
                for p in &out.problems {
                    eprintln!("{p}");
                }
                return Ok(1);
            }
            let prune = match (&prune_list, &server_plan) {
                (Some(f), Some(s)) => {
                    let cfg = Config::load(&input.config)?;
                    let server = plan::read_server_accounts(s)?;
                    Some((f, plan::prune_list(&server, &out.items, &cfg.leave_alone)))
                }
                _ => None,
            };
            plan::write_accounts(&dir, &out.items)?;
            if let Some((f, text)) = prune {
                std::fs::write(f, &text)
                    .map_err(|e| format!("cannot write {}: {e}", f.display()))?;
                println!("prune list: {} account(s)", text.lines().count());
            }
            println!(
                "rendered {} account(s): {} user, {} group",
                out.items.len(),
                out.users,
                out.groups
            );
            Ok(0)
        }
    }
}
