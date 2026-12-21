# `region.overlapping-logins`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.overlapping-logins` | 61 overlapping admissions across the region | `crates/ferroan-region/src/simulation.rs` | hard | no | No matching C# cap. Each slot beyond the first for an agent consumes an overlap place. When these are full, another overlap gets the busy reply. The remaining dispatch places can serve distinct agents. |
