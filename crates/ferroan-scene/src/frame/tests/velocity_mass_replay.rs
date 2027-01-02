// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q465's nine velocity and mass readouts (the P4.G8.2 row) and Q465a's
//! attachment branches over them (P4.G8.2a) against the pin:
//! `fixtures/script-oracle/velocity-mass.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here through the
//! frame's own region-start path — the entry the production region start runs,
//! as the inertia and scale replays — one frame per section, save the `body`
//! section, whose three runs need two kinds of frame and are replayed below.
//!
//! Eight of the ten sections replay **byte for byte**. The fourth, `weight`,
//! cannot, for one reason that shapes it alone, and the ninth, `worn-gone`, is
//! not replayed through the frame at all: the state it records is one no frame
//! holds, and [`worn_gone_the_presence_absent_state`] proves its three arms on a
//! hand-built scene below. The oracle's harness runs no live physics: it gives a
//! part a `NullPhysicsActor` stand-in and records what the pin's getters answer
//! from it. Three of the sections leave that stand-in
//! at the base's own `Mass` (`0f`, `PhysicsActor.cs` 722) and its
//! `CenterOfMass` (`Vector3.Zero`, 745), so every mass and centre line in them
//! is a zero the two sides agree on without either inventing a number, and the
//! `rest` section's two writes are proved where the pin refuses them — at
//! `pa == null` (`SceneObjectPart.cs` 2254-2257) — which is the one condition a
//! Ferroan frame can hold the same way: the region's `CollidablePrims` off, so
//! no part is placed in the worker and `StoredScene::holds_actor` answers false
//! for every part, exactly as the pin's `PhysActor != null` does where the
//! harness holds no module. The fourth section, `weight`, is
//! `MassScopeTests.cs`'s own shape and its two stand-ins answer masses that
//! file **invented** (1.25 and 2.5 at 29), because the pin has no body to read
//! one from. Ferroan's mass is Jolt's `OwnMass` for the part's shape and
//! density, so naming a Jolt mass in the C# would make the recording mirror the
//! implementation and witness nothing; the recording names the invented ones
//! instead, and this file replays that section **by relation** in a
//! worker-backed frame, where the masses are real and the relations the section
//! states — the child and the root answer the same mass, the MKS is a hundred
//! times it, and both object-mass keys answer the group's — are the ones worth
//! witnessing. `velocity_mass_worker.rs` proves the magnitudes on real Jolt
//! bodies beside this file, and
//! [docs/found/Q465.md](../../../../../docs/found/Q465.md) carries the
//! divergence.
//!
//! The sections and what each proves:
//!
//! - rest: the actor-less part with no `PrimFlags.Physics`. The ten reads are
//!   the pin's null-actor arms said byte for byte — the part's own velocity and
//!   spin as its stored zeros, mass and MKS zero, the centre held at zero by the
//!   pin's zero-total guard (`SceneObjectGroup.cs` 6538-6543) where a plain
//!   division would answer a NaN the prelude's `F` would spell `nan`,
//!   `llGetEnergy`'s hardcoded `1.0` (`LSLSystemAPI.cs` 17493) beside nothing
//!   that moves, and `llGetObjectMass`'s four keys: the part's own, a key no
//!   part carries, one `UUID.TryParse` refuses and the zero key, which parses
//!   and names nothing. Then the two writes, which the pin refuses and this
//!   file's frame refuses with them: the recorded `vel` and `omega` lines after
//!   them are the part's zeros, so a handler that stored the write where the
//!   actor is absent — or that answered a landing — goes red on all four.
//! - body: the row's stand-in state, the part carrying `PrimFlags.Physics` and a
//!   stand-in that answers `IsPhysical` true and stores the motion the pin's own
//!   setter writes to it, stood at a half turn about z — and the one section whose
//!   runs do not all replay in one frame, because a body a Ferroan worker holds
//!   and a stand-in the pin's harness holds agree on a read only while nothing has
//!   been written to either. Its `read` run answers the stand-in's velocity and
//!   spin, which the part's getters refresh its cache from (`SceneObjectPart.cs`
//!   1046-1058, 1097-1109), in the worker-free frame above: the replay seeds its
//!   stored part with those two vectors, the worker-less fallback the pin's getters
//!   serve when the actor is absent or not physical, and the mass, MKS and centre
//!   lines stay the base stand-in's zeros because that stand-in overrides nothing
//!   else. Its two write runs — the global and the local — replay in a worker-
//!   backed frame each, on a part of their own, and answer the writes the pin's
//!   setter lands on the stand-in: `<3, -1, 0>` and `<1, 0, 0>` for the world
//!   frame, the same two turned by the half turn for the local one. These are the
//!   calls the row's "body after a set" asks for, and a setter that refused a
//!   physical part, that stored nothing on a landing, or that turned by the stored
//!   rotation instead of the live one fails here by name.
//! - linkset: a root and a child in one linked group, the script running in the
//!   **child**. This is where the three motion reads part company, which is the
//!   distinction the row's citations turn on: `llGetVel` answers `m_host
//!   .Velocity`, the part the script is in (`LSLSystemAPI.cs` 2121),
//!   `llGetOmega` answers `RootPart.AngularVelocity` (2139), and `llGetMass`
//!   answers `group.GetMass()`, the sum over every part (2378 over
//!   `SceneObjectGroup.cs` 6504-6512). The two stand-ins carry different numbers
//!   so the script's two vectors cannot be one another's, and the recording
//!   states which part carries which as four field lines read after the run;
//!   this file seeds its two stored parts with those vectors, asserts them
//!   against the recording's own four lines, and then ties the run's `vel` and
//!   `omega` lines back to the child's and the root's respectively. A handler
//!   that answered the calling part's spin instead of the root's, or the root's
//!   velocity instead of the child's, fails here by name. The fourth field line
//!   is the one that is not a stand-in's vector: `child-omega` reads `0 0 0`
//!   beside the stand-in's `0 0 2`, because `Velocity`'s getter refreshes a
//!   part's cache from its actor wherever the actor is physical
//!   (`SceneObjectPart.cs` 1046-1058) while `AngularVelocity`'s adds
//!   `ParentGroup.RootPart == this` (1101-1109) and so leaves a linked child's
//!   spin at the zero it was rezzed with — the same asymmetry that makes the two
//!   reads answer different parts. Neither part carries the Physics flag, so the
//!   centre takes the computed branch and answers the zero-total guard's zero.
//! - weight: the mass scope, in a frame whose `CollidablePrims` is **on** and
//!   whose two parts are therefore placed in the worker as the static bodies the
//!   pin's stand-ins stand for — neither carrying the Physics bit, since
//!   `MassScopeTests.cs`'s `Weighted` overrides `Mass` and leaves `IsPhysical`
//!   false. Its four lines are matched by count, channel, order and label
//!   against the recording and by the relations above against Ferroan's own
//!   numbers, and its mass is asserted positive: the one assertion the invented
//!   literals cannot make and the worker can.
//!
//! The six Q465a sections are the attachment and the wearer, and one script
//! (`velocity-mass-wearer.lsl`) runs in all of them so a section's six said
//! lines differ only where the wearer's state differs and not where the question
//! differs. Each carries the three reads an attachment takes for its wearer —
//! `llGetVel`, `llGetMass` and `llGetMassMKS` — beside `llGetObjectMass` of the
//! worn root's own key, of the wearer's key and of the zero key, and each states
//! the state it is in as note lines the replay reads back:
//!
//! - worn: a standing wearer whose arriving actor is swapped for a stand-in that
//!   carries `1.954922` and a velocity of its own. All three reads answer the
//!   wearer and not the group — `llGetMass` returns at `LSLSystemAPI.cs` 2377,
//!   before the sum at 2378 — so the group's own zero is stated beside them as
//!   `group-mass 0` and the wearer's mass is the pin's own
//!   `JoltCharacter.DefaultAvatarMass` (`JoltCharacter.cs` 125), which
//!   `ferroan_physics::mass_for` of `DEFAULT_AVATAR_SIZE` computes to the bit.
//! - worn-link: the same rig with the script running in a linked child, which is
//!   the row's "a linked part of the attachment". `llGetVel`'s and `llGetMass`'s
//!   attachment branches read `m_host.ParentGroup`, the group and not the part,
//!   so the child answers its wearer exactly as the root does, and `om-root`
//!   from the child still answers the group's own zero and not the wearer's.
//! - worn-seated: the same, with the wearer's `ParentPart` set to a seat part
//!   carrying a velocity of its own. `GetWorldVelocity` (`ScenePresence.cs`
//!   1078-1086) answers the seat's group velocity and never the wearer's, so the
//!   recorded `vel` is `<0, 0, -1.25>` and not the wearer's `<-0.5, 0.75, 0>`,
//!   which the section states as a note line beside it.
//! - worn-child: the same as `worn` with the wearer's `IsChildAgent` (1001) set.
//!   `llGetObjectMass` of the wearer answers `0.01f` (2397) and nothing
//!   else changes: the attachment's own `llGetMass` still answers the wearer's
//!   mass, which is the one line in the recording where the two arms of
//!   `GetMass` disagree with `llGetObjectMass`'s child arm.
//! - worn-gone: a group whose `AttachedAvatar` names the key the script also
//!   asks and the scene holds no presence for — the state a wearer who has left
//!   leaves behind. Every line is the pin's `??` fallback. **This is the one
//!   section the frame cannot hold**, and [`worn_gone_the_presence_absent_state`]
//!   below proves its three arms on a hand-built scene instead: every door that
//!   marks a group worn also writes the presence-side list, and `RemoveClient`
//!   derez's a root's worn groups before it leaves (`frame.rs` 14857-14863), so
//!   no frame state reaches it.
//! - worn-no-actor: the same rig with the wearer's actor taken away after one
//!   run. `GetMass` (`ScenePresence.cs` 6281-6291) answers `m_lastKnownMass`
//!   where it has no actor, and that field is written from the actor's own at
//!   6289 and again at `RemoveFromPhysicalScene` 1828 — so the second run answers
//!   the mass the wearer **last had**, `1.954922`, and not zero. Ferroan carries
//!   the pin's two fields for those two arms — [`Avatar::mass`], the actor's own
//!   and `0` while it holds none, and [`Avatar::last_known_mass`]
//!   (`frame/inbound.rs` 1056 and 1072) — and [`Avatar::get_mass`] (1978) is the
//!   method's two arms. The two runs answer the same six lines here, but not for
//!   that reason: no door this rig reaches takes the wearer's actor away without
//!   also clearing the flag or landing a hop, so the rig's wearer holds one
//!   through both. [`the_worn_no_actor_section_matches_the_phlox_recording`]
//!   names those doors; the transition itself is
//!   [`the_non_default_actor_mass_survives_the_removal`], on a hand-built scene
//!   and with a mass that is not the default.
//!
//! The five `.lsl` inputs are the scripts the recording is of; every run's
//! `script` line ties it to its input by hash, and `velocity-mass.sha256` covers
//! the recording. Every said line's text is the recording's own LSL prelude's
//! (`tools/script-oracle/Program.cs` `ExactText` 758-775) — a sign, a
//! significand below 2^24 and a power of two — so `velocity_mass_exact` decodes
//! it back to the float it names without a round trip through a formatter, while
//! the field lines are spelled by the harness's own C# `F` (`Program.cs` 492)
//! and parse as plain decimals.

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const VELOCITY_MASS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The replay's sink collection window: the notes arrive with the start's own
/// drive, so this much silence after the last one proves nothing more is coming.
const VELOCITY_MASS_SETTLE: Duration = Duration::from_millis(500);

/// The part's world position, as the oracle places it (Program.cs `PrimAt` 37).
const VELOCITY_MASS_PRIM_AT: [f32; 3] = [12.5, 40.0, 23.0];

/// The owner the oracle's parts carry (Program.cs `Owner` 33), which the region
/// start re-reads off the live part.
const VELOCITY_MASS_OWNER: u128 = 0x2222;

/// The two part keys the recording's scripts ask `llGetObjectMass` with
/// (Program.cs `Source` 32 and the set's own child key). The replay's parts
/// carry the same keys, so the section's `om-root` and `om-child` lines name the
/// same prims on both sides and `om-nil` names nothing on either.
const VELOCITY_MASS_ROOT_KEY: u128 = 0x1111;
const VELOCITY_MASS_CHILD_KEY: u128 = 0x4444;

/// 180 degrees about z, the turn the `body` and `linkset` sections stand their
/// parts at (`VelocityMass.cs` `VelocityMassTurn`), in the `[x, y, z, w]` order
/// this crate's quaternions use.
const VELOCITY_MASS_TURN: [f32; 4] = [0.0, 0.0, 1.0, 0.0];

/// The stand-in vectors the `body` section gives its part (`VelocityMass.cs`),
/// and the three the `linkset` section gives its pair that reach the recording.
/// The `body` section's two are recorded inside its `vel` and `omega` says and
/// the `linkset` section's three as its `root-vel`, `child-vel` and `root-omega`
/// field lines, and each test asserts its seed against them, so the numbers this
/// file replays are the pin's and not ones chosen to make a match pass.
///
/// The `linkset` section's fourth field line, `child-omega`, is **not** the
/// child stand-in's spin: the set gives that stand-in `0 0 2` and the recording
/// reads `0 0 0`. The reason is the pin's and the row turns on it. `Velocity`'s
/// getter refreshes its cache from the actor whenever `actor != null &&
/// actor.IsPhysical` (`SceneObjectPart.cs` 1046-1058), with no question of which
/// part of the group it is, so the child's velocity is the actor's;
/// `AngularVelocity`'s adds `ParentGroup.RootPart == this` (1101-1109), so a
/// linked child's spin cache is never refreshed and answers the zero it was
/// rezzed with. Ferroan reproduces the pair by reading the two through
/// different parts — [`Scene::scene_get_vel`] the calling part and
/// [`Scene::scene_get_omega`] the root — and this file seeds the child's stored
/// spin with the zero the pin's cache holds, so the recorded line is the state
/// the replay stands in and not an assumption about it.
const VELOCITY_MASS_BODY_VELOCITY: [f32; 3] = [1.0, 2.0, 3.0];
const VELOCITY_MASS_BODY_SPIN: [f32; 3] = [0.0, 0.0, 0.5];
const VELOCITY_MASS_ROOT_VELOCITY: [f32; 3] = [7.0, 0.0, 0.0];
const VELOCITY_MASS_ROOT_SPIN: [f32; 3] = [0.0, 0.0, 1.0];
const VELOCITY_MASS_CHILD_VELOCITY: [f32; 3] = [0.0, 4.0, 0.0];
/// A linked child's spin cache: the zero it was rezzed with, which the pin's
/// root-guarded getter never refreshes and the recording's `child-omega` line
/// states.
const VELOCITY_MASS_CHILD_CACHE_SPIN: [f32; 3] = [0.0, 0.0, 0.0];

