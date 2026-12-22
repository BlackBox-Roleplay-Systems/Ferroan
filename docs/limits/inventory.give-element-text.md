# `inventory.give-element-text`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `inventory.give-element-text` | 255 bytes per text field | `crates/ferroan-scene/src/inventory_transfer.rs` | hard | no | `new osUTF8(item.Name, 255)` and `new osUTF8(item.Description, 255)` (`EventQueueGetHandlers.cs` 478-479) cut the bulk-update element's two text fields to 255 bytes of UTF-8 and no further, a character that does not fit ending the cut, and write no terminator. Ferroan cuts the same way and reports the cut. The item and the copy the inventory service stores keep the full text; only the element is cut. |
