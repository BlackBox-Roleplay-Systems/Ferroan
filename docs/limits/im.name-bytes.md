# `im.name-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `im.name-bytes` | 1,024 bytes | `crates/ferroan-region/src/instant_message.rs` | hard | no | `fromAgentName` is not capped. Ferroan refuses a longer name. |
