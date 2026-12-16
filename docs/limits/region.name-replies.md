# `region.name-replies`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.name-replies` | 1,024 waiting task packets per circuit | `crates/ferroan-client/src/circuit.rs`, `crates/ferroan-client/src/names.rs` | hard | no | `SendNameReply` queues one `UUIDNameReply` per id on the task outbox, which has no bound. Ferroan drops a name reply when 1,024 task packets already wait on that circuit, or when 1,024 finished lookups wait for the circuit to take them. |