/// The two masses the `weight` section's stand-ins carry and the sum the pin
/// answers for the linked pair. `MassScopeTests.cs` 29 gives the two, the set
/// hands them to `VelocityMassWeight` (`VelocityMass.cs` 127-130) and
/// `SceneObjectGroup.GetMass` (`SceneObjectGroup.cs` 6504-6512, the sum at
/// 6509) adds them, so the recording's `mass` line is `3.75` and its `mks` line
/// is `100` times that.
///
/// The pair is **unequal**, and that is the point of naming all three here. A
/// group sum that counted the root once per member, or that answered one part's
/// own mass, agrees with a sum of two equal parts on every relation a label
/// comparison can state — the MKS is a hundred times the mass, and both
/// object-mass keys answer the group — and differs from it only on the number.
/// So the recorded literals are the witness for the sum rule on the pin's side,
/// and `velocity_mass_worker.rs`'s `the_groups_mass_is_the_sum_of_unequal_parts`
/// is the one on Ferroan's, where the masses are Jolt's and the two parts are
/// scaled apart.
const VELOCITY_MASS_ROOT_MASS: f32 = 1.25;
const VELOCITY_MASS_CHILD_MASS: f32 = 2.5;
const VELOCITY_MASS_GROUP_MASS: f32 = 3.75;

// The two stand-in masses are unequal on purpose, and the sum rule the weight
// fixture asserts is only a sum rule while they are: `scene_grab_replay.rs` 94
// states the same ground for its own two constants, and a module-level const
// assertion is a fact of the build rather than a float a test run hopes for.
// The form is measured rather than chosen for taste. With the pair made equal
// by hand, `cargo check -p ferroan-scene --tests` and `cargo clippy
// -p ferroan-scene --all-targets` both refuse this assertion with E0080, where
// the same assertion written as an inline `const {}` block inside the test
// passes both and is refused only once the test binary is built.
const _: () = assert!(
    VELOCITY_MASS_ROOT_MASS != VELOCITY_MASS_CHILD_MASS,
    "the two stand-in masses are equal, so this fixture states a sum rule \
     an equal pair cannot"
);

/// The base item id of each section's runs: a part carries one running LSL item
/// per run, as the oracle's `RezScriptInto` rezzes one per run, and the script
/// thread holds an instance by its item id.
const VELOCITY_MASS_ITEM_REST: u128 = 0x4651_0010;
const VELOCITY_MASS_ITEM_BODY: u128 = 0x4651_0020;
const VELOCITY_MASS_ITEM_LINKSET: u128 = 0x4651_0030;
const VELOCITY_MASS_ITEM_WEIGHT: u128 = 0x4651_0040;
const VELOCITY_MASS_ITEM_WORN: u128 = 0x4651_0050;
const VELOCITY_MASS_ITEM_WORN_LINK: u128 = 0x4651_0060;
const VELOCITY_MASS_ITEM_WORN_SEATED: u128 = 0x4651_0070;
const VELOCITY_MASS_ITEM_WORN_CHILD: u128 = 0x4651_0080;
const VELOCITY_MASS_ITEM_WORN_NO_ACTOR: u128 = 0x4651_0090;

/// The wearer's own key (`VelocityMass.cs` 215): the key the oracle's harness
/// makes a presence of, the key the worn group's `AttachedAvatar` names, and the
/// key the script asks `llGetObjectMass` with — all three at once, which is what
/// makes the section's `om-wearer` line the presence arm's answer and not a
/// fourth key's. `46510` is free in this item's own block in the Q465 family
/// (46500–46599), which is where Q465a's ids come from; the item takes no
/// **binding** id, because it changes what the ids Q465 already bound answer and
/// binds nothing of its own.
const VELOCITY_MASS_WEARER_KEY: u128 = 0x46510;

/// The seat part the `worn-seated` section sits its wearer on
/// (`VelocityMass.cs` 220), in a group of its own and never worn: the wearer's
/// `ParentPart`, which `GetWorldVelocity` answers before it ever asks the wearer.
/// `46513` is free in the same block.
const VELOCITY_MASS_SEAT_KEY: u128 = 0x46513;

/// The wearer's mass, the one number in this file that a recorded literal and a
/// computed one meet. The pin answers `JoltCharacter.DefaultAvatarMass`
/// (`JoltCharacter.cs` 125) over the appearance box `AvatarAppearance` raises to
/// 2.1 m, and Ferroan's [`ferroan_physics::DEFAULT_AVATAR_MASS`] is the same
/// literal over the same box — [`ferroan_physics::mass_for`] of
/// [`ferroan_physics::DEFAULT_AVATAR_SIZE`] is that constant times a ratio of
/// one volume against itself, which is 1.0 and so leaves it untouched. Every
/// test below ties the two together in both directions: the recording's own line
/// against the literal, and Ferroan's answer against the recording, so neither
/// side can drift alone.
const VELOCITY_MASS_AVATAR_MASS: f32 = 1.954922;

/// What `llGetObjectMass` answers a child agent's key: the `0.01f` at
/// `LSLSystemAPI.cs` 2397, whose own comment above it quotes the LSL manual. It
/// is a literal on the pin and a literal here, and the two are the same number
/// because neither reads a body.
const VELOCITY_MASS_CHILD_AGENT_MASS: f32 = 0.01;

/// The two vectors the `worn-seated` section's stand-ins carry, invented as
/// `MassScopeTests.cs`'s masses are: the pin has no body to read a velocity from
/// either, and the harness gives each stand-in the one the section needs. Both
/// are recorded — the wearer's as its `wearer-vel` note line and the seat's as
/// its `seat-vel` one — and the seat's is what the replay seeds its seat part's
/// stored velocity with, exactly as `linkset` seeds its two parts. The wearer's
/// is seeded twice: through the login pose, which is `m_velocity` the way Q511c's
/// local teleport writes it (`scene_local_teleport.rs` 600), and again through
/// [`TerrainFrame::stored_velocity`] after the arrival, which is where the
/// harness puts it (`VelocityMass.cs` 497-503) and the only point a read can
/// take it from once `arrive_at_rest` has zeroed the first.
const VELOCITY_MASS_WEARER_VELOCITY: [f32; 3] = [-0.5, 0.75, 0.0];
const VELOCITY_MASS_SEAT_VELOCITY: [f32; 3] = [0.0, 0.0, -1.25];

/// The look-at `Request::Arrive` turns the wearer to, the east vector every
/// other replay in this tree arrives with. The worn script reads no rotation, so
/// the number is the convention and not a recorded one.
const VELOCITY_MASS_LOOK_AT: [f32; 3] = [1.0, 0.0, 0.0];

/// One recorded run: its name, the script's hash, the bytes it said and the
/// queue it left.
struct VelocityMassRun {
    name: String,
    script: String,
    says: Vec<Vec<u8>>,
    queue: usize,
    /// The state lines the run is followed by, by label and as the recording
    /// spells them after it. Q465a's six sections state the rig they are in
    /// this way and the four above state nothing; `worn-no-actor`'s two runs each
    /// carry their own, which is why the notes ride the run and not the section.
    notes: Vec<(String, String)>,
}

impl VelocityMassRun {
    /// The run's recorded script hash against the input of its own name.
    fn assert_script(&self) {
        let input = velocity_mass_input(&self.name);
        assert_eq!(
            self.script,
            velocity_mass_sha256(input.as_bytes()),
            "the {} run's script hash does not cover its fixture input",
            self.name
        );
    }

    /// One of the run's said lines, decoded as a vector.
    fn vector(&self, index: usize, label: &str) -> [f32; 3] {
        say_vector(&self.says[index], label)
    }

    /// One of the run's said lines, decoded as the prelude's own number.
    fn float(&self, index: usize, label: &str) -> f32 {
        say_float(&self.says[index], label)
    }

    /// Every state line the run states, by label, in the recording's order. A
    /// test names the whole list, so a label the recording grows and the replay
    /// does not read fails here and not by going unnoticed.
    fn note_labels(&self) -> Vec<&str> {
        self.notes.iter().map(|(label, _)| label.as_str()).collect()
    }

    /// One state line, as the recording spells it after its label.
    fn note(&self, label: &str) -> &str {
        self.notes
            .iter()
            .find(|(seen, _)| seen == label)
            .map(|(_, value)| value.as_str())
            .unwrap_or_else(|| {
                panic!(
                    "the {} run states {} and holds no {label} line",
                    self.name,
                    self.note_labels().join(", ")
                )
            })
    }

    /// One state line as a plain decimal float, the harness's own C# `F` form
    /// (`Program.cs` 492) and not the LSL prelude's.
    fn note_float(&self, label: &str) -> f32 {
        let text = self.note(label);
        text.parse()
            .unwrap_or_else(|_| panic!("the {} run's {label} line is a float: {text}", self.name))
    }

    /// One state line as a vector of those.
    fn note_vector(&self, label: &str) -> [f32; 3] {
        velocity_mass_decimal(self.note(label), label)
    }

    /// One state line as the pin's flag, which the rig writes as `0` or `1`.
    fn note_flag(&self, label: &str) -> bool {
        let text = self.note(label);
        assert!(
            text == "0" || text == "1",
            "the {} run's {label} line is neither 0 nor 1: {text}",
            self.name
        );
        text == "1"
    }
}

/// One recorded field reading, the `linkset` section's four lines: the root's
/// and the child's stored velocity and angular velocity, in the pin's
/// round-trip text. These are the vectors the replay seeds its two stored parts
/// with.
#[derive(Clone, Copy)]
struct VelocityMassFields {
    root_velocity: [f32; 3],
    child_velocity: [f32; 3],
    root_angular: [f32; 3],
    child_angular: [f32; 3],
}

struct VelocityMassSection {
    name: String,
    runs: Vec<VelocityMassRun>,
    /// The field reading, where the section states one.
    fields: Option<VelocityMassFields>,
}

impl VelocityMassSection {
    fn run(&self, name: &str) -> &VelocityMassRun {
        self.runs
            .iter()
            .find(|run| run.name == name)
            .unwrap_or_else(|| panic!("the {} section holds no {} run", self.name, name))
    }
}

struct VelocityMassRecording {
    sections: Vec<VelocityMassSection>,
}

impl VelocityMassRecording {
    fn section(&self, name: &str) -> &VelocityMassSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

/// The run's script: the fixture input of the run's name. The three sections
/// that read share one script, so the same ten answers are recorded in all of
/// them and a section's difference is the part's state and not the script's.
///
/// Q465a's six sections share a fifth, and so do all seven of their runs — the
/// two of `worn-no-actor` included, which is the point of that section: one
/// script, one rig, and the only difference between the two runs is whether the
/// wearer holds an actor when the read lands.
fn velocity_mass_input(name: &str) -> &'static str {
    match name {
        "read" => include_str!("../../../../../fixtures/script-oracle/velocity-mass-read.lsl"),
        "set" => include_str!("../../../../../fixtures/script-oracle/velocity-mass-set.lsl"),
        "set-local" => {
            include_str!("../../../../../fixtures/script-oracle/velocity-mass-set-local.lsl")
        }
        "weight" => {
            include_str!("../../../../../fixtures/script-oracle/velocity-mass-weight.lsl")
        }
        "worn" | "worn-link" | "worn-seated" | "worn-child" | "worn-gone" | "with-actor"
        | "without-actor" => {
            include_str!("../../../../../fixtures/script-oracle/velocity-mass-wearer.lsl")
        }
        other => panic!("the recording holds a run of unknown name {other}"),
    }
}

