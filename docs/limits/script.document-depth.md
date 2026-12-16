# `script.document-depth`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.document-depth` | 64 element levels | `crates/ferroan-scripting/src/xstate.rs` | hard | no | No matching cap at the pin: the document loads through `XmlDocument` and the reader walks the elements it finds, however deep. Ferroan's DOM builder refuses element nesting past 64 levels before it recurses further, so a hostile document cannot drive the builder's recursion past the bound; the refusal is reported through `script.document-depth` with the depth the document nested to, and — as every document refusal — answers the fresh default start rather than a refused start. The count is the shim's list-nesting bound (`script.snapshot-depth`) and the encoder's own refusal, so the document stage never accepts what the blob stage would refuse. |
