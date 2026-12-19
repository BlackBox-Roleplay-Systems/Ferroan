// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q716 (P5.13f) — the estate flag write on the frame: the door, the nine
//! assignments, the read of `AllowEnvironmentOverride` before them, the
//! parcel-environment clear on the allowed-to-disallowed transition and the
//! one `estateupdateinfo` the UDP path sends.
//!
//! The pin's own handlers are `EstateManagementModule.HandleEstateChangeInfo`
//! (2216-2278) and `handleEstateChangeInfoCap` (2280-2307), and the clear they
//! both reach is `Scene.ClearAllParcelEnvironments` (Scene.cs 6334-6342). What
//! those rows measure is recorded in the `estatechange` and `estatechangecap`
//! groups of `fixtures/region-write`; what this file measures is the Ferroan
//! frame doing the same six steps in the same order on the same scene state.
//!
//! Every assertion below is relative to the estate the frame started with, not
//! to a transcribed default: each test reads the model back through
//! [`TerrainFrame::region_info_state`] before it writes, so a change to the
//! fresh `EstateInfo` initialisers moves the fixture and not the claim.

use super::*;
use crate::estate_flag_write::{
    EstateCapWrite, EstateFlagInput, EstateFlagWrite, EstateFlagWriteOutcome,
};
use crate::parcels::ParcelMap;
use crate::region_info::EstateInfo;

const AGENT: Uuid = Uuid::from_u128(0x716);
const INVOICE: Uuid = Uuid::from_u128(0xe7a7e);
const OWNER: Uuid = Uuid::from_u128(3);

/// The nine masks `HandleEstateChangeInfo` tests (2220-2266), in the order the
/// method reads them.
const BITS: [u32; 9] = [
    0x0000_8000, // PublicAccess
    0x0000_0020, // TaxFree, negated
    0x0000_0200, // AllowEnvironmentOverride
    0x0010_0000, // AllowDirectTeleport
    0x0080_0000, // DenyAnonymous
    0x0100_0000, // DenyIdentified
    0x0200_0000, // DenyTransacted
    0x1000_0000, // AllowVoice
    0x4000_0000, // DenyMinors
];

fn flag_frame(parcels: Option<ParcelMap>) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        parcels,
        Arc::new(vec![]),
        None,
        crate::stored_scene::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap()
}

/// A frame whose two parcels both hold a windlight, so a clear has something to
/// move. Local id 1 is at version 7 and local id 2 at −3; neither is at the
/// loader's −1.
fn parcelled() -> ParcelMap {
    let mut parcels = ParcelMap::test_east_west(OWNER, 0);
    parcels.set_test_environment(0, 7, Some("a windlight"));
    parcels.set_test_environment(1, -3, Some("another windlight"));
    parcels
}

fn write(frame: &TerrainFrame, input: EstateFlagInput) -> EstateFlagWriteOutcome {
    frame
        .estate_flag_write(input)
        .expect("the frame takes the write")
        .blocking_wait()
        .expect("the frame answers it")
}

fn estate(frame: &TerrainFrame) -> EstateInfo {
    frame
        .region_info_state()
        .expect("the frame answers the state")
        .blocking_wait()
        .expect("the state resolves")
        .0
        .estate
}

fn udp(write: EstateFlagWrite) -> EstateFlagInput {
    EstateFlagInput::Udp {
        write,
        agent: AGENT,
        invoice: INVOICE,
    }
}

/// One field at a time, against the estate the frame started with. A field the
/// write did not intend to move is the mistake this shape catches: an `apply`
/// that assigned the same value to two fields, or a mask read off the wrong
/// bit, both move a field this row did not name.
fn moved(before: &EstateInfo, after: &EstateInfo) -> Vec<&'static str> {
    let mut names = Vec::new();
    if after.public_access != before.public_access {
        names.push("public_access");
    }
    if after.tax_free != before.tax_free {
        names.push("tax_free");
    }
    if after.allow_environment_override != before.allow_environment_override {
        names.push("allow_environment_override");
    }
    if after.allow_direct_teleport != before.allow_direct_teleport {
        names.push("allow_direct_teleport");
    }
    if after.deny_anonymous != before.deny_anonymous {
        names.push("deny_anonymous");
    }
    if after.deny_identified != before.deny_identified {
        names.push("deny_identified");
    }
    if after.deny_transacted != before.deny_transacted {
        names.push("deny_transacted");
    }
    if after.allow_voice != before.allow_voice {
        names.push("allow_voice");
    }
    if after.deny_minors != before.deny_minors {
        names.push("deny_minors");
    }
    names
}

