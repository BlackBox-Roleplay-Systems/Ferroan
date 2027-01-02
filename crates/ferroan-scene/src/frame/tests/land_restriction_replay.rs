// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q511c (P4.G14.1c): the land rule on a teleport inside the region, held
//! against the pin's own recorded cases.
//!
//! The rule is `Scene.TestLandRestrictions` (`Scene.cs` 4593-4647 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and the door a script reaches
//! it through is `ScenePresence.LocalTeleport` (`ScenePresence.cs`
//! 1909-2000), called by `osLocalTeleportAgent` (`LSLSystemAPI.cs`
//! 13123-13130). Ferroan's one copy of the rule is
//! `Scene::test_land_restrictions` in `scene_ban_enforcement.rs`, and **this
//! row** ports it: that module held the judgements the rule composes and
//! `enforce_bans`, the eject, read them directly, so at the row's base the name
//! appears in no `.rs` file and `scene_local_teleport.rs` is the rule's only
//! production caller. This file holds the rule and the door against the
//! recording. A second copy of the ban rule would be a finding, so the compare
//! below reaches the rule through the judgements the eject already reads rather
//! than through a rule of its own.
//!
//! The figures are `fixtures/land-restriction/land-restriction.txt`, written by
//! `tools/land-restriction-oracle` from a real TestScene at Pin10
//! (`cargo xtask land-restriction generate|verify`): twenty-one rows of the
//! rule called directly over parcels seeded through the pin's own
//! `LandManagementModule`, and five rows of `LocalTeleport` over a seated
//! presence whose `TestClient` catches `SendLocalTeleport`. Nothing in the
//! oracle runs Ferroan and no round trip is a fixture (D150), so this compare
//! is the whole of the evidence for the row.
//!
//! The rule's rows are held against `Scene::test_land_restrictions` called
//! directly, which is what the pin's rig does, and **not** through the handler:
//! `LocalTeleport` narrows the position to a tenth of a metre inside each edge
//! before it calls (1914-1938), so the rule's own half-metre inset never binds
//! from a script call, and it takes the reason into a discarded `out` (1940), so
//! a refusal leaves nothing to read. The two figures that show it are in the
//! recording side by side — `clamp-high-x` answers 255.5 at the rule and
//! `door-outside-region` answers 255.9 at the door.
//!
//! The door's rows are held through `Scene::scene_call` on the binding's own
//! arm, which is stronger than the pin's rig: it witnesses the pose, the packet
//! and the `tpflags` the arm writes and not only the presence's
//! `OffsetPosition`. The seat and the pose are compared with all three
//! components each, the height being the figure 1941's return and 1949-1953 part
//! company on. The arm's four permission legs are the pin's
//! `osLocalTeleportAgent` body's and not `LocalTeleport`'s, so the rig gives
//! them something to admit on — the script's part is owned by the avatar it
//! moves, which is 4501's first leg — and a refusal of any of them answers
//! `SceneAnswer::Value(SceneValue::Void)` and sends nothing, the same shape the
//! land rule's own refusal answers. That is why every door row below asserts the
//! answer is that void and not merely that nothing moved: a leg that started
//! answering something else reddens all five rows, and a leg that started
//! moving the avatar reddens the ones whose `end` is the seat.
//!
//! Every expectation is the recording's. What the recording does not carry is
//! the case's own configuration — the three bands' flags, owners and access
//! rows, the estate's two exemptions and the two vectors a door case hands
//! `LocalTeleport` — which lives in the oracle's case table
//! (`tools/land-restriction-oracle/Program.cs` 321-549) and is mirrored here in
//! `configurations`. The two are held to each other by name, by order and by
//! kind in `the_recording_and_the_oracles_case_table_agree`, and by the
//! figures: a configuration changed on one side and not the other answers a
//! different number, so a row reddens whichever side drifted.

use super::*;
use crate::parcels::{LandAccess, ParcelBand};
use ferroan_scripting::SceneArgs;
use std::sync::Mutex;

/// The pin the fixture records at: Pin10, the row's pin.
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The fixed instant every expiry comparison reads, the convention
/// `ban_enforcement_replay.rs` uses. No row depends on it — the oracle's
/// expiries are 0, which is permanent, and 1, which is always past — and it is
/// set so that a future row which does read a clock reads the same one on both
/// sides.
const REF_SECS: i32 = 1_700_000_000;

/// The region's side in metres on both axes. The oracle's rig is a
/// `SceneHelpers.SetupScene` region (`SceneHelpers.cs` 124 hands
/// `Constants.RegionSize` to it, 149-150 sets `RegionInfo.RegionSizeX/Y`), and
/// `Scene::region_size_metres` reads `sim_geo.size`, so the two are set to
/// the same figure here and the narrowing has the same edge on both sides.
const REGION: u32 = 256;

/// The rows the fixture carries, split by kind. A row that stops being recorded
/// reddens here before it can pass unnoticed.
const ROWS: usize = 26;
const RULE_ROWS: usize = 21;
const DOOR_ROWS: usize = 5;

/// `ParcelFlags.UseBanList`, 0x400 (`crates/ferroan-scene/src/parcels/edit.rs`
/// 97). The oracle reads the enum out of the OpenMetaverse assembly the pin
/// links (`Program.cs` 230), so the two agree by construction and the
/// recording's ban sentences are what witnesses it: a swapped pair would answer
/// the access-list sentence on every ban row.
const USE_BAN_LIST: u32 = 1024;
/// `ParcelFlags.UseAccessList`, 0x200 (`crates/ferroan-scene/src/parcels/edit.rs`
/// 96), and the oracle's `Private()` (237).
const USE_ACCESS_LIST: u32 = 512;
/// `AccessList.Access`, 1 (`crates/ferroan-scene/src/parcels/access.rs` 73).
const LIST_ACCESS: u32 = 1;
/// `AccessList.Ban`, 2 (`crates/ferroan-scene/src/parcels/access.rs` 76).
const LIST_BAN: u32 = 2;

/// The oracle's `Id` (196): a fixed prefix and a zero-padded tail, so the ids
/// the two rigs use are the same strings and a reader can put the two files
/// beside each other.
fn id(tail: &str) -> Uuid {
    let text = format!("00000000-0000-4000-8000-{tail:0>12}");
    Uuid::parse_str(&text)
        .unwrap_or_else(|error| panic!("the oracle's id {tail:?} parses: {error}"))
}

/// The estate's owner (`Program.cs` 196's `EstateOwner`), whom no case names
/// except through the exemptions below.
fn estate_owner() -> Uuid {
    id("511c000")
}
/// The agent every case judges and every door row seats (`Agent`, 196's block).
fn the_agent() -> Uuid {
    id("511c001")
}
/// The stranger `ban-row-other-agent` puts on the west band's list.
fn stranger() -> Uuid {
    id("511c002")
}
/// The three bands' owners (`WestOwner`, `MiddleOwner`, `EastOwner`).
fn west_owner() -> Uuid {
    id("511c010")
}
fn middle_owner() -> Uuid {
    id("511c011")
}
fn east_owner() -> Uuid {
    id("511c012")
}

/// The part the script's door drives from, whose owner is the avatar it moves.
const PART: u128 = 0x511C_00A1;

/// The seat height the three hand-built rig cases take before the call. Every
/// recorded row carries its own in the fixture's `start_z` column and
/// [`door_world_owned`] seeds the seat from that column, so this constant
/// reaches no recorded row; the recorded five are 2 as well, the pin's
/// `SeatPosition` (`Program.cs` 186). The seat's X and Y are each row's own,
/// the fixture's `start_x` and `start_y` on the recorded five, which is what
/// `every_recorded_door_matches_the_pin` reads them for, and (128, 128) on the
/// three rig cases, and both axes are inside their band, so neither the
/// boundary clamp at 1914-1938 nor the rule's own narrowing at 4595-4603 binds
/// on it. Neither reads a height: `Scene.TestLandRestrictions` takes no Z at
/// all (`Scene.cs` 4593).
const SEAT_Z: f32 = 2.0;
/// The Z a door case hands `LocalTeleport` (`Program.cs` 505 and its four
/// siblings). The recording keeps the height the call left in it, in the
/// fixture's `end_z` column, and not this request's, so the figure here is 40
/// and would be any figure above the ground 1949-1953 raises to.
const DOOR_Z: f32 = 40.0;
/// The look vector a door case hands `LocalTeleport` when it does not say
/// otherwise (`Program.cs` 194's `Look`). Flags 8 opens the gate at 1955
/// without bit 2 or bit 4, so 1966-1985 leaves the presence's own look alone
/// and the packet carries that and not this; it is carried because the binding
/// gives the call a third vector.
const LOOK: [f32; 3] = [0.0, 1.0, 0.0];
/// The look `door-no-fly-bit` hands instead (`Program.cs` 542), so that the leg
/// at 1966-1973 has something to do: Z is zeroed, the vector normalises to
/// `<0, 1, 0>` and 1970's `> 0.001` test on Y passes.
const LOOK_TILTED: [f32; 3] = [0.0, 3.0, 4.0];

