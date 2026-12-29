## `src/frame/scene_lure.rs` (Q863)

Q863 (P5.110) added `src/frame/scene_lure.rs` beside them the same way, a feature file and not a split of a banner: it holds the one `TerrainFrame` door the lure's arrival half rides -- `teleport_lure_request`, which posts the viewer's lure id and the packet's teleport flags to the frame thread rather than reading them there, because the pin parses behind a gate only the frame thread can read -- beside the `impl Scene` block that gate is, `lure_request`, which returns without posting where the `[Messaging]` section's `LureModule` key did not select the module, and the private `lure_teleport` conversion its two tests read.

The parse with `Util.ParseFakeParcelID`'s five-argument non-validating overload and the reduction to the `ServerTeleport::Region` spec Q482c's far-handle forms already carry run in the frame's answer arm, so the presence check, the circuit seat and the teleport packets are that row's and are not rewritten here; `src/frame.rs` carries the `mod` declaration, the `Request::TeleportLureRequest` and `Request::LureModule` variants with their two dispatch arms in name order, `set_lure_module`, and the `lure_module` field this file's test module initialises.

`src/land_id.rs` gains the two overloads the pair needs, `build_fake_parcel_id_z` (`Util.cs` 2497-2507) and `parse_fake_parcel_id_with_z` (2521-2528), whose header names them, and both are recorded by `tools/parcel-id-oracle` in `fixtures/parcel-id/cases.txt` as its `fakez`, `lure` and `refused` lines; the feature's own file is [entries/lure-arrival-q863.md](lure-arrival-q863.md).

`StartLure` (70), `TeleportCancel` (72) and `TeleportProgress` (66) are not ported, and [docs/found/Q863.md](../../../docs/found/Q863.md) names what each waits on.
