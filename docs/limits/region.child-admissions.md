# `region.child-admissions`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.child-admissions` | 8 admission tasks for one agent | `crates/ferroan-region/src/simulation.rs` | hard | no | No matching cap. EnableChildAgents posts each neighbour with FireAndForget. One enable per 2 s gate. A child create can hang for 30 s, so several tasks overlap. Ferroan refuses another enable past 8 for that agent and does not claim. Closes already decided go out at once on a task the cap does not track. |
