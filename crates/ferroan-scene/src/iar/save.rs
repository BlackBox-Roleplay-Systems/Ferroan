// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/Avatar/Inventory/Archiver/InventoryArchiveWriteRequest.cs
//     (Execute 350-497, SaveInvItem 168-264, SaveInvFolder 274-316,
//      CanUserArchiveObject 324-345,
//      CreateArchiveFolderName 533-536 and 558-565,
//      CreateArchiveItemName 547-550 and 573-580,
//      CreateControlFile 587-623, SaveUsers 502-522 and its commented call
//      463-464, the save-stream constructor 106-117)
//   Source/OpenSim.Region.CoreModules/Avatar/Inventory/Archiver/InventoryArchiverModule.cs
//     (HandleSaveInvConsoleCommand 433-493, ArchiveInventory 244-286,
//      SaveInvConsoleCommandCompleted 495-521, DEFAULT_INV_BACKUP_FILENAME 59)
//   Source/OpenSim.Region.CoreModules/World/Archiver/AssetsRequest.cs
//     (the constructor 100-116, Execute 118-198, PostProcess 227-236)
//   Source/OpenSim.Region.CoreModules/World/Archiver/AssetsArchiver.cs
//     (LOG_ASSET_LOAD_NOTIFICATION_INTERVAL 46, WriteData 120-140)
//   Source/OpenSim.Framework.Serialization/External/UserInventoryItemSerializer.cs
//     (Serialize 217-302)
//   Source/OpenSim.Framework.Serialization/TarArchiveWriter.cs (WriteDir 56-63,
//     WriteFile 70-97)
//   Source/OpenSim.Framework.Serialization/ArchiveConstants.cs
//     (CONTROL_FILE_PATH 40, ASSETS_PATH 45, INVENTORY_PATH 50, USERS_PATH 80,
//      ASSET_EXTENSION_SEPARATOR 85,
//      INVENTORY_NODE_NAME_COMPONENT_SEPARATOR 90,
//      ASSET_TYPE_TO_EXTENSION 100-126)
//   Source/OpenSim.Framework.Serialization/External/OspResolver.cs (MakeOspa 59-95)
//   Source/OpenSim.Framework.Serialization/External/ExternalRepresentationUtils.cs
//     (CalcCreatorData 391-394)
//   Source/OpenSim.Framework/InventoryItemBase.cs (CreatorIdAsUuid 95-106)
//   Source/OpenSim.Framework/AssetBase.cs (FullID 202, ID 211, Type 232)
//   Source/OpenSim.Framework/Util.cs (PermissionMask Transfer 78, Modify 79,
//     Copy 80)
//   Source/OpenSim.Framework/SLUtil.cs (AssetTypeFromCode 52-58)
//   Source/OpenSim.Region.Framework/Scenes/UuidGatherer.cs, used through
//     crates/ferroan-scene/src/oar/save_assets.rs (Q679): AddForInspection
//     325-350, GatherAll 500-524, GetAssetUuids 538-642, GetAsset 775-778
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `save iar`: the inventory archive write of Q684 (row P5.68) and Q685 (row
//! P5.68a).
//!
//! [`save_iar_command`] runs the whole console command — the usage line, the
//! `-home` warning, the user lookup and password check, [`save_iar`] and the
//! saved event's log lines. [`save_iar`] is `InventoryArchiveWriteRequest.Execute`
//! alone: it resolves the inventory path the way `Execute` 371–432 does, writes
//! `archive.xml` first so a loader finds it as soon as it can, walks the folder
//! tree writing one directory member per folder and one XML member per item,
//! gathers every asset the saved items name with the OAR save's `UuidGatherer`
//! and writes each one as an `assets/` member, and closes the stream.
//! [`save_iar_to_file`] wraps a file in the gzip container the pin's file
//! constructor wraps it in.
//!
//! The version depends on one option: `--home` writes 1.2 and its absence 0.3
//! (`CreateControlFile` 587–600). `SaveAssets` is set in two steps at 352–359 —
//! `--noassets` clears it, `--skipbadassets` sets it back — so `assets_included`
//! and the "Not saving" branch follow `skip_bad_assets || !no_assets`, not
//! `no_assets` alone. `SaveUsers` stays commented out at 463–464, so the archive
//! carries no `userprofiles/` member and [`IarSaveReport`] never lists one.
//!
//! The option table is the handler's whole table, as the OAR save's is
//! (`crates/ferroan-scene/src/oar/save_console.rs`), and since Q685 the writer
//! reads every key in it: `home`, `no_assets`, `skip_bad_assets` and `verbose`
//! from Q684, and `creators`, `exclude`, `exclude_folders` and
//! `check_permissions` from Q685 — the `--exclude` and `--excludefolders` skips
//! at 170–186 and 278–291, the permission filter at 324–345, `--skipbadassets`'s
//! missing- and empty-asset checks at 209–224, `--creators`'s branch in the item
//! body at `Serialize` 280–281 and the `assets/` members. A bare `--perm-` hands
//! the handler's delegate null, and 366's `temp.ToString()` throws a
//! `NullReferenceException` before the try block at 369; the port answers the
//! same failure with [`IarSaveError::NullPermissionFilter`], as it does the
//! null-root dereference. `m_userUuids` (202) is not carried: its only reader is
//! the commented-out `SaveUsers`, and `CountBadAssetSkipItems` (215, 221) is
//! write-only in the pin — the event carries `CountItems` and `CountFiltered`
//! and nothing reads the bad-asset count.
//!
//! The folder walk runs on an explicit stack, as the path analysis does, so a
//! deep tree costs heap and not the Rust stack. The member count, one member
//! path, one member body, the control file's text, the two walk counts and the
//! aggregate the report retains are bounded before a header is written, under the
//! seven `iar.save-*` rows of `docs/LIMITS.md`; the first six carry the figure
//! this crate's reader already enforces, with one recorded exception — an item's
//! XML body is charged here against `iar.save-control-bytes`'s 8 MiB while the
//! reader refuses an `inventory/` member past `iar.item-bytes`'s 1 MiB, so a body
//! in that range is one Ferroan writes and then refuses to read; the pin caps
//! neither side, and lowering this side would refuse a save the pin writes, so
//! the figure stays at the family's — and the seventh, `iar.save-retained-bytes`,
//! bounds what the report keeps, which the pin does not keep at all. The pin caps
//! none of them. The asset phase charges the same seven: an `assets/` member goes
//! through `write_member` like any other, and its body is *not* charged against
//! `iar.save-control-bytes`, which bounds the XML text [`serialize_item`] builds
//! and not the asset bytes. Q684's "two of the six cannot fire" no longer holds —
//! the gatherer admits ids past the walk's 131,073 members, and an asset body
//! reaches `iar.save-member-bytes` directly — and the constant's comment carries
//! the arithmetic.
//!
//! The gatherer's and the fetch's log lines are this row's: `SaveInvItem`
//! 233–253 logs one per item whose asset could not be fetched, `Execute`
//! 470–475 the two summaries over the walk, and `AssetsRequest.Execute` 118–198
//! the rewrite, unrecognized-type, every-hundred and closing lines over the
//! fetch. The two lines the pin's 90-second timeout timer (128–131, 188–189)
//! would log have no counterpart: no source Ferroan has is slow enough for the
//! timer, as the OAR save's fetch pass records, and the garbage collections at
//! 171–175 and 196 have nothing to collect.
//!
//! The gzip container is `flate2`'s, not .NET's `GZipStream`, so the compressed
//! bytes are not the pin's. The tar stream inside is: `TarArchiveWriter`'s header
//! fields are constants, and `the_iar_save_matches_the_pin10_fixture` compares
//! the stream's own SHA-256 against the recorded one for every case that wrote an
//! archive, as well as every member's path, type, size, body and digest.

use std::fmt;
use std::io::{self, Write};
use std::path::Path;

use flate2::Compression;
use flate2::write::GzEncoder;
use uuid::Uuid;

use ferroan_diag::{
    IAR_SAVE_CONTROL_BYTES, IAR_SAVE_FOLDERS, IAR_SAVE_ITEMS, IAR_SAVE_MEMBER_BYTES,
    IAR_SAVE_MEMBERS, IAR_SAVE_PATH_BYTES, IAR_SAVE_RETAINED_BYTES, Kind,
};

use super::ospa::{NULL_REFERENCE, make_ospa, make_ospa_len};
use super::path::{
    char_last_index_of, create_archive_folder_name, create_archive_item_name, find_folders_by_path,
    find_item_by_path, truncate_at,
};
use super::save_console::IarSaveOptions;
use super::save_console::{HOME_WARNING, SAVE_IAR_USAGE, SaveIarParse, parse_save_iar};
use super::{
    ASSET_TYPE_LINK, ASSET_TYPE_LINK_FOLDER, CONTROL_FILE_PATH, INVENTORY_PATH, IarAccounts,
    IarFolder, IarItem, IarSaveInventory, IarUser, Notice, get_user_info,
};
use crate::oar::save_assets::{UNKNOWN, UuidGatherer, asset_member_path};
use crate::oar::tar_writer::TarWriter;

/// The control-file version `--home` writes (`CreateControlFile` 591–595).
const HOME_MAJOR_VERSION: &str = "1";
const HOME_MINOR_VERSION: &str = "2";
/// The version a save without `--home` writes (596–600).
const PLAIN_MAJOR_VERSION: &str = "0";
const PLAIN_MINOR_VERSION: &str = "3";

/// `Execute` 386's wildcard: a path component that is exactly this saves the
/// folder's contents and not the folder.
const STAR_WILDCARD: &str = "*";
/// `InventoryFolderImpl.PATH_DELIMITER`.
const PATH_DELIMITER: char = '/';

/// The first six bounds. Five carry the figure this crate's IAR reader already
/// enforces; `MAX_SAVE_CONTROL_BYTES` carries it for the `archive.xml` text, and
/// for an item's XML body it stays at the family's 8 MiB while the reader refuses
/// an `inventory/` member past `iar.item-bytes`'s 1 MiB — a body in that range is
/// one this crate writes and then refuses to read, the pin caps neither side, and
/// lowering the save's figure would refuse a save the pin writes. One row each in
/// `docs/LIMITS.md`. Q684 recorded two of the six as unable to fire — the walk
/// caps the folders and the items at 65,536 each, so the member count stops at
/// 131,073 against `MAX_SAVE_MEMBERS`, and every body this file builds is charged
/// against `MAX_SAVE_CONTROL_BYTES` before `write_member` sees it, so no member
/// body reaches `MAX_SAVE_MEMBER_BYTES` — and `docs/found/Q684.md` records both
/// as belt-and-braces. Q685's asset phase retires both records: the gatherer
/// admits ids to its own `oar.save-asset-members` cap of 262,144, which beside
/// the walk's 131,073 passes `MAX_SAVE_MEMBERS`, and an `assets/` body is written
/// as it is fetched, with no control-file charge in front of it, so a body reaches
/// `MAX_SAVE_MEMBER_BYTES` directly. Neither has a test driving past its cap — the
/// member cap wants over 131,000 gathered assets seeded and a tar stream near
/// 134 MB written, and the body cap is 1536 MiB, which no test allocates — and
/// `docs/found/Q685.md` carries the arithmetic. They keep the family's figures
/// rather than the reachable ones.
const MAX_SAVE_MEMBERS: u64 = 262_144;
const MAX_SAVE_PATH_BYTES: u64 = 1024;
const MAX_SAVE_MEMBER_BYTES: u64 = 1_610_612_736;
const MAX_SAVE_CONTROL_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SAVE_FOLDERS: u64 = 65_536;
const MAX_SAVE_ITEMS: u64 = 65_536;

/// The seventh bound, and the only one that is not a figure the reader enforces:
/// what [`IarSaveReport`] retains, every member's body and every member's path.
/// The pin writes each member straight to its tar stream and keeps nothing, while
/// Ferroan's report hands its caller both fields, so a per-body cap and a count cap
/// bound neither product. 128 MiB is what the paths alone can be — 1024 bytes, the
/// figure `iar.save-path-bytes` puts on one, across the 131,073 members the two
/// walk caps allow — and it is above the largest archive the fixture's own members
/// imply: 65,536 items at the largest recorded body, 980 bytes, each carrying the
/// longest recorded path, 186 bytes, retain 72.88 MiB. It refuses the 512 GiB that
/// 65,536 items at the 8 MiB control cap would retain in their bodies alone. Q685's
/// `assets/` members charge the same aggregate — body and path each — and their
/// bodies are not bounded by the control-file cap, so a handful of fat assets
/// reaches this one on their own; the figure stays at the family's.
const MAX_SAVE_RETAINED_BYTES: u64 = 128 * 1024 * 1024;

/// `AssetsArchiver.LOG_ASSET_LOAD_NOTIFICATION_INTERVAL` (46): the fetch's
/// progress line every 100 written assets.
const LOG_ASSET_LOAD_NOTIFICATION_INTERVAL: u64 = 100;

/// `PermissionMask`'s three bits that `CanUserArchiveObject` 331–333 tests
/// (`Util.cs` 78–80).
const PERMISSION_TRANSFER: u32 = 1 << 13;
const PERMISSION_MODIFY: u32 = 1 << 14;
const PERMISSION_COPY: u32 = 1 << 15;

/// The route name the save's readouts carry, joining the load's `iar` ones.
const ROUTE: &str = "iar";

/// One member the save wrote, in the order it wrote them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IarSavedMember {
    pub path: String,
    pub kind: MemberKind,
    pub body: Vec<u8>,
}

/// The tar type flag a member carries, which `WriteFile` derives from the path's
/// last character rather than from what the member is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberKind {
    /// `archive.xml`, written first so a loader sees it first.
    Control,
    /// A folder's directory entry: the path ends in `/`, the flag is `5`, and
    /// `WriteDir` gives it an empty body.
    Directory,
    /// An item's XML member.
    Item,
    /// An asset's bytes, written by `AssetsArchiver.WriteData` 120–140 under
    /// `assets/`: the gathered id and the extension `ASSET_TYPE_TO_EXTENSION`
    /// names for its type, or no extension at all for a type the table does not
    /// name. Q685.
    Asset,
}

/// The `OnInventoryArchiveSaved` event the console-level module fires.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveOutcome {
    pub succeeded: bool,
    /// `CountItems`, or 0 on the failed event.
    pub save_count: i32,
    /// `CountFiltered`, or 0 on the failed event: the `--exclude` and `--perm`
    /// skips the walk counted at 182 and 196. A folder exclusion never reaches
    /// it — 289's return counts nothing.
    pub filter_count: i32,
    /// The caught exception's message.
    pub exception: Option<String>,
}

/// What one run produced.
#[derive(Clone, Debug, Default)]
pub struct IarSaveReport {
    pub notices: Vec<Notice>,
    /// `None` when no event can fire: the line did not parse, the user was not
    /// found, or the request-level [`save_iar`] ran without a module.
    pub outcome: Option<SaveOutcome>,
    /// Every member written, in order. Empty when nothing was written.
    pub members: Vec<IarSavedMember>,
    /// The `archive.xml` text, which is the first member written.
    pub control_file: String,
    /// `CountItems`, the number the saved event reports.
    pub items: i32,
    /// `CountFiltered`, the number the walk's two item filters counted.
    pub filtered: i32,
    /// The `OptionException` text when the line did not parse.
    pub option_exception: Option<String>,
}

/// Why a save did not write an archive.
#[derive(Debug)]
pub enum IarSaveError {
    /// The member count passed `iar.save-members`.
    Members { observed: u64 },
    /// A member path passed `iar.save-path-bytes`.
    PathBytes { observed: u64 },
    /// A member body passed `iar.save-member-bytes`.
    MemberBytes { observed: u64 },
    /// The `archive.xml` control file passed `iar.save-control-bytes`.
    ControlBytes { observed: u64 },
    /// The folder walk passed `iar.save-folders`.
    Folders { observed: u64 },
    /// The item walk passed `iar.save-items`.
    Items { observed: u64 },
    /// The bytes the report retains — member bodies and member paths alike — passed
    /// `iar.save-retained-bytes`.
    RetainedBytes { observed: u64 },
    /// The inventory path named neither a folder nor an item, which is the pin's
    /// `InventoryArchiverException` at 423–432.
    PathNotFound { inv_path: String },
    /// The user has no root folder at all, so the pin's path resolution
    /// dereferences the null `rootFolder` it was handed and throws a
    /// `NullReferenceException` the handler does not catch.
    NullRootFolder,
    /// The `--perm` key is present with no value — a bare `--perm-` — so the
    /// pin's 366 dereferences the null the delegate stored and throws a
    /// `NullReferenceException`. It is raised before the try block at 369, so
    /// the handler's own catch does not see it and no member is written; the
    /// constructor's `FileMode.Create` has left an empty file behind, as it has
    /// for [`IarSaveError::NullRootFolder`].
    NullPermissionFilter,
    /// The file or the stream failed.
    Io(io::Error),
}