fn velocity_mass_recording() -> VelocityMassRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/velocity-mass.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/velocity-mass.sha256");
    assert_eq!(
        velocity_mass_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<VelocityMassSection> = Vec::new();
    let mut run: Option<VelocityMassRun> = None;
    // The section's four field lines as they arrive, by slot.
    let mut pending: [Option<[f32; 3]>; 4] = [None, None, None, None];
    for line in text.lines() {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("a recording line has no value: {line}"));
        match key {
            "pin" => assert_eq!(rest, VELOCITY_MASS_PIN, "the recording is not at the pin"),
            "section" => {
                let open = run.take();
                assert!(open.is_none(), "a section opens inside a run");
                assert!(
                    pending.iter().all(|slot| slot.is_none()),
                    "a section opens with field lines still open"
                );
                sections.push(VelocityMassSection {
                    name: rest.to_owned(),
                    runs: Vec::new(),
                    fields: None,
                });
            }
            "engine" => assert_eq!(
                rest, "InWorldz.Phlox",
                "the recording was not made on the pinned Phlox engine"
            ),
            "run" => {
                let open = run.replace(VelocityMassRun {
                    name: rest.to_owned(),
                    script: String::new(),
                    says: Vec::new(),
                    queue: 0,
                    notes: Vec::new(),
                });
                assert!(open.is_none(), "a run opens inside a run");
            }
            "script" => {
                let current = run.as_mut().expect("a script line outside a run");
                assert!(current.script.is_empty(), "a run carries two script lines");
                current.script = rest.to_owned();
            }
            "said" => {
                let current = run.as_mut().expect("a said line outside a run");
                let (channel, bytes) = velocity_mass_said(rest);
                assert_eq!(
                    channel, 0,
                    "the {} run says on a channel the set refuses",
                    current.name
                );
                current.says.push(bytes);
            }
            "queue" => {
                let mut closed = run.take().expect("a queue line outside a run");
                closed.queue = rest
                    .parse()
                    .unwrap_or_else(|_| panic!("the recorded queue is a number: {rest}"));
                assert_eq!(
                    closed.queue, 0,
                    "the {} run left {} queued",
                    closed.name, closed.queue
                );
                assert!(
                    !closed.script.is_empty(),
                    "the {} run records no script",
                    closed.name
                );
                assert!(
                    !closed.says.is_empty(),
                    "the {} run says nothing",
                    closed.name
                );
                sections
                    .last_mut()
                    .expect("a run outside a section")
                    .runs
                    .push(closed);
            }
            "root-vel" | "child-vel" | "root-omega" | "child-omega" => {
                let slot = match key {
                    "root-vel" => 0usize,
                    "child-vel" => 1,
                    "root-omega" => 2,
                    _ => 3,
                };
                let seen = sections.last_mut().expect("a field line outside a section");
                assert!(
                    seen.fields.is_none(),
                    "a section states its field lines twice"
                );
                assert!(
                    pending[slot].is_none(),
                    "the {} field line arrives twice",
                    key
                );
                pending[slot] = Some(velocity_mass_decimal(rest, key));
                let complete = match pending {
                    [
                        Some(root_velocity),
                        Some(child_velocity),
                        Some(root_angular),
                        Some(child_angular),
                    ] => Some(VelocityMassFields {
                        root_velocity,
                        child_velocity,
                        root_angular,
                        child_angular,
                    }),
                    _ => None,
                };
                if let Some(fields) = complete {
                    seen.fields = Some(fields);
                    pending = [None, None, None, None];
                }
            }
            // Q465a's six sections state the rig they are in as lines of their
            // own, after the run they describe. They ride the run rather than
            // the section because `worn-no-actor` carries two, one per run, and
            // because a state line with no run to describe is a line nobody can
            // read it against.
            "worn" | "seated" | "child-agent" | "presence" | "actor" | "wearer-mass"
            | "remembered-mass" | "group-mass" | "wearer-vel" | "seat-vel" | "remembered-vel" => {
                let section = sections.last_mut().expect("a state line outside a section");
                let carried = section
                    .runs
                    .last_mut()
                    .expect("a state line before any run in its section");
                assert!(
                    !carried.notes.iter().any(|(seen, _)| seen == key),
                    "the {} run states its {key} line twice",
                    carried.name
                );
                carried.notes.push((key.to_owned(), rest.to_owned()));
            }
            other => panic!("the recording holds an unknown line {other}"),
        }
    }
    assert!(run.is_none(), "the recording ends inside a run");
    assert!(
        pending.iter().all(|slot| slot.is_none()),
        "the recording ends with field lines open"
    );
    assert_eq!(
        sections.len(),
        10,
        "the recording holds ten sections, not {}",
        sections.len()
    );
    // The runs every section carries, in the recording's order, as a partition
    // and not a bare count: a section whose runs grew and whose test did not
    // would otherwise replay a subset unseen, which is the gap
    // `the_body_section_matches_the_phlox_recording`'s own name partition names
    // for one section and this closes for all ten. The four Q465 sections are
    // counted here too, their tests not being the place their totals are stated.
    let carried: Vec<(&str, usize)> = sections
        .iter()
        .map(|section| (section.name.as_str(), section.runs.len()))
        .collect();
    assert_eq!(
        carried,
        [
            ("rest", 3),
            ("body", 3),
            ("linkset", 1),
            ("weight", 1),
            ("worn", 1),
            ("worn-link", 1),
            ("worn-seated", 1),
            ("worn-child", 1),
            ("worn-gone", 1),
            ("worn-no-actor", 2),
        ],
        "the recording's sections and their run counts are not the ten Q465 and \
         Q465a recorded: {carried:?}"
    );
    VelocityMassRecording { sections }
}

/// One said line: its channel and its bytes.
fn velocity_mass_said(rest: &str) -> (i32, Vec<u8>) {
    let mut words = rest.split(' ');
    let channel: i32 = words
        .next()
        .expect("a said line has no channel")
        .parse()
        .expect("the said channel is a number");
    let bytes = hex_decode(words.next().expect("a said line has no hex"));
    assert!(words.next().is_none(), "a said line has extra words");
    (channel, bytes)
}

/// One of the recording's field lines, spelled by the harness's own C#
/// round-trip formatter and not by the LSL prelude's (`Program.cs` `F` 492), so
/// it parses as a plain decimal float.
fn velocity_mass_decimal(rest: &str, what: &str) -> [f32; 3] {
    let mut words = rest.split(' ');
    let component = |word: Option<&str>, place: &str| -> f32 {
        word.unwrap_or_else(|| panic!("the {what} line has no {place} component"))
            .parse::<f32>()
            .unwrap_or_else(|_| panic!("the {what} line's {place} component is a float"))
    };
    let vector = [
        component(words.next(), "first"),
        component(words.next(), "second"),
        component(words.next(), "third"),
    ];
    assert!(words.next().is_none(), "the {what} line has extra words");
    vector
}

/// One float as the recording's LSL prelude spells it: `+0`, `-0`, `nan`,
/// `+inf`, `-inf`, or a sign, a significand below 2^24 and a power of two
/// (`tools/script-oracle/Program.cs` `ExactText` 758-775, whose `F` halves a
/// value at or above 2 and doubles one below 1, so no bit is lost and the
/// significand is an integer). The exponents this recording carries are the
/// small ones a part's motion, a mass and a hundredfold product land in, well
/// inside the range where `2f32.powi` is the exact power of two it names.
fn velocity_mass_exact(text: &str, what: &str) -> f32 {
    if text == "nan" {
        return f32::NAN;
    }
    let (sign, rest) = if let Some(rest) = text.strip_prefix('+') {
        (1.0, rest)
    } else if let Some(rest) = text.strip_prefix('-') {
        (-1.0, rest)
    } else {
        panic!("the {what} line's number carries no sign: {text}")
    };
    if rest == "inf" {
        return sign * f32::INFINITY;
    }
    if rest == "0" {
        // The prelude reads the sign of a zero with `llAtan2`, so `-0` and `+0`
        // are two different recorded answers and the decode keeps them apart.
        return sign * 0.0;
    }
    let (mantissa, exponent) = rest
        .split_once('p')
        .unwrap_or_else(|| panic!("the {what} line's number has no exponent: {text}"));
    let mantissa: i64 = mantissa
        .parse()
        .unwrap_or_else(|_| panic!("the {what} line's significand is an integer: {text}"));
    let exponent: i32 = exponent
        .parse()
        .unwrap_or_else(|_| panic!("the {what} line's exponent is an integer: {text}"));
    assert!(
        mantissa.unsigned_abs() < 1 << 24,
        "the {what} line's significand is not 24 bits: {text}"
    );
    sign * (mantissa as f32) * 2f32.powi(exponent)
}

/// One vector as the prelude spells it: `<x,y,z>` of three of those.
fn velocity_mass_vector(text: &str, what: &str) -> [f32; 3] {
    let inner = text
        .strip_prefix('<')
        .and_then(|rest| rest.strip_suffix('>'))
        .unwrap_or_else(|| panic!("the {what} line's vector is not spelled as one: {text}"));
    let mut parts = inner.split(',');
    let vector = [
        velocity_mass_exact(parts.next().expect("a vector's first component"), what),
        velocity_mass_exact(parts.next().expect("a vector's second component"), what),
        velocity_mass_exact(parts.next().expect("a vector's third component"), what),
    ];
    assert!(parts.next().is_none(), "a vector carries extra components");
    vector
}

/// One said line's value: the text after its label, which the recording's own
/// scripts spell as `"<label> <prelude number>"`. The label is checked, so a run
/// whose lines arrive in another order fails here by name and not as a
/// mismatched float.
fn say_value(message: &[u8], label: &str) -> String {
    let text = String::from_utf8(message.to_vec())
        .unwrap_or_else(|_| panic!("the {label} line is not UTF-8"));
    let (said, value) = text
        .split_once(' ')
        .unwrap_or_else(|| panic!("the {label} line carries no value: {text}"));
    assert_eq!(said, label, "a {} line carries the label {said}", label);
    value.to_owned()
}

fn say_vector(message: &[u8], label: &str) -> [f32; 3] {
    velocity_mass_vector(&say_value(message, label), label)
}

fn say_float(message: &[u8], label: &str) -> f32 {
    velocity_mass_exact(&say_value(message, label), label)
}

/// One stored part for the replay: a blank part at the oracle's placement, with
/// the given uuid, rotation, stored velocity and spin, and one running LSL item
/// per entry of `items`, as the recording's part holds one per run.
fn velocity_mass_part(
    uuid: Uuid,
    rotation: [f32; 4],
    velocity: [f32; 3],
    angular: [f32; 3],
    items: &[u128],
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.group_position = VELOCITY_MASS_PRIM_AT;
    part.rotation = rotation;
    part.velocity = velocity;
    part.angular_velocity = angular;
    velocity_mass_items(&mut part, items);
    part
}

/// The section's running items, one per run, on one part.
fn velocity_mass_items(part: &mut ObjectPart, items: &[u128]) {
    for item in items {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(*item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
}

/// The replay's worker-free frame: the parts the section names, and the region's
/// `CollidablePrims` off — the condition the recording's three stand-in sections
/// are replayed in, as the file's doc explains.
fn velocity_mass_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
    velocity_mass_frame_with(parts, false)
}

/// [`velocity_mass_frame`] with the region's `CollidablePrims` the caller
/// chooses, which is the one argument that decides whether the frame's worker
/// holds the parts and so whether a mass read answers Jolt's own or the pin's
/// zero.
fn velocity_mass_frame_with(parts: Vec<ObjectPart>, collidable: bool) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
        PhysicsScaleLimits::default(),
        collidable,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap()
}

/// The `weight` section's linked pair: two placed boxes, neither carrying the
/// Physics bit — the state the pin's stand-in is in, since
/// `MassScopeTests.cs`'s `Weighted` overrides `Mass` and leaves `IsPhysical`
/// false — with the running item on the child, where the recording's script
/// runs.
fn velocity_mass_weight_group(items: &[u128]) -> crate::ObjectGroup {
    let mut group = box_group(
        VELOCITY_MASS_ROOT_KEY,
        Uuid::from_u128(VELOCITY_MASS_OWNER),
        VELOCITY_MASS_PRIM_AT,
    );
    let mut child = box_group(
        VELOCITY_MASS_CHILD_KEY,
        Uuid::from_u128(VELOCITY_MASS_OWNER),
        VELOCITY_MASS_PRIM_AT,
    );
    group.parts[0].link_num = 1;
    child.parts[0].link_num = 2;
    child.parts[0].rotation = VELOCITY_MASS_TURN;
    child.parts[0].offset = [2.0, 0.0, 0.0];
    child.parts[0].group_position = [14.5, 40.0, 23.0];
    velocity_mass_items(&mut child.parts[0], items);
    group.parts.push(child.parts.remove(0));
    group
}

/// The region start of one stored item through the frame: the answer's says and
/// the sink's notes, as the inertia replay's start. The start is the production
/// path's — the frame's `StartRegionScript` handler, the script thread's
/// region-start command with the part's owner as the scene context, and the
/// scene calls answered on the frame thread, in frame order (D39).
fn start_velocity_mass_script(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    source: &str,
) -> (Vec<HostSay>, Vec<HostSay>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: part,
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .unwrap()
        .blocking_wait()
        .unwrap();
    let says = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "state_entry did not run");
            assert!(finished, "the region start did not finish");
            says
        }
        other => panic!("the section did not start: {other:?}"),
    };
    // The sink's says: the start's own drive hands every llSay to the sink, and
    // a run that says nothing leaves only the run's own note — the collection
    // runs to a quiet window, the start's answer having already arrived with the
    // drive's says.
    let mut notes: Vec<HostSay> = Vec::new();
    while let Ok(note) = rx.recv_timeout(VELOCITY_MASS_SETTLE) {
        if let RegionNote::Says(said) = note {
            notes.extend(said);
        }
    }
    (says, notes)
}

/// One run's says against the recording, byte for byte: the answer, the channel
/// and the order are all the pin's.
fn assert_run_says(what: &str, got: &[HostSay], recorded: &[Vec<u8>]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} run said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (say, want) in got.iter().zip(recorded) {
        assert_eq!(
            say.channel, 0,
            "the {what} run said on channel {}",
            say.channel
        );
        assert_eq!(
            &say.message,
            want,
            "the {what} run: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// What a section's lines owe the recording's text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum VelocityMassMatch {
    /// Every byte, the three stand-in sections' case: the numbers they answer are
    /// the pin's stand-ins' own, so Ferroan's answer and the recording's must be
    /// the same string.
    Bytes,
    /// The count, the channel, the order and the label, with Ferroan's own values
    /// where the pin's stand-in invented a mass. Only the `weight` section takes
    /// it, and only for its four mass lines: `MassScopeTests.cs`' `Weighted`
    /// answers 1.25 and 2.5 by override, so the recording's `3.75` and `375` are
    /// numbers no physics engine holds, and naming Ferroan's Jolt mass there would
    /// make the recording read Ferroan's answer back at itself. The relations those
    /// four lines state are tied in the test instead.
    Shape,
}

/// One run's says against the recording's labels: the channel, the count and the
/// order are the pin's, the value after the label is Ferroan's own.
fn assert_run_labels(what: &str, got: &[HostSay], recorded: &[Vec<u8>]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} run said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (say, want) in got.iter().zip(recorded) {
        assert_eq!(
            say.channel, 0,
            "the {what} run said on channel {}",
            say.channel
        );
        let want_text = String::from_utf8_lossy(want);
        let got_text = String::from_utf8_lossy(&say.message);
        let (want_label, _) = want_text
            .split_once(' ')
            .unwrap_or_else(|| panic!("the pin recorded a line with no value: {want_text}"));
        let (got_label, got_value) = got_text
            .split_once(' ')
            .unwrap_or_else(|| panic!("the {what} run said a line with no value: {got_text}"));
        assert_eq!(
            got_label, want_label,
            "the {what} run said {:?} where the pin recorded {:?}, in that order",
            got_text, want_text
        );
        assert!(
            !got_value.is_empty() && !got_value.starts_with("nan"),
            "the {what} run's {} line carries no value: {got_text}",
            got_label
        );
    }
}

/// The section's runs replayed in order: every one through the region start with
/// the given host part, its item the base plus the run's ordinal, each answered
/// and tied to its fixture input by hash. Returns every run's says so a section
/// that matches by relation can read them afterwards.
fn replay_runs(
    frame: &TerrainFrame,
    section: &VelocityMassSection,
    host: Uuid,
    item_base: u128,
    matched: VelocityMassMatch,
) -> Vec<(String, Vec<HostSay>)> {
    let mut ran: Vec<(String, Vec<HostSay>)> = Vec::new();
    let mut ordinal = 0u128;
    for run in &section.runs {
        run.assert_script();
        let item = item_base + ordinal;
        ordinal += 1;
        let (says, notes) =
            start_velocity_mass_script(frame, host, item, velocity_mass_input(&run.name));
        match matched {
            VelocityMassMatch::Bytes => {
                assert_run_says(&run.name, &says, &run.says);
                assert_run_says(&format!("{} sink", run.name), &notes, &run.says);
            }
            VelocityMassMatch::Shape => {
                assert_run_labels(&run.name, &says, &run.says);
                assert_run_labels(&format!("{} sink", run.name), &notes, &run.says);
            }
        }
        ran.push((run.name.clone(), says));
    }
    assert_eq!(
        ordinal,
        section.runs.len() as u128,
        "the {} section replayed {} of its {} runs",
        section.name,
        ordinal,
        section.runs.len()
    );
    ran
}

