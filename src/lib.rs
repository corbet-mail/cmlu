// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
// Copyright (C) 2026 Julian Corbet

//! cmlu: the mail user tool. It turns the declared people and groups (LLDAP
//! declaration files) into the account part of a mail-server plan: one
//! `Account.json` in the canonical form `cmlp normalize` writes.
//!
//! The library never touches the network and never starts a process. The same
//! input always gives the same output: no timestamps, stable ordering.

pub mod adduser;
pub mod build;
pub mod config;
pub mod decl;
pub mod names;
pub mod plan;
pub mod report;
pub mod signature;
