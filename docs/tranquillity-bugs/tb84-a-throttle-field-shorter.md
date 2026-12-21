# TB84

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB84 | 24 Nov 2026, Q43 review | `Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs` `SetThrottles` (lines 391–397), through libopenmetaverse `Utils.BytesToFloat` (`OpenMetaverse.Types/UtilsConversions.cs` 1075–1097 at `a3596616c1`) (`c401bceecd`) | A throttle field shorter than seven floats is read past its end, so the rates come from memory outside the packet. The result is undefined; the oracle usually sees the floor rates | Nobody. A viewer sends seven floats | Ferroan ignores a short throttle field and keeps the rates (D68). The oracle records the usual C# result and the Rust test checks that Ferroan keeps the rates. The live compare sends seven floats, so the report allow-list stays empty | Not filed yet |
