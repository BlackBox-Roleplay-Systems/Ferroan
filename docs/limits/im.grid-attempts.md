# `im.grid-attempts`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `im.grid-attempts` | 16 region tries | `crates/ferroan-region/src/instant_message.rs` | hard | no | `SendGridInstantMessageViaXMLRPCAsync` recurses with no cap. Ferroan stops after 16 tries and then runs the undeliverable path. A static presence list stops on the repeated region before this cap. |
