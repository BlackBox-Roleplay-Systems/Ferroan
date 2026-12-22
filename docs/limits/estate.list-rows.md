# `estate.list-rows`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `estate.list-rows` | 4096 rows per list, including the regions mapped to one estate | `crates/ferroan-scene/src/estate_store.rs`, and the Robust estate service in `crates/ferroan-services/src/estate/store.rs` and `model.rs` (ids per form list, bans per form, rows per read) | hard | no | Pin8's store read has no row cap. `AddBan` keeps 500 bans, and that cap belongs to the region-side estate load, not this writer. Ferroan refuses a longer list on load (`LIMIT` one past the cap) and on write, and does not truncate. |