/// One named run replayed alone, in the frame the caller holds and on the part's
/// `item`, byte for byte. The `body` section's shape, where the three runs do not
/// share one frame and [`replay_runs`] cannot serve them: the ties it makes are
/// the same — the run's script hash against its fixture input, and both the
/// answer's says and the sink's notes against the recording's.
fn replay_one_run(frame: &TerrainFrame, run: &VelocityMassRun, host: Uuid, item: u128) {
    run.assert_script();
    let (says, notes) =
        start_velocity_mass_script(frame, host, item, velocity_mass_input(&run.name));
    assert_run_says(&run.name, &says, &run.says);
    assert_run_says(&format!("{} sink", run.name), &notes, &run.says);
}

/// The `rest` section: the actor-less part, the ten reads a `NullPhysicsActor`
/// with no body answers and the two writes it refuses. Every line is byte for
/// byte the pin's, including the zeros the two writes leave behind — a handler
/// that stored the write where the actor is absent, or that answered a landing,
/// fails on the `set` and `set-local` runs' four lines and on nothing else.
#[test]
fn the_rest_section_matches_the_phlox_recording() {
    let recording = velocity_mass_recording();
    let section = recording.section("rest");
    // The recording's own root key, so the section's `om-root` line names this
    // part here as it names the pin's.
    let uuid = Uuid::from_u128(VELOCITY_MASS_ROOT_KEY);
    let items: Vec<u128> = (0..3).map(|i| VELOCITY_MASS_ITEM_REST + i).collect();
    let part = velocity_mass_part(uuid, [0.0, 0.0, 0.0, 1.0], [0.0; 3], [0.0; 3], &items);
    let frame = velocity_mass_frame(vec![part]);
    replay_runs(
        &frame,
        section,
        uuid,
        VELOCITY_MASS_ITEM_REST,
        VelocityMassMatch::Bytes,
    );
    assert!(
        section.fields.is_none(),
        "the rest section states field lines the replay does not read"
    );
}

/// The `body` section: the part carrying the Physics bit, stood at a half turn
/// about z, with the stand-in that answers `IsPhysical` true. Its three runs
/// replay across **two** kinds of frame, and the split is the section's own
/// content rather than a convenience of the test.
///
/// The `read` run replays in the worker-free frame the other stand-in sections
/// use, on a part seeded with the stand-in's two vectors: the pin's stand-in
/// stores the motion it is handed and never moves, and Ferroan's nearest state is
/// the stored part's own cache, which [`Scene::motion`] answers where no body is
/// held. A worker-backed frame would answer the body it placed instead — at rest,
/// whatever the part's stored velocity says, since neither `ScenePrim` nor
/// `PrimDynamics` carries an initial velocity and the frame's physics thread
/// steps from the first tick — so the run's first two lines would go red.
///
/// The two write runs replay in a **worker-backed** frame each, on a part of
/// their own. They cannot share the `read` run's frame because the pin refuses a
/// write whose stand-in is absent or not physical (`SceneObjectPart.cs` 2256,
/// 2281) and Ferroan's guard is the same refusal read off the worker:
/// [`StoredScene::holds_actor`] beside the stored `PrimFlags.Physics` bit, and
/// `holds_actor` answers false for every part where the region's
/// `CollidablePrims` is off. They cannot share one another's frame either, because
/// the local run turns its ask by the root's **live** orientation —
/// `pVel *= GetWorldRotation()` (2259-2260), and `GetWorldRotation` of a root
/// answers the live actor while a physical root has one (2760-2765 over
/// 997-1010) rather than the rotation the part was rezzed with — and a body the
/// global run had already set spinning at `<1, 0, 0>` is no longer at the half
/// turn the section stands it at: measured on a body shared with the global run,
/// the local run answered `<-3.0000007, 0.86475, 0.50220>` where the recording
/// says `<-3, 1, 0>`. Each write run therefore takes a fresh frame and a fresh
/// part, unspun and at the half turn, where the turn is exact and the two runs
/// answer the recording's four lines byte for byte.
#[test]
fn the_body_section_matches_the_phlox_recording() {
    let recording = velocity_mass_recording();
    let section = recording.section("body");
    // Every run the recording carries is replayed below, and the three names
    // this test uses are the whole of the section. The other three sections of
    // this file go through `replay_runs`, which iterates `section.runs` and so
    // compares a run nobody named; this one addresses its runs by name, because
    // the read run needs no worker and the two write runs need one apiece, and
    // a fourth recorded run would then pass unseen. The check is the partition
    // and not a bare count: equal lengths with every named run carried make the
    // two sets equal, and a failure says which run arrived and which the test
    // did not ask for.
    let named = ["read", "set", "set-local"];
    let carried: Vec<&str> = section.runs.iter().map(|run| run.name.as_str()).collect();
    assert_eq!(
        carried.len(),
        named.len(),
        "the {} section carries {} runs ({}) and this test names {}",
        section.name,
        carried.len(),
        carried.join(", "),
        named.len()
    );
    for name in named {
        assert!(
            carried.contains(&name),
            "the {} section carries {} and holds no {} run this test replays",
            section.name,
            carried.join(", "),
            name
        );
    }
    let read = section.run("read");
    // The stand-in's two vectors, tied to the recording's own lines before they
    // are seeded: the `vel` line is the part's velocity and the `omega` line its
    // spin, and a recording that carried them the other way round would seed the
    // part wrongly and fail on the same two lines.
    assert_eq!(read.vector(0, "vel"), VELOCITY_MASS_BODY_VELOCITY);
    assert_eq!(read.vector(1, "omega"), VELOCITY_MASS_BODY_SPIN);
    let uuid = Uuid::from_u128(VELOCITY_MASS_ROOT_KEY);

    // The read run: no worker, and the part seeded with the stand-in's vectors.
    {
        let mut part = velocity_mass_part(
            uuid,
            VELOCITY_MASS_TURN,
            VELOCITY_MASS_BODY_VELOCITY,
            VELOCITY_MASS_BODY_SPIN,
            &[VELOCITY_MASS_ITEM_BODY],
        );
        part.flags |= crate::prim_flags::PHYSICS;
        let frame = velocity_mass_frame(vec![part]);
        replay_one_run(&frame, read, uuid, VELOCITY_MASS_ITEM_BODY);
    }

    // The two write runs: a worker each, so the guard's `holds_actor` answers and
    // the setter lands, and a part of each one's own so neither turn is taken by
    // a body the other had already spun.
    for (ordinal, name) in ["set", "set-local"].into_iter().enumerate() {
        let run = section.run(name);
        let item = VELOCITY_MASS_ITEM_BODY + ordinal as u128 + 1;
        let mut part = velocity_mass_part(
            uuid,
            VELOCITY_MASS_TURN,
            VELOCITY_MASS_BODY_VELOCITY,
            VELOCITY_MASS_BODY_SPIN,
            &[item],
        );
        part.flags |= crate::prim_flags::PHYSICS;
        let frame = velocity_mass_frame_with(vec![part], true);
        replay_one_run(&frame, run, uuid, item);
    }
}

/// The `linkset` section: the child's script, the root's motion. The recording's
/// four field lines are tied here to the constants this file seeds from, three of
/// them to the two stand-ins' own vectors and the fourth to the zero a linked
/// child's spin cache answers — the pin's root-guarded getter, which is why
/// `llGetOmega` reads the root and `llGetVel` reads the calling part. The run's
/// `vel` and `omega` lines are then tied to the child's velocity and the root's
/// spin, which is the redirection the row's citations turn on. A handler that
/// answered the calling part's spin instead of the root's, or the root's velocity
/// instead of the child's, fails here by name.
#[test]
fn the_linkset_section_matches_the_phlox_recording() {
    let recording = velocity_mass_recording();
    let section = recording.section("linkset");
    let fields = section
        .fields
        .expect("the linkset section states its four field lines");
    assert_eq!(fields.root_velocity, VELOCITY_MASS_ROOT_VELOCITY);
    assert_eq!(fields.root_angular, VELOCITY_MASS_ROOT_SPIN);
    assert_eq!(fields.child_velocity, VELOCITY_MASS_CHILD_VELOCITY);
    assert_eq!(
        fields.child_angular, VELOCITY_MASS_CHILD_CACHE_SPIN,
        "the recording's child-omega line is not the zero a linked child's spin \
         cache answers: the pin's AngularVelocity getter refreshes only while \
         ParentGroup.RootPart == this (SceneObjectPart.cs 1101-1109), so the \
         stand-in's spin never reaches the child's cache"
    );

    let read = section.run("read");
    assert_eq!(read.vector(0, "vel"), fields.child_velocity);
    assert_eq!(read.vector(1, "omega"), fields.root_angular);

    let root = Uuid::from_u128(VELOCITY_MASS_ROOT_KEY);
    let child = Uuid::from_u128(VELOCITY_MASS_CHILD_KEY);
    let items: Vec<u128> = (0..1).map(|i| VELOCITY_MASS_ITEM_LINKSET + i).collect();
    let mut root_part = velocity_mass_part(
        root,
        [0.0, 0.0, 0.0, 1.0],
        fields.root_velocity,
        fields.root_angular,
        &[],
    );
    let mut child_part = velocity_mass_part(
        child,
        VELOCITY_MASS_TURN,
        fields.child_velocity,
        VELOCITY_MASS_CHILD_CACHE_SPIN,
        &items,
    );
    root_part.link_num = 1;
    child_part.link_num = 2;
    child_part.offset = [2.0, 0.0, 0.0];
    child_part.group_position = [14.5, 40.0, 23.0];

    let frame = velocity_mass_frame(vec![root_part, child_part]);
    replay_runs(
        &frame,
        section,
        child,
        VELOCITY_MASS_ITEM_LINKSET,
        VelocityMassMatch::Bytes,
    );
}

/// The `weight` section: the mass scope, in a frame whose `CollidablePrims` is
/// on. Its four lines are matched by count, channel, order and label against the
/// recording and by the relations the section states against Ferroan's own
/// numbers, because the recording's literals are the ones
/// `MassScopeTests.cs` invented and a Jolt mass cannot be named there without
/// the recording reading Ferroan's answer back at itself. The positive mass is
/// the one assertion the invented literals cannot make: a handler that answered
/// the pin's zero where the worker holds the body, or one that dropped the
/// hundred, fails here.
///
/// Half the scope rule is witnessed here and half is not, and the battery says
/// which. `llGetObjectMass` of the root's key and of the child's key beside
/// `llGetMass` are three numbers that agree only while both calls answer the
/// group, so a handler that gave the named part's own mass reddens this test.
/// A `group_mass` that summed one part instead of the group reddens nothing
/// here, because both calls then answer the same wrong number and all three
/// relations hold.
///
/// What the recording's own literals do add is the **sum**, and only on the
/// pin's side: the pair is unequal, so `3.75` is `1.25 + 2.5` and not `5.0`,
/// `1.25` or `2.5`, and the test asserts all four. Ferroan's side of the same
/// rule is witnessed where the masses are real — `velocity_mass_worker.rs`'s
/// `the_groups_mass_is_the_sum_of_unequal_parts`, which scales the two parts of
/// a placed linkset apart, reads each one's own mass off the worker and asserts
/// the group answers their sum, its hundred and both object-mass keys — and
/// `a_child_reads_the_whole_group_and_the_root_s_spin`, which reads the group's
/// mass off that linkset and compares it with the root part's own.
#[test]
fn the_weight_section_matches_the_phlox_recording_by_relation() {
    let recording = velocity_mass_recording();
    let section = recording.section("weight");
    let child = Uuid::from_u128(VELOCITY_MASS_CHILD_KEY);
    let items: Vec<u128> = (0..1).map(|i| VELOCITY_MASS_ITEM_WEIGHT + i).collect();
    let frame = velocity_mass_frame_with(velocity_mass_weight_group(&items).parts, true);
    let ran = replay_runs(
        &frame,
        section,
        child,
        VELOCITY_MASS_ITEM_WEIGHT,
        VelocityMassMatch::Shape,
    );
    assert!(
        section.fields.is_none(),
        "the weight section states field lines the replay does not read"
    );

    let (name, says) = ran
        .into_iter()
        .next()
        .expect("the weight section holds no run");
    assert_eq!(name, "weight");
    assert_eq!(
        says.len(),
        4,
        "the weight run said {} lines, the pin recorded four",
        says.len()
    );

    // The recording's own four lines first, and the sum rule they carry. The
    // pin's stand-ins are unequal on purpose (`MassScopeTests.cs` 29, handed
    // over at `VelocityMass.cs` 127-130), so the `3.75` the recording answers
    // is `1.25 + 2.5` and neither of the two sums a wrong rule produces from
    // the same pair: the root counted once per member gives `5.0`, and either
    // part's own mass gives `1.25` or `2.5`. None of those three is a relation
    // a label comparison can state, which is why the literals are asserted and
    // not only the labels.
    let recorded = section.run("weight");
    assert_eq!(
        recorded.says.len(),
        4,
        "the pin recorded {} mass lines, not four",
        recorded.says.len()
    );
    let pin_mass = recorded.float(0, "mass");
    let pin_mks = recorded.float(1, "mks");
    let pin_from_root = recorded.float(2, "om-root");
    let pin_from_child = recorded.float(3, "om-child");
    assert_eq!(
        pin_mass.to_bits(),
        (VELOCITY_MASS_ROOT_MASS + VELOCITY_MASS_CHILD_MASS).to_bits(),
        "the pin answered llGetMass {pin_mass} for the pair, which is not the \
         sum of its two unequal stand-in masses"
    );
    assert!(
        pin_mass != 2.0 * VELOCITY_MASS_ROOT_MASS
            && pin_mass != 2.0 * VELOCITY_MASS_CHILD_MASS
            && pin_mass != VELOCITY_MASS_ROOT_MASS
            && pin_mass != VELOCITY_MASS_CHILD_MASS,
        "the pin's llGetMass {pin_mass} is one of the sums a wrong scope rule \
         answers from the same pair (a root counted per member, or one part's \
         own mass), so this fixture would witness nothing"
    );
    assert_eq!(
        pin_mks.to_bits(),
        (100.0 * VELOCITY_MASS_GROUP_MASS).to_bits(),
        "the pin answered llGetMassMKS {pin_mks}, not a hundred times the \
         {VELOCITY_MASS_GROUP_MASS} its llGetMass answers"
    );
    assert_eq!(
        pin_from_root.to_bits(),
        pin_mass.to_bits(),
        "the pin answered llGetObjectMass of the root's key {pin_from_root} \
         where llGetMass answers {pin_mass}"
    );
    assert_eq!(
        pin_from_child.to_bits(),
        pin_mass.to_bits(),
        "the pin answered llGetObjectMass of the child's key {pin_from_child} \
         where llGetMass answers {pin_mass}"
    );

    let mass = say_float(&says[0].message, "mass");
    let mks = say_float(&says[1].message, "mks");
    let from_root = say_float(&says[2].message, "om-root");
    let from_child = say_float(&says[3].message, "om-child");
    assert!(
        mass > 0.0 && mass.is_finite(),
        "the worker-backed frame answered a mass of {mass}, and the pin's \
         stand-in answers one it invented: neither is the number this section \
         witnesses"
    );
    assert_eq!(
        mks.to_bits(),
        (100.0 * mass).to_bits(),
        "llGetMassMKS answered {mks} against a llGetMass of {mass}"
    );
    assert_eq!(
        from_root.to_bits(),
        mass.to_bits(),
        "llGetObjectMass of the root's key answered {from_root} against the \
         group's {mass}"
    );
    assert_eq!(
        from_child.to_bits(),
        mass.to_bits(),
        "llGetObjectMass of the child's key answered {from_child} against the \
         group's {mass}, so the scope is a part's own and not the group's"
    );
}

