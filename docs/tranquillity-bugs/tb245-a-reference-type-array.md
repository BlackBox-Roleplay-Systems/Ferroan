# TB245

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB245 | 2 Dec 2026, Q278 | `Source/OpenSim.Region.ScriptEngine.YEngine/XMRHeapTracker.cs` `HeapTrackerObject.Size` (222–237) at Pin9 `41f18f983b` | A reference-type array is measured by calling `Size` on every element, with no cycle guard. A snapshot whose `iarObjects` is an `object[]` that contains itself makes `RecvArrays` recurse until `StackOverflowException`. .NET cannot catch that, so the region process dies. The input is a script snapshot, which can arrive through a crossing or an OAR or IAR load. Seen by reading `Size`. | A script snapshot. No viewer protocol needs the process to die. | Ferroan refuses the stream as an object failure (D154). | Not filed yet |
