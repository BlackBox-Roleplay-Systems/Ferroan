# D70

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D70 | A leaving avatar is not killed on its own viewer | At `c401bceecd`, `RemoveClient` also sends the leaving viewer `KillObject` for its own avatar, after its `LogoutReply` (TB87). The viewer has logged out and reads nothing more. Ferroan kills the avatar on every remaining viewer only. The `avatars` live compare lists the extra C# kill as a known difference | Recorded by Q48 |