impl fmt::Display for IarSaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Members { observed } => {
                write!(f, "iar limit {IAR_SAVE_MEMBERS}: {observed} members")
            }
            Self::PathBytes { observed } => {
                write!(f, "iar limit {IAR_SAVE_PATH_BYTES}: {observed} path bytes")
            }
            Self::MemberBytes { observed } => {
                write!(
                    f,
                    "iar limit {IAR_SAVE_MEMBER_BYTES}: {observed} body bytes"
                )
            }
            Self::ControlBytes { observed } => write!(
                f,
                "iar limit {IAR_SAVE_CONTROL_BYTES}: {observed} control-file bytes"
            ),
            Self::Folders { observed } => {
                write!(f, "iar limit {IAR_SAVE_FOLDERS}: {observed} folders")
            }
            Self::Items { observed } => {
                write!(f, "iar limit {IAR_SAVE_ITEMS}: {observed} items")
            }
            Self::RetainedBytes { observed } => write!(
                f,
                "iar limit {IAR_SAVE_RETAINED_BYTES}: {observed} retained bytes"
            ),
            Self::PathNotFound { inv_path } => {
                write!(f, "Aborted save.  Could not find inventory path {inv_path}")
            }
            Self::NullRootFolder | Self::NullPermissionFilter => write!(f, "{NULL_REFERENCE}"),
            Self::Io(error) => write!(f, "save iar: {error}"),
        }
    }
}

impl std::error::Error for IarSaveError {}

impl From<io::Error> for IarSaveError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// A save that ended in an error the pin's handler does not catch, with the
/// lines the handler had already logged when it threw. The pin's console keeps
/// those lines — the fixture's `no-root-folder` case records the "Saving
/// archive" line beside its `NullReferenceException` — so a caller that
/// reproduces the handler has to be able to log them too; dropping them with
/// the error would lose an observable the recording carries.
#[derive(Debug)]
pub struct IarSaveFailure {
    /// The error the save ended in.
    pub error: IarSaveError,
    /// The lines logged before the error, in the order the pin logs them: the
    /// `--home` warning, the "Saving archive" line and any lookup line.
    pub notices: Vec<Notice>,
}

impl fmt::Display for IarSaveFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.error, f)
    }
}

impl std::error::Error for IarSaveFailure {}

/// `InventoryArchiveWriteRequest.Execute` over the stream the caller supplies:
/// the path resolution, the control file, the folder walk and the item members.
/// `out` is the stream the tar members are written to; the gzip container is the
/// caller's, as it is the pin's (`InventoryArchiveWriteRequest` 106–117 wraps the
/// file it is given, and the load reads through a `GZipStream`).
pub fn save_iar<W: Write>(
    out: W,
    options: &IarSaveOptions,
    user: &IarUser,
    inv_path: &str,
    inventory: &mut impl IarSaveInventory,
) -> Result<IarSaveReport, IarSaveError> {
    let mut notices = Vec::new();
    // `Execute` 352–359 sets `SaveAssets` in two steps: `noassets` clears it,
    // then `skipbadassets` sets it back and raises `SkipBadAssets`. So a line
    // carrying both leaves `SaveAssets` true, and `assets_included` and the
    // "Not saving" branch below follow the combined value, not `no_assets`
    // alone.
    let save_assets = options.skip_bad_assets || !options.no_assets;
    // 362–367: the `--perm` filter, uppercased once. The key's presence is the
    // outer `Some` and its value the inner: a bare `--perm-` hands the handler's
    // delegate null, and 366's `temp.ToString()` throws a
    // `NullReferenceException` — before the try block at 369, so the handler's
    // own catch never sees it, and after the user lookup the caller has already
    // run. Ferroan answers the same failure with a structured error, as it does
    // the null-root dereference below, and nothing has been written by then: the
    // control file and every member come after.
    let filter = match &options.check_permissions {
        Some(Some(value)) => Some(value.to_uppercase()),
        Some(None) => return Err(IarSaveError::NullPermissionFilter),
        None => None,
    };

    // 373–402: the root folder, the path's components, the trailing wildcard and
    // the rebuilt path.
    let root = inventory.get_root_folder(user.id);
    let components: Vec<&str> = inv_path
        .split(PATH_DELIMITER)
        .filter(|component| !component.is_empty())
        .collect();
    let mut max_index = isize::try_from(components.len()).unwrap_or(isize::MAX) - 1;
    let mut save_folder_contents_only = false;
    if max_index >= 0 && components[max_index as usize] == STAR_WILDCARD {
        save_folder_contents_only = true;
        max_index -= 1;
    } else if max_index == -1 {
        save_folder_contents_only = true;
    }
    let mut built = String::new();
    if max_index >= 0 {
        for component in &components[..=max_index as usize] {
            built.push_str(component);
            built.push(PATH_DELIMITER);
        }
    }

    // 406–432: the target folder, then the target item, then the refusal.
    let mut search_path = String::new();
    let target_folder: Option<IarFolder>;
    let target_item: Option<IarItem>;
    match root {
        // 406–421 with a null root. A path that is only delimiters rebuilds to
        // nothing, so 408 hands the null back as the folder and 421's item
        // lookup dereferences it at `InventoryArchiveUtils.cs` 326; a real path
        // reaches `FindFoldersByPath`, which reads `startFolder.Owner` at 201,
        // or returns the null it was given at 177–180 and so lands on 326 all
        // the same. Either way the pin throws a `NullReferenceException` out of
        // the handler, which catches only `InventoryArchiverException`, after
        // the "Saving archive" line and before any member is written. The
        // constructor's `FileMode.Create` has already left an empty file behind.
        // Ferroan reports the same failure as a structured error.
        None => return Err(IarSaveError::NullRootFolder),
        Some(folder_root) => {
            if built.is_empty() {
                target_folder = Some(folder_root);
                target_item = None;
            } else {
                search_path = truncate_at(&built, char_last_index_of(&built, "/"));
                let found = find_folders_by_path(inventory, folder_root.clone(), &search_path)
                    .into_iter()
                    .next();
                // 420–421: the path may point to an item instead.
                target_item = if found.is_none() {
                    find_item_by_path(inventory, folder_root, &search_path)
                } else {
                    None
                };
                target_folder = found;
            }
        }
    }
    if target_folder.is_none() && target_item.is_none() {
        return Err(IarSaveError::PathNotFound {
            inv_path: search_path.clone(),
        });
    }

    // 434–441: the writer, then the control file, which has to be first so a
    // later loader sees it first.
    notices.push(Notice::information(
        "[INVENTORY ARCHIVER]: Adding control file to archive.",
    ));
    // 591 tests the same key, so the outer `Some` is `ContainsKey("home")` and a
    // bare `--home-` writes version 1.2 as well as `--home=<url>` does.
    let control_file = create_control_file(save_assets, options.home.is_some(), &mut notices)?;
    let mut writer = Writer {
        tar: TarWriter::new(out),
        inventory,
        options,
        save_assets,
        filter,
        gatherer: UuidGatherer::new(),
        notices,
        written: Vec::new(),
        folders: 0,
        items: 0,
        filtered: 0,
        retained: 0,
    };
    write_member(
        &mut writer,
        CONTROL_FILE_PATH,
        MemberKind::Control,
        control_file.as_bytes(),
    )?;

    // 443–461: the walk, or the single item the path named.
    let shown = if search_path.is_empty() {
        PATH_DELIMITER.to_string()
    } else {
        search_path.clone()
    };
    match (target_folder, target_item) {
        (Some(folder), _) => {
            writer.notices.push(Notice::debug(format!(
                "[INVENTORY ARCHIVER]: Found folder {0} {1} at {2}",
                folder.name, folder.id, shown
            )));
            walk(
                &mut writer,
                folder,
                INVENTORY_PATH,
                !save_folder_contents_only,
            )?;
        }
        (None, Some(item)) => {
            writer.notices.push(Notice::debug(format!(
                "[INVENTORY ARCHIVER]: Found item {0} {1} at {2}",
                item.name, item.id, shown
            )));
            write_item(&mut writer, &item, INVENTORY_PATH)?;
        }
        _ => unreachable!("the refusal above covers this"),
    }

    // 463–464: `SaveUsers()` stays commented out, so the archive carries no
    // `userprofiles/` member and `m_userUuids` has no reader.

    // 466–490: the assets. The per-item blocks have queued and drained each
    // item's asset during the walk, and nothing enqueues between the last item
    // and here, so this final `GatherAll` is the pin's no-op as much as it is
    // ours — called because the pin calls it.
    if writer.save_assets {
        {
            let gatherer = &mut writer.gatherer;
            let inventory = &mut writer.inventory;
            gatherer.gather_all(&mut |id| inventory.get_asset(id));
        }
        // 470–475: the two `Debug` summaries. `errors` is `FailedUUIDs.Count`,
        // and the possible total is the pin's `GatheredUuids.Count + errors`.
        let errors = writer.gatherer.failed_count() as u64;
        let possible = writer.gatherer.gathered().len() as u64 + errors;
        writer.notices.push(Notice::debug(format!(
            "[INVENTORY ARCHIVER]: The items to save reference {possible} possible assets"
        )));
        if errors > 0 {
            writer.notices.push(Notice::debug(format!(
                "[INVENTORY ARCHIVER]: {errors} of these have problems or are not assets and will be ignored"
            )));
        }
        // 477–483: the `AssetsRequest` over the gathered dictionary — the fetch
        // pass that writes the `assets/` members and its own lines.
        write_gathered_assets(&mut writer)?;
    } else {
        writer.notices.push(Notice::debug(
            "[INVENTORY ARCHIVER]: Not saving assets since --noassets was specified",
        ));
    }

    writer.tar.close()?;
    let Writer {
        notices,
        written,
        items,
        filtered,
        ..
    } = writer;
    Ok(IarSaveReport {
        notices,
        outcome: None,
        members: written,
        control_file,
        items: i32::try_from(items).unwrap_or(i32::MAX),
        filtered: i32::try_from(filtered).unwrap_or(i32::MAX),
        option_exception: None,
    })
}

/// `HandleSaveInvConsoleCommand` through `ArchiveInventory`, `GetUserInfo` and
/// `SaveInvConsoleCommandCompleted`: the whole `save iar` command, over the
/// stream the caller supplies. The pin's file constructor is the caller's layer,
/// as it is for the load (Q683).
///
/// A path that resolved to nothing fires the saved event and then throws, and
/// this reports both: the failure line and the event in [`IarSaveReport`], with
/// `Ok`. What escapes the handler without an event — the null-root dereference
/// and Ferroan's own bound refusals — is the `Err`, which carries the lines the
/// handler had already logged: the pin's console keeps them past its exception,
/// and the fixture's `no-root-folder` case records the "Saving archive" line
/// beside it, so a caller reproducing the handler logs them too.
pub fn save_iar_command<W: Write>(
    args: &[&str],
    out: W,
    inventory: &mut impl IarSaveInventory,
    accounts: &mut impl IarAccounts,
) -> Result<IarSaveReport, IarSaveFailure> {
    let mut notices = Vec::new();
    let command = match parse_save_iar(args) {
        SaveIarParse::Ready(command) => command,
        SaveIarParse::Usage { .. } => {
            notices.push(Notice::error(SAVE_IAR_USAGE));
            return Ok(IarSaveReport {
                notices,
                ..Default::default()
            });
        }
        SaveIarParse::Option { message } => {
            // The pin lets the `OptionException` leave the handler.
            return Ok(IarSaveReport {
                notices,
                option_exception: Some(message),
                ..Default::default()
            });
        }
    };
    // 471: `options.ContainsKey("home")`. The outer `Some` is the key, so a bare
    // `--home-` warns too — its delegate was handed null and the key stayed in.
    if command.options.home.is_some() {
        notices.push(Notice::warning(HOME_WARNING));
    }
    notices.push(Notice::information(format!(
        "[INVENTORY ARCHIVER]: Saving archive {0} using inventory path {1} for {2} {3}",
        command.save_path, command.inv_path, command.first, command.last
    )));
    let Some(user) = get_user_info(
        &command.first,
        &command.last,
        &command.password,
        accounts,
        &mut notices,
    ) else {
        // The handler's own path overload has no else branch, as the load's
        // does not either: a failed lookup leaves no line of its own.
        return Ok(IarSaveReport {
            notices,
            ..Default::default()
        });
    };
    let report = match save_iar(out, &command.options, &user, &command.inv_path, inventory) {
        Ok(report) => report,
        // 423–432: the event fires before the throw, so the handler's failure
        // line is logged and the exception's message is the event's.
        Err(IarSaveError::PathNotFound { inv_path }) => {
            let message = format!("Aborted save.  Could not find inventory path {inv_path}");
            notices.push(Notice::error(format!(
                "[INVENTORY ARCHIVER]: Archive save for {0} {1} failed - {2}",
                user.first, user.last, message
            )));
            // 490–493: the handler's own catch logs the exception's message a
            // second time, after the event has run.
            notices.push(Notice::error(format!("[INVENTORY ARCHIVER]: {message}")));
            return Ok(IarSaveReport {
                notices,
                outcome: Some(SaveOutcome {
                    succeeded: false,
                    save_count: 0,
                    filter_count: 0,
                    exception: Some(message),
                }),
                ..Default::default()
            });
        }
        Err(error) => return Err(IarSaveFailure { error, notices }),
    };
    // The request's own lines sit between the handler's two: the "Saving archive"
    // line is already in `notices` and the completion line goes on after them.
    // They are appended rather than left in `report`, which a struct update would
    // then replace wholesale.
    let mut report = report;
    notices.append(&mut report.notices);
    let items = report.items;
    let filtered = report.filtered;
    let outcome = SaveOutcome {
        succeeded: true,
        save_count: items,
        // `CountFiltered`: the exclude and perm skips the walk counted (182,
        // 196). It stays 0 unless a line carried `--exclude` or `--perm`, and
        // the first of the two success lines is the one the handler logs then.
        filter_count: filtered,
        exception: None,
    };
    // `SaveInvConsoleCommandCompleted` 495–521: the stored account's names, as
    // the load's completion lines carry them.
    if outcome.filter_count == 0 {
        notices.push(Notice::information(format!(
            "[INVENTORY ARCHIVER]: Saved archive with {0} items for {1} {2}",
            items, user.first, user.last
        )));
    } else {
        notices.push(Notice::information(format!(
            "[INVENTORY ARCHIVER]: Saved archive with {0} items for {1} {2}. Skipped {3} items due to exclude and/or perm switches",
            items, user.first, user.last, outcome.filter_count
        )));
    }
    Ok(IarSaveReport {
        notices,
        outcome: Some(outcome),
        members: report.members,
        control_file: report.control_file,
        items: report.items,
        filtered: report.filtered,
        option_exception: report.option_exception,
    })
}

/// `save iar`'s file form: the path the pin's file constructor opens with
/// `FileMode.Create`, wrapped in the gzip container the load reads through.
///
/// An existing file is truncated, as the pin's is: the overwrite check at
/// `InventoryArchiverModule.cs` 248–249 is commented out.
pub fn save_iar_to_file(
    path: impl AsRef<Path>,
    options: &IarSaveOptions,
    user: &IarUser,
    inv_path: &str,
    inventory: &mut impl IarSaveInventory,
) -> Result<IarSaveReport, IarSaveError> {
    let mut file = std::fs::File::create(path)?;
    let report = {
        let mut encoder = GzEncoder::new(&mut file, Compression::default());
        save_iar(&mut encoder, options, user, inv_path, inventory)
    };
    // `Execute`'s catch closes the save stream and rethrows, so the container is
    // finished even when no member was written. A `GZipStream` that never saw a
    // byte writes none of itself, though: the fixture's `missing-path`,
    // `no-root-folder` and `perm-dash` cases each leave a zero-length file
    // behind, and it is the constructor's `FileMode.Create` that put it there.
    // flate2 writes its header on the first write and again when the encoder is
    // dropped, so those three errors — the only ones the pin reaches before its
    // first member — are the three whose file goes back to empty. The bare
    // `--perm-` one is raised before the try block, so its stream is never even
    // closed by the catch. Any other error leaves whatever the container had
    // reached, which is what the pin's close leaves too. The tar itself is never
    // closed on a failure path: `m_archiveWriter` is not, and its two end blocks
    // are missing from what the pin leaves behind.
    if matches!(
        &report,
        Err(IarSaveError::PathNotFound { .. }
            | IarSaveError::NullRootFolder
            | IarSaveError::NullPermissionFilter)
    ) {
        file.set_len(0)?;
    }
    report
}

