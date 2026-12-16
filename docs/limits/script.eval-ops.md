# `script.eval-ops`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.eval-ops` | 4,096 operations | `crates/ferroan-scripting/src/bin/script-fuzz.rs` | hard | no | The `script-fuzz` eval case runs only bounded straight-line arithmetic: an optional `return` keyword over decimal literals, `.`, the binary operators `+ - * / %`, parentheses and whitespace. Such a chunk has no loop, call, recursion or identifier, so the synchronous native `eval` call always completes; the unfixed target ran a valid program that never returns (`while true do end`) forever. Input containing any other byte, a `return` glued to an identifier character, no decimal digit, or more than 4,096 binary operators is refused on this id before the VM call. The readout's configured value is the operator budget and its observed value is the count of binary operators the gate recognised when it stopped. |
