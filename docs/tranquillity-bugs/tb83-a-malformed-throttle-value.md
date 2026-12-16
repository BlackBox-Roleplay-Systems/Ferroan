# TB83

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB83 | 24 Nov 2026, Q43 review | `Source/OpenSim.Region.ClientStack.LindenUDP/TokenBucket.cs` (lines 141, 200 and 227) and `LLUDPClient.cs` `SetThrottles` (370–458) (`c401bceecd`) | A malformed throttle value from one viewer can stop queued traffic for every agent in the region | Nobody | Ferroan leaves the rates unchanged (D68). The oracle records the C# result and the Rust test checks that Ferroan keeps the rates. The live compare sends well-formed throttles, so the report allow-list stays empty | Not filed yet |
