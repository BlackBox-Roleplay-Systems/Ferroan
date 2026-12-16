# D154

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D154 | A self-referencing object array in a YEngine snapshot | Refuse the stream as an object failure. `HeapTrackerObject.Size` recurses with no cycle guard and the C# region dies of a stack overflow (TB245). Nothing depends on that death. | Recorded by Q278, 2 Dec 2026. |
