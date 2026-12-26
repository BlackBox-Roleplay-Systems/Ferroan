// Copyright (c) Contributors, http://opensimulator.org/, http://www.nsl.tuis.ac.jp/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSim Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Data.MySQL.MoneyData/TransactionData.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The pin's money records, and the three sentinels `getBalance` returns.

use uuid::Uuid;

/// The text the pin's `UUID.Zero` formats to.
///
/// `FetchTransaction` reads a `NULL` `objectUUID` as this (1491), and
/// `initTotalSalesTable` 1181 binds it as `?system` to leave System-sent rows out
/// of the sales totals.
pub const UUID_ZERO: &str = "00000000-0000-0000-0000-000000000000";

/// The System account: [`UUID_ZERO`].
///
/// Every System branch in `MySQLMoneyManager` compares a caller-supplied **string**
/// against this literal (982, 1020, 1039, 1085, 1132) and never parses it, so a
/// caller that sends another spelling of the same id — upper case, braces, a
/// trailing space — is not the System account and takes the ordinary branch.
/// Ferroan keeps the string comparison for that reason.
pub const SYSTEM_ID: &str = UUID_ZERO;

/// What `getBalance` returns for the System account, without reading the table
/// (982). The System account has no `balances` row.
pub const SYSTEM_BALANCE: i32 = 999_999_999;

/// What `getBalance` returns when no row matches: its initial value at 984,
/// reached when `dbReader.Read()` is false (995).
pub const ABSENT_BALANCE: i32 = -1;

/// What `getBalance` returns when reading the row threw (1005).
pub const UNREADABLE_BALANCE: i32 = -2;

/// A balance, in the four forms `MySQLMoneyManager.getBalance` (980–1015) can
/// answer with.
///
/// The pin returns a single `int` and lets the caller read `-1`, `-2` and
/// `999999999` as meanings. Those three are values a stored balance can also
/// take — `balances.balance` is a signed `int(10)` with no check constraint — so
/// a user whose balance really is `-2` is indistinguishable from a failed read,
/// and one whose balance really is `999999999` is indistinguishable from the
/// System account. [`Balance`] keeps the four apart at the store's edge; the
/// service (Q38b) and the wire still see the pin's integers, which
/// [`Balance::pin_sentinel`] gives back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Balance {
    /// The caller asked for the System account. No row is read.
    System,
    /// A row matched and its `balance` cell converted.
    Amount(i32),
    /// No row matched the user id.
    Absent,
    /// Reading the row threw. The pin's catch-all at 1002–1006 turns a dead
    /// connection into this, so a caller cannot tell an outage from a bad row.
    Unreadable,
}

impl Balance {
    /// The integer the pin's `getBalance` returns for this balance.
    pub const fn pin_sentinel(self) -> i32 {
        match self {
            Self::System => SYSTEM_BALANCE,
            Self::Amount(amount) => amount,
            Self::Absent => ABSENT_BALANCE,
            Self::Unreadable => UNREADABLE_BALANCE,
        }
    }

    /// Whether this balance is the one `MoneyDBService.DoTransfer` 491 tests for
    /// with `== -1` to decide the receiver has no row.
    pub const fn is_absent(self) -> bool {
        matches!(self, Self::Absent)
    }
}

/// `Status` (`TransactionData.cs` 161–167).
///
/// The store writes and reads these as plain integers. `transactions.status` is
/// `tinyint(1)` and `updateTransactionStatus` takes any `int`, so a value outside
/// these four is storable and reads back; [`Status::from_i32`] returns `None`
/// for one rather than guessing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    /// `SUCCESS_STATUS = 0`.
    Success = 0,
    /// `PENDING_STATUS = 1`.
    Pending = 1,
    /// `FAILED_STATUS = 2`.
    Failed = 2,
    /// `ERROR_STATUS = 9`.
    Error = 9,
}

impl Status {
    /// The integer the store binds and reads.
    pub const fn as_i32(self) -> i32 {
        self as i32
    }

    /// `None` for a value the pin's enum does not name.
    pub const fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Success),
            1 => Some(Self::Pending),
            2 => Some(Self::Failed),
            9 => Some(Self::Error),
            _ => None,
        }
    }
}

/// `AvatarType` (`TransactionData.cs` 170–178). `UserInfo`'s `Type` and `Class`
/// are both plain `int`s defaulting to `LOCAL_AVATAR`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvatarType {
    /// `LOCAL_AVATAR = 0`.
    Local = 0,
    /// `HG_AVATAR = 1`.
    Hypergrid = 1,
    /// `NPC_AVATAR = 2`.
    Npc = 2,
    /// `GUEST_AVATAR = 3`.
    Guest = 3,
    /// `FOREIGN_AVATAR = 8`.
    Foreign = 8,
    /// `UNKNOWN_AVATAR = 9`.
    Unknown = 9,
}

impl AvatarType {
    /// The integer the store binds and reads.
    pub const fn as_i32(self) -> i32 {
        self as i32
    }
}

