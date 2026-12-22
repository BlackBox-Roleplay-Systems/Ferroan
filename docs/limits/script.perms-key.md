# `script.perms-key`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.perms-key` | 64 bytes | `crates/ferroan-scripting/src/executor.rs` | hard | no | The longest host-supplied key string one permission session holds (P4.12): the task id, the owner key and the granter key. Pin10's keys are 16-byte UUIDs and `llRequestPermissions` gates the agent through `UUID.TryParse` (`LSLSystemAPI.cs` 3325); Ferroan carries the key as a string between the host and the session, so the cap bounds it before it is copied. A longer key is refused on this id; an empty or non-printable key is a validation error, not a bound hit. |
