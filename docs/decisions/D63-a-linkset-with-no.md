# D63

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D63 | A linkset with no stored root loads from its first part | At `c401bceecd`, when no prim's id equals the group id, PostgreSQL rewrites the first part's id to the group id and loads the children. MySQL leaves those children out (TB78). QR22 left them out on both. Pin10 carries the fix (OpenSim-NGC #580): on SQLite, MySQL and PostgreSQL the first part in link order is the root under its own id, the others are numbered from it in link order (the stored numbers are not restored), and items load from the ids they are stored under. A linkset whose stored root row is there but cannot be read stays out, so it is not split. Ferroan does the same on all three stores. `cargo xtask regionstore cross` compares the MySQL and PostgreSQL loads with the Pin10 dumps | Recorded by QR22, revised by Q395 (Pin10) |