/// One access-list row of a band, as the oracle's `Row` (`Program.cs` 204).
#[derive(Clone)]
struct Access {
    agent: Uuid,
    /// 0 is permanent and 1 is always past (`LandObject.cs` 898, 983), so no
    /// row reads a clock.
    expires: i32,
    /// `AccessList.Access` or `AccessList.Ban`.
    entry: u32,
}

/// A band's `LandData.Flags` and its access rows, as the oracle's `BandSeed`
/// (`Program.cs` 212). Flags 0 carries neither list flag, which is what
/// `LandData`'s own default holds, so a clean band neither bans nor restricts
/// anybody.
#[derive(Clone)]
struct Seed {
    flags: u32,
    rows: Vec<Access>,
}

/// One band: the integer-metre span it owns on X, its owner and its seed, as
/// the oracle's `Band` (`Program.cs` 219). The three spans are 0-100, 100-200
/// and 200-256, so together they cover the region and no cell answers no
/// parcel; a hole would answer the null-land leg at 4610-4611 by accident.
struct Band {
    from: i32,
    to: i32,
    owner: Uuid,
    seed: Seed,
}

fn clean() -> Seed {
    Seed {
        flags: 0,
        rows: Vec::new(),
    }
}

/// A band that bans the agents it lists and restricts nobody: `UseBanList` with
/// one `AccessList.Ban` row (`Program.cs` 229-231).
fn banned(agent: Uuid, expires: i32) -> Seed {
    Seed {
        flags: USE_BAN_LIST,
        rows: vec![Access {
            agent,
            expires,
            entry: LIST_BAN,
        }],
    }
}

/// A band private to everybody who is not its owner, a god or a group member:
/// `UseAccessList` with no rows, so 956-960 restricts the agent
/// (`Program.cs` 237).
fn private() -> Seed {
    Seed {
        flags: USE_ACCESS_LIST,
        rows: Vec::new(),
    }
}

/// The same band with one agent on its access list, permanently
/// (`Program.cs` 240-241).
fn private_for(agent: Uuid) -> Seed {
    Seed {
        flags: USE_ACCESS_LIST,
        rows: vec![Access {
            agent,
            expires: 0,
            entry: LIST_ACCESS,
        }],
    }
}

/// The same, with an expired row: 983's `Expires == 0 || Expires > now` admits
/// the agent only while the stamp is live, and 1 is never live
/// (`Program.cs` 248-249).
fn private_expired(agent: Uuid) -> Seed {
    Seed {
        flags: USE_ACCESS_LIST,
        rows: vec![Access {
            agent,
            expires: 1,
            entry: LIST_ACCESS,
        }],
    }
}

fn west(seed: Seed) -> Band {
    Band {
        from: 0,
        to: 100,
        owner: west_owner(),
        seed,
    }
}
fn middle(seed: Seed) -> Band {
    Band {
        from: 100,
        to: 200,
        owner: middle_owner(),
        seed,
    }
}
fn east(seed: Seed) -> Band {
    Band {
        from: 200,
        to: 256,
        owner: east_owner(),
        seed,
    }
}

/// Three bands that admit everybody (`Program.cs` 251's `AllClean`).
fn all_clean() -> Vec<Band> {
    vec![west(clean()), middle(clean()), east(clean())]
}

/// The same seed on all three bands (`Program.cs` 253's `AllSame`).
fn all_same(seed: Seed) -> Vec<Band> {
    vec![west(seed.clone()), middle(seed.clone()), east(seed.clone())]
}

/// The two kinds of row, the fixture's first column.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `Scene.TestLandRestrictions` called directly.
    Rule,
    /// `ScenePresence.LocalTeleport` over a seated presence.
    Door,
}

/// One recorded row of `fixtures/land-restriction/land-restriction.txt`:
/// seventeen fields, both kinds, in the order the fixture's header lists them.
struct Row {
    kind: Kind,
    name: String,
    /// The `god` column, which is the administrator rule the world installs and
    /// not only a figure: the oracle registers no `Permissions.IsAdministrator`
    /// handler for a god (`Program.cs` 272-278) and a `_ => false` one for
    /// everybody else.
    god: bool,
    /// `in_x`, `in_y`: the position the case hands the rule or the door.
    at: [f32; 2],
    /// A rule row's `allowed`. `None` on a door row, which carries a dash
    /// because `LocalTeleport` records nothing of the rule's answer (1940).
    allowed: Option<bool>,
    /// A rule row's `reason`, decoded from the hex of its UTF-8 bytes, and
    /// empty where the fixture carries a dash — 4605 and 4645 both leave it
    /// empty, so the `allowed` column is what tells the two apart.
    reason: String,
    /// A door row's `tpflags`, the word 1988 sent in decimal, or `None` where
    /// no packet went out.
    flags: Option<u32>,
    /// A door row's look vector, or `None` where no packet went out.
    look: Option<[f32; 3]>,
    /// A door row's `OffsetPosition` before the call, and `None` on a rule row.
    start: Option<[f32; 2]>,
    /// Both kinds' narrowed or moved X and Y: the rule's two `ref` parameters
    /// after it, and the door's `OffsetPosition` after it.
    end: [f32; 2],
    /// The door row's `start_z`, the seat's height, and `None` on a rule row,
    /// whose rule has no height parameter at all (`Scene.cs` 4593). A hand-built
    /// rig row carries [`SEAT_Z`] here, which is this file's own figure and not a
    /// recorded one; [`door_world_owned`] seeds the seat from it.
    start_z: Option<f32>,
    /// The door row's `end_z`, the height after the call, and `None` on a rule
    /// row and on a hand-built rig row, whose height nothing below reads. On a
    /// recorded row this is the figure that tells the two legs apart: 1941
    /// returns before any write, so a refusal keeps the seat's, and an admitted
    /// row carries the one 1949-1953 left in it.
    end_z: Option<f32>,
}

/// `-`, the fixture's dash for a column the row does not carry.
const DASH: &str = "-";

fn figure(token: &str, name: &str, column: &str) -> f32 {
    token
        .parse()
        .unwrap_or_else(|_| panic!("the {name} row's {column} column {token:?} is not a number"))
}

/// The hex of the UTF-8 bytes of the reason, as the oracle writes it
/// (`Convert.ToHexString`). The fixture's own encoding of its own expectation,
/// so decoding it here is reading the recording and not working a figure out.
fn unhex(text: &str, name: &str) -> String {
    assert!(
        text.len().is_multiple_of(2),
        "the {name} row's reason is half a byte wide"
    );
    let bytes: Vec<u8> = (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|error| panic!("the {name} row's reason carries hex: {error}"))
        })
        .collect();
    String::from_utf8(bytes)
        .unwrap_or_else(|error| panic!("the {name} row's reason is UTF-8: {error}"))
}

fn rows() -> Vec<Row> {
    let fixture = include_str!("../../../../../fixtures/land-restriction/land-restriction.txt");
    let mut rows = Vec::new();
    for line in fixture.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let columns: Vec<&str> = line.split(' ').collect();
        assert_eq!(columns.len(), 17, "the row carries 17 columns: {line:?}");
        let name = columns[1];
        let kind = match columns[0] {
            "rule" => Kind::Rule,
            "door" => Kind::Door,
            other => panic!("the row's kind {other:?} is not `rule` or `door`"),
        };
        let at = [
            figure(columns[3], name, "in_x"),
            figure(columns[4], name, "in_y"),
        ];
        let end = [
            figure(columns[14], name, "end_x"),
            figure(columns[15], name, "end_y"),
        ];
        // A rule row carries eight dashes, at 7 to 13 and at 16; they are
        // asserted absent below rather than parsed, so a row that grew a figure
        // in one of them reddens here. A door row always dashes two, at 5 and 6,
        // because `LocalTeleport` records nothing of the rule's answer (1940),
        // and dashes 8 to 10 as well when no packet went out.
        let dash = |index: usize| -> bool {
            assert_eq!(
                columns[index], DASH,
                "the {name} row's column {index} is not a dash"
            );
            true
        };
        let (allowed, reason, flags, look, start, start_z, end_z) = match kind {
            Kind::Rule => {
                for index in [7, 8, 9, 10, 11, 12, 13, 16] {
                    dash(index);
                }
                (
                    Some(match columns[5] {
                        "0" => false,
                        "1" => true,
                        other => panic!("the {name} row's allowed is {other:?}"),
                    }),
                    if columns[6] == DASH {
                        String::new()
                    } else {
                        unhex(columns[6], name)
                    },
                    None,
                    None,
                    None,
                    // The rule's own signature has no height in it at all —
                    // `Scene.cs` 4593, `out string reason, ref float posX, ref
                    // float posY` — so neither column exists on this kind.
                    None,
                    None,
                )
            }
            Kind::Door => {
                dash(5);
                dash(6);
                let flags = if columns[7] == DASH {
                    None
                } else {
                    Some(columns[7].parse().unwrap_or_else(|_| {
                        panic!("the {name} row's tpflags {:?} is not a number", columns[7])
                    }))
                };
                let look = if columns[8] == DASH {
                    // All three or none: 1988 sends one word or the method
                    // returns at 1941, and a row that carried one look component
                    // alone would be a fixture this reader was wrong about.
                    dash(9);
                    dash(10);
                    None
                } else {
                    Some([
                        figure(columns[8], name, "look_x"),
                        figure(columns[9], name, "look_y"),
                        figure(columns[10], name, "look_z"),
                    ])
                };
                let start = Some([
                    figure(columns[11], name, "start_x"),
                    figure(columns[12], name, "start_y"),
                ]);
                let start_z = Some(figure(columns[13], name, "start_z"));
                let end_z = Some(figure(columns[16], name, "end_z"));
                (None, String::new(), flags, look, start, start_z, end_z)
            }
        };
        rows.push(Row {
            kind,
            name: name.to_owned(),
            god: match columns[2] {
                "0" => false,
                "1" => true,
                other => panic!("the {name} row's god column is {other:?}"),
            },
            at,
            allowed,
            reason,
            flags,
            look,
            start,
            end,
            start_z,
            end_z,
        });
    }
    assert_eq!(rows.len(), ROWS, "the recording carries twenty-six cases");
    assert_eq!(
        rows.iter().filter(|row| row.kind == Kind::Rule).count(),
        RULE_ROWS,
        "twenty-one of them call the rule directly"
    );
    assert_eq!(
        rows.iter().filter(|row| row.kind == Kind::Door).count(),
        DOOR_ROWS,
        "and five go through the door"
    );
    rows
}

