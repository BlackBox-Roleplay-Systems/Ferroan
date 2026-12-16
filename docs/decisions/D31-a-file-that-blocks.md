# D31

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D31 | A file that blocks an FSAssets directory is renamed aside | Q23b renames that file in the same directory to a `.blocked-<time>` name, logs a warning through `ferroan_diag`, and then writes the asset. The new name is not an asset. The file is not deleted | The pin's writer, and `fix/fsassets-writer-errors`, delete the file for old SRAS trees. Nothing needs that delete. Renaming keeps the bytes and the store still succeeds. Recorded by Q23b |
