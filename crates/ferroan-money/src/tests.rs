// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The money store's behaviour with no database in reach: the four `CREATE
//! TABLE` texts, every version step's `ALTER`, the revision parse, the width
//! bounds and the record types.
//!
//! What needs a server is in `crates/ferroan-money/src/mysql_tests.rs`, which
//! stays out of the build unless `FERROAN_MYSQL_URL` is set, and the pin's own
//! answers are recorded by the oracle under `tools/money-store-oracle/`. The
//! split is deliberate: a test that needs MySQL cannot run in `cargo xtask check`
//! on a machine with no container runtime, and the statements this file pins are
//! the ones that would otherwise only be exercised there.

use uuid::Uuid;

use crate::limits::{
    AVATAR_CHARS, COMMON_NAME_CHARS, MIGRATE_ROWS, SIM_IP_CHARS, TEXT_CHARS, TRANS_PAGE_ROWS,
    UUID_CHARS, check_width,
};
use crate::migrate::{alter_step, table_version_num};
use crate::schema::{self, BALANCES, TOTAL_SALES, TRANSACTIONS, USER_INFO};
use crate::types::{
    ABSENT_BALANCE, AvatarType, Balance, SYSTEM_BALANCE, SYSTEM_ID, Status, TransactionData,
    UNREADABLE_BALANCE, UUID_ZERO, UserInfo,
};

/// The pin builds each statement by `+=` concatenation of short pieces, so the
/// text it sends has no newline in it and no space between the closing
/// `PRIMARY KEY(...))` and `Engine=`. The `\` continuations in `schema.rs`
/// reproduce that exactly; a reformat here fails these two assertions and the
/// "byte for byte" claim with it.
#[test]
fn each_create_statement_is_the_pins_text_without_newlines() {
    for (sql, table) in [
        (schema::create_balances(), "balances"),
        (schema::create_user_info(), "userinfo"),
        (schema::create_transactions(), "transactions"),
        (schema::create_total_sales(), "totalsales"),
    ] {
        assert!(sql.starts_with(&format!("CREATE TABLE `{table}`")), "{sql}");
        assert!(!sql.contains('\n'), "a newline in {sql}");
        assert!(
            sql.contains("))Engine=InnoDB DEFAULT CHARSET=utf8 COMMENT='Rev."),
            "the closing parenthesis and `Engine` are not adjacent in {sql}"
        );
        assert!(sql.ends_with("';"), "{sql}");
    }
}

/// 312, 331, 384 write `` ` (`` and 353 writes `` `( ``. The asymmetry is the
/// pin's and is reproduced character for character. Nothing compares the two
/// texts at run time: MySQL parses the spacing either way, and the oracle reads
/// `TABLE_NAME` and `TABLE_COMMENT` out of `INFORMATION_SCHEMA.TABLES` and never
/// a `CREATE`, so these assertions are the whole of the comparison and their
/// expected strings are transcriptions of the pin's literals.
#[test]
fn the_transactions_create_has_no_space_before_its_parenthesis() {
    assert!(schema::create_transactions().starts_with("CREATE TABLE `transactions`("));
    assert!(schema::create_balances().starts_with("CREATE TABLE `balances` ("));
    assert!(schema::create_user_info().starts_with("CREATE TABLE `userinfo` ("));
    assert!(schema::create_total_sales().starts_with("CREATE TABLE `totalsales` ("));
}

