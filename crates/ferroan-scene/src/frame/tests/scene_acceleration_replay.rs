// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q934's (P4.G8.2b) `llGetAccel` recording replayed against the pin:
//! `fixtures/script-oracle/acceleration.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here through the
//! frame's own region-start path — the entry the production region start runs,
//! as [`velocity_mass_replay`] — one frame per section.
//!
//! [`velocity_mass_replay`]: self::velocity_mass_replay
//!
//! Every one of the five sections replays **byte for byte**, and the reason is
//! the one [`self::velocity_mass_replay`] has to argue around for its `weight`
//! section: the pin's harness holds the basic physics module and not Jolt, so no
//! number in this recording is a body's. Both vectors in it are literals the
//! pin's own tests state — `(1, 2, -3)` at `PhysicsStatusAndReadoutTests.cs` 270
//! and 279, and `(0, 0, 5)` at 290 and 291 — and neither is a figure a physics
//! engine computed, so neither has to be matched by relation. What a Jolt figure
//! would look like is proved beside this file, in
//! [`acceleration_worker`](self::acceleration_worker) at the scene's own handler
//! and in [`scene_acceleration`](self::scene_acceleration) at the call, against
//! the band the pin's native `A_falling_prim_accelerates_down_and_a_resting_one_
//! does_not` (`PrimAccelerationTests.cs` 29-59) gives.
//!
//! Every section replays in a frame whose `CollidablePrims` is **off**, so no
//! part is placed in the worker and [`StoredScene::holds_actor`] answers false
//! for every one of them: the handler then answers the stored
//! [`ObjectPart::acceleration`], which is the route the pin's own getter takes
//! wherever `actor != null && actor.IsPhysical` fails (`SceneObjectPart.cs`
//! 1128-1133). Four of the five sections are in that route on the pin's side
//! too, their actors being stand-ins this recording builds; the fifth's is the
//! basic module's own `BasicPhysicsPrim`, whose `IsPhysical` is hard-coded false
//! with a swallowing setter (`BasicPhysicsPrim.cs` 85-89). A worker-backed frame
//! would answer the body the region placed instead, and at the first heartbeat
//! that body's drained figure is gravity's and not any of the three below.
//!
//! The sections and what each one reddens:
//!
//! - rest: the part with no `PrimFlags.Physics`, whose actor the basic physics
//!   module installed and which does not answer `IsPhysical` — the getter's
//!   `actor != null && actor.IsPhysical` arm failing at its second conjunct,
//!   which the recording states as `actor BasicPhysicsPrim`. Ferroan's frame
//!   holds no actor at all in the same place, so the two rigs fail the arm
//!   differently and agree on the answer, both falling through to a cache that
//!   was never refreshed. Ferroan answers the stored [`ObjectPart::acceleration`]
//!   seeded here at the zero a rezzed part carries, so the section says
//!   `<+0,+0,+0>` on both sides. A handler that answered the worker's figure with
//!   no worker to ask, or that failed the call instead of answering, goes red on
//!   the one said line.
//! - body: `PrimFlags.Physics` and the pin's `(1, 2, -3)`. This is the section
//!   the other four are read against: it says the rig, the script, the binding
//!   and the handler all reach a value at all, so every zero below is a gate's
//!   and not a handler that answers zero everywhere. Seeded on the stored part
//!   because the frame holds no worker; the physical route itself is
//!   [`scene_acceleration`](self::scene_acceleration)'s first test, which asks
//!   the same call with a worker attached and takes the pin's falling band.
//! - nonphysical: the same part and the same flag with the stand-in's
//!   `IsPhysical` false, answering the cache the pin never refreshed — zero, and
//!   the recording states `physical 0`, `actor-accel 1 2 -3` and
//!   `host-accel 0 0 0` beside it so the reader can see the actor held a value
//!   and the getter declined it. Ferroan's two sources are not the pin's two:
//!   `m_acceleration` is a runtime field the pin never loads
//!   (`SceneObjectPart.cs` 382, no initialiser) while `ObjectPart::acceleration`
//!   is the stored column the three backends read (`objects.rs` 1220, 2142,
//!   2911). For a part that has never been physical the two agree at zero, which
//!   is the state this section records; for a restored part carrying a nonzero
//!   column the pin answers zero and Ferroan answers the column, and that
//!   divergence is the brief's own "the stored value for a body that is not
//!   physical", stated in the module's doc and in
//!   [docs/found/Q465b.md](../../../../../docs/found/Q465b.md).
//! - child: a root and a linked child, the one script run from **each** of them.
//!   `root` answers `(1, 2, -3)` and `child` answers zero, with `child-accel
//!   0 0 5` and `root-accel 1 2 -3` stated beside the second. The two field
//!   lines are the witness and the child's stand-in is the reason for them: the
//!   pin's own `GetAccelInAChildIsZero` (275-283) gives the child no actor, so
//!   there the child's own acceleration is the cache's zero and dropping the
//!   `group.RootPart != m_host` gate at 2131 would leave the answer at zero
//!   either way. Here the child carries `(0, 0, 5)` on both sides — Ferroan's
//!   stored part holds it — so the gate is load-bearing and a handler that read
//!   the calling part anyway answers `0 0 5` where the recording says zero.
//! - attachment: a group worn on a presence, its root holding the physical
//!   stand-in the pin's own attachment test gives it and carrying `(0, 0, 5)`,
//!   stated as `host-accel 0 0 5` beside the run's zero. Ferroan's half of
//!   `IsAttachment` is the registry [`StoredScene::set_attachment`] writes, which
//!   the test marks before the run for the reason
//!   [`object_owners_replay`](self::object_owners_replay) gives: every door that
//!   marks a group worn in production also writes the presence-side list, and a
//!   replay that had to walk one would be recording the walk and not the read.
//!
//! The one `.lsl` input is the script all six runs share, and every run's
//! `script` line ties it to that input by hash. Every said line's text is the
//! recording's own LSL prelude's (`tools/script-oracle/Program.cs` `ExactText`
//! 765-779) — a sign, a significand below 2^24 and a power of two — so
//! [`acceleration_exact`] decodes it back to the float it names without a round
//! trip through a formatter, while the field lines are spelled by the harness's
//! own C# `F` (`Program.cs` 499) and parse as plain decimals.
//!
//! [`ObjectPart::acceleration`]: crate::ObjectPart::acceleration
//! [`StoredScene::holds_actor`]: crate::StoredScene::holds_actor
//! [`StoredScene::set_attachment`]: crate::StoredScene::set_attachment

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const ACCEL_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The quiet window the recording's own pump waits after a run settles, as the
/// velocity-mass replay's is: a run that says a second line later than the first
/// says it inside this window and the comparison sees both.
const ACCEL_SETTLE: Duration = Duration::from_millis(500);

