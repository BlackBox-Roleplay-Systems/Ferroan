# `script.listen-text-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.listen-text-bytes` | 1,024 UTF-8 bytes per delivered speaker name and message | `crates/ferroan-scripting/src/listens.rs` | hard | no | The pin's `PostListenEvent` copies the speaker name and message as the scene holds them, with no cap (`PhloxListenManager.cs` 751–778), and delivery makes a fresh owned copy of each for every matching registration. The wired source cuts object chat to `script.chat-bytes` before a listener hears it. Ferroan checks the delivered name and message once, before the copies, and drops a longer line with a readout. This is not a .NET refusal. The readout's observed value is the bytes of the longer argument. |
