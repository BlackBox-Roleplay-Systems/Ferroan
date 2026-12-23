// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `cargo xtask live compare inventory` (Q28g2).
//!
//! The pin's `CreateUserInventory` gives every folder it creates a
//! `UUID.Random()` id, so a live A/B of `POST /xinventory` has no recorded
//! expectation to compare against: two servers answering the same request draw
//! different ids (`docs/found/Q28g.md`). This command takes the decision the row
//! leaves open. **Both sides read a store seeded identically before either
//! server starts**, and for the writes the ids the server itself makes are
//! canonicalised into `generated-NN` by order of first appearance, on both sides
//! with the same function. No other value is folded and no row is left out of the
//! row-level dump, which renders the same rule at the table; what the run does not
//! compare literally, and why, is in `docs/found/Q28g2.md`.
//!
//! The first seed is the recording's own. `fixtures/inventory/service.json`
//! carries 288 steps: 94 SQL statements and the 194 recorded POSTs beside them.
//! The 93 the fixture ran before its first form go into one master and each side
//! takes a copy of that one master, so the two states are identical by
//! construction and not by two runs agreeing. The 94th is deliberately not in the
//! master: the fixture ran it between its 193rd and 194th form, and a compare that
//! moved it up front would answer the earlier forms against a state the pin was
//! not in, so `post_forms` applies it at the position the fixture gave it, on each
//! side's own store and while that side's server is up.
//!
//! This row's extra rows are deliberately not in that master. They add two root
//! folders, and one recorded form enumerates every root folder there is across
//! every agent, so with them in the first state a recorded answer would no longer
//! be an answer about the state it was read against — which the first run of this
//! command measured (`docs/found/Q28g2.md`, "What the first run found"). They
//! write the folder skeleton and the twelve default-appearance items the pin's
//! account service creates and Ferroan's does not, with fixed ids, because
//! `--rust accounts,inventory` leaves a Rust grid without them (`docs/found/Q28g.md`,
//! "An observation for another row"). What is missing from
//! `crates/ferroan-services/src/account/` is written down with its lines as a
//! proposed row in `docs/found/Q28g2.md` and is not built here.
//!
//! Four steps run over the one pair of stores:
//!
//! 1. the recording's 194 forms to the C# connector and to `ferroan-robust`, each
//!    over its own copy of the master, requiring the same status, content type and
//!    body — and the same as the pin's own recorded answer, which is a third party
//!    to the comparison and not one of its sides;
//! 2. both stores extended identically with this row's extra rows, both servers
//!    restarted onto them, and the eight added forms posted over that state,
//!    requiring the two sides to agree;
//! 3. the cross-read: both servers stop, each is pointed at the store the other
//!    wrote, and the read forms go again, so what one side wrote is what the other
//!    reads;
//! 4. both stores dumped row for row and compared, which is the same claim at the
//!    table rather than through a server.
//!
//! The forms are the recording's 194 plus the cases this row adds where the
//! recording carries none: a foreign owner reading and writing, a name with
//! non-ASCII text on a folder and on an item, a move into a folder's own child,
//! a delete of a system folder the recording never deletes, and a
//! `CREATEUSERINVENTORY` whose server-drawn folder id is the one value the
//! canonicalising fold exists for. A missing folder, an unknown method and an
//! empty list are already recorded steps and are compared as such, by name.
//!
//! Every id in a recorded form is the client's own — measured over the fixture:
//! no body carries a `<` placeholder or a `generated-` one, and no recorded
//! reply carries a UUID outside `known_uuids` — so a form posts verbatim and the
//! comparison is of the servers' own answers.

use std::process::ExitCode;

use crate::live;

pub(crate) fn compare_inventory() -> ExitCode {
    live::finish(compare_inventory_inner())
}

fn compare_inventory_inner() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        compare_linux()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("cargo xtask live compare inventory runs on Linux".to_string())
    }
}

#[cfg(target_os = "linux")]
const ROUTE: &str = "/xinventory";
#[cfg(target_os = "linux")]
const CONNECTOR: &str = "XInventoryInConnector";
#[cfg(target_os = "linux")]
const MODULE: &str = "OpenSim.Services.InventoryService.dll:XInventoryService";
#[cfg(target_os = "linux")]
const FIXTURE: &str = "fixtures/inventory/service.json";
#[cfg(target_os = "linux")]
pub(crate) const STORE_FIXTURE: &str = "fixtures/db/sqlite/XInventoryStore.db";
#[cfg(target_os = "linux")]
const NAME: &str = "inventory";
/// The Cargo profile this compare's `ferroan-robust` runs under. It compares
/// answers and not times, so a `dev` build is the honest one; the tree compare
/// in `inventory_tree.rs` (Q28g3) runs a `release` server, because it times them.
#[cfg(target_os = "linux")]
const COMPARE_PROFILE: &str = "dev";
#[cfg(any(target_os = "linux", test))]
const UUID_LEN: usize = 36;

/// One posted form and, where the recording carries it, the pin's own answer.
#[cfg(any(target_os = "linux", test))]
#[derive(Clone)]
pub(crate) struct Form {
    pub(crate) label: String,
    pub(crate) body: String,
    /// The step posts with an `X-SecondLife-Shard` header, the one recorded case
    /// whose configuration is not the default.
    pub(crate) shard: bool,
    /// `None` for the cases this row adds: their expectation is the C# side's
    /// live answer, which is the pin at the pin, and not a value typed here.
    recorded: Option<Recorded>,
}

#[cfg(any(target_os = "linux", test))]
#[derive(Clone)]
struct Recorded {
    status: u16,
    content_type: String,
    reply: Vec<u8>,
}

#[cfg(any(target_os = "linux", test))]
#[derive(Default)]
struct Recording {
    /// The statements the fixture ran before its first form.
    seed: Vec<String>,
    /// The statements the fixture ran between two forms: the number of forms it
    /// had already posted, and the statement. The fixture carries one, after its
    /// 193rd form and before its 194th, so the seed the master carries is 93
    /// statements and not 94.
    late: Vec<(usize, String)>,
    forms: Vec<Form>,
    known: Vec<String>,
}

#[cfg(target_os = "linux")]
fn recording() -> Result<Recording, String> {
    let path = crate::repo_root().join(FIXTURE);
    if !path.is_file() {
        return Err(format!("missing {}", path.display()));
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| format!("could not parse {}: {error}", path.display()))?;
    let pin = value["pin"].as_str().ok_or("the fixture carries no pin")?;
    if pin != ferroan_http::REFERENCE_TRANQUILLITY_REVISION {
        return Err(format!(
            "the fixture was recorded at {pin}, this build compares against {}",
            ferroan_http::REFERENCE_TRANQUILLITY_REVISION
        ));
    }
    let backend = value["backend"]
        .as_str()
        .ok_or("the fixture carries no backend")?;
    if backend != "sqlite" {
        return Err(format!(
            "the fixture was recorded on {backend}; this compare seeds SQLite"
        ));
    }
    parse_recording(&value)
}

/// The fixture's steps split into the seed that runs before its first form, the
/// statements the fixture runs between two forms, and the forms themselves.
/// Split out of `recording` so the split is testable without the file.
#[cfg(any(target_os = "linux", test))]
fn parse_recording(value: &serde_json::Value) -> Result<Recording, String> {
    let mut known = Vec::new();
    for entry in value["known_uuids"]
        .as_array()
        .ok_or("the fixture carries no known_uuids")?
    {
        let id = entry
            .as_str()
            .ok_or("a known_uuids entry is not text")?
            .to_ascii_lowercase();
        if !known.contains(&id) {
            known.push(id);
        }
    }
    let mut seed = Vec::new();
    let mut late = Vec::new();
    let mut forms = Vec::new();
    for step in value["steps"]
        .as_array()
        .ok_or("the fixture carries no steps")?
    {
        match step["kind"].as_str().unwrap_or_default() {
            "sql" => {
                let sql = step["sql"]
                    .as_str()
                    .ok_or("a seed step carries no sql")?
                    .to_string();
                // A statement before the first form is part of the seed; one
                // after it belongs to the position the fixture gave it, and
                // moving it up front would answer earlier forms against a state
                // the pin was not in.
                if forms.is_empty() {
                    seed.push(sql);
                } else {
                    late.push((forms.len(), sql));
                }
            }
            "post" => {
                let reply = step["reply"]
                    .as_str()
                    .ok_or("a post step carries no reply")?;
                let status = step["status"]
                    .as_u64()
                    .ok_or("a post step carries no status")?;
                forms.push(Form {
                    label: step["label"]
                        .as_str()
                        .ok_or("a post step carries no label")?
                        .to_string(),
                    shard: step["shard"].as_bool().unwrap_or(false),
                    recorded: Some(Recorded {
                        status: u16::try_from(status)
                            .map_err(|_| format!("the fixture records status {status}"))?,
                        content_type: step["contentType"]
                            .as_str()
                            .ok_or("a post step carries no content type")?
                            .to_string(),
                        reply: unhex(reply)?,
                    }),
                    body: step["body"]
                        .as_str()
                        .ok_or("a post step carries no body")?
                        .to_string(),
                });
            }
            other => return Err(format!("the fixture carries a {other:?} step")),
        }
    }
    if seed.is_empty() || forms.is_empty() {
        return Err("the fixture carries no seed or no form".to_string());
    }
    // A statement the fixture puts after its last form has no form to run before:
    // `post_forms` runs one before each form and iterates the forms, so a statement
    // placed at `forms.len()` is never reached and would be dropped in silence. That
    // is the same failure `apply_seed` refuses one step later, where a statement the
    // store turns down is an error and not a skip, so it is refused here by position
    // rather than replayed against a state the pin was never recorded in. The
    // committed fixture ends on a form — measured over its 288 steps: the last is a
    // post and all 94 of its sql steps sit at or before the 287th — so this refuses a
    // shape the recording does not have and moves no figure the compare reports.
    if let Some((at, _)) = late.iter().find(|(position, _)| *position >= forms.len()) {
        return Err(format!(
            "the fixture places a statement at {at}, after its last form, where the replay \
             posts nothing and would drop the statement in silence"
        ));
    }
    Ok(Recording {
        seed,
        late,
        forms,
        known,
    })
}

