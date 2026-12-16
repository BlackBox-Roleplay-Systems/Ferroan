# `script.scene-list-depth`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.scene-list-depth` | 16 levels | `crates/ferroan-scripting/src/scene.rs`, `crates/ferroan-scripting/src/executor.cpp`, `crates/ferroan-scripting/src/executor.rs` | hard | no | No cap at the pin: a script's list nests as deep as the engine's memory limit allows, and no walk of it is bounded. The scene boundary's flat block is walked and encoded recursively on both sides — the shim's list reader and the Rust encoder — so Ferroan refuses a nesting past 16 levels before the recursion goes deeper, on this id, with the readout's observed value being the depth the list nested to. The depth is checked ahead of the byte charge, so a list past both bounds reports on this id. The pin's JSON getters carry their own depth cap (`script.json-depth`, `System.Text.Json`'s default); a plain list has none there either. |