/// The column declarations, including the pin's own double and triple spaces:
/// `` `type`   tinyint(2)  NOT NULL DEFAULT 0 `` at 320 in the `balances`
/// `CREATE` and `` `senderBalance`   int(10) NOT NULL DEFAULT -1 `` at 362 in
/// the `transactions` one. A statement that normalised them would not be the
/// pin's text; nothing compares the two, so the literals below are the witness.
#[test]
fn each_create_statement_declares_the_columns_the_pin_declares() {
    let balances = schema::create_balances();
    assert!(balances.contains("`user` varchar(36) NOT NULL,"));
    assert!(balances.contains("`balance` int(10) NOT NULL,"));
    assert!(balances.contains("`status` tinyint(2) DEFAULT NULL,"));
    assert!(balances.contains("`type`   tinyint(2)  NOT NULL DEFAULT 0,"));
    assert!(balances.contains("PRIMARY KEY(`user`))"));

    let user_info = schema::create_user_info();
    assert!(user_info.contains("`user` varchar(36) NOT NULL,"));
    assert!(user_info.contains("`simip` varchar(64) NOT NULL,"));
    assert!(user_info.contains("`avatar` varchar(50) NOT NULL,"));
    assert!(user_info.contains("`pass`  varchar(36) NOT NULL DEFAULT '',"));
    assert!(user_info.contains("`type`  tinyint(2)  NOT NULL DEFAULT 0,"));
    assert!(user_info.contains("`class` tinyint(2)  NOT NULL DEFAULT 0,"));
    assert!(user_info.contains("`serverurl` varchar(255) NOT NULL DEFAULT '',"));

    let transactions = schema::create_transactions();
    assert!(transactions.contains("`UUID` varchar(36) NOT NULL,"));
    assert!(transactions.contains("`sender` varchar(36) NOT NULL,"));
    assert!(transactions.contains("`receiver` varchar(36) NOT NULL,"));
    assert!(transactions.contains("`amount` int(10) NOT NULL,"));
    assert!(transactions.contains("`senderBalance`   int(10) NOT NULL DEFAULT -1,"));
    assert!(transactions.contains("`receiverBalance` int(10) NOT NULL DEFAULT -1,"));
    assert!(transactions.contains("`objectUUID` varchar(36)  DEFAULT NULL,"));
    assert!(transactions.contains("`objectName` varchar(255) DEFAULT NULL,"));
    assert!(transactions.contains("`regionHandle` varchar(36) NOT NULL,"));
    assert!(transactions.contains("`regionUUID`   varchar(36) NOT NULL,"));
    assert!(transactions.contains("`type` int(10) NOT NULL,"));
    assert!(transactions.contains("`time` int(11) NOT NULL,"));
    assert!(transactions.contains("`secure` varchar(36) NOT NULL,"));
    assert!(transactions.contains("`status` tinyint(1)  NOT NULL,"));
    assert!(transactions.contains("`commonName` varchar(128) NOT NULL,"));
    assert!(transactions.contains("`description` varchar(255) DEFAULT NULL,"));
    assert!(transactions.contains("PRIMARY KEY(`UUID`))"));

    let total_sales = schema::create_total_sales();
    assert!(total_sales.contains("`UUID` varchar(36) NOT NULL,"));
    assert!(total_sales.contains("`user` varchar(36) NOT NULL,"));
    assert!(total_sales.contains("`objectUUID` varchar(36)  NOT NULL,"));
    assert!(total_sales.contains("`type` int(10) NOT NULL,"));
    assert!(total_sales.contains("`TotalCount`  int(10) NOT NULL DEFAULT 0,"));
    assert!(total_sales.contains("`TotalAmount` int(10) NOT NULL DEFAULT 0,"));
    assert!(total_sales.contains("`time` int(11) NOT NULL,"));
    assert!(total_sales.contains("PRIMARY KEY(`UUID`))"));
}

/// `TABLES` is the list `initialise` walks, so a name added to it and not to
/// `create_statement` would leave a table the store never creates.
#[test]
fn create_statement_covers_the_four_tables_and_nothing_else() {
    assert_eq!(
        schema::TABLES,
        ["balances", "userinfo", "transactions", "totalsales"]
    );
    // `TABLES` is `[BALANCES, USER_INFO, TRANSACTIONS, TOTAL_SALES]` by
    // construction, and the assertion above pins those four to these names in
    // this order, so zipping the list against the four statements in this order
    // pairs each name with its own `CREATE`.
    let statements = [
        schema::create_balances(),
        schema::create_user_info(),
        schema::create_transactions(),
        schema::create_total_sales(),
    ];
    for (table, expected) in schema::TABLES.iter().zip(&statements) {
        assert_eq!(
            schema::create_statement(table).as_deref(),
            Some(expected.as_str()),
            "`{table}`"
        );
    }
    assert!(schema::create_statement("migrations").is_none());
    assert!(schema::create_statement("Balances").is_none());
    assert!(schema::create_statement("").is_none());
}