/// Lowercase hex to bytes, refusing an odd length or a digit that is not
/// lowercase hex. The fixture's replies are recorded that way, and a reply is
/// outside input. The digits are read out of the bytes and not out of the `str`:
/// a recorded reply that is not ASCII need not have a character boundary at an
/// even offset, and slicing the string at one there would panic instead of
/// taking the two error paths below. A two-byte chunk that is not a character is
/// an invalid UTF-8 error and one that is but carries a digit outside `0-9a-f`
/// is an invalid-digit error, so every input that is not lowercase hex ends in
/// an `Err`.
///
/// The digit test is on each byte and not on `u8::from_str_radix`, which takes a
/// pair it is not given: measured on this host, `from_str_radix("A1", 16)`
/// answers `Ok(161)` and `from_str_radix("+f", 16)` answers `Ok(15)`, because
/// the parse admits an uppercase digit and a leading `+`. A reply spelling a
/// digit either way would therefore decode to bytes instead of being refused,
/// and `"+f"` would decode to `0x0f` -- a pair that is not hex read as one. All
/// 194 replies the fixture records are lowercase and carry no `+`, so refusing
/// those two spellings costs nothing on the input it has and the refusal is
/// witnessed in the module's tests rather than assumed.
#[cfg(any(target_os = "linux", test))]
fn unhex(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err(format!("a recorded reply has {} hex digits", text.len()));
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    for pair in text.as_bytes().chunks(2) {
        let digits = std::str::from_utf8(pair)
            .map_err(|error| format!("a recorded reply is not hex: {error}"))?;
        let mut value = 0u8;
        for byte in digits.bytes() {
            let digit = match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                _ => {
                    return Err(format!(
                        "a recorded reply is not hex: invalid digit in {digits:?}"
                    ));
                }
            };
            // Two digits per pair -- the length test above admits no other chunk
            // -- and each at most 15, so this stays under 256 and the overflow
            // checked build cannot trip on it.
            value = value * 16 + digit;
        }
        out.push(value);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// The seed
// ---------------------------------------------------------------------------

/// The three agents this row seeds beside the recording's own. None is in
/// `known_uuids`, so no recorded form reaches them.
#[cfg(any(target_os = "linux", test))]
const AGENT_A: &str = "51515151-5151-4515-8515-515151515151";
#[cfg(any(target_os = "linux", test))]
const AGENT_B: &str = "62626262-6262-4626-8626-626262626262";
#[cfg(any(target_os = "linux", test))]
const AGENT_C: &str = "73737373-7373-4737-8737-737373737373";

/// The id ranges the seed writes. Every range is disjoint from every other and
/// from [`AGENT_C`]'s, whose ids the server draws and the seed never writes, so
/// an id a reply carries that is in none of them is one the server made.
#[cfg(any(target_os = "linux", test))]
mod index {
    /// The first agent's skeleton root and folders.
    pub(super) const A_FOLDER: u64 = 0x10_000;
    /// The first agent's default-appearance items.
    pub(super) const A_ITEM: u64 = 0x20_000;
    /// The first agent's Current Outfit links.
    pub(super) const A_LINK: u64 = 0x30_000;
    /// The first agent's cycle chain, foreign-owner folder and non-ASCII rows.
    pub(super) const A_CYCLE_PARENT: u64 = 0x11_000;
    pub(super) const A_CYCLE_CHILD: u64 = 0x11_001;
    pub(super) const A_FOREIGN: u64 = 0x12_000;
    pub(super) const A_NON_ASCII_FOLDER: u64 = 0x12_001;
    pub(super) const A_NON_ASCII_ITEM: u64 = 0x22_000;
    /// The second agent's, offset so the two never meet.
    pub(super) const B_FOLDER: u64 = 0x40_000;
    pub(super) const B_ITEM: u64 = 0x50_000;
    pub(super) const B_LINK: u64 = 0x60_000;
    /// The Calling Cards pair under each skeleton, after the 19 system folders.
    pub(super) const CALLING_CARD_PAIR: u64 = 0x80;
}

/// A fixed id for a seeded row: the agent's own first four groups with the last
/// written as `value` in twelve hex digits. 8-4-4-4-12 lowercase hex throughout,
/// the shape `UUID(string)` reads without truncating anything past the body
/// (`tools/inventory-oracle/README.md`, the `Run` refusal).
#[cfg(any(target_os = "linux", test))]
pub(crate) fn seeded_id(agent: &str, value: u64) -> String {
    let groups: Vec<&str> = agent.split('-').collect();
    format!(
        "{}-{}-{}-{}-{value:012x}",
        groups[0], groups[1], groups[2], groups[3]
    )
}

/// One agent's three id ranges, so the two agents' rows never meet.
#[cfg(any(target_os = "linux", test))]
fn agent_ranges(agent: &str) -> (u64, u64, u64) {
    if agent == AGENT_B {
        (index::B_FOLDER, index::B_ITEM, index::B_LINK)
    } else {
        (index::A_FOLDER, index::A_ITEM, index::A_LINK)
    }
}

/// The folder skeleton `CreateUserInventory` creates, in the pin's order: the
/// root, then the 19 `EnsureSystemFolder` calls of `XInventoryService.cs` 158
/// and 166-210. The type and name pairs are the Rust port's own `SYSTEM_FOLDERS`
/// (`crates/ferroan-services/src/inventory/service.rs` 161-181), which cites
/// those lines. `Root = 8` is the pin's `FolderType.Root`, measured from the
/// pin's `OpenMetaverse.Types.dll`, and the value the recording's own
/// `My Inventory` row carries.
#[cfg(any(target_os = "linux", test))]
pub(crate) const SKELETON: &[(i32, &str)] = &[
    (20, "Animations"),
    (13, "Body Parts"),
    (2, "Calling Cards"),
    (5, "Clothing"),
    (46, "Current Outfit"),
    (23, "Favorites"),
    (21, "Gestures"),
    (3, "Landmarks"),
    (48, "My Outfits"),
    (16, "Lost And Found"),
    (7, "Notecards"),
    (6, "Objects"),
    (15, "Photo Album"),
    (10, "Scripts"),
    (1, "Sounds"),
    (0, "Textures"),
    (14, "Trash"),
    (56, "Settings"),
    (57, "Materials"),
];
#[cfg(any(target_os = "linux", test))]
pub(crate) const ROOT_FOLDER_TYPE: i32 = 8;
#[cfg(any(target_os = "linux", test))]
pub(crate) const ROOT_FOLDER_NAME: &str = "My Inventory";

/// The id of one agent's skeleton root.
#[cfg(any(target_os = "linux", test))]
fn root_id(agent: &str) -> String {
    let (folder, _, _) = agent_ranges(agent);
    seeded_id(agent, folder)
}

/// The id of one agent's skeleton folder by its position in [`SKELETON`]. The
/// positions run after the root, so `0` is the first `EnsureSystemFolder`.
#[cfg(any(target_os = "linux", test))]
fn skeleton_id(agent: &str, position: usize) -> String {
    let (folder, _, _) = agent_ranges(agent);
    let offset = u64::try_from(position + 1).unwrap_or(0);
    seeded_id(agent, folder + offset)
}

/// The position of one skeleton folder by name. A name the skeleton does not
/// carry is an error and not a guess, because every case below addresses its
/// folder by name.
#[cfg(any(target_os = "linux", test))]
fn skeleton_position(name: &str) -> Result<usize, String> {
    SKELETON
        .iter()
        .position(|(_, candidate)| *candidate == name)
        .ok_or_else(|| format!("the skeleton carries no {name:?} folder"))
}

/// The six default-appearance items and the asset each carries, in the order
/// `CreateDefaultAppearanceEntries` adds them (`UserAccountService.cs`
/// 864-959): the name, the `AvatarWearable.DEFAULT_*_ASSET` id
/// (`Source/OpenSim.Framework/AvatarWearable.cs` 79-94), the `AssetType` and the
/// `WearableType`. None of those three enums is declared anywhere in the pin's
/// 1,952 C# files — `SLUtil.cs` reads `AssetType` under `using OpenMetaverse;` —
/// so all four integers were measured from the pin's own referenced assembly at
/// the pin: `OpenMetaverse.Types.dll` from the GridServer publish built at
/// `7dbaf74dd6` answers `AssetType.Bodypart = 13`, `AssetType.Clothing = 5`,
/// `InventoryType.Wearable = 18`, and `WearableType.Shape = 0`, `Skin = 1`,
/// `Hair = 2`, `Eyes = 3`, `Shirt = 4`, `Pants = 5`.
#[cfg(any(target_os = "linux", test))]
#[rustfmt::skip]
const DEFAULT_ITEMS: &[(&str, &str, i32, u8)] = &[
    ("Default Eyes", "4bb6fa4d-1cd2-498a-a84c-95c1a0e745a7", 13, 3),
    ("Default Shape", "66c41e39-38f9-f75a-024e-585989bfab73", 13, 0),
    ("Default Skin", "77c41e39-38f9-f75a-024e-585989bbabbb", 13, 1),
    ("Default Hair", "d342e6c0-b9d2-11dc-95ff-0800200c9a66", 13, 2),
    ("Default Shirt", "00000000-38f9-1111-024e-222222111110", 5, 4),
    ("Default Pants", "00000000-38f9-1111-024e-222222111120", 5, 5),
];

/// `PermissionMask.All` (`Util.cs` 86) and `PermissionMask.Copy` (`1 << 15`,
/// `Util.cs` 80): the six wearables carry `All` and the six Current Outfit links
/// `Copy`.
#[cfg(any(target_os = "linux", test))]
const PERMS_ALL: i64 = 0x8e000;
#[cfg(any(target_os = "linux", test))]
const PERMS_COPY: i64 = 0x8000;
/// `AssetType.Link = 24`, measured as above. The link carries the same name as
/// the item it links, the wearable's item id as its asset, Copy permissions and
/// an empty description (`UserAccountService.cs` 1201-1223).
#[cfg(any(target_os = "linux", test))]
const ASSET_TYPE_LINK: i32 = 24;
/// `InventoryType.Wearable = 18`, measured from the pin's `OpenMetaverse.Types.dll`
/// as the four above were.
#[cfg(any(target_os = "linux", test))]
const INV_TYPE_WEARABLE: i32 = 18;
/// The creation date every seeded row carries. The recording's own posted forms
/// carry it, not its seed: 31 of its 194 forms post `CreationDate=1700000000`,
/// 17 `ADDITEM` and 14 `UPDATEITEM`, while the other 163 carry no `CreationDate`
/// field at all and its 33 seed item inserts carry 33 distinct dates, only one of
/// them this one. The items those 31 forms wrote are the 607 of the recording's
/// 1108 expected item-table entries and the 15 of its 32 final item rows that
/// carry the date, so a fixed value keeps a read's answer off the run's clock and
/// stays the date the recording itself shows.
#[cfg(any(target_os = "linux", test))]
pub(crate) const SEEDED_CREATION: i64 = 1700000000;
#[cfg(any(target_os = "linux", test))]
pub(crate) const ZERO: &str = "00000000-0000-0000-0000-000000000000";
/// What a cell or a reply field holding an id no seed wrote renders as, in the
/// dump and in the fold alike.
///
/// `cell` is its only reader and `cell` is Linux-only, so this gate is the
/// narrow one and not `any(target_os = "linux", test)` like the helpers the
/// unit tests reach: a constant a test build compiles with nothing left to read
/// it is dead code on Windows and macOS, and both `checks` jobs there deny
/// warnings. The two column lists below carry the same gate for the same reason.
#[cfg(target_os = "linux")]
const GENERATED: &str = "generated";

/// The `inventoryfolders` and `inventoryitems` columns, in the order the
/// recording's own seed writes them.
#[cfg(target_os = "linux")]
pub(crate) const FOLDER_COLUMNS: &[&str] = &[
    "folderName",
    "type",
    "version",
    "folderID",
    "agentID",
    "parentFolderID",
];
#[cfg(target_os = "linux")]
pub(crate) const ITEM_COLUMNS: &[&str] = &[
    "assetID",
    "assetType",
    "inventoryName",
    "inventoryDescription",
    "inventoryNextPermissions",
    "inventoryCurrentPermissions",
    "invType",
    "creatorID",
    "inventoryBasePermissions",
    "inventoryEveryOnePermissions",
    "salePrice",
    "saleType",
    "creationDate",
    "groupID",
    "groupOwned",
    "flags",
    "inventoryID",
    "parentFolderID",
    "avatarID",
    "inventoryGroupPermissions",
    "experienceID",
];

/// A quoted SQL string literal. Every value passed here is one of this module's
/// own constants and never outside input, but the quoting is the literal's own,
/// so a name with a quote in it cannot break the statement.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

#[cfg(any(target_os = "linux", test))]
fn folder_sql(name: &str, kind: i32, id: &str, agent: &str, parent: &str) -> String {
    format!(
        "insert into inventoryfolders (folderName, type, version, folderID, agentID, parentFolderID) \
         values ({}, {kind}, 1, {}, {}, {})",
        quote(name),
        quote(id),
        quote(agent),
        quote(parent)
    )
}

#[allow(clippy::too_many_arguments)]
#[cfg(any(target_os = "linux", test))]
fn item_sql(
    asset: &str,
    asset_type: i32,
    name: &str,
    inv_type: i32,
    flags: u8,
    perms: i64,
    id: &str,
    folder: &str,
    agent: &str,
) -> String {
    format!(
        "insert into inventoryitems (assetID, assetType, inventoryName, inventoryDescription, \
         inventoryNextPermissions, inventoryCurrentPermissions, invType, creatorID, \
         inventoryBasePermissions, inventoryEveryOnePermissions, salePrice, saleType, \
         creationDate, groupID, groupOwned, flags, inventoryID, parentFolderID, avatarID, \
         inventoryGroupPermissions, experienceID) \
         values ({asset}, {asset_type}, {name}, '', {perms}, {perms}, {inv_type}, {creator}, \
         {perms}, {perms}, 0, 0, {SEEDED_CREATION}, '{ZERO}', 0, {flags}, {id}, {folder}, {agent}, \
         {perms}, '{ZERO}')",
        asset = quote(asset),
        name = quote(name),
        creator = quote(agent),
        id = quote(id),
        folder = quote(folder),
        agent = quote(agent),
    )
}

/// The seed rows this row adds beside the recording's: the skeleton and the
/// twelve default-appearance items for both agents, and the two-folder chain the
/// move-into-its-own-child case needs.
#[cfg(any(target_os = "linux", test))]
fn extra_seed() -> Result<Vec<String>, String> {
    let body_parts = skeleton_position("Body Parts")?;
    let calling_cards = skeleton_position("Calling Cards")?;
    let clothing = skeleton_position("Clothing")?;
    let current_outfit = skeleton_position("Current Outfit")?;
    let objects = skeleton_position("Objects")?;
    let mut out = Vec::new();
    for agent in [AGENT_A, AGENT_B] {
        let (_, item_base, link_base) = agent_ranges(agent);
        let root = root_id(agent);
        out.push(folder_sql(
            ROOT_FOLDER_NAME,
            ROOT_FOLDER_TYPE,
            &root,
            agent,
            ZERO,
        ));
        for (position, (kind, name)) in SKELETON.iter().enumerate() {
            out.push(folder_sql(
                name,
                *kind,
                &skeleton_id(agent, position),
                agent,
                &root,
            ));
        }
        // The pin creates Friends and All under the Calling Cards entry
        // (XInventoryService.cs 170-175).
        let pair = SKELETON.len() as u64;
        let friends = seeded_id(
            agent,
            agent_ranges(agent).0 + pair + index::CALLING_CARD_PAIR,
        );
        let all = seeded_id(
            agent,
            agent_ranges(agent).0 + pair + index::CALLING_CARD_PAIR + 1,
        );
        out.push(folder_sql(
            "Friends",
            2,
            &friends,
            agent,
            &skeleton_id(agent, calling_cards),
        ));
        out.push(folder_sql("All", 2, &all, agent, &friends));
        for (position, (name, asset, asset_type, flags)) in DEFAULT_ITEMS.iter().enumerate() {
            let offset = u64::try_from(position).unwrap_or(0);
            let folder = if *asset_type == 13 {
                skeleton_id(agent, body_parts)
            } else {
                skeleton_id(agent, clothing)
            };
            let id = seeded_id(agent, item_base + offset);
            out.push(item_sql(
                asset,
                *asset_type,
                name,
                INV_TYPE_WEARABLE,
                *flags,
                PERMS_ALL,
                &id,
                &folder,
                agent,
            ));
            // The Current Outfit link that follows each one.
            out.push(item_sql(
                &id,
                ASSET_TYPE_LINK,
                name,
                INV_TYPE_WEARABLE,
                *flags,
                PERMS_COPY,
                &seeded_id(agent, link_base + offset),
                &skeleton_id(agent, current_outfit),
                agent,
            ));
        }
    }
    // The chain the cycle case moves: a folder under A's Objects with a child of
    // its own, so the move asks the store to put a parent inside its own child.
    out.push(folder_sql(
        "Cycle Parent",
        6,
        &seeded_id(AGENT_A, index::A_CYCLE_PARENT),
        AGENT_A,
        &skeleton_id(AGENT_A, objects),
    ));
    out.push(folder_sql(
        "Cycle Child",
        6,
        &seeded_id(AGENT_A, index::A_CYCLE_CHILD),
        AGENT_A,
        &seeded_id(AGENT_A, index::A_CYCLE_PARENT),
    ));
    Ok(out)
}

/// Every id the seed writes, so the fold leaves them alone.
#[cfg(any(target_os = "linux", test))]
fn seeded_ids() -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for agent in [AGENT_A, AGENT_B] {
        let (folder, item_base, link_base) = agent_ranges(agent);
        out.push(root_id(agent));
        for position in 0..SKELETON.len() {
            out.push(skeleton_id(agent, position));
        }
        let pair = SKELETON.len() as u64;
        out.push(seeded_id(agent, folder + pair + index::CALLING_CARD_PAIR));
        out.push(seeded_id(
            agent,
            folder + pair + index::CALLING_CARD_PAIR + 1,
        ));
        for position in 0..DEFAULT_ITEMS.len() {
            let offset = u64::try_from(position).unwrap_or(0);
            out.push(seeded_id(agent, item_base + offset));
            out.push(seeded_id(agent, link_base + offset));
        }
    }
    out.push(seeded_id(AGENT_A, index::A_CYCLE_PARENT));
    out.push(seeded_id(AGENT_A, index::A_CYCLE_CHILD));
    out.push(seeded_id(AGENT_A, index::A_FOREIGN));
    out.push(seeded_id(AGENT_A, index::A_NON_ASCII_FOLDER));
    out.push(seeded_id(AGENT_A, index::A_NON_ASCII_ITEM));
    Ok(out)
}

