# D147

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D147 | The physics-complexity alert stays with the physics actor | A valid extra-physics block queues `ObjectPhysicsProperties` for the editing client now. The complexity alert in `SceneGraph.UpdatePrimFlags` (1791–1799) and the linkset capacity / `m_maxPhys` cancel in `UpdatePartFlags` (5346–5372) stay on the physics row. The physics actor is not a wire send. | The alert is `SendAlertMessage` after physics was cancelled for size or prim count. Nothing in this row depends on that text, and the C# path is not a defect, so there is no TB row. Recorded by Q211. |
