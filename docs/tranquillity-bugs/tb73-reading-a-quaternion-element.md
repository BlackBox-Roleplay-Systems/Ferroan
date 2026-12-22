# TB73

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB73 | 24 Nov 2026, Q58 | `Source/OpenSim.Framework/Util.cs` `ReadQuaternion` (3854–3881) (`c401bceecd`) | Reading a quaternion element that contains an unexpected child or bare text never finishes. A crossing or an object archive that contains one holds that read | Nobody. A viewer does not need the read to hang | Ferroan skips that child and continues (D57). That input is not sent to the oracle | Not filed yet |
