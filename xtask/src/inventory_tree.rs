// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `cargo xtask live compare inventory-tree` (Q28g3).
//!
//! The P1.5 clause this command carries is "a folder tree of 10,000 items is
//! fetched with the time recorded beside C#'s". `docs/found/Q28g.md` records
//! that nothing seeded such a tree and that the committed store
//! `fixtures/db/sqlite/XInventoryStore.db` is the empty schema;
//! `docs/found/Q28g2.md` records the seeding decision this command builds on,
//! and this command is stacked on that branch because it reuses its harness.
//! It seeds one tree, copies that one store to both sides before either server
//! starts, fetches it through both, compares the content once and then times it.
//!
//! ## The tree
//!
//! One agent, `TREE_AGENT`, and 10,000 items over 240 nested folders: a root,
//! the 19 system folders `CreateUserInventory` makes under it, 20 branches under
//! the root and 10 leaves under each branch. Every id is fixed and derived from
//! the agent's own principal by `inventory_compare::seeded_id`, in the same
//! 8-4-4-4-12 shape and for the same reason — the shape `UUID(string)` reads
//! without dropping anything past its 36-character body. The seed takes nothing
//! from a real account and nothing from `fixtures/inventory/service.json`: it is
//! a function of the constants below, so every run seeds the same rows and the
//! two sides read states that are identical by construction and not by two runs
//! agreeing.
//!
//! What varies is the item's name (ten kinds by position, a non-ASCII name every
//! 500th item, four descriptions), its permissions (five `PermissionMask` values
//! from `Util.cs` 54-90 across the five permission columns, assigned at different
//! divisors so no two columns move together), its types (`AssetType`,
//! `InventoryType` and the wearable `Flags`, pools measured from the pin's own
//! referenced `OpenMetaverse.Types.dll` at Pin10 the way Q28g2 measured them,
//! because none of the three enums is declared anywhere in the pin's tree), its
//! sale type and price, and its asset id. The creation date is fixed, so a read
//! of a seeded row is off the run's clock, as Q28g2's is.
//!
//! ## The three calls
//!
//! The calls a viewer's login and first inventory open cause, over the one route
//! both servers serve (`POST /xinventory`):
//!
//! 1. **the skeleton** — one `GETINVENTORYSKELETON`, the folder tree with no
//!    items (`XInventoryInConnector.cs` 252-278);
//! 2. **the folder contents** — one `GETFOLDERCONTENT` per folder, 240 of them,
//!    which between them return every folder row under the root and every item;
//! 3. **the region's fetch path** — `GETMULTIPLEFOLDERSCONTENT`, the batched read
//!    the region issues through `RemoteXInventoryServiceConnector.cs` 209 and
//!    `FetchInvDescHandler.cs` 353, over the 200 leaves in chunks of
//!    `TREE_BATCH_LEAVES`.
//!
//! The region's own capability handler (`FetchInventory2`,
//! `crates/ferroan-region/src/fetch_caps.rs`, bounded by `inventory.fetch-folders`,
//! `inventory.fetch-items` and `inventory.fetch-llsd`) is a different surface: it
//! needs a region and a client, and this command starts neither, as Q28g2's does
//! not. `docs/found/Q28g3.md` records that reading and what the other one would
//! cost.
//!
//! ## The comparison and the timing
//!
//! Every id in a reply is one the seed wrote, because nothing here creates a
//! folder or an item: no server draws an id, so — unlike Q28g2's compare, whose
//! `CREATEUSERINVENTORY` makes `UUID.Random()` draws — **nothing is folded** and
//! the two sides are required to be byte-equal on status, content type and body.
//! The content pass also counts the rows each answer carries and requires the
//! three classes to account for the whole tree between them.
//!
//! Then one untimed warm-up pass per side, then `TREE_REPS` repetitions per side
//! **interleaved** — one C# pass, one Ferroan pass, and so on — so a box whose
//! load drifts during the run moves both sides together. Each pass is timed as a
//! whole and per call class, and the report gives each side's median with its
//! min-max spread. Both `ferroan-robust` processes are **release** builds; the C#
//! side is the Release publish `cargo xtask live build` makes. Setup — the seed,
//! the copies and the two servers starting — is outside every figure.
//!
//! Each figure is a median of `TREE_REPS` runs on one box, not a performance
//! claim, and the command is in no CI job: a timing run on a shared runner
//! measures the runner. `docs/found/Q28g3.md` proposes where it belongs.

use std::process::ExitCode;

use crate::live;

pub(crate) fn compare_inventory_tree() -> ExitCode {
    live::finish(compare_inventory_tree_inner())
}

fn compare_inventory_tree_inner() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        compare_linux()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("cargo xtask live compare inventory-tree runs on Linux".to_string())
    }
}

// ---------------------------------------------------------------------------
// The tree
// ---------------------------------------------------------------------------

/// The agent the tree belongs to. It is in no fixture's `known_uuids`, no
/// recorded form names it, and the store this command seeds carries it alone.
#[cfg(any(target_os = "linux", test))]
const TREE_AGENT: &str = "9e9e9e9e-9e9e-4e9e-8e9e-9e9e9e9e9e9e";

/// The tree's id offsets, inside `seeded_id`'s twelve-hex-digit tail. The folder
/// offsets run 0 (the root), 1-19 (the system folders), 100-119 (the branches)
/// and 200-399 (the leaves), so no two folders meet; the items and the asset ids
/// take ranges of their own.
#[cfg(any(target_os = "linux", test))]
mod tree_index {
    pub(super) const FOLDER: u64 = 0x0100_0000;
    pub(super) const ITEM: u64 = 0x0200_0000;
    pub(super) const ASSET: u64 = 0x0300_0000;
    pub(super) const BRANCH: u64 = 100;
    pub(super) const LEAF: u64 = 200;
}

/// Branches under the root, and leaves under each branch.
#[cfg(any(target_os = "linux", test))]
const TREE_BRANCHES: usize = 20;
#[cfg(any(target_os = "linux", test))]
const TREE_LEAVES: usize = 10;
/// The items the tree carries, the figure the row names.
#[cfg(any(target_os = "linux", test))]
const TREE_ITEMS: usize = 10_000;
/// One leaf's item count, taken in rotation. The pattern sums to 500, so
/// `TREE_BRANCHES` branches of `TREE_LEAVES` leaves carry exactly `TREE_ITEMS`
/// items whatever rotation a branch applies; a test holds that arithmetic rather
/// than a count typed here.
#[cfg(any(target_os = "linux", test))]
const TREE_COUNTS: [usize; 10] = [25, 35, 45, 50, 55, 60, 65, 70, 75, 20];
/// How many leaves one batched answer asks for. The bound it is for is
/// `http.query-bytes`, the size at which this harness stops reading a reply, and
/// the measured worst chunk is reported against it rather than assumed.
#[cfg(any(target_os = "linux", test))]
const TREE_BATCH_LEAVES: usize = 5;
/// Timed repetitions per side. Odd, so the median is one of the runs and not the
/// mean of two.
#[cfg(any(target_os = "linux", test))]
const TREE_REPS: usize = 7;
/// Every 500th item carries a name with non-ASCII text in it, so the encoder's
/// UTF-8 path is exercised on 20 of the 10,000 rather than on none.
#[cfg(any(target_os = "linux", test))]
const TREE_NON_ASCII_EVERY: usize = 500;
/// The asset ids the items cycle through. One per 64 items would make the column
/// a constant; sixty-four keeps the reply's asset ids varied and the seed small.
#[cfg(any(target_os = "linux", test))]
const TREE_ASSETS: usize = 64;

/// The suffix this command gives its stores, logs and inis, so a run of it and a
/// run of `live compare inventory` never share a file in the run directory.
#[cfg(target_os = "linux")]
const TREE_SUFFIX: &str = "-tree";
/// The Cargo profile the Ferroan side runs under. This command times the two
/// servers, so both are release; `live compare inventory` runs a `dev` one
/// because it compares answers and not times. The C# side is a Release publish
/// either way (`live::grid_server_binary`).
#[cfg(target_os = "linux")]
const TREE_PROFILE: &str = "release";

/// The item name kinds, by position. Each name carries its position, so the ten
/// thousand names are distinct and an answer's item order is visible in it.
#[cfg(any(target_os = "linux", test))]
const TREE_ITEM_KINDS: &[&str] = &[
    "Note", "Script", "Texture", "Sound", "Clothing", "Gesture", "Landmark", "Notecard", "Object",
    "Wearable",
];

/// The four descriptions, by position. Two of the four are empty, standing for
/// the rows a real inventory carries with no description at all; the pool cycles
/// by position, so 5,000 items of the 10,000 carry one and 5,000 carry none.
#[cfg(any(target_os = "linux", test))]
const TREE_DESCRIPTIONS: &[&str] = &["", "Seeded by Q28g3", "A tree item", ""];

