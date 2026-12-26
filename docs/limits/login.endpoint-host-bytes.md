# `login.endpoint-host-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `login.endpoint-host-bytes` | 253 bytes | `crates/ferroan-services/src/login/endpoint.rs` | hard | no | The host name is the grid database's `serverIP` cell, read by the `ExternalEndPoint` getter (`IGridService.cs` 473–476 at Pin10) and handed to `Util.getEndPoint` (`Util.cs` 1835–1883), which remembers the name as its cache key at any length — a cell holding a megabyte of text is retained for 300 seconds and keyed in a dictionary. Ferroan keeps a name only as long as a DNS resolver could answer one, 253 bytes, answers the pin's null past that and reports here, and asks the resolver nothing. |