/// The revision each `CREATE` writes, 324, 346, 377 and 399.
#[test]
fn each_create_statement_writes_the_revision_the_pin_writes() {
    for (sql, revision) in [
        (schema::create_balances(), 4),
        (schema::create_user_info(), 3),
        (schema::create_transactions(), 12),
        (schema::create_total_sales(), 3),
    ] {
        assert!(
            sql.ends_with(&format!("COMMENT='Rev.{revision}';")),
            "{sql}"
        );
    }
    assert_eq!(schema::BALANCES_REV, 4);
    assert_eq!(schema::USER_INFO_REV, 3);
    assert_eq!(schema::TRANSACTIONS_REV, 12);
    assert_eq!(schema::TOTAL_SALES_REV, 3);
}

/// Step *n* writes `Rev.(n+1)` for all four tables, and the clauses carry the
/// pin's spacing. The three data steps — balances 1, userinfo 1, transactions 6
/// — add nothing and write the revision that closes them.
#[test]
fn every_version_step_names_its_alter_and_the_revision_it_writes() {
    for (table, first, last) in [
        (BALANCES, 1, 3),
        (USER_INFO, 1, 2),
        (TRANSACTIONS, 2, 11),
        (TOTAL_SALES, 1, 2),
    ] {
        for step in first..=last {
            let sql = alter_step(table, step).unwrap_or_default();
            assert!(!sql.is_empty(), "step {step} of `{table}` has no ALTER");
            assert!(sql.starts_with(&format!("ALTER TABLE `{table}` ")), "{sql}");
            assert!(
                sql.ends_with(&format!("COMMENT = 'Rev.{}'", step + 1)),
                "step {step} of `{table}` wrote the wrong revision: {sql}"
            );
        }
    }

    // The pin's own spacing, where a normalising rewrite would differ.
    assert_eq!(
        alter_step(BALANCES, 1).as_deref(),
        Some("ALTER TABLE `balances` COMMENT = 'Rev.2'")
    );
    assert_eq!(
        alter_step(BALANCES, 3).as_deref(),
        Some(
            "ALTER TABLE `balances` ADD `type`  tinyint(2) NOT NULL DEFAULT 0 AFTER `status`,COMMENT = 'Rev.4'"
        )
    );
    assert_eq!(
        alter_step(TRANSACTIONS, 6).as_deref(),
        Some("ALTER TABLE `transactions` COMMENT = 'Rev.7'")
    );
    // 622–630 adds `objectUUID` and writes Rev.3, the same revision
    // `UpdateBalancesTable2` 488–500 writes while adding nothing.
    assert_eq!(
        alter_step(TRANSACTIONS, 2).as_deref(),
        Some(
            "ALTER TABLE `transactions` ADD(`objectUUID` varchar(36) DEFAULT NULL AFTER `amount`),COMMENT = 'Rev.3'"
        )
    );
    assert_eq!(
        alter_step(TRANSACTIONS, 8).as_deref(),
        Some(
            "ALTER TABLE `transactions` ADD `senderBalance`   int(10) NOT NULL DEFAULT -1 AFTER `amount`,ADD `receiverBalance` int(10) NOT NULL DEFAULT -1 AFTER `senderBalance`,COMMENT = 'Rev.9'"
        )
    );
    assert_eq!(
        alter_step(USER_INFO, 2).as_deref(),
        Some(
            "ALTER TABLE `userinfo` MODIFY COLUMN `user` varchar(36) NOT NULL,MODIFY COLUMN `pass` varchar(36) NOT NULL DEFAULT '',ADD `type`  tinyint(2) NOT NULL DEFAULT 0 AFTER `pass`,ADD `class` tinyint(2) NOT NULL DEFAULT 0 AFTER `type`,ADD `serverurl` varchar(255) NOT NULL DEFAULT '' AFTER `class`,COMMENT = 'Rev.3'"
        )
    );
    assert_eq!(
        alter_step(TOTAL_SALES, 1).as_deref(),
        Some(
            "ALTER TABLE `totalsales` ADD `time` int(11) NOT NULL AFTER `TotalAmount`,COMMENT = 'Rev.2'"
        )
    );
}

