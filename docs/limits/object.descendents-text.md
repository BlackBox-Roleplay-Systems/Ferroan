# `object.descendents-text`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `object.descendents-text` | 255 bytes per text field (254 text bytes and the NUL terminator) | `crates/ferroan-scene/src/descendents.rs` | hard | no | The same `Util.StringToBytes256` cut as `object.create-update-text`, on the `InventoryDescendents` packets the buy's contents move's folder updates carry: `CreateItemDataBlock`'s Name and Description and `CreateFolderDataBlock`'s Name (`LLClientView.cs` 2497–2551 at Pin10). A text past the room reports this id — the packet's own — and rides cut; the service row keeps the full text. |
