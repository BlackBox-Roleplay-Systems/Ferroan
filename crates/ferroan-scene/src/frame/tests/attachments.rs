// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q571b (P2.13b) — the attachments module's frame half: the install through
//! the frame's own door and the gate's disable, the report and the four
//! console commands against [`crate::attachments`]'s oracle fixtures, the
//! two script marks and the position update's mark.
//!
//! The pin's bodies are
//! `Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs`
//! at Pin10 `7dbaf74dd6` — `RegionLoaded` (106–151) with its gate (111–121),
//! `HandleDebugAttachmentsLog` (160–171), `HandleDebugAttachmentsStatus`
//! (173–177), `HandleShowAttachmentsCommand` (179–221),
//! `GetAttachmentsReport` (223–251), `HandleSetAutoGrantAttachPerms`
//! (261–282), `OnScriptStarted` (290–295), `OnScriptStopped` (297–309) and
//! `UpdateAttachmentPosition` (979–986) — and the walking and the name fold
//! they reach are `SceneGraph.cs`'s. Every verdict below is compared against
//! `fixtures/attachments/`, which `tools/attachments-oracle` records by
//! running the pin's own `ConsoleDisplayList.cs`, its Nini and the pinned
//! OpenMetaverse types over the same inputs; the row's divergences are in
//! [docs/found/Q571b.md](../../../../../docs/found/Q571b.md).
//!
//! The two marks' trigger sites are later rows: these drive the frame's
//! `script_started`/`script_stopped` doors, which is the whole of the event
//! at this part.

use super::*;

// --- the attachments module's console half and marks (Q571b) --------------

/// The oracle's escapes reversed: `\n`, `\r`, `\t` and `\\` become a
/// newline, a carriage return, a tab and one backslash. `pub(super)` so the
/// sibling fixture-replay module (`detach.rs`, Q571d) reads the same
/// attachments oracle's escapes the same way rather than carrying a second
/// copy of the reader.
pub(super) fn unescape_oracle_line(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Install the attachments module through the frame's own door: the
/// resolved section and the gate's input, answered with the active state
/// (`Request::AttachmentsConfig`, Q571b).
fn install_attachments_module(
    scene: &mut Scene,
    config: crate::attachments::AttachmentsModuleConfig,
    inventory_access: bool,
) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::AttachmentsConfig {
            config,
            inventory_access,
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

/// One part of the fixture's groups: the uuid the report prints as the
/// Item ID, the name row, the position row's value, and the primitive
/// shape the store admits.
fn fixture_part(uuid: &str, name: &str, pos: [f32; 3]) -> crate::ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::parse_str(uuid).unwrap();
    part.name = name.to_owned();
    part.attached_pos = pos;
    part.shape.pcode = 9;
    part.shape.scale = [1.0, 1.0, 1.0];
    part
}

/// The fixture's four groups in wear order: Ann's Box (two prims, the
/// Temporary branch) and Shirt (the From Item branch), Bob's Hat and
/// Glasses (the point above the enum's range).
fn fixture_groups() -> Vec<crate::ObjectGroup> {
    vec![
        crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![
                fixture_part(
                    "11111111-2222-4333-8444-555555555555",
                    "Box",
                    [1.5, 2.25, 30.0],
                ),
                fixture_part("22222222-3333-4444-8555-666666666666", "", [0.0; 3]),
            ],
        },
        crate::ObjectGroup {
            from_item_id: Uuid::parse_str("dddddddd-eeee-4fff-8aaa-bbbbbbbbbbbb").unwrap(),
            rez_parameter: None,
            parts: vec![fixture_part(
                "66666666-7777-4888-8999-aaaaaaaaaaaa",
                "Shirt",
                [0.0, 0.0, 0.0],
            )],
        },
        crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![fixture_part(
                "bbbbbbbb-cccc-4ddd-8eee-ffffffffffff",
                "Hat",
                [10.0, 20.0, 30.0],
            )],
        },
        crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![fixture_part(
                "99999999-8888-4777-8666-777777777777",
                "Glasses",
                [-10.5, 20.25, -30.75],
            )],
        },
    ]
}

/// The attachments report's scene: the fixture's four groups over the
/// fixture's region name, with the local ids the fixture's output
/// carries — Box's root 101, its member 901 out of the root sequence, and
/// the other roots 102 to 104. The allocator is scripted because the
/// output carries the ids: a substitution in the comparison would hide
/// the wiring the byte-exact check exists to prove (Q571b).
fn report_scene() -> Scene {
    let mut ids = [101u32, 901, 102, 103, 104].into_iter();
    let interest = crate::culling::settings(false, false, 5000.0, 32.0);
    let mut scene = object_scene_with(fixture_groups(), interest, || ids.next().unwrap());
    scene.region_info.sim_name = "Ferroan Test".to_owned();
    scene
}

