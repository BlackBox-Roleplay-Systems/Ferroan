# `email.address-chars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `email.address-chars` | 320 UTF-16 code units | `crates/ferroan-region/src/email.rs` | hard | no | `SendEmail` trims the address and returns when the length is over 320, before the owner throttle. Ferroan reports that refusal. The check is the trimmed string's UTF-16 length. |
