# `library.ns-decls`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `library.ns-decls` | 64 declarations | `crates/ferroan-services/src/library.rs` | hard | no | The pin's reader has no cap on the xmlns declarations a document's open elements carry. Resolving a prefixed attribute walks the open elements' declarations in order, and the `library.element-attrs` and `library.element-depth` bounds keep each factor small but not the product: a 63-level nest of 256 declarations per level with 620 sibling tags of 256 prefixed attributes each took 10.8 s to read on the debug build (1.7 s at 100 sibling tags — linear in the tag count, the product growing with the nest). A document whose open elements together carry more than this many declarations is refused. The pin loads such a file; the shipped library files of the pin carry no xmlns declarations. |
