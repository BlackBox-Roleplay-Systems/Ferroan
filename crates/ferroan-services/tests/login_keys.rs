// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q36f: the reply's two key sets, the buddy list and both serializers against
//! the C# recordings.
//!
//! Every comparison here is against a file `cargo xtask login generate` wrote
//! from the pinned `LLLoginResponse`; none is against a Ferroan round trip.
//! `reply-keys-<case>.xml` is the pin's real class built through its
//! twenty-nine-argument constructor (LLLoginResponse.cs 238–316) over the fixed
//! inputs `request-keys.json` records, serialized as `BaseHttpServer`
//! serializes it through `ToHashtable` (492–610); `reply-keys-<case>.llsd` is
//! the same object through `ToOSDMap` (612–732) and
//! `OSDParser.SerializeLLSDXmlBytes`.
//!
//! Twenty cases, and the set is built so a wrong implementation cannot match
//! it. `bare` is the minimal key set — a library, the full buddy list and every
//! conditional URL text empty — so the only conditional keys it carries are
//! `buddy-list` and `classified_fee`, whose input is the default `"0"`; the nine
//! single-key cases turn one on or off beside it, seven a URL the pin writes only
//! when the text is not empty and the other two `currency` and the empty
//! `classified_fee`, so a key written for the wrong field, or a conditional whose
//! test reads the wrong one, differs from at least one file;
//! `all-urls` turns all ten on at once, which is what tells a
//! "first-conditional-only" implementation from one that tests each. The six
//! structural cases are the buddy list's three outcomes, the no-library reply
//! whose LLSD form is the catch's `InternalError` (TB350), the null
//! `SimAddress` the two serializers spell differently, and the negative region
//! coordinate both integer casts carry as bits. `buddies` is the three
//! outcomes' entries-present half and not a copy of `bare`: it carries two
//! rows of its own whose stored identifiers are upper and mixed-case hex, so
//! its recorded `BuddyID`s are the canonical lower-case texts `friendID.ToString()`
//! (788) answers, and every other case's identifiers are lower-case already —
//! an implementation that echoed the stored text or kept its case matches all
//! nineteen of them and differs from this recording alone. The three welcome
//! cases are `String.Replace`'s one pass.
//!
//! One thing is folded and two are not. The member order is folded on both
//! sides, because `XmlRpcResponseSerializer` writes struct members in ordinal
//! key order and the LLSD reply's inner hashes come from `ArrayListToOSDArray`
//! walking a real `Hashtable` (740), whose enumeration the pin does not fix;
//! the recordings fold every map ordinally for that reason and `verify`
//! re-derives them. Array order is not folded, because it is the order the
//! pin's `ArrayList.Add` calls made. The top-level LLSD order is not folded
//! away either, but not because the wire carries it:
//! `OSDParser.SerializeLLSDXmlBytes` sorts every map before it writes one, so
//! all twenty recorded files are in ordinal order and the insertion order
//! exists only in the pin's object. `request-keys.json` captures that order
//! per case and `the_llsd_top_level_order_is_the_pins_own` compares
//! Ferroan's against it, which is the one place it can be seen.
//!
//! `seconds_since_epoch` is the one member that reads the wall clock inside
//! both methods (525, 631). The recordings fix it, and `fixed_instant` reads
//! that same value back, so `build` computes the recorded number and the
//! comparison is exact rather than substituted.
//!
//! `the_reply_reaches_the_wire_through_the_real_handlers` drives a reply built
//! here through `LLLoginHandlers`' two registered login handlers and compares
//! the XML-RPC bytes with the fixture, so the serializers are proved on the
//! path a viewer's login takes and not only at the unit.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use ferroan_http::{ReplyBody, XmlValue, parse_call, serialize_reply};
use ferroan_llsd::{Llsd, from_xml};
use ferroan_services::friends::FriendInfo;
use ferroan_services::inventory::FolderBase;
use ferroan_services::library::Library;
use ferroan_services::login::response::{Destination, ReplyInputs, Vector3};
use ferroan_services::login::{
    Appended, BuddyList, FailedLoginResponse, HashValue, LLLoginHandlers, LoginFuture, LoginReply,
    LoginRequest, LoginService, Reply, build, convert_friend_list_item, friends_list, to_hashtable,
    to_osd_map, welcome_message,
};
use serde_json::Value;
use uuid::Uuid;

// The fixtures and the JSON recording beside them.

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/login")
}

fn fixture(name: &str) -> Vec<u8> {
    let path = fixture_root().join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("missing {name}: {error}"))
}

fn recording(name: &str) -> Value {
    let text = String::from_utf8(fixture(name)).expect("utf-8");
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{name} is not JSON: {error}"))
}

fn recording_json() -> Value {
    recording("request-keys.json")
}

/// Every recorded case, in the oracle's order.
fn cases() -> Vec<Value> {
    recording_json()["cases"]
        .as_array()
        .cloned()
        .unwrap_or_else(|| panic!("request-keys.json carries no cases"))
}

/// One case by name.
fn case(name: &str) -> Value {
    cases()
        .iter()
        .find(|record| text(record, "case") == name)
        .cloned()
        .unwrap_or_else(|| panic!("the recording has no {name} case"))
}

fn text(record: &Value, name: &str) -> String {
    record[name]
        .as_str()
        .unwrap_or_else(|| panic!("{name} is not text"))
        .to_owned()
}

/// The same field borrowed from the recording, which is what `ReplyInputs`'
/// `&'a str` members need: the constructor's arguments are references, and
/// [`build`] copies them into the reply.
fn field<'record>(record: &'record Value, name: &str) -> &'record str {
    record[name]
        .as_str()
        .unwrap_or_else(|| panic!("{name} is not text"))
}

fn flag(record: &Value, name: &str) -> bool {
    record[name]
        .as_bool()
        .unwrap_or_else(|| panic!("{name} is not a boolean"))
}

fn number(record: &Value, name: &str) -> i64 {
    record[name]
        .as_i64()
        .unwrap_or_else(|| panic!("{name} is not an integer"))
}

