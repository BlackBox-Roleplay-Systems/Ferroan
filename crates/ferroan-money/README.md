# ferroan-money

The money server's store: Tranquillity's four MySQL tables, their version steps, balances, transactions, user info and total sales.

**Nothing in this repository calls this store yet.** The money *server* is not ported: `OpenSim.Server.MoneyServer`, `MoneyDBService`, `IMoneyDBService` and the XML-RPC controllers are P1.15b to P1.15f (Q38b to Q38f), the region-side client `DTLNSLMoneyModule` is P1.15g (Q38g), and the live payment between two bots under both is P1.15h (Q38h). No crate's `[dependencies]` names `ferroan-money`: a grep of every `Cargo.toml` in the workspace finds the name only in the root member list and in this crate's own manifest, so the only code that reaches these methods is the crate's own tests. The other mentions of the name are this crate's path in the seven `docs/limits/money.*.md` files and the Q38d row in [TASKS.md](../../TASKS.md), which names it as evidence a later part will produce.

## Overview

The port is of two files in the pinned Tranquillity checkout `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (Pin10, [docs/REFERENCES.md](../../docs/REFERENCES.md)): `Source/OpenSim.Data.MySQL.MoneyData/MySQLMoneyManager.cs` (1724 lines) and `Source/OpenSim.Data.MySQL.MoneyData/TransactionData.cs` (232 lines).

`Source/` holds one money data provider. `MySQLMoneyManager.cs` 39 is its one implementation of `IMoneyManager` (`IMoneyManager.cs` 32–66), and a tree-wide grep for the interface name answers that declaration and nothing else, so this crate is MySQL-only: a pool opened over another backend answers [`StoreError::Backend`](src/error.rs) and there is no fallback to reach. `Source/OpenSim.Data.Model/Economy/` holds an EF Core model over the same four entities that nothing in the tree references, so it is not a second schema to follow.

Every method the class declares is here except `Reconnect` (949–966), which closes its one connection and opens a new one (956–958) and swallows its own failure at 961–964; sqlx's pool reconnects by itself, and all fifteen callers of the pin's `Reconnect` are in `MoneyDBService` — its own `Reconnect` 105 and fourteen per-method `catch (MySqlException)` recovery blocks — which is Q38b's to port. `updateBalance` (1018–1034) is not on `IMoneyManager`, and its only caller in the tree is the Rev.3→4 balances migration at 450. Of the five `totalsales` methods, `setTotalSale` (1290–1339) is the one with a caller outside the class: `MoneyDBService.setTotalSale` 219 calls it at 229 and again at 234 after a reconnect, and is itself called from `DoTransfer` 537 and `DoAddMoney` 561, so the rebuild runs on the transfer path and not only at startup. The other four are reachable only from inside `MySQLMoneyManager` — `initTotalSalesTable` 1170 from `CreateTotalSalesTable` 404 and `UpdateTotalSalesTable1` 886, `deleteTotalSalesTable` 1222 from 885, and `addTotalSale` 1238 and `updateTotalSale` 1267 from inside `setTotalSale` at 1334 and 1330.

## The shape

[`MoneyStore`](src/lib.rs) is the pin's manager: one pool, and the two revision fields `Initialise` leaves behind (47–48). Each of its methods is a thin call into the module that holds the pin's statement, so a reader can go from a method to the C# line it came from without going through a trait.

| module | the pin's methods |
| --- | --- |
| [`balances`](src/balances.rs) | `getBalance` 980–1015, `updateBalance` 1018–1034, `addUser` 1037–1068, `withdrawMoney` 1078–1115, `giveMoney` 1125–1162 |
| [`transactions`](src/transactions.rs) | `addTransaction` 1347–1383, `updateTransactionStatus` 1386–1401, `SetTransExpired` 1404–1421, `ValidateTransfer` 1430–1460, both `FetchTransaction` overloads 1463–1512 and 1515–1579, `getTransactionNum` 1582–1613 |
| [`userinfo`](src/userinfo.rs) | `addUserInfo` 1621–1657, `fetchUserInfo` 1660–1700, `updateUserInfo` 1703–1722 |
| [`totalsales`](src/totalsales.rs) | `initTotalSalesTable` 1170–1219, `deleteTotalSalesTable` 1222–1235, `addTotalSale` 1238–1264, `updateTotalSale` 1267–1287, `setTotalSale` 1290–1339 |
| [`migrate`](src/migrate.rs) | `Initialise` 66–290, `CheckTables` 910–943, `getTableVersionNum` 293–305, and the seventeen `Update*Table*` methods `UpdateBalancesTable1` 412 through `UpdateTotalSalesTable2` 890 |
| [`schema`](src/schema.rs) | the four `CREATE TABLE` texts, 312–328, 331–350, 353–381 and 384–405 |
| [`types`](src/types.rs) | `TransactionData` (`TransactionData.cs` 32–158), `Status` (161–167), `AvatarType` (170–178) and `UserInfo` (181–232) |

The statements themselves are free functions over an executor, which is either the pool or a transaction a caller holds. That is the one place this crate is not a line-for-line port. The pin has one long-lived `MySqlConnection` and every method uses it, so a transfer that spans a debit and a credit is two statements on one connection with no transaction between them: `MoneyDBService.DoTransfer` (`Source/OpenSim.Server.MoneyServer/MoneyDBService.cs`) debits at 488, finds the receiver has no `balances` row at 491 and returns `false` at 494 with the debit already committed. The executor parameter is what lets the service close that hole without changing a statement.

## The four tables and their version steps

`balances` Rev.4, `userinfo` Rev.3, `transactions` Rev.12 and `totalsales` Rev.3, each carrying its revision as its `TABLE_COMMENT` — written at 324, 346, 377 and 399 and read back by `CheckTables` 910–943 from `INFORMATION_SCHEMA.TABLES` in one query. There is no `migrations` row, so `ferroan_db::Pool::open`, which requires one, cannot open this store: `MoneyStore::open` uses `Pool::connect` and calls `migrate::initialise` itself.

`getTableVersionNum` 293–305 matches `\w+\.(?<ver>\d+)` and reads a comment with no match as 0. The workspace carries no regex crate, so `migrate::table_version_num` writes the scan out and finds the same leftmost match.

`Initialise` 66–290 creates what is missing and runs the version steps for what is old. A table found at revision N runs steps N+1 to the latest, and one table's failure aborts the rest: the check and every step sit in one `try` (88–289) whose `catch` 285–289 logs and rethrows. The four switches have no `default`, so a table found outside its own span runs nothing at all; the `transactions` switch (176) starts at `case 2:` and has no `case 1:`, so a Rev.1 `transactions` table is never migrated.

Two fields, `balances_rev` and `userinfo_rev` (47–48), are assigned from the version a table was *found* at — 110 and 145 — and nothing reassigns them. `add_user` and `add_user_info` branch on them, so a table migrated from Rev.1 keeps writing the short column set forever, and a fresh install, which `CREATE`s at Rev.4 and Rev.3 and leaves both fields at 0, takes the short branch against tables that do have the columns. [`Revisions`](src/migrate.rs) carries what those two fields hold; the store keeps the dependency because the pin's own writes depend on it, and fixing it changes what a migrated grid's next `addUser` writes.

## Money

Two of the pin's holes move money, and this crate closes the one that is inside its own statements.

`withdrawMoney` 1099–1101 and `giveMoney` 1146–1148 are each one statement joining `transactions` to `balances`, and neither says anything about the balance. Two concurrent transfers from one balance therefore both read a sufficient balance in `MoneyDBService.DoTransfer` 483–486 and both debit: the balance goes negative and the money is gone. [`balances::withdraw_money`](src/balances.rs) carries `AND balance >= ?`, which the join's locking read re-evaluates against the latest committed row, so the second debit affects no row and reports `false`. That is a divergence from the pin, and the only one in the store's statements.

It does not close every hole. A negative amount still mints money, because `balance >= -5` passes and `balance - -5` credits; the pin guards the sign one layer up at `DoTransfer` 486, and the store keeps that division. The `DoTransfer` 488–494 hole is one layer up too and is not the store's to close.

Both methods build `"BEGIN;UPDATE ...;COMMIT;"`. MySQL autocommits every statement outside an explicit transaction and implicitly commits before and after this kind of statement inside one, so the wrapper changes nothing observable, and each method here is one statement that is atomic on its own.

The System account is the zero UUID's text, compared as a **string** at 982, 1020, 1039, 1085 and 1132 and never parsed, so a caller that sends another spelling of the same id — upper case, braces, a trailing space — is not the System account and takes the ordinary branch. That comparison is kept. The System account has no `balances` row: `getBalance` answers 999,999,999 without reading (982), and `updateBalance` and `addUser` answer `true` without writing. Its two branches of a transfer charge and credit nobody while still writing `senderBalance = 0` (1089) and `receiverBalance = 0` (1136), so the System's two views of its own balance disagree.

`getBalance` returns one `int` and lets the caller read `-1` (984, no row), `-2` (1005, the read threw) and `999999999` (982, System) as meanings, and all three are values a stored balance can also take, since `balances.balance` is a signed `int(10)` with no check constraint. [`Balance`](src/types.rs) keeps the four apart at the store's edge and `Balance::pin_sentinel` gives the pin's integer back.

The holes above, and the rest of what the port found in the money server, are described in [docs/found/Q38a.md](../../docs/found/Q38a.md), and AGENTS.md §1 gives each of them its own file under [docs/tranquillity-bugs/](../../docs/tranquillity-bugs/) with the behaviour Ferroan keeps and why.

## Bounds

Every width and count the pin does not bound has its own file under [docs/limits/](../../docs/limits/) and reports through `ferroan_diag` before it refuses: `money.uuid-chars` (36 characters), `money.common-name-chars` (128), `money.text-chars` (255), `money.avatar-chars` (50), `money.simip-chars` (64), `money.trans-page-rows` (4,096 rows) and `money.migrate-rows` (100,000 rows). See [docs/LIMITS.md](../../docs/LIMITS.md).

The widths are the pin's own column widths, read off the four `CREATE TABLE` statements at 312–405, and counted in characters because every one of these tables is `DEFAULT CHARSET=utf8`. The pin binds whatever string it is given and lets MySQL's `sql_mode` decide, which under the default `STRICT_TRANS_TABLES` makes an over-length value an error the manager does not catch. `money.migrate-rows` covers the five places that size a `string[,]` from a `SELECT COUNT(*)` and then read every cell of every row — the allocations at 427, 537, 709, 821 and 1196, the last of them the sales rebuild — so the database decides how much one `Initialise` materialises; Ferroan streams the same rows and refuses the row that would pass the count. `money.trans-page-rows` covers the other unbounded count, `FetchTransaction(string, int, int, uint, uint)`, which loops `for (int i = 0; i < retNum; i++)` at 1532 and keeps every row it reads; both of its callers, `MoneyDBService` 443 and 450, pass a literal `1`.

## Credentials

`userinfo.pass` holds a password hash. Nothing in this crate logs a value, and a refusal names a column and its width rather than what was in it. The pin does not manage that: `Initialise` 78 puts the whole connection string — password included — into the exception it throws when the connection fails, and the outer `catch` 83–86 throws it again as a new exception rather than logging it. What the pin does log is the failure to check or create the tables, at 287.

## Tests

`src/tests.rs` needs no database and pins the four `CREATE TABLE` texts byte for byte, every version step's `ALTER`, the revision parse, the width bounds and the record types.

`src/mysql_tests.rs` needs a server, and returns without asserting when either `FERROAN_MYSQL_URL` or `FERROAN_MONEY_MYSQL_CROSS=1` is missing, so a plain `cargo test` stays green and says what it did not run. The acknowledgement is not ceremony: `MoneyStore::open` runs `initialise`, which `CREATE`s the four tables where they are missing and `ALTER`s them where they are older, and two of the methods the tests then exercise are table-wide by the pin's design — `SetTransExpired` 1404 and `deleteTotalSalesTable` 1222 — over names another store could equally be using. The database must also be one the store has not created before, because the revision fields are measured on a fresh install. The tests own three fixed id families and delete exactly those rows, with no `DROP`, no `TRUNCATE` and no statement without a `WHERE` on one of the three user prefixes; `the_owned_families_are_uuids_of_thirty_six_characters` needs no server and asserts that every prefix makes a thirty-six-character UUID and that no prefix is inside another in either direction. `two_concurrent_withdrawals_from_one_balance_cannot_make_money` is the case the item's brief asks for; it measures Ferroan's own statement, which carries the sufficiency clause the pin's does not.

Two further tests in the same file are the Rust half of `cargo xtask money cross` (Q38a), which meets them with the pinned `MySQLMoneyManager` driven by `tools/money-store-oracle`. They gate on a third variable, `FERROAN_MONEY_ORACLE_CROSS=1`, as well as the two above, and take their fixture directory from `FERROAN_MONEY_FIXTURE_DIR`, so a full-suite run that sets only the first two skips them with a printed reason and stays green. `the_store_writes_the_family_the_oracle_reads` deletes its family, writes the store's rows, and records them in `fixtures/money-store/ferroan-rows.txt`: comparing with the committed file and failing on a difference when one is there, writing it when one is not, and rewriting it under `FERROAN_MONEY_FIXTURE_WRITE=1`. It leaves the rows in place, because the oracle reads them next. `the_store_reads_what_the_oracle_wrote` reads the family the oracle recorded in `fixtures/money-store/oracle-rows.txt` back through `get_balance`, `fetch_transaction` and `fetch_user_info` and compares every row with that recording. It is the one test that deletes nothing: taking the rows away would take away the subject the next run compares with, and the container `cargo xtask money cross` starts for the chain is fresh. Neither recording carries `userinfo.pass`, a password hash; both omit the column and say so in their own header, and the read test fetches the whole row and compares and prints nothing of that column.