/// What the recording does not carry, mirrored from the oracle's case table
/// (`tools/land-restriction-oracle/Program.cs` 321-549): the three bands and
/// their seeds, the estate's two exemptions and the two vectors a door case
/// hands `LocalTeleport`. The agent, the god, the position and every figure the
/// case answers all come from the fixture and not from here.
struct Config {
    name: &'static str,
    bands: Vec<Band>,
    /// On the estate's managers list, so 881 and 912 exempt the agent from a
    /// ban on every band (`Program.cs` 484-491).
    estate_manager: bool,
    /// A tax-free estate, which turns every judgement off at 875, 906 and 788
    /// (`Program.cs` 474-481).
    tax_free: bool,
    /// The `LocalTeleport` flags a door case passes; 8 is the bit 1957 tests to
    /// set `Flying`, so the gate at 1955 opens and 1993's stays shut
    /// (`Program.cs` 287-291). Unused by a rule case.
    flags: u32,
    /// The look vector a door case passes (`Program.cs` 293-297). Unused by a
    /// rule case.
    look_at: [f32; 3],
}

fn configurations() -> Vec<Config> {
    let rule = |name: &'static str, bands: Vec<Band>| Config {
        name,
        bands,
        estate_manager: false,
        tax_free: false,
        flags: 8,
        look_at: LOOK,
    };
    let agent = the_agent();
    vec![
        // ── the clamp, 4595-4603: every band admits, so the only thing these
        //    rows carry is the narrowing, and `clamp-band-kept` is the row that
        //    tells a port which side of the region its inset is on.
        rule("clamp-low-x", all_clean()),
        rule("clamp-high-x", all_clean()),
        rule("clamp-low-y", all_clean()),
        rule("clamp-high-y", all_clean()),
        rule("clamp-band-kept", all_clean()),
        // The narrowing runs before the judgement and the `ref` parameters are
        // the caller's, so a refused call still hands back the narrowed value.
        rule("clamp-then-refuse", all_same(banned(agent, 0))),
        // ── the god, 4606-4607: let through before the parcel is looked at, so
        //    a god over a banned parcel is admitted and unmoved, and before the
        //    null-land check, so a god over a region with no parcels is admitted
        //    too. `god` is the fixture's column.
        rule("god-banned", all_same(banned(agent, 0))),
        rule("god-no-parcel", Vec::new()),
        // ── the no-parcel leg, 4610-4611: no parcels at all, so the module
        //    answers null and the rule refuses with the reason 4605 left — empty,
        //    not the ban sentence and not the access-list one.
        rule("no-parcel", Vec::new()),
        // ── the ban, with and without a free neighbour.
        rule(
            "banned-neighbour",
            vec![west(banned(agent, 0)), middle(clean()), east(clean())],
        ),
        // The same ranking from the other side: the east band's centre is nearer
        // than the west's, so the move goes east and not west. A port that ranked
        // in band order, or that took the first parcel that admitted, moves west.
        rule(
            "banned-neighbour-ranks-by-distance",
            vec![west(clean()), middle(banned(agent, 0)), east(clean())],
        ),
        rule("banned-no-neighbour", all_same(banned(agent, 0))),
        rule(
            "ban-expired-row",
            vec![west(banned(agent, 1)), middle(clean()), east(clean())],
        ),
        rule(
            "ban-row-other-agent",
            vec![west(banned(stranger(), 0)), middle(clean()), east(clean())],
        ),
        // The parcel's own owner, whom 884-885 exempts whatever the list says.
        rule(
            "owner-exempt",
            vec![
                Band {
                    from: 0,
                    to: 100,
                    owner: agent,
                    seed: banned(agent, 0),
                },
                middle(clean()),
                east(clean()),
            ],
        ),
        // ── the access list.
        rule(
            "access-list-neighbour-west-closer",
            vec![west(clean()), middle(private()), east(clean())],
        ),
        rule("access-list-refused", all_same(private())),
        rule(
            "access-list-admitted",
            vec![west(clean()), middle(private_for(agent)), east(clean())],
        ),
        rule(
            "access-list-expired-row",
            vec![west(clean()), middle(private_expired(agent)), east(clean())],
        ),
        // ── the remaining exemptions.
        Config {
            tax_free: true,
            ..rule("taxfree-exempt", all_same(banned(agent, 0)))
        },
        Config {
            estate_manager: true,
            ..rule("estate-manager-exempt", all_same(banned(agent, 0)))
        },
        // ── the door, ScenePresence.LocalTeleport 1909-2000. The same
        //    configurations as the rule rows above, seen through the door the
        //    row's binding reaches.
        Config {
            name: "door-refused",
            bands: all_same(banned(agent, 0)),
            estate_manager: false,
            tax_free: false,
            flags: 8,
            look_at: LOOK,
        },
        Config {
            name: "door-moved",
            bands: vec![west(banned(agent, 0)), middle(clean()), east(clean())],
            estate_manager: false,
            tax_free: false,
            flags: 8,
            look_at: LOOK,
        },
        Config {
            name: "door-god-banned",
            bands: all_same(banned(agent, 0)),
            estate_manager: false,
            tax_free: false,
            flags: 8,
            look_at: LOOK,
        },
        // The fly bit is conditional: flags 2 opens the same gate at 1955, so
        // the packet goes out and the avatar moves as `door-moved` does, but
        // neither bit 8 nor bit 16 is set and the `tpflags` carries `ViaLocation`
        // alone.
        Config {
            name: "door-no-fly-bit",
            bands: vec![west(banned(agent, 0)), middle(clean()), east(clean())],
            estate_manager: false,
            tax_free: false,
            flags: 2,
            look_at: LOOK_TILTED,
        },
        // Outside the region: the boundary clamp narrows 300 to 255.9 on both
        // axes, the rule's own narrowing does not bind on 255.9, and every band
        // admits.
        Config {
            name: "door-outside-region",
            bands: all_clean(),
            estate_manager: false,
            tax_free: false,
            flags: 8,
            look_at: LOOK,
        },
    ]
}

/// The recording and the oracle's case table, held to each other. Every name
/// appears once on each side, in the same order, under the same kind; a
/// configuration changed on one side and not the other then answers a different
/// number and reddens a row below, whichever side drifted.
#[test]
fn the_recording_and_the_oracles_case_table_agree() {
    let rows = rows();
    let configs = configurations();
    assert_eq!(
        rows.len(),
        configs.len(),
        "the oracle's case table and the recording carry the same number of cases"
    );
    for (row, config) in rows.iter().zip(&configs) {
        assert_eq!(
            row.name, config.name,
            "the recording's row order and the oracle's case table agree"
        );
    }
    // The pin the fixture records at, read off its own header so a fixture
    // regenerated at another pin reddens here rather than comparing silently.
    let fixture = include_str!("../../../../../fixtures/land-restriction/land-restriction.txt");
    assert!(
        fixture.contains(&format!("pin {PIN}")),
        "the recording is at {PIN}"
    );
}

