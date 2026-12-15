# TB14

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB14 | 20 Nov 2026, Q12 | managed-stats registrar | `GET /ManagedStats/` was a 404 because the stored path had a trailing slash | `#456`, on `develop` `e28703a307` | `1d7abb8337` (Pin6) | Status fixtures. Ferroan already served that path at Pin5 |
