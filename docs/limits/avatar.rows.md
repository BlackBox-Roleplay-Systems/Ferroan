# `avatar.rows`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `avatar.rows` | 4,096 stored rows per principal read or fields per service write or wearable type slots per appearance | `crates/ferroan-services/src/avatar/store.rs`, `crates/ferroan-services/src/avatar/service.rs` (`check_fields`), `crates/ferroan-services/src/avatar/appearance.rs` | hard | no | Pin8 reads all rows. Ferroan refuses an oversized read or write. Reset can still remove all rows. HTTP field and list limits apply before the service receives a write. |
