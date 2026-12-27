# `client.group-names`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `client.group-names` | 64 `UUIDNameBlock` entries per `UUIDGroupNameRequest` (237) | `crates/ferroan-client/src/{circuit,circuit_groups}.rs` | hard | no | The pin's handler walks the packet's block list with no bound (`LLClientView.cs` 8967-8981) and fires one group lookup per entry inline, so the only bound is the datagram's own size. Ferroan answers the whole list through one bridge that reads the groups service once per entry with a 30-second timeout, so a long list holds one of the eight `client.group-requests` bridges for a long time; past 64 entries the request is refused whole with this readout and no name reply goes out, rather than answered partway. The bound is Ferroan's under AGENTS.md section 6 and has no pin counterpart. |
