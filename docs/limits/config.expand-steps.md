# `config.expand-steps`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `config.expand-steps` | 4,096 | `crates/ferroan-config/src/expand.rs` | hard | no | Nini `ConfigSourceBase.Expand` has no iteration cap (TB251). Q396 left this cap for a substitution that stays inside the byte bound and never closes; it counts steps, not work, so `config.expand-work` now bounds what the steps cost. A value that alternates two short tokens is the one case only the step count can stop, and it is refused here. |
