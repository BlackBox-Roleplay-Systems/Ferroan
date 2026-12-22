# `regex.tree-depth`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `regex.tree-depth` | 64 nodes on the deepest path | `crates/ferroan-regex/src/parse.rs` | hard | no | `RegexNode` is a recursive tree, and `Drop`, `Clone` and display walk it with the native stack. A pattern inside `regex.pattern-chars` can nest a group, a quantifier or a concatenation on every character. Ferroan allows a path of 64 nodes, counting the implicit group 0 and the leaf, and refuses the node that would make 65. The readout's observed value is that depth. The check runs before the node is built. |
