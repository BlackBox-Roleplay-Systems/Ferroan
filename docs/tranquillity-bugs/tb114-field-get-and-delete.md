# TB114

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB114 | 25 Nov 2026, Q26c3 | `Source/OpenSim.Data.PGSQL/PGSQLGenericTableHandler.cs` and `PGSQLManager.cs` (Pin8 `c401bceecd`) | Field Get and Delete both throw `InvalidCastException` for the exact LastSeen of an existing Presence row. `cargo xtask presence cross postgres` calls both with the reported timestamp. | The pinned Presence service selects by user, session, region or secure session. No viewer or grid-server dependency found. | Bind the supplied timestamp for exact equality (D89). | Not filed yet |