/// One `transactions` row, as `TransactionData` (`TransactionData.cs` 32–158).
///
/// The pin's field initialisers are reproduced by [`Default`], including the two
/// that matter: `m_status` has no initialiser, so a default transaction's status
/// is `0`, which is `SUCCESS_STATUS`, and `m_objectID` is the zero UUID's text
/// (43) while `m_sender`, `m_receiver`, `m_objectName`, `m_regionHandle`,
/// `m_regionUUID`, `m_secureCode`, `m_commonName` and `m_description` are
/// `string.Empty`.
///
/// `FetchTransaction(UUID)` returns exactly this object, with only `TransUUID`
/// assigned, when no row matches (1463–1512) — so an absent transaction reads as
/// successful, not pending.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionData {
    /// `TransUUID`. The pin leaves `m_uuid` uninitialised on `new
    /// TransactionData()`; Ferroan uses the nil UUID, and every path in the pin
    /// that reads it assigns it first.
    pub trans_uuid: Uuid,
    /// `Sender`, the `sender` column.
    pub sender: String,
    /// `Receiver`, the `receiver` column.
    pub receiver: String,
    /// `Amount`, the `amount` column.
    pub amount: i32,
    /// `SenderBalance`, the `senderBalance` column. `addTransaction` binds `-1`
    /// for it whatever the balance was (1366).
    pub sender_balance: i32,
    /// `ReceiverBalance`, the `receiverBalance` column. Also bound as `-1` (1367).
    pub receiver_balance: i32,
    /// `ObjectUUID`, the `objectUUID` column. `NULL` reads as [`UUID_ZERO`].
    pub object_uuid: String,
    /// `ObjectName`, the `objectName` column. `NULL` reads as empty.
    pub object_name: String,
    /// `RegionHandle`, the `regionHandle` column.
    pub region_handle: String,
    /// `RegionUUID`, the `regionUUID` column.
    pub region_uuid: String,
    /// `Type`, the `type` column. The pin calls a birth gift type `1000` and
    /// `UpdateTransactionsTable10` 804–848 rewrites every `1000` to `900`.
    pub r#type: i32,
    /// `Time`, the `time` column: Unix seconds.
    pub time: i32,
    /// `Status`, the `status` column, as an integer.
    pub status: i32,
    /// `SecureCode`, the `secure` column. Added at Rev.4 (646).
    pub secure_code: String,
    /// `CommonName`, the `commonName` column. Added at Rev.6 (682).
    pub common_name: String,
    /// `Description`, the `description` column. `NULL` reads as empty.
    pub description: String,
}

impl Default for TransactionData {
    /// The pin's field initialisers, `TransactionData.cs` 32–43.
    ///
    /// `m_objectID` is the zero UUID's text and the eight string fields are
    /// `string.Empty`; `m_status`, `m_amount`, `m_type`, `m_time`,
    /// `m_senderBalance` and `m_receiverBalance` have no initialiser, so C#
    /// gives them `0`. `m_uuid` also has none, and for a `UUID` struct that is
    /// the nil UUID, which is what this uses.
    fn default() -> Self {
        Self {
            trans_uuid: Uuid::nil(),
            sender: String::new(),
            receiver: String::new(),
            amount: 0,
            sender_balance: 0,
            receiver_balance: 0,
            object_uuid: UUID_ZERO.to_owned(),
            object_name: String::new(),
            region_handle: String::new(),
            region_uuid: String::new(),
            r#type: 0,
            time: 0,
            status: Status::Success.as_i32(),
            secure_code: String::new(),
            common_name: String::new(),
            description: String::new(),
        }
    }
}

impl TransactionData {
    /// The object `FetchTransaction(UUID)` 1465–1466 returns for a transaction id
    /// with no row: every field at its `TransactionData` initialiser, and
    /// `TransUUID` set to the id that was asked for.
    pub fn absent(trans_uuid: Uuid) -> Self {
        Self {
            trans_uuid,
            ..Self::default()
        }
    }

    /// The row's status as the pin's enum, or `None` for a value outside it.
    pub const fn status(&self) -> Option<Status> {
        Status::from_i32(self.status)
    }
}

/// One `userinfo` row, as `UserInfo` (`TransactionData.cs` 181–232).
///
/// `addUserInfo` returns `false` without touching the table when `Avatar` is
/// `null` (1628). A Rust `String` cannot be null, so that guard has no
/// counterpart here; a caller that wants it tests `avatar` itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserInfo {
    /// `UserID`, the `user` column. `fetchUserInfo` sets it to `null` before
    /// reading and returns `null` when the row's value does not equal the id it
    /// was given (1665, 1698).
    pub user_id: String,
    /// `SimIP`, the `simip` column.
    pub sim_ip: String,
    /// `Avatar`, the `avatar` column.
    pub avatar: String,
    /// `PswHash`, the `pass` column. A password hash, not a password: nothing in
    /// this crate logs it, and the connection string the pin puts in its own
    /// connection error is not reproduced here.
    pub psw_hash: String,
    /// `Type`, the `type` column, defaulting to [`AvatarType::Local`].
    pub r#type: i32,
    /// `Class`, the `class` column, also defaulting to `LOCAL_AVATAR` (188) —
    /// the pin's own initialiser, not a distinct class value.
    pub class: i32,
    /// `ServerURL`, the `serverurl` column.
    pub server_url: String,
}

impl UserInfo {
    /// The row's avatar type as the pin's enum, or `None` for a value outside it.
    pub const fn avatar_type(&self) -> Option<AvatarType> {
        match self.r#type {
            0 => Some(AvatarType::Local),
            1 => Some(AvatarType::Hypergrid),
            2 => Some(AvatarType::Npc),
            3 => Some(AvatarType::Guest),
            8 => Some(AvatarType::Foreign),
            9 => Some(AvatarType::Unknown),
            _ => None,
        }
    }
}
