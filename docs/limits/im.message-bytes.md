# `im.message-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `im.message-bytes` | 65,536 bytes | `crates/ferroan-region/src/instant_message.rs` | hard | no | `MessageTransferModule` does not cap `message`. Ferroan refuses a larger send or inbound body before delivery. The script row's 1023-byte cut is not this cap. |