/// The harness's placement, `Program.cs` 46's `PrimAt`, and the owner the
/// velocity-mass replay's parts carry: a part of the recording's owner, so the
/// scene call's owner resolves to it as it does on the pin.
const ACCEL_PRIM_AT: [f32; 3] = [12.5, 40.0, 23.0];
const ACCEL_OWNER: u128 = 0x2222;

/// Two of the recording's three keys, each the binding family's own number:
/// `llGetAccel` is 46501 of the 46500-46509 block Q465 left free for it, and the
/// child's is the one after it. The set's third, `…46503`, is the **wearer's**
/// presence on the pin and has no counterpart here: this replay holds no presence,
/// and `StoredScene::set_attachment` takes a root local id and a shape point and no
/// avatar (`stored_scene.rs` 12313), which is the group-side half of
/// `SceneObjectGroup.IsAttachment` and the half the frame's readers query.
const ACCEL_ROOT_KEY: u128 = 0x46501;
const ACCEL_CHILD_KEY: u128 = 0x46502;

/// `GetAccelReturnsThePhysicalObjectsAcceleration`'s and
/// `GetAccelInAChildIsZero`'s `Body.Accel` (`PhysicsStatusAndReadoutTests.cs`
/// 270 and 279): the figure the `body` and `child` roots carry and the `root`
/// run answers.
const ACCEL_BODY: [f32; 3] = [1.0, 2.0, -3.0];

/// `GetAccelInAnAttachmentIsZero`'s `Body.Accel` (290 and 291): the figure the
/// `child` section's child and the `attachment` section's root carry, and the one
/// both gates refuse.
const ACCEL_REFUSED: [f32; 3] = [0.0, 0.0, 5.0];

/// The installed call's part key and the column it is stood with
/// ([`the_installed_call_answers_the_worker_and_not_the_stored_column`]). The
/// key is outside the family's 46500-46509 block, which the oracle set claims
/// through `…46503` (`Acceleration.cs` 129, 133 and 138), and the column is a
/// vector no body drains to on either axis, so the worker's answer and the
/// cache's cannot be mistaken for one another.
const ACCEL_INSTALLED_KEY: u128 = 0x4671;
const ACCEL_INSTALLED_STORED: [f32; 3] = [7.0, -8.0, 9.0];