/// The parcel map one case seeds: the three bands in the oracle's own order,
/// their access rows written the way region open stores them, the geometry
/// recomputed over the cells the bands occupy, and the estate and the
/// administrator rule the exemptions and the god read.
fn parcels_for(row: &Row, config: &Config) -> Arc<crate::parcels::ParcelMap> {
    let bands: Vec<ParcelBand> = config
        .bands
        .iter()
        .map(|band| ParcelBand {
            min_x: band.from,
            max_x: band.to,
            owner: band.owner,
            group: Uuid::nil(),
            flags: band.seed.flags,
            name: format!("band{}", band.from),
        })
        .collect();
    let mut map = crate::parcels::test_parcel_bands(&bands);
    for (index, band) in config.bands.iter().enumerate() {
        let access: Vec<LandAccess> = band
            .seed
            .rows
            .iter()
            .map(|entry| LandAccess {
                agent: entry.agent,
                flags: entry.entry,
                expires: entry.expires,
            })
            .collect();
        let mut parcel = map.parcels()[index].clone();
        parcel.access = access;
        let mut next = map
            .replaced(parcel.local_id, parcel)
            .expect("the seeded band");
        // `LandObject.SetLandBitmap` (1342-1346) ends in `ForceUpdateLandInfo`
        // (1188-1331), so the centre point and the two AABBs
        // `GetNearestPointAlongDirection` (190-318) reads are computed here and
        // not left at zero: a parcel whose bitmap was only stored answers
        // `Vector2.Zero` for all three, so `minx == maxx` and the march answers
        // null at 201, 212 or 219 for every direction, which would make every
        // moving row refuse and pass for the wrong reason.
        next.update_geometry(None);
        map = next;
    }
    let managers = if config.estate_manager {
        vec![the_agent()]
    } else {
        Vec::new()
    };
    map.set_estate(Some(estate_owner()), managers, config.tax_free);
    // The pin's `Permissions.IsAdministrator` fold, which is also `IsGod`, so
    // one closure answers both: the oracle registers no handler for a god and a
    // `_ => false` one for everybody else (`Program.cs` 272-278).
    let god = row.god;
    map.set_administrator(Arc::new(move |agent| god && agent == the_agent()));
    Arc::new(map)
}

/// The scene every case builds on: the bands above, the wall seam, the region's
/// own size and the region name the access-list sentence interpolates.
fn seed(scene: &mut Scene, row: &Row) {
    *scene.wall_override.lock().unwrap() = Some(i64::from(REF_SECS) * 1_000_000_000);
    scene.region_info.sim_name = format!("Land-{}", row.name);
    scene.sim_geo.size = (REGION, REGION);
}

/// A rule row's world: no part, no presence and no recorder, which is what the
/// oracle's rule cases are. Seating a presence here would be a different world
/// from the one the recording ran, and the two answer the same only because
/// `IsRestrictedFromLand_inner` treats a missing presence and one that is not an
/// NPC alike (957-960) — a fact this file should not have to lean on.
fn world(row: &Row, config: &Config) -> Scene {
    let mut scene = scene_with(&parcels_for(row, config));
    seed(&mut scene, row);
    scene
}

/// The door's sink, as `teleports.rs` holds it: every `(agent, spec)` the frame
/// asks the circuit for.
type Seen = Arc<Mutex<Vec<(Uuid, ServerTeleport)>>>;

fn recorder() -> Seen {
    Arc::new(Mutex::new(Vec::new()))
}

fn seen_of(seen: &Seen) -> Vec<(Uuid, ServerTeleport)> {
    seen.lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone()
}

/// A door row's world: the rule row's world plus the script's part aboard, the
/// door's sink installed and the presence seated where the recording says the
/// avatar stood.  The part is the avatar's own, which is what keeps
/// `OsslAgentTeleportAllowed`'s first leg out of every recorded row; the one
/// case that turns that leg on is [`door_world_owned`].
fn door_world(row: &Row, config: &Config, seen: &Seen) -> Scene {
    door_world_owned(row, config, seen, the_agent())
}

/// [`door_world`] with the script's part given to `part_owner` instead of to the
/// avatar it moves.
fn door_world_owned(row: &Row, config: &Config, seen: &Seen, part_owner: Uuid) -> Scene {
    let start = *row.start.as_ref().expect("a door row carries its seat");
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(PART);
    // `OsslAgentTeleportAllowed`'s first leg (4501), `m_host.OwnerID == agentId`.
    // The pin's rig calls `LocalTeleport` on the presence and runs no permission
    // leg at all, so this is the one part of the door the recording does not
    // witness; giving it the avatar itself keeps the leg out of the way and the
    // five rows below witness the land rule and the move. The pin's own recorder
    // names the part's owner after neither agent: `LocalTeleports.cs` 457 gives
    // it `LtHost` on all thirteen sections, and its `permission-refused` section
    // (383) refuses by withdrawing the estate exemption that admits the other
    // twelve.
    part.owner_id = part_owner;
    let group = crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    };
    let mut scene = object_scene(
        vec![group],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.parcels = Some(parcels_for(row, config));
    seed(&mut scene, row);
    let record = Arc::clone(seen);
    scene.server_teleport_out = Some(Arc::new(move |agent, spec| {
        record
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push((agent, spec));
        true
    }));
    // `SceneHelpers.AddScenePresence` (543) with the case's own circuit data,
    // and then `AbsolutePosition = SeatPosition`. The body's camera axis is left
    // at zero, which is the harness client's own answer and what the four rows
    // whose packet carries a look of `0 0 0` recorded: 1966 reads `Lookat` and
    // 1971 normalises it, and a presence that never sampled a camera answers the
    // zero vector.
    // The seat's height is the recording's own column and not this file's. The
    // rig used to seed `SEAT_Z` here and then read that same constant back as
    // "the rig's own" figure in the comparison below, which left one number in
    // this file that the fixture also carries and no way to tell the two apart.
    let seat = [
        start[0],
        start[1],
        row.start_z.expect("a door row carries its seat's height"),
    ];
    let avatar = Avatar::new(the_agent(), pose_at(seat), false, serials());
    scene.presences.insert(the_agent(), avatar);
    scene
}

/// The call the binding names: `args=kvvvi`, the agent text then position,
/// velocity and look, then the flags (`os_local_teleport_agent.cpp`). The
/// velocity is zero on every door row, as the oracle's rig passes it.
fn door_call(row: &Row, config: &Config) -> SceneCall {
    SceneCall {
        func: SCENE_LOCAL_TELEPORT_AGENT,
        session: ferroan_scripting::SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(Uuid::from_u128(PART)),
        item: None,
        args: SceneArgs {
            texts: vec![the_agent().to_string().into_bytes()],
            ints: vec![config.flags as i32],
            vectors: vec![[row.at[0], row.at[1], DOOR_Z], [0.0; 3], config.look_at],
            ..SceneArgs::default()
        },
    }
}

/// The D150 compare for the rule. Every rule row's `allowed`, its two `ref`
/// parameters after the call and its `reason` are the pin's, over the parcels
/// the pin's own land module seeded, and `Scene::test_land_restrictions` must
/// answer all three of them.
///
/// The rows that tell a wrong port apart, and what each one separates:
///
/// - `clamp-low-x`, `clamp-low-y` against `clamp-high-x`, `clamp-high-y`: the
///   narrowing writes `0` below the region and `RegionSize - 0.5` above it, on
///   each axis alone. A port that narrowed both axes together, or that wrote the
///   region's size instead of the size less half a metre, fails one of the four.
/// - `clamp-band-kept`: 255.7 stands, because 4598 tests `>= RegionSizeX` and
///   not `>= RegionSizeX - 0.5`. This is the row that puts the inset on the
///   right side of the edge.
/// - `clamp-then-refuse`: the narrowed position goes back to the caller **and**
///   the call is refused. A port that returned the request's position on a
///   refusal answers `0` here and answers `255.5` on `clamp-high-x`, and a port
///   that narrowed after the judgement answers `-50`.
/// - `god-banned` and `god-no-parcel`: the god leg precedes both the ban
///   judgement and the null-land check (4606-4607), so a god is admitted over a
///   banned parcel and over a region with none, unmoved. `door-god-banned` shows
///   the same admission through the door, and the packet it sends is what tells
///   it apart from `door-refused`, where the position is the same and nothing is
///   sent.
/// - `no-parcel`: refused with an **empty** reason, which is neither sentence.
///   A port that fell through to the ban sentence answers `Cannot regioncross…`
///   here.
/// - `banned-neighbour` against `banned-neighbour-ranks-by-distance`: the same
///   march in two directions, so the ranking is by distance from the centre and
///   not by band order. The first moves west to east onto the middle band's left
///   edge at 100.5, the second moves from the middle band east onto the east
///   band's left edge at 200.5 — and `door-moved` records the same figure
///   through the door, so the rule's move and the door's move are one move.
/// - `banned-no-neighbour` against `access-list-refused`: the ban sentence
///   against the access-list sentence, which is what 4628's `if (banned)` chooses
///   between. The second embeds the region name, which is why every case builds
///   its own scene named after itself.
/// - `ban-expired-row`, `ban-row-other-agent`, `owner-exempt`,
///   `access-list-expired-row`: the four ways a list row stops counting — an
///   expired stamp, another agent's name, the parcel's own owner, and an expired
///   access row. Each admits where its sibling refuses.
/// - `taxfree-exempt` and `estate-manager-exempt`: the two remaining
///   exemptions, each turning off the configuration `banned-no-neighbour`
///   refuses.
///
/// The figures are compared exactly and not with a tolerance. Both sides are
/// `f32`: the oracle writes `ToString("R")`, the shortest string that reads back
/// as the same single, and Rust's parser returns the same single, while every
/// figure this rule computes is one arithmetic operation on the region's size
/// (`256 - 0.5`, `256 - 0.1`) or a cell count times four plus a half. A tolerance
/// wide enough to hide a last bit would also hide the half-metre against the
/// tenth, which is the pair the two clamp rows exist to tell apart.
#[test]
fn every_recorded_rule_matches_the_pin() {
    for (row, config) in rows().into_iter().zip(configurations()) {
        if row.kind != Kind::Rule {
            continue;
        }
        let scene = world(&row, &config);
        let found = scene.test_land_restrictions(the_agent(), [row.at[0], row.at[1], 0.0]);
        let name = row.name.as_str();
        assert_eq!(
            found.allowed,
            row.allowed.expect("a rule row carries its allowed"),
            "the {name} row's allowed"
        );
        assert_eq!(
            found.position[0], row.end[0],
            "the {name} row's narrowed or moved X"
        );
        assert_eq!(
            found.position[1], row.end[1],
            "the {name} row's narrowed or moved Y"
        );
        assert_eq!(
            found.reason, row.reason,
            "the {name} row's reason: the recording says {:?} and the rule answered {:?}",
            row.reason, found.reason
        );
    }
}

