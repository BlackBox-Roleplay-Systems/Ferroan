# `money.trans-page-rows`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `money.trans-page-rows` | 4,096 rows | `crates/ferroan-money/src/transactions.rs` (`fetch_transactions`) | hard | no | No matching cap. `FetchTransaction(string, int, int, uint, uint)` at `MySQLMoneyManager.cs` 1515-1579 runs `LIMIT ?,?` with the caller's own `retNum`, then loops `for (int i = 0; i < retNum; i++)` (1532) appending every row it reads to a `List<TransactionData>`, so the caller decides how much one call materialises. Its only caller in the pin, `MoneyDBService.cs` 443, passes 1. Ferroan refuses a page over 4,096 rows before the statement runs, under this id; the readout's observed value is the requested count. The bound is on rows returned, not rows read, so it does not change what a page holds. |
