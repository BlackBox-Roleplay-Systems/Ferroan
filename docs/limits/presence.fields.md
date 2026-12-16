# `presence.fields`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `presence.fields` | 64 additional fields per Presence row | `crates/ferroan-services/src/presence/mod.rs` | hard | no | Null accepts arbitrary data fields. Ferroan checks the field count before inserting or replacing a session. |
