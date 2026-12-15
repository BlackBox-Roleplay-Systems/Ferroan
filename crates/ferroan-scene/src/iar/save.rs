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
//      CreateArchiveFolderName 533-536 and 558-565,
//      CreateArchiveItemName 547-550 and 573-580,
//      CreateControlFile 587-623, SaveUsers 502-522 and its commented call
//      463-464, the save-stream constructor 105-117)
//   Source/OpenSim.Region.CoreModules/Avatar/Inventory/Archiver/InventoryArchiverModule.cs
//     (HandleSaveInvConsoleCommand 433-493, ArchiveInventory 244-286,
//      SaveInvConsoleCommandCompleted 495-521, DEFAULT_INV_BACKUP_FILENAME 59)
//   Source/OpenSim.Framework.Serialization/External/UserInventoryItemSerializer.cs
//     (Serialize 217-302)
//   Source/OpenSim.Framework.Serialization/TarArchiveWriter.cs (WriteDir 56-63,
//     WriteFile 70-97)
//   Source/OpenSim.Framework.Serialization/ArchiveConstants.cs
//     (CONTROL_FILE_PATH 40, INVENTORY_PATH 50, USERS_PATH 80,
//      INVENTORY_NODE_NAME_COMPONENT_SEPARATOR 90)
//   Source/OpenSim.Framework.Serialization/External/OspResolver.cs (MakeOspa 59-95)
//   Source/OpenSim.Framework.Serialization/External/ExternalRepresentationUtils.cs
//     (CalcCreatorData 391-394)
//   Source/OpenSim.Framework/InventoryItemBase.cs (CreatorIdAsUuid 95-108)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `save iar`: the inventory archive write of Q684 (row P5.68).
//!
//! [`save_iar_command`] runs the whole console command — the usage line, the
//! `-home` warning, the user lookup and password check, [`save_iar`] and the
//! saved event's log lines. [`save_iar`] is `InventoryArchiveWriteRequest.Execute`
//! alone: it resolves the inventory path the way `Execute` 371–432 does, writes
//! `archive.xml` first so a loader finds it as soon as it can, walks the folder
//! tree writing one directory member per folder and one XML member per item, and
//! closes the stream. [`save_iar_to_file`] wraps a file in the gzip container the
//! pin's file constructor wraps it in.
//!
//! The version depends on one option: `--home` writes 1.2 and its absence 0.3
//! (`CreateControlFile` 587–600). `SaveAssets` is set in two steps at 352–359 —
//! `--noassets` clears it, `--skipbadassets` sets it back — so `assets_included`
//! and the "Not saving" branch follow `skip_bad_assets || !no_assets`, not
//! `no_assets` alone; the `assets/` members the gatherer would write are P5.68a's,
//! and this row writes none either way. `SaveUsers` stays commented out at
//! 463–464, so the archive carries no `userprofiles/` member and [`IarSaveReport`]
//! never lists one.
//!
//! The option table is the handler's whole table, as the OAR save's is
//! (`crates/ferroan-scene/src/oar/save_console.rs`): `parse_save_iar` fills every
//! key the delegates fill and this row's writer reads `home`, `no_assets`,
//! `skip_bad_assets` and `verbose`. `skip_bad_assets` is read only to combine into
//! `SaveAssets` at 352–359, for `assets_included` and the "Not saving" branch;
//! `creators`, `exclude`, `exclude_folders` and `check_permissions` arrive parsed
//! and unread, and P5.68a (Q685) reads them, with the `--exclude` and
//! `--excludefolders` skips at 170–186 and 278–291, the permission filter at
//! 324–345, `--skipbadassets`'s gatherer half and `--creators` in the item body,
//! and the gatherer's members. The assignment is the rows' own, not this
//! comment's: P5.68a's row names `--creators` among the six options its row
//! reproduces, and `Serialize` 280–281's `creators` branch — the item's own
//! `CreatorData` when the key is present, ahead of the `--home` tail this row
//! writes — belongs to that option's family. `m_userUuids` (202) is not carried
//! either: its only reader is the commented-out `SaveUsers`.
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
//! none of them. Two of the six cannot fire, because the walk caps and the
//! control-file cap bound the product before they are reached; the constant's
//! comment says so.
//!
//! The asset gatherer's three log lines are not this row's: `SaveInvItem`
//! 233–253 logs one per item whose asset could not be fetched and `Execute`
//! 468–477 logs the two summaries over the walk, and reproducing them needs the
//! `AssetType` names, the gatherer's 167-entry `ToSkip` table
//! (`UuidGatherer.cs` 53–222) and an asset service to fail against. P5.68a (Q685)
//! owns all three, as the row's "Filters and assets are P5.68a" says, and
//! `save_replay.rs` names them as the one family this port does not write while
//! requiring the count each recorded case's members imply.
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
    CONTROL_FILE_PATH, INVENTORY_PATH, IarAccounts, IarFolder, IarItem, IarSaveInventory, IarUser,
    Notice, get_user_info,
};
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
/// `docs/LIMITS.md`. Two of the six cannot fire, and `docs/found/
/// Q684.md` records them as belt-and-braces rather than load-bearing: the walk
/// caps the folders and the items at 65,536 each, so the member count stops at
/// 131,073 against `MAX_SAVE_MEMBERS`, and every body this file builds is charged
/// against `MAX_SAVE_CONTROL_BYTES` before `write_member` sees it, so no member
/// body reaches `MAX_SAVE_MEMBER_BYTES`. They keep the family's figures rather
/// than the reachable ones.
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
/// 65,536 items at the 8 MiB control cap would retain in their bodies alone.
const MAX_SAVE_RETAINED_BYTES: u64 = 128 * 1024 * 1024;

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
}

