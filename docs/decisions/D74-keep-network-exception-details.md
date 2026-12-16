# D74

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D74 | Keep network exception details out of teleport refusals | For a neighbour connection failure or timeout the viewer receives `Service request failed: connection failed`. Pin8 can expose an internal endpoint or runtime-specific timeout message (TB90). HTTP responses outside 2xx keep the C# status and reason phrase | Recorded by QR26 |
