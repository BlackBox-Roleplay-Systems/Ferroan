# `email.throttle-keys`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `email.throttle-keys` | 4,096 owner, prim-address, or SMTP-address keys | `crates/ferroan-region/src/email.rs` | hard | no | Each throttle map grows with every new owner or address. When a map is full, a new key first drops rows whose last use is more than 3,600 seconds old, the cutoff `GetNextEmail` uses. Ferroan refuses the key only when the map is still full, and reports that refusal. |
