# TB92

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB92 | 25 Nov 2026, Q49 | `Source/OpenSim.Framework/ChildAgentDataUpdate.cs` `AgentData.Unpack` (lines 740–749) and `Source/OpenSim.Region.Framework/Scenes/Animation/AnimationSet.cs` `FromArray` (lines 240–250) (`c401bceecd`) | An `animations` array with an entry that is not a map leaves a null at the end of `Anims`, and `CopyFrom` then throws on its `SequenceNum`, so that `UpdateAgent` fails | Nobody identified: C# senders write maps only | Ferroan skips entries that are not maps and applies the rest (D77). No fixture | Not filed yet |