/// The UDP write stores the nine and answers with one detail packet. The pin
/// sends the packet at 2277, after the store at 2268 and the clear at
/// 2270-2273, and sends it to the requester alone — not to the region — so the
/// count is one and the estate is the whole of what changed.
#[test]
fn the_udp_write_stores_the_nine_and_answers_one_detail_packet() {
    let frame = flag_frame(None);
    let before = estate(&frame);
    let flags = EstateFlagWrite {
        public_access: !before.public_access,
        tax_free: !before.tax_free,
        allow_environment_override: !before.allow_environment_override,
        allow_direct_teleport: !before.allow_direct_teleport,
        deny_anonymous: !before.deny_anonymous,
        deny_identified: Some(!before.deny_identified),
        deny_transacted: Some(!before.deny_transacted),
        allow_voice: !before.allow_voice,
        deny_minors: !before.deny_minors,
    };
    let outcome = write(&frame, udp(flags));
    let after = estate(&frame);
    assert_eq!(
        moved(&before, &after),
        vec![
            "public_access",
            "tax_free",
            "allow_environment_override",
            "allow_direct_teleport",
            "deny_anonymous",
            "deny_identified",
            "deny_transacted",
            "allow_voice",
            "deny_minors",
        ],
        "all nine moved and nothing else did"
    );
    assert_eq!(after.public_access, !before.public_access);
    assert_eq!(after.tax_free, !before.tax_free);
    assert_eq!(after.deny_minors, !before.deny_minors);
    assert_eq!(outcome.detail_packets, 1, "2277 sends one packet");
    assert!(
        !outcome.environments_cleared,
        "the override did not go from allowed to disallowed"
    );
    assert_eq!(outcome.parcels_cleared, 0);
    // The invoice and the agent reach the packet and nothing else: the write
    // takes them from the request and the model carries neither. What the
    // packet itself carries is observed in
    // `the_udp_write_answers_one_packet_to_the_requester_alone`, which drains
    // the asker's feed; this test's `detail_packets` is the send's own count,
    // and `INVOICE` is a constant, so neither asserts the packet here.
}

/// The word the nine bits make, through the door. `from_parms` is the pin's
/// nine bit tests and `apply` is its nine assignments; this is the pair run
/// over a live scene rather than over a struct, so a mask that reads the wrong
/// bit fails here and not only in the unit test.
#[test]
fn the_word_from_the_nine_bits_lands_on_the_nine_fields() {
    let frame = flag_frame(None);

    // Every bit clear: the eight bits the pin assigns straight go false and
    // `TaxFree` goes true, because 2226-2229 assigns the negation.
    let outcome = write(&frame, udp(EstateFlagWrite::from_parms(0)));
    let after = estate(&frame);
    assert!(!after.public_access, "bit 0x8000 clear");
    assert!(after.tax_free, "bit 0x20 clear, negated at 2226-2229");
    assert!(!after.allow_environment_override, "bit 0x200 clear");
    assert!(!after.allow_direct_teleport, "bit 0x100000 clear");
    assert!(!after.deny_anonymous, "bit 0x800000 clear");
    assert!(!after.deny_identified, "bit 0x1000000 clear");
    assert!(!after.deny_transacted, "bit 0x2000000 clear");
    assert!(!after.allow_voice, "bit 0x10000000 clear");
    assert!(!after.deny_minors, "bit 0x40000000 clear");
    assert_eq!(outcome.detail_packets, 1);

    // Every one of the nine set: the same eight go true and `TaxFree` goes
    // false. The word is the OR of the nine masks and of nothing else, so a
    // tenth bit in the writer would move a field this row does not read.
    let all = BITS.iter().fold(0u32, |word, bit| word | bit);
    let outcome = write(&frame, udp(EstateFlagWrite::from_parms(all)));
    let after = estate(&frame);
    assert!(after.public_access);
    assert!(!after.tax_free, "bit 0x20 set, negated at 2226-2229");
    assert!(after.allow_environment_override);
    assert!(after.allow_direct_teleport);
    assert!(after.deny_anonymous);
    assert!(after.deny_identified);
    assert!(after.deny_transacted);
    assert!(after.allow_voice);
    assert!(after.deny_minors);
    assert_eq!(outcome.detail_packets, 1);
}