fn uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).expect("a recorded uuid")
}

// The fixed identities the oracle's own builders fix (Program.cs 409–419). They
// are literals and not read back: a wrong one here fails the
// comparison below rather than passing quietly.

const AGENT_ID: &str = "00000000-0000-4000-8000-000000000001";
const SESSION_ID: &str = "00000000-0000-4000-8000-000000000002";
const SECURE_SESSION_ID: &str = "00000000-0000-4000-8000-000000000003";
const REAL_ID: &str = "00000000-0000-4000-8000-000000000004";
const CIRCUIT_CODE: i32 = 1_966_080_123;
const CAPS_PATH: &str = "00000000000040008000000000000006";
const SERVER_URI: &str = "http://192.0.2.20:9000/";
const EXTERNAL_ENDPOINT: &str = "192.0.2.20:9001";

/// `Util.Md5Hash(SecureSessionID.ToString())` (Util.cs 1181–1193), computed
/// independently of both the pin and Ferroan so the token below is checked
/// against two answers and not one.
const SECURE_SESSION_MD5: &str = "68ea715b81d4e08694e3ceb2686e89c4";

/// The instant whose epoch seconds are the value the recordings fix. The pin
/// reads `DateTime.UtcNow` inside each serializer (525, 631) and the recording
/// overwrites the member, so the test hands `build` the instant that reproduces
/// the recorded number and the comparison stays exact.
fn fixed_instant() -> DateTime<Utc> {
    DateTime::from_timestamp(
        number(&recording_json()["fixed_members"], "seconds_since_epoch"),
        0,
    )
    .expect("the recorded instant")
}

// The fixed inputs, which the oracle's builders fix.

/// The oracle's `Skeleton` (Program.cs 623–637) with `NullSkeleton` and
/// `DuplicateRoot` false: four folders, the root, a child of it, a zero-parent
/// folder whose name is not `ROOT_FOLDER_NAME`, and a folder named
/// `ROOT_FOLDER_NAME` under a parent.
///
/// The four identifiers are the recording's own, read out of
/// `reply-keys-bare.xml`'s `inventory-skeleton`: `…0010` is the root, `…0011`
/// and `…0013` are its children and `…0012` is the zero-parent folder the root
/// test at 803–806 skips. Giving all four the root's identifier would leave
/// `inventory-root` and the skeleton agreeing by accident rather than by the
/// walk the pin does.
fn skeleton() -> Vec<FolderBase> {
    vec![
        folder(SKELETON[0], None, "My Inventory", 8, 3),
        folder(SKELETON[1], Some(SKELETON[0]), "Scripts", 6, 1),
        folder(SKELETON[2], None, "My Suitcase", 9, 1),
        folder(SKELETON[3], Some(SKELETON[0]), "My Inventory", 8, 1),
    ]
}

/// The recording's four skeleton folder identifiers, in the order the pin's
/// `ArrayList` carries them.
const SKELETON: [&str; 4] = [
    "00000000-0000-4000-8000-000000000010",
    "00000000-0000-4000-8000-000000000011",
    "00000000-0000-4000-8000-000000000012",
    "00000000-0000-4000-8000-000000000013",
];

fn folder(id: &str, parent: Option<&str>, name: &str, kind: i16, version: u16) -> FolderBase {
    FolderBase {
        parent_id: parent.map(uuid).unwrap_or_else(Uuid::nil),
        kind,
        version,
        name: name.to_owned(),
        owner: Uuid::nil(),
        id: uuid(id),
    }
}

/// The library the oracle's `StubLibrary` fixes, loaded through `Library::open`
/// from the same Nini `login_sections.rs` uses, so the traversal is compared
/// over a tree Ferroan really reads.
fn recorded_library() -> (ferroan_testkit::TempDir, Library) {
    let dir = ferroan_testkit::TempDir::new("ferroan-login-keys");
    std::fs::write(
        dir.path().join("Libraries.xml"),
        "<Nini>\n  <Section Name=\"Test Library\">\n    <Key Name=\"foldersFile\" Value=\"folders.xml\"/>\n  </Section>\n</Nini>\n",
    )
    .expect("write Libraries.xml");
    std::fs::write(
        dir.path().join("folders.xml"),
        "<Nini>\n\
         <Section Name=\"Animations\">\n\
         <Key Name=\"folderID\" Value=\"00000112-000f-0000-0000-000100bba001\"/>\n\
         <Key Name=\"parentFolderID\" Value=\"00000112-000f-0000-0000-000100bba000\"/>\n\
         <Key Name=\"name\" Value=\"Animations\"/>\n\
         <Key Name=\"type\" Value=\"8\"/>\n\
         <Key Name=\"version\" Value=\"2\"/>\n\
         </Section>\n\
         <Section Name=\"Poses\">\n\
         <Key Name=\"folderID\" Value=\"00000112-000f-0000-0000-000100bba002\"/>\n\
         <Key Name=\"parentFolderID\" Value=\"00000112-000f-0000-0000-000100bba000\"/>\n\
         <Key Name=\"name\" Value=\"Poses\"/>\n\
         <Key Name=\"type\" Value=\"8\"/>\n\
         <Key Name=\"version\" Value=\"3\"/>\n\
         </Section>\n\
         <Section Name=\"Sit\">\n\
         <Key Name=\"folderID\" Value=\"00000112-000f-0000-0000-000100bba003\"/>\n\
         <Key Name=\"parentFolderID\" Value=\"00000112-000f-0000-0000-000100bba001\"/>\n\
         <Key Name=\"name\" Value=\"Sit\"/>\n\
         <Key Name=\"type\" Value=\"8\"/>\n\
         <Key Name=\"version\" Value=\"1\"/>\n\
         </Section>\n\
         </Nini>\n",
    )
    .expect("write folders.xml");
    let library =
        Library::open(&dir.path().join("Libraries.xml"), "TestLibrary").expect("the library loads");
    (dir, library)
}