/// The twelve values the walk's functions and the asset phase all need, bundled:
/// the stream the members go to, the inventory they are read from, the options
/// that choose the elements, the two fields `Execute` derives once and every
/// item reads (`save_assets` from 352–359, `filter` from 362–367), the gatherer
/// the item blocks and the fetch share, the log and the member list both fill,
/// and the four counters the bounds and the event read. `SaveInvFolder`,
/// `SaveInvItem` and the request's own `AssetsRequest` reach the same values
/// through the request's fields.
///
/// `retained` is the running total of what `written` holds — every member's path
/// and every member's body, charged from each member as it is pushed. Summing
/// `written` instead would be O(n²) over the walk and the fetch, and the total is
/// what `iar.save-retained-bytes` bounds: the report keeps both fields for the
/// life of the save, which the pin does not do at all.
struct Writer<'a, W: Write, I: IarSaveInventory> {
    tar: TarWriter<W>,
    inventory: &'a mut I,
    options: &'a IarSaveOptions,
    /// `SaveAssets` after `Execute` 352–359: `skip_bad_assets || !no_assets`.
    save_assets: bool,
    /// `FilterContent` after `Execute` 362–367: the `--perm` value uppercased
    /// once, or `None` when the key is absent.
    filter: Option<String>,
    gatherer: UuidGatherer,
    notices: Vec<Notice>,
    written: Vec<IarSavedMember>,
    folders: u64,
    items: u64,
    /// `CountFiltered`: the `--exclude` and `--perm` skips.
    filtered: u64,
    retained: u64,
}

/// One folder's directory member and its contents: the child folders first, each
/// in full, then the folder's own items, as `SaveInvFolder` 296–315 orders them.
///
/// The recursion runs on an explicit stack, so a deep tree costs heap and not the
/// Rust stack. Every level is charged against `iar.save-folders` before its
/// member is written, which is also what bounds the stack's depth.
///
/// The `--excludefolders` filter (278–291) runs before each open — the start
/// folder's as much as a child's, because the pin's `Execute` 452 calls
/// `SaveInvFolder` on the target and the check is the first thing the call does.
fn walk<W: Write, I: IarSaveInventory>(
    writer: &mut Writer<'_, W, I>,
    start: IarFolder,
    start_path: &str,
    save_start_itself: bool,
) -> Result<(), IarSaveError> {
    let mut stack: Vec<Level> = Vec::new();
    if folder_excluded(writer, &start, start_path) {
        return Ok(());
    }
    let mut level = open_level(writer, start, start_path, save_start_itself)?;
    loop {
        if level.folder_next < level.children.len() {
            let child = level.children[level.folder_next].clone();
            level.folder_next += 1;
            // 278–291: a child the filter names is skipped here, before its own
            // verbose line and its count, as the recursion at 307 checks at the
            // top of the call it makes.
            if folder_excluded(writer, &child, &level.path) {
                continue;
            }
            // 296–309: the child is handed this level's *extended* path and adds
            // its own directory name to it, so the walk never appends twice.
            let path = level.path.clone();
            stack.push(level);
            level = open_level(writer, child, &path, true)?;
            continue;
        }
        while level.item_next < level.items.len() {
            let item = level.items[level.item_next].clone();
            level.item_next += 1;
            write_item(writer, &item, &level.path)?;
        }
        match stack.pop() {
            Some(parent) => level = parent,
            None => return Ok(()),
        }
    }
}

/// One level of [`walk`]: the folder whose contents were read, the member path
/// its children and items go under, and how far the two lists were walked.
struct Level {
    path: String,
    children: Vec<IarFolder>,
    items: Vec<IarItem>,
    folder_next: usize,
    item_next: usize,
}

/// `SaveInvFolder`'s own half for one folder: the count charge, the directory
/// member when the folder itself is saved, and its contents read.
fn open_level<W: Write, I: IarSaveInventory>(
    writer: &mut Writer<'_, W, I>,
    folder: IarFolder,
    path: &str,
    save_itself: bool,
) -> Result<Level, IarSaveError> {
    if writer.options.verbose {
        // 293–294: the line the walk logs for every folder it reaches, whether or
        // not the folder itself becomes a member.
        writer.notices.push(Notice::information(format!(
            "[INVENTORY ARCHIVER]: Saving folder {0}",
            folder.name
        )));
    }
    writer.folders += 1;
    if writer.folders > MAX_SAVE_FOLDERS {
        refuse(IAR_SAVE_FOLDERS, MAX_SAVE_FOLDERS, writer.folders);
        return Err(IarSaveError::Folders {
            observed: writer.folders,
        });
    }
    let mut level_path = path.to_owned();
    if save_itself {
        room_for_name(path, &folder.name)?;
        level_path.push_str(&create_archive_folder_name(&folder.name, folder.id));
        write_member(writer, &level_path, MemberKind::Directory, &[])?;
    }
    let content = writer.inventory.get_folder_content(folder.owner, folder.id);
    Ok(Level {
        path: level_path,
        children: content.folders,
        items: content.items,
        folder_next: 0,
        item_next: 0,
    })
}

/// `SaveInvItem` 168–264: the two filters that skip the item, the asset block
/// that gathers its asset and logs the gather's warnings, and then the verbose
/// line, the member name, the serialized body and the item count.
fn write_item<W: Write, I: IarSaveInventory>(
    writer: &mut Writer<'_, W, I>,
    item: &IarItem,
    path: &str,
) -> Result<(), IarSaveError> {
    // 170–186: the `--exclude` filter. The skip line is verbose-only; the
    // counter is not — `CountFiltered++` at 182 runs on every exclusion, which
    // is what the completion line's "Skipped" figure reads.
    if item_excluded(writer, item, path) {
        return Ok(());
    }
    // 188–199: the `--perm` filter. Its line is not verbose-only — the pin logs
    // it at Information whatever `--verbose` says — and the counter moves like
    // the exclude's.
    if !can_user_archive_object(writer.filter.as_deref(), item.current_permissions) {
        writer.notices.push(Notice::information(format!(
            "[INVENTORY ARCHIVER]: Insufficient permissions, skipping inventory item {0} {1} at {2}",
            item.name, item.id, path
        )));
        writer.filtered += 1;
        return Ok(());
    }
    // 202: `m_userUuids[inventoryItem.CreatorIdAsUuid] = 1` — not carried, as
    // Q684 recorded: its only reader is the commented-out `SaveUsers` (463–464).
    // 204: `(AssetType)inventoryItem.AssetType` — the unchecked cast the warning
    // lines' `ToString` and the two link checks below test through, so an
    // `AssetType` of 280 is the enum's `Link` here exactly as it is in the pin.
    let asset_type = item.asset_type as i8;
    // 206–254: the asset block. A Link or LinkFolder item's asset id points at
    // its target's item, not at an asset, so neither is gathered; every other
    // item's asset is queued and the queue drained here, one item at a time.
    if writer.save_assets
        && asset_type != ASSET_TYPE_LINK as i8
        && asset_type != ASSET_TYPE_LINK_FOLDER as i8
    {
        // 209–224: the `--skipbadassets` pre-check. A missing asset and an asset
        // with no data each log an error line and skip the item before its
        // member is written. `CountBadAssetSkipItems++` at 215 and 221 is
        // write-only in the pin — the event carries `CountItems` and
        // `CountFiltered`, and nothing reads the bad-asset count — so it is not
        // carried either.
        if writer.options.skip_bad_assets {
            match writer.inventory.get_asset(item.asset_id) {
                None => {
                    writer
                        .notices
                        .push(Notice::error(bad_asset_line("missing", item)));
                    return Ok(());
                }
                Some(asset) if asset.data.is_empty() => {
                    writer
                        .notices
                        .push(Notice::error(bad_asset_line("empty", item)));
                    return Ok(());
                }
                Some(_) => {}
            }
        }
        // 226–231: queue the item's asset and drain the queue. Both counters
        // are read before and after, as the pin reads them, so the deltas are
        // this item's own — an id an earlier item already failed counts again
        // here, which is the pin's behavior too (`note_failed` at 333–340).
        // The pin's own deltas are the plain `int` differences of the same two
        // readings (230–231), and neither counter can move backwards across a
        // drain: the pin assigns them nowhere but `UuidGatherer`'s constructor
        // (`UuidGatherer.cs` 288–289; the public setter on
        // `possibleNotAssetCount` has no writer outside that constructor),
        // while the port's two fields are private to `UuidGatherer`, set to 0
        // in `new` and thereafter only `+= 1` — `note_failed` and the fetch
        // paths of `get_asset_uuids` in `oar/save_assets.rs`, the drain below
        // being the only code between the two readings. The subtractions that
        // follow cannot therefore underflow, and the plain form stands: a
        // saturating one would answer a silent 0 where the debug build's
        // panic would witness a regression, in a state neither side can reach.
        let before_errors = writer.gatherer.error_count();
        let before_possible = writer.gatherer.possible_not_asset_count();
        {
            let gatherer = &mut writer.gatherer;
            let inventory = &mut writer.inventory;
            gatherer.add_for_inspection(item.asset_id);
            gatherer.gather_all(&mut |id| inventory.get_asset(id));
        }
        let errors = writer.gatherer.error_count() - before_errors;
        let possible = writer.gatherer.possible_not_asset_count() - before_possible;
        // 233–253: the gather's warnings for this item. The error line's "to
        //  missing" carries the pin's own double space, and `spath` is the path
        // cut at the first `__` — the member-name separator — when one falls
        // after its start, which is what a folder's path carries.
        if errors > 0 || possible > 0 {
            let spath = match path.find("__") {
                Some(index) if index > 0 => &path[..index],
                _ => path,
            };
            if errors > 0 {
                writer.notices.push(Notice::error(format!(
                    "[INVENTORY ARCHIVER Warning]: item {0} '{1}', type {2}, in '{3}', contains {4} references to  missing or damaged assets",
                    item.id,
                    item.name,
                    asset_type_to_string(item.asset_type),
                    spath,
                    errors
                )));
                if possible > 0 {
                    writer.notices.push(Notice::warning(format!(
                        "[INVENTORY ARCHIVER Warning]: item also contains {0} references that may be to missing or damaged assets or not a problem",
                        possible
                    )));
                }
            } else if possible > 0 {
                writer.notices.push(Notice::warning(format!(
                    "[INVENTORY ARCHIVER Warning]: item {0} '{1}', type {2}, in '{3}', contains {4} references that may be to missing or damaged assets or not a problem",
                    item.id,
                    item.name,
                    asset_type_to_string(item.asset_type),
                    spath,
                    possible
                )));
            }
        }
    }
    if writer.options.verbose {
        // 256–258: the line the walk logs for every item it saves.
        writer.notices.push(Notice::information(format!(
            "[INVENTORY ARCHIVER]: Saving item {0} {1} (asset UUID {2})",
            item.id, item.name, item.asset_id
        )));
    }
    writer.items += 1;
    if writer.items > MAX_SAVE_ITEMS {
        refuse(IAR_SAVE_ITEMS, MAX_SAVE_ITEMS, writer.items);
        return Err(IarSaveError::Items {
            observed: writer.items,
        });
    }
    let body = serialize_item(item, writer.options, writer.inventory)?;
    // After the body, so an item that breaks both caps still reports the control
    // file's, which is the order [`write_member`] would have refused them in;
    // before the name, so the escape's two `replace` copies and the joined path
    // are never built for a name that cannot fit the budget.
    room_for_name(path, &item.name)?;
    let name = create_archive_item_name(&item.name, item.id);
    let member_path = format!("{path}{name}");
    write_member(writer, &member_path, MemberKind::Item, body.as_bytes())?;
    Ok(())
}

/// `SaveInvItem` 170–186: the `--exclude` filter, by the item's own name or its
/// id's hyphenated spelling — the two `Contains` checks at 172–173, ordinal like
/// `List<String>.Contains`. The skip line at 175–180 is verbose-only and names
/// the item and the path the walk is writing into; the `CountFiltered++` at 182
/// is not, and is what the completion line's "Skipped" figure reads.
fn item_excluded<W: Write, I: IarSaveInventory>(
    writer: &mut Writer<'_, W, I>,
    item: &IarItem,
    path: &str,
) -> bool {
    let id = item.id.to_string();
    let hit = writer
        .options
        .exclude
        .iter()
        .any(|entry| entry == &item.name || entry == &id);
    if hit && writer.options.verbose {
        writer.notices.push(Notice::information(format!(
            "[INVENTORY ARCHIVER]: Skipping inventory item {0} {1} at {2}",
            item.name, item.id, path
        )));
    }
    if hit {
        writer.filtered += 1;
    }
    hit
}

/// `SaveInvFolder` 278–291: the `--excludefolders` filter, by the folder's own
/// name or its id's hyphenated spelling — the two `Contains` checks at 280–281,
/// ordinal like `List<String>.Contains`. The skip line at 285–287 is
/// verbose-only and names the folder and the path the pin passed in, which is
/// `inventory/` for the start folder and the parent's extended path for a child.
///
/// The return at 289 counts nothing: `CountFiltered` stays where it is, which is
/// why a folder exclusion never shows in the completion line's "Skipped" figure
/// while an item exclusion does.
fn folder_excluded<W: Write, I: IarSaveInventory>(
    writer: &mut Writer<'_, W, I>,
    folder: &IarFolder,
    path: &str,
) -> bool {
    let id = folder.id.to_string();
    let hit = writer
        .options
        .exclude_folders
        .iter()
        .any(|entry| entry == &folder.name || entry == &id);
    if hit && writer.options.verbose {
        writer.notices.push(Notice::information(format!(
            "[INVENTORY ARCHIVER]: Skipping folder {0} at {1}",
            folder.name, path
        )));
    }
    hit
}

/// `CanUserArchiveObject` 324–345: the `--perm` filter over the item's
/// `CurrentPermissions`. The filter is `FilterContent`, uppercased once at 366;
/// a null filter — the key absent — allows everything, as does a filter naming
/// none of the three letters, and `Contains` makes a repeated letter behave as
/// once. The three bits are `PermissionMask`'s (Util.cs 78–80): Copy `1 << 15`,
/// Transfer `1 << 13` and Modify `1 << 14`. The pin's `UserID` argument is read
/// by nothing in the method's body, so the port does not carry it.
fn can_user_archive_object(filter: Option<&str>, current_permissions: u32) -> bool {
    let Some(filter) = filter else {
        // 325–326: `FilterContent == null` allows the export.
        return true;
    };
    let can_copy = current_permissions & PERMISSION_COPY != 0;
    let can_transfer = current_permissions & PERMISSION_TRANSFER != 0;
    let can_modify = current_permissions & PERMISSION_MODIFY != 0;
    // 335–342: each letter the filter names, tested against its bit.
    !(filter.contains('C') && !can_copy)
        && !(filter.contains('T') && !can_transfer)
        && !(filter.contains('M') && !can_modify)
}

/// The `--skipbadassets` error lines, 214 and 220: one over a missing asset and
/// one over an asset with no data, each naming the item's asset id, its own id
/// and its two type fields — the `InvType` int and the truncated `AssetType`
/// enum's `ToString`. The pin's two interpolations carry a space inside the
/// braces (`{ inventoryItem.Name}`), which the language drops; the text below is
/// the text the line carries.
fn bad_asset_line(word: &str, item: &IarItem) -> String {
    format!(
        "[INVENTORY ARCHIVER] {word} asset {0} on item {1} ({2}) type {3}({4})",
        item.asset_id,
        item.name,
        item.id,
        item.inv_type,
        asset_type_to_string(item.asset_type)
    )
}

/// `(AssetType)value.ToString()`, as `SaveInvItem` 204 casts and 244 and 251
/// log: the enum's name where the truncated code is one the enum defines, and
/// the decimal of the truncated `sbyte` where it is not — which is what .NET's
/// `Enum.ToString` answers for an undefined value. The cast is C#'s unchecked
/// one, the int's low byte re-signed, so 280 prints as `Link` and 255 as `-1`.
/// The table is the enum's own — `OpenMetaverse.Types`' `AssetType`, underlying
/// `sbyte`, read at the pin — and the two codes `SLUtil.AssetTypeFromCode`
/// (52–58) maps an undefined code to, `Unknown`, are already in it.
fn asset_type_to_string(asset_type: i32) -> String {
    let code = asset_type as i8;
    let name = match code {
        0 => "Texture",
        1 => "Sound",
        2 => "CallingCard",
        3 => "Landmark",
        5 => "Clothing",
        6 => "Object",
        7 => "Notecard",
        8 => "Folder",
        10 => "LSLText",
        11 => "LSLBytecode",
        12 => "TextureTGA",
        13 => "Bodypart",
        17 => "SoundWAV",
        18 => "ImageTGA",
        19 => "ImageJPEG",
        20 => "Animation",
        21 => "Gesture",
        22 => "Simstate",
        24 => "Link",
        25 => "LinkFolder",
        26 => "MarketplaceFolder",
        49 => "Mesh",
        56 => "Settings",
        57 => "Material",
        58 => "GLTF",
        59 => "GLTF_bin",
        -2 => "OSMaterial",
        -1 => "Unknown",
        other => return other.to_string(),
    };
    name.to_owned()
}

