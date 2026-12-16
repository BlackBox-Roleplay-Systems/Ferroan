# `groups.max-bans`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `groups.max-bans` | 500 bans per group | `crates/ferroan-services/src/groups/service.rs` | soft | no | `GroupsService.MaxBans` (Pin10 `7dbaf74dd6`, `GroupsService.cs` 1266) is the most bans a group keeps, "as SL's ban list does", and `BanAgents` enforces it at 1303: past the cap the loop stops adding and answers whatever it stored, with the reason "The group's ban list is full" the `BAN` handler discards. Ferroan keeps that behaviour — the cap never refuses a whole request — and reports the hit under this id, the observed value being the count the list would have reached. The cap counts the group's stored ban rows, so a list another writer filled to 500 refuses every addition. |
