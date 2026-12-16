# TB30

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB30 | 21 Nov 2026, Q22a | `Source/OpenSim.Data.PGSQL/PGSQLXAssetData.cs` `Delete` (`c70fee205f`) | The id is bound as varchar (`PGSQLManager.CreateParameter` maps `string` to `NpgsqlDbType.Varchar`) against `xassetsmeta.id`, which is `uuid`. PostgreSQL raises `42883: operator does not exist: uuid = character varying`. The method does not catch it, so the caller sees the exception and the meta row stays. The data row is not deleted. MySQL `Delete` runs and returns true for a stored id, a missing id and the text `nope` | `#480`, merge `8d8f6c17cc` on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | `cargo xtask asset xasset-cross` at Pin7; no TB30 line since Pin6 |