/// The clear fires on the allowed-to-disallowed transition and on nothing
/// else. 2270-2273 is a three-way conjunction — the previous value, the land
/// channel and the new value — so the four combinations of the two reads are
/// the whole condition, and the second true-to-false clear is the row that
/// tells "the clear ran" apart from "the clear moved a parcel": after the
/// first clear every version is the loader's −1, so the second names nothing.
#[test]
fn the_clear_fires_only_on_the_allowed_to_disallowed_transition() {
    let frame = flag_frame(Some(parcelled()));
    let on = EstateFlagWrite::from_parms(BITS[2]);
    let off = EstateFlagWrite::from_parms(0);

    let outcome = write(&frame, udp(on));
    assert!(
        estate(&frame).allow_environment_override,
        "the override is on"
    );
    assert!(!outcome.environments_cleared, "nothing turned off");

    let outcome = write(&frame, udp(on));
    assert!(!outcome.environments_cleared, "allowed to allowed");
    assert_eq!(outcome.parcels_cleared, 0);

    let outcome = write(&frame, udp(off));
    assert!(
        !estate(&frame).allow_environment_override,
        "the override is off"
    );
    assert!(outcome.environments_cleared, "allowed to disallowed");
    assert_eq!(outcome.parcels_cleared, 2, "both parcels moved");

    let outcome = write(&frame, udp(off));
    assert!(!outcome.environments_cleared, "disallowed to disallowed");

    let outcome = write(&frame, udp(on));
    assert!(!outcome.environments_cleared, "disallowed to allowed");

    // The clear runs again on the second allowed-to-disallowed transition and
    // names nothing: every parcel is already at the loader's −1, and
    // `StoreEnvironment` (2152-2168) sends a land update only where the version
    // moved (2163-2167).
    let outcome = write(&frame, udp(on));
    assert!(!outcome.environments_cleared, "allowed to allowed again");
    let outcome = write(&frame, udp(off));
    assert!(outcome.environments_cleared, "the transition fires again");
    assert_eq!(outcome.parcels_cleared, 0, "and nothing moved");
}

/// A frame with no parcel map never clears, whatever the transition. 2270's
/// second conjunct is `Scene.LandChannel != null`, and a region that has not
/// loaded its land has no map to clear.
#[test]
fn a_frame_with_no_parcel_map_never_clears() {
    let frame = flag_frame(None);
    let outcome = write(&frame, udp(EstateFlagWrite::from_parms(BITS[2])));
    assert!(estate(&frame).allow_environment_override);
    assert!(!outcome.environments_cleared);
    let outcome = write(&frame, udp(EstateFlagWrite::from_parms(0)));
    assert!(!outcome.environments_cleared, "no map to clear");
    assert_eq!(outcome.parcels_cleared, 0);
    assert_eq!(outcome.detail_packets, 1);
}

