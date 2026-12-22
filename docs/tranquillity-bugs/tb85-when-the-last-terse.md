# TB85

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB85 | 25 Nov 2026, Q46b | `Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` `ProcessEntityUpdates` terse packets (lines 5605–5669) (`c401bceecd`) | When the last terse block of a batch ends at or past `MAXPAYLOAD` (1200 bytes), it stays in the packet but the block count does not include it, so the viewer never reads that update. With 63-byte avatar blocks that is the nineteenth block of one batch, which needs a task budget above about 1,200 bytes, about 40 KB/s of task throttle | Nobody | Ferroan starts a new packet for that block, as it does for any earlier block that would cross the limit (D69). The live walk sends one block per batch, so the report allow-list stays empty | Not filed yet |
