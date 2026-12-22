# `script.perms-says`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.perms-says` | 64 says | `crates/ferroan-scripting/src/executor.rs` | hard | no | Says one permission session's observation log keeps (P4.12). Pin10 caps no say count; its chat throttle is time and its says reach the scene. The log is a Ferroan observation, so a say past the cap is dropped and the readout reports the count. Each kept say's text is cut to `script.chat-bytes`, as the pin cuts chat; each cut reports on `script.chat-bytes` with the say's original length, once at the readout that carries it. |
