# `email.message-chars`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `email.message-chars` | 4,096 UTF-16 code units by default, the configured size when that size is from 256 through 1,000,000 | `crates/ferroan-region/src/email.rs` | hard | `[SMTP] email_max_size` | `subject.Length + body.Length` over `email_max_size` returns after the owner throttle. A configured size outside 256..1000000 becomes 4,096. Ferroan reports the active cap. |
