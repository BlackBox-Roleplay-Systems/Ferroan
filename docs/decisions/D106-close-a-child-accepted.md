# D106

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D106 | Close a child accepted after logout | When logout wins while a child admission is in flight and the neighbour accepts, send one CloseAgent and do not enqueue `EnableSimulator` or `EstablishAgentCommunication`. A timeout or a transport failure after logout also closes once. A refusal does not. | Pin8 sends CloseAgent at logout to the pending destination because the seed is already in KnownRegions (TB148). The neighbour keeps the child only when that DELETE beats CreateAgent storing the circuit. No viewer depends on the orphan. Closing on every completion that is not a refusal means Ferroan never sends fewer closes than Pin8. Recorded by Q79c1. |
