# D98

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D98 | Confine bake IDs and publish complete replacements | Accept portable ASCII filenames and validate every derived directory name and the leaf. Refuse invalid GET and POST with HTTP 500 before file access. Pin8 can access files outside the configured cache (TB132) and can accept filenames on Unix that Windows reserves. Region UUIDs work on both platforms. Pin8 deletes an existing bake before creating its replacement. Ferroan writes a sibling `.<uuid>.tmp` and renames it over the destination so readers see a complete version. A crash before rename can leave that temporary file. Startup leaves it alone because another process can be writing in the same cache and there is no ownership lock. An operator can remove confirmed orphan temporary files while all writers are stopped. Recorded by Q27c. | Approved by the manager |