/// Every id the fold and the dump treat as known: the recording's own
/// `known_uuids`, the ids of the rows this row's seed writes, the six
/// default-appearance asset ids it writes into a column, and the three
/// principals the seed and the added forms write their rows under.
///
/// The principals are not in [`seeded_ids`], which returns the ids of the rows
/// the seed writes and not the owners it writes them under, and they are not in
/// the recording's `known_uuids` either, since no recorded form reaches them.
/// Left out of this list, every `agentID`, `creatorID` and `avatarID` cell
/// holding one would render `generated` in the dump and the fold would number
/// it in a reply body, so a side that stored another principal in either place
/// would still compare equal.
///
/// The six asset ids are the same omission in a fourth place, and the second
/// self-review of this module caught it where it caught the principals:
/// `extra_seed` writes each of the six into the `assetID` column of the
/// wearable row it belongs to, so a side that stored another asset id there --
/// a different `AvatarWearable.DEFAULT_*_ASSET`, or a zero -- would compare
/// equal on all twelve of those rows, and the fold would number the id in
/// every reply listing a default appearance item. None of the six is in the
/// recording's `known_uuids`; the fixture names none of them anywhere in its
/// 288 steps, which is why the measurement in `docs/found/Q28g2.md` of the
/// recording's own UUIDs does not cover them. Split out of `compare_linux` so
/// the list is testable without a server.
#[cfg(any(target_os = "linux", test))]
fn known_ids(recording: &Recording) -> Result<Vec<String>, String> {
    let mut known = recording.known.clone();
    for id in seeded_ids()? {
        if !known.contains(&id) {
            known.push(id);
        }
    }
    for &(_, asset, _, _) in DEFAULT_ITEMS {
        let asset = asset.to_string();
        if !known.contains(&asset) {
            known.push(asset);
        }
    }
    for agent in [AGENT_A, AGENT_B, AGENT_C] {
        let agent = agent.to_string();
        if !known.contains(&agent) {
            known.push(agent);
        }
    }
    Ok(known)
}

// ---------------------------------------------------------------------------
// The cases this row adds
// ---------------------------------------------------------------------------

