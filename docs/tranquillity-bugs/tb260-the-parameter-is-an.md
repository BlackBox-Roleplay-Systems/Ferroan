# TB260

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB260 | 9 Dec 2026, Q35 | Pin10 `7dbaf74dd6`, `PGSQLEstateData.cs` `GetEstatesByOwner` (520–543) | The parameter is an OpenMetaverse `UUID` (`AddWithValue("EstateOwner", ownerID)`), which Npgsql cannot write, so the call throws and `GET /estates/?owner=` answers 500 on PostgreSQL whatever the owner. The other two stores bind the id as text. Seen in `fixtures/estate-service/service-postgres.json` (`owner`, `owner upper`). | Nothing depends on the 500. | Answers 500 on PostgreSQL, as the pin does. Whether to answer the ids instead is open (docs/found/Q35.md). | Not filed yet |
