# `im.viewer-message-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `im.viewer-message-bytes` | 1,024 bytes including the terminator | `crates/ferroan-scene/src/inventory_transfer.rs` | hard | no | `Util.osUTF8Getbytes(im.message, data, pos + 2, 1024, true)` (`LLClientView.cs` 1211) writes at most 1,023 bytes of UTF-8 on a character boundary and returns a length that counts one NUL appended to a non-empty field; an empty message writes two zero length bytes instead. Ferroan writes the same bytes and length and reports the cut. |
