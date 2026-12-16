# ferroan-scene

Region terrain, stored prims, parcels, estates, object XML and the frame thread of one region (Phase 2). `ferroan-region` starts the frame; [`ferroan-client`](../ferroan-client/README.md) is the circuit side and [`ferroan-physics`](../ferroan-physics/README.md) the physics worker.

The frame's features are one file per feature under [entries/](entries/), each file named for its former section; a new feature adds its own file there and edits no other entry or this file.
