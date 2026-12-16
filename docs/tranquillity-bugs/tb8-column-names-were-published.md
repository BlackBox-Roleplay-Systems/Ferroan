# TB8

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB8 | 19 Nov 2026, simultaneous logins | SQLite and PostgreSQL generic/account/presence/GridUser stores | Column names were published before construction finished | `bc1f2d6eb3`, [PR #428](https://github.com/OpenSim-NGC/OpenSim-Tranquillity/pull/428), on `develop` | `f67db54399` (Pin4) | SQLite migration fixtures regenerated; those stores' schemas are unchanged. Pin4's RegionStore 47 (`prims.LinkNumber`, #432) is a different migration. Current Rust asset SQL uses explicit columns and has no mutable shared column-name cache. Phase 1 service/store rows carry the publication requirement |
