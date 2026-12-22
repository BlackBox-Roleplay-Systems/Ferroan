# D145

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D145 | Bans stored while `DenyAnonymous` is set | `load_estate` returns every `estateban` row, and the next `write_estate` writes those rows. It does not drop them. | Pin8 `AddBan` calls `IsBanned(id, 32)`. `LoadBanList` runs before the manager and access lists load, so with `DenyAnonymous` set every stored ban is dropped except a ban on the estate owner, and the next save deletes the rest (TB213). That data loss is not reproduced. `AddBan`'s duplicate drop and its 500 cap belong to the region-side estate load, not this writer. Recorded by Q227. |
