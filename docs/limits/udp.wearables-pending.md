# `udp.wearables-pending`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `udp.wearables-pending` | 8 pending wearable replies per circuit | `crates/ferroan-client/src/circuit.rs` | hard | no | `Client_OnRequestWearables` starts one task per request and does not cap them. Ferroan drops the newest request past 8. Each accepted request still waits four seconds. |