/// The oracle's `KeyDestination` with the case's own coordinates and endpoint
/// switch: a 512-by-256 region whose external endpoint is the literal address
/// `Util.getEndPoint` parses without a lookup.
fn destination(record: &Value) -> Destination {
    Destination {
        region_loc_x: number(record, "region_loc_x") as i32,
        region_loc_y: number(record, "region_loc_y") as i32,
        region_size_x: 512,
        region_size_y: 256,
        server_uri: SERVER_URI.to_owned(),
        external_endpoint: if flag(record, "no_endpoint") {
            None
        } else {
            Some(EXTERNAL_ENDPOINT.parse().expect("the recorded endpoint"))
        },
    }
}

// The folded comparison.

/// One value with every map's members ordered by key and every array kept in
/// its own order. The member order is folded because neither serializer's live
/// order is fixed by the pin: `XmlRpcResponseSerializer` writes struct members
/// in ordinal key order, and `ArrayListToOSDArray` walks a real `Hashtable`
/// (740) whose enumeration is a per-process one. Arrays are not folded, because
/// their order is the order the pin's `ArrayList.Add` calls made.
#[derive(Clone, Debug, PartialEq)]
enum Folded {
    Nil,
    Text(String),
    Int(i32),
    Bool(bool),
    Uuid(String),
    Array(Vec<Folded>),
    Map(BTreeMap<String, Folded>),
}

fn fold_osd(value: &Llsd) -> Folded {
    match value {
        Llsd::Undef => Folded::Nil,
        Llsd::Boolean(flag) => Folded::Bool(*flag),
        Llsd::Integer(number) => Folded::Int(*number),
        Llsd::String(text) => Folded::Text(text.clone()),
        Llsd::Uuid(identifier) => Folded::Uuid(identifier.to_string()),
        Llsd::Array(items) => Folded::Array(items.iter().map(fold_osd).collect()),
        Llsd::Map(members) => Folded::Map(
            members
                .iter()
                .map(|(key, value)| (key.clone(), fold_osd(value)))
                .collect(),
        ),
        other => panic!(
            "the LLSD reply carries {:?}, which no member is",
            std::mem::discriminant(other)
        ),
    }
}

/// One recorded XML-RPC reply's bytes.
///
/// The XML-RPC comparison is byte for byte and not member by member, because
/// the fixture is what the pin's `XmlRpcResponseSerializer` wrote through an
/// `XmlTextWriter` with `Formatting.None`: every byte of it is a byte a
/// viewer's parser reads. That is what makes the two spellings that writer
/// forces observable — the CLR null as `<value />` and the empty `ArrayList`
/// as `<array><data /></array>` — which a folded member comparison reads as
/// the same value either way.
fn recorded_xml(name: &str) -> Vec<u8> {
    fixture(&format!("reply-keys-{name}.xml"))
}

/// Ferroan's reply as the wire bytes the recording carries.
fn xml_bytes(reply: &Reply) -> Vec<u8> {
    serialize_reply(&ReplyBody::Param(to_hashtable(reply)))
}

/// One recorded LLSD reply, folded.
fn recorded_llsd(name: &str) -> Folded {
    let bytes = fixture(&format!("reply-keys-{name}.llsd"));
    let llsd = from_xml(&bytes).unwrap_or_else(|error| panic!("{name}: {error}"));
    fold_osd(&llsd)
}

// Building the reply the way the oracle built it.

/// The rows the case's friends fetch answered, as `LLLoginService.cs`
/// 656–662 handed them to the constructor: `friends_fetched`, which is
/// `friends_configured` when a friends service is configured and empty when it
/// is not. The rule is exercised by [`friends_list`] and not by the data, so
/// `no-friends-service` configures the full seven rows and the recording shows
/// the empty list.
fn friends(record: &Value) -> Vec<FriendInfo> {
    record["friends_fetched"]
        .as_array()
        .unwrap_or_else(|| panic!("{} has no friends_fetched array", text(record, "case")))
        .iter()
        .map(|row| FriendInfo {
            principal_id: uuid(AGENT_ID),
            friend: row["friend"]
                .as_str()
                .unwrap_or_else(|| panic!("a friends row has no friend"))
                .to_owned(),
            my_flags: number(row, "my_flags") as i32,
            their_flags: number(row, "their_flags") as i32,
        })
        .collect()
}

/// A friends row for a test that builds its own list.
fn row(friend: &str, my_flags: i32, their_flags: i32) -> FriendInfo {
    FriendInfo {
        principal_id: uuid(AGENT_ID),
        friend: friend.to_owned(),
        my_flags,
        their_flags,
    }
}

/// The reply one recorded case describes, through [`build`] and the same
/// constructor arguments the oracle's `KeyedReply` passes.
fn build_case(record: &Value, library: Option<&Library>) -> Reply {
    let destination = destination(record);
    let skeleton = skeleton();
    let fetched = friends(record);
    let friends: Option<&[FriendInfo]> = if flag(record, "no_friends_service") {
        None
    } else {
        Some(&fetched)
    };
    let inputs = ReplyInputs {
        first_name: field(record, "first"),
        last_name: field(record, "last"),
        agent_id: uuid(AGENT_ID),
        circuit_code: CIRCUIT_CODE,
        session_id: uuid(SESSION_ID),
        secure_session_id: uuid(SECURE_SESSION_ID),
        real_id: uuid(REAL_ID),
        caps_path: CAPS_PATH,
        home_position: Vector3 {
            x: 100.0,
            y: 200.0,
            z: 300.0,
        },
        home_look_at: Vector3 {
            x: 0.5,
            y: -0.125,
            z: 0.0,
        },
        destination: &destination,
        skeleton: Some(&skeleton),
        friends,
        library,
        start_location: "last",
        look_at: Vector3 {
            x: 0.75,
            y: -0.25,
            z: 12.5,
        },
        gestures: None,
        message: field(record, "message"),
        home: None,
        dst_zone: "none",
        classified_fee: field(record, "classified_fee"),
        max_agent_groups: 60,
        map_tile_url: field(record, "map_tile_url"),
        profile_url: field(record, "profile_url"),
        open_id_url: field(record, "open_id_url"),
        search_url: field(record, "search_url"),
        destinations_url: field(record, "destinations_url"),
        avatars_url: field(record, "avatars_url"),
        currency: field(record, "currency"),
    };
    let mut reply = build(
        &inputs,
        field(record, "agent_appearance_service_url"),
        fixed_instant(),
    );
    // The `BuddyList` setter (1117–1120). The constructor always answers a list
    // (259), so this is the only way to reach the null 586 and 717 test for,
    // and `no-buddy-list` is the case that does it.
    if flag(record, "null_buddy_list") {
        reply.buddy_list = None;
    }
    reply
}

