# `udp.pending-teleports`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `udp.pending-teleports` | 256 unsent local teleport replies per viewer | `crates/ferroan-client/src/circuit.rs` | hard | no | C# queues TeleportLocal on Task. Ferroan refuses another local teleport at this bound before moving the avatar. |
