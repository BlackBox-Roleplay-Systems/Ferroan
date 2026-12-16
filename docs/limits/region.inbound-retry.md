# `region.inbound-retry`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.inbound-retry` | 64 waiting posts per circuit | `crates/ferroan-client/src/circuit.rs` | hard | no | C# handles `AgentAnimation` on the `packetInbox` thread and does not drop one while the region runs. Ferroan keeps each refused post, oldest first, and posts it again on the next animation packet, the next motion flush and each maintenance pass. 64 is one viewer's burst of starts and stops while `region.scene-inbound` stays full; the circuit inbox holds 128 datagrams of every kind. The next post is dropped and this limit reports. Posts already queued stay, so an earlier start is not replaced by a later stop that does not fit. |
