# `money.common-name-chars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `money.common-name-chars` | 128 characters | `crates/ferroan-money/src/limits.rs` (`check_width`), `crates/ferroan-money/src/transactions.rs` (`add_transaction`) | hard | no | No matching cap. `transactions.commonName` is `varchar(128)`, added by `UpdateTransactionsTable5` at `MySQLMoneyManager.cs` 680-684, and `addTransaction` 1345-1383 binds `transaction.CommonName` whatever length it holds, leaving the width to `sql_mode` as `money.uuid-chars` records there. The count is characters: the table is `DEFAULT CHARSET=utf8`. Ferroan refuses the insert before it runs, under this id, and the readout names the column rather than the value. |
