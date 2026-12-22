# `http.xml-depth`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `http.xml-depth` | 64 | `crates/ferroan-http/src/xml.rs` — the reader's `type="List"` nesting and the scan that looks for the `ServerResponse` root — and `crates/ferroan-services/src/auth/authorize.rs` | hard | no | Tranquillity's reader has no depth cap. `ReadToFollowing` is iterative and finds a root at any depth, while `ScanXmlResponse` recurses, so a document deep enough overflows the stack there. At the pin a document of 100 nested elements with no root answers an empty map, and one with the root nested inside answers that root's contents. Ferroan refuses past 64 in both places instead, and does not descend into a skipped element at all. |