/// Percent-encode a form field the way the recording's own bodies encode one:
/// every byte outside the unreserved set becomes `%XX`, a space included, so the
/// bodies this module adds read like the ones the fixture carries.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn form_encode(text: &str) -> String {
    const UNRESERVED: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_.~";
    let mut out = String::new();
    for byte in text.as_bytes() {
        if UNRESERVED.contains(byte) {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A name with non-ASCII text in it. The recording carries non-ASCII only as a
/// seeded cell (`Tom & Jerry <>'" é`) and never as a write, so what a written
/// name meets is unrecorded.
#[cfg(any(target_os = "linux", test))]
const NON_ASCII_NAME: &str = "Ünicode Náme é";

/// The asset id the recording's own added item carries, reused so the new form
/// differs from the recorded one only in the field the case is about.
#[cfg(any(target_os = "linux", test))]
const RECORDED_ASSET: &str = "2a4880b6-b7a3-690a-2049-bfbe38eafb9f";

/// The cases the recording carries none of. Each is addressed to one of this
/// row's own seeded agents, so none can move a state a recorded form depends on,
/// and they run after the recorded ones for the same reason.
#[cfg(any(target_os = "linux", test))]
fn added_forms() -> Result<Vec<Form>, String> {
    let root = root_id(AGENT_A);
    let objects = skeleton_id(AGENT_A, skeleton_position("Objects")?);
    let body_parts = skeleton_id(AGENT_A, skeleton_position("Body Parts")?);
    let b_objects = skeleton_id(AGENT_B, skeleton_position("Objects")?);
    let cycle_parent = seeded_id(AGENT_A, index::A_CYCLE_PARENT);
    let cycle_child = seeded_id(AGENT_A, index::A_CYCLE_CHILD);
    let mut out = Vec::new();
    // A foreign owner reading: the principal is A and the folder is B's.
    out.push(form(
        "a foreign owner reads another agent's folder",
        format!("METHOD=GETFOLDERCONTENT&PRINCIPAL={AGENT_A}&FOLDER={b_objects}"),
    ));
    // A foreign owner writing: a folder under A's root whose Owner is B.
    out.push(form(
        "a folder owned by a foreign principal",
        format!(
            "METHOD=ADDFOLDER&ParentID={root}&Type=6&Version=0&Name=Foreign%20Owner&Owner={AGENT_B}&ID={}",
            seeded_id(AGENT_A, index::A_FOREIGN)
        ),
    ));
    // A name with non-ASCII text, on a folder and on an item.
    out.push(form(
        "a folder name with non-ASCII text",
        format!(
            "METHOD=ADDFOLDER&ParentID={root}&Type=6&Version=0&Name={}&Owner={AGENT_A}&ID={}",
            form_encode(NON_ASCII_NAME),
            seeded_id(AGENT_A, index::A_NON_ASCII_FOLDER)
        ),
    ));
    out.push(form(
        "an item name with non-ASCII text",
        format!(
            "METHOD=ADDITEM&Description=&AssetID={RECORDED_ASSET}&AssetType=1&Name={}&Owner={AGENT_A}&ID={}&InvType=0&Folder={objects}&CreatorId=&CreatorData=&NextPermissions=0&CurrentPermissions=0&BasePermissions=0&EveryOnePermissions=0&GroupPermissions=0&GroupID={ZERO}&GroupOwned=false&SalePrice=0&SaleType=0&Flags=0&CreationDate={SEEDED_CREATION}",
            form_encode(NON_ASCII_NAME),
            seeded_id(AGENT_A, index::A_NON_ASCII_ITEM)
        ),
    ));
    // A move into the folder's own child.
    out.push(form(
        "a move into a folder's own child",
        format!("METHOD=MOVEFOLDER&PRINCIPAL={AGENT_A}&ID={cycle_parent}&ParentID={cycle_child}"),
    ));
    // A delete of a system folder the recording never deletes: Body Parts.
    out.push(form(
        "a delete of a system folder the recording keeps",
        format!("METHOD=DELETEFOLDERS&PRINCIPAL={AGENT_A}&FOLDERS%5B%5D={body_parts}"),
    ));
    // The one case whose reply carries an id the server draws, so the
    // canonicalising fold has something to fold and the run measures it.
    out.push(form(
        "create inventory of the fresh agent",
        format!("METHOD=CREATEUSERINVENTORY&PRINCIPAL={AGENT_C}"),
    ));
    out.push(form(
        "the server-drawn folder of the fresh agent",
        format!("METHOD=GETFOLDERFORTYPE&PRINCIPAL={AGENT_C}&TYPE=6"),
    ));
    Ok(out)
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn form(label: &str, body: String) -> Form {
    Form {
        label: label.to_string(),
        body,
        shard: false,
        recorded: None,
    }
}

// ---------------------------------------------------------------------------
// The run
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
fn compare_linux() -> Result<String, String> {
    let started = std::time::Instant::now();
    if let Some(pid) = live::standalone_is_up()? {
        return Err(format!(
            "the harness is already up (pid {pid}); run cargo xtask live down first"
        ));
    }
    let _state = crate::grid_state::claim()?;
    live::ensure_region_built()?;
    let recording = recording()?;
    let added = added_forms()?;
    let seed = seed_master(&recording)?;
    let known = known_ids(&recording)?;
    // Two states, one pair of stores. The recording's 194 answers are answers about
    // the recording's own state, and this row's extra rows would change one of them:
    // form 34 enumerates every root folder there is and the seed adds two, which is
    // what the first run of this command found. So the recorded forms go over the
    // seed the recording carries, then both stores are extended identically and the
    // eight added forms go over that, before either server starts over the extended
    // stores again. The cross-read and the dump read the extended stores, which is
    // the state both servers left.
    let csharp_store = side_store("csharp", "")?;
    let ferroan_store = side_store("ferroan", "")?;
    crate::form_compare::copy_database(&seed, &csharp_store)?;
    crate::form_compare::copy_database(&seed, &ferroan_store)?;
    let mut csharp_fold = Fold::new(&known);
    let mut ferroan_fold = Fold::new(&known);
    println!(
        "live: {NAME} the recording's own seed, {} forms",
        recording.forms.len()
    );
    let csharp = post_forms(
        "csharp",
        &csharp_store,
        "",
        COMPARE_PROFILE,
        &recording.forms,
        &recording.late,
        &mut csharp_fold,
    )?;
    let ferroan = post_forms(
        "ferroan",
        &ferroan_store,
        "",
        COMPARE_PROFILE,
        &recording.forms,
        &recording.late,
        &mut ferroan_fold,
    )?;
    let (mut folded, recorded) = compare_phase(&recording.forms, &csharp, &ferroan)?;
    let extra = extra_seed()?;
    let left_counts = apply_seed(&csharp_store, &extra)?;
    let right_counts = apply_seed(&ferroan_store, &extra)?;
    if left_counts != right_counts {
        return Err(format!(
            "the extra seed left the two stores different: csharp's {} folders and {} items, \
             ferroan's {} and {}",
            left_counts.0, left_counts.1, right_counts.0, right_counts.1
        ));
    }
    println!(
        "live: {NAME} both stores extended with this row's seed ({} statements; {} folders, \
         {} items each), {} forms",
        extra.len(),
        left_counts.0,
        left_counts.1,
        added.len()
    );
    let csharp = post_forms(
        "csharp",
        &csharp_store,
        "",
        COMPARE_PROFILE,
        &added,
        &[],
        &mut csharp_fold,
    )?;
    let ferroan = post_forms(
        "ferroan",
        &ferroan_store,
        "",
        COMPARE_PROFILE,
        &added,
        &[],
        &mut ferroan_fold,
    )?;
    folded += compare_phase(&added, &csharp, &ferroan)?.0;
    let cross_forms = cross_read(&recording, &known)?;
    let rows = dump_both(&csharp_store, &ferroan_store, &known)?;
    let seconds = started.elapsed().as_secs();
    Ok(format!(
        "inventory: match ({} forms equal on status, content type and body — {} over the \
         recording's own seed, {recorded} of them against the pin's recorded answer, then {} \
         over both stores extended with this row's seed; {folded} server-drawn id{} folded; the \
         cross-read agrees over {cross_forms} read forms; both stores hold the same {rows} rows) \
         in {seconds} s",
        recording.forms.len() + added.len(),
        recording.forms.len(),
        added.len(),
        if folded == 1 { "" } else { "s" },
    ))
}

/// One side's answer to one form. `body` is the canonicalised text the two sides
/// are compared on and `raw` the bytes the server answered, which is what the
/// pin's recorded answer is compared against.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug)]
struct Exchange {
    status: u16,
    content_type: String,
    body: String,
    raw: String,
    folded: usize,
}

// The impls of `Exchange` and of `Fold`, below, carry the same gate as the
// types they implement and not `target_os = "linux"` alone: `compare_phase` and
// the test module are built off Linux, and neither compiles against a type with
// no `PartialEq` or no inherent methods.
#[cfg(any(target_os = "linux", test))]
impl PartialEq for Exchange {
    fn eq(&self, other: &Self) -> bool {
        self.status == other.status
            && self.content_type == other.content_type
            && self.body == other.body
    }
}

#[cfg(any(target_os = "linux", test))]
impl Eq for Exchange {}

/// The canonicalising fold. Every UUID in a body that neither the recording's
/// `known_uuids` nor this row's own seed carries becomes `generated-NN`, NN
/// counting from 1 by order of first appearance within the side being folded.
/// Each side gets its own `Fold` and both run the same function over the same
/// forms in the same order, because the pin draws every folder it creates with
/// `UUID.Random()`, so two runs draw different ids that must not redden the
/// compare. That is a blind spot and not a guarantee: two sides drawing
/// different unknown ids in the same slots fold to the same bytes, and one side
/// drawing the other's set in another order folds to the same bytes too. What
/// the fold still catches is a differing number of draws, and a known id where
/// the other side drew an unknown one, since a known id is pushed verbatim and
/// has no `generated-NN` to match it. The test
/// `the_fold_numbers_per_side_not_across_the_two_sides` pins all three.
#[cfg(any(target_os = "linux", test))]
struct Fold {
    known: Vec<String>,
    seen: Vec<String>,
}

#[cfg(any(target_os = "linux", test))]
impl Fold {
    fn new(known: &[String]) -> Self {
        Self {
            known: known.to_vec(),
            seen: Vec::new(),
        }
    }

    fn canonicalise(&mut self, body: &str) -> (String, usize) {
        let mut out = String::with_capacity(body.len());
        let mut folded = 0;
        let bytes = body.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            if let Some(id) = uuid_at(body, index).filter(|_| Self::bounded(body, index)) {
                let lowered = id.to_ascii_lowercase();
                if self.known.contains(&lowered) {
                    out.push_str(id);
                } else {
                    let number = match self.seen.iter().position(|seen| *seen == lowered) {
                        Some(position) => position + 1,
                        None => {
                            self.seen.push(lowered);
                            self.seen.len()
                        }
                    };
                    out.push_str(&format!("generated-{number:02}"));
                    folded += 1;
                }
                index += UUID_LEN;
                continue;
            }
            let width = body[index..]
                .chars()
                .next()
                .map_or(1, |character| character.len_utf8());
            out.push_str(&body[index..index + width]);
            index += width;
        }
        (out, folded)
    }

    /// A UUID is only a UUID when no hex digit or hyphen touches it, so a longer
    /// run of hex is not split into one.
    fn bounded(body: &str, start: usize) -> bool {
        let touches =
            |byte: Option<u8>| byte.is_some_and(|value| value.is_ascii_hexdigit() || value == b'-');
        let before = start
            .checked_sub(1)
            .and_then(|index| body.as_bytes().get(index).copied());
        let after = body
            .as_bytes()
            .get(start + UUID_LEN)
            .copied()
            .filter(|_| start + UUID_LEN < body.len());
        !touches(before) && !touches(after)
    }
}

/// A UUID at `start`, or `None` when the 36 characters there are not one:
/// 8-4-4-4-12 lowercase hex.
#[cfg(any(target_os = "linux", test))]
fn uuid_at(body: &str, start: usize) -> Option<&str> {
    let end = start.checked_add(UUID_LEN)?;
    let slice = body.get(start..end)?;
    let bytes = slice.as_bytes();
    let groups = [8usize, 4, 4, 4, 12];
    let mut cursor = 0;
    for (position, width) in groups.iter().enumerate() {
        if position > 0 {
            if bytes.get(cursor) != Some(&b'-') {
                return None;
            }
            cursor += 1;
        }
        let group = bytes.get(cursor..cursor + width)?;
        if !group
            .iter()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        {
            return None;
        }
        cursor += width;
    }
    Some(slice)
}

/// A server this command started, with the port it answers on. Dropping it stops
/// it, so no phase can leave one running.
#[cfg(target_os = "linux")]
pub(crate) struct Side {
    server: crate::form_compare::Running,
    port: u16,
    log: std::path::PathBuf,
}

#[cfg(target_os = "linux")]
impl Drop for Side {
    fn drop(&mut self) {
        crate::form_compare::stop_running(&mut self.server);
    }
}

#[cfg(target_os = "linux")]
impl Side {
    pub(crate) fn post(&self, entry: &Form) -> Result<(u16, String, String), String> {
        let reply = if entry.shard {
            crate::form_compare::post_request(
                self.port,
                ROUTE,
                "POST",
                Some(entry.body.as_str()),
                &[("X-SecondLife-Shard", "fixture")],
            )
        } else {
            crate::form_compare::post_form(self.port, ROUTE, &entry.body)
        };
        reply
            .map(|reply| (reply.status, reply.content_type, reply.body))
            .map_err(|error| {
                format!(
                    "form {:?} failed: {error}\n{}",
                    entry.label,
                    crate::form_compare::tail(&self.log)
                )
            })
    }
}

/// Copy the recording's store fixture, apply the seed the recording carries to one
/// master, and count what it holds. This row's extra rows are deliberately not in
/// it: the recording's answers are answers about the recording's own state, and the
/// extra rows change one of them. Both sides take a copy of this one master for the
/// first phase, and the extra rows then go into both copies, identically.
#[cfg(target_os = "linux")]
fn seed_master(recording: &Recording) -> Result<std::path::PathBuf, String> {
    let run = live::scratch_run();
    std::fs::create_dir_all(&run)
        .map_err(|error| format!("could not create {}: {error}", run.display()))?;
    let source = crate::repo_root().join(STORE_FIXTURE);
    if !source.is_file() {
        return Err(format!("missing {}", source.display()));
    }
    let master = run.join(format!("{NAME}-seed.db"));
    crate::form_compare::copy_database(&source, &master)?;
    let counts = apply_seed(&master, &recording.seed)?;
    println!(
        "live: {NAME} seed applied to {} ({} statements; {} folders, {} items)",
        master.display(),
        recording.seed.len(),
        counts.0,
        counts.1
    );
    Ok(master)
}

/// Apply the seed statements to one store and count what it holds afterwards. A
/// statement the store refuses is an error and not a skip: on SQLite the whole
/// recorded seed applies, and a row that could not be written would leave the
/// two sides reading a state neither of them chose.
#[cfg(target_os = "linux")]
fn apply_seed(database: &std::path::Path, statements: &[String]) -> Result<(i64, i64), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not start the seed runtime: {error}"))?;
    runtime.block_on(async {
        use sqlx::Connection;
        let mut conn = open(database).await?;
        for (position, statement) in statements.iter().enumerate() {
            sqlx::query(statement.as_str())
                .execute(&mut conn)
                .await
                .map_err(|error| {
                    format!(
                        "seed statement {} of {} was refused: {error}\n{statement}",
                        position + 1,
                        statements.len()
                    )
                })?;
        }
        let folders: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM inventoryfolders")
            .fetch_one(&mut conn)
            .await
            .map_err(|error| format!("could not count the folders: {error}"))?;
        let items: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM inventoryitems")
            .fetch_one(&mut conn)
            .await
            .map_err(|error| format!("could not count the items: {error}"))?;
        conn.close()
            .await
            .map_err(|error| format!("could not close the seed store: {error}"))?;
        Ok((folders.0, items.0))
    })
}

#[cfg(target_os = "linux")]
pub(crate) async fn open(database: &std::path::Path) -> Result<sqlx::SqliteConnection, String> {
    use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
    SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(database))
        .await
        .map_err(|error| format!("could not open {}: {error}", database.display()))
}

#[cfg(target_os = "linux")]
pub(crate) fn side_store(name: &str, suffix: &str) -> Result<std::path::PathBuf, String> {
    Ok(live::scratch_run().join(format!("{NAME}-{name}{suffix}.db")))
}

/// Start one side over one store and wait for it to listen and, on the C# side,
/// for its connector to report loaded.
///
/// `profile` is the Cargo profile `ferroan-robust` is built and run under: the
/// recording compare runs a `dev` server, because it compares answers and not
/// times, and the tree compare (Q28g3) runs a `release` one, because it times
/// them. The C# side is a Release publish either way (`live::grid_server_binary`).
#[cfg(target_os = "linux")]
pub(crate) fn start_side(
    name: &str,
    store: &std::path::Path,
    suffix: &str,
    profile: &str,
) -> Result<Side, String> {
    let run = live::scratch_run();
    std::fs::create_dir_all(&run)
        .map_err(|error| format!("could not create {}: {error}", run.display()))?;
    let port = live::allocate_port()?;
    let log = run.join(format!("{NAME}-{name}{suffix}.log"));
    let mut server = if name == "csharp" {
        start_csharp(store, port, &log, suffix)?
    } else if name == "ferroan" {
        start_robust(store, port, &log, suffix, profile)?
    } else {
        return Err(format!("unknown side {name}"));
    };
    if let Err(error) = crate::form_compare::wait_listen(&mut server, name, port, &log) {
        crate::form_compare::stop_running(&mut server);
        return Err(error);
    }
    if name == "csharp"
        && let Err(error) = crate::form_compare::wait_for_log(
            &mut server,
            &log,
            &format!("{CONNECTOR} loaded successfully"),
        )
    {
        crate::form_compare::stop_running(&mut server);
        return Err(error);
    }
    println!("live: {NAME} {name}{suffix} on http://127.0.0.1:{port}");
    Ok(Side { server, port, log })
}

/// One side over one store: start the server, post every form and keep the three
/// fields of each answer. The store stays where it is when the server stops, which
/// is what the next phase and then the cross-read point a server at. The fold is
/// the caller's, so one side's numbering runs across both phases and the two sides
/// draw the same numbers for the same reply.
#[cfg(target_os = "linux")]
fn post_forms(
    name: &str,
    store: &std::path::Path,
    suffix: &str,
    profile: &str,
    forms: &[Form],
    late: &[(usize, String)],
    fold: &mut Fold,
) -> Result<Vec<Exchange>, String> {
    let side = start_side(name, store, suffix, profile)?;
    let mut out = Vec::with_capacity(forms.len());
    for (index, entry) in forms.iter().enumerate() {
        // The fixture's own order. A statement it ran between two forms runs
        // here, on this side's store, before the next form goes: neither server
        // holds a lock while a form is not in flight, and a store that refuses
        // the statement is an error and not a skip.
        for (placed, sql) in late.iter().filter(|(at, _)| *at == index) {
            apply_seed(store, std::slice::from_ref(sql)).map_err(|error| {
                format!("the fixture's statement after form {placed} failed: {error}")
            })?;
        }
        let (status, content_type, raw) = side.post(entry)?;
        let (body, folded) = fold.canonicalise(&raw);
        out.push(Exchange {
            status,
            content_type,
            body,
            raw,
            folded,
        });
    }
    Ok(out)
}

