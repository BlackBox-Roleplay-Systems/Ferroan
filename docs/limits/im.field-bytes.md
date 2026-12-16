# `im.field-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `im.field-bytes` | 4,096 bytes | `crates/ferroan-region/src/instant_message.rs` | hard | no | Each other inbound XML-RPC scalar (identifiers, dialog, offline, positions, estate, timestamp, group flag, message key) is not capped. Ferroan refuses a longer value. |
