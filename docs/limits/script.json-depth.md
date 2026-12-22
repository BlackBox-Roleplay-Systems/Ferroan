# `script.json-depth`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.json-depth` | 64 containers | `crates/ferroan-scripting/src/json.rs` | hard | no | The pin's JSON getters parse with `JsonDocument.Parse` and no `MaxDepth` (LSLSystemAPI.cs 17832); `System.Text.Json`'s runtime default is 64 containers, arrays and objects counted jointly. A document that opens a 65th container fails its parse there, so the getters answer `JSON_INVALID` and `llJson2List` answers a one-item list of the source. Ferroan's parse fails the same way and reports the crossing with this id before it gives up. The setters (P4.F2.7) parse the same document — `llJsonSetValue`'s document argument and its framed values — and answer `JSON_INVALID` for a crossing one (the recording's s27 holds the case); `json_set_at_path` recurses only over parsed-document nodes, so the setter's own recursion stays inside this limit. |
