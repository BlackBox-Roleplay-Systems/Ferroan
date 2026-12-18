# `region.neighbour-dns`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.neighbour-dns` | 2 seconds | `crates/ferroan-region/src/grid.rs` | hard | no | `Dns.GetHostEntry` has no timeout. `Util.getEndPoint` caches a result for 300 seconds. Ferroan looks up a neighbour name for at most 2 seconds, prefers an IPv4 answer, and refuses when that wait runs out. A lookup error is logged and the endpoint stays unspecified. A literal `0.0.0.0` is not used. |