/// `AssetsRequest.Execute` 118–198 over `AssetsArchiver.WriteData` 120–140: the
/// fetch pass that writes the `assets/` members the gather collected.
///
/// Two of the pin's parts have no counterpart here and are not faked. The
/// 90-second timeout timer (128–131, 139–144, 188–189) has nothing to time out
/// against — no source Ferroan has is slow enough — as the OAR save's fetch pass
/// records, and the two garbage collections (171–175, 196) have nothing to
/// collect. `PostProcess` (227–236), the `--home` rewrite of an `Object`
/// asset's creator data, is Q686's, as `iar/mod.rs` says, and this pass does not
/// apply it; a recording pairing `--home` with an `Object` asset would differ
/// there.
fn write_gathered_assets<W: Write, I: IarSaveInventory>(
    writer: &mut Writer<'_, W, I>,
) -> Result<(), IarSaveError> {
    // The gathered list, cloned: the loop below fetches and writes through
    // `writer` while reading it. The pin hands the dictionary itself to the
    // request (479) and iterates it there; an add-only `Dictionary<UUID, sbyte>`
    // enumerates in insertion order, which is the order the gatherer recorded
    // it in, so the clone changes no order.
    let gathered = writer.gatherer.gathered().to_vec();
    // 121–126: `m_repliesRequired == 0` returns before the timer and the loop,
    // so an empty gather writes no member and logs no closing line — the
    // fixture's `empty-inventory` case records exactly that.
    if gathered.is_empty() {
        return Ok(());
    }
    // 100–116's `previousErrorsCount`: the gather's `FailedUUIDs.Count` (479),
    // which 186 adds to this pass's own not-found count for the closing line.
    let previous_errors = writer.gatherer.failed_count() as u64;
    let mut found: u64 = 0;
    let mut not_found: u64 = 0;
    let mut written: u64 = 0;
    for (id, gathered_type) in gathered {
        // 140: the fetch. 146–150: a null asset is recorded not-found and the
        // loop goes on. The pin's per-asset `try` at 137 and its `catch` at
        // 179–182 log an `Execute failed` line and go on; a Ferroan fetch that
        // fails is the gatherer's `None`, which is the pin's null asset.
        let Some(asset) = writer.inventory.get_asset(id) else {
            not_found += 1;
            continue;
        };
        // 152–161: a zero `FullID` takes the gathered key, and a key that does
        // not parse is logged "cannot save asset ... Invalid UUID" and counted
        // not-found. The gatherer's ids are `Uuid`s and every asset fetched here
        // answers under the id it was gathered by, so the repair is the identity
        // and the line has nothing to fire against.
        // 163–168: a gathered `Unknown` type overwrites the asset's own, and the
        // rewrite line logs the key. `SLUtil.AssetTypeFromCode(-1)` is
        // `AssetType.Unknown` (SLUtil.cs 52–58), so the line's second field
        // reads `Unknown`.
        let type_code = if gathered_type == UNKNOWN {
            writer.notices.push(Notice::information(format!(
                "[ARCHIVER]: Rewriting broken asset type for {id} to Unknown"
            )));
            UNKNOWN
        } else {
            asset.type_code
        };
        found += 1;
        // `AssetsArchiver.WriteData` 125–134: the member's path is the id and
        // the extension `ArchiveConstants.ASSET_TYPE_TO_EXTENSION` (100–126)
        // names for the type, and a type the table does not name logs the line
        // at 131–133 and writes the member without an extension anyway.
        let (member, recognized) = asset_member_path(id, type_code);
        if !recognized {
            writer.notices.push(Notice::error(format!(
                "[ARCHIVER]: Unrecognized asset type {type_code} with uuid {id}. This asset will be saved but may not load"
            )));
        }
        // `write_member` charges the four bounds before the header, as it does
        // for every member; the asset's bytes carry no control-file charge,
        // which bounds the XML text only.
        write_member(writer, &member, MemberKind::Asset, &asset.data)?;
        written += 1;
        // 136–139: the progress line every `LOG_ASSET_LOAD_NOTIFICATION_INTERVAL`
        // (AssetsArchiver.cs 46) written assets, counting this pass's own.
        if written.is_multiple_of(LOG_ASSET_LOAD_NOTIFICATION_INTERVAL) {
            writer.notices.push(Notice::information(format!(
                "[ARCHIVER]: Added {written} assets to archive"
            )));
        }
    }
    // 186–194: the closing `Debug` line. `totalerrors` is this pass's
    // not-found count over the gather's failed count; the pin's timeout branch
    // (188–189) is the timer's, which is not ported.
    let total_errors = not_found + previous_errors;
    if total_errors == 0 {
        writer.notices.push(Notice::debug(format!(
            "[ARCHIVER]: Successfully added all {found} assets"
        )));
    } else {
        writer.notices.push(Notice::debug(format!(
            "[ARCHIVER]: Successfully added {found} assets ({total_errors} of total possible assets requested were not found, were damaged or were not assets)"
        )));
    }
    Ok(())
}

/// `iar.save-path-bytes` charged before the member name is built.
///
/// [`write_member`] charges the joined path, which is always at least this long:
/// `escape_archive_path` never shortens a name, and the separator, the id and the
/// extension only add. So a node whose own name cannot fit the budget beside its
/// parent's path is refused here, before those copies exist, with the same id and
/// the same error [`write_member`] would have returned — the pre-charge spares an
/// allocation, it changes no answer.
fn room_for_name(parent: &str, name: &str) -> Result<(), IarSaveError> {
    let observed = parent.len() as u64 + name.len() as u64;
    if observed > MAX_SAVE_PATH_BYTES {
        refuse(IAR_SAVE_PATH_BYTES, MAX_SAVE_PATH_BYTES, observed);
        return Err(IarSaveError::PathBytes { observed });
    }
    Ok(())
}

/// One member: the four bounds before the header, then the header and body.
///
/// The fourth is the aggregate, and it is bodies **and** paths: [`IarSaveReport`]
/// keeps `path.to_owned()` beside `body.to_vec()`, so a per-body cap and a count cap
/// leave the path strings' product uncharged as well — 1024 bytes each across the
/// 131,073 members the two walk caps allow is 128 MiB, which is the figure
/// [`MAX_SAVE_RETAINED_BYTES`] is. The pin keeps neither field. The charge is the
/// running total taken from each member as it goes, because summing `written` would
/// be O(n²) over the walk, and it comes after the per-member caps so that a body
/// breaking both still reports the one the walk reached first.
fn write_member<W: Write, I: IarSaveInventory>(
    writer: &mut Writer<'_, W, I>,
    path: &str,
    kind: MemberKind,
    body: &[u8],
) -> Result<(), IarSaveError> {
    let count = writer.written.len() as u64 + 1;
    if count > MAX_SAVE_MEMBERS {
        refuse(IAR_SAVE_MEMBERS, MAX_SAVE_MEMBERS, count);
        return Err(IarSaveError::Members { observed: count });
    }
    let bytes = path.len() as u64;
    if bytes > MAX_SAVE_PATH_BYTES {
        refuse(IAR_SAVE_PATH_BYTES, MAX_SAVE_PATH_BYTES, bytes);
        return Err(IarSaveError::PathBytes { observed: bytes });
    }
    let observed = body.len() as u64;
    if observed > MAX_SAVE_MEMBER_BYTES {
        refuse(IAR_SAVE_MEMBER_BYTES, MAX_SAVE_MEMBER_BYTES, observed);
        return Err(IarSaveError::MemberBytes { observed });
    }
    let retained = writer.retained + bytes + observed;
    if retained > MAX_SAVE_RETAINED_BYTES {
        refuse(IAR_SAVE_RETAINED_BYTES, MAX_SAVE_RETAINED_BYTES, retained);
        return Err(IarSaveError::RetainedBytes { observed: retained });
    }
    // `WriteDir` appends the `/` a directory path needs and writes an empty
    // member; `WriteFile` alone would give the same bytes, because
    // `CreateArchiveFolderName` already ends the path in `/`.
    if kind == MemberKind::Directory {
        writer.tar.write_dir(path)?;
    } else {
        writer.tar.write_file(path, body)?;
    }
    writer.retained = retained;
    writer.written.push(IarSavedMember {
        path: path.to_owned(),
        kind,
        body: body.to_vec(),
    });
    Ok(())
}

/// `CreateControlFile` 587–623: the two version attributes and
/// `assets_included`, written by an `XmlTextWriter` over a `StringWriter` with
/// `Formatting.Indented`. The declaration says `utf-16` because that is the
/// encoding `XmlTextWriter` names for a `StringWriter`, while the bytes the tar
/// member carries are UTF-8 (`TarArchiveWriter.WriteFile` 70–73).
pub(super) fn create_control_file(
    save_assets: bool,
    home: bool,
    notices: &mut Vec<Notice>,
) -> Result<String, IarSaveError> {
    let (major, minor) = if home {
        (HOME_MAJOR_VERSION, HOME_MINOR_VERSION)
    } else {
        (PLAIN_MAJOR_VERSION, PLAIN_MINOR_VERSION)
    };
    // 602: the version the control file is about to carry, logged before the
    // writer exists.
    notices.push(Notice::information(format!(
        "[INVENTORY ARCHIVER]: Creating version {major}.{minor} IAR"
    )));
    let mut out = String::new();
    xml_start(&mut out)?;
    // `<archive` at the document's own level, so no indent.
    let head = format!("<archive major_version=\"{major}\" minor_version=\"{minor}\">\n");
    room(&out, 0, head.len() as u64)?;
    out.push_str(&head);
    xml_element(&mut out, 1, "assets_included", cs_bool(save_assets))?;
    room(&out, 0, "</archive>".len() as u64)?;
    out.push_str("</archive>");
    Ok(out)
}

/// `UserInventoryItemSerializer.Serialize` 217–302: the eighteen fixed elements
/// in the writer's order, then the creator tail the options choose.
///
/// `GroupPermissions` and `ExperienceID` are not elements: the writer never names
/// them, so a column the deserializer reads is a column the save does not write.
/// `CreatorUUID` is the OSPA the creator's account resolves to, and a creator
/// with no account resolves to nothing at all, which is what the pin writes.
fn serialize_item(
    item: &IarItem,
    options: &IarSaveOptions,
    inventory: &mut impl IarSaveInventory,
) -> Result<String, IarSaveError> {
    let creator = creator_id_as_uuid(item);
    let mut out = String::new();
    xml_start(&mut out)?;
    room(&out, 0, "<InventoryItem>\n".len() as u64)?;
    out.push_str("<InventoryItem>\n");
    xml_element(&mut out, 1, "Name", &item.name)?;
    xml_element(&mut out, 1, "ID", &item.id.to_string())?;
    xml_element(&mut out, 1, "InvType", &item.inv_type.to_string())?;
    // `WriteString(null)` between the start and end elements leaves the writer
    // to close it on its own: the fixture's `unknown-creator` case records
    // `<CreatorUUID />`, not an empty pair of tags.
    match ospa_for(&out, creator, inventory)? {
        Some(ospa) => xml_element(&mut out, 1, "CreatorUUID", &ospa)?,
        None => xml_empty(&mut out, 1, "CreatorUUID")?,
    }
    xml_element(&mut out, 1, "CreationDate", &item.creation_date.to_string())?;
    xml_element(&mut out, 1, "Owner", &item.owner.to_string())?;
    xml_element(&mut out, 1, "Description", &item.description)?;
    xml_element(&mut out, 1, "AssetType", &item.asset_type.to_string())?;
    xml_element(&mut out, 1, "AssetID", &item.asset_id.to_string())?;
    xml_element(&mut out, 1, "SaleType", &item.sale_type.to_string())?;
    xml_element(&mut out, 1, "SalePrice", &item.sale_price.to_string())?;
    // The five `uint` fields print the unsigned decimal, which is what TB305
    // records the pin's own readers then refuse above Int32.MaxValue.
    xml_element(
        &mut out,
        1,
        "BasePermissions",
        &item.base_permissions.to_string(),
    )?;
    xml_element(
        &mut out,
        1,
        "CurrentPermissions",
        &item.current_permissions.to_string(),
    )?;
    xml_element(
        &mut out,
        1,
        "EveryOnePermissions",
        &item.everyone_permissions.to_string(),
    )?;
    xml_element(
        &mut out,
        1,
        "NextPermissions",
        &item.next_permissions.to_string(),
    )?;
    xml_element(&mut out, 1, "Flags", &item.flags.to_string())?;
    xml_element(&mut out, 1, "GroupID", &item.group_id.to_string())?;
    xml_element(&mut out, 1, "GroupOwned", cs_bool(item.group_owned))?;
    creator_tail(&mut out, item, creator, options, inventory)?;
    room(&out, 0, "</InventoryItem>".len() as u64)?;
    out.push_str("</InventoryItem>");
    Ok(out)
}

/// `Serialize` 280–294: the `--creators` branch Q685 adds and the `--home`
/// branch Q684 writes. Neither runs without its option, so an archive saved
/// with the default options carries neither element.
fn creator_tail(
    out: &mut String,
    item: &IarItem,
    creator: Uuid,
    options: &IarSaveOptions,
    inventory: &mut impl IarSaveInventory,
) -> Result<(), IarSaveError> {
    // 280–281: the `creators` branch. The key present and the item's own
    // `CreatorData` non-empty write the field's text and nothing else — no
    // `CreatorID`, and the `--home` tail below does not run: this is an `if`,
    // and the home branch its `else if`. An item whose `CreatorData` is empty
    // falls through to the home branch with the key still present, as 280's
    // `!string.IsNullOrEmpty` sends it. The charge is [`xml_element`]'s own,
    // first of its two — the raw length, before the escape copy exists — and
    // unlike the home branch below there is no `format!` to pre-charge for: the
    // element's text is the inventory item's own field.
    if options.creators && !item.creator_data.is_empty() {
        xml_element(out, 1, "CreatorData", &item.creator_data)?;
        return Ok(());
    }
    // 282: `options.ContainsKey("home")`, which the outer `Some` answers. A bare
    // `-` suffix hands the delegate null and leaves the key in, so `--home-`
    // reaches this branch with no URL at all; the fixture's `home-null` records
    // the two elements it then writes.
    let Some(home) = options.home.as_ref() else {
        return Ok(());
    };
    if let Some(account) = inventory.get_account(creator) {
        let home = home.as_deref().unwrap_or_default();
        // `CalcCreatorData(homeURL, uuid, name)` is `homeURL + "/" + uuid + ";" +
        // name`, the three-argument overload the serializer reaches, and C#
        // concatenates a null string as the empty string — so a null home URL
        // writes `/uuid;name` and the element begins with the separator.
        //
        // `iar.save-control-bytes` refuses this element, and the charge lands
        // here rather than only inside `xml_element` so a long value is refused
        // before the copy exists. Of the three parts `home` is the one that
        // arrives from outside, as the `--home` console argument; the other two
        // are the account's own names and the creator id. The figure charged is
        // the one `xml_element` charges for the same element — the same
        // overhead expression and the element's exact text length — so which
        // inputs are refused is unchanged and only the point of the refusal
        // moves earlier.
        let creator_text = creator.to_string();
        let raw_len =
            home.len() + 1 + creator_text.len() + 1 + account.first.len() + 1 + account.last.len();
        let overhead = 2 * "CreatorData".len() as u64 + 6;
        room(
            out,
            1,
            overhead + u64::try_from(raw_len).unwrap_or(u64::MAX),
        )?;
        let name = format!("{} {}", account.first, account.last);
        let data = format!("{home}/{creator_text};{name}");
        xml_element(out, 1, "CreatorData", &data)?;
    }
    match item.creator_id.as_deref() {
        Some(id) => xml_element(out, 1, "CreatorID", id)?,
        // `WriteElementString` over a null value writes the element with no
        // content, which is the `<name />` form the writer's indented formatting
        // gives an empty element.
        None => xml_empty(out, 1, "CreatorID")?,
    }
    Ok(())
}

/// `OspResolver.MakeOspa(userId, userService)` 59–79: the account's OSPA when
/// the account exists, and nothing when it does not.
fn ospa_for(
    out: &str,
    creator: Uuid,
    inventory: &mut impl IarSaveInventory,
) -> Result<Option<String>, IarSaveError> {
    match inventory.get_account(creator) {
        Some(account) => {
            // `iar.save-control-bytes` refuses this element, and the charge
            // lands here rather than only inside `xml_element` so a long name
            // is refused before the copy exists. The figure charged is the one
            // `xml_element` charges for the same element — the same overhead
            // expression and the element's exact text length — so which inputs
            // are refused is unchanged and only the point of the refusal moves
            // earlier. `make_ospa_len` is that length, computed without
            // building the string.
            let overhead = 2 * "CreatorUUID".len() as u64 + 6;
            room(
                out,
                1,
                overhead + make_ospa_len(&account.first, &account.last),
            )?;
            Ok(Some(make_ospa(&account.first, &account.last)))
        }
        None => Ok(None),
    }
}

