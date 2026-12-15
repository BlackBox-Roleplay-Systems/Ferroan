# `udp.retries`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `udp.retries` | 4 by default | `crates/ferroan-protocol/src/reliability.rs` | soft | no | C# retries until inactivity, with no count. This drop is the bot policy. The server keeps `retry_limit` unset. The observed value is that packet's retry count, the total that crossed the limit. |
