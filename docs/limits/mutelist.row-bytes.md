# `mutelist.row-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `mutelist.row-bytes` | 1 MiB of column text per `MuteList` read | `crates/ferroan-services/src/mutelist/store.rs` | hard | no | Same read, and so the bytes of the mute list before it is base64-encoded. A row is at most 36 + 36 + 64 + 11 + 11 + 11 characters at the pin's schema. SQLite keys its table on `AgentID` alone, so one agent holds one row there; MySQL and PostgreSQL hold many. The measurement runs in SQL, as the inventory and avatar stores do: each read carries the byte lengths of the row's six cells as one column the backend measures, every measured column is projected under a `CASE WHEN` that answers NULL once the row's own total passes the bound, so a cell past it reaches neither the driver nor a Rust `String`, and the read is refused on the measured total instead of on copied text. |
