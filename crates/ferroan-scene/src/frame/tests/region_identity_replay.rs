// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q459's region identity and flags recording against the pin:
//! `fixtures/script-oracle/region-identity.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin,
//! replayed here on the Ferroan frame through the region-start path — the
//! entry the production region start runs and the entry the bridge's part
//! owner serves (D39: the frame owns the scene state, and the script thread
//! blocks for the answer while this frame thread answers its own request
//! loop).
//!
//! The seven bindings are `llGetRegionName`, `llGetRegionCorner`,
//! `llGetSimulatorHostname`, `llGetRegionAgentCount`, `llGetRegionFlags`,
//! `llScriptDanger` and `llGetSimStats` (ids 45900 to 45906).
//!
//! The recording carries the state every answer turns on beside the answers:
//! the harness region's name, grid position and host name, the six
//! `RegionSettings` booleans of each `flags-*` section, the parcel bands and
//! the calling part's own owner and group of each `danger*` section, and the
//! agent the `agents` section seats. The replay installs exactly that state —
//! read out of the recording, not typed here — and compares every case's say
//! byte for byte, so a band placed a metre differently, a settings bit ORed at
//! the wrong position, an index off by one or a bound taken against the wrong
//! length all fail by name.
//!
//! `llGetSimStats` is the one answer whose array the pin builds itself. The
//! harness scene is never active, so the reporter's three-second timer returns
//! at once and `lastReportedSimStats` keeps the forty-one zeros it starts at;
//! `simstats` records that untouched array and `simstats-reported` records one
//! installed by reflection over the same field, forty-one distinct values, so
//! the engine's lookup and its bound are both read rather than assumed. The
//! replay installs the second through the frame's own test entry, which writes
//! the field the publish closure writes on every beat.
//!
//! The rule the recording cannot carry is tested beside the replay: `llScriptDanger`
//! is the only one of the seven that reads the calling part, so a scene call
//! whose owner names no live part answers the refusal there while the other
//! six still answer the region.
//!
//! `region-identity.lsl`, `region-identity-danger.lsl` and
//! `region-identity-simstats.lsl` are the three scripts the recording is of,
//! each with its `-cases.txt` name and expression list; the recording's own
//! `script` line ties each section to one of the three, and
//! `region-identity.sha256` covers the recording.

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const REGION_IDENTITY_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const REGION_IDENTITY_WAIT: Duration = Duration::from_secs(60);

/// The replay's part and the item its script runs in. The pin's part is the
/// oracle's own prim, `Program.cs`'s `Source` item under `Owner`.
const RID_PART: u128 = 0x4590_0001;
const RID_ITEM: u128 = 0x4590_0011;

/// The part's owner and the group its `danger-group` section gives it
/// (`RegionIdentity.cs`'s `Owner` and `HostGroup`).
const RID_OWNER: u128 = 0x2222;
const RID_HOST_GROUP: u128 = 0x4591;

/// The parcel owner that is nobody's, the group no parcel carries but the
/// part's is not, and the agent the `agents` section seats.
const RID_OTHER: u128 = 0x4593;
const RID_OTHER_GROUP: u128 = 0x4592;
const RID_AGENT: u128 = 0x4594;

/// The six `RegionSettings` booleans in the order the recording's
/// `region-settings` line names them, which is the pin's `REGION_FLAG_*`
/// order (`LSLSystemAPI.cs` 1867-1881).
const SETTING_NAMES: [&str; 6] = [
    "allow-damage",
    "block-fly",
    "restrict-pushing",
    "disable-collisions",
    "disable-physics",
    "sandbox",
];

/// The harness region's own values, as `SceneHelpers.SetupScene()` leaves them
/// (`SceneHelpers.cs` 112-115 and 145-151, `RegionInfo.cs` 197-206): the name,
/// the grid position and the external host name. Every section's `region-info`
/// line is compared against these, so a pin whose harness drifts fails here
/// rather than answering a region the replay never installed.
const HARNESS_REGION_NAME: &str = "Unit test region";
const HARNESS_LOCATION: [u32; 2] = [1000, 1000];
const HARNESS_HOSTNAME: &str = "127.0.0.1";