/// The library a case gets, or `None` for the one that has no library service.
fn library_for<'a>(record: &Value, library: &'a Library) -> Option<&'a Library> {
    flag(record, "library").then_some(library)
}

// The tests.

/// Every recorded case, both serializers, member for member.
#[test]
fn every_recorded_case_replays() {
    let (_dir, library) = recorded_library();
    let recorded = cases();
    for record in &recorded {
        let name = text(record, "case");
        let reply = build_case(record, library_for(record, &library));
        assert_eq!(
            xml_bytes(&reply),
            recorded_xml(&name),
            "{name} over XML-RPC"
        );
        assert_eq!(
            fold_osd(&to_osd_map(&reply)),
            recorded_llsd(&name),
            "{name} over LLSD"
        );
    }
    assert!(
        recorded.len() >= 20,
        "the recording carries {} cases; the row names twenty",
        recorded.len()
    );
}

/// The pin's own top-level LLSD member order: the live `OSDMap`'s
/// insertion order, which `SerializeLLSDXmlBytes` sorts out of the file
/// — all twenty recorded LLSD files are alphabetical — so the recording
/// is the only place the order can be read and this is the only
/// comparison that can hold a port to it. Ferroan's port reproduces it;
/// the inner hashes' order is not fixed by the pin and is folded on both
/// sides.
#[test]
fn the_llsd_top_level_order_is_the_pins_own() {
    let (_dir, library) = recorded_library();
    for record in cases() {
        let name = text(&record, "case");
        let reply = build_case(&record, library_for(&record, &library));
        let recorded: Vec<String> = record["osd_top_level_keys"]
            .as_array()
            .unwrap_or_else(|| panic!("{name} records no osd_top_level_keys"))
            .iter()
            .map(|key| key.as_str().expect("a key").to_owned())
            .collect();
        let Llsd::Map(members) = to_osd_map(&reply) else {
            panic!("{name} is not a map");
        };
        let built: Vec<String> = members.keys().cloned().collect();
        assert_eq!(built, recorded, "{name}'s top-level member order");
    }
}

/// The differences between the two key sets, each named at the line that makes
/// it. A serializer that wrote the other form's key set differs here and in
/// every case above.
#[test]
fn the_two_key_sets_differ_where_the_pin_differs() {
    let (_dir, library) = recorded_library();
    let record = case("all-urls");
    let reply = build_case(&record, library_for(&record, &library));
    let xml = to_hashtable(&reply);
    let llsd = to_osd_map(&reply);

    // `http_port` (518) and `event_notifications` (531) are XML-RPC only, the
    // latter because 658 is commented out; `http_port` is 0 because no part of
    // the constructor or of LLLoginService assigns `SimHttpPort` (909–913).
    assert_eq!(xml.member("http_port"), Some(&XmlValue::Int(0)));
    assert!(!llsd.has("http_port"), "the LLSD form has no http_port");
    assert_eq!(
        xml.member("event_notifications"),
        Some(&XmlValue::Array(Vec::new()))
    );
    assert!(!llsd.has("event_notifications"), "658 is commented out");

    // The three conditionals the LLSD form has no line for.
    for key in ["destination_guide_url", "avatar_picker_url", "currency"] {
        assert!(xml.has(key), "{key} is XML-RPC only");
        assert!(!llsd.has(key), "{key} is not in ToOSDMap");
    }

    // The conditionals both forms carry, present here because the case turns
    // every one on.
    for key in [
        "search",
        "agent_appearance_service",
        "map-server-url",
        "profile-server-url",
        "openid_url",
        "openid_token",
        "classified_fee",
        "buddy-list",
    ] {
        assert!(xml.has(key), "{key} is absent from the XML-RPC form");
        assert!(llsd.has(key), "{key} is absent from the LLSD form");
    }

    // `openid_token` is the agent id, a colon and the MD5 of the secure
    // session's text (583, 705), and both forms spell it the same.
    let token = format!("{AGENT_ID}:{SECURE_SESSION_MD5}");
    assert_eq!(
        xml.member("openid_token"),
        Some(&XmlValue::Text(token.clone())),
        "openid_token over XML-RPC"
    );
    assert_eq!(
        fold_osd(llsd.get("openid_token")),
        Folded::Text(token),
        "openid_token over LLSD"
    );

    // The four identities are texts here and uuids there (520–523, 626–629).
    // Both spellings carry the same fixed identifier, which the recording's own
    // bytes pin: `every_recorded_case_replays` compares this reply against
    // `reply-keys-all-urls.xml` byte for byte, so what these two assertions
    // name is the type the pin writes and not only the value.
    for (key, identifier) in [
        ("agent_id", AGENT_ID),
        ("real_id", REAL_ID),
        ("session_id", SESSION_ID),
        ("secure_session_id", SECURE_SESSION_ID),
    ] {
        assert_eq!(
            xml.member(key),
            Some(&XmlValue::Text(identifier.to_owned())),
            "{key} over XML-RPC is the text"
        );
        assert_eq!(
            llsd.get(key),
            &Llsd::Uuid(uuid(identifier)),
            "{key} over LLSD is a uuid"
        );
    }

    // The three wrapped members are bare arrays here and one-element arrays
    // there (498–514 against 640, 651 and 665 through WrapOSDMap 749–754).
    for key in ["login-flags", "global-textures", "ui-config"] {
        assert!(
            matches!(xml.member(key), Some(XmlValue::Array(_))),
            "{key} is an array over XML-RPC"
        );
        let Llsd::Array(items) = llsd.get(key) else {
            panic!("{key} is not an array over LLSD");
        };
        assert_eq!(items.len(), 1, "{key} is wrapped in one element");
        assert!(matches!(items[0], Llsd::Map(_)), "{key} wraps a map");
    }

    // `seed_capability` is assigned twice with the same value in both forms
    // (528 and 546 here, 655 and 685 there), and a `Hashtable` or an `OSDMap`
    // assignment to an existing key overwrites, so the duplicate is unobservable
    // in the reply: one member, carrying the value `FillOutSeedCap` (415–418)
    // built. Counting the serialized keys proves Ferroan writes it once rather
    // than twice, which a `Vec`-backed member list would not.
    let seed = format!("{SERVER_URI}CAPS/{CAPS_PATH}0000/");
    assert_eq!(
        xml.member("seed_capability"),
        Some(&XmlValue::Text(seed.clone())),
    );
    assert_eq!(llsd.get("seed_capability"), &Llsd::String(seed));
    assert_eq!(
        members_named(&xml_bytes(&reply), "seed_capability"),
        1,
        "the duplicate assignment leaves one member on the wire"
    );

    // `login` is the literal at 600 and 722, not the field 427 left.
    assert_eq!(
        xml.member("login"),
        Some(&XmlValue::Text("true".to_owned()))
    );
    assert_eq!(fold_osd(llsd.get("login")), Folded::Text("true".to_owned()));

    // `region_x` and `region_y` are `(Int32)(RegionX)` (551–552) and
    // `FromInteger(RegionX)` (690–691).
    assert_eq!(xml.member("region_x"), Some(&XmlValue::Int(1000)));
    assert_eq!(llsd.get("region_x"), &Llsd::Integer(1000));
}