/// `PermissionMask` values from `Util.cs` 54-90 at Pin10: None, Copy,
/// Transfer|Modify|Copy, All (0x8e000, which the pin's own comment says does not
/// contain Export) and AllAndExport.
#[cfg(any(target_os = "linux", test))]
const TREE_PERMS: &[i64] = &[0x0, 0x8000, 0xe000, 0x8e000, 0x9e000];

/// `AssetType` and `InventoryType` members, measured from the pin's referenced
/// `OpenMetaverse.Types.dll` at Pin10 the way Q28g2 measured them.
#[cfg(any(target_os = "linux", test))]
const TREE_ASSET_TYPES: &[i32] = &[0, 1, 3, 5, 6, 7, 10, 13, 20, 21];
#[cfg(any(target_os = "linux", test))]
const TREE_INV_TYPES: &[i32] = &[0, 1, 3, 6, 7, 10, 17, 18, 19, 20];
/// `WearableType` members, the same measurement. Most items carry 0, which is
/// what the recording's own items carry; the rest carry a wearable's type.
#[cfg(any(target_os = "linux", test))]
const TREE_FLAGS: &[i64] = &[0, 0, 0, 0, 1, 2, 3, 4, 5, 16];

/// `FolderType` members for the branches and the leaves, the same measurement.
/// The root and the 19 system folders carry the types `inventory_compare`'s
/// `SKELETON` already pins against `XInventoryService.cs` 166-210.
#[cfg(any(target_os = "linux", test))]
const TREE_FOLDER_TYPES: &[i32] = &[6, 5, 20, 21, 3, 7, 10, 49];

/// One seeded folder.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug)]
struct TreeFolder {
    id: String,
    name: String,
    kind: i32,
    parent: String,
}

/// One seeded item's five permission columns.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Clone, Copy)]
struct TreePerms {
    next: i64,
    current: i64,
    base: i64,
    every_one: i64,
    group: i64,
}

/// One seeded item.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug)]
struct TreeItem {
    id: String,
    asset: String,
    folder: String,
    name: String,
    description: String,
    asset_type: i32,
    inv_type: i32,
    flags: i64,
    perms: TreePerms,
    sale_type: i64,
    sale_price: i64,
}

/// The whole tree: its folders, its items and the leaves in the order the
/// batched fetch asks for them.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug)]
struct Tree {
    folders: Vec<TreeFolder>,
    items: Vec<TreeItem>,
    leaves: Vec<String>,
}

#[cfg(any(target_os = "linux", test))]
fn tree_folder_id(value: u64) -> String {
    crate::inventory_compare::seeded_id(TREE_AGENT, tree_index::FOLDER + value)
}

#[cfg(any(target_os = "linux", test))]
fn tree_item_id(value: u64) -> String {
    crate::inventory_compare::seeded_id(TREE_AGENT, tree_index::ITEM + value)
}

#[cfg(any(target_os = "linux", test))]
fn tree_asset_id(value: u64) -> String {
    crate::inventory_compare::seeded_id(TREE_AGENT, tree_index::ASSET + value)
}

#[cfg(any(target_os = "linux", test))]
fn tree_item(position: usize, folder: &str) -> TreeItem {
    let kinds = TREE_ITEM_KINDS;
    let name = if position.is_multiple_of(TREE_NON_ASCII_EVERY) {
        format!("Ünicode {position:04} é")
    } else {
        format!("{} {position:04}", kinds[position % kinds.len()])
    };
    let perms = TREE_PERMS;
    TreeItem {
        id: tree_item_id(position as u64),
        asset: tree_asset_id((position % TREE_ASSETS) as u64),
        folder: folder.to_string(),
        name,
        description: TREE_DESCRIPTIONS[position % TREE_DESCRIPTIONS.len()].to_string(),
        asset_type: TREE_ASSET_TYPES[position % TREE_ASSET_TYPES.len()],
        inv_type: TREE_INV_TYPES[position % TREE_INV_TYPES.len()],
        flags: TREE_FLAGS[position % TREE_FLAGS.len()],
        perms: TreePerms {
            next: perms[position % perms.len()],
            current: perms[(position / 3) % perms.len()],
            base: perms[(position / 7) % perms.len()],
            every_one: perms[(position / 11) % perms.len()],
            group: perms[(position / 13) % perms.len()],
        },
        sale_type: (position % 4) as i64,
        sale_price: ((position % 7) * 10) as i64,
    }
}

/// Build the tree. It is a pure function of the constants above: no clock, no
/// random draw and no input, so every run seeds the same rows.
#[cfg(any(target_os = "linux", test))]
fn tree() -> Tree {
    use crate::inventory_compare::{ROOT_FOLDER_NAME, ROOT_FOLDER_TYPE, SKELETON, ZERO};
    let root = TreeFolder {
        id: tree_folder_id(0),
        name: ROOT_FOLDER_NAME.to_string(),
        kind: ROOT_FOLDER_TYPE,
        parent: ZERO.to_string(),
    };
    let mut folders = vec![root];
    for (position, (kind, name)) in SKELETON.iter().enumerate() {
        folders.push(TreeFolder {
            id: tree_folder_id(1 + offset(position)),
            name: (*name).to_string(),
            kind: *kind,
            parent: folders[0].id.clone(),
        });
    }
    let parent = folders[0].id.clone();
    let mut leaves = Vec::new();
    let mut items = Vec::new();
    let mut position = 0usize;
    for branch in 0..TREE_BRANCHES {
        let branch_id = tree_folder_id(tree_index::BRANCH + offset(branch));
        folders.push(TreeFolder {
            id: branch_id.clone(),
            name: format!("Branch {branch:02}"),
            kind: TREE_FOLDER_TYPES[branch % TREE_FOLDER_TYPES.len()],
            parent: parent.clone(),
        });
        for leaf in 0..TREE_LEAVES {
            let slot = branch * TREE_LEAVES + leaf;
            let leaf_id = tree_folder_id(tree_index::LEAF + offset(slot));
            folders.push(TreeFolder {
                id: leaf_id.clone(),
                name: format!("Branch {branch:02} Leaf {leaf:02}"),
                kind: TREE_FOLDER_TYPES[slot % TREE_FOLDER_TYPES.len()],
                parent: branch_id.clone(),
            });
            leaves.push(leaf_id.clone());
            let count = TREE_COUNTS[(slot + branch) % TREE_COUNTS.len()];
            for _ in 0..count {
                items.push(tree_item(position, &leaf_id));
                position += 1;
            }
        }
    }
    Tree {
        folders,
        items,
        leaves,
    }
}

/// A `usize` position as the `u64` an id offset takes. The positions are loop
/// counters bounded by the constants above, so the fallback is unreachable; the
/// shape is the one `inventory_compare::skeleton_id` uses, and `tree_checks`
/// holds the uniqueness the fallback would break.
#[cfg(any(target_os = "linux", test))]
fn offset(position: usize) -> u64 {
    u64::try_from(position).unwrap_or(0)
}

/// The folder count the tree carries: the root, the 19 system folders, and one
/// branch plus `TREE_LEAVES` leaves per branch.
#[cfg(any(target_os = "linux", test))]
fn tree_folder_count() -> usize {
    1 + crate::inventory_compare::SKELETON.len() + TREE_BRANCHES * (1 + TREE_LEAVES)
}