/// A step with no `case` in the pin's `switch` has no `ALTER` here either, so a
/// caller cannot ask for one by number.
#[test]
fn a_step_outside_its_tables_span_has_no_alter() {
    assert!(alter_step(BALANCES, 0).is_none());
    assert!(alter_step(BALANCES, 4).is_none());
    assert!(alter_step(USER_INFO, 0).is_none());
    assert!(alter_step(USER_INFO, 3).is_none());
    assert!(alter_step(TRANSACTIONS, 1).is_none());
    assert!(alter_step(TRANSACTIONS, 12).is_none());
    assert!(alter_step(TOTAL_SALES, 0).is_none());
    assert!(alter_step(TOTAL_SALES, 3).is_none());
    assert!(alter_step("migrations", 1).is_none());
}

/// `getTableVersionNum` 293–305. The pin's pattern is `\w+\.(?<ver>\d+)` and a
/// comment with no match reads as 0; the leftmost match wins.
#[test]
fn a_table_comment_reads_as_its_revision() {
    for (comment, expected) in [
        ("Rev.4", Some(4)),
        ("Rev.0", Some(0)),
        ("Rev.12", Some(12)),
        ("Rev.0004", Some(4)),
        ("rev.7", Some(7)),
        ("_table Rev.3", Some(3)),
        // The leftmost match, not the last: `v1.2` matches before `Rev.5`.
        ("v1.2 Rev.5", Some(2)),
        ("1.2.3", Some(2)),
        ("", Some(0)),
        ("no revision here", Some(0)),
        ("Rev.", Some(0)),
        ("Rev.x5", Some(0)),
        ("Rev.-4", Some(0)),
        ("Rev. 4", Some(0)),
    ] {
        assert_eq!(
            table_version_num(comment).ok(),
            expected,
            "the comment `{comment}`"
        );
    }
}

/// `Convert.ToInt32` of a digit run too long for an `int` throws, and the pin
/// lets that out of `Initialise`; this returns an error for the same reason.
#[test]
fn a_revision_outside_an_int_is_an_error_not_a_zero() {
    assert_eq!(table_version_num("Rev.2147483647").ok(), Some(i32::MAX));
    assert!(table_version_num("Rev.2147483648").is_err());
    assert!(table_version_num("Rev.99999999999999999999").is_err());
}

/// The bounds in `crates/ferroan-money/src/limits.rs` are the widths the four
/// `CREATE TABLE` statements declare, and the ones the `ALTER`s add.
#[test]
fn the_width_bounds_are_the_widths_the_schema_declares() {
    assert_eq!(UUID_CHARS, 36);
    assert_eq!(COMMON_NAME_CHARS, 128);
    assert_eq!(TEXT_CHARS, 255);
    assert_eq!(AVATAR_CHARS, 50);
    assert_eq!(SIM_IP_CHARS, 64);
    assert_eq!(TRANS_PAGE_ROWS, 4096);
    assert_eq!(MIGRATE_ROWS, 100_000);

    let user_info = schema::create_user_info();
    assert!(user_info.contains("`simip` varchar(64) NOT NULL,"));
    assert!(user_info.contains("`avatar` varchar(50) NOT NULL,"));
    assert!(user_info.contains("`serverurl` varchar(255) NOT NULL DEFAULT '',"));

    let transactions = schema::create_transactions();
    assert!(transactions.contains("`commonName` varchar(128) NOT NULL,"));
    assert!(transactions.contains("`objectName` varchar(255) DEFAULT NULL,"));
    assert!(transactions.contains("`description` varchar(255) DEFAULT NULL,"));
}

