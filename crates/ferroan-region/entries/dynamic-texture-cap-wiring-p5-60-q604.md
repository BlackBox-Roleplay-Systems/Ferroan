### Dynamic-texture assets on the cap

The same cap answers the dynamic-texture assets (Q604): `serve` points the cap's dynamic lookup at the frame's bounded store through `wire_dynamic_assets` once the frame opens — the call the region's cap-wiring test drives — and `asset()` answers a local bake first, then that store, then the remote client — the pin's cache-first order, `iac.Cache` (`DynamicTextureModule.cs` 534) filling the cache the cap's `GetTexture` reads.
