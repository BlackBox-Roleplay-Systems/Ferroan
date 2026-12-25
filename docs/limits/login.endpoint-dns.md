# `login.endpoint-dns`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `login.endpoint-dns` | 2 seconds | `crates/ferroan-services/src/login/endpoint.rs` | hard | no | `Util.getEndPoint` (`Util.cs` 1835–1883 at Pin10) calls `Dns.GetHostEntry` with no timeout, and the login thread blocks on it, so a grid whose region registers a name its resolver does not answer holds every login for as long as the resolver takes. Ferroan gives one lookup 2 seconds, the region's neighbour resolution (`region.neighbour-dns`) and no more, answers the pin's null when the wait runs out and reports here, and does not remember the name — the pin's own catch at 1855–1862 answers null on a resolver exception and remembers nothing, so both ask again on the next read. |
