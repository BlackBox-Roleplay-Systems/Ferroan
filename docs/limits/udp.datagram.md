# `udp.datagram`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `udp.datagram` | 4096 bytes | `crates/ferroan-protocol/src/packet.rs`, `crates/ferroan-client/src/circuit.rs`, `crates/ferroan-client/src/task_batch.rs` | hard | no | libopenmetaverse's `UDPPacketBuffer.BUFFER_SIZE` is 4096 bytes. On send, Pin8's conservative zero-encoder room check can throw and discard the rest of the callback (TB123). Ferroan checks the finished coded datagram, reports and drops an oversized part, and continues the drain (D93). On receive, a 4097-byte buffer detects datagrams over the limit. |
