// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q36e: the login reply's sections against the C# recordings.
//!
//! Every comparison here is against a file `cargo xtask login generate` wrote
//! from the pinned `LLLoginResponse`; none is against a Ferroan round trip.
//! `reply-sections-<case>.xml` is the pin's real class built through its
//! twenty-nine-argument constructor (LLLoginResponse.cs 238–316) over the
//! fixed inputs `request-sections.json` records, and `reply-success.xml` —
//! Q36a's, built through the parameterless constructor — is the recording of
//! the defaults `SetDefaultValues` (420–489) leaves. A section filled in the
//! wrong order, a root taken from the first rather than the last matching
//! folder, a library walked depth-first instead of the way `GetAllFolders`
//! answers, a float spelled by the wrong rule, or a DST zone picked from the
//! wrong end of the list differs by at least one member from those files.
//!
//! Two members read the wall clock. `seconds_since_epoch` is fixed in every
//! file and is not a section this item assembles. `login-flags[0].daylight_savings`
//! is fixed in nine of the eleven cases: the two that leave it alone configure
//! arms answering the same text whatever the clock reads, `"none"`, whose arm
//! (281–283) consults neither a zone nor the clock, and
//! `"Nowhere/Nothing;Asia/Tokyo"`, whose first entry resolves nowhere and whose
//! second has not observed daylight time since 1951. Those two files carry the
//! answer the pin's real constructor wrote, so the split, the skip and the
//! first-resolved selection are captured and not only transcribed. The other
//! values' arms read `DateTime.Now` and cannot be captured in a file `verify`
//! re-derives on another day, so the switch is compared against the rule the
//! oracle recorded at six fixed instants instead, and this file names the one
//! zone id the pin resolves and `chrono-tz` does not.
//! `the_captured_dst_arms_are_not_transcriptions` is the test that keeps the
//! two apart.
//!
//! The reply's key sets and both serializers are P1.13f (Q36f), so the
//! comparison is member by member and not byte for byte; `login_wire.rs`
//! already compares `reply-success.xml` byte for byte.

use std::collections::BTreeMap;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use ferroan_http::XmlValue;
use ferroan_llsd::xml::{self, Element};
use ferroan_services::inventory::{FolderBase, ItemBase};
use ferroan_services::library::Library;
use ferroan_services::login::response::{
    CLASSIFIED_CATEGORIES, DEFAULT_CLASSIFIED_FEE, DEFAULT_LOOK_AT, DEFAULT_MAX_AGENT_GROUPS,
    DEFAULT_REGION_X, DEFAULT_REGION_Y, DEFAULT_WELCOME_MESSAGE, Destination, FolderHash,
    HomeRegion, LIBRARY_OWNER_ID, LIBRARY_ROOT_FOLDER_ID, ReplyInputs, ReplySections, RootHash,
    Vector3, assemble, caps_seed_path, daylight_savings, fill_out_active_gestures,
    fill_out_home_data, fill_out_seed_cap, format_look_at, get_inventory_library,
    get_inventory_skeleton, get_library_owner, library_root, zone_resolves,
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

/// One recorded case's inputs.
fn case_record(case: &str) -> Value {
    let json = recording("request-sections.json");
    json["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|record| record["case"].as_str() == Some(case))
        .cloned()
        .unwrap_or_else(|| panic!("the recording has no {case} case"))
}

// The recording's XML, read the way `BaseHttpServer` wrote it.

/// One recorded reply's struct, member by member. The order is the oracle's
/// normalization and not the pin's, so the comparison is by name.
fn recorded_members(name: &str) -> BTreeMap<String, XmlValue> {
    recorded_reply(&format!("reply-sections-{name}"))
}

/// `reply-success.xml`, which Q36a's oracle built through the parameterless
/// constructor and so records the defaults `SetDefaultValues` leaves.
fn recorded_default_reply() -> BTreeMap<String, XmlValue> {
    recorded_reply("reply-success")
}

fn recorded_reply(stem: &str) -> BTreeMap<String, XmlValue> {
    let root = xml::parse(&fixture(&format!("{stem}.xml")))
        .unwrap_or_else(|error| panic!("{stem} does not parse: {error}"));
    assert!(root.name == "methodResponse", "{stem} is not a reply");
    let param = root
        .child("params")
        .and_then(|params| params.child("param"))
        .expect("no param");
    let value = param.child("value").expect("a param has no value");
    let body = value.child("struct").expect("the param is not a struct");
    members_of(body).into_iter().collect()
}

/// The one hash an array member carries.
fn first_struct(value: &XmlValue) -> &XmlValue {
    match value {
        XmlValue::Array(items) => items.first().expect("the array carries one hash"),
        other => panic!("the member is a {}, not an array", other.clr_type()),
    }
}

fn members_of(body: &Element) -> Vec<(String, XmlValue)> {
    body.elements()
        .filter(|element| element.name == "member")
        .map(|member| {
            let name = member
                .child("name")
                .map(|element| element.text())
                .unwrap_or_default();
            let value = member
                .child("value")
                .map(parse_value)
                .unwrap_or(XmlValue::Nil);
            (name, value)
        })
        .collect()
}

/// One `<value>`: a typed child, or the CLR null a `<value />` carries.
fn parse_value(value: &Element) -> XmlValue {
    let Some(typed) = value.elements().next() else {
        // `<value />` is the serializer's nil, and `ToHashtable` writes the
        // CLR null as one (517, 541).
        return XmlValue::Nil;
    };
    assert_eq!(
        value.elements().count(),
        1,
        "a value has more than one child: {}",
        typed.name
    );
    let text = typed.text();
    match typed.name.as_str() {
        "string" => XmlValue::Text(text),
        "i4" | "int" => XmlValue::Int(text.parse().expect("an i4 that is not an integer")),
        "array" => {
            let data = typed.child("data").expect("an array has no data");
            XmlValue::Array(
                data.elements()
                    .filter(|element| element.name == "value")
                    .map(parse_value)
                    .collect(),
            )
        }
        "struct" => XmlValue::struct_of(members_of(typed)),
        other => panic!("the recording carries an unhandled <{other}>"),
    }
}

// The fixed inputs, which the oracle's own builders fix.

fn uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).expect("a recorded uuid")
}

fn vector(record: &Value, name: &str) -> Vector3 {
    let part = |axis: &str| {
        record[name][axis]
            .as_str()
            .unwrap_or_else(|| panic!("{name}.{axis} is not text"))
            .parse()
            .unwrap_or_else(|error| panic!("{name}.{axis} is not a float: {error}"))
    };
    Vector3 {
        x: part("x"),
        y: part("y"),
        z: part("z"),
    }
}

/// The oracle's `Skeleton` (Program.cs 588–602): four folders, the root, a
/// child of it, a zero-parent folder whose name is not `ROOT_FOLDER_NAME`, and
/// a folder named `ROOT_FOLDER_NAME` under a parent. `two-roots` adds a second
/// zero-parent match the loop at 803–806 takes.
fn skeleton(record: &Value) -> Option<Vec<FolderBase>> {
    if record["null_skeleton"].as_bool().expect("null_skeleton") {
        return None;
    }
    let mut folders = vec![
        folder(
            "00000000-0000-4000-8000-000000000010",
            None,
            "My Inventory",
            8,
            3,
        ),
        folder(
            "00000000-0000-4000-8000-000000000011",
            Some("00000000-0000-4000-8000-000000000010"),
            "Scripts",
            6,
            1,
        ),
        folder(
            "00000000-0000-4000-8000-000000000012",
            None,
            "My Suitcase",
            9,
            1,
        ),
        folder(
            "00000000-0000-4000-8000-000000000013",
            Some("00000000-0000-4000-8000-000000000010"),
            "My Inventory",
            8,
            1,
        ),
    ];
    if record["duplicate_root"].as_bool().expect("duplicate_root") {
        folders.push(folder(
            "00000000-0000-4000-8000-000000000014",
            None,
            "My Inventory",
            8,
            7,
        ));
    }
    Some(folders)
}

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

/// The oracle's `Gestures` (Program.cs 613–625).
fn gestures(record: &Value) -> Option<Vec<ItemBase>> {
    if !record["gestures"].as_bool().expect("gestures") {
        return None;
    }
    Some(vec![
        gesture(
            "00000000-0000-4000-8000-000000000020",
            "00000000-0000-4000-8000-000000000021",
        ),
        gesture(
            "00000000-0000-4000-8000-000000000022",
            "00000000-0000-4000-8000-000000000023",
        ),
    ])
}

fn gesture(id: &str, asset: &str) -> ItemBase {
    ItemBase {
        asset_id: uuid(asset),
        asset_type: 24,
        name: String::new(),
        owner: Uuid::nil(),
        id: uuid(id),
        inv_type: 24,
        folder: Uuid::nil(),
        creator_id: String::new(),
        creator_data: String::new(),
        description: String::new(),
        next_permissions: 0,
        current_permissions: 0,
        base_permissions: 0,
        everyone_permissions: 0,
        group_permissions: 0,
        group_id: Uuid::nil(),
        group_owned: false,
        sale_price: 0,
        sale_type: 0,
        flags: 0,
        creation_date: 0,
        experience_id: Uuid::nil(),
    }
}