/// `llGetRegionCorner` on the harness region: `RegionLocX * Constants.RegionSize`
/// and the same on Y, 0 on Z (`LSLSystemAPI.cs` 1854-1861).
const HARNESS_CORNER: [f32; 3] = [256_000.0, 256_000.0, 0.0];

/// The section the parse is filling: every line but `pin`, `constant` and the
/// four header lines belongs to the section above it, and a line before any
/// section fails the test.
fn current_section(sections: &mut [RegionIdentitySection]) -> &mut RegionIdentitySection {
    sections
        .last_mut()
        .expect("a region-identity.txt line before any section")
}

/// One section of a parsed recording, by name.
fn section_named<'a>(
    sections: &'a [RegionIdentitySection],
    name: &str,
) -> &'a RegionIdentitySection {
    sections
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"))
}

/// One recorded section: its name, the hash of the script that ran in it, the
/// region state the recording echoed, and its said bytes in case order.
struct RegionIdentitySection {
    name: String,
    engine: String,
    script: String,
    location: Option<[u32; 2]>,
    hostname: Option<String>,
    region_name: Option<String>,
    active: Option<bool>,
    settings: Option<Vec<(String, bool)>>,
    part_owner: Option<Uuid>,
    part_group: Option<Uuid>,
    parcels: Vec<RecordedParcel>,
    presence: Option<Uuid>,
    says: Vec<Vec<u8>>,
    queue: Option<usize>,
}

/// One `parcel` line: a band of integer metres and the land data the pin's
/// body read on it.
#[derive(Debug, PartialEq)]
struct RecordedParcel {
    min_x: i32,
    max_x: i32,
    flags: u32,
    owner: Uuid,
    group: Uuid,
    name: String,
}

/// One of the recording's three scripts and its case list.
struct IdentityScript {
    source: &'static str,
    cases: Vec<(String, String)>,
    hash: String,
}

/// The recording, its digest and its six input files, every tie checked: the
/// digest over the recording, the pin, the engine, the script hash per section
/// against the three sources, the harness region's own values against the
/// constants above, and the shape — thirteen sections in the order the oracle
/// runs them, one said line per case per section, an empty queue.
struct RegionIdentityRecording {
    scripts: Vec<IdentityScript>,
    sections: Vec<RegionIdentitySection>,
}

impl RegionIdentityRecording {
    fn section(&self, name: &str) -> &RegionIdentitySection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }

    fn script(&self, hash: &str) -> &IdentityScript {
        self.scripts
            .iter()
            .find(|script| script.hash == hash)
            .unwrap_or_else(|| panic!("a section ran a script the recording does not hold"))
    }

    /// Every section whose name starts with `prefix`, in recording order.
    fn sections_starting_with(&self, prefix: &str) -> Vec<&RegionIdentitySection> {
        self.sections
            .iter()
            .filter(|section| section.name.starts_with(prefix))
            .collect()
    }
}

