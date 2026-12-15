# TB27

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB27 | 21 Nov 2026, Q22a | `Source/OpenSim.Data.MySQL/MySQLXAssetData.cs` `StoreAsset` (`c70fee205f`) | The method begins a transaction and never sets `cmd.Transaction`. `ExistsData` says the transaction is still unused. MySqlConnector 2.6.2 then throws `The transaction associated with this command is not the connection's active transaction`, the catch logs and rolls back, and the method returns. A following `GetAsset` of that id is null. Seen with the plugin logger attached, against MySQL 8.4: the metadata error is logged and the row is absent. PostgreSQL `StoreAsset` enlists, and the same put is readable | `#475`, merge `cbb27dbed2` on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | `cargo xtask asset xasset-cross` at Pin7; no TB27 line since Pin6 |