/// The library the oracle's `StubLibrary` (Program.cs 640–676) fixes: the root,
/// two children of it and a grandchild of the first. The tree is loaded through
/// `Library::open` from the Nini the pin's own library files carry, so the
/// traversal is compared over a tree Ferroan really reads and not over a
/// structure built for the test.
fn recorded_library() -> (ferroan_testkit::TempDir, Library) {
    let dir = ferroan_testkit::TempDir::new("ferroan-login-sections");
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

/// The oracle's `Destination` (Program.cs 556–570): a 512-by-256 region at
/// (1000, 2000) whose external endpoint is the literal address
/// `Util.getEndPoint` parses without a lookup. `no-endpoint` registers no host
/// name, so `ExternalEndPoint` answers null.
fn destination(record: &Value) -> Destination {
    let no_endpoint = record["no_endpoint"].as_bool().expect("no_endpoint");
    Destination {
        region_loc_x: 1000,
        region_loc_y: 2000,
        region_size_x: 512,
        region_size_y: 256,
        server_uri: "http://192.0.2.20:9000/".to_owned(),
        external_endpoint: if no_endpoint {
            None
        } else {
            Some("192.0.2.20:9001".parse().expect("the recorded endpoint"))
        },
    }
}

/// The first instant the oracle records the DST rule at. A reply's own
/// `daylight_savings` member is fixed in the recording, so the instant only has
/// to make `assemble` deterministic; the rule itself is compared test by test.
fn fixed_instant() -> DateTime<Utc> {
    instant(
        recording("request-sections.json")["dst"]["instants"][0]
            .as_str()
            .expect("an instant"),
    )
}

fn instant(text: &str) -> DateTime<Utc> {
    text.parse()
        .unwrap_or_else(|error| panic!("{text} is not an instant: {error}"))
}

/// One recorded case assembled the way the oracle built it.
fn assemble_case(record: &Value, library: Option<&Library>) -> ReplySections {
    assemble_case_with(record, library, ["", "", "", "", "", "", ""])
}

/// One recorded case assembled the way the oracle built it, with the seven URL
/// and currency members the caller passes, in `ReplyInputs`' order. Every
/// recording passes the empty text for all seven, which is why `ToHashtable`'s
/// five `!= String.Empty` conditions (557–584) omit them and the recordings'
/// key set carries none of them; `the_seven_urls_are_the_inputs_the_caller_passed`
/// drives distinct ones through, because the empty case cannot tell a threaded
/// input from the default `SetDefaultValues` leaves.
fn assemble_case_with(record: &Value, library: Option<&Library>, urls: [&str; 7]) -> ReplySections {
    // The three scalars below are the values every recorded case passes, and
    // they are the same three values `SetDefaultValues` leaves, which is why
    // only `assemble_case_over` can tell the assignments at 847, 855 and 856
    // from the defaults they leave behind.
    assemble_case_over(record, library, urls, "last", "0", 60)
}

/// The same case with the three scalars `assemble` copies from the inputs at
/// 847 (`startLocation`), 855 (`classifiedFee`) and 856 (`maxAgentGroups`)
/// taken from the caller rather than from the recording.
fn assemble_case_over(
    record: &Value,
    library: Option<&Library>,
    urls: [&str; 7],
    start_location: &str,
    classified_fee: &str,
    max_agent_groups: i32,
) -> ReplySections {
    let recorded = skeleton(record);
    assemble_with_skeleton(
        record,
        library,
        urls,
        start_location,
        classified_fee,
        max_agent_groups,
        recorded.as_deref(),
    )
}

/// The same case with the skeleton list taken from the caller rather than from
/// the recording. Every recorded case either carries a zero-parent folder named
/// `ROOT_FOLDER_NAME` or is the null list, so this is the only way to reach the
/// branch the pin leaves `rootID` at `UUID.Zero` for (798, 803–806, 816) and
/// still writes a root hash (339–342).
fn assemble_with_skeleton(
    record: &Value,
    library: Option<&Library>,
    urls: [&str; 7],
    start_location: &str,
    classified_fee: &str,
    max_agent_groups: i32,
    skeleton: Option<&[FolderBase]>,
) -> ReplySections {
    let destination = destination(record);
    let gestures = gestures(record);
    let home = record["home"]
        .as_bool()
        .expect("home")
        .then_some(HomeRegion {
            region_loc_x: 1000,
            region_loc_y: 1000,
        });
    let inputs = ReplyInputs {
        first_name: "Fixture",
        last_name: "Resident",
        agent_id: uuid("00000000-0000-4000-8000-000000000001"),
        circuit_code: 1966080123,
        session_id: uuid("00000000-0000-4000-8000-000000000002"),
        secure_session_id: uuid("00000000-0000-4000-8000-000000000003"),
        real_id: uuid("00000000-0000-4000-8000-000000000004"),
        caps_path: "00000000000040008000000000000006",
        home_position: vector(record, "home_position"),
        home_look_at: vector(record, "home_look_at"),
        destination: &destination,
        skeleton,
        // Q36e's recordings pass the empty friend list the oracle hands the
        // constructor, which is `None` here: every one of them answers the
        // empty `buddy-list`, and `login_keys.rs` drives the non-empty ones.
        friends: None,
        library,
        start_location,
        look_at: vector(record, "look_at"),
        gestures: gestures.as_deref(),
        message: "Welcome Fixture",
        home: home.as_ref(),
        dst_zone: record["dst_zone"].as_str().expect("dst_zone"),
        classified_fee,
        max_agent_groups,
        map_tile_url: urls[0],
        profile_url: urls[1],
        open_id_url: urls[2],
        search_url: urls[3],
        destinations_url: urls[4],
        avatars_url: urls[5],
        currency: urls[6],
    };
    assemble(&inputs, fixed_instant())
}

// The members this item assembles, and the ones it does not.

/// The recording's members that are not sections this item assembles.
///
/// `buddy-list` is the friend list (259, 586–589) and the two event lists are
/// the empty ones `ToHashtable` makes (220, 530–531), all P1.13f's;
/// `http_port` is `SimHttpPort` (518), which no part of the constructor sets;
/// `seconds_since_epoch` is the wall clock (525), which the recording fixes;
/// and `login` is the literal `ToHashtable` overwrites the field with (600), so
/// the recording's `"true"` is not what `SetDefaultValues` left at 427.
const NOT_A_SECTION_HERE: &[&str] = &[
    "buddy-list",
    "event_categories",
    "event_notifications",
    "http_port",
    "login",
    "seconds_since_epoch",
];

fn text(value: &str) -> XmlValue {
    XmlValue::Text(value.to_owned())
}

fn number(value: i32) -> XmlValue {
    XmlValue::Int(value)
}

fn hashes(values: Vec<XmlValue>) -> XmlValue {
    XmlValue::Array(values)
}

fn folder_hashes(hashes: &[FolderHash]) -> Vec<XmlValue> {
    hashes
        .iter()
        .map(|hash| {
            XmlValue::struct_of(vec![
                ("name".to_owned(), text(&hash.name)),
                ("parent_id".to_owned(), text(&hash.parent_id)),
                ("version".to_owned(), number(hash.version)),
                ("type_default".to_owned(), number(hash.type_default)),
                ("folder_id".to_owned(), text(&hash.folder_id)),
            ])
        })
        .collect()
}

fn one_key(key: &str, value: &str) -> XmlValue {
    XmlValue::struct_of(vec![(key.to_owned(), text(value))])
}

/// What `assemble` should have written, member for member. `login-flags`'
/// `daylight_savings` slot carries the recording's fixed text, because the
/// recording fixes it and the switch's own answer is compared test by test.
fn expected(sections: &ReplySections, fixed_dst: &str) -> BTreeMap<String, XmlValue> {
    let mut map = BTreeMap::new();
    map.insert("agent_access".to_owned(), text(sections.agent_access));
    map.insert(
        "agent_access_max".to_owned(),
        text(sections.agent_access_max),
    );
    map.insert("agent_id".to_owned(), text(&sections.agent_id.to_string()));
    map.insert("circuit_code".to_owned(), number(sections.circuit_code));
    map.insert(
        "classified_categories".to_owned(),
        hashes(
            sections
                .classified_categories
                .iter()
                .map(|category| {
                    XmlValue::struct_of(vec![
                        ("category_id".to_owned(), number(category.category_id)),
                        ("category_name".to_owned(), text(category.category_name)),
                    ])
                })
                .collect(),
        ),
    );
    map.insert("classified_fee".to_owned(), text(&sections.classified_fee));
    map.insert("first_name".to_owned(), text(&sections.first_name));
    map.insert(
        "gestures".to_owned(),
        hashes(
            sections
                .active_gestures
                .iter()
                .map(|gesture| {
                    XmlValue::struct_of(vec![
                        ("item_id".to_owned(), text(&gesture.item_id)),
                        ("asset_id".to_owned(), text(&gesture.asset_id)),
                    ])
                })
                .collect(),
        ),
    );
    map.insert(
        "global-textures".to_owned(),
        hashes(vec![XmlValue::struct_of(vec![
            (
                "cloud_texture_id".to_owned(),
                text(sections.global_textures.cloud_texture_id),
            ),
            (
                "moon_texture_id".to_owned(),
                text(sections.global_textures.moon_texture_id),
            ),
            (
                "sun_texture_id".to_owned(),
                text(sections.global_textures.sun_texture_id),
            ),
        ])]),
    );
    map.insert("home".to_owned(), text(&sections.home));
    map.insert(
        "initial-outfit".to_owned(),
        hashes(
            sections
                .initial_outfit
                .iter()
                .map(|outfit| {
                    XmlValue::struct_of(vec![
                        ("folder_name".to_owned(), text(outfit.folder_name)),
                        ("gender".to_owned(), text(outfit.gender)),
                    ])
                })
                .collect(),
        ),
    );
    map.insert(
        "inventory-lib-owner".to_owned(),
        hashes(
            sections
                .inventory_lib_owner
                .iter()
                .map(|owner| one_key("agent_id", &owner.agent_id))
                .collect(),
        ),
    );
    map.insert(
        "inventory-lib-root".to_owned(),
        match &sections.inventory_lib_root {
            // A library service that built no root leaves the field null, and
            // `ToHashtable` writes the null as `<value />` (541) — not an empty
            // array, which is what every other library list answers.
            None => XmlValue::Nil,
            Some(roots) => hashes(
                roots
                    .iter()
                    .map(|root| one_key("folder_id", &root.folder_id))
                    .collect(),
            ),
        },
    );
    map.insert(
        "inventory-root".to_owned(),
        hashes(
            sections
                .inventory_root
                .iter()
                .map(|root| one_key("folder_id", &root.folder_id))
                .collect(),
        ),
    );
    map.insert(
        "inventory-skel-lib".to_owned(),
        hashes(folder_hashes(&sections.inventory_library)),
    );
    map.insert(
        "inventory-skeleton".to_owned(),
        hashes(folder_hashes(&sections.inventory_skeleton)),
    );
    map.insert("last_name".to_owned(), text(&sections.last_name));
    map.insert(
        "login-flags".to_owned(),
        hashes(vec![XmlValue::struct_of(vec![
            ("daylight_savings".to_owned(), text(fixed_dst)),
            (
                "stipend_since_login".to_owned(),
                text(sections.stipend_since_login),
            ),
            ("gendered".to_owned(), text(sections.gendered)),
            ("ever_logged_in".to_owned(), text(sections.ever_logged_in)),
        ])]),
    );
    map.insert("look_at".to_owned(), text(&sections.look_at));
    map.insert(
        "max-agent-groups".to_owned(),
        number(sections.max_agent_groups),
    );
    map.insert("message".to_owned(), text(&sections.welcome_message));
    map.insert("real_id".to_owned(), text(&sections.real_id.to_string()));
    map.insert("region_size_x".to_owned(), number(sections.region_size_x));
    map.insert("region_size_y".to_owned(), number(sections.region_size_y));
    map.insert(
        "region_x".to_owned(),
        number(i32::try_from(sections.region_x).expect("a recorded region_x")),
    );
    map.insert(
        "region_y".to_owned(),
        number(i32::try_from(sections.region_y).expect("a recorded region_y")),
    );
    map.insert(
        "secure_session_id".to_owned(),
        text(&sections.secure_session_id.to_string()),
    );
    map.insert(
        "seed_capability".to_owned(),
        text(&sections.seed_capability),
    );
    map.insert(
        "session_id".to_owned(),
        text(&sections.session_id.to_string()),
    );
    map.insert(
        "sim_ip".to_owned(),
        match &sections.sim_address {
            None => XmlValue::Nil,
            Some(address) => text(address),
        },
    );
    map.insert(
        "sim_port".to_owned(),
        number(i32::try_from(sections.sim_port).expect("a recorded port")),
    );
    map.insert("start_location".to_owned(), text(&sections.start_location));
    map.insert(
        "ui-config".to_owned(),
        hashes(vec![one_key("allow_first_life", sections.allow_first_life)]),
    );
    map
}

// The tests.

/// Every recorded case, member for member, and the member set itself: the
/// recording carries exactly the members `assemble` writes plus the six this
/// item does not assemble, so a section Ferroan drops or invents is a
/// difference in the key set and not only in a value.
#[test]
fn every_recorded_case_replays() {
    let json = recording("request-sections.json");
    let fixed_dst = json["fixed_members"]["daylight_savings"]
        .as_str()
        .expect("the fixed daylight_savings")
        .to_owned();
    let (_dir, library) = recorded_library();
    let absent = Library::absent();
    let cases = json["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 11, "the recording carries eleven cases");

    for record in cases {
        let case = record["case"].as_str().expect("a case name");
        let sections = if record["library"].as_bool().expect("library") {
            if record["library_root_folder_null"]
                .as_bool()
                .expect("root null")
            {
                assemble_case(record, Some(&absent))
            } else {
                assemble_case(record, Some(&library))
            }
        } else {
            assemble_case(record, None)
        };

        // The slot the recording carries for `login-flags[0].daylight_savings`:
        // the placeholder for every case whose arm answers a different text at
        // different hours, and the switch's own answer for the two whose arms
        // do not. `the_captured_dst_arms_are_not_transcriptions` checks that
        // split from the recording's own side.
        let fixed = record["daylight_savings_fixed"]
            .as_bool()
            .expect("daylight_savings_fixed");
        let slot = if fixed {
            fixed_dst.clone()
        } else {
            sections.dst.value().to_owned()
        };
        let expected = expected(&sections, &slot);
        let recorded = recorded_members(case);
        let mut names: Vec<&str> = recorded.keys().map(String::as_str).collect();
        names.sort_unstable();
        let mut wanted: Vec<&str> = expected.keys().map(String::as_str).collect();
        let mut all = wanted.clone();
        all.extend_from_slice(NOT_A_SECTION_HERE);
        all.sort_unstable();
        all.dedup();
        wanted.sort_unstable();
        assert_eq!(
            names, all,
            "{case}: the recording's member set is not the assembled one plus \
             the documented gap"
        );
        for (name, want) in &expected {
            let got = recorded
                .get(name)
                .unwrap_or_else(|| panic!("{case}: the recording has no {name}"));
            assert_eq!(got, want, "{case}: member {name}");
        }
        // Nothing here asserts that `sections.dst.value()` is "Y" or "N".
        // `value` is `if self.flag { "Y" } else { "N" }` (response.rs 325–327),
        // so such an assertion cannot fail whatever the switch does, and
        // comparing it with `fixed_dst` cannot either, "fixed" being neither
        // branch. The property is pinned where a mutation can reach it: for the
        // two cases whose slot is the switch's own answer the loop above
        // compares that answer against the recording's bytes, and
        // `the_dst_rule_matches_the_recording` compares it against the pin's
        // `dst_at` at all six instants for every recorded list. A `value` that
        // stopped answering the two letters goes red in both.
    }
}

/// `GetInventoryLibrary` (824–843) walks `GetAllFolders`' order
/// (LibraryService.cs 273–296): the root, then every direct child, then each
/// child's subtree. `Sit` is a child of `Animations`, so it comes after `Poses`
/// and not between `Animations` and `Poses` the way a pre-order walk answers.
#[test]
fn the_library_order_is_the_pins_traversal() {
    let (_dir, library) = recorded_library();
    let hashes = get_inventory_library(&library);
    let ids: Vec<String> = hashes.iter().map(|hash| hash.folder_id.clone()).collect();
    assert_eq!(
        ids,
        vec![
            "00000112-000f-0000-0000-000100bba000".to_owned(),
            "00000112-000f-0000-0000-000100bba001".to_owned(),
            "00000112-000f-0000-0000-000100bba002".to_owned(),
            "00000112-000f-0000-0000-000100bba003".to_owned(),
        ],
        "the traversal is not the order GetAllFolders answers"
    );
    // A pre-order walk answers a different order, so the recording tells the
    // two apart; this is the order it would have answered.
    let mut pre_order = Vec::new();
    push_pre_order(&library, uuid(&ids[0]), &mut pre_order);
    assert_ne!(pre_order, ids, "a pre-order walk matches the pin's order");
    assert_eq!(pre_order[2], "00000112-000f-0000-0000-000100bba003");
    // The five keys, with the library tree's own widened type and version.
    assert_eq!(
        hashes[1],
        FolderHash {
            name: "Animations".to_owned(),
            parent_id: "00000112-000f-0000-0000-000100bba000".to_owned(),
            version: 2,
            type_default: 8,
            folder_id: "00000112-000f-0000-0000-000100bba001".to_owned(),
        }
    );
    assert_eq!(hashes[2].version, 3, "the second child's own version");
}

/// The loader cannot build a cycle, so the walk terminates.
///
/// `get_inventory_library` walks `child_folders` with no visited set, and that
/// is only safe because `Library::open` cannot produce a tree to walk around.
/// `read_folders` (library.rs 346) skips a folder
/// section whose `parentFolderID` is not already in the tree, so the child link
/// at 362 always points from a folder already stored to one stored after it,
/// and parent indices strictly decrease along any chain. A self-parent fails
/// the same test — its own id is not in the tree when its section is read — and
/// a two-folder cycle loses both folders, because whichever is read first finds
/// its parent absent and the second then finds the first absent too. A folder
/// whose parent is declared later is dropped as well, even when that parent is
/// placed, which is the order rule doing the work.
///
/// This drives those four shapes through `Library::open`, asserts each is
/// dropped, that the two well-formed sections and the grandchild still load,
/// and that the walk answers over the result. It is the evidence for the
/// walk's termination and not a bound: a visited set here would refuse nothing
/// the loader can produce, and `docs/LIMITS.md` would carry an id that counts no
/// breach. Depth is a different question and is answered where it arises, in
/// `traverse`'s own doc comment: the walk holds its pending nodes on the heap,
/// so there is no stack to exhaust however deep the file nests.
#[test]
fn the_library_tree_cannot_cycle_so_the_walk_terminates() {
    const ROOT: &str = "00000112-000f-0000-0000-000100bba000";
    const PLACED_PARENT: &str = "00000112-000f-0000-0000-000100bba0a5";
    const PLACED_SIBLING: &str = "00000112-000f-0000-0000-000100bba0a1";
    const PLACED_DEEP: &str = "00000112-000f-0000-0000-000100bba0a7";
    const DROPPED: [&str; 4] = [
        "00000112-000f-0000-0000-000100bba0a2", // a folder that is its own parent
        "00000112-000f-0000-0000-000100bba0a3", // a two-folder cycle, read first
        "00000112-000f-0000-0000-000100bba0a4", // the same cycle, read second
        "00000112-000f-0000-0000-000100bba0a6", // a parent declared after it
    ];
    let dir = ferroan_testkit::TempDir::new("ferroan-login-sections-cycle");
    std::fs::write(
        dir.path().join("Libraries.xml"),
        "<Nini>\n  <Section Name=\"Cycle Library\">\n    <Key Name=\"foldersFile\" Value=\"folders.xml\"/>\n  </Section>\n</Nini>\n",
    )
    .expect("write Libraries.xml");
    let section = |name: &str, id: &str, parent: &str| {
        format!(
            "<Section Name=\"{name}\">\n\
             <Key Name=\"folderID\" Value=\"{id}\"/>\n\
             <Key Name=\"parentFolderID\" Value=\"{parent}\"/>\n\
             <Key Name=\"name\" Value=\"{name}\"/>\n\
             <Key Name=\"type\" Value=\"8\"/>\n\
             <Key Name=\"version\" Value=\"1\"/>\n\
             </Section>\n"
        )
    };
    let body = format!(
        "<Nini>\n{}{}{}{}{}{}{}{}</Nini>\n",
        section("SelfParent", DROPPED[0], DROPPED[0]),
        section("CycleFirst", DROPPED[1], DROPPED[2]),
        section("CycleSecond", DROPPED[2], DROPPED[1]),
        section("Late", DROPPED[3], PLACED_PARENT),
        section("LateParent", PLACED_PARENT, ROOT),
        section("WellFormed", PLACED_SIBLING, ROOT),
        section("Deep", PLACED_DEEP, PLACED_PARENT),
        "",
    );
    std::fs::write(dir.path().join("folders.xml"), body).expect("write folders.xml");

    let library = Library::open(&dir.path().join("Libraries.xml"), "CycleLibrary")
        .expect("the loader answers Ok and drops the shapes it cannot place");
    let root = uuid(ROOT);
    assert_eq!(
        library.root_id(),
        root,
        "the root is the first folder the loader stores"
    );
    for id in DROPPED {
        assert!(
            library.folder(uuid(id)).is_none(),
            "the loader placed {id}, whose parent was not in the tree when it was read"
        );
    }
    for id in [PLACED_PARENT, PLACED_SIBLING, PLACED_DEEP] {
        assert!(
            library.folder(uuid(id)).is_some(),
            "the loader dropped {id}, which its rule places"
        );
    }
    // The root's two children in file order, and the grandchild under the first.
    let children = library.child_folders(root);
    let child_ids: Vec<Uuid> = children.iter().map(|folder| folder.id).collect();
    assert_eq!(
        child_ids,
        vec![uuid(PLACED_PARENT), uuid(PLACED_SIBLING)],
        "the root's children are not the two the loader placed under it"
    );
    assert_eq!(
        library
            .child_folders(uuid(PLACED_PARENT))
            .iter()
            .map(|folder| folder.id)
            .collect::<Vec<_>>(),
        vec![uuid(PLACED_DEEP)],
        "the grandchild is not under the folder it names"
    );

    // And the walk over that tree terminates with the root, the two children
    // and the grandchild, in `GetAllFolders`' order: the root, then every
    // direct child, then each child's subtree after them all, so the
    // grandchild comes last and not between its parent and its sibling.
    let hashes = get_inventory_library(&library);
    let ids: Vec<String> = hashes.iter().map(|hash| hash.folder_id.clone()).collect();
    assert_eq!(
        ids,
        vec![
            ROOT.to_owned(),
            PLACED_PARENT.to_owned(),
            PLACED_SIBLING.to_owned(),
            PLACED_DEEP.to_owned(),
        ],
        "the walk did not answer GetAllFolders' order over a tree the loader built"
    );
}

/// The walk takes the first child's whole subtree before the second child, and
/// that is the one property of `GetAllFolders`' order a single deep branch
/// cannot show.
///
/// `TraverseFolder` (286–296) appends each child's own traversal after the
/// direct children, so over ROOT → [FIRST, SECOND], FIRST → [FIRST_CHILD] and
/// SECOND → [SECOND_CHILD] it answers ROOT, FIRST, SECOND, FIRST_CHILD,
/// SECOND_CHILD. A walk that pushed its children in forward order, and so took
/// the last one first, answers ROOT, FIRST, SECOND, SECOND_CHILD, FIRST_CHILD —
/// the same first three and the last two swapped. No recorded tree shows the
/// difference: the pin's own library and the cycle test's tree both hang their
/// one deep folder under the first child, where the two walks agree, which is
/// why the forward-push mutation survived every test until this one existed.
#[test]
fn the_walk_takes_the_first_childs_subtree_before_the_second() {
    const ROOT: &str = "00000112-000f-0000-0000-000100bba000";
    const FIRST: &str = "00000112-000f-0000-0000-000100bba0b1";
    const SECOND: &str = "00000112-000f-0000-0000-000100bba0b2";
    const FIRST_CHILD: &str = "00000112-000f-0000-0000-000100bba0b3";
    const SECOND_CHILD: &str = "00000112-000f-0000-0000-000100bba0b4";
    let dir = ferroan_testkit::TempDir::new("ferroan-login-sections-two-branches");
    std::fs::write(
        dir.path().join("Libraries.xml"),
        "<Nini>\n  <Section Name=\"Branch Library\">\n    <Key Name=\"foldersFile\" Value=\"folders.xml\"/>\n  </Section>\n</Nini>\n",
    )
    .expect("write Libraries.xml");
    let section = |name: &str, id: &str, parent: &str| {
        format!(
            "<Section Name=\"{name}\">\n\
             <Key Name=\"folderID\" Value=\"{id}\"/>\n\
             <Key Name=\"parentFolderID\" Value=\"{parent}\"/>\n\
             <Key Name=\"name\" Value=\"{name}\"/>\n\
             <Key Name=\"type\" Value=\"8\"/>\n\
             <Key Name=\"version\" Value=\"1\"/>\n\
             </Section>\n"
        )
    };
    // Parents before children, which is the rule that places a folder at all;
    // the root itself is the loader's own and no section names it.
    let body = format!(
        "<Nini>\n{}{}{}{}</Nini>\n",
        section("First", FIRST, ROOT),
        section("Second", SECOND, ROOT),
        section("FirstChild", FIRST_CHILD, FIRST),
        section("SecondChild", SECOND_CHILD, SECOND),
    );
    std::fs::write(dir.path().join("folders.xml"), body).expect("write folders.xml");

    let library = Library::open(&dir.path().join("Libraries.xml"), "BranchLibrary")
        .expect("the loader answers Ok over a tree of two branches");
    assert_eq!(
        library.root_id(),
        uuid(ROOT),
        "the root is the folder the loader seeds"
    );
    let hashes = get_inventory_library(&library);
    let ids: Vec<String> = hashes.iter().map(|hash| hash.folder_id.clone()).collect();
    assert_eq!(
        ids,
        vec![
            ROOT.to_owned(),
            FIRST.to_owned(),
            SECOND.to_owned(),
            FIRST_CHILD.to_owned(),
            SECOND_CHILD.to_owned(),
        ],
        "the walk did not take the first child's whole subtree before the second"
    );
}

fn push_pre_order(library: &Library, id: Uuid, out: &mut Vec<String>) {
    out.push(id.to_string());
    for child in library.child_folders(id) {
        push_pre_order(library, child.id, out);
    }
}

/// `GetInventorySkeleton` (796–818) has no `break` at 806, so the last
/// zero-parent folder named `ROOT_FOLDER_NAME` is the root and the earlier one
/// is dropped. `two-roots` records exactly that, and `bare` records the four
/// folders whose only match is the first.
#[test]
fn the_root_is_the_last_zero_parent_match() {
    let plain = skeleton(&case_record("bare")).expect("a skeleton");
    let (hashes, root) = get_inventory_skeleton(&plain);
    assert_eq!(hashes.len(), 4);
    assert_eq!(root.to_string(), "00000000-0000-4000-8000-000000000010");

    let doubled = skeleton(&case_record("two-roots")).expect("a skeleton");
    let (hashes, root) = get_inventory_skeleton(&doubled);
    assert_eq!(hashes.len(), 5, "the extra folder is still hashed");
    assert_eq!(
        root.to_string(),
        "00000000-0000-4000-8000-000000000014",
        "the loop does not break, so the last match wins"
    );

    // A zero parent alone is not the root, and the name alone is not either.
    let only_name = vec![folder(
        "00000000-0000-4000-8000-000000000011",
        Some("00000000-0000-4000-8000-000000000010"),
        "My Inventory",
        8,
        1,
    )];
    let (_, root) = get_inventory_skeleton(&only_name);
    assert_eq!(root, Uuid::nil());
    let only_parent = vec![folder(
        "00000000-0000-4000-8000-000000000012",
        None,
        "My Suitcase",
        9,
        1,
    )];
    let (_, root) = get_inventory_skeleton(&only_parent);
    assert_eq!(root, Uuid::nil());
    // The name test is exact: a case-folded match is not the root.
    let folded = vec![folder(
        "00000000-0000-4000-8000-000000000013",
        None,
        "my inventory",
        8,
        1,
    )];
    let (_, root) = get_inventory_skeleton(&folded);
    assert_eq!(root, Uuid::nil());
}

/// A non-null list whose zero-parent folders are none named `ROOT_FOLDER_NAME`
/// leaves the pin's `rootID` at `UUID.Zero` (798), and 340 writes it
/// unconditionally inside `if (inventData != null)` (335–344). There is no
/// `rootFolderID != UUID.Zero` guard anywhere in 318–357, so the wire carries
/// the zero uuid and not an absent root: the root hash is missing only when the
/// skeleton threw, which is the `skeleton-null` case and not this one.
///
/// No recorded case reaches this branch. The oracle's `Skeleton`
/// (Program.cs 588–602) always carries a zero-parent folder named
/// `ROOT_FOLDER_NAME`, `two-roots` adds a second one, and `skeleton-null`
/// drives the null list, so the test builds the list instead of recording one.
#[test]
fn a_list_with_no_root_folder_still_writes_the_root_hash() {
    let record = case_record("bare");
    let folders = vec![
        // A zero parent whose name is not `ROOT_FOLDER_NAME`.
        folder(
            "00000000-0000-4000-8000-000000000021",
            None,
            "My Suitcase",
            9,
            1,
        ),
        // A child of it, so the list is not a single folder.
        folder(
            "00000000-0000-4000-8000-000000000022",
            Some("00000000-0000-4000-8000-000000000021"),
            "Scripts",
            6,
            1,
        ),
        // `ROOT_FOLDER_NAME` under a parent: 803's conjunction fails on the
        // parent alone, so this folder does not become the root either.
        folder(
            "00000000-0000-4000-8000-000000000023",
            Some("00000000-0000-4000-8000-000000000021"),
            "My Inventory",
            8,
            1,
        ),
    ];
    let sections = assemble_with_skeleton(
        &record,
        None,
        ["", "", "", "", "", "", ""],
        "last",
        "0",
        60,
        Some(&folders),
    );
    assert_eq!(
        sections.inventory_root,
        vec![RootHash {
            folder_id: "00000000-0000-0000-0000-000000000000".to_owned(),
        }],
        "798 leaves rootID at UUID.Zero and 340 writes it with no guard"
    );
    // The list still fills the skeleton, and none of its three folders is the
    // root: the assertion above is not the empty-list shape arriving by another
    // route.
    assert_eq!(sections.inventory_skeleton.len(), 3);
    assert!(
        sections
            .inventory_skeleton
            .iter()
            .all(|hash| hash.folder_id != "00000000-0000-0000-0000-000000000000"),
        "every folder is hashed under its own id"
    );
    assert!(
        sections
            .inventory_skeleton
            .iter()
            .any(|hash| hash.name == "My Inventory"),
        "the folder named `ROOT_FOLDER_NAME` is in the list and still not the root"
    );
}

/// A null skeleton list throws inside the pin's `foreach` (801), the catch at
/// 326–333 logs and ignores, and both lists stay at the empty ones the
/// parameterless constructor made (228, 230). The difference from a list that
/// filled nothing is the root hash: a caught throw leaves `inventData` null, so
/// the guard at 335 skips the add and no root hash is written at all. 340 itself
/// carries no `rootFolderID != UUID.Zero` guard, which is why a list that filled
/// nothing still writes one — `a_list_with_no_root_folder_still_writes_the_root_hash`.
#[test]
fn a_null_skeleton_leaves_the_default_lists() {
    let record = case_record("skeleton-null");
    assert!(record["null_skeleton"].as_bool().expect("null_skeleton"));
    let sections = assemble_case(&record, None);
    assert!(sections.inventory_root.is_empty());
    assert!(sections.inventory_skeleton.is_empty());
    assert_eq!(sections.inventory_root, Vec::<RootHash>::new());
    // The rest of the reply is unaffected: the region and the seed still fill.
    assert_eq!(sections.sim_address.as_deref(), Some("192.0.2.20"));
    assert_eq!(sections.region_x, 1000);
    assert!(
        sections
            .seed_capability
            .ends_with("000000000000400080000000000000060000/")
    );
    // And the recording agrees: both members are empty arrays, not nil.
    let recorded = recorded_members("skeleton-null");
    assert_eq!(recorded.get("inventory-root"), Some(&hashes(vec![])));
    assert_eq!(recorded.get("inventory-skeleton"), Some(&hashes(vec![])));
}

/// `FillOutRegionData` returns at 400 when `ExternalEndPoint` is null, so every
/// field keeps the default `SetDefaultValues` left (457–458): the two region
/// coordinates, the zero sizes and the null address. `FillOutSeedCap`
/// (415–418) reads `ServerURI` and not the endpoint, so the seed still fills.
#[test]
fn an_unregistered_destination_leaves_the_defaults() {
    let record = case_record("no-endpoint");
    assert!(record["no_endpoint"].as_bool().expect("no_endpoint"));
    let sections = assemble_case(&record, None);
    assert_eq!(sections.sim_address, None);
    assert_eq!(sections.sim_port, 0);
    assert_eq!(sections.region_x, DEFAULT_REGION_X);
    assert_eq!(sections.region_y, DEFAULT_REGION_Y);
    assert_eq!(sections.region_size_x, 0);
    assert_eq!(sections.region_size_y, 0);
    assert_eq!(
        sections.seed_capability,
        "http://192.0.2.20:9000/CAPS/000000000000400080000000000000060000/"
    );

    // A registered destination writes all six, and the recording carries them.
    let registered = assemble_case(&case_record("bare"), None);
    assert_eq!(registered.sim_address.as_deref(), Some("192.0.2.20"));
    assert_eq!(registered.sim_port, 9001);
    assert_eq!(registered.region_x, 1000);
    assert_eq!(registered.region_y, 2000);
    assert_eq!(registered.region_size_x, 512);
    assert_eq!(registered.region_size_y, 256);

    // A negative coordinate keeps its bits through the `(uint)` cast at
    // 409–410 and the `(Int32)` at 551, so it is written as the negative it is.
    let negative = Destination {
        region_loc_x: -1,
        region_loc_y: i32::MIN,
        region_size_x: 0,
        region_size_y: 0,
        server_uri: String::new(),
        external_endpoint: Some("192.0.2.20:9001".parse().expect("an endpoint")),
    };
    let inputs = ReplyInputs {
        first_name: "Fixture",
        last_name: "Resident",
        agent_id: Uuid::nil(),
        circuit_code: 0,
        session_id: Uuid::nil(),
        secure_session_id: Uuid::nil(),
        real_id: Uuid::nil(),
        caps_path: "",
        home_position: Vector3::ZERO,
        home_look_at: Vector3::ZERO,
        destination: &negative,
        skeleton: None,
        friends: None,
        library: None,
        start_location: "last",
        look_at: Vector3::ZERO,
        gestures: None,
        message: "",
        home: None,
        dst_zone: "none",
        classified_fee: "0",
        max_agent_groups: 0,
        map_tile_url: "",
        profile_url: "",
        open_id_url: "",
        search_url: "",
        destinations_url: "",
        avatars_url: "",
        currency: "",
    };
    let wrapped = assemble(&inputs, fixed_instant());
    assert_eq!(wrapped.region_x, u32::MAX, "-1 keeps its bits");
    assert_eq!(wrapped.region_y, i32::MIN as u32);
}

/// The culture-sensitive float texts the row names: the en-US general spelling
/// at the exponent's edges, the lower edge, a value whose shortest round trip
/// is shorter than its bits, negative zero, two powers of two and the largest
/// finite single. The recording's own bytes are asserted as well as the parsed
/// member, so a parser that read the wrong element could not make the
/// comparison pass.
#[test]
fn the_float_texts_are_the_recorded_ones() {
    let record = case_record("float-texts");
    let sections = assemble_case(&record, None);
    assert_eq!(sections.look_at, "[r1E+10,r-1E-05,r0.3]");
    assert_eq!(
        sections.home,
        "{'region_handle':[r256000,r256000], 'position':[r-0,r1234567.9,r1E-08], 'look_at':[r16777216,r3.4028235E+38,r1E+09]}"
    );

    let raw = String::from_utf8(fixture("reply-sections-float-texts.xml")).expect("utf-8");
    // The two members the recording carries, byte for byte. The second is the
    // whole `home` string, so it also says the parser read that member and not
    // a neighbour: `home` is one text and not three.
    for literal in [
        "<string>[r1E+10,r-1E-05,r0.3]</string>",
        "<string>{'region_handle':[r256000,r256000], 'position':[r-0,r1234567.9,r1E-08], 'look_at':[r16777216,r3.4028235E+38,r1E+09]}</string>",
    ] {
        assert!(
            raw.contains(literal),
            "the recording does not carry {literal}"
        );
    }
    // The same spellings come out of the three entry points, so a caller that
    // formats one of them alone gets the recording's text.
    assert_eq!(format_look_at(vector(&record, "look_at")), sections.look_at);
    assert_eq!(
        fill_out_home_data(
            None,
            vector(&record, "home_position"),
            vector(&record, "home_look_at"),
        ),
        sections.home
    );
    // The single-precision rule and not the double one: `1e10f` spells as
    // `1E+10` and `1234567.875f`'s shortest round trip is `1234567.9`, where a
    // double would carry `10000000000` and `1234567.875`.
    assert!(sections.look_at.contains("r1E+10"));
    assert!(!sections.look_at.contains("10000000000"));
    assert!(sections.home.contains("r1234567.9"));
    assert!(!sections.home.contains("1234567.875"));
}

/// Whether the host's own zone resolves through the database Ferroan carries.
///
/// `iana-time-zone` names the host's zone and `chrono-tz` carries the IANA
/// table only, so a host whose name the table does not carry answers the `None`
/// shape here where the pin's `TimeZoneInfo.Local` always exists
/// (`docs/found/Q36e.md`). The local arm and the fallback are compared against
/// this and not against the name, which the recording does not carry, so such a
/// host is checked for the shape it answers and does not go red. The comparison
/// is still about the arm: a `"local"` arm answering `None` on a host whose zone
/// resolves is a difference, and so is the fallback answering a zone where the
/// local arm answers none.
fn host_zone_resolves() -> bool {
    iana_time_zone::get_timezone().is_ok_and(|name| zone_resolves(&name))
}

/// The DST switch (279–315) at the six instants the oracle records: which arm
/// runs, which entries the split on ';' produces and the host resolves, which
/// one won, and `IsDaylightSavingTime` for the winner at each instant.
#[test]
fn the_dst_rule_matches_the_recording() {
    let json = recording("request-sections.json");
    let instants: Vec<String> = json["dst"]["instants"]
        .as_array()
        .expect("instants")
        .iter()
        .map(|value| value.as_str().expect("an instant").to_owned())
        .collect();
    assert_eq!(instants.len(), 6, "the recording carries six instants");
    assert_eq!(
        instants[1..3],
        [
            "2026-03-08T09:59:59Z".to_owned(),
            "2026-03-08T10:00:00Z".to_owned()
        ],
        "the spring transition is recorded either side of the hour"
    );
    assert_eq!(
        instants[4..6],
        [
            "2026-11-01T08:59:59Z".to_owned(),
            "2026-11-01T09:00:00Z".to_owned()
        ],
        "the autumn transition is recorded either side of the hour"
    );

    let zones = json["dst"]["zones"].as_array().expect("zones");
    assert_eq!(zones.len(), 7, "the recording carries seven values");
    for zone in zones {
        let input = zone["dst_zone"].as_str().expect("dst_zone");
        let arm = zone["arm"].as_str().expect("arm");
        let fell_back = zone["fell_back"].as_bool().expect("fell_back");
        let winner = zone["winner"].as_str().expect("winner");
        let answer = daylight_savings(input, instant(&instants[0]));
        assert_eq!(answer.fell_back, fell_back, "{input}: fell_back");

        match arm {
            "none" => {
                // 281–283 answers N without consulting any zone.
                assert_eq!(answer.value(), "N", "{input}: the none arm");
                assert_eq!(answer.zone, None, "{input}: the none arm names no zone");
                assert!(!fell_back, "{input}: the none arm does not fall back");
            }
            "local" => {
                // 284–286 reads the host's own zone. The recording must not
                // carry its name or its answer: both are host-local.
                assert!(!fell_back, "{input}: the local arm does not fall back");
                assert!(
                    zone.get("dst_at").is_none(),
                    "{input}: the local arm's answer is host-local"
                );
                assert_eq!(
                    answer.zone.is_some(),
                    host_zone_resolves(),
                    "{input}: the local arm answers the host's zone"
                );
            }
            _ => {
                let entries = zone["entries"].as_array().expect("entries");
                assert!(!entries.is_empty(), "{input}: a list splits into an entry");
                for entry in entries {
                    let name = entry["name"].as_str().expect("name");
                    let resolved = entry["resolved"].as_bool().expect("resolved");
                    if zone_resolves(name) != resolved {
                        // The one divergence: the pin resolves the Windows id
                        // on Linux and `chrono-tz` carries the IANA database
                        // only. It is the second entry of the default, and the
                        // switch stops at the first that resolves (301), so the
                        // winner and the answer are unaffected.
                        assert_eq!(
                            name, "Pacific Standard Time",
                            "{input}: an entry the two disagree on: {name}"
                        );
                        assert_eq!(
                            winner, "America/Los_Angeles",
                            "{input}: the divergence changed the winner"
                        );
                    }
                }
                if fell_back {
                    // 304–309 warns and answers the host's own zone, which the
                    // recording must not name.
                    assert!(
                        zone.get("dst_at").is_none(),
                        "{input}: the fallback's answer is host-local"
                    );
                    assert_eq!(
                        answer.zone.is_some(),
                        host_zone_resolves(),
                        "{input}: the fallback answers the host's zone"
                    );
                    continue;
                }
                assert_eq!(
                    answer.zone.as_deref(),
                    Some(winner),
                    "{input}: the winner is not the first entry that resolves"
                );
                for text in &instants {
                    let recorded = zone["dst_at"][text]
                        .as_str()
                        .unwrap_or_else(|| panic!("{input}: no recorded answer at {text}"));
                    let answer = daylight_savings(input, instant(text));
                    assert_eq!(
                        answer.value(),
                        recorded,
                        "{input} at {text}: the switch answers the wrong season"
                    );
                    assert_eq!(answer.zone.as_deref(), Some(winner));
                    assert!(!answer.fell_back);
                }
            }
        }
    }

    // An empty value splits into one empty entry that resolves nowhere.
    assert!(daylight_savings("", instant(&instants[0])).fell_back);
    // A padded entry is the entry it is written as: the split at 289 does not
    // trim, and neither database names " America/Los_Angeles". The recording
    // carries no padded value, so this is the rule the split leaves and not a
    // recorded answer.
    assert!(daylight_savings(" America/Los_Angeles", instant(&instants[0])).fell_back);
}

/// The DST arms the recording captures rather than transcribes.
///
/// Nine of the eleven cases overwrite `login-flags[0].daylight_savings` with
/// the placeholder, because the switch answers Y or N from `DateTime.Now`
/// (285, 308, 312) and `cargo xtask login verify` re-derives the bytes on
/// another day. Two arms answer the same text whatever the clock reads, and
/// those two leave the member for the pin's real constructor to write:
/// `dst-none` configures `"none"`, whose arm (281–283) consults neither a zone
/// nor the clock, and `dst-list` configures `"Nowhere/Nothing;Asia/Tokyo"`,
/// whose first entry resolves nowhere so the pin `continue`s past it (297–300)
/// and whose second is a zone that has not observed daylight time since 1951.
///
/// Those two files are the only DST evidence that does not rest on the oracle's
/// own transcription of the switch. `request-sections.json`'s `dst` block
/// re-implements the arm order (279–287), the split on ';' (289), the break at
/// the first entry that resolves (295 and 301) and the none-resolved fallback
/// (304–309), so a Ferroan that misread any of those four would agree with the
/// recording and still be wrong; `dst-list` runs the split, the skip and the
/// selection through the real class, and `dst-none` runs the first arm through
/// it.
///
/// Three assertions carry that per case, and each fails on a different wrong
/// answer. The recorded text is compared to what Ferroan's switch answers at
/// all six instants, so an arm that answered `Y` fails. `fell_back` is the one
/// a fall-through cannot avoid: the list arm sets it true whenever nothing
/// resolved and neither captured arm sets it, on every host whatever the host's
/// zone answers, so it kills an arm that stopped at the unresolved entry and
/// the one that matched no arm at all. `zone` is the one a fall-through to a
/// resolvable host zone also fails, and for `dst-list` it is the selection: the
/// only entry that resolves is Tokyo, so an answer naming anything else named
/// the host's zone instead.
#[test]
fn the_captured_dst_arms_are_not_transcriptions() {
    let json = recording("request-sections.json");
    let captured: Vec<String> = json["fixed_members"]["daylight_savings_captured"]
        .as_array()
        .expect("the captured cases")
        .iter()
        .map(|value| value.as_str().expect("a case name").to_owned())
        .collect();
    assert_eq!(
        captured,
        ["dst-none".to_owned(), "dst-list".to_owned()],
        "the recording captures exactly these two arms"
    );

    let cases = json["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 11, "the recording carries eleven cases");
    let mut unfixed: Vec<String> = Vec::new();
    for record in cases {
        let case = record["case"].as_str().expect("a case name");
        let fixed = record["daylight_savings_fixed"]
            .as_bool()
            .expect("daylight_savings_fixed");
        if !fixed {
            unfixed.push(case.to_owned());
        }
    }
    assert_eq!(
        unfixed, captured,
        "the case list and the captured list disagree"
    );

    let instants: Vec<String> = json["dst"]["instants"]
        .as_array()
        .expect("instants")
        .iter()
        .map(|value| value.as_str().expect("an instant").to_owned())
        .collect();
    assert_eq!(instants.len(), 6, "the recording carries six instants");

    for (case, zone, winner) in [
        ("dst-none", "none", None),
        ("dst-list", "Nowhere/Nothing;Asia/Tokyo", Some("Asia/Tokyo")),
    ] {
        let record = cases
            .iter()
            .find(|record| record["case"].as_str() == Some(case))
            .unwrap_or_else(|| panic!("the recording has no {case}"));
        assert_eq!(
            record["dst_zone"].as_str().expect("dst_zone"),
            zone,
            "{case}: the configured value is not the one described"
        );

        // The bytes the pin's constructor wrote, with the member left unfixed.
        let members = recorded_members(case);
        let flags = first_struct(
            members
                .get("login-flags")
                .expect("the recording carries login-flags"),
        );
        let recorded = flags
            .member("daylight_savings")
            .and_then(|value| match value {
                XmlValue::Text(text) => Some(text.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{case} carries no text daylight_savings"));
        assert_eq!(
            recorded, "N",
            "{case}: the pin's switch wrote something other than N"
        );

        for at in &instants {
            let answer = daylight_savings(zone, instant(at));
            assert_eq!(
                answer.value(),
                recorded.as_str(),
                "{case}: Ferroan and the pin answer differently at {at}"
            );
            assert_eq!(
                answer.zone.as_deref(),
                winner,
                "{case}: the arm named the wrong zone at {at}"
            );
            assert!(
                !answer.fell_back,
                "{case}: the arm fell back at {at} instead of answering the zone it selected"
            );
        }
    }
}

/// The defaults `reply-success.xml` records: Q36a's fixture builds the reply
/// through the parameterless constructor, so its `look_at` and `home` are the
/// literals `SetDefaultValues` leaves at 456 and 439–455, its `message` is the
/// literal at 437, and its `daylight_savings` is the `DST = "N"` at 422.
#[test]
fn the_default_texts_are_the_pins() {
    let recorded = recorded_default_reply();
    assert_eq!(
        recorded.get("look_at"),
        Some(&text(DEFAULT_LOOK_AT)),
        "the default lookAt is the pin's own digits, not a format's output"
    );
    assert_eq!(
        recorded.get("home"),
        Some(&text(&fill_out_home_data(
            None,
            Vector3::ZERO,
            Vector3::ZERO
        ))),
        "the default home is the fallback handle and the zero UserInfo"
    );
    // The welcome message is the one default no section recording carries. Every
    // case passes the caller's `"Welcome Fixture"` (the oracle's 541) and the
    // pin's `Message = message;` at 258 replaces the default on every login,
    // so `DEFAULT_WELCOME_MESSAGE` surfaces only in this reply, which the
    // parameterless constructor built. Comparing it with the recording anchors
    // the constant against the pin's own bytes, and against nothing else: a
    // typo in the literal was green against every test in this file before this
    // line existed, because `assemble` overwrites the field at 846 and no test
    // reads the constant.
    assert_eq!(
        recorded.get("message"),
        Some(&text(DEFAULT_WELCOME_MESSAGE)),
        "the default welcome message is the pin's literal at 437"
    );
    // The same anchor for the other two defaults a section recording cannot
    // show. Every recorded case passes "0" and 60 for `classifiedFee` and
    // `maxAgentGroups`, which are exactly the two values `SetDefaultValues`
    // leaves, so the eleven section recordings carry the same text whether the
    // port's defaults are right or wrong: dropping either assignment is green
    // against all of them, and so is a wrong default, because the caller's value
    // replaces it at 855 and 856 and no recording can see the difference. This
    // reply can, and only it does: it was built through the parameterless
    // constructor, so its `classified_fee` and `max-agent-groups` are what 487
    // and 488 left and nothing replaced them. Both are read off the port's side
    // of that comparison here, which is the whole reason `DEFAULT_CLASSIFIED_FEE`
    // is named rather than left inline in `set_default_values`.
    assert_eq!(
        recorded.get("classified_fee"),
        Some(&text(DEFAULT_CLASSIFIED_FEE)),
        "the default classified fee is the pin's literal at 487"
    );
    assert_eq!(
        recorded.get("max-agent-groups"),
        Some(&number(DEFAULT_MAX_AGENT_GROUPS)),
        "the default max agent groups is Constants.MaxAgentGroups, 60 at Constants.cs 35"
    );
    let flags = first_struct(
        recorded
            .get("login-flags")
            .expect("the recording carries login-flags"),
    );
    assert_eq!(
        flags.member("daylight_savings"),
        Some(&text("N")),
        "SetDefaultValues leaves DST at N (422)"
    );
    assert_eq!(flags.member("stipend_since_login"), Some(&text("N")));
    assert_eq!(flags.member("gendered"), Some(&text("Y")));
    assert_eq!(flags.member("ever_logged_in"), Some(&text("Y")));
    // The same three the section recordings carry, so the defaults are not
    // particular to the parameterless constructor's reply.
    for case in ["bare", "library", "gestures"] {
        let members = recorded_members(case);
        let flags = first_struct(
            members
                .get("login-flags")
                .unwrap_or_else(|| panic!("{case} carries no login-flags")),
        );
        assert_eq!(
            flags.member("stipend_since_login"),
            Some(&text("N")),
            "{case}"
        );
        assert_eq!(flags.member("gendered"), Some(&text("Y")), "{case}");
        assert_eq!(flags.member("ever_logged_in"), Some(&text("Y")), "{case}");
    }
}

/// The defaults `SetDefaultValues` (420–489) leaves that the section
/// recordings' members do not carry, and the two assignments that always
/// replace a default: the `lookAt` at 273 and the `home` at 272.
#[test]
fn the_defaults_the_recording_does_not_carry() {
    let sections = assemble_case(&case_record("bare"), None);
    // The two error texts are the pin's literals and not the constants they
    // were ported into. `assemble` never overwrites them, so comparing
    // `sections.error_message` with `DEFAULT_ERROR_MESSAGE` compares the port
    // with itself: a typo in the constant and in the assertion's source would
    // agree and no mutation could fail it. No recording carries either member,
    // so the text quoted from 435 and 436 is the only anchor there is, and the
    // double space after "combination." is the pin's and is carried as written.
    assert_eq!(
        sections.error_message,
        "You have entered an invalid name/password combination.  Check Caps/lock."
    );
    assert_eq!(sections.error_reason, "key");
    assert_eq!(sections.login, "false");
    assert_eq!(sections.agent_access, "M");
    assert_eq!(sections.agent_access_max, "A");
    assert_eq!(sections.allow_first_life, "Y");
    assert_eq!(sections.stipend_since_login, "N");
    assert_eq!(sections.gendered, "Y");
    assert_eq!(sections.ever_logged_in, "Y");
    // `classified_fee` and `max_agent_groups` are not asserted here either, for
    // the same reason and measured the same way: this case passes "0" and 60 and
    // the defaults are "0" and 60, so dropping either assignment (855, 856)
    // leaves the section carrying the very text the recording carries. The two
    // *assignments* are anchored against the pin's bytes by
    // `every_recorded_case_replays` and read from the caller by
    // `the_three_scalars_are_the_inputs_and_not_the_defaults`. The two *defaults*
    // are anchored somewhere else, and not here: `the_default_texts_are_the_pins`
    // compares `reply-success.xml`'s `classified_fee` and `max-agent-groups` with
    // `DEFAULT_CLASSIFIED_FEE` and `DEFAULT_MAX_AGENT_GROUPS`, because this test's
    // section recordings cannot tell a default from the caller's value that
    // happens to equal it. Both were measured to survive the whole file green
    // before those two assertions existed.
    assert_eq!(
        sections.classified_categories,
        CLASSIFIED_CATEGORIES.to_vec()
    );
    // The seven URL and currency members are not asserted empty here. The case
    // passes the empty text for all seven and `SetDefaultValues` empties them
    // too (480–484, 486), so an emptiness assertion reads the input back
    // through the default and fails on nothing: not on an `assemble` that
    // dropped an assignment, and not on one that transposed two of them.
    // `the_seven_urls_are_the_inputs_the_caller_passed` drives distinct texts
    // through instead, and the member-set assertion in
    // `every_recorded_case_replays` is what shows the empty text omits the
    // members from the recording.
    // `agentAppearanceServiceURL` has no constructor argument: 484 empties it
    // and `LLLoginService` 684–685 sets it after the constructor returns, which
    // is P1.13f's and P1.13b's surface. What the constructor leaves is the
    // empty default, and 564–565 then omits the member.
    assert!(sections.agent_appearance_service_url.is_empty());
    // 273 and 272 replace the two defaults on every login, so neither the
    // literal at 456 nor the default home at 439–455 survives into a reply
    // built through the constructor.
    assert_ne!(sections.look_at, DEFAULT_LOOK_AT);
    assert_ne!(
        sections.home,
        fill_out_home_data(None, Vector3::ZERO, Vector3::ZERO)
    );
    // 258's `Message = message;` is a third replacement of that kind and gets
    // no `assert_ne!` here, because the case recordings already carry the
    // answer: every one passes the caller's text and not the default, so an
    // `assemble` that dropped the assignment at 846 leaves
    // `DEFAULT_WELCOME_MESSAGE` in the section and `every_recorded_case_replays`
    // fails on the `message` member. Measured, not argued — dropping the
    // assignment goes red in that one test and no other. The literal itself is
    // anchored in `the_default_texts_are_the_pins`, which is the only reply that
    // carries it.
    // The three random uuids (471–473) are replaced by the arguments (254–256),
    // so none of them is the zero the defaults answer.
    assert_ne!(sections.agent_id, Uuid::nil());
    assert_ne!(sections.session_id, Uuid::nil());
    assert_ne!(sections.secure_session_id, Uuid::nil());
    // `RealID`'s default is the zero uuid (474) and the argument replaces it.
    assert_eq!(
        sections.real_id,
        uuid("00000000-0000-4000-8000-000000000004")
    );
}

/// The seven URL and currency members are the caller's, slot for slot.
///
/// `SetDefaultValues` empties all seven (480–484, 486) and the constructor then
/// assigns the arguments over them, so a reply built through the constructor
/// carries what the caller passed and not the default. Every recording passes
/// the empty text, which is why `ToHashtable`'s five `!= String.Empty`
/// conditions (557–584) omit the members and the recordings' key set carries
/// none of them — that much `every_recorded_case_replays`' member assertion
/// shows, and it shows only that the text is empty. Seven distinct texts through
/// seven slots show the assignment reads the right input: an `assemble` that
/// transposed two of them, or that dropped an assignment and left the default,
/// answers the empty case exactly as the right one does, and answers this one
/// differently.
#[test]
fn the_seven_urls_are_the_inputs_the_caller_passed() {
    let urls = [
        "http://192.0.2.10/maptile",
        "http://192.0.2.11/profile",
        "http://192.0.2.12/openid",
        "http://192.0.2.13/search",
        "http://192.0.2.14/destinations",
        "http://192.0.2.15/avatars",
        "USD",
    ];
    let sections = assemble_case_with(&case_record("bare"), None, urls);
    assert_eq!(sections.map_tile_url, urls[0], "map_tile_url");
    assert_eq!(sections.profile_url, urls[1], "profile_url");
    assert_eq!(sections.open_id_url, urls[2], "open_id_url");
    assert_eq!(sections.search_url, urls[3], "search_url");
    assert_eq!(sections.destinations_url, urls[4], "destinations_url");
    assert_eq!(sections.avatars_url, urls[5], "avatars_url");
    assert_eq!(sections.currency, urls[6], "currency");
}

/// The three scalars every recorded case passes at the very value
/// `SetDefaultValues` leaves: `startLocation` "last" (920) against the input's
/// "last", `classifiedFee` "0" (951) and `maxAgentGroups` 60 (952). `assemble`
/// copies all three from the inputs (847, 855, 856), and no recording can show
/// that it does — drop any one of the three assignments and the section still
/// carries the text the recording carries, so the reply is byte-identical for
/// every recorded input. That was measured rather than argued, and the
/// measurement is of the tip before this test existed: dropping 847, 855 and 856
/// one at a time each then left every test in this file green, which
/// [docs/found/Q36e.md](../../../docs/found/Q36e.md) records, and the same three
/// now die here and nowhere else. Distinct inputs
/// through the same path are the only thing that tells the three apart, and they
/// are what this drives.
#[test]
fn the_three_scalars_are_the_inputs_and_not_the_defaults() {
    let sections = assemble_case_over(
        &case_record("bare"),
        None,
        ["", "", "", "", "", "", ""],
        "home",
        "250",
        12,
    );
    assert_eq!(sections.start_location, "home", "start_location");
    assert_eq!(sections.classified_fee, "250", "classified_fee");
    assert_eq!(sections.max_agent_groups, 12, "max_agent_groups");
}

/// `CapsUtil.GetCapsSeedPath` (CapsUtil.cs 41–45) and the seed every recording
/// carries: the destination's `ServerURI` and the circuit's CAPS path, with the
/// `0000/` the helper appends. The client endpoint the pin's third argument
/// takes (415) is never read.
#[test]
fn the_seed_path_is_the_pins() {
    assert_eq!(
        caps_seed_path("00000000000040008000000000000006"),
        "CAPS/000000000000400080000000000000060000/"
    );
    assert_eq!(caps_seed_path(""), "CAPS/0000/");
    let sections = assemble_case(&case_record("bare"), None);
    assert_eq!(
        fill_out_seed_cap(
            &destination(&case_record("bare")),
            "00000000000040008000000000000006"
        ),
        sections.seed_capability
    );
    let recorded = recorded_members("bare");
    assert_eq!(
        recorded.get("seed_capability"),
        Some(&text(&sections.seed_capability))
    );
    assert_eq!(recorded.get("sim_ip"), Some(&text("192.0.2.20")));
    assert_eq!(recorded.get("sim_port"), Some(&number(9001)));
    // The seed is the same text in the recording that has no endpoint: the
    // endpoint is not what it reads.
    assert_eq!(
        recorded_members("no-endpoint").get("seed_capability"),
        recorded.get("seed_capability")
    );
}

/// `GetLibraryOwner` (849–857) answers `Constants.m_MrOpenSimID` for every
/// library and reads none of the folder it is handed. The library's own owner
/// happens to be the same text, which is why the recording cannot tell the two
/// apart; the constant is what the reply carries.
#[test]
fn the_library_owner_is_the_constant() {
    let owner = get_library_owner();
    assert_eq!(owner.len(), 1);
    // The pin's literal at Constants.cs 84, and not `LIBRARY_OWNER_ID`:
    // `get_library_owner` answers that constant (585), so comparing the two
    // compares the port with itself and the anchoring would live only in the
    // member comparison further down. The recording carries the same text, so
    // this literal is checked twice over — against the pin's source and against
    // the pin's bytes — and a constant that drifted from either goes red here.
    assert_eq!(
        owner[0].agent_id, "11111111-1111-0000-0000-000100bba000",
        "the owner is not Constants.m_MrOpenSimIDString"
    );
    let (_dir, library) = recorded_library();
    // The root the reply hardcodes (350) is the library service's own root
    // constant, and a library that built no root skips the section (347).
    assert_eq!(LIBRARY_ROOT_FOLDER_ID, library.root_id().to_string());
    assert!(library_root(&library).is_some());
    assert!(library_root(&Library::absent()).is_none());
    let recorded = recorded_members("library");
    assert_eq!(
        recorded.get("inventory-lib-owner"),
        Some(&hashes(vec![one_key("agent_id", LIBRARY_OWNER_ID)]))
    );
    assert_eq!(
        recorded.get("inventory-lib-root"),
        Some(&hashes(vec![one_key("folder_id", LIBRARY_ROOT_FOLDER_ID)]))
    );
    // A library service that built no root leaves the root null and the two
    // library lists empty, which is what `library-null-root` records.
    let null_root = recorded_members("library-null-root");
    assert_eq!(null_root.get("inventory-lib-root"), Some(&XmlValue::Nil));
    assert_eq!(null_root.get("inventory-lib-owner"), Some(&hashes(vec![])));
    assert_eq!(null_root.get("inventory-skel-lib"), Some(&hashes(vec![])));
    // And with no library service at all, `bare` carries the same three.
    let bare = recorded_members("bare");
    assert_eq!(bare.get("inventory-lib-root"), Some(&XmlValue::Nil));
    assert_eq!(bare.get("inventory-lib-owner"), Some(&hashes(vec![])));
    assert_eq!(bare.get("inventory-skel-lib"), Some(&hashes(vec![])));
}

/// `FillOutActiveGestures` (359–373) answers the empty list for a null one and
/// one hash per gesture otherwise, in the list's own order.
#[test]
fn the_gestures_are_the_pins() {
    assert!(fill_out_active_gestures(None).is_empty());
    let active = fill_out_active_gestures(gestures(&case_record("gestures")).as_deref());
    assert_eq!(active.len(), 2);
    assert_eq!(active[0].item_id, "00000000-0000-4000-8000-000000000020");
    assert_eq!(active[0].asset_id, "00000000-0000-4000-8000-000000000021");
    assert_eq!(active[1].item_id, "00000000-0000-4000-8000-000000000022");
    assert_eq!(active[1].asset_id, "00000000-0000-4000-8000-000000000023");
    let recorded = recorded_members("gestures");
    assert_eq!(
        recorded.get("gestures").unwrap().clr_type(),
        "System.Collections.ArrayList"
    );
    // A case with no gestures records the empty list, not a nil member.
    assert_eq!(
        recorded_members("bare").get("gestures"),
        Some(&hashes(vec![]))
    );
}

/// `FillOutHomeData` (375–391) takes the home region's two coordinates or falls
/// back to `Util.RegionToWorldLoc(1000)` for both, and spells the six floats
/// through the current culture.
#[test]
fn the_home_handle_is_the_regions_or_the_fallback() {
    let zero = fill_out_home_data(None, Vector3::ZERO, Vector3::ZERO);
    assert!(zero.starts_with("{'region_handle':[r256000,r256000]"));
    let home = fill_out_home_data(
        Some(&HomeRegion {
            region_loc_x: 1000,
            region_loc_y: 1000,
        }),
        Vector3::ZERO,
        Vector3::ZERO,
    );
    assert!(home.starts_with("{'region_handle':[r1000,r1000]"));
    // A negative coordinate is written as the integer it is, not as an address:
    // the handle goes through `int.ToString()` (387–388) and not through the
    // `(uint)` cast the region fields take (409–410).
    let negative = fill_out_home_data(
        Some(&HomeRegion {
            region_loc_x: -1,
            region_loc_y: 0,
        }),
        Vector3::ZERO,
        Vector3::ZERO,
    );
    assert!(negative.starts_with("{'region_handle':[r-1,r0]"));
    // The `home` case's recording carries the region's own handle.
    let recorded = recorded_members("home");
    assert_eq!(
        recorded.get("home"),
        Some(&text(&fill_out_home_data(
            Some(&HomeRegion {
                region_loc_x: 1000,
                region_loc_y: 1000,
            }),
            vector(&case_record("home"), "home_position"),
            vector(&case_record("home"), "home_look_at"),
        )))
    );
}
