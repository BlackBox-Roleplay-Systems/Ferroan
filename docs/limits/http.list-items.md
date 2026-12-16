# `http.list-items`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `http.list-items` | 4096 except for `/presence` field `uuids[]` (see `presence.agent-ids`) | `crates/ferroan-http/src/query.rs` | hard | no | A `[]` list is not capped. |