/// The cap write stores the seven it is given, leaves the two it is not given
/// alone, and resolves its two optional fields against the estate as it stands
/// before the assignment.
///
/// 178 and 182 read the estate and 180 and 184 replace the reading only when
/// the body carries the key, so `override_public_access` absent leaves
/// `TaxFree` at the negation of the stored bit (2296 stores what 178 read) and
/// `override_environment` absent leaves the override where it was. The two
/// fields the cap does not name — `DenyIdentified` and `DenyTransacted`, which
/// `handleEstateChangeInfoCap` never assigns — keep their values, and the cap
/// sends no detail packet: 2280-2307 ends at 2306 and never reaches
/// `SendDetailedEstateData`.
#[test]
fn the_cap_write_stores_the_seven_and_leaves_the_two_alone() {
    let frame = flag_frame(None);
    let before = estate(&frame);
    let outcome = write(
        &frame,
        EstateFlagInput::Cap(EstateCapWrite {
            public_access: !before.public_access,
            allow_direct_teleport: !before.allow_direct_teleport,
            deny_anonymous: !before.deny_anonymous,
            allow_voice: !before.allow_voice,
            tax_free: None,
            deny_minors: !before.deny_minors,
            allow_environment_override: None,
        }),
    );
    let after = estate(&frame);
    assert_eq!(after.public_access, !before.public_access);
    assert_eq!(after.allow_direct_teleport, !before.allow_direct_teleport);
    assert_eq!(after.deny_anonymous, !before.deny_anonymous);
    assert_eq!(after.allow_voice, !before.allow_voice);
    assert_eq!(after.deny_minors, !before.deny_minors);
    assert_eq!(
        after.tax_free, !before.tax_free,
        "178's reading, stored straight at 2296"
    );
    assert_eq!(
        after.allow_environment_override, before.allow_environment_override,
        "182's reading, stored straight at 2298"
    );
    assert_eq!(
        after.deny_identified, before.deny_identified,
        "the cap does not assign it"
    );
    assert_eq!(
        after.deny_transacted, before.deny_transacted,
        "the cap does not assign it"
    );
    assert_eq!(outcome.detail_packets, 0, "2280-2307 sends nothing");
    assert!(!outcome.environments_cleared);

    // The same seven with both overrides present: the body's values win over
    // the estate's, and `TaxFree` is the negation of `override_public_access`
    // (180 into 2296) while the override is not (184 into 2298).
    let frame = flag_frame(None);
    let before = estate(&frame);
    let outcome = write(
        &frame,
        EstateFlagInput::Cap(EstateCapWrite {
            public_access: !before.public_access,
            allow_direct_teleport: !before.allow_direct_teleport,
            deny_anonymous: !before.deny_anonymous,
            allow_voice: !before.allow_voice,
            tax_free: Some(before.tax_free),
            deny_minors: !before.deny_minors,
            allow_environment_override: Some(!before.allow_environment_override),
        }),
    );
    let after = estate(&frame);
    assert_eq!(after.tax_free, before.tax_free, "the negation of the body");
    assert_eq!(
        after.allow_environment_override, !before.allow_environment_override,
        "the body, not negated"
    );
    assert_eq!(outcome.detail_packets, 0);
}

/// The cap's own transition: 2287 reads the override before 2298 assigns it,
/// and 2301-2302 clears on the drop. A cap write that assigned first and read
/// after would compare the new value with itself and never clear, so this row
/// is the read-before-write's observable.
#[test]
fn the_cap_write_clears_when_it_turns_the_override_off() {
    let frame = flag_frame(Some(parcelled()));
    let outcome = write(
        &frame,
        EstateFlagInput::Cap(EstateCapWrite {
            public_access: true,
            allow_direct_teleport: true,
            deny_anonymous: false,
            allow_voice: true,
            tax_free: None,
            deny_minors: false,
            allow_environment_override: Some(true),
        }),
    );
    assert!(estate(&frame).allow_environment_override);
    assert!(!outcome.environments_cleared);

    let outcome = write(
        &frame,
        EstateFlagInput::Cap(EstateCapWrite {
            public_access: true,
            allow_direct_teleport: true,
            deny_anonymous: false,
            allow_voice: true,
            tax_free: None,
            deny_minors: false,
            allow_environment_override: Some(false),
        }),
    );
    assert!(!estate(&frame).allow_environment_override);
    assert!(outcome.environments_cleared, "2287 read before 2298 wrote");
    assert_eq!(outcome.parcels_cleared, 2);
    assert_eq!(outcome.detail_packets, 0);

    // And the same cap write with the key absent never clears, because 182's
    // reading is the value 2298 stores.
    let frame = flag_frame(Some(parcelled()));
    let outcome = write(
        &frame,
        EstateFlagInput::Cap(EstateCapWrite {
            public_access: true,
            allow_direct_teleport: true,
            deny_anonymous: false,
            allow_voice: true,
            tax_free: None,
            deny_minors: false,
            allow_environment_override: None,
        }),
    );
    assert!(
        !outcome.environments_cleared,
        "the reading is the value stored"
    );
    assert_eq!(outcome.parcels_cleared, 0);
}

