# D134

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D134 | A child position edit whose rotation is unchanged | Send the terse update and restart the five-minute clock | Pin8 `doChangeObject` sets the child update to part-terse then back to none when the rotation equals the current rotation (`SceneObjectGroup.cs` 6102–6107). `UpdateRotation` does nothing for an equal rotation, so the move is lost and the clock is not restarted (TB185). No viewer depends on the lost update. Recorded by Q69. |