#[cfg(target_os = "linux")]
fn inventory_storage(database: &std::path::Path) -> Result<String, String> {
    let db = database
        .to_str()
        .ok_or_else(|| "database path is not utf-8".to_string())?;
    Ok(format!(
        "    StorageProvider = \"OpenSim.Data.SQLite.dll\"\n    \
         ConnectionString = \"Data Source={db};Version=3;\"\n    \
         AllowDelete = true\n"
    ))
}

#[cfg(target_os = "linux")]
fn start_csharp(
    database: &std::path::Path,
    port: u16,
    log: &std::path::Path,
    suffix: &str,
) -> Result<crate::form_compare::Running, String> {
    let binary = live::grid_server_binary();
    if !binary.is_file() {
        return Err("run cargo xtask live build first".to_string());
    }
    let run = live::scratch_run();
    let empty = run.join(format!("{NAME}-empty-csharp{suffix}"));
    std::fs::create_dir_all(&empty)
        .map_err(|error| format!("could not create {}: {error}", empty.display()))?;
    let ini_path = run.join(format!("{NAME}-csharp{suffix}.ini"));
    let storage = inventory_storage(database)?;
    let ini = format!(
        "[Const]\n    BaseHostname = \"127.0.0.1\"\n    PublicPort = \"{port}\"\n    \
         PrivatePort = \"{port}\"\n\n[Startup]\n    RegistryLocation = \".\"\n    \
         ConsoleHistoryFileEnabled = false\n    EnableRobustSelfsignedCertSupport = false\n\n\
         [Network]\n    port = {port}\n    bind_ip_address = \"127.0.0.1\"\n\n\
         [ServiceList]\n    {CONNECTOR} = \"{port}/OpenSim.Server.Handlers.dll:{CONNECTOR}\"\n\n\
         [InventoryService]\n    LocalServiceModule = \"{MODULE}\"\n    {storage}",
    );
    live::write_secret(&ini_path, &ini)?;
    crate::form_compare::spawn_running(
        &binary,
        &[
            "--inimaster",
            ini_path
                .to_str()
                .ok_or("service ini path is not utf-8".to_string())?,
            "--inidirectory",
            empty
                .to_str()
                .ok_or("service config path is not utf-8".to_string())?,
            "--console",
            "basic",
        ],
        binary.parent().unwrap_or(std::path::Path::new(".")),
        log,
        true,
    )
}

#[cfg(target_os = "linux")]
fn start_robust(
    database: &std::path::Path,
    port: u16,
    log: &std::path::Path,
    suffix: &str,
    profile: &str,
) -> Result<crate::form_compare::Running, String> {
    let binary = live::build_binary_with_profile("ferroan-robust", profile)?;
    let run = live::scratch_run();
    let empty = run.join(format!("{NAME}-empty-rust{suffix}"));
    std::fs::create_dir_all(&empty)
        .map_err(|error| format!("could not create {}: {error}", empty.display()))?;
    let ini_path = run.join(format!("{NAME}-rust{suffix}.ini"));
    let storage = inventory_storage(database)?;
    let ini = format!(
        "[Network]\n    port = {port}\n    bind_ip_address = \"127.0.0.1\"\n\n\
         [ServiceList]\n    {CONNECTOR} = \"{port}/OpenSim.Server.Handlers.dll:{CONNECTOR}\"\n\n\
         [InventoryService]\n    LocalServiceModule = \"{MODULE}\"\n    {storage}",
    );
    live::write_secret(&ini_path, &ini)?;
    crate::form_compare::spawn_running(
        &binary,
        &[
            "--inimaster",
            ini_path
                .to_str()
                .ok_or("service ini path is not utf-8".to_string())?,
            "--inidirectory",
            empty
                .to_str()
                .ok_or("service config path is not utf-8".to_string())?,
        ],
        &crate::repo_root(),
        log,
        false,
    )
}

/// One phase's comparison: the two sides equal to each other on all three fields,
/// and the raw bytes equal to the pin's own recorded answer wherever the recording
/// carries one. Returns the number of ids the fold replaced and the number of forms
/// the recording answers.
#[cfg(any(target_os = "linux", test))]
fn compare_phase(
    forms: &[Form],
    csharp: &[Exchange],
    ferroan: &[Exchange],
) -> Result<(usize, usize), String> {
    if csharp.len() != ferroan.len() || csharp.len() != forms.len() {
        return Err(format!(
            "HTTP count differs: csharp {}, ferroan {}, forms {}",
            csharp.len(),
            ferroan.len(),
            forms.len()
        ));
    }
    let mut folded = 0;
    let mut recorded = 0;
    for (index, (entry, (left, right))) in forms
        .iter()
        .zip(csharp.iter().zip(ferroan.iter()))
        .enumerate()
    {
        folded += left.folded;
        if left != right {
            return Err(format!(
                "HTTP differs at form {} ({})\ncsharp:\n{}\nferroan:\n{}",
                index + 1,
                entry.label,
                crate::form_compare::clip(&format!("{left:?}")),
                crate::form_compare::clip(&format!("{right:?}"))
            ));
        }
        let Some(answer) = entry.recorded.as_ref() else {
            continue;
        };
        recorded += 1;
        if left.status != answer.status
            || left.content_type != answer.content_type
            || left.raw.as_bytes() != answer.reply.as_slice()
        {
            return Err(format!(
                "the pin's recorded answer differs at form {} ({})\nrecorded: {} {}\n{}\nthis run: {} {}\n{}",
                index + 1,
                entry.label,
                answer.status,
                answer.content_type,
                String::from_utf8_lossy(&answer.reply),
                left.status,
                left.content_type,
                crate::form_compare::clip(&left.raw)
            ));
        }
    }
    Ok((folded, recorded))
}

/// The read methods: the eleven whose answer is a read of the store and nothing
/// else. The writes stay out of the cross-read, which reads the state the two
/// phases left and must not change it.
///
/// The eleven are the pin's own set and not this port's: `IsReadOnlyMethod` at
/// `XInventoryInConnector.cs` 183-200 names them in this order, and the
/// handler's 21 dispatch arms at 128-172 are those eleven reads and ten writes.
#[cfg(any(target_os = "linux", test))]
const READ_METHODS: &[&str] = &[
    "GETINVENTORYSKELETON",
    "GETROOTFOLDER",
    "GETFOLDERFORTYPE",
    "GETFOLDERCONTENT",
    "GETMULTIPLEFOLDERSCONTENT",
    "GETFOLDERITEMS",
    "GETITEM",
    "GETMULTIPLEITEMS",
    "GETFOLDER",
    "GETACTIVEGESTURES",
    "GETASSETPERMISSIONS",
];

/// The method a recorded body names, or `None` when it names none.
///
/// Every `&`-separated pair is scanned and not only the first, because the pin
/// parses the whole body before it reads the key: `ParseQueryString` at
/// `ServerUtils.cs` 293-352 walks every term, and for a name it has not seen
/// keeps that term's value (`if (!result.ContainsKey(name))` at 342), so the
/// first occurrence wins and no later pair displaces it. The handler reads
/// `request["METHOD"]` out of that dictionary at `XInventoryInConnector.cs`
/// 114-119 and refuses a body only when the key is absent, so a body whose
/// `METHOD` is not first is a read as far as the pin is concerned, and a pair
/// order rule here would drop it from the cross-read without reddening anything.
///
/// Two differences from that parse stay and cannot reach the filter: the pin
/// URL-decodes every key, and it gives a term with no `=` an empty value rather
/// than none. Neither can name one of the eleven.
#[cfg(any(target_os = "linux", test))]
fn method_of(body: &str) -> Option<&str> {
    body.split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == "METHOD")
        .map(|(_, value)| value)
}

/// The cross-read: both servers have stopped and each is now pointed at the
/// store the other wrote. The read forms go to both and the two answers must be
/// equal, which is the claim that what one side wrote is what the other reads.
/// Each side reads a copy, because a server writes its SQLite file and the
/// cross-read must leave both written stores as the second phase left them.
#[cfg(target_os = "linux")]
fn cross_read(recording: &Recording, known: &[String]) -> Result<usize, String> {
    let forms: Vec<Form> = recording
        .forms
        .iter()
        .filter(|entry| method_of(&entry.body).is_some_and(|method| READ_METHODS.contains(&method)))
        .cloned()
        .collect();
    if forms.is_empty() {
        return Err("the recording carries no read form".to_string());
    }
    let csharp = run_over(
        "csharp",
        &side_store("ferroan", "")?,
        &forms,
        known,
        "-cross",
    )?;
    let ferroan = run_over(
        "ferroan",
        &side_store("csharp", "")?,
        &forms,
        known,
        "-cross",
    )?;
    for (index, (left, right)) in csharp.iter().zip(ferroan.iter()).enumerate() {
        if left != right {
            return Err(format!(
                "the cross-read differs at read form {} ({})\ncsharp over the store ferroan wrote:\n{}\nferroan over the store csharp wrote:\n{}",
                index + 1,
                forms[index].label,
                crate::form_compare::clip(&format!("{left:?}")),
                crate::form_compare::clip(&format!("{right:?}"))
            ));
        }
    }
    Ok(forms.len())
}

/// One side over a store that is not its own, for the cross-read.
#[cfg(target_os = "linux")]
fn run_over(
    name: &str,
    other: &std::path::Path,
    forms: &[Form],
    known: &[String],
    suffix: &str,
) -> Result<Vec<Exchange>, String> {
    let target = side_store(name, suffix)?;
    crate::form_compare::copy_database(other, &target)?;
    let mut fold = Fold::new(known);
    // No late statement here. The cross-read posts a filtered set of the
    // recording's forms, so the positions the fixture gave its statements do not
    // map onto it, and the store it copies already carries the one the first
    // phase applied.
    post_forms(
        name,
        &target,
        suffix,
        COMPARE_PROFILE,
        forms,
        &[],
        &mut fold,
    )
}

/// Both stores dumped row for row and compared, which is the same claim the
/// cross-read makes at the table rather than through a server.
///
/// Every row is in it, the fresh agent's included. The one thing it does not
/// compare literally is an id a server drew, which renders `generated` under the
/// same rule the reply fold runs. That costs the dump the parent linkage among the
/// drawn rows — a drawn row's `parentFolderID` renders `generated` like any other,
/// so a re-parenting inside a created skeleton would not redden it. The
/// cross-read does not carry that claim either: it replays the recording's own
/// 79 read forms, and `AGENT_C`, whose inventory the added case creates, is
/// named in the `PRINCIPAL` of none of them. One of the 79 does reach a
/// server-drawn id through its answer and not its request — `content of the zero
/// folder` asks for the zero folder's content and the pin answers with every
/// root in the store rather than that principal's alone, eleven type-8 roots
/// under nine owners in the recording — so after the run that enumeration
/// carries the root each side drew for `AGENT_C` too, folded per side like any
/// other draw. What the 79 do compare literally is the recording's own agents'
/// rows, whose folders the recording's statements wrote with fixed ids, so their
/// `ParentID` cells are compared and not folded: the 107 uuid-shaped values the
/// 79 bodies name are 14 distinct ones and every one of the 14 is in the
/// fixture's `known_uuids`. The folds the cross-read makes are not reported
/// either — it returns the count of forms it compared and drops what it folded.
#[cfg(target_os = "linux")]
fn dump_both(
    left: &std::path::Path,
    right: &std::path::Path,
    known: &[String],
) -> Result<usize, String> {
    let left_rows = dump_store(left, known)?;
    let right_rows = dump_store(right, known)?;
    if left_rows != right_rows {
        return Err(format!(
            "the two stores differ row for row\ncsharp's:\n{}\nferroan's:\n{}",
            crate::form_compare::clip(&left_rows),
            crate::form_compare::clip(&right_rows)
        ));
    }
    Ok(left_rows
        .lines()
        .filter(|line| !line.starts_with("-- "))
        .count())
}