/// MySQL counts `varchar(n)` in characters and all four money tables are
/// `DEFAULT CHARSET=utf8`, so the bound counts characters. A multibyte value of
/// `max` characters is inside the width and one of `max + 1` is outside it,
/// whatever the byte length.
#[test]
fn a_width_bound_counts_characters_not_bytes() {
    let id = "balances.user";
    let at_the_width = "a".repeat(UUID_CHARS);
    assert!(
        check_width(
            ferroan_diag::MONEY_UUID_CHARS,
            UUID_CHARS,
            id,
            &at_the_width
        )
        .is_ok()
    );
    let over_the_width = "a".repeat(UUID_CHARS + 1);
    assert!(
        check_width(
            ferroan_diag::MONEY_UUID_CHARS,
            UUID_CHARS,
            id,
            &over_the_width
        )
        .is_err()
    );

    // U+4E2D is three bytes in UTF-8 and one character to `varchar(36)`.
    let multibyte = "\u{4e2d}".repeat(UUID_CHARS);
    assert_eq!(multibyte.chars().count(), UUID_CHARS);
    assert_eq!(multibyte.len(), 3 * UUID_CHARS);
    assert!(check_width(ferroan_diag::MONEY_UUID_CHARS, UUID_CHARS, id, &multibyte).is_ok());
    let multibyte_over = "\u{4e2d}".repeat(UUID_CHARS + 1);
    assert!(
        check_width(
            ferroan_diag::MONEY_UUID_CHARS,
            UUID_CHARS,
            id,
            &multibyte_over
        )
        .is_err()
    );

    // The empty string is inside every width, and the pin inserts it happily.
    assert!(check_width(ferroan_diag::MONEY_UUID_CHARS, UUID_CHARS, id, "").is_ok());
}

/// The four answers `getBalance` 980–1015 can give, and the three sentinels the
/// pin returns as plain integers.
#[test]
fn the_balance_sentinels_are_the_pins_integers() {
    assert_eq!(SYSTEM_ID, "00000000-0000-0000-0000-000000000000");
    assert_eq!(SYSTEM_BALANCE, 999_999_999);
    assert_eq!(ABSENT_BALANCE, -1);
    assert_eq!(UNREADABLE_BALANCE, -2);

    assert_eq!(Balance::System.pin_sentinel(), SYSTEM_BALANCE);
    assert_eq!(Balance::Absent.pin_sentinel(), ABSENT_BALANCE);
    assert_eq!(Balance::Unreadable.pin_sentinel(), UNREADABLE_BALANCE);
    assert_eq!(Balance::Amount(0).pin_sentinel(), 0);
    assert_eq!(Balance::Amount(-7).pin_sentinel(), -7);

    assert!(Balance::Absent.is_absent());
    assert!(!Balance::Unreadable.is_absent());
    // A stored balance of -1 is not the absent sentinel: `balances.balance` is a
    // signed `int(10)` with no check constraint, and `DoTransfer` 491 cannot tell
    // the two apart.
    assert!(!Balance::Amount(ABSENT_BALANCE).is_absent());
    assert!(!Balance::Amount(UNREADABLE_BALANCE).is_absent());
}

/// `UpdateBalancesTable1` 447 branches on `getBalance`'s sentinel being at least
/// zero, so an absent read, an unreadable one and a stored negative balance all
/// take the `addUser` branch. The migration reproduces that.
#[test]
fn the_balance_migration_branches_on_the_sentinel_not_on_the_row() {
    assert!(Balance::Amount(0).pin_sentinel() >= 0);
    assert!(Balance::System.pin_sentinel() >= 0);
    assert!(Balance::Amount(i32::MIN).pin_sentinel() < 0);
    assert!(Balance::Absent.pin_sentinel() < 0);
    assert!(Balance::Unreadable.pin_sentinel() < 0);
}