fn region_identity_recording() -> RegionIdentityRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/region-identity.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/region-identity.sha256");
    assert_eq!(
        region_identity_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut scripts = Vec::new();
    for (source, cases_text, cases_file) in [
        (
            include_str!("../../../../../fixtures/script-oracle/region-identity.lsl"),
            include_str!("../../../../../fixtures/script-oracle/region-identity-cases.txt"),
            "region-identity-cases.txt",
        ),
        (
            include_str!("../../../../../fixtures/script-oracle/region-identity-danger.lsl"),
            include_str!("../../../../../fixtures/script-oracle/region-identity-danger-cases.txt"),
            "region-identity-danger-cases.txt",
        ),
        (
            include_str!("../../../../../fixtures/script-oracle/region-identity-simstats.lsl"),
            include_str!(
                "../../../../../fixtures/script-oracle/region-identity-simstats-cases.txt"
            ),
            "region-identity-simstats-cases.txt",
        ),
    ] {
        let cases: Vec<(String, String)> = cases_text
            .lines()
            .map(|line| {
                let (name, expr) = line
                    .split_once('\t')
                    .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
                (name.to_owned(), expr.to_owned())
            })
            .collect();
        assert!(!cases.is_empty(), "{cases_file} lists no cases");
        scripts.push(IdentityScript {
            source,
            cases,
            hash: region_identity_sha256(source.as_bytes()),
        });
    }

    let mut sections: Vec<RegionIdentitySection> = Vec::new();
    let mut region_size: Option<String> = None;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(REGION_IDENTITY_PIN),
                    "region-identity.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("constant") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a constant line has no name"));
                let value = words
                    .next()
                    .unwrap_or_else(|| panic!("a constant {name} has no value"))
                    .to_owned();
                assert!(words.next().is_none(), "a {name} constant has extra words");
                if name == "region-size" {
                    // `Constants.RegionSize`, the number `llGetRegionCorner`
                    // multiplies the region loc by. The frame's own region size
                    // is the same 256 the corner answer turns on.
                    region_size = Some(value);
                }
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"))
                    .to_owned();
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(RegionIdentitySection {
                    name,
                    engine: String::new(),
                    script: String::new(),
                    location: None,
                    hostname: None,
                    region_name: None,
                    active: None,
                    settings: None,
                    part_owner: None,
                    part_group: None,
                    parcels: Vec::new(),
                    presence: None,
                    says: Vec::new(),
                    queue: None,
                });
            }
            Some("engine") => {
                current_section(&mut sections).engine = words
                    .next()
                    .unwrap_or_else(|| panic!("an engine line has no name"))
                    .to_owned();
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                current_section(&mut sections).script = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"))
                    .to_owned();
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("region-info") => {
                // `<locX> <locY> <hostname> <name>`, the name last because the
                // harness's own name holds a space.
                let section = current_section(&mut sections);
                let loc_x: u32 = words
                    .next()
                    .expect("a region-info line has no locX")
                    .parse()
                    .expect("the region locX is a number");
                let loc_y: u32 = words
                    .next()
                    .expect("a region-info line has no locY")
                    .parse()
                    .expect("the region locY is a number");
                let hostname = words
                    .next()
                    .expect("a region-info line has no hostname")
                    .to_owned();
                let name: String = words.by_ref().collect::<Vec<_>>().join(" ");
                assert!(!name.is_empty(), "a region-info line has no region name");
                section.location = Some([loc_x, loc_y]);
                section.hostname = Some(hostname);
                section.region_name = Some(name);
            }
            Some("active") => {
                let value = words
                    .next()
                    .unwrap_or_else(|| panic!("an active line has no value"));
                assert!(words.next().is_none(), "an active line has extra words");
                current_section(&mut sections).active = Some(match value {
                    "true" => true,
                    "false" => false,
                    other => panic!("an active line holds {other}"),
                });
            }
            Some("region-settings") => {
                let mut settings = Vec::new();
                while let (Some(value), Some(name)) = (words.next(), words.next()) {
                    let flag = match value {
                        "true" => true,
                        "false" => false,
                        other => panic!("a region-settings value is {other}"),
                    };
                    settings.push((name.to_owned(), flag));
                }
                assert!(
                    words.next().is_none(),
                    "a region-settings line has extra words"
                );
                let names: Vec<&str> = settings.iter().map(|(name, _)| name.as_str()).collect();
                assert_eq!(
                    names, SETTING_NAMES,
                    "a region-settings line does not name the six settings in the pin's order"
                );
                current_section(&mut sections).settings = Some(settings);
            }
            Some("part-owner") => {
                current_section(&mut sections).part_owner = Some(parse_uuid(
                    words.next().expect("a part-owner line has no uuid"),
                ));
                assert!(words.next().is_none(), "a part-owner line has extra words");
            }
            Some("part-group") => {
                current_section(&mut sections).part_group = Some(parse_uuid(
                    words.next().expect("a part-group line has no uuid"),
                ));
                assert!(words.next().is_none(), "a part-group line has extra words");
            }
            Some("presence") => {
                current_section(&mut sections).presence = Some(parse_uuid(
                    words.next().expect("a presence line has no uuid"),
                ));
                assert!(words.next().is_none(), "a presence line has extra words");
            }
            Some("parcel") => {
                let section = current_section(&mut sections);
                let fields: Vec<&str> = words.by_ref().collect();
                assert_eq!(
                    fields.len(),
                    6,
                    "a parcel line carries {} fields, not six",
                    fields.len()
                );
                let number = |text: &str, what: &str| -> i64 {
                    text.parse()
                        .unwrap_or_else(|error| panic!("a parcel {what} is not a number: {error}"))
                };
                let min_x = number(fields[0], "minX");
                let max_x = number(fields[1], "maxX");
                let flags = number(fields[2], "flags");
                let owner = parse_uuid(fields[3]);
                let group = parse_uuid(fields[4]);
                let name = fields[5].to_owned();
                assert!(
                    min_x >= 0 && max_x > min_x && max_x <= 256,
                    "a parcel band [{min_x}, {max_x}) is outside the region"
                );
                assert!(flags >= 0, "a parcel flag word is negative: {flags}");
                section.parcels.push(RecordedParcel {
                    min_x: i32::try_from(min_x).expect("the band bound is inside the region"),
                    max_x: i32::try_from(max_x).expect("the band bound is inside the region"),
                    flags: u32::try_from(flags).expect("the flag word is not negative"),
                    owner,
                    group,
                    name,
                });
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                current_section(&mut sections).says.push(bytes);
            }
            Some("queue") => {
                let count: usize = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                current_section(&mut sections).queue = Some(count);
            }
            other => panic!("region-identity.txt holds an unknown line: {other:?}"),
        }
    }

    // The shape the oracle's own run produced.
    assert_eq!(
        region_size.as_deref(),
        Some("256"),
        "the recording does not carry the pin's `Constants.RegionSize`"
    );
    // The thirteen sections, in the order `RegionIdentity.RunRegionIdentity`
    // runs them. Asserted by name rather than counted so a section the
    // recording drops or renames is named here, instead of surfacing later as
    // a `section_named` panic in whichever test asked for it.
    let names: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "identity",
            "agents",
            "flags-damage",
            "flags-fly",
            "flags-push",
            "flags-collisions",
            "flags-physics",
            "flags-sandbox",
            "flags-all",
            "danger",
            "danger-group",
            "simstats",
            "simstats-reported",
        ],
        "the recording is not the shape the oracle runs"
    );
    for section in &sections {
        assert_eq!(section.engine, "InWorldz.Phlox", "{}", section.name);
        assert!(
            scripts.iter().any(|script| script.hash == section.script),
            "the {} section ran a script the recording does not hold",
            section.name
        );
        assert!(section.location.is_some(), "{}", section.name);
        assert!(section.active.is_some(), "{}", section.name);
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section left events in the queue",
            section.name
        );
        let cases = scripts
            .iter()
            .find(|script| script.hash == section.script)
            .expect("the script above is held")
            .cases
            .len();
        assert_eq!(
            section.says.len(),
            cases,
            "the {} section said {} lines, its script lists {} cases",
            section.name,
            section.says.len(),
            cases
        );
    }
    // The fixture's own ids, which the recording echoes. The replay installs
    // the state from the recording rather than from these, so a tie here is
    // what keeps the two from drifting: a recording whose part, parcels or
    // seated agent carried an id the fixture never gave would install a state
    // the pin never saw, and the answers below would compare against it.
    let danger = section_named(&sections, "danger");
    let group = section_named(&sections, "danger-group");
    assert_eq!(
        danger.part_owner,
        Some(Uuid::from_u128(RID_OWNER)),
        "the danger section's calling part is not the fixture's own"
    );
    assert_eq!(
        danger.part_group,
        Some(Uuid::nil()),
        "the danger section's part carries a group"
    );
    assert_eq!(
        group.part_owner,
        Some(Uuid::from_u128(RID_OWNER)),
        "the danger-group section's part is not the fixture's own"
    );
    assert_eq!(
        group.part_group,
        Some(Uuid::from_u128(RID_HOST_GROUP)),
        "the danger-group section's part does not carry the fixture's group"
    );
    assert_eq!(
        danger.parcels.len(),
        group.parcels.len(),
        "the two danger sections serve different bands"
    );
    for (a, b) in danger.parcels.iter().zip(&group.parcels) {
        assert_eq!(a, b, "the two danger sections serve different bands");
    }
    let owners: Vec<Uuid> = danger.parcels.iter().map(|parcel| parcel.owner).collect();
    let groups: Vec<Uuid> = danger.parcels.iter().map(|parcel| parcel.group).collect();
    assert!(
        owners.contains(&Uuid::from_u128(RID_OTHER)),
        "no band is owned by the fixture's `Other`"
    );
    assert!(
        groups.contains(&Uuid::from_u128(RID_HOST_GROUP))
            && groups.contains(&Uuid::from_u128(RID_OTHER_GROUP)),
        "the bands do not carry both of the fixture's groups"
    );
    assert_eq!(
        section_named(&sections, "agents").presence,
        Some(Uuid::from_u128(RID_AGENT)),
        "the agents section does not seat the fixture's agent"
    );

    let names: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names,
        vec![
            "identity",
            "agents",
            "flags-damage",
            "flags-fly",
            "flags-push",
            "flags-collisions",
            "flags-physics",
            "flags-sandbox",
            "flags-all",
            "danger",
            "danger-group",
            "simstats",
            "simstats-reported",
        ],
        "the recording's sections are not the ones the oracle runs"
    );

    RegionIdentityRecording { scripts, sections }
}

