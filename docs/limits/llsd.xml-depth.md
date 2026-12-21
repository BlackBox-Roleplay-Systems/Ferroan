# `llsd.xml-depth`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `llsd.xml-depth` | 256 | `crates/ferroan-llsd/src/xml.rs`, `crates/ferroan-llsd/src/xml_llsd.rs`, `crates/ferroan-http/src/xmlrpc.rs` | hard | no | No matching depth cap. The login wire reader parses its `http.post-body`-bounded body through `xml::parse`, so its nesting is refused past this bound before `parse_value` recurses; `a_body_deeper_than_the_document_bound_is_refused` pins the refusal. |