/// The `negative-region` case: the `(uint)` cast at 409–410 and the two integer
/// casts keep the bits, so both forms write the negative the destination
/// carried.
#[test]
fn the_negative_region_coordinate_keeps_its_bits() {
    let (_dir, library) = recorded_library();
    let record = case("negative-region");
    let reply = build_case(&record, library_for(&record, &library));
    let xml = to_hashtable(&reply);
    let llsd = to_osd_map(&reply);
    assert_eq!(xml.member("region_x"), Some(&XmlValue::Int(-1)));
    assert_eq!(xml.member("region_y"), Some(&XmlValue::Int(i32::MIN)));
    assert_eq!(llsd.get("region_x"), &Llsd::Integer(-1));
    assert_eq!(llsd.get("region_y"), &Llsd::Integer(i32::MIN));
    // The section values themselves, which is what Q36e compared.
    assert_eq!(reply.sections.region_x, u32::MAX);
    assert_eq!(reply.sections.region_y, i32::MIN as u32);
    // And the recording carries the same two integers, because
    // `every_recorded_case_replays` compares this reply against
    // `reply-keys-negative-region.xml` byte for byte.
    assert_eq!(xml_bytes(&reply), recorded_xml("negative-region"));
}

/// The `no-endpoint` case: `SimAddress` stays null (400), which is a nil member
/// at 517 and an empty String at 624, because `OSD.FromString(null)` answers an
/// empty String and not a nil.
#[test]
fn the_null_sim_address_is_spelled_differently_by_each_form() {
    let (_dir, library) = recorded_library();
    let record = case("no-endpoint");
    let reply = build_case(&record, library_for(&record, &library));
    assert_eq!(reply.sections.sim_address, None, "the field stays null");
    assert_eq!(
        to_hashtable(&reply).member("sim_ip"),
        Some(&XmlValue::Nil),
        "517 writes the CLR null"
    );
    assert_eq!(
        fold_osd(to_osd_map(&reply).get("sim_ip")),
        Folded::Text(String::new()),
        "624 writes an empty String"
    );
    // The wire spelling of that null, which is the one the recording carries:
    // the pin's `XmlTextWriter` self-closes an element with no content, so the
    // member is `<value />` and not `<value><nil/>`.
    let bytes = xml_bytes(&reply);
    assert_eq!(members_named(&bytes, "sim_ip"), 1, "sim_ip is written once");
    assert!(
        bytes
            .windows(b"<name>sim_ip</name><value /></member>".len())
            .any(|window| window == b"<name>sim_ip</name><value /></member>"),
        "the null member is `<value />`, which the recording carries"
    );
    assert_eq!(bytes, recorded_xml("no-endpoint"));
    // The rest of the region fields keep the defaults, because 400 returns
    // before it writes any of them.
    let xml = to_hashtable(&reply);
    assert_eq!(xml.member("region_x"), Some(&XmlValue::Int(255_232)));
    assert_eq!(xml.member("region_y"), Some(&XmlValue::Int(254_976)));
    assert_eq!(xml.member("region_size_x"), Some(&XmlValue::Int(0)));
}

/// The buddy list's three outcomes: the full list, the empty one the
/// no-friends-service rule answers, and the absent key the null `m_buddyList`
/// leaves.
#[test]
fn the_buddy_list_has_the_three_outcomes() {
    let (_dir, library) = recorded_library();
    let bare = build_case(&case("bare"), library_for(&case("bare"), &library));
    let no_service = build_case(
        &case("no-friends-service"),
        library_for(&case("no-friends-service"), &library),
    );
    let none = build_case(
        &case("no-buddy-list"),
        library_for(&case("no-buddy-list"), &library),
    );

    let list = bare
        .buddy_list
        .as_ref()
        .expect("the constructor answers a list");
    assert_eq!(
        list.buddies.len(),
        3,
        "seven rows: one -1, three junk, and the duplicate kept"
    );
    // The fetch's false arm (656–662): a configured list the service never
    // read, so the reply carries the empty one and the key is present.
    assert_eq!(
        case("no-friends-service")["friends_configured"]
            .as_array()
            .map_or(0, Vec::len),
        7,
        "the case configures all seven rows"
    );
    assert!(no_service.buddy_list.is_some(), "the key is present");
    assert!(
        no_service
            .buddy_list
            .as_ref()
            .expect("a list")
            .buddies
            .is_empty(),
        "and it is empty"
    );
    assert!(
        none.buddy_list.is_none(),
        "the setter's null is the absent key"
    );

    // The absent key is absent from both forms and present in the other two.
    let xml = to_hashtable(&none);
    let llsd = to_osd_map(&none);
    assert!(!xml.has("buddy-list"));
    assert!(!llsd.has("buddy-list"));
    for reply in [&bare, &no_service] {
        assert!(to_hashtable(reply).has("buddy-list"));
        assert!(to_osd_map(reply).has("buddy-list"));
    }
}