/// The sideways bound a box under gravity alone answers, restated from
/// [`scene_acceleration`](self::scene_acceleration)'s `ACCEL_READ_SIDEWAYS`: a
/// `const` in a test module is not in scope in its neighbour's. The pin's own
/// bound, in `PrimAccelerationTests.cs`'s falling case.
const ACCEL_INSTALLED_SIDEWAYS: f32 = 0.1;

/// How long the installed call waits for the frame's answer. The frame's loop
/// answers a request between its own frames, so this is a stall bound and not a
/// measurement; it is generous because the machine other lanes build on is busy.
const ACCEL_INSTALLED_WAIT: Duration = Duration::from_secs(30);

/// One running item per run, one block per section, so a section's parts each
/// hold exactly the item the section rezzes into them.
const ACCEL_ITEM_REST: u128 = 0x9340_0010;
const ACCEL_ITEM_BODY: u128 = 0x9340_0020;
const ACCEL_ITEM_NONPHYSICAL: u128 = 0x9340_0030;
const ACCEL_ITEM_CHILD_ROOT: u128 = 0x9340_0040;
const ACCEL_ITEM_CHILD_CHILD: u128 = 0x9340_0050;
const ACCEL_ITEM_WORN: u128 = 0x9340_0060;

/// The script every run of every section rezzes, as the recording's one input.
const ACCEL_SCRIPT: &str =
    include_str!("../../../../../fixtures/script-oracle/acceleration-read.lsl");

/// One recorded run: its name, the hash of the script it ran, the lines it said,
/// the queue it left and the field lines the section states after it.
///
/// `Debug` is here for the partition assertion the parser ends with, which names
/// the sections and their runs it found by value and not by count.
#[derive(Debug)]
struct AccelerationRun {
    name: String,
    script: String,
    says: Vec<Vec<u8>>,
    queue: usize,
    notes: Vec<(String, String)>,
}

impl AccelerationRun {
    /// The run's `script` line against the one input every run shares. A run
    /// whose text differed from the fixture would replay a script the recording
    /// is not of, and the hash is the only tie between the two.
    fn assert_script(&self) {
        assert_eq!(
            self.script,
            acceleration_sha256(ACCEL_SCRIPT.as_bytes()),
            "the {} run's script is not the fixture's",
            self.name
        );
    }

    /// One of the run's field lines, by label.
    fn note(&self, label: &str) -> &str {
        self.notes
            .iter()
            .find(|(seen, _)| seen == label)
            .unwrap_or_else(|| panic!("the {} run states no {label} line", self.name))
            .1
            .as_str()
    }

    /// One field line as a vector, spelled by the harness's C# formatter.
    fn note_vector(&self, label: &str) -> [f32; 3] {
        acceleration_decimal(self.note(label), label)
    }

    /// One field line as a flag.
    fn note_flag(&self, label: &str) -> bool {
        match self.note(label) {
            "1" => true,
            "0" => false,
            other => panic!(
                "the {} run's {label} line is {other}, not 0 or 1",
                self.name
            ),
        }
    }

    /// The run's one said line as a vector.
    fn vector(&self, label: &str) -> [f32; 3] {
        assert_eq!(
            self.says.len(),
            1,
            "the {} run said {} lines, the recording's script says one",
            self.name,
            self.says.len()
        );
        acceleration_say_vector(&self.says[0], label)
    }
}

/// One recorded section. `Debug` for the same partition assertion.
#[derive(Debug)]
struct AccelerationSection {
    name: String,
    runs: Vec<AccelerationRun>,
}