/// `InventoryItemBase.CreatorIdAsUuid` 95–106: the creator string parsed as the
/// pin's `UUID.TryParse`, and the zero id when it does not parse or is absent.
fn creator_id_as_uuid(item: &IarItem) -> Uuid {
    match item.creator_id.as_deref() {
        None => Uuid::nil(),
        Some(id) => crate::omv_uuid(id),
    }
}

/// `WriteStartDocument`: the declaration and its line feed.
fn xml_start(out: &mut String) -> Result<(), IarSaveError> {
    const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"utf-16\"?>\n";
    room(out, 0, DECLARATION.len() as u64)?;
    out.push_str(DECLARATION);
    Ok(())
}

/// `WriteElementString(name, text)` at `depth`: the escaped text between the
/// tags, on one indented line.
///
/// `iar.save-control-bytes` is charged twice, and the first charge comes before
/// the escape copy exists. Escaping replaces one byte with five at most and never
/// shortens, so `text.len()` is a lower bound on what the element adds: an
/// element that would carry the member past the cap is refused before
/// [`escape_text`] copies an inventory string of any length, and the second
/// charge is the exact one from the escaped length. `save oar`'s `element`
/// counts the length it is given for the same reason, and its `check_room`
/// doc says the element is "refused before it is built".
fn xml_element(out: &mut String, depth: u32, name: &str, text: &str) -> Result<(), IarSaveError> {
    // `<`, the name, `>`, the text, `</`, the name, `>` and the line feed.
    let overhead = 2 * name.len() as u64 + 6;
    room(out, depth, overhead + text.len() as u64)?;
    let escaped = escape_text(text);
    room(out, depth, overhead + escaped.len() as u64)?;
    indent(out, depth);
    out.push_str(&format!("<{name}>{escaped}</{name}>\n"));
    Ok(())
}

/// `WriteElementString(name, null)`: the element with no content.
fn xml_empty(out: &mut String, depth: u32, name: &str) -> Result<(), IarSaveError> {
    // `<`, the name, ` />` and the line feed.
    room(out, depth, name.len() as u64 + 5)?;
    indent(out, depth);
    out.push_str(&format!("<{name} />\n"));
    Ok(())
}

