# TB213

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB213 | 26 Nov 2026, Q227 | `EstateSettings.cs` `IsBanned` (399–431) and `AddBan` (435–441) at `c401bceecd` | `AddBan` calls `IsBanned(id, 32)`. `LoadBanList` runs before `estate_managers` and `estate_users` load (`SQLiteEstateData.cs` 154–157, `MySQLEstateData.cs` 184–186, `PGSQLEstateData.cs` 166–169), so those lists are empty. `IsEstateManagerOrOwner` is then true only for the estate owner. With `DenyAnonymous` set, `(32 & 4) == 0` makes `IsBanned` true for every other id, and `AddBan` drops that ban. The comment says the call ignores age-based bans. The next `Save` writes the bans that remain. All three backends. | No viewer depends on the stored bans disappearing. | Return every `estateban` row and write those rows on the next save (D145). | Not filed yet |