// ── Q465a's worn rigs ────────────────────────────────────────────────────────

/// The worn group's root: the oracle's own prim at the oracle's placement, under
/// the key the section's `om-root` line asks with, carrying one running LSL item
/// per entry of `items`.
///
/// Its owner is the **wearer** and not [`VELOCITY_MASS_OWNER`], the harness's
/// default every one of the oracle's parts carries. The two differ because the
/// oracle's rig never runs the gate Ferroan's door does: `VelocityMassWear`
/// (`VelocityMass.cs` 518-527) writes `AttachedAvatar`, `IsAttachment` and
/// `AddAttachment` by hand and the pin's `Client_OnObjectAttach` is not on that
/// path, while [`TerrainFrame::object_attach`] is packet 112's own door and
/// `CanTakeObject` (`PermissionsModule.cs` 1964-2003) answers true for the owner
/// at 1977-1978 — the arm `attach.rs`'s `wearer` rides for the same reason. No
/// recorded line witnesses an owner, nothing the script reads answers one, and
/// so the choice is Ferroan's door's and not the pin's.
fn velocity_mass_worn_part(items: &[u128]) -> ObjectPart {
    let mut part = velocity_mass_part(
        Uuid::from_u128(VELOCITY_MASS_ROOT_KEY),
        [0.0, 0.0, 0.0, 1.0],
        [0.0; 3],
        [0.0; 3],
        items,
    );
    part.owner_id = Uuid::from_u128(VELOCITY_MASS_WEARER_KEY);
    part
}

/// The `worn-link` section's second part, linked into the worn group under the
/// key the oracle's `VMWornChild` carries and holding the run's script — the
/// state the row's "a linked part of the attachment" names, and the one the pin
/// reaches by `LinkToGroup` at `VelocityMass.cs` 700-706. No line of the section's
/// script asks this key: the three attachment branches read the **group**, which
/// is what makes the section a witness of that and not of a part's own id.
fn velocity_mass_worn_child(items: &[u128]) -> ObjectPart {
    let mut part = velocity_mass_part(
        Uuid::from_u128(VELOCITY_MASS_CHILD_KEY),
        [0.0, 0.0, 0.0, 1.0],
        [0.0; 3],
        [0.0; 3],
        items,
    );
    part.owner_id = Uuid::from_u128(VELOCITY_MASS_WEARER_KEY);
    part.link_num = 2;
    part.offset = [2.0, 0.0, 0.0];
    part.group_position = [14.5, 40.0, 23.0];
    part
}

/// The `worn-seated` section's seat: the oracle's `VMSeat` at its own key, in a
/// group of its own and never worn, carrying the sit target a manual sit reads
/// and the stored velocity the section records as its `seat-vel` line.
///
/// The pin's stand-in is physical and answers the velocity **from its actor**
/// (`SceneObjectPart.cs` 1046-1058), which is why `SceneObjectGroup.Velocity`
/// (2019-2024) carries it to `GetWorldVelocity`. Ferroan's nearest state with no
/// worker behind the frame is the stored part's own cache, which [`Scene::motion`]
/// answers where no body is held — the same worker-less fallback the `body`
/// section's `read` run replays in, and the same one the pin's getters serve
/// where the actor is absent or not physical.
fn velocity_mass_seat_part() -> ObjectPart {
    let mut part = velocity_mass_part(
        Uuid::from_u128(VELOCITY_MASS_SEAT_KEY),
        [0.0, 0.0, 0.0, 1.0],
        VELOCITY_MASS_SEAT_VELOCITY,
        [0.0; 3],
        &[],
    );
    part.owner_id = Uuid::from_u128(VELOCITY_MASS_OWNER);
    part.sit_target_position = [0.0, 0.0, 0.5];
    part.sit_target_rotation = [0.0, 0.0, 0.0, 1.0];
    part.sit_target_active = true;
    part.sit_active_range = 0.0;
    part
}

/// The wearer's placement, and the velocity the rig's stand-in carries: the pose
/// the wearer logs in with and the pose its arrival is handed.
///
/// `Request::Pose` builds the presence and keeps the pose it is handed
/// (`frame.rs` 14668-14689), so this is the wearer's `m_velocity` from the moment
/// the presence exists — the field [`Scene::wearer_velocity`] answers for a
/// standing wearer, and the one Q511c's local teleport writes the same way
/// (`scene_local_teleport.rs` 600).
///
/// The wearer **arrives**, and the velocity is seeded twice for that reason.
/// `Request::Arrive` runs `arrive_at_rest`, which zeroes `pose.velocity` before
/// any read could take it and makes the actor that answers
/// [`Avatar::get_mass`]; and on the pin the wearer is moving from the moment its
/// arrival completes, because `MakeRootAgent` adds the actor at rest and the
/// harness replaces it with a stand-in carrying `VelocityMassWearerVelocity`
/// after `CompleteMovement` (`VelocityMass.cs` 497-503, `SceneHelpers.cs` 558),
/// and `ScenePresence.Velocity` (875-888) reads the actor's on every read. So
/// the rig arrives and then writes the cache through
/// [`TerrainFrame::stored_velocity`], which is what the worker's drain writes
/// (`frame/character.rs` 914) on a frame that has one. A tick in between would
/// rewrite it from the actor, and `Body::steps` is
/// `!seated && !object_seat && !child && actor` (`motion.rs` 1410-1412), so an
/// arrived wearer steps: the door writes the actor's velocity and the cache
/// both, and `Body::step_physics` puts the same number back.
fn velocity_mass_wearer_pose() -> Presence {
    let mut pose = pose_at(VELOCITY_MASS_PRIM_AT);
    pose.velocity = VELOCITY_MASS_WEARER_VELOCITY;
    pose
}

/// The frame half of one worn rig: the region holding `groups` with its
/// attachments module installed and `CollidablePrims` **off**, and the wearer's
/// viewer attached. No presence yet — [`velocity_mass_worn_arrive`] seats and
/// arrives it, and [`velocity_mass_worn_rig`] adds the worn group.
///
/// The module install is not decoration — `AttachmentsModule::default` is the
/// region with no module at all, and `client_on_object_attach`'s first gate
/// (`AttachmentsModule.cs` 1456) refuses every attach of every section without
/// it, so a rig built without it would replay a region that cannot attach and
/// answer the four sections above's zeros where the recording answers the
/// wearer's. The worker is off for the same reason the three stand-in sections
/// keep it off: the wearer's mass is the actor's own and its velocity the stored
/// cache, so a worker holding a body would answer that body's numbers over both.
///
/// The answer carries the worn root's local id, resolved through the store rather
/// than assumed, as `attach.rs`'s `root_of_uuid` resolves it, and the viewer feed
/// the link holds. The feed is returned and not made again by a caller because
/// [`ViewerFeed::sharing`] gives every feed its own packet store (`terse.rs`
/// 673-695): a second one over the same board sees nothing the first was sent,
/// and a witness read through it would pass on a rig that sent nothing.
fn velocity_mass_worn_viewer(groups: Vec<ObjectGroup>) -> (TerrainFrame, Arc<ViewerFeed>) {
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(groups),
        None,
        PhysicsScaleLimits::default(),
        false,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap();
    assert!(
        frame
            .set_attachments_config(
                crate::attachments::AttachmentsModuleConfig {
                    enabled: true,
                    wear_replaces_all: true,
                },
                true,
            )
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "the attachments module did not install"
    );
    let wearer = Uuid::from_u128(VELOCITY_MASS_WEARER_KEY);
    let feed = frame.new_feed();
    frame
        .attach(
            wearer,
            ViewerLink {
                feed: Arc::clone(&feed),
                seeds_sent: Arc::new(AtomicBool::new(false)),
                circuit_open: Arc::new(AtomicBool::new(true)),
                look: Arc::new(AvatarLook {
                    outfit: Default::default(),
                    first_name: "Wearer".to_owned(),
                    last_name: "Mass".to_owned(),
                    title: String::new(),
                    visual_params: ferroan_types::DEFAULT_VISUAL_PARAMS.to_vec(),
                    texture: Vec::new(),
                    // The pin's default stored height. `AddToPhysicalScene`
                    // builds the box `AddAvatar` gets from
                    // `Appearance.AvatarHeight` (`ScenePresence.cs`
                    // 5540-5552, `AvatarAppearance.SetSize` 488-514), and the
                    // default height 1.9 with `AVBOXAJUST`'s 0.2 is
                    // `DEFAULT_AVATAR_SIZE`'s 2.1 — the default mass's box,
                    // which is what the recording's wearer was.
                    height: 1.9,
                    hover: 0.0,
                }),
                teleport_flags: Arc::new(AtomicU32::new(0)),
                rights: DeleteRights::default(),
                god: crate::GodController::default(),
            },
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    (frame, feed)
}

/// The two arrival stages and the stand-in's velocity, in the pin's order.
/// `Request::Pose` is the presence the constructor builds — a child with no
/// actor, which is `ScenePresence.cs` 1185 and the state Q465a's second FIX
/// witnesses — and `Request::Arrive` is `CompleteMovement` (2325) making it
/// root through `MakeRootAgent` (1435), which is the stage the committed C#
/// rig reaches (`SceneHelpers.cs` 558) and the one whose actor answers
/// `GetMass` (6281-6291). The stand-in's velocity follows the arrival, as the
/// harness's does (`VelocityMass.cs` 497-503).
fn velocity_mass_worn_arrive(frame: &TerrainFrame, wearer: Uuid) {
    login(frame, wearer, velocity_mass_wearer_pose());
    frame
        .arrive(wearer, velocity_mass_wearer_pose(), VELOCITY_MASS_LOOK_AT)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
        .stored_velocity(wearer, VELOCITY_MASS_WEARER_VELOCITY)
        .unwrap();
}

/// The rig the six worn sections replay: the frame with its viewer attached, the
/// wearer arrived and moving, and the group worn on it.
fn velocity_mass_worn_rig(
    groups: Vec<ObjectGroup>,
    worn: Uuid,
) -> (TerrainFrame, u32, Arc<ViewerFeed>) {
    let (frame, feed) = velocity_mass_worn_viewer(groups);
    let wearer = Uuid::from_u128(VELOCITY_MASS_WEARER_KEY);
    velocity_mass_worn_arrive(&frame, wearer);
    let root = frame
        .objects
        .root_of_uuid(worn)
        .unwrap_or_else(|| panic!("the group {worn} is not admitted"));
    frame
        .object_attach(wearer, root, crate::attachments::LEFT_HAND_POINT)
        .unwrap();
    (frame, root, feed)
}

/// One group holding the parts named, as the frame's admission takes them.
fn velocity_mass_group(parts: Vec<ObjectPart>) -> ObjectGroup {
    ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }
}

/// The six labels one worn section's run says, in the order the pin said them.
const VELOCITY_MASS_WORN_LABELS: [&str; 6] =
    ["vel", "mass", "mks", "om-root", "om-wearer", "om-nil"];

/// One said line's label, the text before its value.
fn say_label(message: &[u8]) -> String {
    let text =
        String::from_utf8(message.to_vec()).unwrap_or_else(|_| panic!("a said line is not UTF-8"));
    text.split_once(' ')
        .map_or_else(|| text.clone(), |(label, _)| label.to_owned())
}

/// One worn section's recorded six lines, tied before the replay is run: the
/// labels in the pin's order, the wearer's mass and its hundredfold, the worn
/// group's own zero and the zero key's. `wearer_mass` is the one line the six
/// sections disagree on — `worn-child`'s `om-wearer` is the child agent's
/// `0.01` and not the wearer's mass — so each section names what its own rig
/// answers there.
///
/// The wearer's mass is the one number in this file where a recorded literal and
/// a computed one meet, and it is tied in **both** directions: the recording's
/// line against the literal `JoltCharacter.cs` 125 holds, and that literal
/// against what Ferroan computes. Neither side can drift alone.
fn assert_recorded_worn_lines(run: &VelocityMassRun, wearer_mass: f32) {
    assert_eq!(
        run.says.len(),
        VELOCITY_MASS_WORN_LABELS.len(),
        "the {} run recorded {} lines, not the six the pin's script says",
        run.name,
        run.says.len()
    );
    let labels: Vec<String> = run.says.iter().map(|line| say_label(line)).collect();
    assert_eq!(
        labels, VELOCITY_MASS_WORN_LABELS,
        "the {} run's six lines are not the six the pin said, in that order",
        run.name
    );
    assert_eq!(
        run.float(1, "mass").to_bits(),
        VELOCITY_MASS_AVATAR_MASS.to_bits(),
        "the {} run's llGetMass is {} and not the wearer's {}",
        run.name,
        run.float(1, "mass"),
        VELOCITY_MASS_AVATAR_MASS
    );
    assert_eq!(
        run.float(2, "mks").to_bits(),
        (100.0 * VELOCITY_MASS_AVATAR_MASS).to_bits(),
        "the {} run's llGetMassMKS is {} and not a hundred times the wearer's {}",
        run.name,
        run.float(2, "mks"),
        VELOCITY_MASS_AVATAR_MASS
    );
    assert_eq!(
        VELOCITY_MASS_AVATAR_MASS.to_bits(),
        ferroan_physics::mass_for(ferroan_physics::DEFAULT_AVATAR_SIZE).to_bits(),
        "the wearer's recorded mass is not what Ferroan computes for the same \
         box, so one side has moved off the pin's own constant"
    );
    assert_eq!(
        run.float(3, "om-root").to_bits(),
        0.0f32.to_bits(),
        "the {} run's llGetObjectMass of the worn root is {} and not the group's \
         own zero, which is what the pin's sum over an actor-less pair answers",
        run.name,
        run.float(3, "om-root")
    );
    assert_eq!(
        run.float(5, "om-nil").to_bits(),
        0.0f32.to_bits(),
        "the {} run's llGetObjectMass of the zero key is {} and not zero",
        run.name,
        run.float(5, "om-nil")
    );
    assert_eq!(
        run.float(4, "om-wearer").to_bits(),
        wearer_mass.to_bits(),
        "the {} run's llGetObjectMass of the wearer's key is {} and not {}",
        run.name,
        run.float(4, "om-wearer"),
        wearer_mass
    );
}

