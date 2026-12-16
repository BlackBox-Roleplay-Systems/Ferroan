# `otlp.dns`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `otlp.dns` | 2 seconds | `crates/ferroan-log/src/otlp.rs` | hard | no | There is no OTLP export in C#. `[Monitoring] OtlpEndpoint` is an http URL. A literal address is used as written. A host name is looked up for at most 2 seconds on one shared resolver thread. A lookup that does not finish is refused and startup reports that the endpoint timed out. The caller returns then. The resolver slot stays held until that lookup returns. |
