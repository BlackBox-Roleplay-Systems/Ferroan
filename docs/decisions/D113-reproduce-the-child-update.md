# D113

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D113 | Reproduce the child-update and reprioritization stamp wraps | Store the arrival stamp as now plus 10000 ms and the `SendInitialData` reprioritization stamp as now plus 15000 ms, and subtract with the `0x40000000` wrap, so neither future stamp holds its delay. | Neighbours observe `AgentPosition` timing. The child-view capture's first movement PUT is at 5171 ms; a stamp that held would block until about 10.5 s. The same subtract wraps `ScenePresence.cs` 4389, so the 15 s reprioritization delay does not hold (TB155). Recorded by Q79c2b. Extended by Q80b to the `SendInitialData` stamp. |