/// Every `estatechange` fire row of `fixtures/region-write/cases/estatechange.txt`
/// the pin admitted: the 32 single-bit rows, `zero`, `max`, `nine-bits` and
/// `nine-complement`, the three `parms2` rows, `params 3` and the five
/// environment transitions — 45 rows, each carrying the nine stored bits after
/// the write. The UDP path assigns all nine from the first parameter alone, so a
/// row's answer is a function of its `p1` and of nothing the frame started with;
/// the four refusals' rows carry the fixture estate's bits rather than a write's
/// and `params 0` to `params 2` carry none, and both are the region's answer.
///
/// `p2` is in the rows too and the three `parms2` rows are what measure it:
/// `LLClientView.cs` 11268 converts it and 11269 passes it to 2216, which never
/// reads it, so `parms2 max` fires `p1=0 p2=4294967295` and answers the zero
/// word. A port that folded the second parameter into the nine would store
/// `public=True` there and redden on this row.
#[test]
fn every_admitted_estatechange_row_stores_the_nine_the_pin_stored() {
    let recorded = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/region-write/cases/estatechange.txt"
    ))
    .expect("the region-write fixture");
    let mut rows = 0;
    for line in recorded.lines() {
        let Some(rest) = line.strip_prefix("estatechange ") else {
            continue;
        };
        let Some((label, answer)) = rest.split_once(" -> ") else {
            continue;
        };
        if !answer.contains("event=invoice=") {
            continue;
        }
        let word = field(answer, "p1").unwrap_or_else(|| panic!("{label}: the row carries no p1"));
        let frame = flag_frame(None);
        write(
            &frame,
            udp(EstateFlagWrite::from_parms(word.parse().unwrap_or_else(
                |error| panic!("{label}: `{word}`: {error}"),
            ))),
        );
        let after = estate(&frame);
        let stored = [
            ("public", after.public_access),
            ("taxfree", after.tax_free),
            ("env", after.allow_environment_override),
            ("teleport", after.allow_direct_teleport),
            ("anon", after.deny_anonymous),
            ("ident", after.deny_identified),
            ("transacted", after.deny_transacted),
            ("voice", after.allow_voice),
            ("minors", after.deny_minors),
        ];
        for (name, expected) in stored {
            let recorded_value =
                field(answer, name).unwrap_or_else(|| panic!("{label}: no {name}"));
            assert_eq!(
                recorded_value,
                if expected { "True" } else { "False" },
                "{label}: the pin stored {name}={recorded_value} and the frame stored {expected}"
            );
        }
        rows += 1;
    }
    assert_eq!(rows, 45, "every admitted fire row replays");
}