/// The D150 compare for the door, through the binding's own arm rather than
/// through `LocalTeleport` directly.
///
/// Every row answers the pin's void — `SceneAnswer::Value(SceneValue::Void)`,
/// which is what the body answers on all four of its refusals and on the move
/// alike (`LSLSystemAPI.cs` 13125-13130) — and every row leaves the presence at
/// the recording's `end_x`/`end_y`, which on `door-refused` is the seat and on
/// the other four is where the call put it.
///
/// The packet is the second witness, and the two together are what no rule row
/// can carry: a dash beside an unmoved avatar is 1941's return, and a number
/// beside a moved one is 1988's `SendLocalTeleport`. `door-moved`,
/// `door-god-banned` and `door-outside-region` carry 8208, `ViaLocation` (16)
/// and `IsFlying` (1 << 13) together, because flags 8 set `Flying` at 1957-1958
/// and 1963-1964 built the word from the presence after that;
/// `door-no-fly-bit` carries 16 alone, because flags 2 sets neither bit and
/// `Flying` is left where it was. A port that only ever *added* `IsFlying`, as
/// `EntityTransferModule.TeleportAgentWithinRegion` does at 746-747, answers 8208
/// on all four. The look is the third: `door-no-fly-bit` records `0 1 0`, the
/// caller's `<0, 3, 4>` with Z dropped and the vector normalised by 1966-1973,
/// while the other four record the presence's own zero camera axis, which the
/// flags they carry never ask 1966 to replace.
#[test]
fn every_recorded_door_matches_the_pin() {
    for (row, config) in rows().into_iter().zip(configurations()) {
        if row.kind != Kind::Door {
            continue;
        }
        let name = row.name.as_str();
        let start = *row.start.as_ref().expect("a door row carries its seat");
        let seat = [
            start[0],
            start[1],
            row.start_z.expect("a door row carries its seat's height"),
        ];
        let seen = recorder();
        let mut scene = door_world(&row, &config, &seen);
        let stood = {
            let avatar = scene.presences.get(&the_agent()).expect("the presence");
            avatar.pose.position
        };
        assert_eq!(
            stood, seat,
            "the {name} row's seat: the recording says the avatar stood at {seat:?}"
        );
        let answer = scene.scene_call(&door_call(&row, &config), None, None);
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "the {name} row's answer: the pin's body answers void on every leg"
        );
        let avatar = scene.presences.get(&the_agent()).expect("the presence");
        let after = avatar.pose.position;
        assert_eq!(
            [after[0], after[1]],
            row.end,
            "the {name} row's position after the call"
        );
        assert_eq!(
            after[2],
            row.end_z
                .expect("a door row carries the height after the call"),
            "the {name} row's height after the call: 1941 returns before any write, \
             so a refusal stands at the seat's, and an admitted row carries the one \
             1949-1953 left in it"
        );
        if row.flags.is_none() {
            // No packet went out, so 1941 returned before 1991's write and the
            // avatar has not moved at all — which is the row's pass condition
            // (`TASKS.md` 734: "a target position the land rule refuses, the
            // avatar unmoved"). All six figures this compares are recorded ones:
            // `start_x`/`start_y`/`start_z` for the seat and
            // `end_x`/`end_y`/`end_z` for the pose after the call. `door-refused`
            // is the row this witness is for and it asks for (60, 140, 40) from a
            // seat at (50, 128, 2), so a handler that wrote the requested
            // position and suppressed the packet moves the avatar and reddens all
            // six. The other four door rows are admitted and carry a `tpflags`,
            // so this branch runs once over the recording.
            assert_eq!(
                after, stood,
                "the {name} row's pose after a refusal: nothing is written at 1941, so the avatar has not moved"
            );
        }
        let sent = seen_of(&seen);
        match (row.flags, row.look, sent.as_slice()) {
            (None, None, []) => {
                // 1941's return: nothing sent, nothing moved, and the pose is
                // the seat the recording's `end` also names.
            }
            (
                Some(flags),
                Some(look),
                [
                    (
                        agent,
                        ServerTeleport::RequestLocalTeleport {
                            position,
                            look_at,
                            flags: sent_flags,
                        },
                    ),
                ],
            ) => {
                assert_eq!(
                    *agent,
                    the_agent(),
                    "the {name} row's packet is for the avatar"
                );
                assert_eq!(
                    *sent_flags, flags,
                    "the {name} row's tpflags: the pin sent {flags} and the arm sent {sent_flags}"
                );
                assert_eq!(*look_at, look, "the {name} row's look vector");
                assert_eq!(
                    *position,
                    [
                        row.end[0],
                        row.end[1],
                        row.end_z
                            .expect("a door row carries the height after the call"),
                    ],
                    "the {name} row's packet carries the position the arm wrote, the \
                     height 1988 sends with it and not the request's own"
                );
            }
            other => panic!(
                "the {name} row's packet: the recording carries {:?} and {:?}, and the \
                 door was asked for {other:?}",
                row.flags, row.look
            ),
        }
    }
}

/// How many times one limit id has reported under one action, read off the
/// counter the readout keeps, and `None` when the readout carries no such line.
/// The readout is process-global and every test in this binary shares it, so a
/// caller compares a count taken before a call with one taken after rather than
/// reading for zero.
fn hits(id: &str, action: &str) -> Option<u64> {
    let needle = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"{action}\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&needle))
        .and_then(|count| count.trim().parse().ok())
}

