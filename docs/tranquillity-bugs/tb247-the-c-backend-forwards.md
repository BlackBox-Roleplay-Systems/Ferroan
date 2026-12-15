# TB247

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB247 | 2 Dec 2026, Q123 | Pin9 `41f18f983b`, `JoltPrim.cs` 236–237, 1074–1080 and 1123, `JoltPhysicsBackend.cs` 2338–2347 | The C# backend forwards a non-unit quaternion to Jolt. Jolt's rotation matrix and vector rotation require a unit quaternion (`Mat44.inl` 85–87 and `Quat.inl` 383–399). Contact motion from the unsupported input is undefined. | Viewers send unit rotations. A synthetic half-length tilt changes a resting rider's height. | Ferroan normalizes the native rotation under [D156](../DECISIONS.md). The historical Pin9 result is recorded in [Q123](../found/Q123.md). | Not filed |