impl AccelerationSection {
    fn run(&self, name: &str) -> &AccelerationRun {
        self.runs
            .iter()
            .find(|run| run.name == name)
            .unwrap_or_else(|| {
                panic!(
                    "the {} section holds no {} run; it carries {}",
                    self.name,
                    name,
                    self.runs
                        .iter()
                        .map(|run| run.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
    }
}

/// The whole recording.
struct AccelerationRecording {
    sections: Vec<AccelerationSection>,
}

impl AccelerationRecording {
    fn section(&self, name: &str) -> &AccelerationSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| {
                panic!(
                    "the recording holds no {name} section; it carries {}",
                    self.sections
                        .iter()
                        .map(|section| section.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
    }
}

/// The recording's text and its digest, the digest asserted before a line of it
/// is read: a recording whose text had moved under the digest would replay
/// numbers nobody recorded.
fn acceleration_recording() -> AccelerationRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/acceleration.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/acceleration.sha256");
    assert_eq!(
        digest.trim(),
        acceleration_sha256(text.as_bytes()),
        "acceleration.sha256 does not cover acceleration.txt"
    );

    let mut sections: Vec<AccelerationSection> = Vec::new();
    let mut run: Option<AccelerationRun> = None;
    for line in text.lines() {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("the recording holds a line with no value: {line}"));
        match key {
            "pin" => assert_eq!(
                rest, ACCEL_PIN,
                "the recording is of another revision than REFERENCES.md pins"
            ),
            "section" => {
                assert!(run.is_none(), "a section opens inside a run");
                sections.push(AccelerationSection {
                    name: rest.to_owned(),
                    runs: Vec::new(),
                });
            }
            "engine" => assert_eq!(
                rest, "InWorldz.Phlox",
                "the recording was not made on the pinned Phlox engine"
            ),
            "run" => {
                let open = run.replace(AccelerationRun {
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
                let (channel, bytes) = acceleration_said(rest);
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
                assert_eq!(
                    closed.says.len(),
                    1,
                    "the {} run says {} lines, the recording's script says one",
                    closed.name,
                    closed.says.len()
                );
                sections
                    .last_mut()
                    .expect("a run outside a section")
                    .runs
                    .push(closed);
            }
            // The field lines a section states after the run they describe. They
            // ride the run rather than the section for the same reason the
            // velocity-mass replay's state lines do: the `child` section carries
            // two runs and only the second states them.
            "actor" | "physical" | "actor-accel" | "host-accel" | "child-accel" | "root-accel"
            | "worn" => {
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
    // The sections and their runs, as a partition and not a bare count: a section
    // whose runs grew and whose test did not name one of them is a run nobody
    // replayed, and equal lengths with every named run carried make the two sets
    // equal.
    assert_eq!(
        sections
            .iter()
            .map(|section| (
                section.name.as_str(),
                section
                    .runs
                    .iter()
                    .map(|run| run.name.as_str())
                    .collect::<Vec<_>>()
            ))
            .collect::<Vec<_>>(),
        vec![
            ("rest", vec!["read"]),
            ("body", vec!["read"]),
            ("nonphysical", vec!["read"]),
            ("child", vec!["root", "child"]),
            ("attachment", vec!["worn"]),
        ],
        "the recording's sections and their runs are not the five Q934 recorded: {sections:#?}"
    );
    AccelerationRecording { sections }
}

/// One said line: its channel and its bytes.
fn acceleration_said(rest: &str) -> (i32, Vec<u8>) {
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
/// round-trip formatter and not by the LSL prelude's (`Program.cs` `F` 499), so
/// it parses as a plain decimal float.
fn acceleration_decimal(rest: &str, what: &str) -> [f32; 3] {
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
/// (`tools/script-oracle/Program.cs` `ExactText` 765-779). The two vectors this
/// recording carries are `1`, `2`, `-3` and `0`, `0`, `5`, well inside the range
/// where `2f32.powi` is the exact power of two it names.
fn acceleration_exact(text: &str, what: &str) -> f32 {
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
fn acceleration_vector(text: &str, what: &str) -> [f32; 3] {
    let inner = text
        .strip_prefix('<')
        .and_then(|rest| rest.strip_suffix('>'))
        .unwrap_or_else(|| panic!("the {what} line's vector is not spelled as one: {text}"));
    let mut parts = inner.split(',');
    let vector = [
        acceleration_exact(parts.next().expect("a vector's first component"), what),
        acceleration_exact(parts.next().expect("a vector's second component"), what),
        acceleration_exact(parts.next().expect("a vector's third component"), what),
    ];
    assert!(parts.next().is_none(), "a vector carries extra components");
    vector
}

/// One said line's value: the text after its label, which the recording's script
/// spells as `"accel <prelude vector>"`. The label is checked, so a run whose
/// lines arrived in another order fails here by name and not as a mismatched
/// float.
fn acceleration_say_vector(message: &[u8], label: &str) -> [f32; 3] {
    let text = String::from_utf8(message.to_vec())
        .unwrap_or_else(|_| panic!("the {label} line is not UTF-8"));
    let (said, value) = text
        .split_once(' ')
        .unwrap_or_else(|| panic!("the {label} line carries no value: {text}"));
    assert_eq!(said, label, "a {} line carries the label {said}", label);
    acceleration_vector(value, label)
}

/// One stored part for the replay: a blank part at the oracle's placement, with
/// the given uuid, the stored acceleration the section's stand-in answers, the
/// part's flags, and one running LSL item per entry of `items`, as the
/// recording's part holds one per run.
fn acceleration_part(uuid: Uuid, acceleration: [f32; 3], flags: u32, items: &[u128]) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.group_position = ACCEL_PRIM_AT;
    part.rotation = [0.0, 0.0, 0.0, 1.0];
    part.acceleration = acceleration;
    part.flags = flags;
    acceleration_items(&mut part, items);
    part
}

/// The section's running items, one per run, on one part.
fn acceleration_items(part: &mut ObjectPart, items: &[u128]) {
    for item in items {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(*item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
}

/// The replay's frame: the parts the section names and the region's
/// `CollidablePrims` off, the condition every one of the five sections is
/// replayed in, as the file's doc gives.
fn acceleration_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
    acceleration_group_frame(vec![ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }])
}

/// [`acceleration_frame`] over whole groups rather than over one group's parts,
/// which is what the `child` section needs: its two parts are **one** linkset and
/// the gate it replays is `group.RootPart != m_host` (`LSLSystemAPI.cs` 2131), so
/// the pair has to sit in the frame's single group and not in two, or the child
/// would be its own group's root and the gate would have nothing to refuse.
fn acceleration_group_frame(groups: Vec<ObjectGroup>) -> TerrainFrame {
    TerrainFrame::with_object_settings(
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
    .unwrap()
}

/// The `child` section's linked pair: a root and a child at the same placement,
/// the root carrying the Physics bit and the stored figure the pin's root stand-in
/// answers and the child the figure the pin's child stand-in answers. The shape is
/// [`velocity_mass_weight_group`](self::velocity_mass_replay::velocity_mass_weight_group)'s,
/// which is the linkset the sibling replay already builds.
fn acceleration_child_group() -> crate::ObjectGroup {
    let owner = Uuid::from_u128(ACCEL_OWNER);
    let mut group = box_group(ACCEL_ROOT_KEY, owner, ACCEL_PRIM_AT);
    let mut child = box_group(ACCEL_CHILD_KEY, owner, ACCEL_PRIM_AT);
    group.parts[0].link_num = 1;
    child.parts[0].link_num = 2;
    child.parts[0].offset = [2.0, 0.0, 0.0];
    child.parts[0].group_position = [14.5, 40.0, 23.0];
    group.parts[0].flags |= crate::prim_flags::PHYSICS;
    group.parts[0].acceleration = ACCEL_BODY;
    child.parts[0].acceleration = ACCEL_REFUSED;
    acceleration_items(&mut group.parts[0], &[ACCEL_ITEM_CHILD_ROOT]);
    acceleration_items(&mut child.parts[0], &[ACCEL_ITEM_CHILD_CHILD]);
    group.parts.push(child.parts.remove(0));
    group
}

/// The region start of one stored item through the frame: the answer's says and
/// the sink's notes, as the velocity-mass replay's start. The start is the
/// production path's — the frame's `StartRegionScript` handler, the script
/// thread's region-start command with the part's owner as the scene context, and
/// the scene calls answered on the frame thread, in frame order (D39) — so the
/// script's `llGetAccel` reaches the binding this row installed and the frame's
/// dispatch arm beside it, and not the handler alone.
fn start_acceleration_script(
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
    let mut notes: Vec<HostSay> = Vec::new();
    while let Ok(note) = rx.recv_timeout(ACCEL_SETTLE) {
        if let RegionNote::Says(said) = note {
            notes.extend(said);
        }
    }
    (says, notes)
}

/// One run's says against the recording, byte for byte: the answer, the channel
/// and the order are all the pin's, and the sink's notes carry the same line.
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

/// One run replayed on the given part and item, both the answer's says and the
/// sink's notes tied to the recording's, and the run's own script tied to the
/// fixture by hash.
fn replay_run(frame: &TerrainFrame, run: &AccelerationRun, host: Uuid, item: u128) {
    run.assert_script();
    let (says, notes) = start_acceleration_script(frame, host, item, ACCEL_SCRIPT);
    assert_run_says(&run.name, &says, &run.says);
    assert_run_says(&format!("{} sink", run.name), &notes, &run.says);
}

/// The `rest` section: the part with no Physics bit, whose actor does not answer
/// `IsPhysical`.
///
/// The recording states the actor as `BasicPhysicsPrim` beside the run: the pin's
/// harness holds the basic physics module, so `AddToPhysics` installed an actor on
/// this part too, and `BasicPhysicsPrim.IsPhysical` is hard-coded false with a
/// swallowing setter (`BasicPhysicsPrim.cs` 85-89) — the second conjunct of the
/// getter's `actor != null && actor.IsPhysical` arm (`SceneObjectPart.cs` 1129) is
/// what fails, and not the first. Ferroan's frame holds no actor in the same place,
/// its `CollidablePrims` being off, so the two rigs fail the arm differently and
/// land on the same answer, each falling through to a cache that was never
/// refreshed: the pin's `m_acceleration`, born at zero (`SceneObjectPart.cs` 382,
/// no initialiser), and Ferroan's stored acceleration, seeded here at that same
/// zero. A handler that answered a body's figure with no body, or that refused the
/// call where the pin answers, fails on the one said line.
#[test]
fn the_rest_section_matches_the_phlox_recording() {
    let recording = acceleration_recording();
    let section = recording.section("rest");
    let run = section.run("read");
    // Named rather than merely required to be there, because it is the reason this
    // section's arm fails at its second conjunct and not its first: an actor-less
    // rig would witness the other one, and the two are not the same branch of the
    // getter. The pin's basic physics module is what installed it.
    assert_eq!(
        run.note("actor"),
        "BasicPhysicsPrim",
        "the pin's resting part carries another actor than the basic module's"
    );
    let uuid = Uuid::from_u128(ACCEL_ROOT_KEY);
    let part = acceleration_part(uuid, [0.0; 3], 0, &[ACCEL_ITEM_REST]);
    let frame = acceleration_frame(vec![part]);
    replay_run(&frame, run, uuid, ACCEL_ITEM_REST);
    assert_eq!(
        run.vector("accel"),
        [0.0; 3],
        "the pin's resting part answers something other than zero"
    );
}

/// The `body` section: `PrimFlags.Physics` and the pin's `(1, 2, -3)`.
///
/// The section the other four are read against. Its three field lines tie the
/// recording's rig to itself — `physical 1`, `actor-accel 1 2 -3` and
/// `host-accel 1 2 -3`, the last being what the part's own getter answers and so
/// the figure the run says — and the replay seeds its stored part with the same
/// vector, because a worker-free frame answers the stored column and the pin
/// answers its stand-in. A handler that answered zero here would take every zero
/// below with it, and a handler that answered a body's figure with no body would
/// fail on this line alone.
#[test]
fn the_body_section_matches_the_phlox_recording() {
    let recording = acceleration_recording();
    let section = recording.section("body");
    let run = section.run("read");
    assert!(
        run.note_flag("physical"),
        "the recording's body section is not physical"
    );
    assert_eq!(run.note_vector("actor-accel"), ACCEL_BODY);
    assert_eq!(run.note_vector("host-accel"), ACCEL_BODY);
    assert_eq!(run.vector("accel"), ACCEL_BODY);
    let uuid = Uuid::from_u128(ACCEL_ROOT_KEY);
    let part = acceleration_part(
        uuid,
        ACCEL_BODY,
        crate::prim_flags::PHYSICS,
        &[ACCEL_ITEM_BODY],
    );
    let frame = acceleration_frame(vec![part]);
    replay_run(&frame, run, uuid, ACCEL_ITEM_BODY);
}

/// The `nonphysical` section: the same part and the same flag with the stand-in's
/// `IsPhysical` false.
///
/// The pin answers the cache its getter never refreshed, and states `physical 0`,
/// `actor-accel 1 2 -3` and `host-accel 0 0 0` beside the run so the reader can
/// see the actor held a value and the getter declined it. The zero is this
/// harness's and not the pin's rule: its stand-in part is built in memory, carries
/// no `AccelerationX/Y/Z` column and has never been physical, so `m_acceleration`
/// is still the value the field is born as. Ferroan answers the same cache — the
/// stored column, seeded here at the zero this section's part carries — and the
/// two sides agree on the section because the section's part is the one part
/// whose cache neither a restore nor a refresh has moved.
///
/// Q934's review round found the two sides parting company on a column that **is**
/// moved: the handler answered the drained body over a nonzero cache, where the
/// pin answers the cache the restore loaded. Its second finding repaired that and
/// its first repaired the selector behind it;
/// [`scene_acceleration`](self::scene_acceleration)'s
/// `a_body_that_is_not_physical_answers_the_value_the_store_carries` and
/// `a_refused_physics_change_leaves_the_read_on_the_cache` are where the pair is
/// now stated, and this section still replays the recording's own zero.
#[test]
fn the_nonphysical_section_matches_the_phlox_recording() {
    let recording = acceleration_recording();
    let section = recording.section("nonphysical");
    let run = section.run("read");
    assert!(
        !run.note_flag("physical"),
        "the recording's nonphysical section is physical"
    );
    assert_eq!(
        run.note_vector("actor-accel"),
        ACCEL_BODY,
        "the recording's stand-in holds nothing for the getter to refuse"
    );
    assert_eq!(run.note_vector("host-accel"), [0.0; 3]);
    assert_eq!(run.vector("accel"), [0.0; 3]);
    let uuid = Uuid::from_u128(ACCEL_ROOT_KEY);
    let part = acceleration_part(
        uuid,
        [0.0; 3],
        crate::prim_flags::PHYSICS,
        &[ACCEL_ITEM_NONPHYSICAL],
    );
    let frame = acceleration_frame(vec![part]);
    replay_run(&frame, run, uuid, ACCEL_ITEM_NONPHYSICAL);
}

/// The `child` section: the one script run from the root and from the child of one
/// linked group.
///
/// Two runs, and the pair is the witness: `root` answers `(1, 2, -3)` and `child`
/// answers zero, on a rig whose child carries `(0, 0, 5)` on both sides — the
/// pin's `child-accel 0 0 5` and the replay's stored column. A handler that read
/// the calling part without the `group.RootPart != m_host` gate at 2131 answers
/// `0 0 5` where the recording says zero and reddens here by name; a handler that
/// answered zero everywhere reddens on the `root` run. The pin's own
/// `GetAccelInAChildIsZero` (275-283) carries the child run alone and its child
/// has no actor, so its zero would survive the gate's removal — which is why the
/// recording gives the child a stand-in and this file replays both runs.
#[test]
fn the_child_section_matches_the_phlox_recording() {
    let recording = acceleration_recording();
    let section = recording.section("child");
    let root = section.run("root");
    let child = section.run("child");
    assert_eq!(child.note_vector("child-accel"), ACCEL_REFUSED);
    assert_eq!(child.note_vector("root-accel"), ACCEL_BODY);
    assert_eq!(root.vector("accel"), ACCEL_BODY);
    assert_eq!(child.vector("accel"), [0.0; 3]);
    let root_uuid = Uuid::from_u128(ACCEL_ROOT_KEY);
    let child_uuid = Uuid::from_u128(ACCEL_CHILD_KEY);
    let frame = acceleration_group_frame(vec![acceleration_child_group()]);
    // Both parts are in the frame the section built, and the local ids the
    // gates read are the ones the frame admitted: the root answers its own body
    // and the child answers the gate.
    replay_run(&frame, root, root_uuid, ACCEL_ITEM_CHILD_ROOT);
    replay_run(&frame, child, child_uuid, ACCEL_ITEM_CHILD_CHILD);
}

/// The `attachment` section: a group worn on a presence, its root carrying the
/// figure the pin's own attachment test gives it.
///
/// `host-accel 0 0 5` states what the gate refuses and the run answers zero, so a
/// handler that dropped `group.IsAttachment` at 2131 answers `0 0 5` here and
/// reddens by name. The wear is the registry write
/// [`StoredScene::set_attachment`] makes, which is the group-side half of
/// `SceneObjectGroup.IsAttachment` and the one the frame's readers query; the
/// production door beside it also writes the presence-side list, and walking that
/// door here would record the walk and not the read, as
/// [`object_owners_replay`](self::object_owners_replay)'s attached rows do.
#[test]
fn the_attachment_section_matches_the_phlox_recording() {
    let recording = acceleration_recording();
    let section = recording.section("attachment");
    let run = section.run("worn");
    assert!(run.note_flag("worn"), "the recording's group is not worn");
    assert_eq!(run.note_vector("host-accel"), ACCEL_REFUSED);
    assert_eq!(run.vector("accel"), [0.0; 3]);
    let uuid = Uuid::from_u128(ACCEL_ROOT_KEY);
    let part = acceleration_part(uuid, ACCEL_REFUSED, 0, &[ACCEL_ITEM_WORN]);
    let frame = acceleration_frame(vec![part]);
    // `IsAttachment` is the group-side flag (SceneObjectGroup.cs 319-331) and the
    // registry the frame's readers query is its Ferroan half.
    let local = frame
        .stored_groups()
        .iter()
        .flat_map(|group| group.parts.iter())
        .find(|part| part.uuid == uuid)
        .unwrap_or_else(|| panic!("the frame did not admit {uuid}"))
        .local_id;
    frame.objects.set_attachment(local, 1);
    replay_run(&frame, run, uuid, ACCEL_ITEM_WORN);
}

/// Q934's review round, third finding: the **installed** call answered on the
/// frame's own worker, so losing the worker's argument reddens it.
///
/// The five sections above cannot carry this witness, and [`acceleration_group_frame`]'s
/// doc says why: their frames run with `CollidablePrims` off, so no placed part
/// holds a body, the handler takes the cache route in every one of them, and the
/// worker's argument is inert. Dropping it — the review's own mutation, at
/// `crates/ferroan-scene/src/frame.rs` 16616-16637, the one
/// `Request::ScriptScene` arm that answers a scene call — left all nineteen
/// acceleration tests green, the five recorded sections among them. This test
/// builds the frame with the region's collidable prims **on**, so the startup
/// placement puts a body under the part,
/// stands the stored column at a vector no body drains to, and asks through the
/// frame's request channel — the shape `FrameBridge::deliver` uses and the path
/// `get_accel.cpp`'s marker reaches in production, and the only one of the two
/// the mutation touches.
///
/// The two sources are distinct by construction: the worker answers what a box
/// drains and the column answers [`ACCEL_INSTALLED_STORED`]. The **sideways**
/// bound is the witness and not the z, so the assertion holds whatever height the
/// box has reached and whether the frame has run one heartbeat or forty: a box
/// under gravity alone has no sideways acceleration falling, resting or being
/// pushed out of the ground, while a call that lost its worker answers 7 and −8.
#[test]
fn the_installed_call_answers_the_worker_and_not_the_stored_column() {
    let mut group = box_group(
        ACCEL_INSTALLED_KEY,
        Uuid::from_u128(ACCEL_OWNER),
        ACCEL_PRIM_AT,
    );
    group.parts[0].link_num = 1;
    group.parts[0].rotation = [0.0, 0.0, 0.0, 1.0];
    group.parts[0].flags |= crate::prim_flags::PHYSICS;
    group.parts[0].acceleration = ACCEL_INSTALLED_STORED;
    let frame = acceleration_collidable_frame(vec![group]);
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(ACCEL_INSTALLED_KEY))
        .expect("the frame admitted the installed call's part");
    assert_eq!(
        frame
            .objects
            .script_part(local)
            .expect("the part is live")
            .acceleration,
        ACCEL_INSTALLED_STORED,
        "the column did not reach the part the call reads, so a handler that lost \
         its worker would answer something other than the vector below and this \
         test would prove nothing"
    );
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func: SCENE_GET_ACCEL,
                owner: SceneOwner::Local(u64::from(local)),
                session: SessionId::Item(Uuid::nil()),
                item: None,
                args: SceneArgs::default(),
            },
            reply: tx,
        })
        .expect("the frame is running");
    let answer = rx
        .recv_timeout(ACCEL_INSTALLED_WAIT)
        .expect("the frame did not answer the installed call");
    match answer {
        SceneAnswer::Value(SceneValue::Vector(value)) => {
            for axis in [0, 1] {
                let sideways = value[axis];
                assert!(
                    sideways.abs() < ACCEL_INSTALLED_SIDEWAYS,
                    "the installed llGetAccel answered {value:?} with {sideways} in \
                     axis {axis}: a box under gravity alone answers no sideways \
                     acceleration, and {} is the stored column's \
                     {ACCEL_INSTALLED_STORED:?}, so the call reached the handler \
                     without the frame's worker",
                    ["x", "y"][axis]
                );
            }
            assert_ne!(
                value, ACCEL_INSTALLED_STORED,
                "the installed call answered the stored column {ACCEL_INSTALLED_STORED:?} \
                 on a part whose body the frame's worker holds"
            );
        }
        other => panic!("the installed llGetAccel answered {other:?}"),
    }
}

/// [`acceleration_group_frame`] with the region's `CollidablePrims` **on** — the
/// one setting that gives a placed part a body in the frame's own worker, and so
/// the one that makes the worker's argument load-bearing. The five recorded
/// sections keep the off setting their pin harness runs in.
fn acceleration_collidable_frame(groups: Vec<ObjectGroup>) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(groups),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap()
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

fn acceleration_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