/// `ConvertFriendListItem` (777–794) over the oracle's seven rows: the `-1`
/// flags skipped at 782–783, the three junk identifiers refused at 785–786, the
/// universal identifier reduced to its uuid at 788, and the duplicate kept,
/// because `AddNewBuddy`'s `Contains` test (1168) compares references on a class
/// that overrides neither `Equals` nor `GetHashCode` (TB384).
#[test]
fn convert_friend_list_item_is_the_pins_three_entries() {
    let friends = vec![
        // TheirFlags -1, so 782-783 skips it before the identifier test.
        row("00000000-0000-4000-8000-000000000030", 7, -1),
        row(
            "00000000-0000-4000-8000-000000000031;http://grid.example/;Fixture;Resident;secret",
            5,
            3,
        ),
        row("not-a-uuid", 1, 1),
        row("zzzzzzzz-zzzz-4zzz-8zzz-zzzzzzzzzzzz", 1, 1),
        row("00000000-0000-4000-8000-000000000032", 4, 2),
        row("00000000-0000-4000-8000-000000000032", 4, 2),
        // Thirty-two characters, so the length test at 4335-4338 refuses it
        // before any parse.
        row("00000000000040008000000000000033", 1, 6),
    ];
    let list = convert_friend_list_item(&friends);
    let entries: Vec<(&str, i32, i32)> = list
        .buddies
        .iter()
        .map(|buddy| {
            (
                buddy.buddy_id.as_str(),
                buddy.buddy_rights_have,
                buddy.buddy_rights_given,
            )
        })
        .collect();
    assert_eq!(
        entries,
        vec![
            // The name, URL and secret halves of the universal identifier are
            // dropped: BuddyID is the parsed uuid's text (788). BuddyRightsHave
            // is TheirFlags (789) and BuddyRightsGiven is MyFlags (790), which
            // is the other way round from the field order.
            ("00000000-0000-4000-8000-000000000031", 3, 5),
            // The duplicate, kept twice. A dedupe that compared values would
            // answer two entries and fail here.
            ("00000000-0000-4000-8000-000000000032", 2, 4),
            ("00000000-0000-4000-8000-000000000032", 2, 4),
        ],
    );

    // The two rights are not the defaults the field initialisers leave (1186
    // and 1187): both are overwritten at 789-790.
    for buddy in &list.buddies {
        assert_ne!(
            (buddy.buddy_rights_have, buddy.buddy_rights_given),
            (1, 1),
            "no entry keeps the field initialisers"
        );
    }

    // The hash's three members, in the order ToHashTable (1200–1207) adds them,
    // and the two rights as integers rather than texts: the LLSD form's
    // `ArrayListToOSDArray` walks them through `OSDString.FromObject` (742).
    let hash = list.to_array().into_iter().next().expect("one entry");
    assert_eq!(
        hash.members(),
        vec![
            ("buddy_rights_has", HashValue::Int(3)),
            ("buddy_rights_given", HashValue::Int(5)),
            (
                "buddy_id",
                HashValue::Text("00000000-0000-4000-8000-000000000031".to_owned())
            ),
        ]
    );

    // The recording carries these same three entries, in this order and with
    // these two integer rights: the `bare` case passes the same seven rows to
    // the same constructor, and `every_recorded_case_replays` compares its
    // reply against `reply-keys-bare.xml` and `reply-keys-bare.llsd` byte for
    // byte. What is asserted above is the conversion the recording's bytes then
    // pin, so a change here and a change there cannot cancel out.
}

/// The dedupe never fires, measured rather than argued: three rows that differ
/// in nothing are three entries, and the wire carries all three.
#[test]
fn the_dedupe_never_fires() {
    let id = "00000000-0000-4000-8000-000000000040";
    let list = convert_friend_list_item(&[row(id, 2, 4), row(id, 2, 4), row(id, 2, 4)]);
    assert_eq!(
        list.buddies.len(),
        3,
        "AddNewBuddy's Contains compares references, so three identical rows \
         are three entries"
    );
    let XmlValue::Array(items) = to_hashtable(&reply_with(list))
        .member("buddy-list")
        .cloned()
        .expect("buddy-list")
    else {
        panic!("buddy-list is not an array");
    };
    assert_eq!(items.len(), 3, "the wire carries all three");
}

