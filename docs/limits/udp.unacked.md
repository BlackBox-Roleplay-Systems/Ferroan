# `udp.unacked`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `udp.unacked` | 256 packets | `crates/ferroan-protocol/src/reliability.rs` | soft | no | C# keeps unacked packets until the client times out. Ferroan refuses a new reliable send at 256. High-water is 205 packets. |