/// The one new bound this row adds, reached through the binding's own arm and
/// read off the readout.
///
/// The pin keeps a non-finite velocity and refuses nothing here: `LocalTeleport`
/// clamps the caller's vector with four comparisons against zero and an edge
/// (1914-1938) and never against finiteness, so `NaN < 0` and `NaN > 0` are both
/// false and a `NaN` component survives wherever the row sits; the survivor is
/// stored at 1996 and the position it produced is sent at 1999. Ferroan refuses
/// one to `[0.0; 3]` for the pose and for the walking stand-in, because the
/// stand-in integrates `physics_velocity` through `walk::integrate` and
/// `walk::fail_border` and its border correction doubles the velocity, so an
/// infinity left in one leaves an infinite position behind and a position does
/// reach the wire. `docs/found/Q511c.md` records the divergence and
/// `docs/limits/script.teleport-nonfinite-velocity.md` carries the id; this is
/// the test that reaches it, which Q511b's could not because nothing outside
/// reached the field then.
///
/// The guard is a finiteness test and **not** a bound on the magnitude, so
/// `f32::MAX` passes and the doubling overflows on its own. That is the pin's
/// own answer and the local-teleport recording's `max-finite` row requires
/// Ferroan to match it; nothing here bounds it either.
///
/// The count is a lower bound and not a delta. Q511b's replay drives three
/// non-finite rows through the viewer's own door, `Request::Teleport`, and this
/// row moved that arm's inline zeroing into the shared
/// `scene_local_teleport::finite_teleport_velocity` and gave the zeroing the
/// report it never had, so the two doors now name the same id and differ only in
/// the route they pass. Libtest runs both modules' bodies in parallel threads of
/// one process and the counter map is process-global, so `after - before` is a
/// race rather than a proof; `>= before + 1` is not. What is exclusive to this
/// test is the refusal itself — only this call writes this pose, and the zeroed
/// pose and stand-in velocity are what the guard leaves — so a zeroed velocity
/// beside a count that moved is the pair that witnesses it.
#[test]
fn a_non_finite_velocity_is_refused_and_counted() {
    const ID: &str = "script.teleport-nonfinite-velocity";
    let config = Config {
        name: "nonfinite",
        bands: all_clean(),
        estate_manager: false,
        tax_free: false,
        // Flags 1: the momentum leg at 1993, and the send gate at 1955 stays
        // shut because `0x1e` does not include bit 0, so nothing is sent and the
        // pose is the whole of what the call leaves behind.
        flags: 1,
        look_at: LOOK,
    };
    let row = Row {
        kind: Kind::Door,
        name: "nonfinite".to_owned(),
        god: false,
        at: [128.0, 128.0],
        allowed: None,
        reason: String::new(),
        flags: None,
        look: None,
        start: Some([128.0, 128.0]),
        end: [128.0, 128.0],
        // A rig row, so neither height is a recorded figure and nothing below
        // reads either: the seat is this file's own and the pose after a
        // refused call is compared against the seat directly.
        start_z: Some(SEAT_Z),
        end_z: None,
    };
    let seen = recorder();
    let mut scene = door_world(&row, &config, &seen);
    // The binding's own call with one vector slot replaced, so the shape the
    // marker builds — the agent text, the three vectors and the flags — is the
    // shape the test drives and not a second shape that happens to work.
    let call = |velocity: [f32; 3]| {
        let mut driven = door_call(&row, &config);
        driven.args.vectors[1] = velocity;
        driven
    };

    // A finite row first: the pose carries it whole, and the readout is shown to
    // parse before the row that must move it.
    let before = hits(ID, "drop").unwrap_or(0);
    let answer = scene.scene_call(&call([1.0, 2.0, 3.0]), None, None);
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let avatar = scene.presences.get(&the_agent()).expect("the presence");
    assert_eq!(
        avatar.pose.velocity,
        [1.0, 2.0, 3.0],
        "a finite velocity reaches the pose whole"
    );
    assert_eq!(
        avatar.body.step_velocity(),
        [1.0, 2.0, 3.0],
        "a finite velocity reaches the stand-in whole"
    );
    assert!(
        hits(ID, "drop").unwrap_or(0) >= before,
        "the finite row crossed no bound"
    );
    assert!(
        seen_of(&seen).is_empty(),
        "the finite row's flags do not open the 1955 gate, so nothing is sent"
    );

    // A `NaN` component, which 1914-1938's four comparisons leave in place
    // because `NaN < 0` and `NaN > 0` are both false.
    let answer = scene.scene_call(&call([f32::NAN, 0.0, 0.0]), None, None);
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let avatar = scene.presences.get(&the_agent()).expect("the presence");
    assert_eq!(
        avatar.pose.velocity, [0.0; 3],
        "the NaN row's pose velocity was refused"
    );
    assert_eq!(
        avatar.body.step_velocity(),
        [0.0; 3],
        "the NaN row's stand-in step velocity was refused"
    );
    let after = hits(ID, "drop");
    assert!(
        after.is_some(),
        "the readout carries the id once a call has crossed it"
    );
    assert!(
        after.unwrap_or(0) > before,
        "the refusal counted: the readout held {before} and holds {after:?}"
    );
}

/// The script's permission leg, which no row on this side witnesses.
///
/// `OsslAgentTeleportAllowed` (`LSLSystemAPI.cs` 4500-4504) is the binding's
/// fourth exit and the only one whose answer turns on **who owns the script's
/// part** rather than on where the avatar stands: the part's own owner (4501), a
/// `PERMISSION_TELEPORT` grant on the script's item (4502), or the land under the
/// seat read against that owner, the estate and the part's group
/// (`OsslLandOwnerAllows` 12607-12617). Every recorded door row here owns its
/// part to the avatar it moves, so 4501 answers true on all five and the leg is
/// never the reason a row refuses; deleting the call at
/// `scene_local_teleport.rs` 365 left `every_recorded_door_matches_the_pin` and
/// every other case in this file green, which is a vacuity and not a coverage.
///
/// The rig is the recording's `permission-refused` section
/// (`fixtures/script-oracle/local-teleports.txt` 205-219), the one section of the
/// thirteen whose refusal is this leg and not the land rule. The pin refused it
/// at 13128 and left the avatar at (128, 128, 25) with no packet, and the way it
/// did so is recorded: the part's owner is `LtHost` on all thirteen sections
/// (`LocalTeleports.cs` 457), neither agent, and that section alone gives the
/// estate to the stranger (383), so `IsEstateManagerOrOwner` — the conjunct that
/// admits the other twelve — answers false and the seat's NO LAND parcel falls
/// through to 12616's `!IsGroupOwned`.
///
/// Ferroan cannot seat a NO LAND parcel: `ossl_land_owner_allows` answers **true**
/// where no parcel exists (`frame.rs` 34748-34755), which is the pin's
/// `landdata == null` leg at 12610-12611 and not the harness's land channel
/// answering a fresh nobody-owned parcel (`TestLandChannel.cs` 78-83, 110-112).
/// So this rig seeds the three clean bands instead and refuses at the same
/// 12616 conjunct: the seat's parcel is the middle band, whose owner is neither
/// the part's nor the estate's, and whose group is nil. The stranger is the
/// recording's own (`...511c002`, 177) and owns the part here, where the
/// recording's part owner is the host.
///
/// Both halves run on one world that differs only in the part's owner, and the
/// first is what makes the second a refusal of the permission and not of the
/// destination: with the avatar owning the part the same call moves it onto the
/// middle band's clean ground and sends the packet, so 1940 admits the position
/// on both sides and only 13128 separates them.
#[test]
fn the_script_permission_leg_refuses_a_part_the_avatar_does_not_own() {
    let config = Config {
        name: "permission",
        bands: all_clean(),
        estate_manager: false,
        tax_free: false,
        // 8: bit 3, the `Flying` leg at 1957, which opens the gate at 1955 and
        // leaves 1993's momentum leg shut — the same word the rule rows pass.
        // The seat holds no physics actor, so `Body::set_flying` writes and
        // `Body::flying` still answers false and the packet carries
        // `ViaLocation` alone.
        flags: 8,
        look_at: LOOK,
    };
    let row = Row {
        kind: Kind::Door,
        name: "permission".to_owned(),
        god: false,
        // Inside the middle band and on clean ground, so 1940 admits the
        // position and its march has no banned parcel to move it onto.
        at: [150.0, 150.0],
        allowed: None,
        reason: String::new(),
        flags: None,
        look: None,
        start: Some([128.0, 128.0]),
        end: [150.0, 150.0],
        // The seat's height is the one this row mirrors: `fixtures/script-oracle/
        // local-teleports.txt` 205-219 records `seat 128 128 25` and the avatar
        // after the refusal at `128 128 25`. The height after the call is not in
        // that recording and nothing below reads it.
        start_z: Some(25.0),
        end_z: None,
    };

    // The half that admits: the avatar owns the part, so 4501 answers true.
    let seen = recorder();
    let mut scene = door_world_owned(&row, &config, &seen, the_agent());
    let stood = scene
        .presences
        .get(&the_agent())
        .expect("the presence")
        .pose
        .position;
    let answer = scene.scene_call(&door_call(&row, &config), None, None);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the pin's body answers void on every leg, admitted or refused"
    );
    let moved = scene
        .presences
        .get(&the_agent())
        .expect("the presence")
        .pose
        .position;
    assert_eq!(
        [moved[0], moved[1]],
        row.at,
        "the avatar owning the part admits the call, and the clean band moves it nowhere, so the destination is what it asked for"
    );
    assert_ne!(
        moved, stood,
        "the rig is live: the admitting half wrote a pose, so the refusing half's unchanged pose below is a refusal and not a world nothing happens in"
    );
    assert_eq!(
        seen_of(&seen).len(),
        1,
        "the admitting half's packet: 1955's gate opened on bit 3"
    );

    // The half that refuses: the recorded stranger owns the part.
    let seen = recorder();
    let mut scene = door_world_owned(&row, &config, &seen, stranger());
    let stood = scene
        .presences
        .get(&the_agent())
        .expect("the presence")
        .pose
        .position;
    assert_eq!(
        [stood[0], stood[1]],
        [128.0, 128.0],
        "the rig seats the avatar where the refusing half must leave it"
    );
    let answer = scene.scene_call(&door_call(&row, &config), None, None);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "13128 answers nothing: no value, no sleep, no marker"
    );
    let after = scene
        .presences
        .get(&the_agent())
        .expect("the presence")
        .pose
        .position;
    assert_eq!(
        after, stood,
        "the stranger's call wrote nothing at all: 13128 returns before 1940, so no pose, no flight, no momentum"
    );
    assert!(
        seen_of(&seen).is_empty(),
        "and no packet: the circuit was never asked, which is what separates this refusal from one 1940 would have made"
    );
}