/// `LLLoginService.cs` 664–667: the `<USERNAME>` replacement, over the shapes
/// the recording carries and the three it does not.
#[test]
fn the_welcome_replacement_is_the_pins_one_pass() {
    // One occurrence, the shape every case but three carries.
    assert_eq!(
        welcome_message("Welcome <USERNAME>!", "Fixture", "Resident"),
        "Welcome Fixture Resident!"
    );
    // Every occurrence: String.Replace does not stop at the first.
    assert_eq!(
        welcome_message("Hello <USERNAME> and <USERNAME>!", "Fixture", "Resident"),
        "Hello Fixture Resident and Fixture Resident!"
    );
    // No occurrence: the template is unchanged, which is what tells an
    // implementation that appends the name from one that replaces.
    assert_eq!(
        welcome_message("Welcome!", "Fixture", "Resident"),
        "Welcome!"
    );
    // One pass, and the text it wrote is not revisited: a first name that is
    // itself the token keeps it.
    assert_eq!(
        welcome_message("Welcome <USERNAME>!", "<USERNAME>", "Resident"),
        "Welcome <USERNAME> Resident!"
    );
    // The three recorded cases agree with the recording's own `message`, and
    // the reply carries it.
    let (_dir, library) = recorded_library();
    for name in ["welcome-twice", "welcome-token-in-name", "welcome-none"] {
        let record = case(name);
        assert_eq!(
            welcome_message(
                &text(&record, "welcome_template"),
                &text(&record, "first"),
                &text(&record, "last"),
            ),
            text(&record, "message"),
            "{name}'s message"
        );
        let reply = build_case(&record, library_for(&record, &library));
        assert_eq!(
            reply.sections.welcome_message,
            text(&record, "message"),
            "{name} carries the replacement"
        );
        // The recording carries the same message, because
        // `every_recorded_case_replays` compares this reply against
        // `reply-keys-<name>.xml` and `.llsd` byte for byte.
        assert_eq!(xml_bytes(&reply), recorded_xml(name));
    }
}

/// `LLLoginService.cs` 656–662: the friends fetch's two arms.
#[test]
fn the_friends_fetch_is_empty_without_a_service() {
    let rows = vec![row("00000000-0000-4000-8000-000000000032", 4, 2)];
    assert!(
        friends_list(None).is_empty(),
        "no service answers the empty array"
    );
    assert_eq!(
        friends_list(Some(&rows)).len(),
        1,
        "a service answers its rows"
    );
    // And the empty list is an empty buddy list, not a null one: the key is
    // present in both serializers, carrying an empty array. The recording's
    // `no-friends-service` case is the same reply, and
    // `every_recorded_case_replays` compares it byte for byte.
    let reply = reply_with(convert_friend_list_item(friends_list(None)));
    assert!(to_hashtable(&reply).has("buddy-list"));
    assert!(to_osd_map(&reply).has("buddy-list"));
    assert_eq!(
        to_hashtable(&reply).member("buddy-list"),
        Some(&XmlValue::Array(Vec::new())),
        "an empty array, which the wire spells `<array><data /></array>`"
    );
    assert_eq!(
        members_named(&xml_bytes(&reply), "buddy-list"),
        1,
        "written once"
    );
    assert!(
        xml_bytes(&reply)
            .windows(b"<array><data /></array>".len())
            .any(|window| window == b"<array><data /></array>"),
        "the empty ArrayList the recording carries"
    );
}

/// TB350: with no library service the LLSD form answers the catch's
/// `InternalError` and the XML-RPC form answers the reply with a nil
/// `inventory-lib-root`.
#[test]
fn the_llsd_form_answers_internal_error_without_a_library() {
    let record = case("no-library");
    let reply = build_case(&record, None);
    assert!(
        reply.sections.inventory_lib_root.is_none(),
        "the field stays null (141)"
    );

    let llsd = to_osd_map(&reply);
    assert_eq!(
        fold_osd(&llsd),
        fold_osd(&FailedLoginResponse::internal_error().to_osd_map()),
        "the catch's answer"
    );
    // And the recording agrees, member for member: three members, and the
    // reply's own are not among them.
    assert_eq!(fold_osd(&llsd), recorded_llsd("no-library"));
    let Folded::Map(members) = recorded_llsd("no-library") else {
        panic!("the recording is not a map");
    };
    assert_eq!(
        members.keys().collect::<Vec<&String>>(),
        vec!["login", "message", "reason"],
        "the InternalError map, in the ordinal order the recording folds to"
    );
    assert!(!members.contains_key("first_name"), "not the reply at all");

    // The XML-RPC form is the reply, with the nil member 541 writes, which the
    // pin's writer spells `<value />`.
    let xml = to_hashtable(&reply);
    assert!(xml.has("inventory-lib-root"));
    assert_eq!(xml.member("inventory-lib-root"), Some(&XmlValue::Nil));
    assert!(xml.has("first_name"), "it is the reply, not the failure");
    let bytes = xml_bytes(&reply);
    assert!(
        bytes
            .windows(b"<name>inventory-lib-root</name><value /></member>".len())
            .any(|window| window == b"<name>inventory-lib-root</name><value /></member>"),
        "the null member is `<value />`, which the recording carries"
    );
    assert_eq!(bytes, recorded_xml("no-library"));

    // A reply with a library root does not take the catch.
    let (_dir, library) = recorded_library();
    let with_library = case("bare");
    let reply = build_case(&with_library, library_for(&with_library, &library));
    assert!(reply.sections.inventory_lib_root.is_some());
    assert!(to_osd_map(&reply).has("first_name"));
}

/// The two forms agree on every member they share and differ on exactly the set
/// the row names. A key present in one and absent from the other outside that
/// set is a difference this test names.
#[test]
fn the_two_forms_share_every_member_they_both_write() {
    let (_dir, library) = recorded_library();
    for record in cases() {
        let name = text(&record, "case");
        let reply = build_case(&record, library_for(&record, &library));
        let XmlValue::Struct(members) = to_hashtable(&reply) else {
            panic!("{name} is not a struct");
        };
        let Llsd::Map(map) = to_osd_map(&reply) else {
            panic!("{name} is not a map");
        };
        let xml: Vec<String> = members.keys().cloned().collect();
        let llsd: Vec<String> = map.keys().cloned().collect();
        // The library-less reply's LLSD form is the catch's answer, which is
        // not the reply and is compared on its own.
        if llsd.iter().any(|key| key == "reason") {
            continue;
        }
        // The set the pin's two forms differ by, derived from the case's own
        // inputs and not from what either serializer wrote: `event_notifications`
        // and `http_port` are XML-RPC only at every case, and the three below
        // are XML-RPC only and present exactly when the input that feeds them is
        // not empty (573, 576, 591 against no line in 612–732). Reading the
        // membership off `xml` instead would make the second half of this
        // assertion true by construction.
        let mut expected: Vec<String> =
            vec!["event_notifications".to_owned(), "http_port".to_owned()];
        for (key, input) in [
            ("destination_guide_url", "destinations_url"),
            ("avatar_picker_url", "avatars_url"),
            ("currency", "currency"),
        ] {
            if !field(&record, input).is_empty() {
                expected.push(key.to_owned());
            }
        }
        expected.sort();
        let mut got: Vec<String> = xml
            .iter()
            .filter(|key| !llsd.contains(key))
            .cloned()
            .collect();
        got.sort();
        assert_eq!(got, expected, "{name}: carried by XML-RPC only");
        let only_llsd: Vec<String> = llsd
            .iter()
            .filter(|key| !xml.contains(key))
            .cloned()
            .collect();
        assert!(
            only_llsd.is_empty(),
            "{name}: carried by LLSD only: {}",
            only_llsd.join(", ")
        );
    }
}

