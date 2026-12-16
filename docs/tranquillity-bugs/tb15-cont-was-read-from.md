# TB15

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB15 | 20 Nov 2026, Q12 | `StatsManager.HandleStatsRequest` | `cont` was read from `cat`, and a missing `cat` was an empty 500 | `#456`, on `develop` `e28703a307` | `1d7abb8337` (Pin6) | `fixtures/status`. Ferroan already uses `cont` |
