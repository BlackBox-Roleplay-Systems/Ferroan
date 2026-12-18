# `script.listen-filter-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.listen-filter-bytes` | 1,024 UTF-8 bytes per registration filter argument | `crates/ferroan-scripting/src/listens.rs` | hard | no | The pin's `Add` caps no name or message filter; it keeps the script's strings as they are (`PhloxListenManager.cs` 231–308). The text a filter matches on this row — the outbound object chat — is cut to `script.chat-bytes` (Phlox `CapChatBytes`, `LSLSystemAPI.cs` 1532–1581), so a longer filter can never match it; region chat is a later row (Q365). Ferroan refuses a longer filter with -1, like a full cap, before the comparison and the copy. This is not a .NET refusal. The readout's observed value is the bytes that would have been stored. |