/// One `key=value` field of a row's answer, or `None`. The nine bits ride one
/// `flags=` token each and the rest of the answer is space separated, so a token
/// is tested with its `flags=` prefix stripped and then against the key; none of
/// the values — the two words, the nine bits, the event id — contains a space.
fn field<'a>(row: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("{key}=");
    row.split(' ').find_map(|part| {
        part.strip_prefix("flags=")
            .unwrap_or(part)
            .strip_prefix(&needle)
    })
}
/// The one `estateupdateinfo` 2277 sends, observed where it lands: on the
/// requester's own feed and no other viewer's.
///
/// [`EstateFlagWriteOutcome::detail_packets`] counts the send, so on its own it
/// cannot tell a packet built before the nine were assigned from one built
/// after, and it cannot tell a packet sent to the region from one sent to the
/// asker — `Scene::send` (frame.rs 12198-12202) drops the packet when the agent
/// has no viewer, so an unattached write answers one and sends nothing. The
/// flags word answers both: 6714 writes the word `EstateManagementModule.cs`
/// 510 reads off the estate with `GetEstateFlags`, and all nine move it, so a
/// packet built before the assignments carries the other word and a packet
/// sent elsewhere never reaches this feed.
#[test]
fn the_udp_write_answers_one_packet_to_the_requester_alone() {
    let frame = flag_frame(None);
    let (_, asker, _) = attach(&frame, AGENT);
    let (_, other, _) = attach(&frame, OWNER);
    let before = model(&frame);
    let flags = EstateFlagWrite {
        public_access: !before.estate.public_access,
        tax_free: !before.estate.tax_free,
        allow_environment_override: !before.estate.allow_environment_override,
        allow_direct_teleport: !before.estate.allow_direct_teleport,
        deny_anonymous: !before.estate.deny_anonymous,
        deny_identified: Some(!before.estate.deny_identified),
        deny_transacted: Some(!before.estate.deny_transacted),
        allow_voice: !before.estate.allow_voice,
        deny_minors: !before.estate.deny_minors,
    };
    let outcome = write(&frame, udp(flags));
    let after = model(&frame);

    assert_eq!(outcome.detail_packets, 1, "2277 sends one packet");
    let packets: Vec<ferroan_protocol::msgs::EstateOwnerMessage> = asker
        .take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            crate::avatars::AvatarPacket::EstateOwnerMessage(message) => Some(*message),
            _ => None,
        })
        .collect();
    assert_eq!(packets.len(), 1, "the asker's own feed holds the reply");
    assert_eq!(
        packets[0].method_data.method,
        crate::estate_floater::METHOD_ESTATE_UPDATE_INFO,
        "the detail packet, and none of the four lists `getinfo` adds (495-499)"
    );
    assert_eq!(
        packets[0].method_data.invoice, INVOICE,
        "the invoice comes back"
    );
    assert!(
        other
            .take_avatar_packets(usize::MAX)
            .iter()
            .all(|packet| !matches!(packet, crate::avatars::AvatarPacket::EstateOwnerMessage(_))),
        "2277 sends to the requester alone, not to the region"
    );

    // 6710-6720 fill the ten parameters and 6714 writes the flags word into
    // the fourth. `estate_flags` is `GetEstateFlags` and not `GetRegionFlags`,
    // the two read different objects and set different bits.
    let word = param_text(&packets[0].param_list[3].parameter);
    assert_eq!(word, after.estate_flags().to_string());
    assert_ne!(
        word,
        before.estate_flags().to_string(),
        "the packet is built from the estate the write just stored"
    );
}

/// The whole model, so a test can read the estate and the flags word it
/// computes rather than only the nine.
fn model(frame: &TerrainFrame) -> crate::region_info::RegionInfoModel {
    frame
        .region_info_state()
        .expect("the frame answers the state")
        .blocking_wait()
        .expect("the state resolves")
        .0
}

/// A parameter's text with its trailing NUL gone, as 6710-6720 write them.
fn param_text(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8(bytes[..end].to_vec()).expect("the pin writes ASCII here")
}

/// A root viewer at `position`: attached, logged in and arrived. A presence
/// that has not arrived is the pin's child agent (`ScenePresence.cs` 1185's
/// `IsChildAgent = true`, held until `CompleteMovement` makes it root), and
/// 1010's `ForEachRootScenePresence` never walks one.
fn root_at(frame: &TerrainFrame, agent: Uuid, position: [f32; 3]) {
    let (_local_id, _feed, _seeds) = attach(frame, agent);
    login(frame, agent, pose_at(position));
    frame
        .arrive(agent, pose_at(position), EAST)
        .expect("the frame takes the arrival")
        .blocking_wait()
        .expect("the arrival resolves");
}

/// The record `record_parcels` installs: the elements the frame sent, keyed by
/// the agent each one went to. A named type so the sender's signature stays
/// inside clippy's type-complexity budget.
type ParcelRecord = Arc<std::sync::Mutex<Vec<(Uuid, Vec<u8>)>>>;

