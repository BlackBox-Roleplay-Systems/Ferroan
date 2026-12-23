// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! User accounts.
//!
//! Routes follow `Source/OpenSim.Server.Handlers/UserAccounts/` at Tranquillity
//! `40432e0f83d3802434f898a4e28687bd977d5cf5`. The service follows
//! `Source/OpenSim.Services.UserAccountService/UserAccountService.cs`. The
//! store follows `SQLiteUserAccountData` and `SQLiteGenericTableHandler`.
//! Authentication, grid and grid-user plugins are not loaded; the two the
//! inventory and appearance routines need are, as traits in [`plugins`] over
//! the services this crate already serves, so `CreateUser` (Q813b) can make
//! the folders and the appearance the pin makes and `ferroan-robust` can hand
//! in the handles it opened for those two services rather than opening a
//! second store. MySQL and PostgreSQL stores wait for P1.A1.

mod commands;
mod http;
mod model;
mod open;
mod plugins;
mod search;
mod service;
mod store;
mod urls;

pub use commands::CommandOutcome;
pub use http::AccountHttp;
pub use model::Account;
pub use open::AccountError;
pub use plugins::{AccountPlugins, PluginFuture, UserAvatar, UserInventory};
pub use service::{AccountService, Clock, FixedClock, NewAccount, SystemClock};
/// The store error `create_user` answers with, nameable the way its two
/// siblings' are (`inventory::StoreError`, `avatar::StoreError`): the plugin
/// traits in [`plugins`] answer with it, so a caller that supplies one of its
/// own — a test's, or a second service's — has to be able to build one.
pub use store::{AccountStore, StoreError};