/// One stored part for the replay: a blank part with the given uuid, owner and
/// group, holding one running LSL item when it names one. The pin's part is
/// the oracle's own prim, `SceneObjectPart(Owner, ...)` with `UUID = Source`
/// (`Program.cs` 322-330).
fn identity_part(uuid: Uuid, owner: Uuid, group: Uuid, item: Option<u128>) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.owner_id = owner;
    part.group_id = group;
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// A frame holding the state one recorded section names, installed the way the
/// production region start installs it: the region info model, the region's
/// grid location and the simulator host name, then the parcels and the seated
/// agent the section records.
fn section_frame(
    section: &RegionIdentitySection,
    reported: Option<[f32; ferroan_scripting::VIEWER_STAT_IDS.len()]>,
) -> TerrainFrame {
    let region_name = section
        .region_name
        .as_deref()
        .expect("every section records its region info");
    let location = section
        .location
        .expect("every section records its location");
    let hostname = section
        .hostname
        .as_deref()
        .expect("every section records its host name");
    assert_eq!(
        region_name, HARNESS_REGION_NAME,
        "the {} section's region is not the harness's own",
        section.name
    );
    assert_eq!(
        location, HARNESS_LOCATION,
        "the {} section's region is not at the harness's own location",
        section.name
    );
    assert_eq!(
        hostname, HARNESS_HOSTNAME,
        "the {} section's host name is not the harness's own",
        section.name
    );
    assert!(
        section.active == Some(false),
        "the {} section's harness scene was active, so its answers are not the \
         untouched state this replay installs",
        section.name
    );

    let mut settings = crate::region_info::RegionInfoSettings::default();
    if let Some(recorded) = &section.settings {
        for (name, value) in recorded {
            match name.as_str() {
                "allow-damage" => settings.allow_damage = *value,
                "block-fly" => settings.block_fly = *value,
                "restrict-pushing" => settings.restrict_pushing = *value,
                "disable-collisions" => settings.disable_collisions = *value,
                "disable-physics" => settings.disable_physics = *value,
                "sandbox" => settings.sandbox = *value,
                other => panic!("a region-settings line names {other}"),
            }
        }
    }
    let model = crate::region_info::RegionInfoModel {
        sim_name: region_name.to_owned(),
        settings,
        ..Default::default()
    };

    let parcels = if section.parcels.is_empty() {
        None
    } else {
        let bands: Vec<crate::parcels::ParcelBand> = section
            .parcels
            .iter()
            .map(|parcel| crate::parcels::ParcelBand {
                min_x: parcel.min_x,
                max_x: parcel.max_x,
                owner: parcel.owner,
                group: parcel.group,
                flags: parcel.flags,
                name: parcel.name.clone(),
            })
            .collect();
        Some(crate::parcels::test_parcel_bands(&bands))
    };

    let group = section.part_group.unwrap_or(Uuid::nil());
    let part = identity_part(
        Uuid::from_u128(RID_PART),
        section
            .part_owner
            .unwrap_or_else(|| Uuid::from_u128(RID_OWNER)),
        group,
        Some(RID_ITEM),
    );

    let frame = TerrainFrame::with_object_settings(
        None,
        parcels,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        region_name.to_owned(),
        default_jolt_config().unwrap(),
    )
    .unwrap();

    frame
        .set_region_info_model(model)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the region info did not install");
    frame
        .set_region_location(location)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the region location did not install");
    frame
        .set_simulator_hostname(hostname.to_owned())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the simulator host name did not install");
    if let Some(agent) = section.presence {
        // The arrival the production region start runs for a seated agent, so
        // `llGetRegionAgentCount` reads the same presence rule the stats
        // report's root-agent count reads.
        frame
            .arrive(agent, pose_at([128.0, 128.0, 23.0]), [1.0, 0.0, 0.0])
            .expect("the frame is running")
            .blocking_wait()
            .expect("the agent did not arrive");
    }
    if let Some(values) = reported {
        frame
            .set_reported_stats(Some(values.to_vec()))
            .expect("the frame is running")
            .blocking_wait()
            .expect("the reported stats did not install");
    }
    frame
}

