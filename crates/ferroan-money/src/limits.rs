// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The bounds this store puts on values that arrive from a caller or from the
//! database, and the column widths they are measured against.
//!
//! Every one of these is a bound the pin does not have: the pin binds whatever
//! it is given and lets MySQL's `sql_mode` decide, which under the default
//! `STRICT_TRANS_TABLES` makes an over-length value an error the manager does not
//! catch, so the call faults either way. Ferroan refuses first, through
//! `ferroan_diag`, so the refusal names the column and its width. Each id has its
//! own file under `docs/limits/`.
//!
//! The widths are the pin's own, read off the four `CREATE TABLE` statements at
//! `MySQLMoneyManager.cs` 312–405 and the `ALTER`s that widen them. MySQL counts
//! `varchar(n)` in characters, not bytes, and every one of these tables is
//! `DEFAULT CHARSET=utf8`, so [`check_width`] counts characters too.

use crate::error::StoreError;

/// Characters in a `varchar(36)` column: `balances.user`, `transactions.UUID`,
/// `sender`, `receiver`, `objectUUID`, `regionHandle`, `regionUUID`, `secure`,
/// `userinfo.user`, `totalsales.UUID`, `totalsales.user`, `totalsales.objectUUID`.
pub const UUID_CHARS: usize = 36;

/// Characters in `transactions.commonName` (`varchar(128)`, added at Rev.6, 682).
pub const COMMON_NAME_CHARS: usize = 128;

/// Characters in a `varchar(255)` column: `transactions.objectName` (added at
/// Rev.8, 753), `transactions.description`, `userinfo.serverurl` (added at Rev.3,
/// 607).
pub const TEXT_CHARS: usize = 255;

/// Characters in `userinfo.avatar` (`varchar(50)`, 338).
pub const AVATAR_CHARS: usize = 50;

/// Characters in `userinfo.simip` (`varchar(64)`, 337).
pub const SIM_IP_CHARS: usize = 64;

/// Rows one `FetchTransaction(string, int, int, uint, uint)` may return.
///
/// The pin loops `for (int i = 0; i < retNum; i++)` (1532) and keeps every row it
/// reads, with no cap on `retNum`; its only caller, `MoneyDBService` 443, passes
/// 1. Ferroan refuses a larger page.
pub const TRANS_PAGE_ROWS: u32 = 4096;

/// Rows one version step may read into memory.
///
/// `UpdateBalancesTable1` 427, `UpdateUserInfoTable1` 537,
/// `UpdateTransactionsTable6` 709, `UpdateTransactionsTable10` 821 and
/// `initTotalSalesTable` 1196 each size an array from a `SELECT COUNT(*)`
/// and then read every cell of every row, so the database decides how much one
/// open materialises. Four of the five are a two-dimensional `string[,]` over a
/// field count (427, 537, 709 and 1196, the last over a `lineCount`); 821 sizes
/// a one-dimensional `string[]`, one cell per row. Ferroan streams the same
/// rows and refuses the row that would pass this count.
pub const MIGRATE_ROWS: usize = 100_000;

/// Refuse `value` when it holds more than `max` characters, reporting `id`.
///
/// `column` names the column in the readout and in the error, so a refusal says
/// which width was broken.
pub fn check_width(
    id: &'static str,
    max: usize,
    column: &str,
    value: &str,
) -> Result<(), StoreError> {
    let chars = value.chars().count();
    if chars > max {
        return Err(StoreError::bounded(
            id,
            max as u64,
            chars as u64,
            format!("{column} holds {chars} characters, over its {max}-character width"),
        ));
    }
    Ok(())
}
