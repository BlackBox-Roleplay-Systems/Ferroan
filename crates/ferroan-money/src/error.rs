// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Failures from the money store.
//!
//! The store has four failures, and the pin's own catches turn most database
//! errors into a *value* rather than an error, so which is which is part of the
//! ported behaviour:
//!
//! - [`StoreError::Backend`] — the pool is not MySQL. The pin ships exactly one
//!   money data provider (`OpenSim.Data.MySQL.MoneyData`), so there is no other
//!   backend to fall back to and this is a wiring mistake, not a runtime state.
//! - [`StoreError::Pool`] — the pool itself did not open. `ferroan_db` removes
//!   URL userinfo from the driver message it carries, so a password in the
//!   connection string does not reach a log through this variant; the pin puts
//!   the whole connection string, password included, into the exception its
//!   `Initialise` 78 throws.
//! - [`StoreError::Db`] — MySQL refused a statement, or the pool could not
//!   answer one. Which calls can produce it is part of the port: the pin's
//!   `ExecuteReader` sits outside its `try` in `getBalance` 991, `ValidateTransfer`
//!   1439, `getTransactionNum` 1595 and `fetchUserInfo` 1672, so those throw,
//!   while the read and the conversion inside the `try` become `-2` or `null`.
//!   See [`crate::balances::get_balance`], [`crate::transactions::validate_transfer`]
//!   and [`crate::userinfo::fetch_user_info`].
//! - [`StoreError::Input`] — an argument is outside one of the bounds in
//!   `docs/limits/`, or a value read from the database is not one this store can
//!   carry. Each bound report goes through `ferroan_diag` under that bound's id
//!   before the error is returned; a value outside an `int` is reported as it is
//!   read and carries no id, because it is not a bound on a size from outside.

use std::fmt;

/// Why a money-store call failed.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The pool holds another backend.
    #[error("the money store needs MySQL; this pool is {0}")]
    Backend(ferroan_db::Backend),

    /// The pool could not be opened.
    #[error("money pool: {0}")]
    Pool(#[from] ferroan_db::DbError),

    /// MySQL refused the statement or the pool could not answer it.
    #[error("money database: {0}")]
    Db(#[from] sqlx::Error),

    /// An argument is outside a bound, or the store cannot carry a value.
    #[error("money store input: {0}")]
    Input(String),
}

impl StoreError {
    /// A `Input` error for `message`, reported through `ferroan_diag` under
    /// `id` with `configured` and `observed`.
    ///
    /// Every bound in this crate reports before it refuses, so a refusal always
    /// leaves a readout (AGENTS.md section 6).
    pub(crate) fn bounded(
        id: &'static str,
        configured: u64,
        observed: u64,
        message: impl fmt::Display,
    ) -> Self {
        ferroan_diag::refuse(id, ferroan_diag::Kind::Hard, configured, observed, "money");
        Self::Input(message.to_string())
    }
}
