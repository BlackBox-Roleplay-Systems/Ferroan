# `remote-admin.url-fetch-timeout`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `remote-admin.url-fetch-timeout` | 100 seconds | `crates/ferroan-region/src/admin_fetch.rs` | hard | no | Partial. The pin's legacy client carries `Timeout = 100,000` ms (`WebUtil.cs` 344, passed at 404), but `OpenHttpStream` (402-420) sends with `HttpCompletionOption.ResponseHeadersRead`, so the timeout bounds the request only up to the response headers; the body read the terrain loaders make afterwards has no deadline at all, and a slow-drip server holds the admin request forever. Ferroan puts the pin's own 100 seconds over the whole fetch and read, so the deadline the pin gives the headers becomes the deadline the port gives the fetch. The readout's observed value is the elapsed milliseconds, the convention `regex.match-timeout` uses. |
