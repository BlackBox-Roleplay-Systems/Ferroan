# `im.viewer-name-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `im.viewer-name-bytes` | 255 bytes including the terminator | `crates/ferroan-scene/src/inventory_transfer.rs` | hard | no | `Util.osUTF8Getbytes(im.fromAgentName, data, pos + 1, 255, true)` (`LLClientView.cs` 1206) writes at most 254 bytes of UTF-8 on a character boundary and returns a length that counts one NUL appended to a non-empty field. Ferroan writes the same bytes and length and reports the cut. |
