# TB76

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB76 | 24 Nov 2026, QR24 | `Source/OpenSim.Data.MySQL/MySQLFSAssetData.cs` `Import` (465–470) and `Source/OpenSim.Data.PGSQL/PGSQLFSAssetData.cs` `Import` (309–314) (`c401bceecd`) | When `count` is -1 the query has no start, so the import reads from the first row | Nobody. An import of the whole table does not need to ignore the requested start | Ferroan skips `start` rows in id order and then reads the rest (D61) | Not filed yet |
