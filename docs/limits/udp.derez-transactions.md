# `udp.derez-transactions`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `udp.derez-transactions` | 8 pending multi-packet `DeRezObject` transactions per circuit | `crates/ferroan-client/src/circuit.rs` | hard | no | Pin8 `HandlerDeRezObject` keeps every unfinished `TransactionID` for the life of the circuit (`LLClientView.cs` 9218–9276). Ferroan refuses a new transaction at 8. A transaction already in the map still takes its remaining packets, and a repeated `PacketNumber` is ignored. `PacketCount` of 0 or 1 never enters the map. |
