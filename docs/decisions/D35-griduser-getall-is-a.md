# D35

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D35 | GridUser `GetAll` is a literal prefix | Bind the pattern and escape `%`, `_` and `!`, with `ESCAPE '!'`, on SQLite, MySQL and PostgreSQL. C# does not match a literal prefix (TB43). Nobody depends on the extra matches or on the statement failing. The escape character is `!` on all three, so a backslash does not depend on MySQL string escapes or PostgreSQL `standard_conforming_strings`. `cargo xtask griduser cross` lists TB43 | Recorded by Q26a. Since Pin8 the pin matches a literal prefix on every store (#525, TB43) |
