# `presence.cache-entries`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `presence.cache-entries` | 4096 sessions with a secondary user index | `crates/ferroan-services/src/presence/service.rs` | hard | no | Pin8 expires cached entries on its minute sweep. At capacity Ferroan drops the session due to expire first and removes the user index entry if it points to that session. |
