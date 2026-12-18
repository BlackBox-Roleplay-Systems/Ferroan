# `yengine.migrate-depth`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `yengine.migrate-depth` | 64 nested lists and arrays, and 64 links in a `DUPREF` chain | `crates/ferroan-scripting/src/codec.rs`, `crates/ferroan-scripting/src/write.rs` | hard | no | A list or array can contain another, and a `DUPREF` can point at an earlier list. The read allows 64 nested containers. The list and object walks after the read allow a chain of 64 and refuse the 65th. The text of a value is bounded on the same walk, so a longer chain cannot overflow the stack. The readout's observed value is that depth. The writer descends the same depth: a slot array, a list, a list's data array and an array each count one container, and the writer refuses the 65th before it recurses. LSL cannot nest lists, so a chain YEngine writes stays inside the cap. |
