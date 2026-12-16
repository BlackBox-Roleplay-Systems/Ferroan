# TB87

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB87 | 25 Nov 2026, Q48 | `Source/OpenSim.Region.Framework/Scenes/Scene.cs` `RemoveClient` (lines 3983–3992) (`c401bceecd`) | A root that leaves is killed with `ForEachClient`, and the leaving client is still in the client manager until the `finally` block removes it (line 4014), so the region also sends the leaving viewer `KillObject` for its own avatar after its `LogoutReply`. The Q48 recording of the `avatars` capture had that kill on the leaving circuit 42 ms after the reply; it races the bot closing its circuit, and none of the four Q47 recordings with the walk has it | Nobody: the viewer has logged out | Ferroan's leaving circuit has ended when the frame removes the presence, so only the remaining viewers get the kill (D70). `cargo xtask live run avatars grid --region ferroan` lists it as a known difference | Not filed yet |
