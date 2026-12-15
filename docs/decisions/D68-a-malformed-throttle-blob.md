# D68

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D68 | A malformed throttle blob leaves the rates unchanged | At `c401bceecd`, a malformed throttle value can stop queued traffic for every agent in the region (TB83), and a throttle field shorter than seven floats is read past its end (TB84). No viewer depends on either. Ferroan applies an `AgentThrottle` only when its field holds seven well-formed floats. Any other blob leaves every rate unchanged. Infinities clamp to the cap and the floors, as C# does. A wait that is not finite becomes one hour, so a bucket that is not finite cannot spin the circuit. The live compare sends well-formed throttles, so the report allow-list stays empty | Recorded by Q43 |
