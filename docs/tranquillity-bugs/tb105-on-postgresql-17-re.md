# TB105

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB105 | 25 Nov 2026, Q26c | `Source/OpenSim.Data.PGSQL/PGSQLPresenceData.cs`, `PGSQLGenericTableHandler.cs` and `PGSQLManager.cs` (Pin8 `c401bceecd`) | On PostgreSQL 17, re-storing any fetched Presence row throws `InvalidCastException`. Get returns LastSeen as a string, including an empty string for SQL NULL. Store casts that string to DateTime. Omitting LastSeen lets a reported row be stored again. | No known viewer or server relies on this exception. | Q26c3 re-stores SQL NULL or the full reported timestamp. The PostgreSQL cross-read checks both Rust results alongside the two Pin8 re-store exceptions (D84). | Not filed yet |
