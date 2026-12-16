# `object.xml-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `object.xml-bytes` | 50,000,000 bytes | `crates/ferroan-scene/src/xml_read.rs` | hard | no | Same ceiling as `http.xml-chars`. The pin's object XML reader has no document cap. A caller's body cap may be smaller. Ferroan refuses a larger document before it parses. Coalesced input, output and the extra crossing field use the same byte ceiling. |
