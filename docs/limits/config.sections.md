# `config.sections`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `config.sections` | 8,192 | `crates/ferroan-config/src/parse.rs` | hard | no | Nini keeps every section a file names, with no cap. The bound was already in `Config::parse`; Q587 gave it a readout and applied it to `Config::merge`, whose result the loaders grow one file at a time. The observed value is the section count the merge or parse would have reached. The bound is on the count and not on the bytes: a merged configuration's value text is bounded only by `config.include-files` times `config.ini-bytes`, because `MAX_TEXT` caps one file's text and no individual value, and `config.expand-work` is charged inside `expand`, after the loaders have merged every source. That dimension is left open; `docs/found/Q587.md` records it as a residual with the two implementations that would close it and what each costs. |