/// The parcel elements per recipient, installed after every arrival so the
/// record holds only the writes under test's own sends.
fn record_parcels(frame: &TerrainFrame) -> ParcelRecord {
    let sent = Arc::new(std::sync::Mutex::new(Vec::new()));
    let record = Arc::clone(&sent);
    frame
        .set_parcel_sender(Arc::new(move |agent, element| {
            record.lock().unwrap().push((agent, element.to_vec()));
        }))
        .expect("the frame takes the sender")
        .blocking_wait()
        .expect("the sender installs");
    sent
}

/// The `region.estate-clear-walks` drop counter. Only the bound test raises
/// it, so a delta is sound — the rule the world_map readers state: a
/// process-global counter is comparable where no other test raises the same
/// id.
fn estate_clear_walk_drops() -> u64 {
    let prefix = "ferroan_limit_hits_total{limit=\"region.estate-clear-walks\",action=\"drop\"} ";
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(prefix)?.parse().ok())
        .unwrap_or(0)
}

/// The walk budget of the first-pass review's check 2, exercised at the
/// bound: a clear over the `MAX_PARCELS` map — the 256 × 256 grid of the
/// 4096 m edge, every parcel holding an environment, so the clear names all
/// 65,536 — runs at most its budget of `SendLandUpdateToAvatarsOverMe` walks
/// and reports the drop under `region.estate-clear-walks`. The pin runs the
/// walk for every moved parcel uncapped (`LandChannel.ClearAllEnvironments`,
/// LandChannel.cs 216-221, over `AllParcels()`; `LandObject.StoreEnvironment`
/// 2163-2167), so the budget is Ferroan's and the bound is where it bites.
///
/// Three roots stand over the grid: local id 1 (the first walk), local id
/// 4,096 (the last walk the budget admits) and local id 4,097 (the first walk
/// the budget drops) — local ids run y outer, x inner, so 4,096 is row 15,
/// column 255 at [4088, 248] and 4,097 is row 16, column 0 at [8, 264]. Only
/// the first two receive a parcel element, at sequence 0 and no snap (1022's
/// `SendLandUpdateToClient(false, …)` through the no-arg overload's
/// `snap_selection: false`, 1002-1005). The clear itself is not budgeted:
/// `parcels_cleared` counts all 65,536, and the second allowed-to-disallowed
/// transition names nothing because every version is the loader's `-1`.
///
/// `BUDGET` mirrors `MAX_ESTATE_CLEAR_WALKS` in
/// `frame/scene_estate_flag_write.rs`, which is private to that module: a
/// budget that moves reddens this test — the third root's parcel lands inside
/// or outside the walked set wrongly — and never passes silently.
#[test]
fn the_bound_clear_walks_no_past_its_budget() {
    const BUDGET: usize = 4_096;
    /// The grid's column count, matching the 256 × 256 map below: local ids
    /// run y outer, x inner, so a local id's metres are `(id-1) % 256` and
    /// `(id-1) / 256` parcels along.
    const COLS: usize = 256;
    let position_of = |local_id: usize| {
        [
            ((local_id - 1) % COLS) as f32 * 16.0 + 8.0,
            ((local_id - 1) / COLS) as f32 * 16.0 + 8.0,
            26.0,
        ]
    };
    let drops_before = estate_clear_walk_drops();
    let frame = flag_frame(Some(crate::parcels::test_grid_environment_map(
        OWNER, COLS, COLS,
    )));
    root_at(&frame, AGENT, position_of(1));
    let last_walked = Uuid::from_u128(0x716_0002);
    root_at(&frame, last_walked, position_of(BUDGET));
    let first_dropped = Uuid::from_u128(0x716_0003);
    root_at(&frame, first_dropped, position_of(BUDGET + 1));
    let sent = record_parcels(&frame);
    // The transition 2270-2273 guards: the override on, then off.
    write(&frame, udp(EstateFlagWrite::from_parms(BITS[2])));
    let outcome = write(&frame, udp(EstateFlagWrite::from_parms(0)));
    assert!(
        outcome.environments_cleared,
        "allowed to disallowed over the bound map"
    );
    assert_eq!(
        outcome.parcels_cleared, 65_536,
        "the clear moved every parcel; the budget bounds the walks, not the clear"
    );
    let records = sent.lock().unwrap();
    let to = |agent: Uuid| records.iter().filter(|(a, _)| *a == agent).count();
    assert_eq!(
        to(AGENT),
        1,
        "the root over local id 1 got the first walk's send"
    );
    assert_eq!(
        to(last_walked),
        1,
        "the root over the last admitted walk got its send"
    );
    assert_eq!(
        to(first_dropped),
        0,
        "the root over the first dropped walk got nothing"
    );
    assert_eq!(records.len(), 2, "no other viewer heard the clear");
    let element = records
        .iter()
        .find(|(agent, _)| *agent == AGENT)
        .map(|(_, element)| element.clone())
        .expect("the root over local id 1");
    let text = String::from_utf8(element).expect("the element is text");
    assert!(
        text.contains("<key>SequenceID</key><integer />"),
        "1022's send carries sequence 0, which the OSD writer renders empty"
    );
    assert!(
        text.contains("<key>SnapSelection</key><boolean>0</boolean>"),
        "the no-arg overload passes snap_selection false (1002-1005)"
    );
    drop(records);
    assert_eq!(
        estate_clear_walk_drops() - drops_before,
        1,
        "the drop reports once per write, under its own id"
    );
    // The clear is not budgeted: every version is now the loader's -1, so the
    // second allowed-to-disallowed transition names nothing and drops nothing.
    write(&frame, udp(EstateFlagWrite::from_parms(BITS[2])));
    let outcome = write(&frame, udp(EstateFlagWrite::from_parms(0)));
    assert!(outcome.environments_cleared);
    assert_eq!(
        outcome.parcels_cleared, 0,
        "every parcel already moved once"
    );
    assert_eq!(
        estate_clear_walk_drops() - drops_before,
        1,
        "a clear that names nothing reports no drop"
    );
}

