# TB246

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB246 | 2 Dec 2026, Q333 | `OutboundUrlFilter.cs` `CheckAllowed` (441–448) at Pin9 `41f18f983b`. `System.Uri` and `Dns.GetHostAddresses` on .NET 10.0.14 | `CheckAllowed` allows `http://0.0.0.0/`, `http://0/` and `http://[::]/`. `Uri` rewrites `http://0/` to host `0.0.0.0`. `Dns.GetHostAddresses` throws `ArgumentException` for the unspecified address (`0.0.0.0` and `::`, including the bracketed host `[::]`). The catch returns true, so the filter does not refuse the request. The connect resolver throws the same exception, and the request fails later. Seen by calling `new Uri` and `Dns.GetHostAddresses` on those three strings. | No viewer packet. A script request to the unspecified address does not connect. | Refuse those hosts in `check_allowed` (D155). | Not filed yet |