/// The `worn` section: a standing wearer, and the three reads an attachment takes
/// for it. Every one of the six lines is byte for byte the pin's, the wearer's
/// mass included — the one number in this file a recorded literal and a computed
/// one meet, tied in both directions by [`assert_recorded_worn_lines`].
///
/// What the section witnesses is the **return at 2377**: `llGetMass` answers the
/// wearer and never reaches the group's sum at 2378, so the group's own zero is
/// stated as a note line beside the wearer's mass and the two are different
/// numbers in the same run. A handler that answered the group for a worn group —
/// which is what every one of the four sections above answers — fails here on
/// `mass` and on `mks`, its hundredfold, and on nothing else: `om-wearer` asks
/// the wearer's own key, which names no part, so it takes the presence arm of
/// `llGetObjectMass` whatever the group's worn state is.
#[test]
fn the_worn_section_matches_the_phlox_recording() {
    let recording = velocity_mass_recording();
    let section = recording.section("worn");
    let worn = Uuid::from_u128(VELOCITY_MASS_ROOT_KEY);
    let frame = velocity_mass_worn_rig(
        vec![velocity_mass_group(vec![velocity_mass_worn_part(&[
            VELOCITY_MASS_ITEM_WORN,
        ])])],
        worn,
    )
    .0;
    let run = section.run("worn");
    run.assert_script();
    assert_eq!(
        run.note_labels(),
        ["worn", "wearer-mass", "wearer-vel", "group-mass"],
        "the worn section states a rig this test does not read"
    );
    assert!(
        run.note_flag("worn"),
        "the recording's own rig does not answer as an attachment"
    );
    assert_eq!(
        run.note_float("wearer-mass").to_bits(),
        VELOCITY_MASS_AVATAR_MASS.to_bits(),
        "the recording's wearer-mass line is not the pin's own default avatar mass"
    );
    assert_eq!(run.note_vector("wearer-vel"), VELOCITY_MASS_WEARER_VELOCITY);
    assert_eq!(
        run.note_float("group-mass"),
        0.0,
        "the recording's group-mass line is not zero, so the wearer's mass and \
         the group's would be the same number and the section would witness \
         nothing"
    );
    assert_recorded_worn_lines(run, VELOCITY_MASS_AVATAR_MASS);

    let (says, notes) = start_velocity_mass_script(
        &frame,
        worn,
        VELOCITY_MASS_ITEM_WORN,
        velocity_mass_input("worn"),
    );
    assert_run_says("worn", &says, &run.says);
    assert_run_says("worn sink", &notes, &run.says);
}

/// The `worn-link` section: the row's "a linked part of the attachment", with the
/// script running in a member of the worn group.
///
/// The three attachment branches read `m_host.ParentGroup`, the group and not the
/// part (`LSLSystemAPI.cs` 2118-2120, 2375-2377), so the child answers its wearer
/// exactly as the root does — and `om-root` from the child still asks a part of
/// the same group and answers the group's mass, which for an actor-less pair is
/// zero and **not** the wearer's. That asymmetry is the whole of the section: a
/// handler that resolved the wearer off the calling part's own key, or that
/// answered `llGetObjectMass` of a worn group's member with the wearer's mass,
/// fails here on `om-root`.
#[test]
fn the_worn_link_section_matches_the_phlox_recording() {
    let recording = velocity_mass_recording();
    let section = recording.section("worn-link");
    let worn = Uuid::from_u128(VELOCITY_MASS_ROOT_KEY);
    let child = Uuid::from_u128(VELOCITY_MASS_CHILD_KEY);
    let mut group = velocity_mass_group(vec![
        velocity_mass_worn_part(&[]),
        velocity_mass_worn_child(&[VELOCITY_MASS_ITEM_WORN_LINK]),
    ]);
    // The linkset's own root is the first part, as the admission reads it, and
    // the child's link number is what makes it a member rather than a second
    // group — the state `LinkToGroup` leaves (`VelocityMass.cs` 700-706).
    group.parts[0].link_num = 1;
    let (frame, _root, _feed) = velocity_mass_worn_rig(vec![group], worn);
    let run = section.run("worn-link");
    run.assert_script();
    assert_eq!(
        run.note_labels(),
        ["worn", "wearer-mass", "group-mass"],
        "the worn-link section states a rig this test does not read"
    );
    assert!(run.note_flag("worn"));
    assert_eq!(
        run.note_float("wearer-mass").to_bits(),
        VELOCITY_MASS_AVATAR_MASS.to_bits()
    );
    assert_eq!(run.note_float("group-mass"), 0.0);
    assert_recorded_worn_lines(run, VELOCITY_MASS_AVATAR_MASS);

    let (says, notes) = start_velocity_mass_script(
        &frame,
        child,
        VELOCITY_MASS_ITEM_WORN_LINK,
        velocity_mass_input("worn-link"),
    );
    assert_run_says("worn-link", &says, &run.says);
    assert_run_says("worn-link sink", &notes, &run.says);
}

/// The `worn-seated` section: the wearer's velocity is the **seat's**, and this
/// is the one line in the six where the two candidates differ and the recording
/// says which it is.
///
/// `GetWorldVelocity` (`ScenePresence.cs` 1078-1086) asks `ParentPart` first and
/// answers `sitPart.ParentGroup.Velocity` — `SceneObjectGroup.Velocity`
/// (2019-2024) is its root part's velocity — and reaches the wearer's own
/// `Velocity` (875-888) only where `ParentPart` is null. The section states both
/// as note lines: `seat-vel 0 0 -1.25` and `wearer-vel -0.5 0.75 0`. The run's
/// `vel` line is the first.
///
/// So a handler that answered the wearer's own velocity — which is what the pin
/// answers for a standing wearer, and what four of the other five sections
/// record, the fifth recording the zero a worn id with no presence falls back
/// to — fails here on `vel` alone and by name. The seat is reached through
/// the frame's own sit door, [`TerrainFrame::sit_request`], the forwarded
/// `AgentRequestSit` (`LLClientView.cs` 9482-9486) the pin's
/// `PhysicsSitResponse` (3749) and the sit-target path (3923) also write
/// `ParentPart` from; a **ground** sit is not the same state and is not this
/// section's, because `SitGround` (1020) is a separate flag that sets no
/// `ParentPart`.
#[test]
fn the_worn_seated_section_matches_the_phlox_recording() {
    let recording = velocity_mass_recording();
    let section = recording.section("worn-seated");
    let worn = Uuid::from_u128(VELOCITY_MASS_ROOT_KEY);
    let seat = Uuid::from_u128(VELOCITY_MASS_SEAT_KEY);
    let seat_part = velocity_mass_seat_part();
    // The seat's stored velocity is tied to the recording's own line before it
    // is seeded, so a recording that carried the two vectors the other way round
    // would seed the seat wrongly and fail on the same line.
    assert_eq!(
        section.run("worn-seated").note_vector("seat-vel"),
        VELOCITY_MASS_SEAT_VELOCITY
    );
    assert_eq!(
        seat_part.velocity, VELOCITY_MASS_SEAT_VELOCITY,
        "the seat part is not seeded with the velocity the recording states"
    );
    let (frame, _root, feed) = velocity_mass_worn_rig(
        vec![
            velocity_mass_group(vec![seat_part]),
            velocity_mass_group(vec![velocity_mass_worn_part(&[
                VELOCITY_MASS_ITEM_WORN_SEATED,
            ])]),
        ],
        worn,
    );
    let wearer = Uuid::from_u128(VELOCITY_MASS_WEARER_KEY);
    frame.sit_request(wearer, seat, [0.0, 0.0, 0.0]).unwrap();
    // The sit landed, witnessed by the packet `SendSitResponse` (3483-3567)
    // answers the viewer with and by nothing else the frame puts in reach:
    // `TerrainFrame` exposes no handle on the scene, so the presence's own `seat`
    // record has no frame door, and the feed read is the one the link holds and
    // not a second one over the same board, which would see nothing. The pose read
    // is the barrier — the run loop answers a request only after it has drained
    // every post made before the call, and `sit_request` posts one. Without the
    // witness a sit the frame refused would answer the wearer's own velocity and
    // fail the `vel` line below for a reason no assertion here names.
    frame
        .presence(wearer)
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the wearer is a presence");
    assert!(
        feed.take_avatar_packets(usize::MAX)
            .iter()
            .any(|packet| matches!(packet, AvatarPacket::SitResponse(_))),
        "the sit answered no AvatarSitResponse, so the wearer is not seated on \
         the seat and the section's vel line would answer the wearer's own"
    );
    let run = section.run("worn-seated");
    run.assert_script();
    assert_eq!(
        run.note_labels(),
        ["worn", "seated", "seat-vel", "wearer-vel", "wearer-mass"],
        "the worn-seated section states a rig this test does not read"
    );
    assert!(run.note_flag("worn"));
    assert!(run.note_flag("seated"));
    assert_eq!(run.note_vector("seat-vel"), VELOCITY_MASS_SEAT_VELOCITY);
    assert_eq!(run.note_vector("wearer-vel"), VELOCITY_MASS_WEARER_VELOCITY);
    assert_ne!(
        VELOCITY_MASS_SEAT_VELOCITY, VELOCITY_MASS_WEARER_VELOCITY,
        "the two stand-in vectors are equal, so this section's vel line would \
         not tell the seat's read from the wearer's"
    );
    assert_eq!(
        run.note_float("wearer-mass").to_bits(),
        VELOCITY_MASS_AVATAR_MASS.to_bits()
    );
    assert_recorded_worn_lines(run, VELOCITY_MASS_AVATAR_MASS);

    let (says, notes) = start_velocity_mass_script(
        &frame,
        worn,
        VELOCITY_MASS_ITEM_WORN_SEATED,
        velocity_mass_input("worn-seated"),
    );
    assert_run_says("worn-seated", &says, &run.says);
    assert_run_says("worn-seated sink", &notes, &run.says);
}

/// The `worn-child` section: a child agent answers `0.01` to
/// `llGetObjectMass` and nothing else changes.
///
/// `LSLSystemAPI.cs` 2397's `if (sp.IsChildAgent) return 0.01f;` sits **ahead of**
/// the `sp.GetMass()` at 2398, so the child's own mass — the same `1.954922` the
/// attachment's `llGetMass` answers two lines earlier in the same run — is never
/// reached. The two lines together are the witness: a handler that answered the
/// presence's mass for a child, or that answered `0.01` to `llGetMass`, or that
/// read `Body::is_child` (which adds "or not yet arrived", `motion.rs` 652)
/// instead of `Body::child_agent` (642), fails here on one line or the other.
#[test]
fn the_worn_child_section_matches_the_phlox_recording() {
    let recording = velocity_mass_recording();
    let section = recording.section("worn-child");
    let worn = Uuid::from_u128(VELOCITY_MASS_ROOT_KEY);
    let (frame, _root, _feed) = velocity_mass_worn_rig(
        vec![velocity_mass_group(vec![velocity_mass_worn_part(&[
            VELOCITY_MASS_ITEM_WORN_CHILD,
        ])])],
        worn,
    );
    let wearer = Uuid::from_u128(VELOCITY_MASS_WEARER_KEY);
    frame.set_child(wearer, true).unwrap();
    let run = section.run("worn-child");
    run.assert_script();
    assert_eq!(
        run.note_labels(),
        ["worn", "child-agent", "wearer-mass"],
        "the worn-child section states a rig this test does not read"
    );
    assert!(run.note_flag("worn"));
    assert!(run.note_flag("child-agent"));
    assert_eq!(
        run.note_float("wearer-mass").to_bits(),
        VELOCITY_MASS_AVATAR_MASS.to_bits(),
        "the recording's wearer-mass line is the wearer's mass and not the \
         child agent's, which only llGetObjectMass answers"
    );
    // The child agent's own answer, which is the one line the six sections
    // disagree on.
    assert_recorded_worn_lines(run, VELOCITY_MASS_CHILD_AGENT_MASS);

    let (says, notes) = start_velocity_mass_script(
        &frame,
        worn,
        VELOCITY_MASS_ITEM_WORN_CHILD,
        velocity_mass_input("worn-child"),
    );
    assert_run_says("worn-child", &says, &run.says);
    assert_run_says("worn-child sink", &notes, &run.says);
}