/// The checks the seed and the comparison depend on, run before anything is
/// written: the two counts the row names, every id unique, and every parent and
/// folder reference a row the tree itself holds. A tree that fails one of them is
/// an error and not a smaller tree, because the content pass counts rows against
/// these numbers.
#[cfg(any(target_os = "linux", test))]
fn tree_checks(tree: &Tree) -> Result<(), String> {
    use std::collections::BTreeSet;
    if tree.items.len() != TREE_ITEMS {
        return Err(format!(
            "the tree carries {} items and not the {TREE_ITEMS} the row names",
            tree.items.len()
        ));
    }
    if tree.folders.len() != tree_folder_count() {
        return Err(format!(
            "the tree carries {} folders and not {}",
            tree.folders.len(),
            tree_folder_count()
        ));
    }
    if tree.leaves.len() != TREE_BRANCHES * TREE_LEAVES {
        return Err(format!(
            "the tree carries {} leaves and not {}",
            tree.leaves.len(),
            TREE_BRANCHES * TREE_LEAVES
        ));
    }
    let mut folder_ids = BTreeSet::new();
    for folder in &tree.folders {
        if !folder_ids.insert(folder.id.as_str()) {
            return Err(format!(
                "the tree writes one folder id twice: {}",
                folder.id
            ));
        }
    }
    let mut item_ids = BTreeSet::new();
    for item in &tree.items {
        if !item_ids.insert(item.id.as_str()) {
            return Err(format!("the tree writes one item id twice: {}", item.id));
        }
        if !folder_ids.contains(item.folder.as_str()) {
            return Err(format!(
                "item {} sits in folder {} and the tree holds no such folder",
                item.id, item.folder
            ));
        }
    }
    for folder in &tree.folders {
        if folder.parent == crate::inventory_compare::ZERO {
            continue;
        }
        if !folder_ids.contains(folder.parent.as_str()) {
            return Err(format!(
                "folder {} has parent {} and the tree holds no such folder",
                folder.id, folder.parent
            ));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The seed
// ---------------------------------------------------------------------------

/// One row as its column names and the values that go under them, in the order
/// the store's own dump reads them. Building the statement from the column
/// constant and not from a second list of the same names is what keeps the seed
/// and the dump from drifting apart, and a test holds the order of both.
#[cfg(any(target_os = "linux", test))]
type TreeRow = Vec<(&'static str, String)>;

#[cfg(any(target_os = "linux", test))]
fn folder_row(folder: &TreeFolder) -> TreeRow {
    use crate::inventory_compare::quote;
    vec![
        ("folderName", quote(&folder.name)),
        ("type", folder.kind.to_string()),
        ("version", "1".to_string()),
        ("folderID", quote(&folder.id)),
        ("agentID", quote(TREE_AGENT)),
        ("parentFolderID", quote(&folder.parent)),
    ]
}

#[cfg(any(target_os = "linux", test))]
fn item_row(item: &TreeItem) -> TreeRow {
    use crate::inventory_compare::{SEEDED_CREATION, ZERO, quote};
    vec![
        ("assetID", quote(&item.asset)),
        ("assetType", item.asset_type.to_string()),
        ("inventoryName", quote(&item.name)),
        ("inventoryDescription", quote(&item.description)),
        ("inventoryNextPermissions", item.perms.next.to_string()),
        (
            "inventoryCurrentPermissions",
            item.perms.current.to_string(),
        ),
        ("invType", item.inv_type.to_string()),
        ("creatorID", quote(TREE_AGENT)),
        ("inventoryBasePermissions", item.perms.base.to_string()),
        (
            "inventoryEveryOnePermissions",
            item.perms.every_one.to_string(),
        ),
        ("salePrice", item.sale_price.to_string()),
        ("saleType", item.sale_type.to_string()),
        ("creationDate", SEEDED_CREATION.to_string()),
        ("groupID", quote(ZERO)),
        ("groupOwned", "0".to_string()),
        ("flags", item.flags.to_string()),
        ("inventoryID", quote(&item.id)),
        ("parentFolderID", quote(&item.folder)),
        ("avatarID", quote(TREE_AGENT)),
        ("inventoryGroupPermissions", item.perms.group.to_string()),
        ("experienceID", quote(ZERO)),
    ]
}

#[cfg(any(target_os = "linux", test))]
fn insert_sql(table: &str, row: &TreeRow) -> String {
    let mut columns = String::new();
    let mut values = String::new();
    for (position, (column, value)) in row.iter().enumerate() {
        if position > 0 {
            columns.push_str(", ");
            values.push_str(", ");
        }
        columns.push_str(column);
        values.push_str(value);
    }
    format!("insert into {table} ({columns}) values ({values})")
}

/// The statements the seed writes: every folder, then every item.
#[cfg(any(target_os = "linux", test))]
fn tree_seed(tree: &Tree) -> Vec<String> {
    let mut out = Vec::with_capacity(tree.folders.len() + tree.items.len());
    for folder in &tree.folders {
        out.push(insert_sql("inventoryfolders", &folder_row(folder)));
    }
    for item in &tree.items {
        out.push(insert_sql("inventoryitems", &item_row(item)));
    }
    out
}

// ---------------------------------------------------------------------------
// The forms
// ---------------------------------------------------------------------------

/// The three calls' forms, in the order the fetch makes them.
#[cfg(any(target_os = "linux", test))]
struct TreeForms {
    skeleton: crate::inventory_compare::Form,
    contents: Vec<crate::inventory_compare::Form>,
    batch: Vec<crate::inventory_compare::Form>,
    /// The largest item count one batched answer carries, counted from the seed
    /// and not assumed. It is the figure the reply-size bound is read against.
    largest_batch: usize,
}

#[cfg(any(target_os = "linux", test))]
fn tree_forms(tree: &Tree) -> Result<TreeForms, String> {
    use crate::inventory_compare::{form, form_encode};
    let agent = form_encode(TREE_AGENT);
    let skeleton = form(
        "the skeleton",
        format!("METHOD=GETINVENTORYSKELETON&PRINCIPAL={agent}"),
    );
    let mut contents = Vec::with_capacity(tree.folders.len());
    for folder in &tree.folders {
        contents.push(form(
            &format!("the content of folder {}", folder.id),
            format!(
                "METHOD=GETFOLDERCONTENT&PRINCIPAL={agent}&FOLDER={}",
                form_encode(&folder.id)
            ),
        ));
    }
    let mut batch = Vec::new();
    let mut largest_batch = 0usize;
    let mut chunk: Vec<&str> = Vec::with_capacity(TREE_BATCH_LEAVES);
    for leaf in &tree.leaves {
        chunk.push(leaf);
        if chunk.len() < TREE_BATCH_LEAVES {
            continue;
        }
        let ids: Vec<String> = chunk.iter().map(|leaf| form_encode(leaf)).collect();
        let count = ids.len();
        let items = tree
            .items
            .iter()
            .filter(|item| chunk.contains(&item.folder.as_str()))
            .count();
        largest_batch = largest_batch.max(items);
        batch.push(form(
            &format!(
                "batched content {} of {}",
                batch.len() + 1,
                tree.leaves.len() / TREE_BATCH_LEAVES
            ),
            format!(
                "METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL={agent}&FOLDERS={}&COUNT={count}",
                ids.join(",")
            ),
        ));
        chunk.clear();
    }
    if !chunk.is_empty() {
        return Err(format!(
            "the tree leaves {} folders unbatched and TREE_BATCH_LEAVES is {TREE_BATCH_LEAVES}",
            chunk.len()
        ));
    }
    if batch.is_empty() {
        return Err("the tree carries no leaf to batch".to_string());
    }
    if contents.len() != tree.folders.len() || contents.is_empty() {
        return Err("the tree built no folder-content form".to_string());
    }
    Ok(TreeForms {
        skeleton,
        contents,
        batch,
        largest_batch,
    })
}

/// An empty `TreeForms`, for the test helper that reads a `Result` out without
/// `unwrap` or `expect`, which the workspace denies.
#[cfg(test)]
fn empty_forms() -> TreeForms {
    TreeForms {
        skeleton: crate::inventory_compare::form("skeleton", String::new()),
        contents: Vec::new(),
        batch: Vec::new(),
        largest_batch: 0,
    }
}

// ---------------------------------------------------------------------------
// The run
// ---------------------------------------------------------------------------

/// One side's answer to one form.
#[cfg(any(target_os = "linux", test))]
struct Answer {
    status: u16,
    content_type: String,
    body: String,
}

/// One fetch of the whole tree through one server: the three classes timed apart
/// and the pass timed as a whole.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Clone, Copy)]
struct TimedPass {
    total_ms: u128,
    skeleton_ms: u128,
    contents_ms: u128,
    batch_ms: u128,
}

/// The three classes' index ranges over one pass's answers: 0 is the skeleton,
/// 1 the folder contents and 2 the batched fetch.
#[cfg(any(target_os = "linux", test))]
fn class_of(index: usize, forms: &TreeForms) -> usize {
    if index == 0 {
        0
    } else if index <= forms.contents.len() {
        1
    } else {
        2
    }
}

/// Post every form to one side and time it. `keep` holds the answers, which the
/// comparison pass needs and the timed passes do not: a timed pass would carry
/// ten megabytes of body it throws away, and that allocation is part of what the
/// figure is meant to measure.
#[cfg(target_os = "linux")]
fn run_pass(
    side: &crate::inventory_compare::Side,
    forms: &TreeForms,
    keep: bool,
) -> Result<(TimedPass, Vec<Answer>), String> {
    let expected = 1 + forms.contents.len() + forms.batch.len();
    let total = std::time::Instant::now();
    let mut replies = 0usize;
    let mut answers: Vec<Answer> = if keep {
        Vec::with_capacity(expected)
    } else {
        Vec::new()
    };
    let classes: [&[crate::inventory_compare::Form]; 3] = [
        std::slice::from_ref(&forms.skeleton),
        &forms.contents,
        &forms.batch,
    ];
    let mut class_ms = [0u128; 3];
    for (slot, entries) in class_ms.iter_mut().zip(classes) {
        let started = std::time::Instant::now();
        for entry in entries {
            let (status, content_type, body) = side.post(entry)?;
            if status != 200 {
                return Err(format!("{} answered {status}", entry.label));
            }
            replies += 1;
            if keep {
                answers.push(Answer {
                    status,
                    content_type,
                    body,
                });
            }
        }
        *slot = started.elapsed().as_millis();
    }
    if replies != expected {
        return Err(format!(
            "the pass posted {replies} answers and the run has {expected} forms"
        ));
    }
    Ok((
        TimedPass {
            total_ms: total.elapsed().as_millis(),
            skeleton_ms: class_ms[0],
            contents_ms: class_ms[1],
            batch_ms: class_ms[2],
        },
        answers,
    ))
}

/// What the content pass measured: how many forms it compared, the largest
/// answer, the largest answer of each class, and the bytes an item row costs in a
/// batched answer, measured over the whole tree rather than from one sample.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug)]
struct ContentCheck {
    forms: usize,
    largest_reply: usize,
    largest_by_class: [usize; 3],
    batch_bytes: usize,
    batch_items: usize,
}

#[cfg(any(target_os = "linux", test))]
fn count_of(body: &str, marker: &str) -> usize {
    body.matches(marker).count()
}

/// Where two replies first differ: the byte offset, the two lengths, and a window
/// of each side around the offset cut on a character boundary. An answer is one
/// line of XML hundreds of kilobytes long, so a line diff would say nothing and a
/// whole body in an error would bury the run's log.
#[cfg(any(target_os = "linux", test))]
fn first_difference(left: &str, right: &str) -> String {
    const WINDOW: usize = 160;
    let offset = left
        .bytes()
        .zip(right.bytes())
        .position(|(one, other)| one != other)
        .unwrap_or_else(|| left.len().min(right.len()));
    let start = offset.saturating_sub(WINDOW / 2);
    let window = |text: &str| -> String {
        let mut begin = start.min(text.len());
        while begin > 0 && !text.is_char_boundary(begin) {
            begin -= 1;
        }
        let mut end = (begin + WINDOW).min(text.len());
        while end < text.len() && !text.is_char_boundary(end) {
            end += 1;
        }
        text[begin..end].to_string()
    };
    format!(
        "the two bodies first differ at byte {offset} of {} and {}\ncsharp: …{}\nferroan: …{}",
        left.len(),
        right.len(),
        window(left),
        window(right),
    )
}

/// The content comparison: the two sides equal on all three fields, byte for
/// byte, and the three classes accounting for the whole tree between them.
#[cfg(any(target_os = "linux", test))]
fn compare_content(
    forms: &TreeForms,
    csharp: &[Answer],
    ferroan: &[Answer],
) -> Result<ContentCheck, String> {
    let expected = 1 + forms.contents.len() + forms.batch.len();
    if csharp.len() != ferroan.len() || csharp.len() != expected {
        return Err(format!(
            "the two sides answered {} and {} forms and the run posted {}",
            csharp.len(),
            ferroan.len(),
            expected
        ));
    }
    let mut largest = 0usize;
    let mut largest_by_class = [0usize; 3];
    let mut batch_bytes = 0usize;
    let mut batch_items = 0usize;
    let mut content_folders = 0usize;
    let mut content_items = 0usize;
    for (index, (left, right)) in csharp.iter().zip(ferroan.iter()).enumerate() {
        let class = class_of(index, forms);
        if left.status != right.status
            || left.content_type != right.content_type
            || left.body.as_bytes() != right.body.as_bytes()
        {
            return Err(format!(
                "the two sides differ at form {} ({} of {})\ncsharp: {} {}\nferroan: {} {}\n{}",
                index + 1,
                label_of(index, forms),
                expected,
                left.status,
                left.content_type,
                right.status,
                right.content_type,
                first_difference(&left.body, &right.body),
            ));
        }
        largest_by_class[class] = largest_by_class[class].max(left.body.len());
        largest = largest.max(left.body.len());
        match class {
            0 => {
                let folders = count_of(&left.body, "<folder_");
                if folders != tree_folder_count() {
                    return Err(format!(
                        "the skeleton carries {folders} folder rows and the tree has {}",
                        tree_folder_count()
                    ));
                }
                let items = count_of(&left.body, "<item_");
                if items != 0 {
                    return Err(format!(
                        "the skeleton carries {items} item rows and it answers with folders only"
                    ));
                }
            }
            1 => {
                content_folders += count_of(&left.body, "<folder_");
                content_items += count_of(&left.body, "<item_");
            }
            _ => {
                batch_bytes += left.body.len();
                batch_items += count_of(&left.body, "<item_");
                let folders = count_of(&left.body, "<folder_");
                if folders != 0 {
                    return Err(format!(
                        "a batched answer carries {folders} folder rows and the leaves it asks \
                         for hold none"
                    ));
                }
            }
        }
    }
    let children = tree_folder_count() - 1;
    if content_folders != children {
        return Err(format!(
            "the folder-content answers carry {content_folders} folder rows and the tree has \
             {children} folders under its root"
        ));
    }
    if content_items != TREE_ITEMS {
        return Err(format!(
            "the folder-content answers carry {content_items} item rows and the tree has \
             {TREE_ITEMS} items"
        ));
    }
    if batch_items != TREE_ITEMS {
        return Err(format!(
            "the batched answers carry {batch_items} item rows and the tree has {TREE_ITEMS} items"
        ));
    }
    Ok(ContentCheck {
        forms: csharp.len(),
        largest_reply: largest,
        largest_by_class,
        batch_bytes,
        batch_items,
    })
}

#[cfg(any(target_os = "linux", test))]
fn label_of(index: usize, forms: &TreeForms) -> String {
    if index == 0 {
        return forms.skeleton.label.clone();
    }
    if index <= forms.contents.len() {
        return forms.contents[index - 1].label.clone();
    }
    forms
        .batch
        .get(index - 1 - forms.contents.len())
        .map_or_else(
            || format!("form {}", index + 1),
            |entry| entry.label.clone(),
        )
}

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
    let tree = tree();
    tree_checks(&tree)?;
    let forms = tree_forms(&tree)?;
    let seed = tree_seed(&tree);
    let master = tree_master(&seed)?;
    let csharp_store = crate::inventory_compare::side_store("csharp", TREE_SUFFIX)?;
    let ferroan_store = crate::inventory_compare::side_store("ferroan", TREE_SUFFIX)?;
    crate::form_compare::copy_database(&master, &csharp_store)?;
    crate::form_compare::copy_database(&master, &ferroan_store)?;
    println!(
        "live: inventory-tree seeded {} statements into {} ({} folders, {} items) and copied that \
         one store to both sides",
        seed.len(),
        master.display(),
        tree.folders.len(),
        tree.items.len()
    );
    let csharp =
        crate::inventory_compare::start_side("csharp", &csharp_store, TREE_SUFFIX, TREE_PROFILE)?;
    let ferroan =
        crate::inventory_compare::start_side("ferroan", &ferroan_store, TREE_SUFFIX, TREE_PROFILE)?;
    let (_, csharp_answers) = run_pass(&csharp, &forms, true)?;
    let (_, ferroan_answers) = run_pass(&ferroan, &forms, true)?;
    let check = compare_content(&forms, &csharp_answers, &ferroan_answers)?;
    println!(
        "live: inventory-tree {} forms byte-equal on status, content type and body, nothing \
         folded; the largest answer is {} bytes",
        check.forms, check.largest_reply
    );
    // One untimed warm-up pass per side, after the comparison and before the
    // first timed one, as the row asks and as `fsasset_live.rs` does.
    let warmup = run_pass(&csharp, &forms, false)?.0;
    println!(
        "live: inventory-tree warm-up {}",
        pass_line("csharp", &warmup)
    );
    let warmup = run_pass(&ferroan, &forms, false)?.0;
    println!(
        "live: inventory-tree warm-up {}",
        pass_line("ferroan", &warmup)
    );
    let mut csharp_times = Vec::with_capacity(TREE_REPS);
    let mut ferroan_times = Vec::with_capacity(TREE_REPS);
    for rep in 1..=TREE_REPS {
        let pass = run_pass(&csharp, &forms, false)?.0;
        println!(
            "live: inventory-tree repetition {rep} of {TREE_REPS} {}",
            pass_line("csharp", &pass)
        );
        csharp_times.push(pass);
        let pass = run_pass(&ferroan, &forms, false)?.0;
        println!(
            "live: inventory-tree repetition {rep} of {TREE_REPS} {}",
            pass_line("ferroan", &pass)
        );
        ferroan_times.push(pass);
    }
    let seconds = started.elapsed().as_secs();
    Ok(report(
        &tree,
        &forms,
        &check,
        &csharp_times,
        &ferroan_times,
        seconds,
    ))
}

/// Build the one master store: a copy of the committed empty schema, the tree's
/// statements applied to it in one transaction, and the row counts read back.
/// One transaction and not `inventory_compare::apply_seed`'s one statement at a
/// time, because the committed store is in the `delete` journal mode and 10,240
/// autocommitted inserts would each fsync it.
#[cfg(target_os = "linux")]
fn tree_master(seed: &[String]) -> Result<std::path::PathBuf, String> {
    let run = live::scratch_run();
    std::fs::create_dir_all(&run)
        .map_err(|error| format!("could not create {}: {error}", run.display()))?;
    let source = crate::repo_root().join(crate::inventory_compare::STORE_FIXTURE);
    if !source.is_file() {
        return Err(format!("missing {}", source.display()));
    }
    let master = run.join("inventory-tree-seed.db");
    crate::form_compare::copy_database(&source, &master)?;
    let (folders, items) = apply_tree_seed(&master, seed)?;
    if folders as usize != tree_folder_count() || items as usize != TREE_ITEMS {
        return Err(format!(
            "the seeded store holds {folders} folders and {items} items and the tree is {} and {TREE_ITEMS}",
            tree_folder_count()
        ));
    }
    println!("live: inventory-tree the seeded store holds {folders} folders and {items} items");
    Ok(master)
}

#[cfg(target_os = "linux")]
fn apply_tree_seed(
    database: &std::path::Path,
    statements: &[String],
) -> Result<(i64, i64), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not start the seed runtime: {error}"))?;
    runtime.block_on(async {
        use sqlx::Connection;
        let mut conn = crate::inventory_compare::open(database).await?;
        sqlx::query("BEGIN")
            .execute(&mut conn)
            .await
            .map_err(|error| format!("could not open the seed transaction: {error}"))?;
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
        sqlx::query("COMMIT")
            .execute(&mut conn)
            .await
            .map_err(|error| format!("could not commit the seed transaction: {error}"))?;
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
            .map_err(|error| format!("could not close {}: {error}", database.display()))?;
        Ok((folders.0, items.0))
    })
}

// ---------------------------------------------------------------------------
// The report
// ---------------------------------------------------------------------------

#[cfg(any(target_os = "linux", test))]
fn median(values: &[u128]) -> Result<u128, String> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    match sorted.len() {
        0 => Err("nothing was timed".to_string()),
        1 => Ok(sorted[0]),
        length => {
            let middle = length / 2;
            Ok(match length % 2 {
                0 => (sorted[middle - 1] + sorted[middle]) / 2,
                _ => sorted[middle],
            })
        }
    }
}

#[cfg(any(target_os = "linux", test))]
fn low(values: &[u128]) -> Result<u128, String> {
    values
        .iter()
        .min_by_key(|value| *value)
        .copied()
        .ok_or_else(|| "nothing was timed".to_string())
}

#[cfg(any(target_os = "linux", test))]
fn high(values: &[u128]) -> Result<u128, String> {
    values
        .iter()
        .max_by_key(|value| *value)
        .copied()
        .ok_or_else(|| "nothing was timed".to_string())
}

#[cfg(any(target_os = "linux", test))]
/// One pass on a line of its own, printed while the run is still going rather
/// than kept for the report. The run is minutes long and interleaves the two
/// sides, so a repetition that never returns has to be visible from outside the
/// process: without it the only evidence is a report that does not arrive, and
/// which side and which of the three classes it stopped in is unknowable.
#[cfg(target_os = "linux")]
fn pass_line(name: &str, pass: &TimedPass) -> String {
    format!(
        "{name} {} ms (skeleton {}, folder contents {}, batched {})",
        pass.total_ms, pass.skeleton_ms, pass.contents_ms, pass.batch_ms
    )
}

#[cfg(any(target_os = "linux", test))]
fn side_line(name: &str, times: &[TimedPass]) -> Result<String, String> {
    let totals: Vec<u128> = times.iter().map(|pass| pass.total_ms).collect();
    let skeleton: Vec<u128> = times.iter().map(|pass| pass.skeleton_ms).collect();
    let contents: Vec<u128> = times.iter().map(|pass| pass.contents_ms).collect();
    let batch: Vec<u128> = times.iter().map(|pass| pass.batch_ms).collect();
    let runs = times.len();
    Ok(format!(
        "  {name} total median {} ms, spread {}-{}; skeleton {} ms, folder contents {} ms, \
         batched {} ms (medians of {runs} runs)",
        median(&totals)?,
        low(&totals)?,
        high(&totals)?,
        median(&skeleton)?,
        median(&contents)?,
        median(&batch)?,
    ))
}

#[cfg(any(target_os = "linux", test))]
fn median_total(times: &[TimedPass]) -> Option<u128> {
    median(
        &times
            .iter()
            .map(|pass| pass.total_ms)
            .collect::<Vec<u128>>(),
    )
    .ok()
}

#[cfg(any(target_os = "linux", test))]
fn report(
    tree: &Tree,
    forms: &TreeForms,
    check: &ContentCheck,
    csharp: &[TimedPass],
    ferroan: &[TimedPass],
    seconds: u64,
) -> String {
    let whole = format!(
        "inventory-tree: match ({} items over {} folders seeded identically on copies of one \
         store; {} forms byte-equal on status, content type and body with nothing folded — {} \
         skeleton, {} folder contents, {} batched; the three classes account for the whole tree; \
         the largest answer is {} bytes) in {seconds} s",
        tree.items.len(),
        tree.folders.len(),
        check.forms,
        1,
        forms.contents.len(),
        forms.batch.len(),
        check.largest_reply
    );
    let csharp_line = side_line("csharp ", csharp)
        .unwrap_or_else(|error| format!("  csharp  not timed: {error}"));
    let ferroan_line = side_line("ferroan", ferroan)
        .unwrap_or_else(|error| format!("  ferroan not timed: {error}"));
    let ratio = match (median_total(csharp), median_total(ferroan)) {
        (Some(left), Some(right)) if left > 0 => format!("{:.2}", right as f64 / left as f64),
        _ => "not computed".to_string(),
    };
    format!(
        "{whole}\n\
         {TREE_ITEMS}-item tree fetched through both servers, one untimed warm-up pass per side \
         then {TREE_REPS} interleaved repetitions per side, release servers, sequential \
         POST /xinventory over loopback, setup excluded:\n\
         {csharp_line}\n\
         {ferroan_line}\n\
         The Ferroan median is {ratio} times the C# one. Each figure is a median of {TREE_REPS} \
         runs on one box under whatever load that box carries, not a performance claim.\n\
         {}",
        bounds(tree, forms, check)
    )
}

/// The bounds this run comes near, each named with its measured figure beside
/// it, and the one shape the limits do not carry: a single answer holding every
/// item.
#[cfg(any(target_os = "linux", test))]
fn bounds(tree: &Tree, forms: &TreeForms, check: &ContentCheck) -> String {
    let per_row = check
        .batch_bytes
        .checked_div(check.batch_items)
        .unwrap_or(0);
    let items = u128::try_from(TREE_ITEMS).unwrap_or(0);
    let whole_tree = u128::try_from(per_row).unwrap_or(0) * items;
    format!(
        "bounds: the largest single answer is {} bytes against http.query-bytes' {}, the size \
         at which this harness stops reading a reply and the cap this run enforces, and the \
         largest of each class is skeleton {} bytes, folder content {} bytes and batched {} \
         bytes; the largest batched answer carries {} items and asks COUNT={} against \
         inventory.multi-ids' 4096, and its rows sit under inventory.reply-rows' 100000; the \
         skeleton's store read carries {} rows against inventory.rows' 100000 and \
         inventory.row-bytes' 64 MiB. One answer carrying all {} items would be about {} bytes \
         at the {} bytes a batched answer's item row costs here, past http.query-bytes and past \
         the 8 MiB inventory.reply puts on the region's own inventory client, which is why the \
         tree is nested and the batch is chunked. The region's other inventory bounds — its \
         10000-row inventory.content-rows on one folder read, and its 256-item \
         inventory.fetch-items and 64-folder inventory.fetch-folders on the FetchInventory2 \
         capability — are not on this path either: the command posts to the service and reads \
         the reply itself. The C# side caps none of these. Only the first figure above is one \
         this run enforces, and it is formatted from ferroan_http::MAX_QUERY_BYTES rather than \
         typed; the other eight are the values the docs/limits entry for each id carries and \
         are not constants this crate can reach, so a limit that moves leaves them stale until \
         that entry and this paragraph are re-read together.",
        check.largest_reply,
        ferroan_http::MAX_QUERY_BYTES,
        check.largest_by_class[0],
        check.largest_by_class[1],
        check.largest_by_class[2],
        forms.largest_batch,
        TREE_BATCH_LEAVES,
        tree.folders.len(),
        items,
        whole_tree,
        per_row,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A helper that reads a value out of a `Result` and reddens with the error
    /// when the value refuses. `unwrap` and `expect` are denied workspace-wide,
    /// so the assert carries the message and the caller supplies the default the
    /// unreachable arm answers with.
    fn read<T>(result: Result<T, String>, default: T) -> T {
        let error = result.as_ref().err().cloned().unwrap_or_default();
        assert!(result.is_ok(), "{error}");
        result.unwrap_or(default)
    }

    /// How many values a pool holds once its repeats are taken out.
    fn distinct<T: Ord + Copy>(pool: &[T]) -> usize {
        let mut sorted = pool.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        sorted.len()
    }

    #[test]
    fn the_count_pattern_carries_the_ten_thousand_items_the_row_names() {
        let pattern: usize = TREE_COUNTS.iter().sum();
        assert_eq!(
            pattern * TREE_BRANCHES,
            TREE_ITEMS,
            "the pattern must sum to the items one branch carries"
        );
        assert_eq!(TREE_BRANCHES * TREE_LEAVES, 200);
        assert_eq!(tree_folder_count(), 240);
        assert_eq!(TREE_COUNTS.iter().max(), Some(&75));
        assert_eq!(TREE_COUNTS.iter().min(), Some(&20));
    }

    #[test]
    fn the_tree_passes_its_own_checks_and_holds_the_counts() {
        let tree = tree();
        read(tree_checks(&tree), ());
        assert_eq!(tree.items.len(), TREE_ITEMS);
        assert_eq!(tree.folders.len(), tree_folder_count());
        assert_eq!(tree.leaves.len(), TREE_BRANCHES * TREE_LEAVES);
    }

    #[test]
    fn the_checks_refuse_a_tree_that_lost_an_item() {
        let mut tree = tree();
        tree.items.pop();
        let error = tree_checks(&tree).err().unwrap_or_default();
        assert!(
            error.contains("items and not the 10000"),
            "the refusal did not name the count: {error}"
        );
    }

    #[test]
    fn the_checks_refuse_a_folder_whose_parent_is_not_in_the_tree() {
        let mut tree = tree();
        if let Some(folder) = tree.folders.last_mut() {
            folder.parent = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string();
        }
        let error = tree_checks(&tree).err().unwrap_or_default();
        assert!(
            error.contains("holds no such folder"),
            "the refusal did not name the parent: {error}"
        );
    }

    #[test]
    fn every_id_the_tree_writes_is_well_formed_and_distinct() {
        let tree = tree();
        // The folder and item ids are rows' own keys and must be distinct. The
        // asset ids are not: the items cycle through `TREE_ASSETS` of them, so
        // they are checked for shape and for the pool's size instead.
        let mut folders: Vec<&str> = tree
            .folders
            .iter()
            .map(|folder| folder.id.as_str())
            .collect();
        distinct_ids(&mut folders, tree_folder_count(), "folder");
        let mut items: Vec<&str> = tree.items.iter().map(|item| item.id.as_str()).collect();
        distinct_ids(&mut items, TREE_ITEMS, "item");
        let mut assets: Vec<&str> = tree.items.iter().map(|item| item.asset.as_str()).collect();
        assets.sort_unstable();
        let mut previous: Option<&str> = None;
        let mut pool = 0usize;
        for id in &assets {
            if previous != Some(id) {
                pool += 1;
                previous = Some(id);
            }
            assert_uuid_shape(id, "asset");
        }
        assert_eq!(pool, TREE_ASSETS, "the items do not cycle the asset pool");
    }

    /// Sort, require every entry distinct at `expected`, and check each shape.
    fn distinct_ids(ids: &mut Vec<&str>, expected: usize, label: &str) {
        assert_eq!(
            ids.len(),
            expected,
            "the {label} ids are not the tree's count"
        );
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before, "the tree writes one {label} id twice");
        for id in ids.iter() {
            assert_uuid_shape(id, label);
        }
    }

    /// 8-4-4-4-12 lowercase hex, the shape `UUID(string)` reads without dropping
    /// anything past the 36-character body.
    fn assert_uuid_shape(id: &str, label: &str) {
        assert_eq!(id.len(), 36, "the {label} id {id} is not 36 characters");
        assert!(
            id.bytes().all(
                |byte| (byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()) || byte == b'-'
            ),
            "the {label} id {id} is not lowercase hex and hyphen"
        );
        let groups: Vec<&str> = id.split('-').collect();
        assert_eq!(
            groups
                .iter()
                .map(|group| group.len())
                .collect::<Vec<usize>>(),
            [8, 4, 4, 4, 12],
            "the {label} id {id} is not 8-4-4-4-12"
        );
    }

    #[test]
    fn the_seed_writes_one_statement_per_row_and_nothing_else() {
        let tree = tree();
        let seed = tree_seed(&tree);
        assert_eq!(seed.len(), tree.folders.len() + tree.items.len());
        let folders = seed
            .iter()
            .filter(|statement| statement.starts_with("insert into inventoryfolders"))
            .count();
        let items = seed
            .iter()
            .filter(|statement| statement.starts_with("insert into inventoryitems"))
            .count();
        assert_eq!(folders, tree_folder_count());
        assert_eq!(items, TREE_ITEMS);
        for statement in &seed {
            assert!(
                !statement.contains("UUID.Random") && !statement.contains("uuid_random"),
                "the seed must take no random draw"
            );
        }
    }

    /// Gated with the column list it reads: `inventory_compare` keeps both lists
    /// `target_os = "linux"` because the row-level dump that reads them is
    /// Linux-only, and a test a non-Linux build does compile cannot name a
    /// constant that build does not compile.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_folder_row_covers_the_dump_columns_in_their_order() {
        let tree = tree();
        let row = folder_row(&tree.folders[0]);
        let names: Vec<&str> = row.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            crate::inventory_compare::FOLDER_COLUMNS.to_vec(),
            "the seed and the row-level dump must read the same columns"
        );
    }

    /// Gated with the other list, for the reason the one above gives.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_item_row_covers_the_dump_columns_in_their_order() {
        let tree = tree();
        let row = item_row(&tree.items[0]);
        let names: Vec<&str> = row.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            crate::inventory_compare::ITEM_COLUMNS.to_vec(),
            "the seed and the row-level dump must read the same columns"
        );
        assert_eq!(names.len(), 21);
    }

    #[test]
    fn the_seed_varies_the_names_permissions_and_types_it_promises() {
        let tree = tree();
        let names: std::collections::BTreeSet<&str> =
            tree.items.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names.len(), TREE_ITEMS, "every item name is distinct");
        let non_ascii = tree
            .items
            .iter()
            .filter(|item| !item.name.is_ascii())
            .count();
        assert_eq!(non_ascii, TREE_ITEMS / TREE_NON_ASCII_EVERY);
        let mut perms = std::collections::BTreeSet::new();
        let mut asset_types = std::collections::BTreeSet::new();
        let mut inv_types = std::collections::BTreeSet::new();
        let mut flags = std::collections::BTreeSet::new();
        let mut sale_types = std::collections::BTreeSet::new();
        for item in &tree.items {
            perms.insert(item.perms.next);
            perms.insert(item.perms.current);
            perms.insert(item.perms.base);
            perms.insert(item.perms.every_one);
            perms.insert(item.perms.group);
            asset_types.insert(item.asset_type);
            inv_types.insert(item.inv_type);
            flags.insert(item.flags);
            sale_types.insert(item.sale_type);
        }
        // Each pool's distinct values, not its length: `TREE_FLAGS` repeats 0
        // four times over, and a pool with a repeat still has to appear whole.
        assert_eq!(perms.len(), distinct(TREE_PERMS));
        assert_eq!(asset_types.len(), distinct(TREE_ASSET_TYPES));
        assert_eq!(inv_types.len(), distinct(TREE_INV_TYPES));
        assert_eq!(flags.len(), distinct(TREE_FLAGS));
        assert_eq!(sale_types.len(), 4);
        assert!(
            distinct(TREE_FLAGS) < TREE_FLAGS.len(),
            "the flags pool repeats"
        );
        // The five permission columns must not move together, or the variation
        // would be one column wearing five names.
        let mut paired = std::collections::BTreeSet::new();
        for item in &tree.items {
            paired.insert((item.perms.next, item.perms.current));
        }
        assert!(paired.len() > TREE_PERMS.len());
    }

    #[test]
    fn the_creation_date_is_fixed_so_a_read_is_off_the_clock() {
        let tree = tree();
        let row = item_row(&tree.items[0]);
        let creation = row
            .iter()
            .find(|(name, _)| *name == "creationDate")
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        assert_eq!(
            creation,
            crate::inventory_compare::SEEDED_CREATION.to_string()
        );
    }

    #[test]
    fn the_forms_are_the_three_calls_in_the_order_the_fetch_makes_them() {
        let tree = tree();
        let forms = read(tree_forms(&tree), empty_forms());
        assert_eq!(
            forms.skeleton.body,
            format!("METHOD=GETINVENTORYSKELETON&PRINCIPAL={TREE_AGENT}")
        );
        assert_eq!(forms.contents.len(), tree_folder_count());
        assert_eq!(
            forms.contents[0].body,
            format!(
                "METHOD=GETFOLDERCONTENT&PRINCIPAL={}&FOLDER={}",
                TREE_AGENT, tree.folders[0].id
            )
        );
        assert_eq!(forms.batch.len(), tree.leaves.len() / TREE_BATCH_LEAVES);
        let first = &forms.batch[0].body;
        assert!(
            first.starts_with("METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL="),
            "the batched form is not the region's: {first}"
        );
        assert!(
            first.contains(&format!("COUNT={TREE_BATCH_LEAVES}")),
            "the batched form does not ask for a chunk: {first}"
        );
        let listed = first
            .split("&FOLDERS=")
            .nth(1)
            .map(|rest| {
                rest.split('&')
                    .next()
                    .unwrap_or_default()
                    .split(',')
                    .count()
            })
            .unwrap_or(0);
        assert_eq!(listed, TREE_BATCH_LEAVES);
    }

    #[test]
    fn the_largest_batch_is_counted_from_the_seed_and_not_assumed() {
        let tree = tree();
        let forms = read(tree_forms(&tree), empty_forms());
        // The pattern in the worst rotation: the five largest counts together.
        let mut sorted = TREE_COUNTS.to_vec();
        sorted.sort_unstable();
        let worst_five: usize = sorted[TREE_COUNTS.len() - TREE_BATCH_LEAVES..].iter().sum();
        assert!(
            forms.largest_batch <= worst_five,
            "the chunk counted {} items and no five leaves carry more than {worst_five}",
            forms.largest_batch
        );
        assert!(forms.largest_batch > 0);
        // Every leaf is batched exactly once.
        let asked: usize = forms
            .batch
            .iter()
            .map(|entry| {
                entry
                    .body
                    .split("&FOLDERS=")
                    .nth(1)
                    .map(|rest| {
                        rest.split('&')
                            .next()
                            .unwrap_or_default()
                            .split(',')
                            .count()
                    })
                    .unwrap_or(0)
            })
            .sum();
        assert_eq!(asked, tree.leaves.len());
    }

    #[test]
    fn the_median_is_an_observed_run_when_the_count_is_odd() {
        assert_eq!(read(median(&[300, 100, 200]), 0), 200);
        assert_eq!(read(median(&[5]), 0), 5);
        // Even, so the two middle values are averaged and not the lower one.
        assert_eq!(read(median(&[100, 200, 300, 400]), 0), 250);
        let error = median(&[] as &[u128]).err().unwrap_or_default();
        assert!(error.contains("nothing was timed"), "{error}");
    }

    #[test]
    fn the_spread_reads_the_extremes_and_not_the_median() {
        let times = [100u128, 900, 300];
        assert_eq!(read(low(&times), 0), 100);
        assert_eq!(read(high(&times), 0), 900);
    }

    #[test]
    fn the_side_line_carries_both_medians_and_the_spread() {
        let pass = |total: u128| TimedPass {
            total_ms: total,
            skeleton_ms: 1,
            contents_ms: 2,
            batch_ms: 3,
        };
        let line = read(
            side_line("csharp ", &[pass(300), pass(100), pass(200)]),
            String::new(),
        );
        assert!(line.contains("median 200 ms"), "{line}");
        assert!(line.contains("spread 100-300"), "{line}");
        assert!(line.contains("medians of 3 runs"), "{line}");
        let error = side_line("csharp ", &[]).err().unwrap_or_default();
        assert!(error.contains("nothing was timed"), "{error}");
    }

    #[test]
    fn the_bounds_name_the_limits_the_run_comes_near() {
        let tree = tree();
        let forms = read(tree_forms(&tree), empty_forms());
        let check = ContentCheck {
            forms: 1 + forms.contents.len() + forms.batch.len(),
            largest_reply: 291_846,
            largest_by_class: [60_000, 66_000, 291_846],
            batch_bytes: 8_600_000,
            batch_items: 10_000,
        };
        let text = bounds(&tree, &forms, &check);
        for id in [
            "http.query-bytes",
            "inventory.multi-ids",
            "inventory.reply-rows",
            "inventory.rows",
            "inventory.row-bytes",
            "inventory.reply",
            "inventory.content-rows",
        ] {
            assert!(text.contains(id), "the bounds text omits {id}: {text}");
        }
        assert!(text.contains("291846"), "{text}");
        assert!(text.contains("860"), "{text}");
        // The one bound this run enforces is printed from the constant that
        // enforces it, so a limit that moves moves the figure with it instead of
        // leaving a typed literal to contradict the bound actually applied. The
        // other eight figures belong to other crates' private constants, which
        // this one cannot reach without editing code it does not own, so the
        // paragraph names where they come from rather than implying otherwise.
        let enforced = format!("http.query-bytes' {}", ferroan_http::MAX_QUERY_BYTES);
        assert!(
            text.contains(&enforced),
            "the bounds text does not pair the id with {enforced}: {text}"
        );
        assert!(
            text.contains("formatted from ferroan_http::MAX_QUERY_BYTES"),
            "the bounds text does not name the source of its enforced figure: {text}"
        );
        let reachable = "the other eight are the values the docs/limits entry for each id carries";
        assert!(
            text.contains(reachable),
            "the bounds text does not say the other figures are not reachable constants: {text}"
        );
    }

    #[test]
    fn the_report_records_the_two_times_beside_each_other() {
        let tree = tree();
        let forms = read(tree_forms(&tree), empty_forms());
        let check = ContentCheck {
            forms: 281,
            largest_reply: 291_846,
            largest_by_class: [60_000, 66_000, 291_846],
            batch_bytes: 8_600_000,
            batch_items: 10_000,
        };
        let pass = |total: u128| TimedPass {
            total_ms: total,
            skeleton_ms: 5,
            contents_ms: 900,
            batch_ms: 300,
        };
        let text = report(
            &tree,
            &forms,
            &check,
            &[pass(300), pass(100), pass(200)],
            &[pass(6000), pass(5000), pass(7000)],
            42,
        );
        assert!(text.starts_with("inventory-tree: match ("), "{text}");
        assert!(text.contains("10000 items over 240 folders"), "{text}");
        assert!(text.contains("281 forms byte-equal"), "{text}");
        assert!(text.contains("csharp  total median 200 ms"), "{text}");
        assert!(text.contains("ferroan total median 6000 ms"), "{text}");
        assert!(text.contains("30.00 times the C# one"), "{text}");
        assert!(text.contains("not a performance claim"), "{text}");
    }

    #[test]
    fn the_first_difference_names_the_byte_and_windows_both_sides() {
        let left = "<ServerResponse><Name>Note 0001</Name></ServerResponse>";
        let right = "<ServerResponse><Name>Note 0002</Name></ServerResponse>";
        let text = first_difference(left, right);
        assert!(text.contains("first differ at byte 30"), "{text}");
        assert!(text.contains("Note 0001"), "{text}");
        assert!(text.contains("Note 0002"), "{text}");
        // Equal bodies report the shared length, and a prefix reports the shorter
        // one rather than running past it.
        assert!(
            first_difference(left, left).contains(&format!("byte {}", left.len())),
            "equal bodies"
        );
        assert!(
            first_difference(left, &left[..20]).contains("byte 20"),
            "a prefix"
        );
        // The first difference here is the *second* byte of a two-byte character,
        // so the window's start falls inside one character and has to move back to
        // its boundary: `text[begin..end]` panics on the unadjusted index, which is
        // the shape Q28g2's `unhex` had.
        let mut wide_left = String::from("aa");
        for _ in 0..160 {
            wide_left.push('é');
        }
        wide_left.push('Z');
        wide_left.push_str(&"b".repeat(50));
        let mut wide_right = String::from("aa");
        for _ in 0..159 {
            wide_right.push('é');
        }
        wide_right.push('è');
        wide_right.push('é');
        wide_right.push('Z');
        wide_right.push_str(&"b".repeat(50));
        let text = first_difference(&wide_left, &wide_right);
        assert!(
            text.contains("first differ at byte 321"),
            "the window did not move to a character boundary: {text}"
        );
    }

    #[test]
    fn the_class_of_an_answer_index_follows_the_form_order() {
        let tree = tree();
        let forms = read(tree_forms(&tree), empty_forms());
        let last_content = forms.contents.len();
        assert_eq!(class_of(0, &forms), 0);
        assert_eq!(class_of(1, &forms), 1);
        assert_eq!(class_of(last_content, &forms), 1);
        assert_eq!(class_of(last_content + 1, &forms), 2);
        assert_eq!(
            class_of(forms.contents.len() + forms.batch.len(), &forms),
            2
        );
    }

    /// A synthetic answer carrying `folders` folder rows and `items` item rows,
    /// marked with the same two substrings `compare_content` counts. The body is
    /// not XML either server would send; it is the shape the accounting reads, and
    /// a test that needed a real body would need a server.
    fn answer_with(folders: usize, items: usize) -> Answer {
        let mut body = String::from("<inventory>");
        for index in 0..folders {
            body.push_str(&format!("<folder_{index:08}/>"));
        }
        for index in 0..items {
            body.push_str(&format!("<item_{index:08}/>"));
        }
        body.push_str("</inventory>");
        Answer {
            status: 200,
            content_type: "text/xml".to_string(),
            body,
        }
    }

    fn leaf_items(forms: &TreeForms) -> usize {
        TREE_ITEMS / (forms.batch.len() * TREE_BATCH_LEAVES)
    }

    fn batched_items(forms: &TreeForms) -> usize {
        TREE_ITEMS / forms.batch.len()
    }

    /// The answers one side gives when it answers correctly: the skeleton carrying
    /// every folder in the tree and no item, one folder-content answer per folder
    /// carrying the folders under the root and all the items between them, and the
    /// batched answers carrying the same items and no folder. Every count is
    /// derived from the tree rather than typed, so the helper moves with it.
    fn whole_tree_answers(forms: &TreeForms) -> Vec<Answer> {
        let children = tree_folder_count() - 1;
        let leaves = forms.batch.len() * TREE_BATCH_LEAVES;
        let plain = children - leaves;
        assert_eq!(
            TREE_ITEMS % leaves,
            0,
            "the items do not divide over the leaves"
        );
        assert_eq!(
            TREE_ITEMS % forms.batch.len(),
            0,
            "the items do not divide over the batched answers"
        );
        let mut answers = vec![answer_with(tree_folder_count(), 0)];
        for _ in 0..leaves {
            answers.push(answer_with(1, leaf_items(forms)));
        }
        for _ in 0..plain {
            answers.push(answer_with(1, 0));
        }
        answers.push(answer_with(0, 0));
        assert_eq!(
            answers.len(),
            1 + forms.contents.len(),
            "one folder-content answer per folder"
        );
        for _ in 0..forms.batch.len() {
            answers.push(answer_with(0, batched_items(forms)));
        }
        answers
    }

    /// The accounting passes when the two sides agree and the three classes
    /// account for the whole tree between them, and the figures it returns are the
    /// ones the report prints.
    #[test]
    fn the_accounting_passes_when_the_two_sides_carry_the_whole_tree() {
        let tree = tree();
        let forms = read(tree_forms(&tree), empty_forms());
        let answers = whole_tree_answers(&forms);
        let none = ContentCheck {
            forms: 0,
            largest_reply: 0,
            largest_by_class: [0; 3],
            batch_bytes: 0,
            batch_items: 0,
        };
        let check = read(compare_content(&forms, &answers, &answers), none);
        assert_eq!(check.forms, answers.len());
        assert_eq!(check.batch_items, TREE_ITEMS);
        assert_eq!(
            check.largest_by_class[0],
            answer_with(tree_folder_count(), 0).body.len(),
            "the skeleton is the only answer in its class"
        );
        let batched: usize = answers[1 + forms.contents.len()..]
            .iter()
            .map(|answer| answer.body.len())
            .sum();
        assert_eq!(check.batch_bytes, batched);
        assert!(check.largest_reply >= check.largest_by_class[0]);
    }

    /// Every refusal below drives **both** sides with the same wrong answer,
    /// because that is the case the accounting exists for: two sides that agree
    /// with each other and are both short of the tree must not pass. A difference
    /// *between* the sides is caught earlier by the equality guard, and has its own
    /// test at the end.
    #[test]
    fn a_skeleton_short_by_one_folder_row_is_refused() {
        let tree = tree();
        let forms = read(tree_forms(&tree), empty_forms());
        let mut answers = whole_tree_answers(&forms);
        answers[0] = answer_with(tree_folder_count() - 1, 0);
        let error = compare_content(&forms, &answers, &answers)
            .expect_err("a skeleton missing a folder row must not pass");
        assert!(error.contains("folder rows"), "{error}");
    }

    #[test]
    fn a_skeleton_carrying_an_item_row_is_refused() {
        let tree = tree();
        let forms = read(tree_forms(&tree), empty_forms());
        let mut answers = whole_tree_answers(&forms);
        answers[0] = answer_with(tree_folder_count(), 1);
        let error = compare_content(&forms, &answers, &answers)
            .expect_err("a skeleton answering with an item must not pass");
        assert!(error.contains("item rows"), "{error}");
    }

    #[test]
    fn a_folder_content_answer_missing_a_folder_row_is_refused() {
        let tree = tree();
        let forms = read(tree_forms(&tree), empty_forms());
        let mut answers = whole_tree_answers(&forms);
        answers[1] = answer_with(0, leaf_items(&forms));
        let error = compare_content(&forms, &answers, &answers)
            .expect_err("a folder row missing from the content answers must not pass");
        assert!(error.contains("folders under its root"), "{error}");
    }

    #[test]
    fn a_batched_answer_carrying_a_folder_row_is_refused() {
        let tree = tree();
        let forms = read(tree_forms(&tree), empty_forms());
        let mut answers = whole_tree_answers(&forms);
        let first_batched = 1 + forms.contents.len();
        answers[first_batched] = answer_with(1, batched_items(&forms));
        let error = compare_content(&forms, &answers, &answers)
            .expect_err("a batched answer carrying a folder must not pass");
        assert!(error.contains("hold none"), "{error}");
    }

    #[test]
    fn the_folder_content_items_are_refused_when_they_are_short() {
        let tree = tree();
        let forms = read(tree_forms(&tree), empty_forms());
        let mut answers = whole_tree_answers(&forms);
        answers[1] = answer_with(1, leaf_items(&forms) - 1);
        let error = compare_content(&forms, &answers, &answers)
            .expect_err("content answers carrying one item fewer must not pass");
        assert!(error.contains("item rows and the tree has"), "{error}");
    }

    #[test]
    fn the_batched_items_are_refused_when_they_are_short() {
        let tree = tree();
        let forms = read(tree_forms(&tree), empty_forms());
        let mut answers = whole_tree_answers(&forms);
        let last = answers.len() - 1;
        answers[last] = answer_with(0, batched_items(&forms) - 1);
        let error = compare_content(&forms, &answers, &answers)
            .expect_err("batched answers carrying one item fewer must not pass");
        assert!(error.contains("batched answers carry"), "{error}");
    }

    #[test]
    fn the_two_sides_must_answer_every_form_the_run_posted() {
        let tree = tree();
        let forms = read(tree_forms(&tree), empty_forms());
        let answers = whole_tree_answers(&forms);
        let short = &answers[..answers.len() - 1];
        let error = compare_content(&forms, &answers, short)
            .expect_err("one side answering one form fewer must not pass");
        assert!(error.contains("the run posted"), "{error}");
    }

    #[test]
    fn two_sides_that_differ_name_the_form_and_the_byte_they_reach() {
        let tree = tree();
        let forms = read(tree_forms(&tree), empty_forms());
        let left = whole_tree_answers(&forms);
        let mut right = whole_tree_answers(&forms);
        let target = 1 + forms.contents.len() + 3;
        right[target].body.push('x');
        let error = compare_content(&forms, &left, &right)
            .expect_err("two sides that differ must not pass");
        assert!(
            error.contains(&format!("form {}", target + 1)),
            "the error does not name the form: {error}"
        );
        assert!(
            error.contains("first differ at byte"),
            "the error does not carry the first difference: {error}"
        );
        assert!(
            error.contains(&label_of(target, &forms)),
            "the error does not name the form's label: {error}"
        );
    }
}
