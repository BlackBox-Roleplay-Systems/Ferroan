# D121

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D121 | A bad `[Jolt] TestCommands` warns and stays false | A value other than `true` or `false` (trimmed, any case) logs `[Jolt] TestCommands = "{value}" is invalid (expected true or false); using the default False.` and leaves the flag false. The region still starts. | Pin8's `JoltScene.TestCommandsEnabled` throws, and `RegionRuntime` aborts startup (TB161), against `JoltConfig.cs` 14–15. Nothing outside that startup path depends on the abort. Recorded by Q107. P3.2c. [PHASE3-PHYSICS.md](../plans/PHASE3-PHYSICS.md) section 5, item 8 |
