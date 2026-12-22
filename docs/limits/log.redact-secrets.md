# `log.redact-secrets`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `log.redact-secrets` | 488 secrets | `crates/ferroan-log/src/redact.rs` | hard | no | No matching cap. Each login holds its session id, secure session id, circuit code and seed path until that session's lease drops. A full region is 40 ordinary roots plus 21 staff and god bypass roots, and a same-agent replacement can overlap the old lease, so 122 sessions hold 488 secrets. A distinct secret past 488 is not stored. This count does not bound the bytes of a log line. |
