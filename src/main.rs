// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright (C) 2026 Julian Corbet

use clap::{Args, Parser, Subcommand};
use cmlu::{build, config::Config, decl, plan};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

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

fn generate(i: &Input) -> Result<build::Output, String> {
    let cfg = Config::load(&i.config)?;
    let people = decl::parse_users(&read(&i.users)?)?;
    let groups = decl::parse_groups(&read(&i.groups)?)?;
    let out = build::build(&people, &groups, &cfg);
    Ok(out)
}

fn run(cli: Cli) -> Result<u8, String> {
    match cli.cmd {
        Cmd::Check { input } => {
            let out = generate(&input)?;
            for n in &out.notes {
                println!("note: {n}");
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