#[cfg(target_os = "linux")]
fn dump_store(database: &std::path::Path, known: &[String]) -> Result<String, String> {
    use sqlx::Connection;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not start the dump runtime: {error}"))?;
    runtime.block_on(async {
        let mut conn = open(database).await?;
        let mut out = String::new();
        for (table, columns) in [
            ("inventoryfolders", FOLDER_COLUMNS),
            ("inventoryitems", ITEM_COLUMNS),
        ] {
            let selected = columns.join(", ");
            let sql = format!("SELECT {selected} FROM {table}");
            let rows = sqlx::query(sql.as_str())
                .fetch_all(&mut conn)
                .await
                .map_err(|error| format!("could not read {table}: {error}"))?;
            let mut rendered = Vec::new();
            for row in &rows {
                let mut cells = Vec::new();
                for column in columns {
                    cells.push(format!("{column}={}", cell(row, column, table, known)?));
                }
                rendered.push(cells.join(" "));
            }
            // The row order is the store's, and neither engine promises one the
            // statements read in (docs/found/Q28g1.md), so the dump compares the
            // rows and not their sequence.
            rendered.sort();
            out.push_str(&format!("-- {table}: {} rows\n", rendered.len()));
            for line in rendered {
                out.push_str(&line);
                out.push('\n');
            }
        }
        conn.close()
            .await
            .map_err(|error| format!("could not close {}: {error}", database.display()))?;
        Ok(out)
    })
}

/// One cell of one row. SQLite types a value and not a column, so the value's own
/// type is read first and a decode that refuses is not a NULL: a cell holding text
/// renders as text and one holding an integer as the integer. A cell holding a
/// UUID neither the recording nor this row's seed wrote is an id a server drew and
/// renders as `generated`, the rule the reply fold runs applied at the table.
#[cfg(target_os = "linux")]
fn cell(
    row: &sqlx::sqlite::SqliteRow,
    column: &str,
    table: &str,
    known: &[String],
) -> Result<String, String> {
    use sqlx::Row;
    if let Ok(Some(text)) = row.try_get::<Option<String>, _>(column) {
        return Ok(if drawn(&text, known) {
            GENERATED.to_string()
        } else {
            text
        });
    }
    let number: Option<i64> = row
        .try_get(column)
        .map_err(|error| format!("could not read {table}.{column}: {error}"))?;
    Ok(number.map_or_else(|| "NULL".to_string(), |value| value.to_string()))
}

/// A cell that is whole and is a UUID no seed wrote.
#[cfg(any(target_os = "linux", test))]
fn drawn(value: &str, known: &[String]) -> bool {
    value.len() == UUID_LEN
        && uuid_at(value, 0).is_some_and(|id| !known.contains(&id.to_ascii_lowercase()))
}
#[cfg(test)]
mod tests {
    use super::*;

    /// A helper that reads a value out of a `Result` and reddens with the error
    /// when the value refuses. `unwrap` and `expect` are denied workspace-wide,
    /// so the assert carries the message and the default is never reached.
    fn read<T>(result: Result<T, String>) -> T
    where
        T: Default,
    {
        let error = result.as_ref().err().cloned().unwrap_or_default();
        assert!(result.is_ok(), "{error}");
        result.unwrap_or_default()
    }

    fn exchange(status: u16, content_type: &str, body: &str) -> Exchange {
        Exchange {
            status,
            content_type: content_type.to_string(),
            body: body.to_string(),
            raw: body.to_string(),
            folded: 0,
        }
    }

    fn recorded_form(label: &str, body: &str, reply: &str) -> Form {
        Form {
            label: label.to_string(),
            body: body.to_string(),
            shard: false,
            recorded: Some(Recorded {
                status: 200,
                content_type: "application/xml".to_string(),
                reply: reply.as_bytes().to_vec(),
            }),
        }
    }

