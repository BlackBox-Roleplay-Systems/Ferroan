# `region.dispatch`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.dispatch` | 122 in-flight CreateAgent requests and circuit generations combined | `crates/ferroan-region/src/simulation.rs` | hard | no | No matching C# cap. The slot covers verification through logout and bounds the dispatch tasks within the existing redaction capacity. Children count toward the 122. A maximum of 61 child places leaves 61 slots reserved for roots, including queued logins. A full dispatcher answers “Region is busy completing a login or logout”. |
