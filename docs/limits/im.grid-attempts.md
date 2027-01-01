# `im.grid-attempts`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `im.grid-attempts` | 16 region tries | `crates/ferroan-region/src/instant_message.rs` and `crates/ferroan-region/src/grid_send.rs` | hard | no | `SendGridInstantMessageViaXMLRPCAsync` recurses with no cap. Ferroan stops after 16 tries and then runs the undeliverable path. A static presence list stops on the repeated region before this cap. Q944 added the second emitter: `grid_send.rs` is the transport for the same recursion — the decision core runs it over snapshots and the route runs it over the presence and grid services — and it reads `GRID_ATTEMPT_CAP` rather than choosing a figure of its own, so one loop has one bound and one readout. |
