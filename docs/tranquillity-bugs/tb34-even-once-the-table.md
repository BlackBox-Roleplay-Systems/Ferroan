# TB34

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB34 | 21 Nov 2026, TB21 fix (manager) | `Source/OpenSim.Data.PGSQL/Resources/MuteListStore.migrations` version 1 and `Source/OpenSim.Data.PGSQL/PGSQLMuteListData.cs` (`c70fee205f`) | Even once the table exists (TB21), a mute cannot be stored: the migration names the column `"MuteId"` while `MuteData` and `Delete` use `"MuteID"`, so an insert fails with `column "MuteID" of relation "mutelist" does not exist`. The primary key is on `"AgentID"` alone, so an agent could keep only one mute. MySQL uses a plain key and a unique key on (`AgentID`, `MuteID`, `MuteName`) | `#474`, merge `a432a83683` on `develop` | `1d7abb8337` (Pin6, `dev-build`); `1052cbae82` (Pin7, `develop`) | `fixtures/db/postgres` `MuteListStore` version 2, from `schema servers` at Pin7 |
