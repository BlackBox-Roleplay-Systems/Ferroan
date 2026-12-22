# D43

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D43 | A rolled-back XAsset write keeps the chain, and two stores of the same bytes both remain | At Pin8 a chained asset can disappear after a failed migration (TB59), and storing the same new bytes under two ids at once can leave one id unreadable (TB58). Ferroan checks the stored asset before deleting the chain. On MySQL it checks the hash before the write transaction, inserts new bytes, and accepts only duplicate-key error 1062 on that insert. Both ids commit on MariaDB with snapshot isolation and the data table needs only SELECT and INSERT. PostgreSQL uses `ON CONFLICT (hash) DO NOTHING`. Hash lookup errors propagate. The MySQL HTTP compare reports TB58 separately from its texture and inventory results. Pin10 carries the TB58 fix (OpenSim-NGC #542): the MySQL race recapture shows both ids | Recorded by QR2, revised by QR18; Pin10 matches it (Q395) |
