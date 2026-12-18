# `im.bucket-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `im.bucket-bytes` | 65,536 bytes | `crates/ferroan-region/src/instant_message.rs` | hard | no | `binaryBucket` is not capped. Ferroan refuses a longer decoded bucket. |
