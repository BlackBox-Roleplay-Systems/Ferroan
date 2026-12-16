# TB37

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB37 | 21 Nov 2026, Q16 (#140) | `Source/OpenSim.Region.CoreModules/Avatar/Chat/ChatModule.cs` `OnChatFromClient` (lines 177-180, `c70fee205f`) | The frozen-sender check is `c.Type != StartTyping \|\| c.Type != StopTyping`, which is always true, so a frozen avatar is told "You may not talk as you are frozen." for typing start and stop as well as for chat. Nothing is delivered either way | `#488`, merge `6dc910012c` on `develop` | `1052cbae82` (Pin7) | No fixture held a freeze alert. The live chat compare no longer prints `known differences: TB37` (`xtask/src/grid_capture.rs`). Ferroan already alerted only for real chat (#149) |
