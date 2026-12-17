# `login.god-kill-reply-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `login.god-kill-reply-bytes` | 64 KiB | `crates/ferroan-services/src/login/god_kill.rs` | hard | no | The pin parses the reply at any size within its client's own buffer: `WebUtil.GetNewGlobalHttpClient(10000)` at `InstantMessageServiceConnector.cs` 56 builds an `HttpClient` whose `MaxResponseContentBufferSize` is `250 * 1024 * 1024` (`WebUtil.cs` 298), `GridResp.Value` is cast to a `Hashtable` (59) and read for `success` (61-64), and the caller discards that bool at `LLLoginService.cs` 1270, so no reply size changes the login. Ferroan bounds the reply at 64 KiB and reports the refusal under this id; a refusal stops the wait with nothing left running and the login proceeds exactly as the pin's does - `LoggedOut` runs (1272-1273) and `AlreadyLoggedInProblem` answers (520). The request keeps the pin's fixed 10 s timeout. [D249](../DECISIONS.md) |