/// The region start of one stored item through the frame: the answer's says
/// and the sink's notes. The start is the production path's — the frame's
/// `StartRegionScript` handler, the script thread's region-start command with
/// the part's owner as the scene context, and the scene calls answered here,
/// on the frame thread, in frame order (D39).
fn start_identity_script(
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
    let notes = match rx.recv_timeout(REGION_IDENTITY_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    (says, notes)
}

/// Every case of one section, against the recording's said lines and the case
/// list of the script the section ran, by name.
fn assert_says(
    what: &str,
    recording: &RegionIdentityRecording,
    section: &RegionIdentitySection,
    got: &[HostSay],
) {
    let script = recording.script(&section.script);
    assert_eq!(
        got.len(),
        section.says.len(),
        "the {what} section said {} lines, the pin recorded {}",
        got.len(),
        section.says.len()
    );
    assert_eq!(
        got.len(),
        script.cases.len(),
        "the {what} section's says do not line up with its script's case list"
    );
    for (((name, _expr), say), want) in script.cases.iter().zip(got).zip(&section.says) {
        assert_eq!(say.channel, 0, "the case {name} did not say on channel 0");
        assert_eq!(
            &say.message,
            want,
            "case {name} of {what}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// The harness region exactly as `SceneHelpers.SetupScene` leaves it, plus the
/// five region-level reads with no agent seated: the name, the corner, the
/// host name, the agent count and the flags. This is the row's "the harness
/// region's values".
#[test]
fn the_identity_section_matches_the_phlox_recording() {
    let recording = region_identity_recording();
    let section = recording.section("identity");
    let frame = section_frame(section, None);
    let uuid = Uuid::from_u128(RID_PART);
    let (says, notes) = start_identity_script(
        &frame,
        uuid,
        RID_ITEM,
        recording.script(&section.script).source,
    );
    assert_says("identity", &recording, section, &says);
    assert_says("identity sink", &recording, section, &notes);
}

/// One root agent seated through the arrival path: the agent count moves off
/// the harness's own answer, so a binding that answered a constant, or one
/// that counted the seated agent as a child, fails here and in `identity`.
#[test]
fn the_agents_section_matches_the_phlox_recording() {
    let recording = region_identity_recording();
    let section = recording.section("agents");
    let frame = section_frame(section, None);
    let uuid = Uuid::from_u128(RID_PART);
    let (says, notes) = start_identity_script(
        &frame,
        uuid,
        RID_ITEM,
        recording.script(&section.script).source,
    );
    assert_says("agents", &recording, section, &says);
    assert_says("agents sink", &recording, section, &notes);
}

/// Each of the six `REGION_FLAG_*` bits the region settings set, on its own
/// and all six together: the row's "each `REGION_FLAG_*` bit the region
/// settings set". Every section runs the same script as `identity`, so the
/// four reads that must not move are compared there too, and a binding that
/// ORed a bit at the wrong position, dropped one, or read the estate word
/// instead of the settings fails by name.
#[test]
fn the_flag_sections_match_the_phlox_recording() {
    let recording = region_identity_recording();
    let sections = recording.sections_starting_with("flags-");
    assert_eq!(
        sections.len(),
        7,
        "the recording holds {} flags sections, not seven",
        sections.len()
    );
    for section in sections {
        let frame = section_frame(section, None);
        let uuid = Uuid::from_u128(RID_PART);
        let (says, notes) = start_identity_script(
            &frame,
            uuid,
            RID_ITEM,
            recording.script(&section.script).source,
        );
        assert_says(&section.name, &recording, section, &says);
        assert_says(
            &format!("{} sink", section.name),
            &recording,
            section,
            &notes,
        );
    }
}

/// The parcel rule, with the calling part's group nil (`danger`) and set
/// (`danger-group`): a parcel that allows other scripts on the part's own
/// owner's land and on another owner's, one that allows no scripts, one that
/// allows group scripts for the part's own group and for a different one, a
/// parcel the part's owner owns, a damage parcel, and a position in no
/// parcel. The two sections differ only in the part's group, so a binding
/// that ignored the group, that took the group branch for any group, or that
/// read the parcel's owner off the part instead of the land answers
/// differently in one of the two and fails here. The second other-scripts
/// case is what kills a port that dropped the body's 0x4 test: its band is
/// owned by nobody but the part, so only that test answers 0 on it.
#[test]
fn the_danger_sections_match_the_phlox_recording() {
    let recording = region_identity_recording();
    for name in ["danger", "danger-group"] {
        let section = recording.section(name);
        let frame = section_frame(section, None);
        let uuid = Uuid::from_u128(RID_PART);
        let (says, notes) = start_identity_script(
            &frame,
            uuid,
            RID_ITEM,
            recording.script(&section.script).source,
        );
        assert_says(name, &recording, section, &says);
        assert_says(&format!("{name} sink"), &recording, section, &notes);
    }
}

/// The reporter's untouched array and one a published beat installed: every
/// code the pin's bounds admit, plus the two just outside them. The recorded
/// array holds forty-one distinct values, so an index off by one, a dropped
/// bound, a negative code taken as an index or a code past the array's length
/// answered from somewhere else all read differently here.
#[test]
fn the_simstats_sections_match_the_phlox_recording() {
    let recording = region_identity_recording();

    // The untouched array: a fresh frame has published nothing, and the
    // harness scene is never active, so the pin's reporter never republished
    // either. Installing `None` here rather than leaving it unset keeps the
    // section deterministic on a loaded host, where the frame's own three
    // second report interval could otherwise land inside the run.
    let untouched = recording.section("simstats");
    assert!(
        untouched.parcels.is_empty(),
        "the simstats section records parcels"
    );
    let frame = section_frame(untouched, None);
    frame
        .set_reported_stats(None)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the reported stats did not clear");
    let uuid = Uuid::from_u128(RID_PART);
    let (says, notes) = start_identity_script(
        &frame,
        uuid,
        RID_ITEM,
        recording.script(&untouched.script).source,
    );
    assert_says("simstats", &recording, untouched, &says);
    assert_says("simstats sink", &recording, untouched, &notes);

    // The array a beat published: forty-one distinct values, the fixture's own,
    // installed through the field the publish closure writes.
    let published = recording.section("simstats-reported");
    let mut values = [0.0f32; ferroan_scripting::VIEWER_STAT_IDS.len()];
    for (index, value) in values.iter_mut().enumerate() {
        *value = index as f32 + 0.5;
    }
    let frame = section_frame(published, Some(values));
    let (says, notes) = start_identity_script(
        &frame,
        uuid,
        RID_ITEM,
        recording.script(&published.script).source,
    );
    assert_says("simstats-reported", &recording, published, &says);
    assert_says("simstats-reported sink", &recording, published, &notes);
}

/// The pin's null-host rule (D181) that no recording can carry, and the
/// division of the seven it exposes. `llScriptDanger` is the only one of the
/// seven that reads the calling part — its own owner and group against the
/// parcel's (`LSLSystemAPI.cs` 11099-11115) — so a scene call whose owner
/// names no live part answers the refusal there. The other six read the region
/// and not the part, and answer the harness region's own values for a gone
/// owner exactly as they do for the part the script runs in: the pin's
/// `m_host` is untouched by `GetRegionName`, `GetRegionCorner`,
/// `GetSimulatorHostname`, `GetRegionAgentCount`, `GetRegionFlags` and
/// `GetSimStats` (1851-1882, 16955-16969). The harness cannot drive a gone
/// part from a recording — a part derezzed before its script rezzes never runs
/// the script at all — so this drives the calls on the frame's request
/// channel, the bridge's own shape.
#[test]
fn a_gone_part_refuses_script_danger_and_leaves_the_region_reads_answering() {
    let recording = region_identity_recording();
    let section = recording.section("identity");
    let frame = section_frame(section, None);

    let gone = SceneOwner::Part(Uuid::from_u128(0xdead));
    let danger = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SCRIPT_DANGER,
            session: SessionId::Item(Uuid::nil()),
            owner: gone,
            item: None,
            args: SceneArgs {
                vectors: vec![[10.0, 128.0, 0.0]],
                ..SceneArgs::default()
            },
        },
    );
    assert!(
        matches!(&danger, SceneAnswer::Failed(reason) if reason.contains("host part")),
        "a gone part answered {danger:?} for llScriptDanger"
    );
    // The same refusal through the other owner shape's resolution.
    let danger = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SCRIPT_DANGER,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Local(4242),
            item: None,
            args: SceneArgs {
                vectors: vec![[10.0, 128.0, 0.0]],
                ..SceneArgs::default()
            },
        },
    );
    assert!(
        matches!(&danger, SceneAnswer::Failed(reason) if reason.contains("host part")),
        "a gone local id answered {danger:?} for llScriptDanger"
    );

    // The six region reads on a gone owner: the region's own answers, the same
    // ones `identity` above records. A binding that resolved the owner to a
    // part and answered the null value for a gone one fails here.
    for (func, args, want) in [
        (
            SCENE_GET_REGION_NAME,
            SceneArgs::default(),
            SceneValue::Text(HARNESS_REGION_NAME.as_bytes().to_vec()),
        ),
        (
            SCENE_GET_REGION_CORNER,
            SceneArgs::default(),
            SceneValue::Vector(HARNESS_CORNER),
        ),
        (
            SCENE_GET_SIMULATOR_HOSTNAME,
            SceneArgs::default(),
            SceneValue::Text(HARNESS_HOSTNAME.as_bytes().to_vec()),
        ),
        (
            SCENE_GET_REGION_AGENT_COUNT,
            SceneArgs::default(),
            SceneValue::Int(0),
        ),
        (
            SCENE_GET_REGION_FLAGS,
            SceneArgs::default(),
            SceneValue::Int(0),
        ),
        (
            SCENE_GET_SIM_STATS,
            SceneArgs {
                ints: vec![0],
                ..SceneArgs::default()
            },
            SceneValue::Float(0.0),
        ),
    ] {
        let answer = scene_call_answer(
            &frame,
            SceneCall {
                func,
                session: SessionId::Item(Uuid::nil()),
                owner: gone,
                item: None,
                args,
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(want),
            "{func} on a gone part answered {answer:?}"
        );
    }
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn scene_call_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(REGION_IDENTITY_WAIT)
        .expect("the frame did not answer")
}

fn parse_uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("a recording uuid is malformed: {error}"))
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

fn region_identity_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
