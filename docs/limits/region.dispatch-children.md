# `region.dispatch-children`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.dispatch-children` | 61 child places | `crates/ferroan-region/src/simulation.rs` | hard | no | Pin8 counts roots only. Child requests and circuit generations hold a place through cleanup or promotion. A departing root reserves a child place before starting a transfer. A full child share refuses the request with the dispatch busy reason. |
