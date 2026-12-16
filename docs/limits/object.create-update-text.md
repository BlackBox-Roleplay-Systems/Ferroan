# `object.create-update-text`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `object.create-update-text` | 255 bytes per text field (254 text bytes and the NUL terminator) | `crates/ferroan-scene/src/create_update.rs` | hard | no | `Util.StringToBytes256` cuts the `UpdateCreateInventoryItem` reply's Name and Description the same way: the UTF-8 text is cut at 254 bytes on a character boundary, a U+0000 ends the text before it is encoded, one NUL is appended and an empty field writes nothing (`UtilsConversions.cs` 1990–2001, 2448–2488). The packet carries the cut text; the inventory item itself keeps the full name and description. |