/// 13127's second disjunct: a presence the entity transfer has marked refuses a
/// script's local teleport before the permission check and before the move.
///
/// The rig is the recording's `in-transit` section
/// (`fixtures/script-oracle/local-teleports.txt` 190-204), the one of the
/// thirteen whose refusal is this leg and not the land rule and not the part's
/// owner: a seat and an avatar both at (128, 128, 25), a call to (40, 60, 5)
/// carrying a velocity of (1, -2, 3), a look of (0, 1, 0) and flags 8, the
/// script's own `llSay` still running, and **no `packet` line** where every
/// admitting section beside it carries one. The pin returns on
/// `ScenePresence.IsInTransit` at `LSLSystemAPI.cs` 13127, ahead of the
/// `OsslAgentTeleportAllowed` permission check at 13128 and ahead of the call at
/// 13129, and the flag is the entity-transfer module's mark on the presence:
/// raised at `EntityTransferModule.cs` 1007 beside the `SendTeleportStart` 1015
/// sends and cleared on every exit of that transfer.
///
/// The mark reaches the presence the way the pin's reaches its own — an
/// [`Inbound::Agent`] post whose update carries the word, which the frame stores
/// before the significance gate decides anything about the packet. The update
/// itself is dropped, because [`Body::apply`] discards a child, an in-transit or
/// a stale-sequence update and that is the pin's `HandleAgentUpdate` early
/// return at `LLClientView.cs` 8833-8844, so the pose is untouched and the two
/// halves below differ in the word and in nothing else. The control half is what
/// makes the second a refusal of the transfer and not of the destination: the
/// same call on the same world, the part still the avatar's own and the ground
/// still clean, moves the avatar and sends a packet.
#[test]
fn a_transfer_marked_presence_refuses_a_script_local_teleport() {
    let config = Config {
        name: "transit",
        bands: all_clean(),
        estate_manager: false,
        tax_free: false,
        // 8: bit 3, the word the recording's call carries, which also opens the
        // gate at 1955 so that the control half sends.
        flags: 8,
        look_at: LOOK,
    };
    let row = Row {
        kind: Kind::Door,
        name: "transit".to_owned(),
        god: false,
        at: [40.0, 60.0],
        allowed: None,
        reason: String::new(),
        flags: None,
        look: None,
        start: Some([128.0, 128.0]),
        end: [128.0, 128.0],
        // The recording's own seat, `seat 128 128 25`, and the height a refusal
        // leaves there. Nothing reads `end_z` on a rig row.
        start_z: Some(25.0),
        end_z: None,
    };
    // The recording's call, vectors and all. `door_call` builds the shape the
    // binding names and takes the request's height and the velocity from the rig,
    // which are `DOOR_Z` and zero; the section's own figures are (40, 60, 5) and
    // (1, -2, 3).
    let call = || {
        let mut driven = door_call(&row, &config);
        driven.args.vectors = vec![[row.at[0], row.at[1], 5.0], [1.0, -2.0, 3.0], LOOK];
        driven
    };

    // The half that admits: no mark, so 13127's second disjunct is false and the
    // call runs on to 1940, which admits clean ground, and on to 1955's gate.
    let seen = recorder();
    let mut scene = door_world(&row, &config, &seen);
    let stood = scene
        .presences
        .get(&the_agent())
        .expect("the presence")
        .pose
        .position;
    let answer = scene.scene_call(&call(), None, None);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the pin's body answers void on every leg, admitted or refused"
    );
    let moved = scene
        .presences
        .get(&the_agent())
        .expect("the presence")
        .pose
        .position;
    assert_eq!(
        [moved[0], moved[1]],
        row.at,
        "the control half: an unmarked presence on clean ground goes where the script asked, so the destination is reachable and the refusal below is not about it"
    );
    assert_ne!(
        moved, stood,
        "the rig is live: the control half wrote a pose"
    );
    assert_eq!(
        seen_of(&seen).len(),
        1,
        "and its packet went out, which is the figure the `in-transit` section's missing `packet` line is measured against"
    );

    // The half the recording holds: the same world with the transfer's word
    // posted through the frame's own inbound path.
    let seen = recorder();
    let mut scene = door_world(&row, &config, &seen);
    let stood = scene
        .presences
        .get(&the_agent())
        .expect("the presence")
        .pose
        .position;
    let mut transit = walking_update(0, 1, 0);
    transit.in_transit = true;
    apply(
        Inbound::Agent {
            agent: the_agent(),
            update: transit,
        },
        &mut scene,
    );
    assert!(
        scene
            .presences
            .get(&the_agent())
            .expect("the presence")
            .in_transit,
        "the frame stored the transfer's word on the presence, and 13127 reads the presence and not the packet"
    );
    let answer = scene.scene_call(&call(), None, None);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "13127 answers nothing: no value, no sleep, no marker"
    );
    let after = scene
        .presences
        .get(&the_agent())
        .expect("the presence")
        .pose
        .position;
    assert_eq!(
        after, stood,
        "the marked presence did not move: 13127 returns before 1940 and before the `AbsolutePosition = newpos` at 1987, which flags 8 opens the gate for"
    );
    assert!(
        seen_of(&seen).is_empty(),
        "and no packet: the circuit was never asked, which is the recording's own witness and not a quiet refusal elsewhere"
    );
}

/// A crossing raises the region's own word and its settlement clears it, with no
/// movement update anywhere (Q511c).
///
/// The leg above marks the presence through an [`Inbound::Agent`] post, which is
/// how a viewer's movement update carries the word. That is also the gap. The pin
/// raises `IsInTransit` inside `EntityTransferModule.TeleportAgentWithinRegion`
/// at `EntityTransferModule.cs` 1007, beside the `SendTeleportStart` it sends at
/// 1015, and clears it at every exit of that transfer, 1103 being the failure
/// exit before `SendTeleportFailed`. Neither transition is a packet from the
/// viewer and neither carries a word the update does not, so a viewer that stops
/// moving leaves the frame's copy stale in the admitting direction between the
/// hop starting and its next update — the door's guard reads the presence, and a
/// permitted call walks through — and falsely marked in the other direction for a
/// transfer that fails, since a stationary viewer then keeps a word that is no
/// longer true. Both are now [`Inbound::InTransit`], which the circuit posts from
/// the hop and from the settlement, behind any update it is still holding.
///
/// Nothing below posts a movement update. Each world is fresh and carries the
/// seat, the clean ground and flags 8, so the refusal and the readmission differ
/// in the region's word and in nothing else.
#[test]
fn a_region_crossing_marks_the_door_and_its_settlement_clears_it() {
    let config = Config {
        name: "transit-inbound",
        bands: all_clean(),
        estate_manager: false,
        tax_free: false,
        // 8: bit 3, the recording's own word, which also opens the gate at 1955
        // so that the halves which admit send.
        flags: 8,
        look_at: LOOK,
    };
    let row = Row {
        kind: Kind::Door,
        name: "transit-inbound".to_owned(),
        god: false,
        at: [40.0, 60.0],
        allowed: None,
        reason: String::new(),
        flags: None,
        look: None,
        start: Some([128.0, 128.0]),
        end: [128.0, 128.0],
        // The recording's own seat, and the height a refusal leaves there.
        start_z: Some(25.0),
        end_z: None,
    };
    // The recording's call, vectors and all, as above.
    let call = || {
        let mut driven = door_call(&row, &config);
        driven.args.vectors = vec![[row.at[0], row.at[1], 5.0], [1.0, -2.0, 3.0], LOOK];
        driven
    };
    let seat = |scene: &Scene| {
        scene
            .presences
            .get(&the_agent())
            .expect("the presence")
            .pose
            .position
    };
    let marked = |scene: &Scene| {
        scene
            .presences
            .get(&the_agent())
            .expect("the presence")
            .in_transit
    };

    // The control: no word at all, so 13127's second disjunct is false and the
    // call runs on to clean ground and to the gate.
    let seen = recorder();
    let mut scene = door_world(&row, &config, &seen);
    let stood = seat(&scene);
    assert!(!marked(&scene), "a fresh presence starts unmarked");
    let answer = scene.scene_call(&call(), None, None);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the pin's body answers void on every leg, admitted or refused"
    );
    assert_eq!(
        [seat(&scene)[0], seat(&scene)[1]],
        row.at,
        "the control half: the same call on an unmarked presence goes where the script asked"
    );
    assert_ne!(
        seat(&scene),
        stood,
        "the rig is live: the control half wrote a pose"
    );
    assert_eq!(
        seen_of(&seen).len(),
        1,
        "and its packet went out, which is the figure the readmission below is measured against"
    );

    // The second world carries the raise, the refusal and the clear.
    let seen = recorder();
    let mut scene = door_world(&row, &config, &seen);
    let stood = seat(&scene);
    apply(
        Inbound::InTransit {
            agent: the_agent(),
            transit: true,
            local_transit: false,
        },
        &mut scene,
    );
    assert!(
        marked(&scene),
        "the region's word reached the presence with no viewer traffic behind it, which is the gap an update alone leaves open"
    );
    let answer = scene.scene_call(&call(), None, None);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "13127 answers nothing: no value, no sleep, no marker"
    );
    assert_eq!(
        seat(&scene),
        stood,
        "the marked presence did not move, and no movement update has arrived to have carried the word"
    );
    assert!(
        seen_of(&seen).is_empty(),
        "and no packet: the circuit was never asked"
    );

    // The settlement's transition, on the same world and the same call.
    apply(
        Inbound::InTransit {
            agent: the_agent(),
            transit: false,
            local_transit: false,
        },
        &mut scene,
    );
    assert!(
        !marked(&scene),
        "the settle cleared the word, so a transfer that ends without landing leaves the presence as it was"
    );
    let answer = scene.scene_call(&call(), None, None);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the pin's body answers void on every leg, admitted or refused"
    );
    assert_eq!(
        [seat(&scene)[0], seat(&scene)[1]],
        row.at,
        "and the same call now admits: the clear is the pin's own at `EntityTransferModule.cs` 1103, not a second refusal path"
    );
    assert_eq!(
        seen_of(&seen).len(),
        1,
        "and its packet went out — one on this recorder, so the readmission is the call and not two of them"
    );
}