/// The `worn-no-actor` section: the mass the wearer **last had**, and the two
/// runs that say so in one rig.
///
/// `GetMass` (`ScenePresence.cs` 6281-6291) answers `m_lastKnownMass` where the
/// presence holds no actor, and that field is written from the actor's own at
/// 6289 on every read and again at `RemoveFromPhysicalScene` 1828 on the way
/// out. The pin's first run fills it, its harness then takes the actor away, and
/// the second answers `1.954922` and not zero, with the velocity the stand-in
/// carried rather than the zero a removed actor leaves (`VelocityMass.cs`
/// 145-158).
///
/// The rig here cannot take the actor away, and not because no door does. Two
/// do. `Request::MakeChild` (`frame.rs` 14287) marks the wearer a child with it,
/// and a child answers `0.01` to `llGetObjectMass` (2397) where the recording's
/// second run answers the mass, so that door hides the section whatever the flag
/// does. `hold_for_arrival` (`frame.rs` 16376) is the other, and the one whose
/// state would answer the mass — it takes the actor with the flag **cleared**
/// (`set_child(false)` at 16379), so `get_mass` answers what `remove_actor`
/// lifted at 1962 — but it is reached only from `Request::Complete` (13518), the
/// door `TerrainFrame::complete_hop` (11287) sends, and that door lands a hop
/// rather than seating a wearer. This rig arrives through `Request::Arrive` and
/// never hops. So the rig's wearer arrives and holds its actor through both
/// runs, and the two answer the same six lines — which is what the recording says
/// of the pin's own two runs, whose difference is in the two field notes each
/// states. What the transition itself answers is
/// [`the_non_default_actor_mass_survives_the_removal`], on a scene built by hand
/// where the door exists, and with a mass that is not the default so a handler
/// answering a constant fails.
///
/// The section is the one place the two runs share a frame, and they can: the
/// wearer's velocity is written onto both its actor and its pose
/// ([`TerrainFrame::stored_velocity`]), so the tick that runs between the two —
/// the rig's frame ticks at `FRAME_TIME`, 0.0909 s — integrates the same number
/// and leaves it standing instead of resting the wearer. What the two runs differ
/// in is the **note** each states, and the notes ride the run rather than the
/// section for exactly this.
#[test]
fn the_worn_no_actor_section_matches_the_phlox_recording() {
    let recording = velocity_mass_recording();
    let section = recording.section("worn-no-actor");
    let worn = Uuid::from_u128(VELOCITY_MASS_ROOT_KEY);
    let items: Vec<u128> = (0..2)
        .map(|i| VELOCITY_MASS_ITEM_WORN_NO_ACTOR + i)
        .collect();
    let (frame, _root, _feed) = velocity_mass_worn_rig(
        vec![velocity_mass_group(vec![velocity_mass_worn_part(&items)])],
        worn,
    );
    let carried: Vec<&str> = section.runs.iter().map(|run| run.name.as_str()).collect();
    assert_eq!(
        carried,
        ["with-actor", "without-actor"],
        "the worn-no-actor section's runs are not the two this test replays"
    );
    let with = section.run("with-actor");
    let without = section.run("without-actor");
    assert_eq!(with.note_labels(), ["worn", "actor"]);
    assert_eq!(
        without.note_labels(),
        ["actor", "remembered-mass", "remembered-vel"]
    );
    assert_eq!(with.note("actor"), "VelocityMassAvatar");
    assert_eq!(
        without.note("actor"),
        "none",
        "the second run's rig still holds an actor, so it witnesses nothing the \
         first run does not"
    );
    assert_eq!(
        without.note_float("remembered-mass").to_bits(),
        VELOCITY_MASS_AVATAR_MASS.to_bits(),
        "the pin answers the mass the wearer last had and not zero"
    );
    assert_eq!(
        without.note_vector("remembered-vel"),
        VELOCITY_MASS_WEARER_VELOCITY,
        "the wearer's remembered velocity is not the one its stand-in carried"
    );
    assert_recorded_worn_lines(with, VELOCITY_MASS_AVATAR_MASS);
    assert_recorded_worn_lines(without, VELOCITY_MASS_AVATAR_MASS);

    for (ordinal, run) in [with, without].into_iter().enumerate() {
        let item = VELOCITY_MASS_ITEM_WORN_NO_ACTOR + ordinal as u128;
        replay_one_run(&frame, run, worn, item);
    }
}

