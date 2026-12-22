# D133

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D133 | Region paths compare the `regions/` prefix ordinally | `GetRegionFromPath` uses a byte-wise prefix test. A path that does not begin with the characters `regions/` is outside every region. | Pin8's `StartsWith` is culture-sensitive (TB196). Under the invariant culture a leading U+0001 still matches `regions/`. The same pattern at `ArchiveReadRequest.cs` 475–513 stays with the later archive rows. Recorded by Q214. |
