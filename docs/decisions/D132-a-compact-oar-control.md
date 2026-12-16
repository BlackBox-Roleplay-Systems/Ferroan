# D132

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D132 | A compact OAR control file loads its regions | Ferroan reads the element that follows `datetime`, `id`, `dir` and `size_in_meters`. A single-region archive keeps its original id. A multi-region archive loads the regions it names. A second directory written with no whitespace is filed on the same region. | Pin8's extra `Read` after `ReadElementContentAsString` skips that element when the file has no whitespace (TB195). A compact multi-region archive loads no region and still reports success. Nothing depends on a load that silently loads nothing. Recorded by Q214. |