    /// Every id the seed writes is 8-4-4-4-12 lowercase hex and distinct from
    /// every other, which is the shape `UUID(string)` reads without dropping
    /// anything past the 36-character body.
    #[test]
    fn the_seeded_ids_are_unique_lowercase_and_well_formed() {
        let ids = read(seeded_ids());
        assert!(!ids.is_empty());
        let mut seen: Vec<&str> = Vec::new();
        for id in &ids {
            assert_eq!(id.len(), UUID_LEN, "{id}");
            let groups: Vec<&str> = id.split('-').collect();
            assert_eq!(groups.len(), 5, "{id}");
            for (position, width) in [8usize, 4, 4, 4, 12].iter().enumerate() {
                assert_eq!(groups[position].len(), *width, "{id}");
                assert!(
                    groups[position]
                        .bytes()
                        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()),
                    "{id}"
                );
            }
            assert!(!seen.contains(&id.as_str()), "the seed writes {id} twice");
            seen.push(id);
        }
        // The three agents' own principals are not among them: the seed writes
        // rows for the agents and never a row named by an agent's principal.
        for agent in [AGENT_A, AGENT_B, AGENT_C] {
            assert!(!seen.contains(&agent), "{agent}");
        }
        // And the fresh agent's ids are the server's to draw, so the seed writes
        // none of them: a reply carrying one is a difference the fold must see.
        for id in &seen {
            let groups: Vec<&str> = id.split('-').collect();
            assert_ne!(groups[0], "73737373", "{id} belongs to the fresh agent");
        }
    }

    /// The known list carries the three principals and the six default-appearance
    /// asset ids on top of the recording's own ids and the ids of the rows the
    /// seed writes, and carries no id a server could draw. A principal or an
    /// asset id missing from it would render `generated` in the dump and be
    /// numbered by the fold, so a side storing another one in either place would
    /// still compare equal.
    #[test]
    fn the_known_list_carries_every_id_this_seed_writes_and_no_id_a_server_drew() {
        let known = read(known_ids(&Recording::default()));
        for agent in [AGENT_A, AGENT_B, AGENT_C] {
            assert!(known.contains(&agent.to_string()), "{agent}");
        }
        assert!(known.contains(&root_id(AGENT_A)));
        assert!(known.contains(&skeleton_id(AGENT_B, 0)));
        // The six asset ids `extra_seed` writes into the wearable rows'
        // `assetID` column. They are not among the row ids, so the loop in
        // `known_ids` that adds them is the only thing carrying them, and a
        // side storing another asset id in one of those twelve cells has to
        // redden rather than compare equal.
        let seeded_rows = read(seeded_ids());
        let seeded: Vec<&str> = seeded_rows.iter().map(String::as_str).collect();
        for &(name, asset, _, _) in DEFAULT_ITEMS {
            assert!(
                known.contains(&asset.to_string()),
                "{name}'s asset {asset} is not known"
            );
            assert!(
                !seeded.contains(&asset),
                "{name}'s asset {asset} is a row id"
            );
            assert!(
                !drawn(asset, &known),
                "{name}'s asset {asset} renders generated"
            );
            assert_eq!(asset.len(), UUID_LEN, "{name}'s asset {asset}");
            // Lowercase, group by group and not over the whole string: the four
            // separators are not hex digits. `drawn` compares a cell against the
            // list after `to_ascii_lowercase` while the list holds the id as
            // written, so an uppercase letter anywhere in one of the six would
            // make the two comparisons disagree and the cell render `generated`
            // however the store held it.
            let groups: Vec<&str> = asset.split('-').collect();
            assert_eq!(groups.len(), 5, "{name}'s asset {asset}");
            for (position, width) in [8usize, 4, 4, 4, 12].iter().enumerate() {
                assert_eq!(groups[position].len(), *width, "{name}'s asset {asset}");
                assert!(
                    groups[position]
                        .bytes()
                        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()),
                    "{name}'s asset {asset}"
                );
            }
        }
        // A uuid neither the recording nor this row wrote is still not in it, so
        // `drawn` goes on reading one as a server's draw and the fold goes on
        // numbering one.
        let drawn_id = "9e9e9e9e-9e9e-4e9e-8e9e-9e9e9e9e9e9e".to_string();
        assert!(!known.contains(&drawn_id));
        assert!(drawn(&drawn_id, &known));
        assert!(!drawn(AGENT_A, &known));
    }

    /// A recorded reply is read out of its bytes and not out of its characters,
    /// so a reply that is not ASCII is an error and not a slice panic. `"a"`
    /// followed by a three-byte character is four bytes, an even number, and the
    /// character starts at an odd offset, so a two-digit slice of the string
    /// lands inside it and the offset is not a character boundary.
    #[test]
    fn unhex_refuses_a_reply_that_is_not_ascii() {
        assert!(unhex("a\u{4E00}").is_err());
        assert!(unhex("\u{4E00}\u{4E00}").is_err());
        assert!(unhex("é").is_err());
        assert_eq!(unhex("3c3f").ok(), Some(b"<?".to_vec()));
    }

    /// The skeleton is the pin's nineteen `EnsureSystemFolder` calls, and the
    /// names the added cases address by are all in it. The root is not an entry:
    /// `CreateUserInventory` creates it apart from the nineteen
    /// (`XInventoryService.cs` 158 against 166-210).
    ///
    /// The nineteen folder names and their order are transcribed from the pin's
    /// source at 166-210, in the order its calls appear, so the list below is
    /// read off the reference and not off [`SKELETON`]; a constant that renamed
    /// or reordered an entry reddens here. The type numbers are not literals in
    /// the pin's source — they are the pin's `FolderType` enum values, which no
    /// `.cs` in the tree declares and which were measured from its
    /// `OpenMetaverse.Types.dll` — so what this test pins of them is the first
    /// entry, the last and the root's, and the middle seventeen are the Rust
    /// port's `SYSTEM_FOLDERS`
    /// (`crates/ferroan-services/src/inventory/service.rs` 161-181), which cites
    /// the same lines.
    ///
    /// The seventeen are the port's to assert and not the port's to invent: the
    /// recorded rows in `fixtures/inventory/service.json` carry the skeletons
    /// the pin created for three of the recording's four `CREATEUSERINVENTORY`
    /// principals, and all nineteen pairs above sit under each of those three
    /// roots at type 8 with nothing else beneath it. The fourth principal's own
    /// rows carry all nineteen too, under six further folders and a second root
    /// at type -1. No skeleton name carries a conflicting type anywhere in the
    /// 115 folder rows that file records.
    #[test]
    fn the_skeleton_is_the_pins_nineteen_and_the_cases_name_their_folders() {
        assert_eq!(SKELETON.len(), 19);
        let names: Vec<&str> = SKELETON.iter().map(|(_, name)| *name).collect();
        assert_eq!(
            names,
            vec![
                "Animations",
                "Body Parts",
                "Calling Cards",
                "Clothing",
                "Current Outfit",
                "Favorites",
                "Gestures",
                "Landmarks",
                "My Outfits",
                "Lost And Found",
                "Notecards",
                "Objects",
                "Photo Album",
                "Scripts",
                "Sounds",
                "Textures",
                "Trash",
                "Settings",
                "Materials",
            ]
        );
        assert_eq!(SKELETON[0], (20, "Animations"));
        assert_eq!(SKELETON[18], (57, "Materials"));
        assert_eq!(ROOT_FOLDER_TYPE, 8);
        assert_eq!(ROOT_FOLDER_NAME, "My Inventory");
        for name in [
            "Body Parts",
            "Calling Cards",
            "Clothing",
            "Current Outfit",
            "Objects",
            "Trash",
        ] {
            assert!(skeleton_position(name).is_ok(), "{name}");
        }
        assert!(skeleton_position(ROOT_FOLDER_NAME).is_err());
        assert!(skeleton_position("No Such Folder").is_err());
    }

    /// The nineteen type and name pairs are the pin's own and not the port's, and
    /// the capture is where that is measured rather than hand-checked. The test
    /// above pins `SKELETON` against `XInventoryService.cs` 166-210; this one pins
    /// it against the file the record cites: `rows.folders` carries every one of
    /// the nineteen under the roots the pin created, 78 of its 115 rows, each at
    /// exactly the type the skeleton gives it and at no other. So a type number
    /// that drifted from the pin's `FolderType`, in either direction, reddens here
    /// -- and so does a fixture regenerated with a name the skeleton does not
    /// carry at that type. Linux-gated with `FIXTURE`, the path the read needs,
    /// which is the gate the dump test at the end of this module carries for the
    /// same reason.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_skeleton_pairs_are_the_ones_the_fixture_records() {
        let path = crate::repo_root().join(FIXTURE);
        let text = read(
            std::fs::read_to_string(&path)
                .map_err(|error| format!("could not read {}: {error}", path.display())),
        );
        let value: serde_json::Value = read(
            serde_json::from_str(&text)
                .map_err(|error| format!("could not parse {}: {error}", path.display())),
        );
        // SQLite types a value and not a column, so the capture records every cell
        // as text -- `type` included -- and the number is parsed here.
        let pairs: Vec<(String, i32)> = read(
            value["rows"]["folders"]
                .as_array()
                .ok_or_else(|| "the fixture records no rows.folders".to_owned())
                .and_then(|rows| {
                    rows.iter()
                        .map(|row| {
                            let name = row["folderName"]
                                .as_str()
                                .map(str::to_owned)
                                .ok_or_else(|| "a folder row carries no folderName".to_owned())?;
                            let raw = row["type"]
                                .as_str()
                                .ok_or_else(|| "a folder row carries no type".to_owned())?;
                            let number = raw.parse::<i32>().map_err(|error| {
                                format!("{name} carries the type {raw:?}, which is not a number: {error}")
                            })?;
                            Ok((name, number))
                        })
                        .collect()
                }),
        );
        assert_eq!(pairs.len(), 115, "the count the record's text names");
        for (number, name) in SKELETON {
            let recorded: Vec<i32> = pairs
                .iter()
                .filter(|(recorded_name, _)| recorded_name == name)
                .map(|(_, recorded_type)| *recorded_type)
                .collect();
            assert!(
                !recorded.is_empty(),
                "the fixture records no folder named {name}"
            );
            assert!(
                recorded.iter().all(|recorded_type| recorded_type == number),
                "{name} is recorded at {recorded:?} and the skeleton says {number}"
            );
        }
    }

    /// The extra seed writes the skeleton, the twelve default-appearance items
    /// and the cycle chain for both agents, and nothing else.
    #[test]
    fn the_extra_seed_writes_the_skeleton_and_the_twelve_items() {
        let rows = read(extra_seed());
        let folders = rows
            .iter()
            .filter(|row| row.starts_with("insert into inventoryfolders"))
            .count();
        let items = rows
            .iter()
            .filter(|row| row.starts_with("insert into inventoryitems"))
            .count();
        // The two figures are literals and not `SKELETON.len()` and
        // `DEFAULT_ITEMS.len()`, because an expected count computed from a
        // constant of the module under test shrinks together with it: a dropped
        // skeleton entry or a dropped default-appearance item would lower the
        // seed and the expectation by the same amount and leave this test green.
        // The pin's own calls give the same two figures. `CreateUserInventoryLocked`
        // (`XInventoryService.cs` 146-213) writes the root at 158, the nineteen
        // `EnsureSystemFolder` calls at 166-210 and Friends and All under Calling
        // Cards at 173-174, so 22 folders an agent; the two folders of the cycle
        // chain this row adds over the first agent's Objects make 46.
        // `CreateDefaultAppearanceEntries` (`UserAccountService.cs` 856-960) adds
        // six items at 877, 893, 909, 925, 943 and 959, each followed by its
        // Current Outfit link at 878, 894, 910, 926, 944 and 960, so 12 rows an
        // agent and 24 for the two. What those counts are made of is pinned
        // elsewhere and not here: the nineteen name and type pairs by
        // `the_skeleton_is_the_pins_nineteen_and_the_cases_name_their_folders`
        // and `the_skeleton_pairs_are_the_ones_the_fixture_records`, the six
        // names, their asset ids and their four rows each by the loops below.
        assert_eq!(folders, 46, "{folders}");
        assert_eq!(items, 24, "{items}");
        for name in [
            "Default Eyes",
            "Default Shape",
            "Default Skin",
            "Default Hair",
            "Default Shirt",
            "Default Pants",
        ] {
            // Each name is written once as the wearable and once as the Current
            // Outfit link that carries it, for each of the two agents.
            let written = rows
                .iter()
                .filter(|row| row.contains(&format!("'{}'", name)))
                .count();
            assert_eq!(written, 4, "{name}");
        }
        // The six asset ids are the pin's own defaults.
        for asset in [
            "4bb6fa4d-1cd2-498a-a84c-95c1a0e745a7",
            "66c41e39-38f9-f75a-024e-585989bfab73",
            "77c41e39-38f9-f75a-024e-585989bbabbb",
            "d342e6c0-b9d2-11dc-95ff-0800200c9a66",
            "00000000-38f9-1111-024e-222222111110",
            "00000000-38f9-1111-024e-222222111120",
        ] {
            assert!(rows.iter().any(|row| row.contains(asset)), "{asset}");
        }
        assert!(rows.iter().any(|row| row.contains("'Cycle Parent'")));
        assert!(rows.iter().any(|row| row.contains("'Cycle Child'")));
        // The seeded creation date keeps a read off the run's clock, and the two
        // permission masks are the pin's own. All three figures are written below
        // as the literals they are and not read back out of `SEEDED_CREATION`,
        // `PERMS_ALL` and `PERMS_COPY`, for the reason the two counts above give:
        // an expectation taken from a constant of the module under test moves
        // with it, so a retyped mask or date leaves this test green. The decimal
        // spellings are what `item_sql` renders an `i64` as. `PermissionMask.Copy`
        // is `1 << 15`, 32768 (`Util.cs` 80), and the six Current Outfit links
        // carry it in all five permission fields (`UserAccountService.cs`
        // 1215-1219); `PermissionMask.All` is `0x8e000`, 581632 (`Util.cs` 86),
        // and the six wearables carry it in all five (`UserAccountService.cs`
        // 871-875). The date is the one the recording's own posted forms carry,
        // counted and cited at `SEEDED_CREATION` rather than repeated here.
        const CREATION_DATE: &str = "1700000000";
        const PERMISSIONS_ALL: &str = "581632";
        const PERMISSIONS_COPY: &str = "32768";
        for row in rows
            .iter()
            .filter(|row| row.starts_with("insert into inventoryitems"))
        {
            assert!(row.contains(CREATION_DATE), "{row}");
            assert!(row.contains(PERMISSIONS_ALL) || row.contains(PERMISSIONS_COPY));
        }
    }

    /// The fold replaces an id neither the recording's known set nor the seed
    /// carries, numbers them by first appearance, and leaves every other byte
    /// alone.
    #[test]
    fn the_fold_replaces_an_unknown_id_and_leaves_a_known_one() {
        let known = vec![AGENT_A.to_string()];
        let drawn = "99999999-9999-4999-8999-999999999999";
        let other = "88888888-8888-4888-8989-888888888888";
        let mut fold = Fold::new(&known);
        let body = format!("<ID>{AGENT_A}</ID><Owner>{drawn}</Owner>");
        let (first, count) = fold.canonicalise(&body);
        assert_eq!(count, 1);
        assert_eq!(
            first,
            format!("<ID>{AGENT_A}</ID><Owner>generated-01</Owner>")
        );
        // The same id again keeps its number, and a second one takes the next.
        // The count is the replacements the body earned, not the distinct ids.
        let (again, count) = fold.canonicalise(&format!("<A>{drawn}</A><B>{other}</B>"));
        assert_eq!(count, 2);
        assert_eq!(again, "<A>generated-01</A><B>generated-02</B>");
        // A known id is never replaced, however late it appears.
        let (kept, count) = fold.canonicalise(&format!("<C>{AGENT_A}</C>"));
        assert_eq!(count, 0);
        assert_eq!(kept, format!("<C>{AGENT_A}</C>"));
    }

    /// A UUID is only a UUID when no hex digit or hyphen touches it, so a longer
    /// run is not split into one and two joined by a hyphen are not two. Both
    /// refusals are conservative: the comparison reddens rather than folding a
    /// shape this command has not measured.
    #[test]
    fn the_fold_does_not_split_a_longer_hex_run() {
        let mut fold = Fold::new(&[]);
        let plain = "a".repeat(40);
        let (body, count) = fold.canonicalise(&plain);
        assert_eq!(count, 0, "a 40-hex run carries no UUID shape at all");
        assert_eq!(body, plain);
        let one = "11111111-1111-4111-8111-111111111111";
        let (trailing, count) = fold.canonicalise(&format!("{one}a"));
        assert_eq!(count, 0);
        assert_eq!(trailing, format!("{one}a"));
        let (joined, count) = fold.canonicalise(&format!("{one}-{one}"));
        assert_eq!(count, 0);
        assert_eq!(joined, format!("{one}-{one}"));
        // A UUID between two markup characters is one, and is folded.
        let (markup, count) = fold.canonicalise(&format!("<ID>{one}</ID>"));
        assert_eq!(count, 1);
        assert_eq!(markup, "<ID>generated-01</ID>");
    }

    /// The fold numbers per side and not across the two sides, which is what
    /// `compare_linux` wants: the pin draws every folder it creates with
    /// `UUID.Random()`, so the C# run and the Rust run draw different ids and a
    /// compare that reddened on a differing draw would redden on every run. The
    /// cost is the blind spot the first assertion names; the two after it are
    /// what the fold still catches.
    #[test]
    fn the_fold_numbers_per_side_not_across_the_two_sides() {
        let known = vec![AGENT_A.to_string()];
        let csharp_draw = "99999999-9999-4999-8999-999999999999";
        let rust_draw = "88888888-8888-4888-8989-888888888888";
        let mut csharp_fold = Fold::new(&known);
        let mut rust_fold = Fold::new(&known);
        let (csharp, count) = csharp_fold.canonicalise(&format!("<Owner>{csharp_draw}</Owner>"));
        let (rust, rust_count) = rust_fold.canonicalise(&format!("<Owner>{rust_draw}</Owner>"));
        assert_eq!((count, rust_count), (1, 1));
        assert_ne!(csharp_draw, rust_draw, "the two sides drew different ids");
        assert_eq!(
            csharp, rust,
            "and they fold to the same bytes, so a differing draw does not redden the compare"
        );

        // The other side's own set in another order folds to the same bytes too.
        let mut swapped = Fold::new(&known);
        let (swapped_body, _) =
            swapped.canonicalise(&format!("<A>{rust_draw}</A><B>{csharp_draw}</B>"));
        assert_eq!(swapped_body, "<A>generated-01</A><B>generated-02</B>");

        // What the fold does catch: a differing number of draws.
        let mut one_more = Fold::new(&known);
        let (extra, count) = one_more.canonicalise(&format!(
            "<Owner>{rust_draw}</Owner><Extra>{csharp_draw}</Extra>"
        ));
        assert_eq!(count, 2);
        assert_ne!(
            extra, csharp,
            "the extra draw has no slot on the other side"
        );

        // And a known id where the other side drew an unknown one.
        let mut kept = Fold::new(&known);
        let (kept_body, count) = kept.canonicalise(&format!("<Owner>{AGENT_A}</Owner>"));
        assert_eq!(count, 0);
        assert_ne!(kept_body, csharp, "a known id is pushed verbatim");
    }

    /// The encoder matches the recording's own bodies, which spell a space
    /// `%20` and leave the unreserved set alone.
    #[test]
    fn form_encode_matches_the_recording() {
        assert_eq!(form_encode("Added One"), "Added%20One");
        assert_eq!(form_encode("New Folder"), "New%20Folder");
        assert_eq!(
            form_encode(NON_ASCII_NAME),
            "%C3%9Cnicode%20N%C3%A1me%20%C3%A9"
        );
        assert_eq!(form_encode(""), "");
        assert_eq!(form_encode("a-b_c.d~e"), "a-b_c.d~e");
        assert!(form_encode("Tom & Jerry").contains("%26"));
    }

    /// The eight added cases, each labelled, and none carrying a placeholder.
    #[test]
    fn the_added_forms_carry_the_cases_the_recording_does_not() {
        let forms = read(added_forms());
        let labels: Vec<&str> = forms.iter().map(|form| form.label.as_str()).collect();
        assert_eq!(
            labels,
            vec![
                "a foreign owner reads another agent's folder",
                "a folder owned by a foreign principal",
                "a folder name with non-ASCII text",
                "an item name with non-ASCII text",
                "a move into a folder's own child",
                "a delete of a system folder the recording keeps",
                "create inventory of the fresh agent",
                "the server-drawn folder of the fresh agent",
            ]
        );
        for entry in &forms {
            assert!(!entry.body.contains('<'), "{}", entry.label);
            assert!(!entry.body.contains("generated-"), "{}", entry.label);
            assert!(entry.body.starts_with("METHOD="), "{}", entry.label);
            assert!(!entry.shard, "{}", entry.label);
            assert!(entry.recorded.is_none(), "{}", entry.label);
        }
        // The move asks for a parent that is the folder's own child, and the two
        // ids are the seeded chain's and no other.
        let move_form = &forms[4];
        let id = move_form
            .body
            .split("&ID=")
            .nth(1)
            .and_then(|rest| rest.split('&').next());
        let parent = move_form
            .body
            .split("&ParentID=")
            .nth(1)
            .and_then(|rest| rest.split('&').next());
        assert_eq!(id, Some(seeded_id(AGENT_A, index::A_CYCLE_PARENT).as_str()));
        assert_eq!(
            parent,
            Some(seeded_id(AGENT_A, index::A_CYCLE_CHILD).as_str())
        );
        // The delete addresses Body Parts, the system folder the recording keeps.
        let delete = &forms[5];
        assert!(
            delete
                .body
                .contains(&skeleton_id(AGENT_A, read(skeleton_position("Body Parts"))))
        );
    }

    /// The read filter takes the eleven read methods and leaves every write,
    /// including `CREATEUSERINVENTORY`, whose answer changes the store.
    ///
    /// The eleven are asserted in full and in order, as [`SKELETON`]'s names
    /// are, because nothing else counts what the filter let through: a rename
    /// or a drop leaves `cross_read` replaying fewer of the recording's forms
    /// and reporting a smaller number without reddening anything.
    #[test]
    fn the_read_filter_takes_the_eleven_read_methods() {
        let names: Vec<&str> = READ_METHODS.to_vec();
        assert_eq!(
            names,
            vec![
                "GETINVENTORYSKELETON",
                "GETROOTFOLDER",
                "GETFOLDERFORTYPE",
                "GETFOLDERCONTENT",
                "GETMULTIPLEFOLDERSCONTENT",
                "GETFOLDERITEMS",
                "GETITEM",
                "GETMULTIPLEITEMS",
                "GETFOLDER",
                "GETACTIVEGESTURES",
                "GETASSETPERMISSIONS",
            ]
        );
        assert_eq!(method_of("METHOD=GETFOLDER&ID=x"), Some("GETFOLDER"));
        assert_eq!(method_of("METHOD=nonsense"), Some("nonsense"));
        assert_eq!(method_of("PRINCIPAL=x"), None);
        assert_eq!(method_of(""), None);
        // The key is found wherever the body puts it, and the first occurrence
        // wins on a duplicate, as the guard at `ServerUtils.cs` 342 does: a
        // recorded body the pin reads is not one this filter drops.
        assert_eq!(method_of("PRINCIPAL=x&METHOD=GETFOLDER"), Some("GETFOLDER"));
        assert_eq!(
            method_of("METHOD=GETFOLDER&METHOD=nonsense"),
            Some("GETFOLDER")
        );
        assert_eq!(
            method_of("PRINCIPAL=x&=y&METHOD=GETFOLDER"),
            Some("GETFOLDER")
        );
        for write in [
            "CREATEUSERINVENTORY",
            "ADDFOLDER",
            "UPDATEFOLDER",
            "MOVEFOLDER",
            "DELETEFOLDERS",
            "PURGEFOLDER",
            "ADDITEM",
            "UPDATEITEM",
            "MOVEITEMS",
            "DELETEITEMS",
        ] {
            assert!(!READ_METHODS.contains(&write), "{write}");
        }
    }

    /// A recorded reply is lowercase hex, and an odd length, a non-hex digit, an
    /// uppercase digit or a leading `+` is an error rather than a truncation or
    /// a wrong byte. `u8::from_str_radix` takes the last two -- it answers
    /// `Ok(161)` for `"A1"` and `Ok(15)` for `"+f"`, both measured -- so the
    /// refusal is on the pair's own bytes and not on the parse, and the four
    /// refusals below are the only witness that it is.
    #[test]
    fn unhex_refuses_an_odd_length_and_a_non_hex_digit() {
        assert_eq!(unhex("3c3f786d6c").ok(), Some(b"<?xml".to_vec()));
        assert_eq!(unhex("").ok(), Some(Vec::new()));
        assert!(unhex("3c3").is_err());
        assert!(unhex("zz").is_err());
        assert!(unhex("A1").is_err());
        assert!(unhex("3C3F").is_err());
        assert!(unhex("+f").is_err());
        assert!(unhex("+F").is_err());
        // The same two pairs in the spelling the fixture records decode, so what
        // those four refuse is the spelling and not the value.
        assert_eq!(unhex("a1").ok(), Some(vec![0xa1]));
        assert_eq!(unhex("3c3f").ok(), Some(b"<?".to_vec()));
    }

    /// A cell that is whole and is a UUID no seed wrote is an id a server drew,
    /// and renders `generated` in the dump. A shorter or a longer hex run is not
    /// one, a name is not one, and neither is a uuid with a non-hex character in
    /// it: the test is the same 8-4-4-4-12 lowercase shape `uuid_at` reads.
    #[test]
    fn drawn_takes_a_whole_uuid_no_seed_wrote() {
        let known = vec!["11111111-1111-4111-8111-111111111111".to_string()];
        assert!(drawn("22222222-2222-4222-8222-222222222222", &known));
        assert!(!drawn("11111111-1111-4111-8111-111111111111", &known));
        assert!(!drawn("Objects", &known));
        assert!(!drawn("", &known));
        assert!(!drawn("11111111-1111-4111-8111-1111111111111", &known));
        assert!(!drawn("11111111-1111-4111-8111-11111111111", &known));
        assert!(!drawn("11111111-1111-4111-8111-11111111111Z", &known));
    }

    /// The fixture's steps are not all seed. One statement sits between its 193rd
    /// and 194th form, and a compare that moved it up front would answer the
    /// earlier forms against a state the pin was not in, so the split keeps the
    /// position the fixture gave it.
    #[test]
    fn the_recording_keeps_a_statement_the_fixture_places_between_forms() {
        let post = |label: &str| {
            serde_json::json!({
                "kind": "post",
                "label": label,
                "shard": false,
                "status": 200,
                "contentType": "application/xml",
                "reply": "",
                "body": format!("METHOD={label}"),
            })
        };
        let value = serde_json::json!({
            "known_uuids": [],
            "steps": [
                {"kind": "sql", "sql": "delete from inventoryfolders"},
                post("one"),
                {"kind": "sql", "sql": "insert into inventoryfolders (folderName) values ('two')"},
                post("two"),
            ],
        });
        let parsed = read(parse_recording(&value));
        assert_eq!(
            parsed.seed,
            vec!["delete from inventoryfolders".to_string()],
            "only the statements before the first form are the seed"
        );
        assert_eq!(
            parsed.late,
            vec![(
                1,
                "insert into inventoryfolders (folderName) values ('two')".to_string()
            )],
            "the statement after the first form keeps the position the fixture gave it"
        );
        assert_eq!(parsed.forms.len(), 2);
        assert!(parsed.known.is_empty());
    }

    /// The same fixture read with its statement last instead of between forms. The
    /// replay runs a late statement before each form and iterates the forms, so one
    /// placed after the last has no form to run before; keeping it at that position
    /// would have dropped it without a word, and the compare would have answered
    /// against a state the pin was never recorded in.
    #[test]
    fn the_recording_refuses_a_statement_the_fixture_places_after_its_last_form() {
        let value = serde_json::json!({
            "known_uuids": [],
            "steps": [
                {"kind": "sql", "sql": "delete from inventoryfolders"},
                {"kind": "post", "label": "one", "shard": false, "status": 200,
                 "contentType": "application/xml", "reply": "", "body": "METHOD=GETFOLDER"},
                {"kind": "sql", "sql": "insert into inventoryfolders (folderName) values ('two')"},
            ],
        });
        let parsed = parse_recording(&value);
        assert!(
            parsed.is_err(),
            "a statement after the last form must be refused and not kept"
        );
        let error = parsed.err().unwrap_or_default();
        assert!(
            error.contains("at 1") && error.contains("after its last form"),
            "the refusal names the position it cannot place: {error}"
        );
    }

    /// An empty store to read. `open` does not ask for a missing file to be created
    /// (sqlx-sqlite 0.8.6 defaults `create_if_missing` to false at
    /// `src/options/mod.rs:198`, and the live path never needs it because it copies
    /// the seed store into place first), so the file is made here: a zero-length file
    /// is an empty SQLite database and takes the statements below.
    #[cfg(target_os = "linux")]
    fn empty_store(path: &std::path::Path) -> Result<(), String> {
        std::fs::write(path, []).map_err(|error| {
            format!(
                "could not create the empty store {}: {error}",
                path.display()
            )
        })
    }

    /// The dump reads a cell's own type and not its column's. The store declares two
    /// `INTEGER` columns on `inventoryfolders` and twelve on `inventoryitems`
    /// (docs/found/Q28g2.md), and the first draft of `cell` read every cell as text
    /// and propagated the refusal, which reddened the first row the dump reached with
    /// `mismatched types; Rust type Option<String> ... is not compatible with SQL type
    /// INTEGER`. That fix had no witness: `cell` and `dump_store` are Linux-only and
    /// no test reached them, so putting the text-first read back would have passed
    /// this suite. This one does, over a store whose columns declare no type at all --
    /// the stronger form of the point, SQLite typing the value and not the column --
    /// and its one folder row covers all five branches of the dispatch: text, integer,
    /// NULL, a uuid the recording wrote and a uuid a server drew.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_dump_reads_a_cells_own_type_and_not_its_columns() {
        const KNOWN: &str = "11111111-1111-4111-8111-111111111111";
        const DRAWN: &str = "22222222-2222-4222-8222-222222222222";
        let store = std::env::temp_dir().join(format!("q28g2-cell-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&store);
        read(empty_store(&store));
        let folder_columns = FOLDER_COLUMNS.join(", ");
        let statements = vec![
            format!("CREATE TABLE inventoryfolders ({folder_columns})"),
            format!("CREATE TABLE inventoryitems ({})", ITEM_COLUMNS.join(", ")),
            // Positional against FOLDER_COLUMNS' own order, which is the order the
            // recording's seed writes them and the order the dump selects in.
            format!(
                "INSERT INTO inventoryfolders ({folder_columns}) VALUES \
                 ('Objects', 7, 3, '{KNOWN}', '{DRAWN}', NULL)"
            ),
        ];
        let counts = read(apply_seed(&store, &statements));
        assert_eq!(counts, (1, 0), "the store the dump reads");
        let dump = read(dump_store(&store, &[KNOWN.to_string()]));
        let _ = std::fs::remove_file(&store);
        assert!(
            dump.contains(
                "folderName=Objects type=7 version=3 \
                 folderID=11111111-1111-4111-8111-111111111111 agentID=generated \
                 parentFolderID=NULL"
            ),
            "each cell renders by its own value's type: {dump}"
        );
        assert!(dump.contains("-- inventoryfolders: 1 rows"), "{dump}");
        assert!(dump.contains("-- inventoryitems: 0 rows"), "{dump}");
    }

    /// A phase requires the two sides equal to each other and, where the
    /// recording answers, equal to it. A difference on either is an error naming
    /// the form, and the two reddens are different: one is a side that answered
    /// differently, the other a recording both sides agree with and differ from.
    #[test]
    fn the_compare_requires_the_two_sides_and_the_recording_to_agree() {
        let body = "<ServerResponse />";
        let forms = vec![
            recorded_form("a read", "METHOD=GETROOTFOLDER&PRINCIPAL=x", body),
            form("an added case", "METHOD=GETFOLDER&ID=y".to_string()),
        ];
        let same = vec![
            exchange(200, "application/xml", body),
            exchange(200, "application/xml", body),
        ];
        let (folded, recorded) = read(compare_phase(&forms, &same, &same));
        assert_eq!((folded, recorded), (0, 1), "only the recorded form counts");
        let other = vec![
            exchange(500, "text/plain", "nope"),
            exchange(200, "application/xml", body),
        ];
        let differs = compare_phase(&forms, &same, &other);
        assert!(differs.is_err());
        assert!(differs.err().is_some_and(|error| error.contains("a read")));
        // Both sides answer alike and the recording answers differently: the side
        // comparison alone would pass this.
        let lying = vec![
            exchange(200, "application/xml", "<ServerResponse/>"),
            exchange(200, "application/xml", "<ServerResponse/>"),
        ];
        let wrong = compare_phase(&forms, &lying, &lying);
        assert!(wrong.is_err());
        assert!(
            wrong
                .err()
                .is_some_and(|error| error.contains("the pin's recorded answer"))
        );
        // A count that differs is refused before any form is read.
        let short = compare_phase(&forms, &same, &[]);
        assert!(short.is_err());
        assert!(
            short
                .err()
                .is_some_and(|error| error.contains("HTTP count differs"))
        );
    }

    /// The fold counts only what it replaced, so a run that folds nothing says so.
    #[test]
    fn the_fold_counts_what_it_replaced() {
        let mut fold = Fold::new(&[AGENT_A.to_string()]);
        let (body, count) = fold.canonicalise(&format!("<A>{AGENT_A}</A>"));
        assert_eq!(count, 0);
        assert_eq!(body, format!("<A>{AGENT_A}</A>"));
    }
}
