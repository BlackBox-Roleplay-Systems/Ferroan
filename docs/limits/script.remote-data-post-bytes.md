# `script.remote-data-post-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.remote-data-post-bytes` | 64-byte keys, 8,192-byte data | `crates/ferroan-scripting/src/thread.rs`, `crates/ferroan-scripting/src/events.rs` | hard | no | The pin's pump posts a `remote_data` event's channel, message id and data with no cap (`XmlRequest.cs` 55-112, `LSLSystemAPI.cs` 15502-15503). Ferroan refuses a longer one in `post_remote_data` before the command queues: the channel and the message id under the scene-call key cap's number (`script.scene-key-bytes`, 64 — a UUID with room), the data under the XML-RPC module's own member-value cap (`xmlrpc.value-bytes`, 8,192). The readout's observed value is the byte length that would have been copied; a post of a kind the pin never posts is a caller fault the same gate refuses before any copy, without a readout, the shape the not-held refusal takes. |
