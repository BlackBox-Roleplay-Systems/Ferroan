// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q465's nine velocity and mass readouts (the P4.G8.2 row) against the pin:
//! `fixtures/script-oracle/velocity-mass.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here through the
//! frame's own region-start path — the entry the production region start runs,
//! as the inertia and scale replays — one frame per section, save the `body`
//! section, whose three runs need two kinds of frame and are replayed below.
//!
//! Three of the four sections replay **byte for byte**, and the fourth cannot,
//! for one reason that shapes the whole recording. The oracle's harness runs no
//! live physics: it gives a part a `NullPhysicsActor` stand-in and records what
//! the pin's getters answer from it. Three of the sections leave that stand-in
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
//! The four `.lsl` inputs are the scripts the recording is of; every run's
//! `script` line ties it to its input by hash, and `velocity-mass.sha256` covers
//! the recording. Every said line's text is the recording's own LSL prelude's
//! (`tools/script-oracle/Program.cs` `ExactText` 758-775) — a sign, a
//! significand below 2^24 and a power of two — so `velocity_mass_exact` decodes
//! it back to the float it names without a round trip through a formatter, while
//! the four field lines are spelled by the harness's own C# `F` (`Program.cs`
//! 492) and parse as plain decimals.

use super::*;
use ferroan_scripting::RegionNote;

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

/// One recorded run: its name, the script's hash, the bytes it said and the
/// queue it left.
struct VelocityMassRun {
    name: String,
    script: String,
    says: Vec<Vec<u8>>,
    queue: usize,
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
        4,
        "the recording holds four sections, not {}",
        sections.len()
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
