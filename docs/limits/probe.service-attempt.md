# `probe.service-attempt`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `probe.service-attempt` | 1 second | `xtask/src/grid_probe.rs` | hard | no | No matching per-attempt cap. The harness posts GridUser `getgriduserinfo` and Presence `getagent` through the private capture proxy. Each attempt waits at most one second, then drops that client and retries until the caller's overall deadline — 40 seconds since Q269, a window that outlasts one full 30-second transport cycle of the region's logout POST so a slowly answered logout is still observed as settled. A handler that runs returns in milliseconds. C# `BaseHttpServer` only logs `[LOGHTTP] Slow handling` when the handler itself exceeds 3000 ms, measured before `response.Send()`. |
