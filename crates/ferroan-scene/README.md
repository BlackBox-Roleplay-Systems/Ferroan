# ferroan-scene

Region terrain, stored prims, parcels, estates, object XML and the frame thread of one region (Phase 2). `ferroan-region` starts the frame; [`ferroan-client`](../ferroan-client/README.md) is the circuit side and [`ferroan-physics`](../ferroan-physics/README.md) the physics worker. `TerrainFrame::presence_rows` answers every presence the frame holds as one `PresenceRow` each — the members `XmlRpcGetAgentsMethod` 2145–2208 reads off a `ScenePresence` at Pin10 `7dbaf74dd6`, plus the two name parts `XmlRpcTeleportAgentMethod`'s lookup compares — and the frame sorts the rows by uuid, because the pin walks a list cached from a `Dictionary`'s `Values` and that order is not reproducible between runs (Q693, P5.76).

The frame's features are one file per feature under [entries/](entries/), each file named for its former section; a new feature adds its own file there and edits no other entry or this file.
