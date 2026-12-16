# ferroan-scene

Region terrain, stored prims, parcels, estates, object XML and the frame thread of one region (Phase 2). `ferroan-region` starts the frame; [`ferroan-client`](../ferroan-client/README.md) is the circuit side and [`ferroan-physics`](../ferroan-physics/README.md) the physics worker.

The frame's features are one file per feature under [entries/](entries/), each file named for its former section; a new feature adds its own file there and edits no other entry or this file.

The frame's own code is leaving `src/frame.rs` one area per file into the `src/frame/` child modules, each holding its own `impl` block for the type it serves with its tests beside it, so that a feature edits its own area and not the 64k-line file. `src/frame/scene_open.rs` is the first, holding `TerrainFrame`'s constructors, `open_scene` and the inboxes the region's workers take and hand back; the measurement that chose it and the map for the rest are in [docs/found/Q795.md](../../docs/found/Q795.md). A child module of `frame` sees the private fields and members of the types `frame.rs` defines, so an area moves without a signature or a visibility change.
