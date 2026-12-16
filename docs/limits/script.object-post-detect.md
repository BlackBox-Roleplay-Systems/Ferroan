# `script.object-post-detect`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.object-post-detect` | 64 records, 64-byte keys, 255-byte names | `crates/ferroan-scripting/src/thread.rs`, `crates/ferroan-scripting/src/events.rs` | hard | no | The detect records one touch or collision post carries (Q272). Pin10 caps no post: `FilteredColliders` builds one record per collider with no bound (`PhloxEngine.cs` 1257-1276) and the grab path's posts carry one. Ferroan's own per-event count bound — the number the crate's other per-event bounds ride — and the text cap on each record's key, owner and group (the scene-call key cap's number, a UUID with room) and its name (the chat name field's number), refused in `post_object` before the command queues. The readout's observed value is the quantity that tripped the bound: the record count, or the length of the first field past its cap, walked in key, owner, group and name order. |
