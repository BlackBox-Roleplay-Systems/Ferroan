# `presence.null-sessions`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `presence.null-sessions` | 4096 sessions per process | `crates/ferroan-services/src/presence/mod.rs` | hard | no | Null has no cap. Ferroan refuses a new session at capacity. Replacement and removal still work. |
