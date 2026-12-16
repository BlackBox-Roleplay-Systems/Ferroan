# TB104

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB104 | 25 Nov 2026, Q26c | `Source/OpenSim.Data.MySQL/MySQLPresenceData.cs` and `MySQLGenericTableHandler.cs` (Pin8 `c401bceecd`) | On MySQL 8.4, re-storing a fetched session after ReportAgent returns false with Robust's en-US culture and the oracle's invariant culture. The same operation succeeds with sv-SE. Removing just the fetched LastSeen field lets the write succeed. | No known viewer or server relies on this refusal. | Q26c2 stores the fetched timestamp unchanged. The MySQL two-way cross-read checks both results (D84). | Not filed yet |
