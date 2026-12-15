# TB12

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB12 | 19 Nov 2026, Q24 | SQLite `GetUsersWhere` | The method returned null, so an id list found nobody | `#439`, on `develop` `e28703a307` | `1d7abb8337` (Pin6) | No new schema. Ferroan already returns the rows at Pin5 |
