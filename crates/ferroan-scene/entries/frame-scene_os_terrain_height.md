## `src/frame/scene_os_terrain_height.rs` (Q519)

Q519 (P4.G15.3) added `src/frame/scene_os_terrain_height.rs` as another child module of `frame`, the eight `os*` terrain calls of the row in their own `impl Scene` block: new code written into the child rather than moved out of `src/frame.rs`, which carries only its `mod` declaration, the generated `SCENE_*` names in the import block, the eight dispatch arms and the test module's own `mod` line; its tests are `src/frame/tests/ossl_terrain_replay.rs`, the recording's replay in its own file beside the frame's, as this paragraph's shape asks.