/// `Status` (TransactionData.cs 161–167). `transactions.status` is `tinyint(1)`
/// and `updateTransactionStatus` takes any `int`, so a value outside the four is
/// storable and reads back as `None` rather than as a guess.
#[test]
fn the_four_statuses_round_trip_and_nothing_else_is_named() {
    for (status, value) in [
        (Status::Success, 0),
        (Status::Pending, 1),
        (Status::Failed, 2),
        (Status::Error, 9),
    ] {
        assert_eq!(status.as_i32(), value);
        assert_eq!(Status::from_i32(value), Some(status));
    }
    assert_eq!(Status::from_i32(3), None);
    assert_eq!(Status::from_i32(8), None);
    assert_eq!(Status::from_i32(-1), None);
    assert_eq!(Status::from_i32(i32::MIN), None);
    assert_eq!(Status::from_i32(i32::MAX), None);
}

/// `TransactionData`'s field initialisers, 32–43. `m_status` has none, so a
/// default transaction reads as successful; `m_senderBalance` and
/// `m_receiverBalance` have none either, so they read as 0 and not as the
/// columns' `DEFAULT -1`.
#[test]
fn a_default_transaction_reads_as_successful_with_no_object() {
    let transaction = TransactionData::default();
    assert_eq!(transaction.trans_uuid, Uuid::nil());
    assert_eq!(transaction.amount, 0);
    assert_eq!(transaction.sender_balance, 0);
    assert_eq!(transaction.receiver_balance, 0);
    assert_eq!(transaction.object_uuid, UUID_ZERO);
    assert_eq!(transaction.object_name, "");
    assert_eq!(transaction.region_handle, "");
    assert_eq!(transaction.region_uuid, "");
    assert_eq!(transaction.r#type, 0);
    assert_eq!(transaction.time, 0);
    assert_eq!(transaction.status, 0);
    assert_eq!(transaction.status(), Some(Status::Success));
    assert_eq!(transaction.secure_code, "");
    assert_eq!(transaction.common_name, "");
    assert_eq!(transaction.description, "");
    assert_eq!(transaction.sender, "");
    assert_eq!(transaction.receiver, "");
}

/// 1463–1512: a transaction id with no row comes back as a default transaction
/// whose only assigned field is the id that was asked for, so an absent
/// transaction reads as successful rather than pending.
#[test]
fn an_absent_transaction_is_the_default_with_the_id_asked_for() {
    let id = Uuid::new_v4();
    let transaction = TransactionData::absent(id);
    assert_eq!(transaction.trans_uuid, id);
    assert_eq!(transaction.status(), Some(Status::Success));
    assert_eq!(transaction.object_uuid, UUID_ZERO);
    assert_eq!(transaction.sender, "");
    assert_eq!(transaction.receiver, "");
    assert_ne!(transaction, TransactionData::default());
}

/// `AvatarType` (TransactionData.cs 170–178). `UserInfo.Type` and `UserInfo.Class`
/// are both plain `int`s whose initialiser is `LOCAL_AVATAR`.
#[test]
fn the_avatar_type_reads_as_the_pins_enum_or_nothing() {
    for (value, expected) in [
        (0, Some(AvatarType::Local)),
        (1, Some(AvatarType::Hypergrid)),
        (2, Some(AvatarType::Npc)),
        (3, Some(AvatarType::Guest)),
        (8, Some(AvatarType::Foreign)),
        (9, Some(AvatarType::Unknown)),
    ] {
        assert_eq!(
            UserInfo {
                r#type: value,
                ..UserInfo::default()
            }
            .avatar_type(),
            expected
        );
    }
    assert_eq!(
        UserInfo {
            r#type: 4,
            ..UserInfo::default()
        }
        .avatar_type(),
        None
    );
    assert_eq!(
        UserInfo {
            r#type: -1,
            ..UserInfo::default()
        }
        .avatar_type(),
        None
    );
    // The pin's own initialiser for `m_type` and `m_class` (188).
    assert_eq!(UserInfo::default().avatar_type(), Some(AvatarType::Local));
    assert_eq!(UserInfo::default().class, 0);
    assert_eq!(UserInfo::default().r#type, 0);
}
