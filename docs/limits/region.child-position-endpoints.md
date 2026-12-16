# `region.child-position-endpoints`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.child-position-endpoints` | 4,096 active agent/destination PUTs and failed simulators combined per connector | `crates/ferroan-region/src/simulation_client/child.rs` | hard | no | Pin8 coalesces pending positions per agent URL and suppresses failed simulators for 120 seconds. At capacity, Ferroan refuses a new endpoint. |