/// The `OnInventoryArchiveSaved` event the console-level module fires.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveOutcome {
    pub succeeded: bool,
    /// `CountItems`, or 0 on the failed event.
    pub save_count: i32,
    /// `CountFiltered`, or 0 on the failed event. Nothing this row writes is
    /// filtered, so this stays 0 until P5.68a adds the filters.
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
            Self::NullRootFolder => write!(f, "{NULL_REFERENCE}"),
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
/// caller's, as it is the pin's (`InventoryArchiveWriteRequest` 105–117 wraps the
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
    // alone. The gatherer the `SkipBadAssets` half steers is P5.68a's; this row
    // writes no assets either way.
    let save_assets = options.skip_bad_assets || !options.no_assets;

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
        notices,
        written: Vec::new(),
        folders: 0,
        items: 0,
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

    // 466–490: the assets. P5.68a (Q685) owns the gatherer, the `assets/`
    // members and the three lines this block logs — the per-item
    // `[INVENTORY ARCHIVER Warning]` from `SaveInvItem` 233–253 and the two
    // `Debug` summaries here. The fixture records all three for every case that
    // saves an item with assets on, and `crates/ferroan-scene/src/iar/
    // save_replay.rs` names them as the one family this row does not reproduce;
    // reproducing them needs the `AssetType` names, the gatherer's skip table and
    // an asset service, none of which this row has. The only line the branch
    // leaves is the `SaveAssets`-false one, which 352–359 makes `--noassets`
    // without `--skipbadassets`.
    if !save_assets {
        writer.notices.push(Notice::debug(
            "[INVENTORY ARCHIVER]: Not saving assets since --noassets was specified",
        ));
    }

    writer.tar.close()?;
    let Writer {
        notices,
        written,
        items,
        ..
    } = writer;
    Ok(IarSaveReport {
        notices,
        outcome: None,
        members: written,
        control_file,
        items: i32::try_from(items).unwrap_or(i32::MAX),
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
    let outcome = SaveOutcome {
        succeeded: true,
        save_count: items,
        // Nothing this row writes is filtered, so the count stays 0 and the
        // first of the two success lines is the one the handler logs.
        filter_count: 0,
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
    // byte writes none of itself, though: the fixture's `missing-path` and
    // `no-root-folder` cases each leave a zero-length file behind, and it is the
    // constructor's `FileMode.Create` that put it there. flate2 writes its header
    // on the first write and again when the encoder is dropped, so those two
    // errors — the only ones the pin reaches before its first member — are the
    // two whose file goes back to empty. Any other error leaves whatever the
    // container had reached, which is what the pin's close leaves too. The tar
    // itself is never closed on a failure path: `m_archiveWriter` is not, and its
    // two end blocks are missing from what the pin leaves behind.
    if matches!(
        &report,
        Err(IarSaveError::PathNotFound { .. } | IarSaveError::NullRootFolder)
    ) {
        file.set_len(0)?;
    }
    report
}

/// The eight values the walk's three functions all need, bundled: the stream the
/// members go to, the inventory they are read from, the options that choose the
/// elements, the log and the member list both fill, and the three counters the
/// bounds charge against. `SaveInvFolder` and `SaveInvItem` reach the same eight
/// through the request's own fields.
///
/// `retained` is the running total of what `written` holds — every member's path
/// and every member's body, charged from each member as it is pushed. Summing
/// `written` instead would be O(n²) over the walk, and the total is what
/// `iar.save-retained-bytes` bounds: the report keeps both fields for the life of
/// the save, which the pin does not do at all.
struct Writer<'a, W: Write, I: IarSaveInventory> {
    tar: TarWriter<W>,
    inventory: &'a mut I,
    options: &'a IarSaveOptions,
    notices: Vec<Notice>,
    written: Vec<IarSavedMember>,
    folders: u64,
    items: u64,
    retained: u64,
}

/// One folder's directory member and its contents: the child folders first, each
/// in full, then the folder's own items, as `SaveInvFolder` 296–315 orders them.
///
/// The recursion runs on an explicit stack, so a deep tree costs heap and not the
/// Rust stack. Every level is charged against `iar.save-folders` before its
/// member is written, which is also what bounds the stack's depth.
fn walk<W: Write, I: IarSaveInventory>(
    writer: &mut Writer<'_, W, I>,
    start: IarFolder,
    start_path: &str,
    save_start_itself: bool,
) -> Result<(), IarSaveError> {
    let mut stack: Vec<Level> = Vec::new();
    let mut level = open_level(writer, start, start_path, save_start_itself)?;
    loop {
        if level.folder_next < level.children.len() {
            let child = level.children[level.folder_next].clone();
            level.folder_next += 1;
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

/// `SaveInvItem` 256–263 minus the two checks P5.68a owns: the verbose line, the
/// member name, the serialized body and the item count.
fn write_item<W: Write, I: IarSaveInventory>(
    writer: &mut Writer<'_, W, I>,
    item: &IarItem,
    path: &str,
) -> Result<(), IarSaveError> {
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

/// `Serialize` 280–294: the `--creators` branch is P5.68a's, and the `--home`
/// branch this row writes. Neither runs without its option, so an archive saved
/// with the default options carries neither element.
fn creator_tail(
    out: &mut String,
    item: &IarItem,
    creator: Uuid,
    options: &IarSaveOptions,
    inventory: &mut impl IarSaveInventory,
) -> Result<(), IarSaveError> {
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
        let raw_len = home.len()
            + 1
            + creator_text.len()
            + 1
            + account.first.len()
            + 1
            + account.last.len();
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
            room(out, 1, overhead + make_ospa_len(&account.first, &account.last))?;
            Ok(Some(make_ospa(&account.first, &account.last)))
        }
        None => Ok(None),
    }
}

/// `InventoryItemBase.CreatorIdAsUuid` 95–108: the creator string parsed as the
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
    use super::super::save_console::SaveIarCommand;
    use super::super::save_replay::{argv, fixture, seed};
    use super::super::testrig::{LIMIT_TEST, MemoryInventory, TestAccounts, limit_hits};
    use super::*;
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

    /// The two failures the pin reaches before its first member leave a
    /// zero-length file behind: the constructor's `FileMode.Create` put it there
    /// and a `GZipStream` that never saw a byte writes none of itself. flate2
    /// writes its header on the first write and again when the encoder drops, so
    /// without [`save_iar_to_file`]'s truncation those two files would carry
    /// twenty bytes where the fixture recorded none.
    #[test]
    fn the_file_form_leaves_an_empty_file_for_the_two_pre_member_failures() {
        let scratch = Scratch::new("empty");
        let mut checked = Vec::new();
        for name in ["missing-path", "no-root-folder"] {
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
                    IarSaveError::PathNotFound { .. } | IarSaveError::NullRootFolder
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
        assert_eq!(checked, ["missing-path", "no-root-folder"]);
    }

    // The bounds a save can be driven past, each through `save_iar` and each read
    // back through `ferroan_diag`'s counter, so a mutation that drops a bound or
    // raises it past the test's input turns the test red.
    //
    // Two of the seven have no test because no input reaches them. `iar.save-members`
    // sits at 262,144 above the 131,073 the two walk caps allow — one control file
    // plus 65,536 folders plus 65,536 items — and `iar.save-member-bytes` sits at
    // 1536 MiB above every body `iar.save-control-bytes` lets through, since
    // `write_item` charges the serialized body against it before `write_member` sees
    // it and a directory member is empty. `docs/found/Q684.md` records the arithmetic
    // and both `docs/LIMITS.md` rows record it in the row.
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
    /// retained cap is 64 MiB, so a 9 MB description is refused here and not by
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
            report
                .members
                .iter()
                .any(|member| member.body.windows(want.len()).any(|window| window == want.as_slice())),
            "the short home wrote no CreatorData element, so the leg below proves nothing"
        );
        let long = IarSaveOptions {
            home: Some(Some("h".repeat(9_000_000))),
            ..Default::default()
        };
        let before = hits(IAR_SAVE_CONTROL_BYTES);
        let mut out = Vec::new();
        let result = save_iar(&mut out, &long, &user, "/", &mut seeded());
        let error =
            result.err().unwrap_or_else(|| {
                panic!("the save wrote a CreatorData element past the control cap")
            });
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
}
