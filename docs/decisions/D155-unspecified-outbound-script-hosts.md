# D155

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D155 | Unspecified outbound script hosts | Ferroan refuses `0.0.0.0`, `0` and `[::]` in `check_allowed` before a request is sent. The pin allows them up front (TB246) and fails later, when the connect resolver throws. | `System.Uri` rewrites `http://0/` to host `0.0.0.0`. `Dns.GetHostAddresses` throws `ArgumentException` for `0.0.0.0` and `::` on .NET 10.0.14, and `OutboundUrlFilter.CheckAllowed` catches that and returns true (`OutboundUrlFilter.cs` 441–448 at Pin9 `41f18f983b`). The connect callback then throws. Refusing the unspecified address up front does not change a request a script can complete. Recorded by Q333 on 2 December 2026. |