/// A C# `bool` as `XmlTextWriter` writes it: `ToString` on a `Boolean` capitalises,
/// where Rust's `Display` for `bool` does not.
fn cs_bool(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

/// The text `XmlTextWriter` escapes in element content: `&`, `<` and `>`.
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// The room check every append goes through, counting the indent the append adds
/// beside its own text. `iar.save-control-bytes` bounds the control file and the
/// item body alike, because both are written as one member body.
fn room(out: &str, depth: u32, added: u64) -> Result<(), IarSaveError> {
    let observed = out.len() as u64 + u64::from(depth) * 2 + added;
    if observed > MAX_SAVE_CONTROL_BYTES {
        refuse(IAR_SAVE_CONTROL_BYTES, MAX_SAVE_CONTROL_BYTES, observed);
        return Err(IarSaveError::ControlBytes { observed });
    }
    Ok(())
}

fn indent(out: &mut String, depth: u32) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn refuse(id: &'static str, limit: u64, observed: u64) {
    ferroan_diag::refuse(id, Kind::Hard, limit, observed, ROUTE);
}

#[cfg(test)]
mod tests {
    //! The file layer, which the fixture replay cannot reach.
    //!
    //! [`save_iar_to_file`] is the pin's file constructor — the `FileMode.Create`
    //! at `InventoryArchiveWriteRequest`'s `savePath` overload and the gzip stream
    //! the load reads through — and the only entry point in this row that writes
    //! an `.iar` to disk. `the_iar_save_matches_the_pin10_fixture` compares the
    //! tar stream `save_iar_command` hands back in memory, so it proves nothing
    //! about the container, the file or the truncation the two pre-member failures
    //! need. These two tests drive the file itself and read it back, and every
    //! expectation is the fixture's: `tar_sha256` is the digest of the tar stream
    //! the pin wrote inside its own container, and `file` is the name the pin left
    //! behind.

    use super::super::IarSaveInventory;
    use super::super::ospa::NULL_REFERENCE;
    use super::super::save_console::SaveIarCommand;
    use super::super::save_replay::{argv, fixture, seed};
    use super::super::testrig::{LIMIT_TEST, MemoryInventory, TestAccounts, limit_hits};
    use super::*;
    use crate::oar::save_assets::AssetData;
    use flate2::read::GzDecoder;
    use sha2::{Digest, Sha256};
    use std::io::Read;

    /// The limit counter is process-global and the load's and ospa's tests trip
    /// the same helper, so every bound test here holds the one guard `testrig`
    /// exports and reads the counter before and after.
    fn hits(id: &str) -> u64 {
        limit_hits(id, "refuse")
    }

    fn test_user() -> IarUser {
        IarUser {
            id: Uuid::new_v4(),
            first: "Percy".to_string(),
            last: "Shelley".to_string(),
        }
    }

    /// The parentless folder `get_root_folder` answers, as the load's tests build
    /// it: `-1` is `FOLDER_TYPE_NONE`, the type a user's own root carries.
    fn root_of(user: &IarUser) -> IarFolder {
        IarFolder {
            id: user.id,
            name: "My Inventory".to_string(),
            owner: user.id,
            folder_type: -1,
            parent: Uuid::nil(),
            version: 1,
        }
    }

    /// A distinct id for a distinct seeded node, so the bound tests below can seed
    /// tens of thousands without repeating one.
    fn slot_of(seed: u32) -> Uuid {
        let mut bytes = [0u8; 16];
        bytes[..4].copy_from_slice(&seed.to_be_bytes());
        Uuid::from_bytes(bytes)
    }

    fn child_of(name: String, seed: u32, parent: Uuid, owner: Uuid) -> IarFolder {
        IarFolder {
            id: slot_of(seed),
            name,
            owner,
            folder_type: -1,
            parent,
            version: 1,
        }
    }

    fn item_of(name: String, seed: u32, folder: Uuid, owner: Uuid, description: String) -> IarItem {
        IarItem {
            id: slot_of(seed),
            folder,
            owner,
            name,
            description,
            asset_id: slot_of(seed),
            ..IarItem::blank(0)
        }
    }

    /// A save of the root's contents, which is the path `inventory/` names: the
    /// pin's `Execute` 406–408 takes the root itself and 395's wildcard leaves
    /// `save_folder_contents_only` true, so the walk opens the root and writes its
    /// children. This is the shape every bound test below uses, because it is the
    /// one that walks.
    fn save_root(
        user: &IarUser,
        inventory: &mut impl IarSaveInventory,
    ) -> (Result<IarSaveReport, IarSaveError>, Vec<u8>) {
        let mut out = Vec::new();
        let result = save_iar(&mut out, &IarSaveOptions::default(), user, "/", inventory);
        (result, out)
    }

    /// A working directory of one test's own, removed when the test ends.
    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("ferroan-iar-save-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path)
                .unwrap_or_else(|error| panic!("cannot create {}: {error}", path.display()));
            Scratch(path)
        }

        fn path(&self, name: &str) -> std::path::PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn cases() -> Vec<serde_json::Value> {
        fixture()["cases"]
            .as_array()
            .cloned()
            .unwrap_or_else(|| panic!("the fixture lists no cases"))
    }

    /// The parsed command, the seeded tree and the user the command's own lookup
    /// resolves, for one case.
    fn prepared(
        case: &serde_json::Value,
        name: &str,
    ) -> (SaveIarCommand, MemoryInventory, IarUser) {
        let command = argv(case, name);
        let args: Vec<&str> = command.iter().map(String::as_str).collect();
        let SaveIarParse::Ready(command) = parse_save_iar(&args) else {
            panic!("{name}: the fixture's command does not parse");
        };
        let (inventory, mut accounts) = seed(case, name);
        let mut notices = Vec::new();
        let user = get_user_info(
            &command.first,
            &command.last,
            &command.password,
            &mut accounts,
            &mut notices,
        )
        .unwrap_or_else(|| panic!("{name}: the fixture's user does not resolve"));
        (command, inventory, user)
    }

    fn digest(body: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(body);
        hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// Every case that saved an archive: the file `save_iar_to_file` writes,
    /// gunzipped, is the tar stream the pin wrote, byte for byte, under the name
    /// the pin left.
    #[test]
    fn the_file_form_writes_the_tar_stream_the_pin_recorded() {
        let scratch = Scratch::new("stream");
        let mut checked = 0;
        for case in cases() {
            let name = case["name"]
                .as_str()
                .unwrap_or_else(|| panic!("a case has no name"))
                .to_owned();
            let context = name.clone();
            // A case the pin recorded no round trip for wrote no archive to
            // compare: the usage line, an unknown user, a wrong password, a path
            // that resolved to nothing and a null root folder. The two last ones
            // are the next test's.
            if case
                .get("round_trip")
                .is_none_or(serde_json::Value::is_null)
            {
                continue;
            }
            let want = case["tar_sha256"]
                .as_str()
                .unwrap_or_else(|| panic!("{context}: the case recorded no tar digest"))
                .to_owned();
            let (command, mut inventory, user) = prepared(&case, &name);
            let path = scratch.path(&command.save_path);
            assert_eq!(
                case["file"].as_str(),
                Some(command.save_path.as_str()),
                "{context}: the port writes a different file than the pin left"
            );
            let report = save_iar_to_file(
                &path,
                &command.options,
                &user,
                &command.inv_path,
                &mut inventory,
            )
            .unwrap_or_else(|error| panic!("{context}: the save failed with {error}"));
            // `save_iar` is the request alone and reports no saved event — that is
            // the command's. What proves the save ran is the member list, which
            // starts with the control file as `Execute` 434–441 orders it, and the
            // digest below.
            assert!(
                matches!(
                    report.members.first().map(|member| member.kind),
                    Some(MemberKind::Control)
                ),
                "{context}: the archive does not start with the control file"
            );
            let written = std::fs::read(&path)
                .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
            let mut tar = Vec::new();
            GzDecoder::new(written.as_slice())
                .read_to_end(&mut tar)
                .unwrap_or_else(|error| {
                    panic!("{context}: the file is not a gzip container: {error}")
                });
            assert_eq!(
                want,
                digest(&tar),
                "{context}: the file's tar stream differs from the pin's"
            );
            checked += 1;
        }
        assert!(
            checked > 0,
            "the fixture lists no case that saved an archive"
        );
    }

    /// The three failures the pin reaches before its first member leave a
    /// zero-length file behind: the constructor's `FileMode.Create` put it there
    /// and a `GZipStream` that never saw a byte writes none of itself. flate2
    /// writes its header on the first write and again when the encoder drops, so
    /// without [`save_iar_to_file`]'s truncation those three files would carry
    /// twenty bytes where the fixture recorded none. The third is Q685's: a bare
    /// `--perm-` raises before the try block, so its stream is never even closed
    /// by the catch.
    #[test]
    fn the_file_form_leaves_an_empty_file_for_the_three_pre_member_failures() {
        let scratch = Scratch::new("empty");
        let mut checked = Vec::new();
        for name in ["missing-path", "no-root-folder", "perm-dash"] {
            let case = cases()
                .into_iter()
                .find(|case| case["name"].as_str() == Some(name))
                .unwrap_or_else(|| panic!("the fixture lists no {name} case"));
            let (command, mut inventory, user) = prepared(&case, name);
            let path = scratch.path(&command.save_path);
            assert_eq!(
                case["file"].as_str(),
                Some(command.save_path.as_str()),
                "{name}: the port writes a different file than the pin left"
            );
            let error = save_iar_to_file(
                &path,
                &command.options,
                &user,
                &command.inv_path,
                &mut inventory,
            )
            .err()
            .unwrap_or_else(|| {
                panic!("{name}: the save did not fail, so there is nothing to truncate")
            });
            assert!(
                matches!(
                    error,
                    IarSaveError::PathNotFound { .. }
                        | IarSaveError::NullRootFolder
                        | IarSaveError::NullPermissionFilter
                ),
                "{name}: the save failed with something else: {error}"
            );
            let written = std::fs::read(&path)
                .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
            assert!(
                written.is_empty(),
                "{name}: the file carries {} bytes and the pin left none",
                written.len()
            );
            checked.push(name);
        }
        assert_eq!(
            checked,
            ["missing-path", "no-root-folder", "perm-dash"],
            "the three pre-member failures did not all refuse"
        );
    }

    // The bounds a save can be driven past, each through `save_iar` and each read
    // back through `ferroan_diag`'s counter, so a mutation that drops a bound or
    // raises it past the test's input turns the test red.
    //
    // Q684 left two of the seven without a test because no input reached them, and
    // Q685's asset phase made both reachable but left them untested for cost:
    // `iar.save-members` sits at 262,144, which the gatherer's own 262,144-id
    // admission beside the walk's 131,073 members now passes, and
    // `iar.save-member-bytes` sits at 1536 MiB above every body
    // `iar.save-control-bytes` lets through, and an `assets/` body now reaches it
    // with no control-file charge in front. Driving the first past its cap wants
    // over 131,000 gathered assets seeded and a tar stream near 134 MB written,
    // and the second is 1536 MiB, which no test allocates; the arithmetic is in
    // `docs/found/Q685.md`, and `the_asset_body_is_not_charged_against_the_control_cap`
    // below proves the charge's other half — that an asset body walks straight
    // through `write_member`'s four bounds, the same ones the five tested caps
    // below are read through.
    //
    // `docs/found/Q684.md` entry 10 claimed none of the six could be tested and gave
    // "seeding 65,537 items or a 1.5 GiB body per cap" as the reason. The first half
    // of that is wrong — 65,537 items is a 13 MB seed list and one open of the root
    // reads them — and the entry is corrected there.

    /// `iar.save-path-bytes`: a folder whose own name cannot fit beside the path its
    /// parent already holds. `open_level` charges [`room_for_name`] before
    /// `create_archive_folder_name` builds the escaped name, so the refusal reports
    /// 1035 — the ten bytes of `inventory/` and the 1025 of the name — and not the
    /// joined member path, which would carry the separator, the 36-character id and
    /// the extension on top of both.
    #[test]
    fn the_path_cap_refuses_a_node_name_that_cannot_fit() {
        let _guard = LIMIT_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        inventory.seed_folder(child_of("x".repeat(1025), 2, user.id, user.id));
        let before = hits(IAR_SAVE_PATH_BYTES);
        let (result, _) = save_root(&user, &mut inventory);
        let error = result
            .err()
            .unwrap_or_else(|| panic!("the save wrote an archive past the path cap"));
        assert!(
            matches!(error, IarSaveError::PathBytes { observed: 1035 }),
            "the save failed with something else: {error}"
        );
        assert_eq!(
            hits(IAR_SAVE_PATH_BYTES),
            before + 1,
            "the refusal left no readout under its id"
        );
    }

    /// `iar.save-control-bytes`: one item's description past 8 MiB. The item body is
    /// written as one member, so the cap bounds the control file and every body
    /// alike, and this is the one that fires — the member cap is 1536 MiB and the
    /// retained cap is 128 MiB, so a 9 MB description is refused here and not by
    /// either of the two above it, which is the order [`write_item`] documents.
    #[test]
    fn the_control_cap_refuses_a_description_past_eight_mebibytes() {
        let _guard = LIMIT_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        inventory.seed_item(item_of(
            "fat".to_owned(),
            2,
            user.id,
            user.id,
            "a".repeat(9_000_000),
        ));
        let before = hits(IAR_SAVE_CONTROL_BYTES);
        let (result, _) = save_root(&user, &mut inventory);
        let error = result
            .err()
            .unwrap_or_else(|| panic!("the save wrote a body past the control cap"));
        assert!(
            matches!(error, IarSaveError::ControlBytes { observed } if observed > 8 * 1024 * 1024),
            "the save failed with something else: {error}"
        );
        assert_eq!(
            hits(IAR_SAVE_CONTROL_BYTES),
            before + 1,
            "the refusal left no readout under its id"
        );
    }

    /// `iar.save-control-bytes` on the `CreatorData` element, and the one bound in
    /// this file whose input arrives as a console argument rather than from the
    /// store: `--home` is the value [`creator_tail`] concatenates, so the cap has to
    /// refuse it before the `format!` that builds the element and not only inside
    /// [`xml_element`] afterwards. The refusal is the same error and the same
    /// readout under the same id as the description cap's, which is what makes
    /// charging the element earlier behaviour-neutral: the figure charged is the one
    /// `xml_element` charges for the same element, so no input moves from refused to
    /// written or back.
    #[test]
    fn the_control_cap_refuses_a_home_argument_past_eight_mebibytes() {
        let _guard = LIMIT_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let user = test_user();
        // The element is written only for an item whose creator resolves to an
        // account, so the seed carries one and points the item at it.
        let creator = Uuid::from_u128(0x686f);
        let seeded = || {
            let mut inventory = MemoryInventory::new();
            inventory.seed_folder(root_of(&user));
            inventory.seed_account(IarUser {
                id: creator,
                first: "Percy".to_string(),
                last: "Shelley".to_string(),
            });
            let mut item = item_of("home".to_owned(), 2, user.id, user.id, String::new());
            item.creator_id = Some(creator.to_string());
            inventory.seed_item(item);
            inventory
        };
        // The positive leg runs first, on its own copy of the seed: the same tree
        // with a short home writes the element, so the refusal below is the home's
        // length and not the seed's shape. Without it this test would also pass on
        // a tree that never reaches `creator_tail`, or on a save the control file's
        // own charge refused before any item was serialized.
        let short = IarSaveOptions {
            home: Some(Some("https://example.test".to_string())),
            ..Default::default()
        };
        let mut out = Vec::new();
        let report = save_iar(&mut out, &short, &user, "/", &mut seeded())
            .unwrap_or_else(|error| panic!("the short home was refused with {error}"));
        let want = b"<CreatorData>".to_vec();
        assert!(
            report.members.iter().any(|member| member
                .body
                .windows(want.len())
                .any(|window| window == want.as_slice())),
            "the short home wrote no CreatorData element, so the leg below proves nothing"
        );
        let long = IarSaveOptions {
            home: Some(Some("h".repeat(9_000_000))),
            ..Default::default()
        };
        let before = hits(IAR_SAVE_CONTROL_BYTES);
        let mut out = Vec::new();
        let result = save_iar(&mut out, &long, &user, "/", &mut seeded());
        let error = result
            .err()
            .unwrap_or_else(|| panic!("the save wrote a CreatorData element past the control cap"));
        assert!(
            matches!(error, IarSaveError::ControlBytes { observed } if observed > 8 * 1024 * 1024),
            "the save failed with something else: {error}"
        );
        assert_eq!(
            hits(IAR_SAVE_CONTROL_BYTES),
            before + 1,
            "the refusal left no readout under its id"
        );
    }

    /// `iar.save-retained-bytes`, and the only bound here that measures an aggregate
    /// rather than one value: the report keeps every member's body *and* every
    /// member's path, and a per-body cap and a count cap bound neither product.
    /// Eighteen items whose 7.6 MB bodies each sit under the 8 MiB
    /// `iar.save-control-bytes` allows: the seventeen fit, because 17 × 7.6 MB is
    /// under the 128 MiB one save may retain, and the eighteenth passes it.
    ///
    /// The figures come from the report's own field lengths rather than from a second
    /// run. A successful save of the same seventeen items reports what the report
    /// kept, and adding one member's body and path to that total must be exactly what
    /// the eighteenth refuses at. That is what proves the charge is the running total
    /// of both fields across all eighteen members: a cap that tripped at any other
    /// index reports a different figure, and one that charged bodies only reports
    /// seventeen fewer path bytes than this. The names are zero-padded to a fixed
    /// width so every member's path is the same length and the last one's is the
    /// eighteenth's.
    #[test]
    fn the_retained_cap_refuses_the_aggregate_the_other_caps_allow() {
        let _guard = LIMIT_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let user = test_user();
        let fat = |count: u32| {
            let mut inventory = MemoryInventory::new();
            inventory.seed_folder(root_of(&user));
            for seed in 1..=count {
                inventory.seed_item(item_of(
                    format!("item-{seed:06}"),
                    seed,
                    user.id,
                    user.id,
                    "a".repeat(7_600_000),
                ));
            }
            inventory
        };
        let (report, out) = {
            let mut inventory = fat(17);
            let (result, out) = save_root(&user, &mut inventory);
            (
                result
                    .unwrap_or_else(|error| panic!("seventeen bodies fit under the cap: {error}")),
                out,
            )
        };
        assert_eq!(
            report.members.len(),
            18,
            "the successful save wrote the control file and seventeen items"
        );
        let kept: u64 = report
            .members
            .iter()
            .map(|member| member.body.len() as u64 + member.path.len() as u64)
            .sum();
        let before = hits(IAR_SAVE_RETAINED_BYTES);
        let mut inventory = fat(18);
        let (result, refused_out) = save_root(&user, &mut inventory);
        let observed = match result {
            Err(IarSaveError::RetainedBytes { observed }) => observed,
            other => {
                panic!("the save of eighteen items did not refuse at the retained cap: {other:?}")
            }
        };
        assert_eq!(
            hits(IAR_SAVE_RETAINED_BYTES),
            before + 1,
            "the refusal left no readout under its id"
        );
        assert!(
            observed > MAX_SAVE_RETAINED_BYTES,
            "the refusal reports {observed} retained bytes against a cap of {MAX_SAVE_RETAINED_BYTES}"
        );
        let last = &report.members[report.members.len() - 1];
        assert_eq!(
            observed,
            kept + last.body.len() as u64 + last.path.len() as u64,
            "the refusal's figure is not the report's own total plus one more member"
        );
        // The refused stream is a prefix of the successful one, which is what
        // `iar.save-retained-bytes`'s row claims: the charge comes before the member
        // is written, so the seventeen bodies and the control file are in the archive
        // and the eighteenth is not. The successful stream is the longer of the two by
        // `TarWriter::close`'s two zero blocks, which only a save that reaches its end
        // writes, so the lengths differ and the prefix does not.
        assert!(
            !refused_out.is_empty() && out.starts_with(&refused_out),
            "the refused stream is not a prefix of the successful one"
        );
    }

    /// `iar.save-items`: 65,537 items in the one folder the walk opens. `open_level`
    /// reads the root's contents once and `write_item` counts each item as it writes
    /// it, so the scan is O(items) once and not once per item: this seeds the whole
    /// 13 MB list and writes 65,536 member bodies before the 65,537th refuses.
    #[test]
    fn the_item_cap_refuses_the_sixty_five_thousand_and_seventh_item() {
        let _guard = LIMIT_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        for seed in 1..=65_537u32 {
            inventory.seed_item(item_of(
                format!("item-{seed}"),
                seed,
                user.id,
                user.id,
                String::new(),
            ));
        }
        let before = hits(IAR_SAVE_ITEMS);
        let (result, _) = save_root(&user, &mut inventory);
        let error = result
            .err()
            .unwrap_or_else(|| panic!("the save wrote 65,537 items past the cap"));
        assert!(
            matches!(error, IarSaveError::Items { observed: 65_537 }),
            "the save failed with something else: {error}"
        );
        assert_eq!(
            hits(IAR_SAVE_ITEMS),
            before + 1,
            "the refusal left no readout under its id"
        );
    }

    /// `iar.save-folders`: the walk opens the root and then every folder it reaches,
    /// and `open_level` counts each open against 65,536. The root is the first folder
    /// counted, so 65,536 children of it refuse at 65,537.
    ///
    /// This is the slowest test in the crate, and the cost is the seed list rather
    /// than the walk: 65,536 directory members are written and every one of them is
    /// a member the report keeps. `MemoryInventory` answers `get_folder_content`
    /// from a parent index, as the production service does, which keeps the walk
    /// itself linear; against the scan this replaced — every folder the rig holds,
    /// read once per open — the same test cost 46.64 seconds of debug run and 4.3e9
    /// comparisons, and `docs/found/Q684.md` carries both readings.
    #[test]
    fn the_folder_cap_refuses_the_sixty_five_thousand_and_seventh_folder() {
        let _guard = LIMIT_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        for seed in 1..=65_536u32 {
            inventory.seed_folder(child_of(format!("child-{seed}"), seed, user.id, user.id));
        }
        let before = hits(IAR_SAVE_FOLDERS);
        let (result, _) = save_root(&user, &mut inventory);
        let error = result
            .err()
            .unwrap_or_else(|| panic!("the save walked 65,537 folders past the cap"));
        assert!(
            matches!(error, IarSaveError::Folders { observed: 65_537 }),
            "the save failed with something else: {error}"
        );
        assert_eq!(
            hits(IAR_SAVE_FOLDERS),
            before + 1,
            "the refusal left no readout under its id"
        );
    }

    /// `Execute` 352–359 sets `SaveAssets` in two steps — `noassets` clears it,
    /// `skipbadassets` sets it back — so the combined value, not `no_assets`
    /// alone, decides `assets_included` and the "Not saving" line. The fixture
    /// records `--noassets` on its own, so the replay cannot see the combination;
    /// this drives `save_iar` over all four flag pairs and reads both observables
    /// back. The expected values are the pin's own truth table: the constructor
    /// sets `SaveAssets = true` at 134, 352–353 clears it on `noassets` and
    /// 355–359 sets it back on `skipbadassets`, so both flags together leave it
    /// true and the `else` at 485–490 logs the "Not saving" line only when it is
    /// false — that is, `--noassets` without `--skipbadassets`.
    #[test]
    fn the_two_asset_flags_combine_the_way_the_pin_orders_them() {
        let user = test_user();
        // (no_assets, skip_bad_assets, assets_included, "Not saving" line logged)
        let table = [
            (false, false, true, false),
            (true, false, false, true),
            (false, true, true, false),
            (true, true, true, false),
        ];
        for (no_assets, skip_bad_assets, want_assets, want_line) in table {
            let mut inventory = MemoryInventory::new();
            inventory.seed_folder(root_of(&user));
            let options = IarSaveOptions {
                no_assets,
                skip_bad_assets,
                ..Default::default()
            };
            let mut out = Vec::new();
            let report = save_iar(&mut out, &options, &user, "/", &mut inventory)
                .unwrap_or_else(|error| panic!("the save failed with {error}"));
            let included = report
                .control_file
                .contains("<assets_included>True</assets_included>");
            assert_eq!(
                included,
                want_assets,
                "no_assets={no_assets} skip_bad_assets={skip_bad_assets}: assets_included is {} and the pin writes {}",
                if included { "True" } else { "False" },
                if want_assets { "True" } else { "False" }
            );
            let line = report.notices.iter().any(|notice| {
                notice.message
                    == "[INVENTORY ARCHIVER]: Not saving assets since --noassets was specified"
            });
            assert_eq!(
                line,
                want_line,
                "no_assets={no_assets} skip_bad_assets={skip_bad_assets}: the port {} the Not-saving line and the pin {}",
                if line { "logs" } else { "does not log" },
                if want_line { "logs" } else { "does not log" }
            );
        }
    }

    /// The `SaveIarParse::Option` arm maps a raised `OptionException` into the
    /// report's `option_exception`, and no fixture case drives it — the grammar
    /// lines run `parse_save_iar` directly, so the mapping from parse exception to
    /// report never runs through one. This drives the whole command over a line the
    /// fixture records the pin raising on and reads the mapping back, so the path
    /// from a raised exception to the report is exercised. The expected text is the
    /// fixture's own, recorded from the pin's `NDesk.Options` parse; the report
    /// carries the bare message and the recording the `NDesk.Options.OptionException: `
    /// prefix beside it.
    #[test]
    fn a_raised_option_exception_reaches_the_report() {
        let document = fixture();
        let grammar = document["grammar"]
            .as_array()
            .unwrap_or_else(|| panic!("the fixture lists no grammar lines"));
        let (command, recorded) = grammar
            .iter()
            .find_map(|line| {
                let exception = line["parse"]["exception"].as_str()?;
                Some((argv(line, "option-exception"), exception.to_owned()))
            })
            .expect("the fixture records no raising grammar line");
        let args: Vec<&str> = command.iter().map(String::as_str).collect();
        let mut inventory = MemoryInventory::new();
        let mut accounts = TestAccounts::new(Vec::new(), Vec::new());
        let mut out = Vec::new();
        let report = save_iar_command(&args, &mut out, &mut inventory, &mut accounts)
            .expect("the option exception leaves the handler as an Ok report");
        let want = recorded
            .strip_prefix("NDesk.Options.OptionException: ")
            .unwrap_or_else(|| panic!("the recorded exception has no NDesk prefix: {recorded}"));
        assert_eq!(
            report.option_exception.as_deref(),
            Some(want),
            "the report's option exception differs from the pin's"
        );
        assert!(report.members.is_empty(), "the raised line wrote members");
        assert!(report.outcome.is_none(), "the raised line fired an event");
        assert!(out.is_empty(), "the raised line wrote to the stream");
    }

    // Q685: the six filters and the asset phase. Each test drives `save_iar`
    // and asserts the exact lines the pin logs and the exact counts the event
    // carries, because the recording and the completion line are the filters'
    // observables. The fixture replay covers the same ground through the pin's
    // recorded lines; these tests cover the combinations the fixture's cases do
    // not carry — all four flag pairs, the hundred-asset interval, the 9 MB
    // asset body — and the unit-level truth tables.

    /// A seeded asset row: its type code and bytes.
    fn asset_of(type_code: i8, data: &[u8]) -> AssetData {
        AssetData {
            type_code,
            data: data.to_vec(),
        }
    }

    /// The item member saved for `name`, matched on the name's `__` so one name
    /// that is a prefix of another does not find the wrong member.
    fn item_member<'a>(report: &'a IarSaveReport, name: &str) -> &'a IarSavedMember {
        let marker = format!("{name}__");
        report
            .members
            .iter()
            .find(|member| member.kind == MemberKind::Item && member.path.contains(&marker))
            .unwrap_or_else(|| panic!("the save wrote no item member for {name}"))
    }

    /// `SaveInvItem` 170–186: `--exclude` skips an item by its own name or by
    /// its hyphenated id. The skip line is verbose-only; the count is not —
    /// `CountFiltered++` at 182 moves for every excluded item, the completion
    /// line's "Skipped" figure reads it, and the rest of the tree saves as
    /// usual.
    #[test]
    fn the_exclude_filter_skips_by_name_and_by_id() {
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        for (name, seed) in [("Sword", 1u32), ("Note", 2), ("Outfit", 3)] {
            inventory.seed_item(item_of(
                name.to_owned(),
                seed,
                user.id,
                user.id,
                String::new(),
            ));
        }
        // The second entry is the second item's id in its hyphenated spelling,
        // which is what the pin's second `Contains` at 173 reads.
        let exclude = || vec!["Sword".to_owned(), slot_of(2).to_string()];
        let mut out = Vec::new();
        let report = save_iar(
            &mut out,
            &IarSaveOptions {
                exclude: exclude(),
                ..Default::default()
            },
            &user,
            "/",
            &mut inventory,
        )
        .unwrap_or_else(|error| panic!("the save failed with {error}"));
        assert_eq!(report.items, 1, "the save kept more than Outfit");
        assert_eq!(report.filtered, 2, "the event counted neither exclusion");
        let saved: Vec<&IarSavedMember> = report
            .members
            .iter()
            .filter(|member| member.kind == MemberKind::Item)
            .collect();
        assert_eq!(
            saved.len(),
            1,
            "the save wrote {} item members",
            saved.len()
        );
        assert!(
            saved[0].path.contains("Outfit__"),
            "the saved member is {}",
            saved[0].path
        );
        assert!(
            !report.notices.iter().any(|notice| notice
                .message
                .starts_with("[INVENTORY ARCHIVER]: Skipping inventory item")),
            "the port logged the skip line without --verbose"
        );
        // The verbose form logs the skip line beside the count, one per
        // exclusion, naming the item and the path the walk writes into.
        let mut out = Vec::new();
        let report = save_iar(
            &mut out,
            &IarSaveOptions {
                exclude: exclude(),
                verbose: true,
                ..Default::default()
            },
            &user,
            "/",
            &mut inventory,
        )
        .unwrap_or_else(|error| panic!("the save failed with {error}"));
        assert_eq!(report.filtered, 2);
        for name in ["Sword", "Note"] {
            let want = format!(
                "[INVENTORY ARCHIVER]: Skipping inventory item {name} {} at inventory/",
                match name {
                    "Sword" => slot_of(1),
                    _ => slot_of(2),
                }
            );
            assert!(
                report.notices.iter().any(|notice| notice.message == want),
                "the verbose run did not log {want}"
            );
        }
    }

    /// `Util.cs` 78–80's three bits, pinned against the reference's own text
    /// rather than against the names the port gives them. The fixture cannot
    /// witness a permutation: `perm-letters` and `perm-lower` seed items whose
    /// `CurrentPermissions` are 0, Copy alone and all three, so a `Transfer`
    /// constant holding `Modify`'s bit records the same members, the same
    /// counts and the same lines either way — the two letters the seed masks
    /// never distinguish are the two they leave ambiguous. The pin states each
    /// value twice, as a shift and as the hex its own comment carries on the
    /// same line, and both readings are asserted below.
    #[test]
    fn the_permission_bits_are_the_pins_literals() {
        // Util.cs 78: `Transfer = 1 << 13, // 0x02000`
        assert_eq!(PERMISSION_TRANSFER, 1 << 13);
        assert_eq!(PERMISSION_TRANSFER, 0x02000);
        // Util.cs 79: `Modify = 1 << 14, // 0x04000`
        assert_eq!(PERMISSION_MODIFY, 1 << 14);
        assert_eq!(PERMISSION_MODIFY, 0x04000);
        // Util.cs 80: `Copy = 1 << 15, // 0x08000`
        assert_eq!(PERMISSION_COPY, 1 << 15);
        assert_eq!(PERMISSION_COPY, 0x08000);
        // `Util.cs` 86's `All = 0x8e000` is the three bits beside Move's
        // `1 << 19` (82), which the filter never reads: the three below are
        // what `All` carries apart from that one.
        assert_eq!(
            PERMISSION_TRANSFER | PERMISSION_MODIFY | PERMISSION_COPY,
            0x8e000 & !(1 << 19)
        );
    }

    /// `CanUserArchiveObject` 331–342 over literal masks: each letter the filter
    /// names, tested against the bit `Util.cs` gives it and against each of the
    /// other two. The masks are written out here so the test reads the reference
    /// and not the port's constants — a constant holding another letter's bit
    /// reddens this even though the recorded archives cannot tell.
    #[test]
    fn each_perm_letter_reads_its_own_bit() {
        // Util.cs 78–80, as hex.
        const TRANSFER: u32 = 0x02000;
        const MODIFY: u32 = 0x04000;
        const COPY: u32 = 0x08000;
        // Each letter allows the bit it names.
        assert!(can_user_archive_object(Some("C"), COPY));
        assert!(can_user_archive_object(Some("T"), TRANSFER));
        assert!(can_user_archive_object(Some("M"), MODIFY));
        // And refuses each of the other two, one letter at a time.
        assert!(!can_user_archive_object(Some("C"), TRANSFER));
        assert!(!can_user_archive_object(Some("C"), MODIFY));
        assert!(!can_user_archive_object(Some("T"), COPY));
        assert!(!can_user_archive_object(Some("T"), MODIFY));
        assert!(!can_user_archive_object(Some("M"), COPY));
        assert!(!can_user_archive_object(Some("M"), TRANSFER));
        // The two shapes the fixture's cases seed, at the letters they use.
        assert!(can_user_archive_object(
            Some("CTM"),
            COPY | TRANSFER | MODIFY
        ));
        assert!(!can_user_archive_object(Some("CTM"), 0));
    }

    /// `CanUserArchiveObject` 324–345 and `Execute` 362–367: the unit truth
    /// table of the three letters over the three bits, and the integration fact
    /// that the line's value is uppercased once — a lowercase `--perm=ct`
    /// filters exactly as `--perm=CT` does. The "Insufficient permissions" line
    /// logs at Information whatever `--verbose` says, and each skip moves
    /// `CountFiltered`.
    #[test]
    fn the_permission_filter_reads_the_three_letters() {
        // The unit table.
        assert!(
            can_user_archive_object(None, 0),
            "no filter must allow everything"
        );
        assert!(
            can_user_archive_object(Some(""), 0),
            "an empty filter names no letter"
        );
        assert!(
            can_user_archive_object(Some("ZZZ"), 0),
            "letters the filter does not name must not filter"
        );
        assert!(!can_user_archive_object(Some("C"), 0));
        assert!(can_user_archive_object(Some("C"), PERMISSION_COPY));
        assert!(!can_user_archive_object(Some("CT"), PERMISSION_COPY));
        assert!(can_user_archive_object(
            Some("CT"),
            PERMISSION_COPY | PERMISSION_TRANSFER
        ));
        assert!(!can_user_archive_object(
            Some("CTM"),
            PERMISSION_COPY | PERMISSION_TRANSFER
        ));
        assert!(can_user_archive_object(
            Some("CTM"),
            PERMISSION_COPY | PERMISSION_TRANSFER | PERMISSION_MODIFY
        ));
        assert!(
            !can_user_archive_object(Some("CC"), 0),
            "a repeated letter filters as once, and 0 has no bits"
        );
        // The integration: lowercase in, the same filter out.
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        let mut bare = item_of("Bare".to_owned(), 1, user.id, user.id, String::new());
        bare.current_permissions = 0;
        let bare_id = bare.id;
        let mut full = item_of("Full".to_owned(), 2, user.id, user.id, String::new());
        full.current_permissions = PERMISSION_COPY | PERMISSION_TRANSFER | PERMISSION_MODIFY;
        inventory.seed_item(bare);
        inventory.seed_item(full);
        let mut out = Vec::new();
        let report = save_iar(
            &mut out,
            &IarSaveOptions {
                check_permissions: Some(Some("ct".to_owned())),
                ..Default::default()
            },
            &user,
            "/",
            &mut inventory,
        )
        .unwrap_or_else(|error| panic!("the save failed with {error}"));
        assert_eq!(report.items, 1, "the filtered save kept the wrong items");
        assert_eq!(report.filtered, 1);
        assert!(
            report.notices.iter().any(|notice| notice.message
                == format!(
                    "[INVENTORY ARCHIVER]: Insufficient permissions, skipping inventory item Bare {bare_id} at inventory/"
                )),
            "the port did not log the pin's permissions line"
        );
        assert!(
            !report
                .members
                .iter()
                .any(|member| member.path.contains("Bare__")),
            "the filtered item still became a member"
        );
    }

    /// `Execute` 366 on a bare `--perm-`: the delegate stored null, the key
    /// stayed in, and `temp.ToString()` throws before the try block at 369. The
    /// port answers the same failure as a structured error — the text the pin's
    /// `NullReferenceException` carries — and writes nothing: no member and not
    /// a stream byte, because the throw precedes the control file.
    #[test]
    fn a_bare_perm_flag_is_the_null_reference() {
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        inventory.seed_item(item_of(
            "Sword".to_owned(),
            1,
            user.id,
            user.id,
            String::new(),
        ));
        let mut out = Vec::new();
        let error = save_iar(
            &mut out,
            &IarSaveOptions {
                check_permissions: Some(None),
                ..Default::default()
            },
            &user,
            "/",
            &mut inventory,
        )
        .expect_err("the bare --perm- flag saved an archive");
        assert!(
            matches!(error, IarSaveError::NullPermissionFilter),
            "the save failed with something else: {error}"
        );
        assert_eq!(
            error.to_string(),
            NULL_REFERENCE,
            "the error text differs from the pin's exception"
        );
        assert!(
            out.is_empty(),
            "the failed save wrote {} stream bytes",
            out.len()
        );
    }

    /// `Serialize` 280–281: `--creators` with the item's own non-empty
    /// `CreatorData` writes that text and nothing else — no `CreatorID`, and the
    /// `--home` tail does not run even with `--home` on the same line. An item
    /// whose `CreatorData` is empty falls through to the home branch, as 280's
    /// `!string.IsNullOrEmpty` sends it.
    #[test]
    fn the_creators_branch_writes_the_items_own_data_ahead_of_home() {
        let user = test_user();
        let creator = Uuid::from_u128(0x6372_1a5e);
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        inventory.seed_account(IarUser {
            id: creator,
            first: "Percy".to_string(),
            last: "Shelley".to_string(),
        });
        let mut with_data = item_of("With".to_owned(), 1, user.id, user.id, String::new());
        with_data.creator_id = Some(creator.to_string());
        with_data.creator_data = "grid.test/abc;Percy Shelley".to_string();
        let mut without = item_of("Without".to_owned(), 2, user.id, user.id, String::new());
        without.creator_id = Some(creator.to_string());
        inventory.seed_item(with_data);
        inventory.seed_item(without);
        let mut out = Vec::new();
        let report = save_iar(
            &mut out,
            &IarSaveOptions {
                creators: true,
                home: Some(Some("https://example.test".to_string())),
                ..Default::default()
            },
            &user,
            "/",
            &mut inventory,
        )
        .unwrap_or_else(|error| panic!("the save failed with {error}"));
        let with_body = String::from_utf8_lossy(&item_member(&report, "With").body).into_owned();
        assert!(
            with_body.contains("<CreatorData>grid.test/abc;Percy Shelley</CreatorData>"),
            "the creators branch did not write the item's own data: {with_body}"
        );
        assert!(
            !with_body.contains("<CreatorID>"),
            "the creators branch wrote a CreatorID: {with_body}"
        );
        assert!(
            !with_body.contains("example.test"),
            "the home tail ran beside the creators branch: {with_body}"
        );
        // The empty-data item falls through to the home branch.
        let without_body =
            String::from_utf8_lossy(&item_member(&report, "Without").body).into_owned();
        assert!(
            without_body.contains(&format!(
                "<CreatorData>https://example.test/{creator};Percy Shelley</CreatorData>"
            )),
            "the fall-through did not reach the home branch: {without_body}"
        );
        assert!(
            without_body.contains(&format!("<CreatorID>{creator}</CreatorID>")),
            "the home branch lost its CreatorID: {without_body}"
        );
        // And with `--creators` alone, the empty-data item carries neither
        // element while the full one still carries its own.
        let mut out = Vec::new();
        let report = save_iar(
            &mut out,
            &IarSaveOptions {
                creators: true,
                ..Default::default()
            },
            &user,
            "/",
            &mut inventory,
        )
        .unwrap_or_else(|error| panic!("the save failed with {error}"));
        let without_body =
            String::from_utf8_lossy(&item_member(&report, "Without").body).into_owned();
        assert!(
            !without_body.contains("CreatorData") && !without_body.contains("CreatorID"),
            "the plain creators run wrote the home branch for an empty item: {without_body}"
        );
        let with_body = String::from_utf8_lossy(&item_member(&report, "With").body).into_owned();
        assert!(
            with_body.contains("<CreatorData>grid.test/abc;Percy Shelley</CreatorData>"),
            "the plain creators run lost the item's own data: {with_body}"
        );
    }

    /// `SaveInvItem` 209–224: with `--skipbadassets`, an item whose asset is
    /// missing or has no data logs an error line and skips — no member, no
    /// count, and the gather never sees its asset id. The two link types sit
    /// outside the block entirely: their assets are neither gathered nor
    /// skipped, whatever the flag says.
    #[test]
    fn the_skipbadassets_filter_skips_missing_and_empty_assets() {
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        // Missing: the asset id is seeded nowhere.
        inventory.seed_item(item_of(
            "Missing".to_owned(),
            1,
            user.id,
            user.id,
            String::new(),
        ));
        // Empty: seeded with no bytes.
        inventory.seed_asset(slot_of(2), asset_of(1, b""));
        inventory.seed_item(item_of(
            "Empty".to_owned(),
            2,
            user.id,
            user.id,
            String::new(),
        ));
        // Good: seeded with bytes, type Texture.
        inventory.seed_asset(slot_of(3), asset_of(0, b"jpeg-bytes"));
        inventory.seed_item(item_of(
            "Good".to_owned(),
            3,
            user.id,
            user.id,
            String::new(),
        ));
        // The two link types, both with missing assets.
        let mut link = item_of("LinkItem".to_owned(), 4, user.id, user.id, String::new());
        link.asset_type = ASSET_TYPE_LINK;
        let mut link_folder = item_of(
            "LinkFolderItem".to_owned(),
            5,
            user.id,
            user.id,
            String::new(),
        );
        link_folder.asset_type = ASSET_TYPE_LINK_FOLDER;
        inventory.seed_item(link);
        inventory.seed_item(link_folder);
        let mut out = Vec::new();
        let report = save_iar(
            &mut out,
            &IarSaveOptions {
                skip_bad_assets: true,
                ..Default::default()
            },
            &user,
            "/",
            &mut inventory,
        )
        .unwrap_or_else(|error| panic!("the save failed with {error}"));
        assert_eq!(report.items, 3, "the save kept the wrong items");
        assert_eq!(
            report.filtered, 0,
            "the bad-asset skips moved CountFiltered"
        );
        for name in ["Missing__", "Empty__"] {
            assert!(
                !report
                    .members
                    .iter()
                    .any(|member| member.path.contains(name)),
                "the {name} item became a member"
            );
        }
        // The error lines, 214 and 220: the asset id, the item name, the item
        // id and the two type fields. `item_of` gives an item its own slot for
        // both ids, and the blank type is `Texture`.
        let want = format!(
            "[INVENTORY ARCHIVER] missing asset {} on item Missing ({}) type 0(Texture)",
            slot_of(1),
            slot_of(1)
        );
        assert!(
            report.notices.iter().any(|notice| notice.message == want),
            "the missing-asset line differs; the port logged {:?}",
            report
                .notices
                .iter()
                .map(|n| &n.message)
                .collect::<Vec<_>>()
        );
        let want = format!(
            "[INVENTORY ARCHIVER] empty asset {} on item Empty ({}) type 0(Texture)",
            slot_of(2),
            slot_of(2)
        );
        assert!(
            report.notices.iter().any(|notice| notice.message == want),
            "the empty-asset line differs"
        );
        // The good item's asset is the one member, and the summaries and the
        // closing line count exactly the gather that ran.
        let assets: Vec<&IarSavedMember> = report
            .members
            .iter()
            .filter(|member| member.kind == MemberKind::Asset)
            .collect();
        assert_eq!(
            assets.len(),
            1,
            "the save wrote asset members: {}",
            assets.len()
        );
        assert_eq!(assets[0].path, format!("assets/{}_texture.jp2", slot_of(3)));
        assert!(report.notices.iter().any(|notice| notice.message
            == "[INVENTORY ARCHIVER]: The items to save reference 1 possible assets"));
        assert!(
            !report
                .notices
                .iter()
                .any(|notice| notice.message.contains("of these have problems")),
            "the gather failed an id it should not have"
        );
        assert!(
            report
                .notices
                .iter()
                .any(|notice| notice.message == "[ARCHIVER]: Successfully added all 1 assets")
        );
    }

    /// `SaveInvItem` 233–253, the error half: an item whose asset the gather
    /// failed logs the warning with the item's id, name, type name and the
    /// folder path cut at the first `__`, and the item is still saved — the
    /// warning is the gather's record, not a filter. The pin's double space in
    /// "to  missing" is the pin's.
    #[test]
    fn the_gather_warning_names_the_item_and_the_cut_folder_path() {
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        inventory.seed_folder(child_of("Loot".to_owned(), 2, user.id, user.id));
        inventory.seed_item(item_of(
            "Sword".to_owned(),
            3,
            slot_of(2),
            user.id,
            String::new(),
        ));
        let mut out = Vec::new();
        let report = save_iar(
            &mut out,
            &IarSaveOptions::default(),
            &user,
            "/",
            &mut inventory,
        )
        .unwrap_or_else(|error| panic!("the save failed with {error}"));
        let want = format!(
            "[INVENTORY ARCHIVER Warning]: item {} 'Sword', type Texture, in 'inventory/Loot', contains 1 references to  missing or damaged assets",
            slot_of(3)
        );
        assert!(
            report.notices.iter().any(|notice| notice.message == want),
            "the warning line differs; the port logged {:?}",
            report
                .notices
                .iter()
                .map(|n| &n.message)
                .collect::<Vec<_>>()
        );
        // The item is saved beside its warning, and the summaries count the
        // failure. The gathered list is empty, so the fetch's lines never run.
        assert_eq!(report.items, 1);
        assert!(report.notices.iter().any(|notice| notice.message
            == "[INVENTORY ARCHIVER]: The items to save reference 1 possible assets"));
        assert!(report.notices.iter().any(|notice| notice.message
            == "[INVENTORY ARCHIVER]: 1 of these have problems or are not assets and will be ignored"));
        assert!(
            !report
                .notices
                .iter()
                .any(|notice| notice.message.starts_with("[ARCHIVER]")),
            "the fetch logged with nothing gathered"
        );
    }

    /// `AssetsArchiver.WriteData` 125–134 and `AssetsRequest.Execute` 163–168:
    /// each asset member is named by the type the gather recorded — the
    /// extension `ASSET_TYPE_TO_EXTENSION` names for it — and the two shapes the
    /// table does not cover log beside it: a gathered `Unknown` is rewritten,
    /// the line naming the key and `Unknown`, and any type the table does not
    /// name is written without an extension beside the "Unrecognized asset
    /// type" error, decimal and all.
    #[test]
    fn the_asset_members_are_named_by_the_gathered_type() {
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        // (item seed, asset type, member suffix)
        let rows: [(u32, i8, &str); 5] = [
            (1, 0, "_texture.jp2"),
            (2, 1, "_sound.ogg"),
            (3, 2, "_callingcard.txt"),
            (4, -1, ""),
            (5, 30, ""),
        ];
        for (seed, asset_type, _) in rows {
            inventory.seed_asset(slot_of(seed), asset_of(asset_type, b"asset-bytes"));
            let mut item = item_of(
                format!("item-{seed}"),
                seed,
                user.id,
                user.id,
                String::new(),
            );
            item.asset_type = i32::from(asset_type);
            inventory.seed_item(item);
        }
        let mut out = Vec::new();
        let report = save_iar(
            &mut out,
            &IarSaveOptions::default(),
            &user,
            "/",
            &mut inventory,
        )
        .unwrap_or_else(|error| panic!("the save failed with {error}"));
        for (seed, _, suffix) in rows {
            let path = format!("assets/{}{}", slot_of(seed), suffix);
            assert!(
                report
                    .members
                    .iter()
                    .any(|member| member.kind == MemberKind::Asset && member.path == path),
                "the save wrote no {path} member"
            );
        }
        assert!(report.notices.iter().any(|notice| notice.message
            == format!(
                "[ARCHIVER]: Rewriting broken asset type for {} to Unknown",
                slot_of(4)
            )));
        assert!(report.notices.iter().any(|notice| notice.message
            == format!(
                "[ARCHIVER]: Unrecognized asset type -1 with uuid {}. This asset will be saved but may not load",
                slot_of(4)
            )));
        assert!(report.notices.iter().any(|notice| notice.message
            == format!(
                "[ARCHIVER]: Unrecognized asset type 30 with uuid {}. This asset will be saved but may not load",
                slot_of(5)
            )));
        assert_eq!(report.items, 5);
        assert!(
            report
                .notices
                .iter()
                .any(|notice| notice.message == "[ARCHIVER]: Successfully added all 5 assets")
        );
    }

    /// The 204 cast at the gate, out of range: the pin's enum is sbyte-underlying
    /// (`OpenMetaverse.AssetType` in `OpenMetaverse.Types` 1.2.0.0, measured on
    /// the assembly the oracle builds the pin against), so `(AssetType)280`
    /// stores 24 and is the enum's `Link`, and 255 stores -1, the enum's
    /// `Unknown`. The port's `as i8` truncation answers the same byte, so an
    /// item whose `AssetType` is 280 is kept out of the asset block exactly as
    /// a 24 item is — its seeded asset is never gathered — and 255 enters the
    /// block and gathers. Both members carry the raw int, as the pin's
    /// serializer does.
    #[test]
    fn the_out_of_range_asset_type_follows_the_pins_wrapped_cast() {
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        // 280: the truncated byte is the enum's Link (24), so the asset block
        // is skipped and the seeded asset is never gathered.
        let mut wrap_link = item_of("wrap-280".to_owned(), 1, user.id, user.id, String::new());
        wrap_link.asset_type = 280;
        inventory.seed_asset(slot_of(1), asset_of(0, b"asset-bytes"));
        inventory.seed_item(wrap_link);
        // 255: the truncated byte re-signed is -1, the enum's Unknown, so the
        // block runs and the gather writes the seeded asset.
        let mut wrap_unknown = item_of("wrap-255".to_owned(), 2, user.id, user.id, String::new());
        wrap_unknown.asset_type = 255;
        inventory.seed_asset(slot_of(2), asset_of(0, b"asset-bytes"));
        inventory.seed_item(wrap_unknown);
        let (result, _out) = save_root(&user, &mut inventory);
        let report = result.unwrap_or_else(|error| panic!("the save failed with {error}"));
        assert_eq!(report.items, 2, "the save kept the wrong items");
        // The 280 item's asset was never gathered: no `assets/` member for it.
        assert!(
            !report
                .members
                .iter()
                .any(|member| member.kind == MemberKind::Asset
                    && member.path.starts_with(&format!("assets/{}", slot_of(1)))),
            "the wrapped-Link item's asset was gathered"
        );
        // The 255 item's asset was: gathered, fetched and named by the type the
        // gather recorded — Texture, the seeded asset's own.
        assert!(
            report
                .members
                .iter()
                .any(|member| member.kind == MemberKind::Asset
                    && member.path == format!("assets/{}_texture.jp2", slot_of(2))),
            "the wrapped-Unknown item's asset became no member"
        );
        // The members carry the raw int, as `UserInventoryItemSerializer`
        // answers it: the port truncates at the gate and in the warning names,
        // not in the body.
        assert!(
            String::from_utf8_lossy(&item_member(&report, "wrap-280").body)
                .contains("<AssetType>280</AssetType>"),
            "the 280 item's member does not carry the raw type"
        );
        assert!(
            String::from_utf8_lossy(&item_member(&report, "wrap-255").body)
                .contains("<AssetType>255</AssetType>"),
            "the 255 item's member does not carry the raw type"
        );
    }

    /// The warning's possible half (246–252) and `AssetsRequest`'s
    /// `previousErrorsCount` (479, 186): an `LSLText` asset whose data embeds a
    /// missing id queues it uncertain, and its failure counts as a possible
    /// non-asset rather than an error — the item logs the "may be to missing or
    /// damaged assets or not a problem" line alone, the summaries count it, and
    /// the closing line's total reads the gather's failed count even though the
    /// fetch itself found nothing missing.
    #[test]
    fn the_gathers_failed_count_reaches_the_closing_line() {
        let user = test_user();
        let missing = Uuid::from_u128(0x0000_0000_0000_9999);
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        // The embedded-UUID shape the gatherer's scan reads: the 36-unit window
        // at index 8, whose own first hyphen sits at index 16.
        let mut data = vec![b'x'; 60];
        data[8..44].copy_from_slice(missing.to_string().as_bytes());
        inventory.seed_asset(slot_of(1), asset_of(10, &data));
        let mut item = item_of("Note".to_owned(), 1, user.id, user.id, String::new());
        item.asset_type = 10;
        inventory.seed_item(item);
        let mut out = Vec::new();
        let report = save_iar(
            &mut out,
            &IarSaveOptions::default(),
            &user,
            "/",
            &mut inventory,
        )
        .unwrap_or_else(|error| panic!("the save failed with {error}"));
        // The item's own asset gathered; the embedded id failed uncertain.
        let want = format!(
            "[INVENTORY ARCHIVER Warning]: item {} 'Note', type LSLText, in 'inventory/', contains 1 references that may be to missing or damaged assets or not a problem",
            slot_of(1)
        );
        assert!(
            report.notices.iter().any(|notice| notice.message == want),
            "the possible-warning line differs; the port logged {:?}",
            report
                .notices
                .iter()
                .map(|n| &n.message)
                .collect::<Vec<_>>()
        );
        assert!(
            !report
                .notices
                .iter()
                .any(|notice| notice.message.contains("references to  missing")),
            "the uncertain failure counted as an error, not a possible"
        );
        assert!(report.notices.iter().any(|notice| notice.message
            == "[INVENTORY ARCHIVER]: The items to save reference 2 possible assets"));
        assert!(report.notices.iter().any(|notice| notice.message
            == "[INVENTORY ARCHIVER]: 1 of these have problems or are not assets and will be ignored"));
        assert!(report.notices.iter().any(|notice| notice.message
            == "[ARCHIVER]: Successfully added 1 assets (1 of total possible assets requested were not found, were damaged or were not assets)"));
    }

    /// `AssetsArchiver` 136–139: the progress line every 100 written assets —
    /// once at 100, and never at any other count.
    #[test]
    fn the_progress_line_fires_every_hundred_assets() {
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        for seed in 1..=100u32 {
            inventory.seed_asset(slot_of(seed), asset_of(0, b"t"));
            inventory.seed_item(item_of(
                format!("item-{seed}"),
                seed,
                user.id,
                user.id,
                String::new(),
            ));
        }
        let mut out = Vec::new();
        let report = save_iar(
            &mut out,
            &IarSaveOptions::default(),
            &user,
            "/",
            &mut inventory,
        )
        .unwrap_or_else(|error| panic!("the save failed with {error}"));
        let progress = report
            .notices
            .iter()
            .filter(|notice| notice.message.starts_with("[ARCHIVER]: Added "))
            .count();
        assert_eq!(progress, 1, "the progress line fired {progress} times");
        assert!(
            report
                .notices
                .iter()
                .any(|notice| notice.message == "[ARCHIVER]: Added 100 assets to archive")
        );
        assert!(
            report
                .notices
                .iter()
                .any(|notice| notice.message == "[ARCHIVER]: Successfully added all 100 assets")
        );
    }

    /// 206–207's gate without `--skipbadassets`: a Link and a LinkFolder item
    /// write their members, and their asset ids are never queued — the gather
    /// stays empty, the summary says so, and the fetch's lines never run.
    #[test]
    fn the_link_types_are_neither_gathered_nor_skipped() {
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        let mut link = item_of("LinkItem".to_owned(), 4, user.id, user.id, String::new());
        link.asset_type = ASSET_TYPE_LINK;
        let mut link_folder = item_of(
            "LinkFolderItem".to_owned(),
            5,
            user.id,
            user.id,
            String::new(),
        );
        link_folder.asset_type = ASSET_TYPE_LINK_FOLDER;
        inventory.seed_item(link);
        inventory.seed_item(link_folder);
        let mut out = Vec::new();
        let report = save_iar(
            &mut out,
            &IarSaveOptions::default(),
            &user,
            "/",
            &mut inventory,
        )
        .unwrap_or_else(|error| panic!("the save failed with {error}"));
        assert_eq!(report.items, 2);
        assert!(
            !report
                .members
                .iter()
                .any(|member| member.kind == MemberKind::Asset),
            "a link type gathered an asset"
        );
        assert!(report.notices.iter().any(|notice| notice.message
            == "[INVENTORY ARCHIVER]: The items to save reference 0 possible assets"));
        assert!(
            !report
                .notices
                .iter()
                .any(|notice| notice.message.starts_with("[ARCHIVER]")),
            "the fetch ran with nothing gathered"
        );
    }

    /// `SaveInvFolder` 278–291: `--excludefolders` skips a folder by its own
    /// name or its id, before the verbose "Saving folder" line and before any
    /// count — and the start folder goes through the same check, because the
    /// pin's `Execute` 452 calls `SaveInvFolder` on the target itself. A folder
    /// exclusion never moves `CountFiltered`.
    #[test]
    fn the_folder_exclude_skips_by_name_and_id_and_counts_nothing() {
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        inventory.seed_folder(child_of("Loot".to_owned(), 2, user.id, user.id));
        inventory.seed_folder(child_of("My Outfits".to_owned(), 3, user.id, user.id));
        inventory.seed_item(item_of(
            "Sword".to_owned(),
            4,
            slot_of(2),
            user.id,
            String::new(),
        ));
        inventory.seed_item(item_of(
            "Outfit".to_owned(),
            5,
            slot_of(3),
            user.id,
            String::new(),
        ));
        inventory.seed_item(item_of(
            "Note".to_owned(),
            6,
            user.id,
            user.id,
            String::new(),
        ));
        let options = IarSaveOptions {
            exclude_folders: vec!["Loot".to_owned(), slot_of(3).to_string()],
            verbose: true,
            ..Default::default()
        };
        let mut out = Vec::new();
        let report = save_iar(&mut out, &options, &user, "/", &mut inventory)
            .unwrap_or_else(|error| panic!("the save failed with {error}"));
        // Only the root's own item survives.
        assert_eq!(report.items, 1);
        assert_eq!(report.filtered, 0, "a folder exclusion moved CountFiltered");
        assert!(
            report
                .notices
                .iter()
                .any(|notice| notice.message == "[INVENTORY ARCHIVER]: Saving folder My Inventory")
        );
        assert!(
            report.notices.iter().any(|notice| notice.message
                == "[INVENTORY ARCHIVER]: Skipping folder Loot at inventory/")
        );
        assert!(report.notices.iter().any(|notice| notice.message
            == "[INVENTORY ARCHIVER]: Skipping folder My Outfits at inventory/"));
        assert!(
            !report
                .notices
                .iter()
                .any(|notice| notice.message == "[INVENTORY ARCHIVER]: Saving folder Loot"),
            "the excluded folder was opened"
        );
        assert!(
            !report.members.iter().any(
                |member| member.path.contains("Loot__") || member.path.contains("My Outfits__")
            ),
            "the excluded folder became members"
        );
        // The start folder itself: excluding its name saves the control file
        // and nothing else, and the skip line names the path the pin passes.
        let root_excluded = IarSaveOptions {
            exclude_folders: vec!["My Inventory".to_owned()],
            verbose: true,
            ..Default::default()
        };
        let mut out = Vec::new();
        let report = save_iar(&mut out, &root_excluded, &user, "/", &mut inventory)
            .unwrap_or_else(|error| panic!("the save failed with {error}"));
        assert_eq!(
            report.members.len(),
            1,
            "the excluded start folder wrote more than the control file"
        );
        assert_eq!(report.members[0].kind, MemberKind::Control);
        assert_eq!(report.items, 0);
        assert_eq!(report.filtered, 0);
        assert!(report.notices.iter().any(|notice| notice.message
            == "[INVENTORY ARCHIVER]: Skipping folder My Inventory at inventory/"));
    }

    /// The control cap's other half: `iar.save-control-bytes` bounds the XML
    /// text the serializer builds, and an asset body walks past it straight into
    /// `write_member`'s four bounds. A 9 MB asset — past the 8 MiB the item-body
    /// cap above refuses at — saves, and the member carries all of it.
    #[test]
    fn the_asset_body_is_not_charged_against_the_control_cap() {
        let user = test_user();
        let mut inventory = MemoryInventory::new();
        inventory.seed_folder(root_of(&user));
        let fat = vec![b'a'; 9_000_000];
        inventory.seed_asset(slot_of(1), asset_of(0, &fat));
        inventory.seed_item(item_of(
            "Fat".to_owned(),
            1,
            user.id,
            user.id,
            String::new(),
        ));
        let mut out = Vec::new();
        let report = save_iar(
            &mut out,
            &IarSaveOptions::default(),
            &user,
            "/",
            &mut inventory,
        )
        .unwrap_or_else(|error| panic!("the save failed with {error}"));
        let assets: Vec<&IarSavedMember> = report
            .members
            .iter()
            .filter(|member| member.kind == MemberKind::Asset)
            .collect();
        assert_eq!(assets.len(), 1);
        assert_eq!(
            assets[0].body.len(),
            9_000_000,
            "the asset member lost bytes"
        );
        assert_eq!(assets[0].path, format!("assets/{}_texture.jp2", slot_of(1)));
        assert!(
            report
                .members
                .iter()
                .any(|member| member.kind == MemberKind::Item),
            "the item member is missing"
        );
    }

    /// `(AssetType)value.ToString()`, the 204 cast and the 244 and 251 logs: the
    /// enum's names where the truncated code is defined, the decimal of the
    /// truncated `sbyte` where it is not — so 280 is `Link` and 256 is
    /// `Texture`, exactly as the pin's unchecked cast answers, and 255 is
    /// `Unknown` because the truncated code is defined.
    #[test]
    fn the_asset_type_names_follow_the_truncated_code() {
        assert_eq!(asset_type_to_string(0), "Texture");
        assert_eq!(asset_type_to_string(1), "Sound");
        assert_eq!(asset_type_to_string(2), "CallingCard");
        assert_eq!(asset_type_to_string(3), "Landmark");
        assert_eq!(asset_type_to_string(5), "Clothing");
        assert_eq!(asset_type_to_string(6), "Object");
        assert_eq!(asset_type_to_string(7), "Notecard");
        assert_eq!(asset_type_to_string(8), "Folder");
        assert_eq!(asset_type_to_string(10), "LSLText");
        assert_eq!(asset_type_to_string(11), "LSLBytecode");
        assert_eq!(asset_type_to_string(12), "TextureTGA");
        assert_eq!(asset_type_to_string(13), "Bodypart");
        assert_eq!(asset_type_to_string(17), "SoundWAV");
        assert_eq!(asset_type_to_string(18), "ImageTGA");
        assert_eq!(asset_type_to_string(19), "ImageJPEG");
        assert_eq!(asset_type_to_string(20), "Animation");
        assert_eq!(asset_type_to_string(21), "Gesture");
        assert_eq!(asset_type_to_string(22), "Simstate");
        assert_eq!(asset_type_to_string(24), "Link");
        assert_eq!(asset_type_to_string(25), "LinkFolder");
        assert_eq!(asset_type_to_string(26), "MarketplaceFolder");
        assert_eq!(asset_type_to_string(49), "Mesh");
        assert_eq!(asset_type_to_string(56), "Settings");
        assert_eq!(asset_type_to_string(57), "Material");
        assert_eq!(asset_type_to_string(58), "GLTF");
        assert_eq!(asset_type_to_string(59), "GLTF_bin");
        assert_eq!(asset_type_to_string(-2), "OSMaterial");
        assert_eq!(asset_type_to_string(-1), "Unknown");
        // The unchecked cast at 204: the int's low byte, re-signed.
        assert_eq!(asset_type_to_string(280), "Link");
        assert_eq!(asset_type_to_string(256), "Texture");
        assert_eq!(asset_type_to_string(255), "Unknown");
        assert_eq!(asset_type_to_string(-258), "OSMaterial");
        // An undefined code prints as the decimal of the truncated byte.
        assert_eq!(asset_type_to_string(4), "4");
        assert_eq!(asset_type_to_string(30), "30");
        assert_eq!(asset_type_to_string(-3), "-3");
    }
}