/// 1963's `Flying` is the getter, and the packet carries what the getter
/// answers after the two legs wrote — which is not what the call asked for on a
/// presence with no physics actor.
///
/// `ScenePresence.Flying`'s getter (330) is `PhysicsActor != null &&
/// PhysicsActor.Flying` and its setter (331-335) is
/// `if (PhysicsActor != null) PhysicsActor.Flying = value`, so a force-fly on a
/// presence with no actor writes nothing and 1963 reads false: the packet
/// carries `TeleportFlags.ViaLocation` alone. Ferroan keeps the same split —
/// `Body::set_flying` stores the word and `Body::flying` gates it on the actor
/// (motion.rs 874-876 and 991-993) — but the leg used to hand the packet the
/// **local** the bit set, which is the request and not the state. The review
/// measured it: 8208 on this side against 16 on Pin10 for the same admitted
/// force-fly with the actor removed.
///
/// Both halves run on one rig and one configuration. The first is the recorded
/// `door-moved` row's own, whose seat does hold an actor and whose 8208 the
/// fixture carries; the second removes the actor and nothing else, so the pair
/// witnesses the getter rather than merely the absence of a bit.
#[test]
fn the_packet_carries_the_flight_state_and_not_the_requested_bit() {
    let config = Config {
        name: "fly",
        bands: all_clean(),
        estate_manager: false,
        tax_free: false,
        // 8: bit 3, `Flying = true` at 1958, which also opens the gate at 1955.
        flags: 8,
        look_at: LOOK,
    };
    let row = Row {
        kind: Kind::Door,
        name: "fly".to_owned(),
        god: false,
        at: [150.0, 150.0],
        allowed: None,
        reason: String::new(),
        flags: None,
        look: None,
        start: Some([128.0, 128.0]),
        end: [150.0, 150.0],
        // A rig row, so neither height is a recorded figure and nothing below
        // reads either; this test compares the flag word the packet carries.
        start_z: Some(SEAT_Z),
        end_z: None,
    };

    // With the actor: the setter writes, the getter answers, and the packet
    // carries `ViaLocation | IsFlying` — 16 and 8192, the word the fixture's
    // `door-moved` row records in decimal.
    let seen = recorder();
    let mut scene = door_world(&row, &config, &seen);
    let answer = scene.scene_call(&door_call(&row, &config), None, None);
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let sent = seen_of(&seen);
    let [
        (
            _,
            ServerTeleport::RequestLocalTeleport {
                flags: sent_flags, ..
            },
        ),
    ] = sent.as_slice()
    else {
        panic!("an admitted force-fly sends one packet and this rig sent {sent:?}");
    };
    assert_eq!(
        *sent_flags, 8208,
        "a seat that holds an actor flies, and 1963 reads it: 8208 is the word the fixture records for door-moved"
    );

    // Without: the setter stores the word, the getter refuses it, and the packet
    // drops the bit.
    let seen = recorder();
    let mut scene = door_world(&row, &config, &seen);
    scene
        .presences
        .get_mut(&the_agent())
        .expect("the presence")
        .body
        .set_actor(false);
    let answer = scene.scene_call(&door_call(&row, &config), None, None);
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let avatar = scene.presences.get(&the_agent()).expect("the presence");
    assert!(
        avatar.body.view().flying,
        "1958 asked for flight and Ferroan's setter stores the word even with no actor, as the pin's property does not: the divergence is in the getter and not here"
    );
    assert!(
        !avatar.body.flying(),
        "and the getter gates it on the actor, which is `PhysicsActor != null` at 330"
    );
    let sent = seen_of(&seen);
    let [
        (
            _,
            ServerTeleport::RequestLocalTeleport {
                flags: sent_flags, ..
            },
        ),
    ] = sent.as_slice()
    else {
        panic!("the actor-less force-fly still sends one packet and this rig sent {sent:?}");
    };
    assert_eq!(
        *sent_flags, 16,
        "`ViaLocation` alone: 1963 read the getter and the getter answered false, which is the 16 the review measured on Pin10"
    );
}

/// 1993-1997 writes the momentum and clears nothing the viewer was holding.
///
/// `PhysicsActor?.SetMomentum(newvel)` (1995) reaches `JoltCharacter.SetMomentum`
/// (378) and `CarryOn` (390-400), which stores `_velocity` (392), hands the
/// momentum to the backend as a carry (397-398) and then calls `PushMovement()`
/// (399) — and `PushMovement` (239-248) re-sends `ToS(DesiredVelocity())` (245),
/// `DesiredVelocity` (254-265) scaling the **still-held** `_targetVelocity`. An
/// avatar holding forward keeps holding forward across a momentum write.
///
/// Ferroan's `_targetVelocity` is `motion.target_velocity`, the field
/// [`Body::request_velocity`] reads (motion.rs 1384-1386) and Q153c's character
/// owner feeds to `SetCharacterMovement`. This leg used to call
/// [`Body::halt_command`], which is the port of the **viewer's** door —
/// `sp.Velocity = Vector3.Zero` at `EntityTransferModule.cs` 764, with a new
/// actor at rest — and it zeroes that field (motion.rs 953-956), so a held
/// forward request came back as (0, 0, 0) and the stand-in stepped from nothing
/// while the pin re-sent the request. The call is gone; this is its witness.
///
/// The held command is put there the way the pin's own is — a move-to target
/// with a speed, then the movement half that forms the request from it
/// (`ScenePresence.cs` 3296-3300 and the walk the target drives) — and read
/// before the call and after it. The two velocities the pin **does** write are
/// compared against the momentum, so the test does not pass by writing nothing.
#[test]
fn a_held_movement_request_survives_a_momentum_write() {
    const MOMENTUM: [f32; 3] = [4.0, -2.0, 0.0];
    /// The speed the held command carries: the figure the review's frame probe
    /// measured a held forward request at, and the one `DesiredVelocity` would
    /// scale from.
    const HELD_SPEED: f32 = 2.4576;
    let config = Config {
        name: "momentum",
        bands: all_clean(),
        estate_manager: false,
        tax_free: false,
        // 1: bit 0, the momentum leg at 1993. The gate at 1955 stays shut on
        // `0x1e`, so nothing is sent and the pose is the whole of what the call
        // leaves behind.
        flags: 1,
        look_at: LOOK,
    };
    let row = Row {
        kind: Kind::Door,
        name: "momentum".to_owned(),
        god: false,
        at: [150.0, 150.0],
        allowed: None,
        reason: String::new(),
        flags: None,
        look: None,
        start: Some([128.0, 128.0]),
        end: [150.0, 150.0],
        // A rig row, so neither height is a recorded figure and nothing below
        // reads either; this test compares the two velocities the call leaves.
        start_z: Some(SEAT_Z),
        end_z: None,
    };
    let seen = recorder();
    let mut scene = door_world(&row, &config, &seen);
    {
        let avatar = scene.presences.get_mut(&the_agent()).expect("the presence");
        avatar
            .body
            .set_move_to_target([160.0, 128.0, 2.0], HELD_SPEED, false);
        avatar.body.add_move_to_target_movement([1.0, 0.0, 0.0], 0);
    }
    let held = scene
        .presences
        .get(&the_agent())
        .expect("the presence")
        .body
        .request_velocity();
    assert_eq!(
        held,
        [HELD_SPEED, 0.0, 0.0],
        "the rig holds a forward command, normalised and scaled by the move-to target's speed"
    );
    // The binding's own call with the momentum vector in the velocity slot.
    let mut driven = door_call(&row, &config);
    driven.args.vectors[1] = MOMENTUM;
    let answer = scene.scene_call(&driven, None, None);
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let avatar = scene.presences.get(&the_agent()).expect("the presence");
    assert_eq!(
        avatar.body.request_velocity(),
        held,
        "1993-1997 does not clear the movement request: `CarryOn` ends in `PushMovement()`, which re-sends the held `_targetVelocity`"
    );
    assert_ne!(
        avatar.body.request_velocity(),
        [0.0, 0.0, 0.0],
        "the command the leg used to zero is the one the pin re-sends"
    );
    assert_eq!(
        avatar.pose.velocity, MOMENTUM,
        "1996's `m_velocity = newvel`, which is the pose's velocity and the wire-facing word"
    );
    assert_eq!(
        avatar.body.step_velocity(),
        MOMENTUM,
        "392's `_velocity`, which is what the stand-in's next step walks from"
    );
    assert!(
        seen_of(&seen).is_empty(),
        "flags 1 leaves the 1955 gate shut, so no packet and nothing for this test to confuse with the pose"
    );
}
