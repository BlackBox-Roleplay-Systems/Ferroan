# `script.instant-message-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.instant-message-bytes` | 1,023 bytes | `crates/ferroan-scene/src/instant_message.rs` | hard | no | Phlox `MaxInstantMessageBytes` (1713) and `CapInstantMessage` (1723), through `CapUtf8Bytes` (1573-1582), at Pin10: `llInstantMessage`'s message is cut to this many UTF-8 bytes, and a multibyte character the cut would split is dropped whole rather than replaced, as the llInstantMessage page the pin's comment cites says. An empty message stays empty and is still sent. The readout is a truncate carrying the message's own byte count; the pin cuts silently. This is not `script.chat-bytes`, which is the 1,024-byte object-say cut: the same `CapUtf8Bytes` helper at a different cap, on a different call. |