/// The reply reaches the wire through the two registered login handlers, not
/// only through the serializers directly.
#[tokio::test]
async fn the_reply_reaches_the_wire_through_the_real_handlers() {
    let (_dir, library) = recorded_library();
    let call = parse_call(&fixture("request.xml")).expect("the bot's login call parses");
    let llsd_request = from_xml(&fixture("request-llsd.xml")).expect("the LLSD form parses");
    let recorded = cases();
    for record in &recorded {
        let name = text(record, "case");
        let reply = build_case(record, library_for(record, &library));
        let service = SuccessService(&reply);
        let handlers = LLLoginHandlers::new(&service, false);

        let value = handlers
            .handle_xmlrpc_login(&call.params, peer(), &appended())
            .await
            .expect("the XML-RPC handler answers");
        assert_eq!(
            serialize_reply(&ReplyBody::Param(value)),
            fixture(&format!("reply-keys-{name}.xml")),
            "{name} through handle_xmlrpc_login, byte for byte"
        );

        let osd = handlers
            .handle_llsd_login(&llsd_request, peer())
            .await
            .expect("the LLSD handler answers");
        assert_eq!(
            fold_osd(&osd),
            recorded_llsd(&name),
            "{name} through handle_llsd_login"
        );
    }
    assert!(
        recorded.len() >= 20,
        "every case driven through both handlers"
    );
}

// The recording service the end-to-end test drives.

struct SuccessService<'a>(&'a Reply);

impl LoginService for SuccessService<'_> {
    fn login<'a>(&'a self, _request: &'a LoginRequest) -> LoginFuture<'a, LoginReply> {
        Box::pin(std::future::ready(LoginReply::Success(Box::new(
            self.0.clone(),
        ))))
    }

    fn set_level<'a>(
        &'a self,
        _first: &'a str,
        _last: &'a str,
        _passwd: &'a str,
        _level: i32,
        _client_ip: SocketAddr,
    ) -> LoginFuture<'a, XmlValue> {
        Box::pin(std::future::ready(XmlValue::struct_of(vec![(
            "success".to_owned(),
            XmlValue::Text("false".to_owned()),
        )])))
    }
}

fn peer() -> SocketAddr {
    "192.0.2.10:50000".parse().expect("the oracle's peer")
}

fn appended() -> Appended<'static> {
    Appended {
        marked: false,
        xff: None,
    }
}

// Small helpers the tests above share.

/// A reply carrying one buddy list over sections nothing else reads, for the
/// two tests that drive `convert_friend_list_item` straight at a serializer.
///
/// It carries a library, because a reply with no library root answers
/// `InternalError` over LLSD (TB350) and the empty buddy list has to be
/// observable in that form too.
fn reply_with(buddy_list: BuddyList) -> Reply {
    let (_dir, library) = recorded_library();
    let destination = bare_destination();
    let skeleton: Vec<FolderBase> = Vec::new();
    let inputs = ReplyInputs {
        first_name: "Fixture",
        last_name: "Resident",
        agent_id: uuid(AGENT_ID),
        circuit_code: CIRCUIT_CODE,
        session_id: uuid(SESSION_ID),
        secure_session_id: uuid(SECURE_SESSION_ID),
        real_id: uuid(REAL_ID),
        caps_path: CAPS_PATH,
        home_position: Vector3::ZERO,
        home_look_at: Vector3::ZERO,
        destination: &destination,
        skeleton: Some(&skeleton),
        friends: None,
        library: Some(&library),
        start_location: "last",
        look_at: Vector3::ZERO,
        gestures: None,
        message: "Welcome Fixture Resident!",
        home: None,
        dst_zone: "none",
        classified_fee: "0",
        max_agent_groups: 60,
        map_tile_url: "",
        profile_url: "",
        open_id_url: "",
        search_url: "",
        destinations_url: "",
        avatars_url: "",
        currency: "",
    };
    let mut reply = build(&inputs, "", fixed_instant());
    reply.buddy_list = Some(buddy_list);
    reply
}

/// How many times the serialized reply writes one member name. An XML-RPC
/// member is `<member><name>KEY</name><value>`, so this counts the wire and not
/// an in-memory map: `XmlValue::Struct` is an `IndexMap` and cannot hold a key
/// twice, while a `Vec`-backed member list could, and the pin's duplicate
/// `seed_capability` assignment at 546 is exactly the case that would show it.
fn members_named(bytes: &[u8], name: &str) -> usize {
    let needle = format!("<name>{name}</name>");
    bytes
        .windows(needle.len())
        .filter(|window| *window == needle.as_bytes())
        .count()
}

/// The registered destination `reply_with` builds over: the same region
/// `build_case`'s `bare` case describes, so a reply assembled here and one
/// assembled from the recording agree on every member but `buddy-list`.
fn bare_destination() -> Destination {
    Destination {
        region_loc_x: 1000,
        region_loc_y: 2000,
        region_size_x: 512,
        region_size_y: 256,
        server_uri: SERVER_URI.to_owned(),
        external_endpoint: Some(EXTERNAL_ENDPOINT.parse().expect("the recorded endpoint")),
    }
}
