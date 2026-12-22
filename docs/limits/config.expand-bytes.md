# `config.expand-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `config.expand-bytes` | 16 MiB | `crates/ferroan-config/src/expand.rs` | hard | no | Nini `ConfigSourceBase.Expand` replaces `${...}` with no size cap (TB251). Ferroan refuses before allocating a value that would grow past 16 MiB, the same cap as one INI file. A substitution that stays inside the cap keeps Nini's text. |
