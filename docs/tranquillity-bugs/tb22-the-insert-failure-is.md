# TB22

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB22 | 21 Nov 2026, FSAssets probe | `Source/OpenSim.Data.MySQL/MySQLFSAssetData.cs` `Store` (`f67db54399`; unchanged at Pin5 `c70fee205f`) | The insert's failure is only logged (`ExecuteNonQuery`'s result is ignored), so the service answers the asset's id as stored. Measured on MariaDB 11.8: a name or description with a four-byte character (an emoji) fails with `Incorrect string value` on the `utf8` table in strict mode, and a paused database fails after 30 s. The file is written and the row never is; every later read is a 404. PostgreSQL has no name columns and answers the zero UUID for an unreachable database. The same class of fault as TB20, in FSAssets | `#481`, merge `7296e52eca` on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | `cargo xtask asset fsassets-cross` at Pin7; no TB22 line since Pin6 |
