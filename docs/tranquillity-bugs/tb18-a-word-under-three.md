# TB18

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB18 | 19 Nov 2026, Q24 | SQLite and PostgreSQL `GetUsers` | A word under three characters made the next word skip the length check | `#466`, on `develop` `e28703a307` | `1d7abb8337` (Pin6) | `account/search.rs` already drops every short word |
