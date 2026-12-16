# `regions.fields`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `regions.fields` | 64 additional fields per row | `crates/ferroan-services/src/regions/mod.rs` | hard | no | The pinned `Store` writes every field the caller's map holds, after it removes the nine reserved keys. Ferroan checks the count of the map it was given before it builds a statement. |