/// Seat one named viewer presence: the avatar whose name the report
/// reads and the viewer whose look carries it, through the frame's own
/// `Request::Attach` door. The fixture tests' setup is direct; the
/// behavior under test runs through the handlers.
fn seat_named_viewer(scene: &mut Scene, agent: Uuid, first: &str, last: &str) {
    scene.presences.insert(
        agent,
        Avatar::new(agent, pose_at([128.0, 128.0, 25.0]), false, serials()),
    );
    let feed = Arc::new(ViewerFeed::with_objects(
        scene.board.clone(),
        Arc::clone(&scene.objects),
    ));
    let link = ViewerLink {
        feed,
        seeds_sent: Arc::new(AtomicBool::new(true)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            outfit: Default::default(),
            first_name: first.to_owned(),
            last_name: last.to_owned(),
            title: String::new(),
            visual_params: vec![1, 2, 3],
            texture: vec![4, 5],
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    let (reply, done) = pending();
    assert!(answer(
        Request::Attach { agent, link, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let _ = done.blocking_wait().unwrap();
}

/// Seat the fixture's four presences and wear the fixture's four groups:
/// Ann's Box and Shirt, Bob's Hat and Glasses, Cal a child agent with no
/// attachments, Dee a root with none. The agent ids are the fixture's, so
/// the sorted walk lands on the fixture's order.
fn seat_fixture_presences(scene: &mut Scene) -> [Uuid; 4] {
    let ann = Uuid::parse_str("0f0f0000-0000-4000-8000-000000000001").unwrap();
    let bob = Uuid::parse_str("1e1e0000-0000-4000-8000-000000000002").unwrap();
    let cal = Uuid::parse_str("2d2d0000-0000-4000-8000-000000000003").unwrap();
    let dee = Uuid::parse_str("3c3c0000-0000-4000-8000-000000000004").unwrap();
    seat_named_viewer(scene, ann, "Ann", "Admissions");
    seat_named_viewer(scene, bob, "Bob", "Builder");
    seat_named_viewer(scene, cal, "Cal", "Child");
    seat_named_viewer(scene, dee, "Dee", "Nobody");
    // `Inbound::Child` is the flag's writer, as the hop path makes it:
    // the named-child case finds the presence, and the handler's own
    // child check (`AttachmentsModule.cs` 196) refuses the block.
    apply(
        Inbound::Child {
            agent: cal,
            child: true,
        },
        scene,
    );
    // The wear order is the list's insertion order, which the report's
    // rows print in: Ann's Box then Shirt, Bob's Hat then Glasses.
    scene.add_attachment(ann, 101, 4).unwrap();
    scene.add_attachment(ann, 102, 0).unwrap();
    scene.add_attachment(bob, 103, 1).unwrap();
    scene.add_attachment(bob, 104, 200).unwrap();
    [ann, bob, cal, dee]
}

/// Q571b's report, byte for byte: every recorded case the frame's own
/// handler assembles over the fixture's own ids, names, items, points,
/// prims and positions. The comparison is on the recorded `output` text,
/// so a wrong row order, a wrong filter, a dropped block, a mislabeled
/// field or a wrong total fails here. The `uuid` and `vec3` lines prove
/// Ferroan's id and vector text against the pinned types' `ToString`
/// answers, and the two `cdl` lines the table layout against the pin's
/// `ConsoleDisplayList`.
#[test]
fn the_attachments_report_matches_the_report_oracle() {
    let table = include_str!("../../../../../fixtures/attachments/report.txt");
    let mut cases: Vec<(String, String, String)> = Vec::new();
    let mut current: Option<(String, String, String)> = None;
    let mut uuids: Vec<(String, String)> = Vec::new();
    let mut vectors: Vec<(String, String)> = Vec::new();
    let mut tables: Vec<(&str, String)> = Vec::new();
    let mut enum_rows: Vec<(u8, &str)> = Vec::new();
    for line in table.lines() {
        if let Some(id) = line.strip_prefix("case ") {
            if let Some(done) = current.take() {
                cases.push(done);
            }
            current = Some((id.to_owned(), String::new(), String::new()));
        } else if let Some(rest) = line.strip_prefix("cmd ") {
            current.as_mut().expect("cmd inside a case").1 = unescape_oracle_line(rest);
        } else if let Some(rest) = line.strip_prefix("output ") {
            current.as_mut().expect("output inside a case").2 = unescape_oracle_line(rest);
        } else if let Some(rest) = line.strip_prefix("uuid ") {
            let (key, text) = rest.split_once(' ').expect("uuid line");
            uuids.push((key.to_owned(), text.to_owned()));
        } else if let Some(rest) = line.strip_prefix("vec3 ") {
            let (label, text) = rest.split_once(' ').expect("vec3 line");
            vectors.push((label.to_owned(), unescape_oracle_line(text)));
        } else if let Some(rest) = line.strip_prefix("enum ") {
            let (value, name) = rest.split_once(' ').expect("enum line");
            enum_rows.push((value.parse().expect("enum value"), name));
        } else if let Some(rest) = line.strip_prefix("cdl-temporary ") {
            tables.push(("cdl-temporary", unescape_oracle_line(rest)));
        } else if let Some(rest) = line.strip_prefix("cdl-from-item ") {
            tables.push(("cdl-from-item", unescape_oracle_line(rest)));
        }
    }
    if let Some(done) = current.take() {
        cases.push(done);
    }
    assert_eq!(cases.len(), 7, "the fixture lost a report case");
    for required in [
        "all-avatars",
        "named-lower-case",
        "named-bob",
        "named-miss",
        "named-child",
        "usage-one-name",
        "usage-extras-ignored",
    ] {
        assert!(
            cases.iter().any(|(id, _, _)| id == required),
            "the fixture lost {required}"
        );
    }

    // The pinned `UUID.ToString` over the fixture's ids.
    assert_eq!(uuids.len(), 6, "the fixture lost a uuid line");
    for (key, text) in &uuids {
        let parsed = if key == "zero" {
            Uuid::nil()
        } else {
            Uuid::parse_str(key).unwrap()
        };
        assert_eq!(&parsed.to_string(), text, "uuid {key}");
    }

    // The pinned `Vector3.ToString` over the fixture's positions.
    assert_eq!(vectors.len(), 4, "the fixture lost a vec3 line");
    for (label, text) in &vectors {
        let mut parts = label.split(',');
        let pos = [
            parts.next().expect("x").parse::<f32>().unwrap(),
            parts.next().expect("y").parse::<f32>().unwrap(),
            parts.next().expect("z").parse::<f32>().unwrap(),
        ];
        assert!(parts.next().is_none(), "vec3 {label}");
        assert_eq!(
            &crate::attachments::format_vector3(&pos),
            text,
            "vec3 {label}"
        );
    }

    // The pin's `ConsoleDisplayList` over both branches' rows: the
    // Temporary branch at Box's values and the From Item branch at
    // Shirt's, each at the fixture's own indent of 2. The point names
    // are the fixture's own `enum` rows and the vector text its
    // recorded strings, so this comparison is `display_table`'s layout
    // alone — the name table answers for its own test.
    assert_eq!(tables.len(), 2, "the fixture lost a cdl line");
    let enum_name = |value: u8| -> String {
        enum_rows
            .iter()
            .find_map(|(v, name)| (*v == value).then_some(*name))
            .map(str::to_owned)
            .unwrap_or_else(|| panic!("the fixture lost enum {value}"))
    };
    let box_rows: Vec<(&str, String)> = vec![
        ("Attachment Name", "Box".to_owned()),
        ("Local ID", "101".to_owned()),
        ("Item ID", "11111111-2222-4333-8444-555555555555".to_owned()),
        ("Temporary", String::new()),
        ("Attach Point", enum_name(4)),
        ("Prims", "2".to_owned()),
        ("Position", "<1.5, 2.25, 30>\n".to_owned()),
    ];
    let shirt_rows: Vec<(&str, String)> = vec![
        ("Attachment Name", "Shirt".to_owned()),
        ("Local ID", "102".to_owned()),
        ("Item ID", "66666666-7777-4888-8999-aaaaaaaaaaaa".to_owned()),
        (
            "From Item ID",
            "dddddddd-eeee-4fff-8aaa-bbbbbbbbbbbb".to_owned(),
        ),
        ("Attach Point", enum_name(0)),
        ("Prims", "1".to_owned()),
        ("Position", "<0, 0, 0>\n".to_owned()),
    ];
    for (name, recorded) in &tables {
        let rows = match *name {
            "cdl-temporary" => &box_rows,
            _ => &shirt_rows,
        };
        assert_eq!(
            &crate::attachments::display_table(rows, 2),
            recorded,
            "{name}: the table layout"
        );
    }

    // The cases, through the frame's own handler.
    let mut scene = report_scene();
    seat_fixture_presences(&mut scene);
    for (id, cmd, recorded) in &cases {
        let words: Vec<&str> = cmd.split(' ').collect();
        assert_eq!(&words[..2], ["attachments", "show"], "{id}: the words");
        let names: Vec<String> = words[2..].iter().map(|word| word.to_string()).collect();
        let (reply, done) = pending();
        assert!(answer(
            Request::ShowAttachments { names, reply },
            &mut scene,
            None,
            &[],
            0,
            no_physics(),
            None,
        ));
        let output = done.blocking_wait().unwrap();
        assert_eq!(&output, recorded, "{id}: the recorded output");
    }
}

/// A duplicate name resolves to one presence on every run: the named
/// lookup and the all-avatars walk both sort by agent id, where the
/// pin's two paths read one dictionary snapshot and answer in its
/// order (docs/found/Q571b.md). The smaller id wears the fixture's
/// Box and the larger its Shirt, so the named report is the Box's and
/// only the Box's.
#[test]
fn a_duplicate_name_resolves_to_the_walks_first_presence() {
    let mut scene = report_scene();
    let first = Uuid::parse_str("4a4a4a4a-4a4a-4a4a-8a4a-4a4a4a4a4a4a").unwrap();
    let second = Uuid::parse_str("5b5b5b5b-5b5b-4b5b-8b5b-5b5b5b5b5b5b").unwrap();
    seat_named_viewer(&mut scene, first, "Twin", "Trouble");
    seat_named_viewer(&mut scene, second, "Twin", "Trouble");
    scene.add_attachment(first, 101, 4).unwrap();
    scene.add_attachment(second, 102, 0).unwrap();

    let (reply, done) = pending();
    assert!(answer(
        Request::ShowAttachments {
            names: vec!["Twin".to_owned(), "Trouble".to_owned()],
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let output = done.blocking_wait().unwrap();
    assert!(
        output.contains("11111111-2222-4333-8444-555555555555"),
        "the named lookup answers the presence the walk lists first: {output}"
    );
    assert!(
        !output.contains("66666666-7777-4888-8999-aaaaaaaaaaaa"),
        "the larger id's group is no part of the named match: {output}"
    );
}

/// One recorded command case: the words as typed, the outputs the pin
/// sent, and the state the case left.
struct CommandCase {
    id: String,
    cmd: String,
    outputs: Vec<String>,
    level: i32,
    extra: Option<(String, String)>,
}

/// Q571b's other three commands, verdict for verdict: the fixture's
/// cases run in its own order over one session — the debug level and the
/// extra settings carry across cases, as they do at the pin — and each
/// case compares the console output, the level it left and the store it
/// left. The status command's two recorded `Output` calls are the two
/// lines the handler joins with a newline, which the split comparison
/// encodes.
#[test]
fn the_attachments_commands_match_the_commands_oracle() {
    let table = include_str!("../../../../../fixtures/attachments/commands.txt");
    let mut registrations: Vec<String> = Vec::new();
    let mut cases: Vec<CommandCase> = Vec::new();
    let mut current: Option<CommandCase> = None;
    for line in table.lines() {
        if let Some(rest) = line.strip_prefix("register ") {
            registrations.push(rest.to_owned());
        } else if let Some(id) = line.strip_prefix("case ") {
            if let Some(done) = current.take() {
                cases.push(done);
            }
            current = Some(CommandCase {
                id: id.to_owned(),
                cmd: String::new(),
                outputs: Vec::new(),
                level: 0,
                extra: None,
            });
        } else if let Some(case) = current.as_mut() {
            if let Some(rest) = line.strip_prefix("cmd ") {
                case.cmd = unescape_oracle_line(rest);
            } else if let Some(rest) = line.strip_prefix("out ") {
                case.outputs.push(unescape_oracle_line(rest));
            } else if let Some(rest) = line.strip_prefix("level ") {
                case.level = rest.parse().expect("level line");
            } else if line == "extra-absent" {
                case.extra = None;
            } else if let Some(rest) = line.strip_prefix("extra ") {
                let (key, value) = rest.split_once(' ').expect("extra line");
                case.extra = Some((key.to_owned(), unescape_oracle_line(value)));
            }
        }
    }
    if let Some(done) = current.take() {
        cases.push(done);
    }
    assert_eq!(cases.len(), 16, "the fixture lost a command case");
    for required in [
        "status-default",
        "log-one",
        "log-two",
        "log-garbage",
        "log-negative",
        "log-plus",
        "log-zero",
        "log-no-arg",
        "status-extra",
        "set-true",
        "set-false",
        "set-same",
        "set-garbage",
        "set-noval",
        "set-case",
        "set-extra",
    ] {
        assert!(
            cases.iter().any(|case| case.id == required),
            "the fixture lost {required}"
        );
    }
    // The four registrations, each once, carrying the words the dispatch
    // below routes on.
    assert_eq!(registrations.len(), 4, "the fixture lost a registration");
    fn registered_words(line: &str) -> &str {
        line.split_once(" words=").map_or("", |(_, rest)| {
            rest.split_once(" shorthelp=")
                .map_or(rest, |(words, _)| words)
        })
    }
    let mut words: Vec<&str> = registrations
        .iter()
        .map(|line| registered_words(line))
        .collect();
    words.sort_unstable();
    assert_eq!(
        words,
        [
            "attachments show",
            "debug attachments log",
            "debug attachments status",
            "set auto_grant_attach_perms",
        ],
        "the fixture's registrations"
    );

    let mut scene = report_scene();
    seat_fixture_presences(&mut scene);
    let installed = install_attachments_module(
        &mut scene,
        crate::attachments::AttachmentsModuleConfig::default(),
        true,
    );
    assert!(installed, "the fixture's session runs on a live module");

    for case in &cases {
        let cmd: Vec<&str> = case.cmd.split(' ').collect();
        let output = match cmd[..] {
            ["debug", "attachments", "log", ..] => {
                let args: Vec<String> = cmd[3..].iter().map(|word| word.to_string()).collect();
                let (reply, done) = pending();
                assert!(answer(
                    Request::DebugAttachmentsLog { args, reply },
                    &mut scene,
                    None,
                    &[],
                    0,
                    no_physics(),
                    None,
                ));
                done.blocking_wait().unwrap()
            }
            ["debug", "attachments", "status", ..] => {
                let (reply, done) = pending();
                assert!(answer(
                    Request::DebugAttachmentsStatus { reply },
                    &mut scene,
                    None,
                    &[],
                    0,
                    no_physics(),
                    None,
                ));
                done.blocking_wait().unwrap()
            }
            ["set", "auto_grant_attach_perms", ..] => {
                let args: Vec<String> = cmd[2..].iter().map(|word| word.to_string()).collect();
                let (reply, done) = pending();
                assert!(answer(
                    Request::SetAutoGrantAttachPerms { args, reply },
                    &mut scene,
                    None,
                    &[],
                    0,
                    no_physics(),
                    None,
                ));
                done.blocking_wait().unwrap()
            }
            _ => panic!("{}: the command tree routes no handler", case.id),
        };
        assert_eq!(
            output.split('\n').collect::<Vec<_>>(),
            case.outputs.iter().map(String::as_str).collect::<Vec<_>>(),
            "{}: the recorded outputs",
            case.id
        );
        assert_eq!(
            scene.attachments.debug_level(),
            case.level,
            "{}: the level the command left",
            case.id
        );
        match &case.extra {
            None => assert_eq!(
                scene.extra_setting(crate::attachments::AUTO_GRANT_KEY),
                "",
                "{}: the store",
                case.id
            ),
            Some((key, value)) => assert_eq!(
                scene.extra_setting(key),
                value.as_str(),
                "{}: the store",
                case.id
            ),
        }
    }
}

/// Q571b through the real path: the resolved section and the gate's input
/// install on the frame thread before logins (`main.rs` calls
/// `set_attachments_config` once at startup), and the answer — the
/// module's active state — comes back through that thread for the console
/// registrations and the gate's warning. A closed gate or a disabled
/// section answers false; the open gate activates, and the commands answer
/// through the real doors.
#[test]
fn the_frame_thread_installs_the_module_and_the_gate_disables_it() {
    let frame = TerrainFrame::start_without_map().unwrap();
    // The closed gate: the section says on, the inventory-access verdict
    // says no module — `RegionLoaded`'s gate (111–121) clears both halves
    // and the region logs `GATE_WARNING` for this answer.
    assert!(
        !frame
            .set_attachments_config(
                crate::attachments::AttachmentsModuleConfig::default(),
                false,
            )
            .unwrap()
            .blocking_wait()
            .unwrap()
    );
    assert!(!frame.attachments_active().unwrap().blocking_wait().unwrap());
    // A disabled section stays disabled whatever the gate says, as the
    // property the else branch and `Enabled = false` set.
    assert!(
        !frame
            .set_attachments_config(
                crate::attachments::AttachmentsModuleConfig {
                    enabled: false,
                    wear_replaces_all: true,
                },
                true,
            )
            .unwrap()
            .blocking_wait()
            .unwrap()
    );
    // The open gate: active, and the commands answer through the frame's
    // own doors. The bare frame's region name is empty, so the outputs
    // carry the empty name the pin's `m_scene.Name` would for a scene
    // whose region info names none.
    assert!(
        frame
            .set_attachments_config(crate::attachments::AttachmentsModuleConfig::default(), true,)
            .unwrap()
            .blocking_wait()
            .unwrap()
    );
    assert!(frame.attachments_active().unwrap().blocking_wait().unwrap());
    let out = frame
        .debug_attachments_status()
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(out, "Settings for \nDebug logging level: 0", "the status");
    let out = frame
        .debug_attachments_log(vec!["1".to_owned()])
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(out, "Set attachments debug level to 1 in ", "the log");
    let out = frame
        .debug_attachments_log(vec!["garbage".to_owned()])
        .unwrap()
        .blocking_wait()
        .unwrap();
    // The fixture's own recorded refusal text (commands.txt), not the
    // constant the handler answers it with.
    assert_eq!(out, "Usage: debug attachments log [0|1]", "the refusal");
    let out = frame
        .debug_attachments_status()
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(
        out, "Settings for \nDebug logging level: 1",
        "the refusal left the level"
    );
    let out = frame
        .set_auto_grant_attach_perms(vec!["true".to_owned()])
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(out, "auto_grant_attach_perms set to true", "the store");
    let out = frame
        .set_auto_grant_attach_perms(vec!["TRUE".to_owned()])
        .unwrap()
        .blocking_wait()
        .unwrap();
    // The fixture's recorded refusal text, as the log refusal above.
    assert_eq!(out, "Command parameter error", "the case");
    let out = frame
        .show_attachments(vec![])
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(
        out, "--- All attachments for region \n",
        "the empty region's walk"
    );
}

/// `RemoveRegion` (95–104) and `Close` (153–158): both answer the pin's
/// own `Enabled` guard, undo the registration, and leave the property
/// as the pin leaves it — the two methods never touch it. The gate's
/// dark module keeps both halves false through the shells, and the wear
/// option survives them.
#[test]
fn the_lifecycle_shells_undo_the_registration_and_keep_enabled() {
    let mut scene = report_scene();
    let config = crate::attachments::AttachmentsModuleConfig::default();

    assert!(install_attachments_module(&mut scene, config.clone(), true));
    assert!(scene.attachments.registered());
    assert!(scene.attachments.enabled());
    scene.attachments.remove_region();
    assert!(!scene.attachments.registered(), "RemoveRegion unregisters");
    assert!(
        scene.attachments.enabled(),
        "the property stays as the pin leaves it"
    );

    assert!(install_attachments_module(&mut scene, config, true));
    scene.attachments.close();
    assert!(!scene.attachments.registered(), "Close removes the region");
    assert!(scene.attachments.enabled());

    let dark = crate::attachments::AttachmentsModuleConfig {
        enabled: false,
        wear_replaces_all: true,
    };
    assert!(!install_attachments_module(&mut scene, dark, true));
    assert!(!scene.attachments.registered());
    assert!(!scene.attachments.enabled());
    scene.attachments.remove_region();
    scene.attachments.close();
    assert!(
        !scene.attachments.registered(),
        "the dark module stays dark"
    );
    assert!(!scene.attachments.enabled());
    assert!(
        scene.attachments.wear_replaces_all(),
        "the wear option is no part of the lifecycle"
    );
}

/// `OnScriptStarted` (290–295): the worn group's mark and nothing else —
/// a member's id resolves to its root, and an unworn group, an unknown id
/// or an unregistered module all leave the stamp alone, as the pin's null
/// and `IsAttachment` checks do.
#[test]
fn a_script_start_marks_a_worn_group_and_nothing_else() {
    let (mut scene, agent) = attachment_scene(vec![cube_pair(1, 9), cube_group(2, 9)]);
    let worn_root = scene.objects.groups[0].parts[0].local_id;
    let member = scene.objects.groups[0].parts[1].local_id;
    let plain_root = scene.objects.groups[1].parts[0].local_id;
    scene.add_attachment(agent, worn_root, 4).unwrap();
    install_attachments_module(
        &mut scene,
        crate::attachments::AttachmentsModuleConfig::default(),
        true,
    );

    let before = scene.objects.changed_ticks_for_test(worn_root);
    apply(
        Inbound::ScriptStarted {
            local_id: worn_root,
            item_id: Uuid::nil(),
        },
        &mut scene,
    );
    assert!(
        scene.objects.changed_ticks_for_test(worn_root) > before,
        "the worn group marks"
    );
    // A member of the worn group resolves to the root, the only part the
    // C# group carries the mark on.
    let before = scene.objects.changed_ticks_for_test(worn_root);
    apply(
        Inbound::ScriptStarted {
            local_id: member,
            item_id: Uuid::nil(),
        },
        &mut scene,
    );
    assert!(
        scene.objects.changed_ticks_for_test(worn_root) > before,
        "the member's start marks its root"
    );

    let before = scene.objects.changed_ticks_for_test(plain_root);
    apply(
        Inbound::ScriptStarted {
            local_id: plain_root,
            item_id: Uuid::nil(),
        },
        &mut scene,
    );
    assert_eq!(
        scene.objects.changed_ticks_for_test(plain_root),
        before,
        "an unworn group does not"
    );
    apply(
        Inbound::ScriptStarted {
            local_id: 9999,
            item_id: Uuid::nil(),
        },
        &mut scene,
    );

    // The gate closed: the events are unsubscribed, so nothing marks.
    install_attachments_module(
        &mut scene,
        crate::attachments::AttachmentsModuleConfig::default(),
        false,
    );
    let before = scene.objects.changed_ticks_for_test(worn_root);
    apply(
        Inbound::ScriptStarted {
            local_id: worn_root,
            item_id: Uuid::nil(),
        },
        &mut scene,
    );
    assert_eq!(
        scene.objects.changed_ticks_for_test(worn_root),
        before,
        "the unregistered module marks nothing"
    );
}

/// `OnScriptStopped` (297–309): the same mark behind the wearer's presence
/// and its client's active flag. An open circuit marks; a closed one does
/// not; a wearer the scene no longer holds answers the pin's null-presence
/// case and marks nothing; an NPC's client is always active
/// (`NPCAvatar.cs` 602).
#[test]
fn a_script_stop_marks_behind_the_active_client_check() {
    let (mut scene, agent) = attachment_scene(vec![cube_group(1, 9)]);
    let worn_root = scene.objects.groups[0].parts[0].local_id;
    install_attachments_module(
        &mut scene,
        crate::attachments::AttachmentsModuleConfig::default(),
        true,
    );

    // The viewer wearer with its circuit open.
    seat_named_viewer(&mut scene, agent, "Ann", "Admissions");
    scene.add_attachment(agent, worn_root, 4).unwrap();
    let before = scene.objects.changed_ticks_for_test(worn_root);
    apply(
        Inbound::ScriptStopped {
            local_id: worn_root,
            item_id: Uuid::nil(),
        },
        &mut scene,
    );
    assert!(
        scene.objects.changed_ticks_for_test(worn_root) > before,
        "an active wearer marks"
    );

    // The circuit closed.
    scene
        .viewers
        .get_mut(&agent)
        .expect("the viewer")
        .link
        .circuit_open
        .store(false, Ordering::Relaxed);
    let before = scene.objects.changed_ticks_for_test(worn_root);
    apply(
        Inbound::ScriptStopped {
            local_id: worn_root,
            item_id: Uuid::nil(),
        },
        &mut scene,
    );
    assert_eq!(
        scene.objects.changed_ticks_for_test(worn_root),
        before,
        "a closed circuit marks nothing"
    );

    // The wearer gone: the registry still carries the group, and no
    // presence wears it.
    scene.presences.remove(&agent);
    scene.viewers.remove(&agent);
    let before = scene.objects.changed_ticks_for_test(worn_root);
    apply(
        Inbound::ScriptStopped {
            local_id: worn_root,
            item_id: Uuid::nil(),
        },
        &mut scene,
    );
    assert_eq!(
        scene.objects.changed_ticks_for_test(worn_root),
        before,
        "a wearer the scene does not hold marks nothing"
    );

    // An NPC wearer: always active, whatever any circuit says.
    let npc_agent = Uuid::from_u128(88);
    let mut avatar = Avatar::new(npc_agent, pose_at([130.0, 130.0, 25.0]), false, serials());
    avatar.npc = Some(NpcSeat {
        look: look_of("Quest"),
        local_id: 77,
    });
    scene.presences.insert(npc_agent, avatar);
    scene.add_attachment(npc_agent, worn_root, 4).unwrap();
    let before = scene.objects.changed_ticks_for_test(worn_root);
    apply(
        Inbound::ScriptStopped {
            local_id: worn_root,
            item_id: Uuid::nil(),
        },
        &mut scene,
    );
    assert!(
        scene.objects.changed_ticks_for_test(worn_root) > before,
        "an NPC wearer marks"
    );

    // The gate closed: nothing marks, worn or not.
    install_attachments_module(
        &mut scene,
        crate::attachments::AttachmentsModuleConfig::default(),
        false,
    );
    let before = scene.objects.changed_ticks_for_test(worn_root);
    apply(
        Inbound::ScriptStopped {
            local_id: worn_root,
            item_id: Uuid::nil(),
        },
        &mut scene,
    );
    assert_eq!(
        scene.objects.changed_ticks_for_test(worn_root),
        before,
        "the unregistered module marks nothing"
    );
}

/// `UpdateAttachmentPosition` (979–986): the mark while enabled and
/// nothing while the gate closed. The position write needs the live part
/// — `UpdateGroupPosition`'s attachment branch sets the root's
/// `AttachedPos` (5861–5863) — and an admitted root has no
/// attached-position overlay at this part, attachments being runtime
/// rezzes, so the write answers false there and the mark is the shell's
/// whole observable half. No caller exists at the pin; the tests are the
/// only ones that reach it until P2.13c/d/e land the handlers.
#[test]
fn update_attachment_position_marks_while_enabled() {
    let (mut scene, agent) = attachment_scene(vec![cube_group(1, 9)]);
    let root = scene.objects.groups[0].parts[0].local_id;
    scene.add_attachment(agent, root, 4).unwrap();
    install_attachments_module(
        &mut scene,
        crate::attachments::AttachmentsModuleConfig::default(),
        true,
    );

    let before = scene.objects.changed_ticks_for_test(root);
    scene.update_attachment_position(root, [1.0, 2.0, 3.0]);
    assert!(
        scene.objects.changed_ticks_for_test(root) > before,
        "the mark lands"
    );
    // The admitted root has no live part to write.
    assert!(!scene.objects.set_attached_pos(root, [9.0, 9.0, 9.0]));

    install_attachments_module(
        &mut scene,
        crate::attachments::AttachmentsModuleConfig::default(),
        false,
    );
    let before = scene.objects.changed_ticks_for_test(root);
    scene.update_attachment_position(root, [4.0, 5.0, 6.0]);
    assert_eq!(
        scene.objects.changed_ticks_for_test(root),
        before,
        "the disabled module writes nothing"
    );
}

/// `set_attached_pos`'s write arm (Q571b), the half the test above cannot
/// reach: against a live part the root's `AttachedPos` takes the write and the
/// call answers true. A rez places the part and the runtime layer holds it, as
/// Q71 does, and `AttachedPos` has no store column (`objects.rs` 244), so the
/// admitted snapshot keeps its zero and the live part is the only place an
/// offset can exist. The frame's own door carries the same write —
/// `update_attachment_position` (979–986) is `UpdateGroupPosition`'s
/// attachment branch (SceneObjectGroup.cs 5861–5863) — so a mutation names the
/// line it breaks: the store's write dropped reddens the read-back, a flipped
/// answer reddens the `assert!`, and the frame's call dropped reddens the last.
#[test]
fn the_position_write_lands_on_the_live_part() {
    let (mut scene, agent) = attachment_scene(vec![cube_group(1, 9)]);
    let root = scene.objects.groups[0].parts[0].local_id;
    scene.add_attachment(agent, root, 4).unwrap();

    let view = scene.objects.view(root).expect("view");
    let part = view.part.as_ref().clone();
    let linkset = LinksetPermissions::from_parts(&part, &[]);
    let update = StoredPrimUpdate::from_rez(&part, &linkset, root, false);
    let flags = crate::stored_scene::rezzed_update_flags(&part);
    scene.objects.insert_runtime(part, update, flags, false);

    let attached = |scene: &Scene| scene.objects.view(root).expect("view").part.attached_pos;
    assert_eq!(
        attached(&scene),
        [0.0; 3],
        "the rezzed part starts with no offset, so the read-back is not vacuous"
    );
    assert!(scene.objects.set_attached_pos(root, [1.0, 2.0, 3.0]));
    assert_eq!(attached(&scene), [1.0, 2.0, 3.0]);

    install_attachments_module(
        &mut scene,
        crate::attachments::AttachmentsModuleConfig::default(),
        true,
    );
    scene.update_attachment_position(root, [4.0, 5.0, 6.0]);
    assert_eq!(
        attached(&scene),
        [4.0, 5.0, 6.0],
        "the frame's door writes it"
    );
}
