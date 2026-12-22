# `llsd.xml-ns-decls`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `llsd.xml-ns-decls` | 64 | `crates/ferroan-llsd/src/xml_llsd.rs` | hard | no | `XmlTextReader` has no cap on the xmlns declarations a document's open elements carry. Resolving a prefixed qualified name walks the declarations in scope once per name, so one tag's cost grows with the product of its attribute count and this total; the `llsd.xml-attrs` and `llsd.xml-depth` bounds keep each factor small but not the product: a 250-level chain of arrays declaring 128 xmlns attributes per level, each level carrying 128 attributes prefixed with that level's last declaration, took 3.4 s on a 1.15 MB debug-build document with the attribute bound in place. A document whose open elements and the start tag being read carry more than this many declarations is refused. The encoder writes no xmlns declarations, and no oracle LLSD or CAPS fixture carries one. |
