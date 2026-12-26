# `remote-admin.url-fetch-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `remote-admin.url-fetch-bytes` | 262,144,000 bytes | `crates/ferroan-region/src/admin_fetch.rs` | hard | no | No enforced cap. The pin declares 262,144,000 as `HttpClient.MaxResponseContentBufferSize` (`WebUtil.cs` 344-345 at Pin10), but that figure bounds only `HttpClient`'s buffered reads, and `OpenHttpStream` (402-420) answers a `BufferedStream` over the response stream that the terrain loaders then read and decode unbounded — a server may send any length. Ferroan charges the fetched bytes against this bound, the pin's own declared figure, reading one chunk past it before the refusal (`read_limited`'s shape in `remote_asset.rs`), so the bound is enforced where the pin only declares it. The value is not configurable: the pin's figure is a constant too. |