/// The `worn-gone` section: a group whose `AttachedAvatar` names the key the
/// script also asks and the scene holds **no presence** for — the state a wearer
/// who has left leaves behind, and the one section of the ten a frame cannot
/// hold.
///
/// Every door that marks a group worn writes the presence-side list with it —
/// `client_on_object_attach`'s first gate refuses an agent with no presence
/// (`AttachmentsModule.cs` 1465-1470) and `attach_to_agent` writes both halves —
/// and the one door that would lift the presence leaves the group instead:
/// `RemoveClient` derez's every worn attachment of an agent that is **not** a
/// child (`frame.rs` 14857-14863, `Scene.cs` 4081-4083), so a root's worn group
/// is gone with its wearer and a child's is a state the pin's own logout path
/// does not leave. [`Scene::worn_wearer`] is therefore proved here on the state
/// the oracle's rig builds by hand — `VelocityMassWear`'s first two writes at
/// `VelocityMass.cs` 520-521, with the third at 523 deliberately left out — and
/// not through the frame.
///
/// What it witnesses is the pin's `??` on all three reads: `Vector3.Zero` at
/// 2120, `0f` at 2377 and `0f` at 2395 for the wearer's key. The recording's own
/// six lines are all zero, and the test ties each answer to them rather than to a
/// constant, so the fallback is the pin's and not chosen to pass.
#[test]
fn worn_gone_the_presence_absent_state() {
    let recording = velocity_mass_recording();
    let section = recording.section("worn-gone");
    let run = section.run("worn-gone");
    run.assert_script();
    assert_eq!(
        run.note_labels(),
        ["worn", "presence"],
        "the worn-gone section states a rig this test does not read"
    );
    assert!(run.note_flag("worn"));
    assert_eq!(
        run.note("presence"),
        "none",
        "the recording's rig resolved the gone worn id to a presence"
    );
    let wearer_key = Uuid::from_u128(VELOCITY_MASS_WEARER_KEY);
    let worn_key = Uuid::from_u128(VELOCITY_MASS_ROOT_KEY);
    let nil_key = Uuid::nil();

    let scene = object_scene(
        vec![velocity_mass_group(vec![velocity_mass_worn_part(&[])])],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    let root = scene
        .objects
        .root_of_uuid(worn_key)
        .expect("the worn group is admitted");
    // The pin's first two writes and not the third: `AttachedAvatar` and
    // `IsAttachment`, with `AddAttachment` left out because there is no wearer to
    // hold it (`VelocityMass.cs` 513-517).
    scene
        .objects
        .set_attachment(root, crate::attachments::LEFT_HAND_POINT);
    assert!(
        scene.objects.is_attachment(root),
        "the group is not marked worn, so the section proves nothing"
    );
    // The three handlers below reach the attachment branch and not their
    // null-group zeros: `describe` is the read each of them makes first, after
    // the owner resolves, and its `attachment` is the flag each one branches on.
    // Without this the section would pass on a scene that answered zero for the
    // wrong reason, and the contrast that makes it a witness — `the_worn_section`
    // and its four siblings answer `1.954922` to the same three calls on a rig
    // whose worn id **does** resolve — would be beside the point.
    let facts = scene
        .objects
        .describe(root)
        .expect("the worn group is described");
    assert!(
        facts.attachment,
        "the group is not described as an attachment, so the three handlers \
         answer their null-group zeros and this section proves nothing"
    );
    assert_eq!(
        facts.root_local_id, root,
        "the described part is not the group's root, which is what the pin's \
         `group.AttachedAvatar` names"
    );
    assert!(
        scene.presences.is_empty(),
        "the scene holds a presence, and this section is the one where it holds none"
    );

    let call = |owner: Uuid, texts: Vec<Vec<u8>>| SceneCall {
        func: 0,
        session: SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(owner),
        item: None,
        args: SceneArgs {
            texts,
            ..SceneArgs::default()
        },
    };
    let host = call(worn_key, Vec::new());
    assert_eq!(
        scene.scene_get_vel(&host, None),
        SceneAnswer::Value(SceneValue::Vector([0.0; 3])),
        "llGetVel answered the wearer's velocity where the worn id names no \
         presence: the pin's `?? Vector3.Zero` at 2120"
    );
    assert_eq!(
        scene.scene_get_mass(&host, None),
        SceneAnswer::Value(SceneValue::Float(0.0)),
        "llGetMass answered the group's sum where the worn id names no presence: \
         the pin returns at 2377 with `?? 0f` and never reaches 2378"
    );
    assert_eq!(
        scene.scene_get_mass_mks(&host, None),
        SceneAnswer::Value(SceneValue::Float(0.0)),
        "llGetMassMKS is a hundred times llGetMass and answers the same fallback"
    );
    for (key, recorded) in [
        (worn_key, run.float(3, "om-root")),
        (wearer_key, run.float(4, "om-wearer")),
        (nil_key, run.float(5, "om-nil")),
    ] {
        assert_eq!(
            scene.scene_get_object_mass(&call(worn_key, vec![key.to_string().into_bytes()]), None),
            SceneAnswer::Value(SceneValue::Float(recorded)),
            "llGetObjectMass of {} answered something other than the {} the \
             recording says",
            key,
            if key == worn_key {
                "om-root"
            } else if key == wearer_key {
                "om-wearer"
            } else {
                "om-nil"
            }
        );
    }
    // Every one of the six recorded lines is zero, which is the whole of the
    // section and the reason the three fallbacks above are the only answers it
    // can witness.
    for (index, label) in VELOCITY_MASS_WORN_LABELS.iter().copied().enumerate() {
        let want = match label {
            "vel" => run.vector(index, label),
            _ => [run.float(index, label); 3],
        };
        assert_eq!(
            want, [0.0; 3],
            "the recording's {label} line is not zero, so this section's {} \
             fallbacks are not the only answers it holds",
            label
        );
    }
}

/// The mass transition on a **non-default** actor mass, which the recording's
/// worn sections cannot witness: a handler answering a constant, and one that
/// loses the update on the way out, both pass all six of them.
///
/// `GetMass` (`ScenePresence.cs` 6281-6291) answers the actor's mass while the
/// presence holds one and `m_lastKnownMass` (569) from then on, and the
/// actor's own mass is not a constant but its wearer's appearance's product:
/// `AddToPhysicalScene` (5550-5552) hands `Appearance.AvatarBoxSize` to
/// `AddAvatar`, and `JoltCharacter`'s constructor (108) computes
/// `_mass = MassFor(size)` over that box. The pin's own harness for the first
/// arm installs `new Weighted(AvatarMass)` — `AvatarMass = 70f` at
/// `MassScopeTests.cs` 29 — through the `PhysicsActor` property's private
/// setter (`MassScopeTests.AnAttachmentReportsTheWearersMass`, 82-98), which
/// no production path can do; a production path's non-default mass is a
/// wearer whose stored height is not the default's, and the number it answers
/// is `MassFor` (`JoltCharacter.cs` 134) over the box
/// `AvatarAppearance.SetSize` (488-514) builds from that height. This test
/// arrives its wearer at 1.50 m and takes the review round's reference for the
/// result — 1.5539124, computed by calling the pin's own `MassFor` — where a
/// create that ignored the wearer's height would write the default `1.954922`
/// (`JoltCharacter.DefaultAvatarMass`, 125) for every wearer. The recording's
/// rig installs a stand-in through the same setter but never adds it to the
/// physics scene, so taking it away remembers nothing and every worn section
/// answers the default (`VelocityMass.cs` 152-158) — a number a handler can
/// answer without reading anything.
///
/// The scene is built by hand for the reason `worn-gone` is and one of its own:
/// neither frame door that takes a wearer's actor away sets up what this test
/// reads. `Request::MakeChild` (`frame.rs` 14287) marks the wearer a child with
/// it, and a child answers `0.01` to `llGetObjectMass` (2397) — the arm beside
/// the one under test, which would hide it. `hold_for_arrival` (`frame.rs`
/// 16376) takes the actor with the flag cleared, so it does answer the mass
/// [`Avatar::add_actor`] installed, but it is reached only from
/// `Request::Complete` (13518) and that door lands a hop rather than seating a
/// wearer. The wearer here is set to the constructor stage directly; the
/// arrival itself runs through the door `Request::Arrive` uses, with the
/// viewer attached at the non-default height — no appearance changes while the
/// actor runs.
#[test]
fn the_non_default_actor_mass_survives_the_removal() {
    /// The review round's reference for a 1.50 m wearer: `MassFor`
    /// (`JoltCharacter.cs` 134) over the box `AvatarAppearance.SetSize`
    /// (488-514) builds from the stored height — 1.5 with `AVBOXAJUST`'s 0.2
    /// added, `AVBOXMINZ`'s 1.2 floor not reached, width and depth the
    /// appearance's 0.45 and 0.6: `[0.45, 0.6, 1.7]`. The review computed it
    /// by calling the pin's own `MassFor`; [`ferroan_physics::mass_for`] of
    /// the same box agrees bit for bit, as the default box's `1.954922`
    /// (`VELOCITY_MASS_AVATAR_MASS` above) does.
    const SHORT_AVATAR_MASS: f32 = 1.5539124;
    /// The stored height under test, `AvatarAppearance.AvatarHeight`, the Z of
    /// `AvatarSize`: 1.50 m, a wearer the pin's default size does not describe.
    const SHORT_AVATAR_HEIGHT: f32 = 1.5;

    let wearer = Uuid::from_u128(VELOCITY_MASS_WEARER_KEY);
    let worn = Uuid::from_u128(VELOCITY_MASS_ROOT_KEY);
    let mut scene = object_scene(
        vec![velocity_mass_group(vec![velocity_mass_worn_part(&[])])],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    let root = scene
        .objects
        .root_of_uuid(worn)
        .expect("the worn group is admitted");
    // `AttachmentsModule.cs` 1144-1152's three writes: the first two on the
    // group, the third on the wearer's list, which is what [`Scene::wearer_of`]
    // reads and so what the attachment branch resolves through.
    scene
        .objects
        .set_attachment(root, crate::attachments::LEFT_HAND_POINT);
    scene.presences.insert(
        wearer,
        Avatar::new(wearer, pose_at([128.0, 128.0, 25.0]), false, serials()),
    );
    scene
        .presences
        .get(&wearer)
        .expect("the wearer's presence")
        .attachments
        .add(PresenceAttachment {
            root_local_id: root,
            uuid: worn,
            point: crate::attachments::LEFT_HAND_POINT,
        });
    // The wearer's viewer, attached at the stored height the pin's
    // `AddToPhysicalScene` reads for the box it hands `AddAvatar`
    // (`ScenePresence.cs` 5550-5552): 1.50 m, the review's non-default wearer.
    // The attach precedes the arrival, as the login's does, and nothing changes
    // the appearance while the actor runs.
    open_stored_viewer_with_height(&mut scene, wearer, SHORT_AVATAR_HEIGHT);

    let call = |texts: Vec<Vec<u8>>| SceneCall {
        func: 0,
        session: SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(worn),
        item: None,
        args: SceneArgs {
            texts,
            ..SceneArgs::default()
        },
    };
    let by_key = call(vec![wearer.to_string().into_bytes()]);
    // The three reads the wearer's mass reaches, each through the handler the
    // script's call arrives at: `llGetMass` of the attachment (2376-2377),
    // `llGetMassMKS` over it (2381) and `llGetObjectMass` of the wearer's key
    // (2398).
    let reads = |scene: &Scene| -> [f32; 3] {
        let float = |answer: SceneAnswer| match answer {
            SceneAnswer::Value(SceneValue::Float(mass)) => mass,
            other => panic!("the read answered something other than a float: {other:?}"),
        };
        [
            float(scene.scene_get_mass(&call(Vec::new()), None)),
            float(scene.scene_get_mass_mks(&call(Vec::new()), None)),
            float(scene.scene_get_object_mass(&by_key, None)),
        ]
    };

    // The constructor's stage, which is what `Request::Pose` leaves behind: a
    // child with no actor, `ScenePresence.cs` 1185. [`Avatar::new`] writes no
    // mass and `Body::new` holds an actor for a direct step, so the two writes
    // the pin's constructor and its login hold make are the ones this mirrors.
    // `llGetMass` of the attachment has no child arm and answers the presence's
    // own zero — no actor and no remembered mass (6281-6291) — while
    // `llGetObjectMass` answers the child's `0.01` (2397). No create-time
    // constant is carried at this stage: the actor's mass is computed from the
    // wearer's stored height when the arrival below runs.
    {
        let avatar = scene.presences.get_mut(&wearer).expect("the wearer");
        avatar.body.set_child(true);
        avatar.body.set_actor(false);
    }
    assert_eq!(
        reads(&scene),
        [0.0, 0.0, VELOCITY_MASS_CHILD_AGENT_MASS],
        "a presence the constructor built answered a mass, or the child arm did \
         not answer it"
    );

    // `MakeRootAgent` (1435, the write at 1484 and the call `CompleteMovement`
    // makes at 2375) clearing the flag, and `AddToPhysicalScene` (5527-5561)
    // installing the actor with the mass computed over the box `SetSize`
    // (488-514) builds from the stored height — run through the door
    // `Request::Arrive` uses: the arm reads the height off the attached
    // viewer's look, `arrive_at_rest` hands it to [`Avatar::add_actor`], and
    // the wearer answers the review's 1.50 m reference, not the default a
    // create ignoring the height writes for every wearer.
    let (reply, _pose) = pending();
    assert!(answer(
        Request::Arrive {
            agent: wearer,
            pose: pose_at([128.0, 128.0, 25.0]),
            look_at: VELOCITY_MASS_LOOK_AT,
            active_group: None,
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert_eq!(
        reads(&scene),
        [
            SHORT_AVATAR_MASS,
            100.0 * SHORT_AVATAR_MASS,
            SHORT_AVATAR_MASS
        ],
        "the attachment did not answer the actor's mass, or `llGetObjectMass` \
         answered the presence arm something other than it"
    );
    assert_ne!(
        SHORT_AVATAR_MASS, VELOCITY_MASS_AVATAR_MASS,
        "the mass under test is the recording's default, so a handler answering \
         a constant passes this test too"
    );

    // `RemoveFromPhysicalScene` (1821-1836), the second writer of
    // `m_lastKnownMass`: a positive mass stays behind and `GetMass` answers it
    // while the actor is gone. A handler that cleared the mass on the way out,
    // or that kept answering the actor's number after the actor left, fails here.
    scene
        .presences
        .get_mut(&wearer)
        .expect("the wearer")
        .remove_actor();
    assert_eq!(
        reads(&scene),
        [
            SHORT_AVATAR_MASS,
            100.0 * SHORT_AVATAR_MASS,
            SHORT_AVATAR_MASS
        ],
        "the wearer lost the mass it had when its actor went"
    );
    assert!(
        !scene.presences[&wearer].body.has_actor(),
        "the wearer still holds an actor, so this is not the state the section \
         records"
    );
}

/// The same door at every branch of the box a wearer's height builds, each
/// figure read out of the pin's own recorded run rather than recomputed.
///
/// [`the_non_default_actor_mass_survives_the_removal`] arrives one wearer at
/// 1.50 m, which lies in the linear span of `AvatarAppearance.SetSize` and
/// reaches neither its clamp nor its floor, and the two `arrive_at_rest(.., 0.0)`
/// call sites in `frame.rs` are a culling test and a parcel test that assert
/// nothing about mass. This walks the branches the review named — at and below
/// the 0.1 clamp, under the 1.2 floor, the linear span, the upper clamp and a
/// height past it, and the zero and non-finite arms — through the same
/// production path, so each answers the mass its own box gives and not the
/// default a create ignoring the height writes for every wearer.
///
/// The expected box is the pin's. `fixtures/sit-height/heights.txt` is written
/// by `tools/sit-height-oracle`, which compiles the pin's `AvatarAppearance`
/// and runs its `SetSize` over that grid at the revision the fixture header
/// names (Pin10, `7dbaf74dd6`); the C# is `AvatarAppearance.cs` 488-514 over
/// `ScenePresence.cs` 5540-5542 and 5550-5552. The step from that box to a
/// mass is [`ferroan_physics::mass_for`], the port of `JoltCharacter.MassFor`
/// (`JoltCharacter.cs` 134-138 over `DefaultAvatarMass` 125), which
/// `crates/ferroan-physics/src/character_oracle.rs` pins hex for hex against
/// the twelve `MassFor` figures `fixtures/jolt-file/character/result.txt`
/// records, the default avatar box among them. Both links are therefore the
/// pin's and neither is a figure this file transcribed; what is left to this
/// test is the composition — that [`Avatar::add_actor`] scales over the box the
/// wearer's stored height builds, and that the three reads answer it.
///
/// The zero and non-finite arms answer the recording's own literal,
/// [`VELOCITY_MASS_AVATAR_MASS`]: the pin substitutes 1.9 (5540-5542), whose
/// box is `DEFAULT_AVATAR_SIZE`, whose mass is the `wearer-mass 1.954922` line
/// `fixtures/script-oracle/velocity-mass.txt` records from compiled Pin10 C#
/// through the worn-attachment branch of `llGetMass`. A non-finite height takes
/// that default here and not at the pin, which carries its NaN through (D210).
#[test]
fn the_wearer_mass_follows_the_box_at_every_branch_of_the_clamp() {
    /// The scene, the worn group, the wearer and its viewer at `height`, the
    /// constructor stage, and the arrival through the door `Request::Arrive`
    /// uses: the three reads the wearer's mass reaches, each through the
    /// handler the script's call arrives at, as the test above takes them.
    fn arrived_mass_at(height: f32) -> [f32; 3] {
        let wearer = Uuid::from_u128(VELOCITY_MASS_WEARER_KEY);
        let worn = Uuid::from_u128(VELOCITY_MASS_ROOT_KEY);
        let mut scene = object_scene(
            vec![velocity_mass_group(vec![velocity_mass_worn_part(&[])])],
            crate::culling::settings(false, false, 5000.0, 32.0),
        );
        let root = scene
            .objects
            .root_of_uuid(worn)
            .expect("the worn group is admitted");
        // `AttachmentsModule.cs` 1144-1152's three writes, as the test above
        // makes them: two on the group, the third on the wearer's list, which
        // is what [`Scene::wearer_of`] reads.
        scene
            .objects
            .set_attachment(root, crate::attachments::LEFT_HAND_POINT);
        scene.presences.insert(
            wearer,
            Avatar::new(wearer, pose_at([128.0, 128.0, 25.0]), false, serials()),
        );
        scene
            .presences
            .get(&wearer)
            .expect("the wearer's presence")
            .attachments
            .add(PresenceAttachment {
                root_local_id: root,
                uuid: worn,
                point: crate::attachments::LEFT_HAND_POINT,
            });
        open_stored_viewer_with_height(&mut scene, wearer, height);

        let call = |texts: Vec<Vec<u8>>| SceneCall {
            func: 0,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(worn),
            item: None,
            args: SceneArgs {
                texts,
                ..SceneArgs::default()
            },
        };
        let by_key = call(vec![wearer.to_string().into_bytes()]);
        let reads = |scene: &Scene| -> [f32; 3] {
            let float = |answer: SceneAnswer| match answer {
                SceneAnswer::Value(SceneValue::Float(mass)) => mass,
                other => panic!("the read answered something other than a float: {other:?}"),
            };
            [
                float(scene.scene_get_mass(&call(Vec::new()), None)),
                float(scene.scene_get_mass_mks(&call(Vec::new()), None)),
                float(scene.scene_get_object_mass(&by_key, None)),
            ]
        };
        // The constructor stage, which is what `Request::Pose` leaves behind: a
        // child with no actor, `ScenePresence.cs` 1185.
        {
            let avatar = scene.presences.get_mut(&wearer).expect("the wearer");
            avatar.body.set_child(true);
            avatar.body.set_actor(false);
        }
        let (reply, _pose) = pending();
        assert!(answer(
            Request::Arrive {
                agent: wearer,
                pose: pose_at([128.0, 128.0, 25.0]),
                look_at: VELOCITY_MASS_LOOK_AT,
                active_group: None,
                reply,
            },
            &mut scene,
            None,
            &[],
            0,
            no_physics(),
            None,
        ));
        reads(&scene)
    }

    // The pin's recorded grid, height to box Z, read at run time rather than
    // transcribed: the same file `tools/sit-height-oracle` writes and
    // `cargo xtask sit-height verify` compares against the pin.
    let fixture = include_str!("../../../../../fixtures/sit-height/heights.txt");
    let pinned: Vec<(f32, f32)> = fixture
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .map(|line| {
            let mut columns = line.split(' ');
            let mut number = |name: &str| -> f32 {
                columns
                    .next()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or_else(|| panic!("the {name} column of {line:?}"))
            };
            let height = number("height");
            let box_z = number("box");
            (height, box_z)
        })
        .collect();
    let box_of = |height: f32| -> [f32; 3] {
        let (_, box_z) = pinned
            .iter()
            .find(|(row, _)| *row == height)
            .unwrap_or_else(|| panic!("the pin's grid carries no {height} row"));
        [0.45, 0.6, *box_z]
    };

    // The branches the review named. Each answers the mass its own recorded
    // box gives; the comment says which branch the row is in, so a figure that
    // stops being the one the branch produces fails here by name.
    for (height, why) in [
        (0.05, "below the 0.1 clamp, so the 1.2 floor masks it"),
        (0.1, "at the 0.1 clamp"),
        (0.5, "under the 1.2 floor"),
        (2.5, "in the linear span"),
        (32.0, "at the 32 clamp"),
        (40.0, "past the 32 clamp"),
    ] {
        let box_size = box_of(height);
        let expected = ferroan_physics::mass_for(box_size);
        assert_eq!(
            arrived_mass_at(height),
            [expected, 100.0 * expected, expected],
            "a {height} m wearer ({why}) did not answer the mass its recorded \
             box {box_size:?} gives"
        );
    }

    // The zero and non-finite arms: the pin's 1.9 default, whose box is
    // `DEFAULT_AVATAR_SIZE` and whose mass is the recording's literal.
    for height in [0.0, f32::NAN] {
        assert_eq!(
            arrived_mass_at(height),
            [
                VELOCITY_MASS_AVATAR_MASS,
                100.0 * VELOCITY_MASS_AVATAR_MASS,
                VELOCITY_MASS_AVATAR_MASS
            ],
            "a {height} m wearer did not take the pin's 1.9 default (5540-5542)"
        );
    }
    assert_eq!(
        ferroan_physics::mass_for(ferroan_physics::DEFAULT_AVATAR_SIZE),
        VELOCITY_MASS_AVATAR_MASS,
        "the recording's literal is not the default box's mass, so the two \
         witnesses above are not the same number"
    );

    // The mass under test is not the default's in either direction the clamp
    // reaches, or a create ignoring the wearer's height would answer it and
    // pass every row above.
    for (box_z, why) in [(1.2, "the floored box"), (32.2, "the clamped box")] {
        assert_ne!(
            ferroan_physics::mass_for([0.45, 0.6, box_z]),
            VELOCITY_MASS_AVATAR_MASS,
            "{why} answers the default mass, so that branch is not witnessed"
        );
    }
}

/// The login hold: the window between the constructor and `CompleteMovement`,
/// and the one of this item's two FIXes that is about a flag and not a mass.
///
/// `ScenePresence` sets `IsChildAgent = true` in its constructor (1185) and
/// `MakeRootAgent` clears it (1484), the write `CompleteMovement` reaches at
/// 2375, so a script already in the region reads an incoming avatar as a child
/// until its movement completes and `llGetObjectMass` of its key answers `0.01`
/// (2397). The review reproduced that on a paused Pin10 login. `Request::Pose`
/// left the flag at `Body::new`'s `false` (`motion.rs` 473) while dropping the
/// actor, so the bare `child_agent` read the presence arm takes answered the
/// default mass for as long as the hold lasted; `docs/found/Q515.md` records the
/// same gap on the save-appearance call, which asks the flag through
/// `Body::is_child` and so never saw it.
///
/// The witness is [`TerrainFrame::presence_rows`]'s `child` field, which is
/// `ScenePresence.IsChildAgent` (1001) and the filter the pin's own agent list
/// applies, read at both stages: a child before the arrival and a root after
/// it. The number the child arm answers is the recording's `worn-child` line,
/// which [`the_worn_child_section_matches_the_phlox_recording`] replays, so the
/// two ends of the window are both the pin's.
#[test]
fn the_login_hold_is_a_child_agent_until_the_arrival_promotes_it() {
    let (frame, _feed) = velocity_mass_worn_viewer(Vec::new());
    let wearer = Uuid::from_u128(VELOCITY_MASS_WEARER_KEY);
    let is_child = |frame: &TerrainFrame| -> bool {
        frame
            .presence_rows(None)
            .unwrap()
            .blocking_wait()
            .unwrap()
            .rows
            .into_iter()
            .find(|row| row.uuid == wearer)
            .unwrap_or_else(|| panic!("the frame holds no presence for {wearer}"))
            .child
    };

    login(&frame, wearer, velocity_mass_wearer_pose());
    assert!(
        is_child(&frame),
        "a presence the constructor built reads as a root, so `llGetObjectMass` \
         of its key answers the default mass where the pin answers 0.01 (2397)"
    );

    frame
        .arrive(wearer, velocity_mass_wearer_pose(), VELOCITY_MASS_LOOK_AT)
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert!(
        !is_child(&frame),
        "`CompleteMovement` did not promote the presence `MakeRootAgent` made \
         root (1484, reached at 2375)"
    );
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn velocity_mass_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
