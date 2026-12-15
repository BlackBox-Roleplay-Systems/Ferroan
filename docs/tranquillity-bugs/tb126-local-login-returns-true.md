# TB126

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB126 | 25 Nov 2026, Q26d | `Source/OpenSim.Services.PresenceService/PresenceService.cs` LoginAgent (Pin8 `c401bceecd`) | Local login returns true and caches the new session when the provider returns false from Store. A MySQL deadlock, lock timeout or read-only server can produce this result because MySQLFramework turns a statement error into false. The PostgreSQL oracle observes true with zero inserted rows under an insert rule. | No identified viewer or peer needs a successful login for a session the provider refused to store. | Return false and cache the new session only after the provider stores it (D95). The HTTP login form still returns Failure. | Not filed yet |
