# D89

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D89 | PostgreSQL Presence can find and delete rows by their LastSeen timestamp | Bind the timestamp returned by the store as a PostgreSQL timestamp without time zone, preserving microseconds. PostgreSQL validates the selector using its timestamp input rules. The pinned Presence service does not select by LastSeen. The two-way cross-read checks the Pin8 exceptions (TB114) alongside the Rust lookup and delete. Recorded by Q26c3. | Approved by the manager. Keep the Pin8 exceptions in the cross-read. Q26d LoginAgent stores a fresh row without LastSeen. |
