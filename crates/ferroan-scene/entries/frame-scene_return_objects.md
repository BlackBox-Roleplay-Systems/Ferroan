## `src/frame/scene_return_objects.rs` (Q456)

Q456 added `src/frame/scene_return_objects.rs` beside them, a feature file and not a split of a banner: its `impl Scene` block holds `llReturnObjectsByOwner` and `llReturnObjectsByID`, the nine helpers the two share and the region's hourly return charge, with `src/frame.rs` carrying the one `mod` declaration beside `mod scene_state;`, the two `scene_ids` names, the two `scene_call` match arms and the two test `Scene` literals the new `return_throttle` field needs.
