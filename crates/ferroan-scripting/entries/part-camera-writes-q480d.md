## Part-camera writes (Q480d)

Four `scene=write` markers, ids 48008 to 48011 from the family's 48000-48099
block, one file each under `src/bindings/`: `set_camera_eye_offset.cpp`
(`args=v`), `set_camera_at_offset.cpp` (`args=v`), `set_link_camera.cpp`
(`args=ivv` — the link number, then the eye and the at, the order the LSL
signature takes) and `force_mouselook.cpp` (`args=i`). All four answer void on
the `ll` table, which the generated `register_scene` fills in the three
environments the shim makes; `bindings_generated.rs`'s
`the_scene_tables_are_the_tables_the_call_sites_fill` ties those call sites to
the markers' tables per site, and `tests/part_camera_entries.rs` resolves the
four names at run time in the default-script and quanta entries. The C++ side
is the trampoline and nothing else: `scene_vector` per vector slot (slots
ascending, because `scene_vector` sets `vector_count` to `slot + 1`) and
`pure_int` for the link number and the flag, then `scene_invoke`. No shared
Rust file lists a binding, so this crate's edit to the row is the four files
and their test. The frame thread answers and applies each call (D39); the
handlers are `ferroan-scene`'s `frame/scene_part_camera.rs`.
