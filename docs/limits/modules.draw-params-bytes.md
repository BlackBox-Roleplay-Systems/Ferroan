# `modules.draw-params-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `modules.draw-params-bytes` | 64 KiB per extra-parameters string | `crates/ferroan-modules/src/draw/params.rs` | hard | no | No matching cap. The pin walks `Draw`'s extra-parameters string (`VectorRenderModule.cs` 294–429) at any length, trimming and splitting as it goes. Ferroan checks the byte length before it trims, lowercases or splits, so a refused string is never copied and no bitmap is built. |