/// The audience the pin's walk gives, on a map small enough to name every
/// viewer: `parcelled()`'s two parcels both move, and four viewers stand —
/// a root over each parcel, a root over no parcel (x=300 is past the 256 m
/// region, so `at_metres` answers `None` as 1015's `ContainsPoint` would),
/// and a child over the first parcel (attached and logged in, never arrived).
/// 1010 walks root presences only and 1015 sends only over the parcel, so
/// exactly the two roots receive one element each — and the all-viewer walk
/// the row first wired here would have sent the other two a -10000 element
/// per parcel. The child stands over a moved parcel and receives nothing,
/// which is 1010's root filter and not 1015's position guard.
#[test]
fn the_clear_sends_only_to_the_roots_over_each_moved_parcel() {
    let frame = flag_frame(Some(parcelled()));
    root_at(&frame, AGENT, [64.0, 128.0, 26.0]);
    let east = Uuid::from_u128(0x716_0002);
    root_at(&frame, east, [192.0, 128.0, 26.0]);
    let nowhere = Uuid::from_u128(0x716_0003);
    root_at(&frame, nowhere, [300.0, 128.0, 26.0]);
    let child = Uuid::from_u128(0x716_0004);
    let (_child_id, _child_feed, _child_seeds) = attach(&frame, child);
    login(&frame, child, pose_at([64.0, 128.0, 26.0]));
    let sent = record_parcels(&frame);
    write(&frame, udp(EstateFlagWrite::from_parms(BITS[2])));
    let outcome = write(&frame, udp(EstateFlagWrite::from_parms(0)));
    assert!(outcome.environments_cleared);
    assert_eq!(outcome.parcels_cleared, 2, "both parcels moved");
    let records = sent.lock().unwrap();
    let to = |agent: Uuid| records.iter().filter(|(a, _)| *a == agent).count();
    assert_eq!(to(AGENT), 1, "the root over local id 1");
    assert_eq!(to(east), 1, "the root over local id 2");
    assert_eq!(to(nowhere), 0, "1015 sends nothing over no parcel");
    assert_eq!(to(child), 0, "1010 walks roots only");
    assert_eq!(records.len(), 2, "and nobody else hears the clear");
}
