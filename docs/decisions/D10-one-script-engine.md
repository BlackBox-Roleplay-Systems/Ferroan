# D10

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D10 | One script engine | Linden's SLua engine runs LSL, SLua, OSSL, bot and the 85 `iw*` functions | Phlox's VM and YEngine are not ported. YEngine's language extensions are unsupported. SLua tables are `ll`, `ossl` (not `os`, which is Luau's stdlib), `bot`, and `iw` for the `iw*` functions. D124 amends this row for `iw*` |
