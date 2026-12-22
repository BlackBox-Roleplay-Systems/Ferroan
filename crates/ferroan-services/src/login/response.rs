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
//   Source/OpenSim.Services.LLLoginService/LLLoginResponse.cs
//   Source/OpenSim.Framework/CapsUtil.cs
//   Source/OpenSim.Framework/Constants.cs
//   Source/OpenSim.Framework/Util.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The login reply's sections: the defaults, inventory, library, home, region,
//! seed and DST (P1.13e, Q36e).
//!
//! `LLLoginResponse`'s main constructor (LLLoginResponse.cs 238–316) runs the
//! parameterless constructor first, whose `SetDefaultValues` (420–489) leaves
//! every default in place, and then fills the sections in this order:
//! `FillOutInventoryData` (318–357), `FillOutActiveGestures` (359–373), the
//! identity assignments (251–270), `FillOutHomeData` (375–391), the
//! current-culture `lookAt` (273), `FillOutRegionData` (397–413),
//! `FillOutSeedCap` (415–418) and the DST switch (279–315). [`assemble`]
//! follows that order and answers what the constructor leaves in the object.
//!
//! The reply's key sets and both serializers are P1.13f (Q36f), and the
//! service's admission is P1.13b (Q36b); this module stops at the values. Two
//! parts of the pin are deliberately not here. The viewer-address selector
//! (393–396, 401–406) is not ported, following D65: the reply carries the
//! address the region registered. And `position` and `startlocation` are
//! constructor arguments the constructor never stores (247–278 assigns none of
//! them), so [`ReplyInputs`] does not carry them; `where` becomes
//! `start_location` (260).
//!
//! Every value is compared with the recordings `cargo xtask login generate`
//! writes from the pin's real `LLLoginResponse` through the same constructor:
//! `fixtures/login/reply-sections-<case>.xml` for the eleven cases and
//! `fixtures/login/request-sections.json` for their inputs, the members that
//! read the wall clock, and the DST rule at fixed instants. Nine of the eleven
//! fix `login-flags[0].daylight_savings`, because the switch answers it from
//! `DateTime.Now` (285, 308, 312) and the recording is re-derived on another
//! day; the two that do not configure arms answering the same text whatever the
//! clock reads — `"none"`, whose arm (281–283) consults neither a zone nor the
//! clock, and `"Nowhere/Nothing;Asia/Tokyo"`, whose first entry resolves
//! nowhere and whose second has not observed daylight time since 1951 — so
//! those files carry the `N` the constructor wrote, and the split at 289, the
//! skip at 299 and the first-resolved selection at 301 are captured through the
//! real class rather than transcribed beside it.
//! `crates/ferroan-services/tests/login_sections.rs` replays them. None of the
//! comparisons is a Ferroan round trip.

use std::net::SocketAddr;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use chrono_tz::{OffsetComponents, Tz};
use uuid::Uuid;

use crate::agentprefs::model::float_text;
use crate::friends::FriendInfo;
use crate::inventory::{FolderBase, ItemBase};
use crate::library::{Library, LibraryFolder};

use super::buddy::{BuddyList, convert_friend_list_item};

/// `InventoryFolderBase.ROOT_FOLDER_NAME` (InventoryFolderBase.cs 37): the
/// name half of the root test at LLLoginResponse.cs 803.
pub const ROOT_FOLDER_NAME: &str = "My Inventory";

/// The global texture ids (125–127), which the static constructor (206–214)
/// puts in `globalTexturesHash` and `ToHashtable` adds at 510.
pub const SUN_TEXTURE_ID: &str = "cce0f112-878f-4586-a2e2-a8f104bba271";
pub const CLOUD_TEXTURE_ID: &str = "dc4b9f0b-d008-45c6-96a4-01dd947ac621";
pub const MOON_TEXTURE_ID: &str = "ec4b9f0b-d008-45c6-96a4-01dd947ac621";

/// The library root folder id `FillOutInventoryData` hardcodes (350). It is a
/// literal in the reply and not a read of the library service's own root
/// constant (LibraryService.cs 51–52), which happens to hold the same text;
/// `ferroan_services::library`'s `ROOT_TEXT` is that constant.
pub const LIBRARY_ROOT_FOLDER_ID: &str = "00000112-000f-0000-0000-000100bba000";

/// `Constants.m_MrOpenSimID` (Constants.cs 84–85). `GetLibraryOwner`
/// (849–857) answers it for every library: 851 says the owner is random "for
/// now" and 853 passes `libFolder.Owner` as a comment.
pub const LIBRARY_OWNER_ID: &str = "11111111-1111-0000-0000-000100bba000";

/// The default `lookAt` literal (456), which the constructor's own
/// `String.Format` (273) replaces on every login.
pub const DEFAULT_LOOK_AT: &str = "[r0.99949799999999999756,r0.03166859999999999814,r0]";

/// `(uint)255232` and `(uint)254976` (457–458): the region coordinates the
/// defaults leave in place when `FillOutRegionData` returns early (400).
pub const DEFAULT_REGION_X: u32 = 255_232;
pub const DEFAULT_REGION_Y: u32 = 254_976;

/// `SetDefaultValues`' `ClassifiedFee = "0"` (487), which the constructor's
/// argument replaces (269). Named rather than left inline for the same reason
/// `DEFAULT_WELCOME_MESSAGE` is: `assemble` overwrites the field on every path
/// (855), so a typo in it is green against every section recording and only
/// `reply-success.xml`, which the parameterless constructor built, can catch it.
pub const DEFAULT_CLASSIFIED_FEE: &str = "0";

/// `Constants.MaxAgentGroups` (Constants.cs 35), which `SetDefaultValues`
/// (488) leaves until the constructor's argument replaces it (270). Named for
/// the same reason and overwritten by the same path (856).
pub const DEFAULT_MAX_AGENT_GROUPS: i32 = 60;

/// `Util.RegionToWorldLoc(1000)` (Util.cs 450–453, `regionCoord << 8`): the
/// region handle `FillOutHomeData` (377–378) falls back to and the default
/// `home` (439–442) carries. The reply's only call is this one constant, so it
/// is the product and not a shift that could wrap.
pub const DEFAULT_HOME_REGION_LOC: i32 = 256_000;

/// The error texts `SetDefaultValues` leaves (435–436). The success reply
/// carries neither: `ToHashtable` writes no error member, and
/// `LLFailedLoginResponse` answers the eight failed replies instead (45–115,
/// P1.13a).
pub const DEFAULT_ERROR_MESSAGE: &str =
    "You have entered an invalid name/password combination.  Check Caps/lock.";
pub const DEFAULT_ERROR_REASON: &str = "key";

/// The welcome message `SetDefaultValues` leaves (437), which the
/// constructor's `message` argument replaces (258).
pub const DEFAULT_WELCOME_MESSAGE: &str = "Welcome to OpenSim!";

/// `SetDefaultValues`' initial outfit (476–479): the one hash it adds.
pub const INITIAL_OUTFIT_FOLDER_NAME: &str = "Nightclub Female";
pub const INITIAL_OUTFIT_GENDER: &str = "female";

/// A position or a direction: `OpenMetaverse.Vector3`, three `float`s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vector3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vector3 {
    /// The zero vector `SetDefaultValues`' `UserInfo` holds, whose six
    /// components the default `home` spells out (444–454).
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
}

/// One classified category (461–469).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassifiedCategory {
    pub category_id: i32,
    pub category_name: &'static str,
}

/// `SetDefaultValues`' nine categories (461–469), in the order it adds them.
pub const CLASSIFIED_CATEGORIES: [ClassifiedCategory; 9] = [
    ClassifiedCategory {
        category_id: 1,
        category_name: "Shopping",
    },
    ClassifiedCategory {
        category_id: 2,
        category_name: "Land Rental",
    },
    ClassifiedCategory {
        category_id: 3,
        category_name: "Property Rental",
    },
    ClassifiedCategory {
        category_id: 4,
        category_name: "Special Attraction",
    },
    ClassifiedCategory {
        category_id: 5,
        category_name: "New Products",
    },
    ClassifiedCategory {
        category_id: 6,
        category_name: "Employment",
    },
    ClassifiedCategory {
        category_id: 7,
        category_name: "Wanted",
    },
    ClassifiedCategory {
        category_id: 8,
        category_name: "Service",
    },
    ClassifiedCategory {
        category_id: 9,
        category_name: "Personal",
    },
];

/// The initial outfit's one hash (476–479).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InitialOutfit {
    pub folder_name: &'static str,
    pub gender: &'static str,
}

/// The global textures' one hash (206–214).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlobalTextures {
    pub sun_texture_id: &'static str,
    pub cloud_texture_id: &'static str,
    pub moon_texture_id: &'static str,
}

impl Default for GlobalTextures {
    fn default() -> Self {
        Self {
            sun_texture_id: SUN_TEXTURE_ID,
            cloud_texture_id: CLOUD_TEXTURE_ID,
            moon_texture_id: MOON_TEXTURE_ID,
        }
    }
}

/// One inventory or library folder as the reply carries it.
///
/// `GetInventorySkeleton` (807–813) and `GetInventoryLibrary` (833–839) build
/// the same five keys: the `ushort` version and the `short` type widened by
/// the `(Int32)` cast each writes at 810–811 and 836–837, and the two uuids
/// through `ToString`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderHash {
    pub name: String,
    pub parent_id: String,
    pub version: i32,
    pub type_default: i32,
    pub folder_id: String,
}

/// The one-key hash the inventory root carries (339–342) and the library root
/// carries (349–352).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootHash {
    pub folder_id: String,
}

/// `FillOutActiveGestures`' one hash per gesture (366–369).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GestureHash {
    pub item_id: String,
    pub asset_id: String,
}

/// `GetLibraryOwner`'s one hash (852–855).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryOwnerHash {
    pub agent_id: String,
}

/// The destination region's fields `FillOutRegionData` (397–413) and
/// `FillOutSeedCap` (415–418) read.
///
/// `external_endpoint` is what the pin's `GridRegion.ExternalEndPoint`
/// (IGridService.cs 473–476) answers: `Util.getEndPoint` (Util.cs 1835–1883)
/// over the registered host name and the internal endpoint's port. A null or
/// whitespace host name, a host name that is `IPAddress.Any` or
/// `IPAddress.IPv6Any`, and a port the `IPEndPoint` constructor refuses all
/// answer null there; `FillOutRegionData` then returns at 400 without writing
/// any field, and the defaults stand.
///
/// Ferroan is given the resolved endpoint. A registered literal address
/// resolves without a lookup, and a host name that is not a literal address
/// would need the lookup at 1857, which the pin caches for 300 seconds — the
/// read at 1840 with a 300000 ms timeout, the write at 1880 with 300 — and no
/// Ferroan code performs. The reply assembly has no production caller yet, so
/// the row that lands the native login service owes that policy;
/// `docs/found/Q36e.md` records both.
/// `server_uri` is `GridRegion.ServerURI` (IGridService.cs 150–178), the stored
/// value or the generated `http://<host>[:<port>]/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destination {
    pub region_loc_x: i32,
    pub region_loc_y: i32,
    pub region_size_x: i32,
    pub region_size_y: i32,
    pub server_uri: String,
    pub external_endpoint: Option<SocketAddr>,
}

/// The home region `FillOutHomeData` (375–391) reads: its two coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HomeRegion {
    pub region_loc_x: i32,
    pub region_loc_y: i32,
}

/// What the DST switch (279–315) answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DstAnswer {
    /// `IsDaylightSavingTime` at the instant the switch read.
    pub flag: bool,
    /// The zone that answered it, or `None` for the `"none"` arm (281–283),
    /// which consults no zone. The `"local"` arm (284–286) and the
    /// none-resolved fallback (304–309) both answer the host's own zone.
    pub zone: Option<String>,
    /// Whether the none-resolved path warned and fell back (304–309).
    pub fell_back: bool,
}

impl DstAnswer {
    /// The `DST` field's value: `Y` or `N`, as 282, 285, 308 and 312 write.
    pub fn value(&self) -> &'static str {
        if self.flag { "Y" } else { "N" }
    }
}

/// What the constructor's arguments carry, reduced to the values the sections
/// read. The three optional arguments after `maxAgentGroups` (244) are not
/// here: `viewerAddresses` and `viewerSource` belong to the selector D65 leaves
/// out, and `destinationIsLocal` only chooses between them (275).
#[derive(Clone, Copy, Debug)]
pub struct ReplyInputs<'a> {
    /// `account.FirstName` and `account.LastName` (252–253).
    pub first_name: &'a str,
    pub last_name: &'a str,
    /// `account.PrincipalID` (254).
    pub agent_id: Uuid,
    /// `(int)aCircuit.circuitcode` (251): the `uint` the cast widens.
    pub circuit_code: i32,
    /// `aCircuit.SessionID` and `aCircuit.SecureSessionID` (255–256).
    pub session_id: Uuid,
    pub secure_session_id: Uuid,
    /// `realID` (257).
    pub real_id: Uuid,
    /// `aCircuit.CapsPath`, which `FillOutSeedCap` appends (417).
    pub caps_path: &'a str,
    /// `pinfo.HomePosition` and `pinfo.HomeLookAt` (389–390).
    pub home_position: Vector3,
    pub home_look_at: Vector3,
    /// `destination` (275, 278).
    pub destination: &'a Destination,
    /// `invSkel`. `None` is the null list whose `foreach` (801) throws, which
    /// the catch at 326–333 logs and ignores.
    pub skeleton: Option<&'a [FolderBase]>,
    /// `friendsList`, the constructor's sixth argument (239), which 259 hands to
    /// `ConvertFriendListItem` (777–794). `None` is the no-friends-service case
    /// `LLLoginService.cs` 656–662 answers with `Array.Empty<FriendInfo>()`;
    /// [`friends_list`] is that rule, and both spellings reach the same empty
    /// list, so `buddy-list` is present and empty rather than absent.
    pub friends: Option<&'a [FriendInfo]>,
    /// `libService`. `None` is no library service; a library that built no root
    /// folder answers `None` from [`library_root`] and skips the section the
    /// same way the pin's `libService.LibraryRootFolder != null` test (347)
    /// does.
    pub library: Option<&'a Library>,
    /// `where` (260), which becomes `startLocation`.
    pub start_location: &'a str,
    /// `lookAt` (273).
    pub look_at: Vector3,
    /// `gestures`. `None` is the null list `FillOutActiveGestures` (362) leaves
    /// as the empty list.
    pub gestures: Option<&'a [ItemBase]>,
    /// `message` (258).
    pub message: &'a str,
    /// `home` (272): the home region, or `None` for the fallback handle.
    pub home: Option<&'a HomeRegion>,
    /// `DSTZone` (279).
    pub dst_zone: &'a str,
    /// `classifiedFee` (269).
    pub classified_fee: &'a str,
    /// `maxAgentGroups` (270).
    pub max_agent_groups: i32,
    /// `mapTileURL`, `profileURL`, `openIDURL`, `searchURL`,
    /// `destinationsURL`, `avatarsURL` and `currency` (261–268).
    ///
    /// `ToHashtable` writes each as a member only when it is not
    /// `String.Empty` (557–595), and a CLR `null` passes that test and adds the
    /// key with a nil value — which is why `reply-success.xml` carries
    /// `avatar_picker_url` and `destination_guide_url` as `<value />` while the
    /// section recordings, which pass the empty text, carry neither. Ferroan's
    /// inputs are text and not null, so that distinction is P1.13f's to make;
    /// `docs/found/Q36e.md` records it.
    pub map_tile_url: &'a str,
    pub profile_url: &'a str,
    pub open_id_url: &'a str,
    pub search_url: &'a str,
    pub destinations_url: &'a str,
    pub avatars_url: &'a str,
    pub currency: &'a str,
}

/// What the constructor leaves in the reply object.
#[derive(Clone, Debug, PartialEq)]
pub struct ReplySections {
    // --- `SetDefaultValues` (420–489) and the constructor's assignments ---
    //
    // `DST` (422), replaced by the switch at 279–315. `ToHashtable` writes it
    // as `login-flags[0].daylight_savings` (499), which is P1.13f's.
    pub dst: DstAnswer,
    // `StipendSinceLogin` (424), `Gendered` (425) and `EverLoggedIn` (426),
    // which `ToHashtable` puts in the same hash (500–502).
    pub stipend_since_login: &'static str,
    pub gendered: &'static str,
    pub ever_logged_in: &'static str,
    // `login` (427). `ToHashtable` overwrites the field with the literal
    // `"true"` at 600 and never reads it back, so the member is always
    // `"true"` and this is what the constructor leaves.
    pub login: &'static str,
    // `(int)aCircuit.circuitcode` (251), the first assignment the constructor
    // makes after the two fill methods (251–270).
    pub circuit_code: i32,
    pub first_name: String,
    pub last_name: String,
    // `agentAccess` (430) and `agentAccessMax` (431). Neither an argument nor a
    // fill writes them, so every reply carries them.
    pub agent_access: &'static str,
    pub agent_access_max: &'static str,
    pub start_location: String,
    // `allowFirstLife` (433), which `ToHashtable` adds to `ui-config` (513).
    pub allow_first_life: &'static str,
    pub error_message: &'static str,
    pub error_reason: &'static str,
    pub welcome_message: String,
    pub seed_capability: String,
    pub home: String,
    pub look_at: String,
    // `RegionX` and `RegionY` (457–458), written as `(Int32)` at 551–552.
    pub region_x: u32,
    pub region_y: u32,
    pub classified_categories: Vec<ClassifiedCategory>,
    pub session_id: Uuid,
    pub secure_session_id: Uuid,
    pub agent_id: Uuid,
    pub real_id: Uuid,
    pub initial_outfit: Vec<InitialOutfit>,
    // The seven strings the constructor assigns (261–268) and
    // `agentAppearanceServiceURL`, which it does not: `SetDefaultValues` empties
    // it (484) and `LLLoginService` sets it after the constructor returns
    // (684–685, as the comment at 684 says) rather than threading it through an
    // argument. `ToHashtable`'s conditions decide which of the seven become
    // members (557–595), and `agent_appearance_service` (564–565) is written
    // only when it is not empty, so the default leaves it out.
    pub map_tile_url: String,
    pub profile_url: String,
    pub open_id_url: String,
    pub search_url: String,
    pub destinations_url: String,
    pub avatars_url: String,
    pub agent_appearance_service_url: String,
    pub currency: String,
    pub classified_fee: String,
    pub max_agent_groups: i32,
    // `SimAddress` (407): `None` is the CLR null `ToHashtable` writes as a nil
    // member (517), which an unregistered destination leaves.
    pub sim_address: Option<String>,
    // `SimPort` (408), written as `(Int32)` at 516.
    pub sim_port: u32,
    pub region_size_x: i32,
    pub region_size_y: i32,

    // --- `FillOutInventoryData` (318–357) ---
    //
    // `InventoryRoot` (341–343): one `folder_id` hash, or the empty list the
    // parameterless constructor made (228) when the skeleton threw.
    pub inventory_root: Vec<RootHash>,
    // `AgentInventory` through the `InventorySkeleton` property (1044–1048).
    pub inventory_skeleton: Vec<FolderHash>,
    // `inventoryLibRoot` (351–352). `None` is the field the parameterless
    // constructor never initializes (141), which `ToHashtable` writes as a nil
    // member (541); every other library list is an empty list (231–232).
    pub inventory_lib_root: Option<Vec<RootHash>>,
    // `inventoryLibraryOwner` (232, 354).
    pub inventory_lib_owner: Vec<LibraryOwnerHash>,
    // `inventoryLibrary` (231, 355).
    pub inventory_library: Vec<FolderHash>,

    // --- `FillOutActiveGestures` (359–373) ---
    pub active_gestures: Vec<GestureHash>,

    // --- the global texture ids (123–127, 206–214) ---
    pub global_textures: GlobalTextures,
}

/// The library tree's root folder, or `None` when the service built none.
///
/// The pin tests `libService.LibraryRootFolder != null` (347). Ferroan's
/// `Library` holds no separate root field: [`Library::absent`] holds no folder
/// at all, so [`Library::root_id`] answers the zero uuid and [`Library::folder`]
/// answers `None` for it. A library built by `open` or `root_only` holds its
/// root first, so the test becomes "the root folder exists".
pub fn library_root(library: &Library) -> Option<&LibraryFolder> {
    library.folder(library.root_id())
}

/// `GetInventorySkeleton` (796–818): every folder as one hash in the order the
/// list holds them, and the root the last zero-parent folder named
/// `ROOT_FOLDER_NAME` leaves. The loop has no `break`, so a second match
/// replaces the first and 340 reads the root after the loop.
///
/// The pin's `foreach` throws on a null list, which is the caller's `None`;
/// [`assemble`] logs and ignores it the way 326–333 does.
pub fn get_inventory_skeleton(folders: &[FolderBase]) -> (Vec<FolderHash>, Uuid) {
    let mut root_id = Uuid::nil();
    let mut hashes = Vec::with_capacity(folders.len());
    for folder in folders {
        if folder.parent_id == Uuid::nil() && folder.name == ROOT_FOLDER_NAME {
            root_id = folder.id;
        }
        hashes.push(FolderHash {
            name: folder.name.clone(),
            parent_id: folder.parent_id.to_string(),
            version: i32::from(folder.version),
            type_default: i32::from(folder.kind),
            folder_id: folder.id.to_string(),
        });
    }
    (hashes, root_id)
}

/// `GetInventoryLibrary` (824–843): every folder of the library tree as the
/// same five-key hash, in the order `LibraryService.GetAllFolders`
/// (273–284) answers.
///
/// `GetAllFolders` adds the root and then `TraverseFolder` (286–296), which
/// answers a node's direct children first and each child's subtree after them
/// all. That is not a pre-order: a child's own children come after every
/// sibling, so a depth-first walk answers a different order and cannot match
/// the recording. [`traverse`] reproduces the shape over
/// [`Library::child_folders`], which keeps the stored child order.
pub fn get_inventory_library(library: &Library) -> Vec<FolderHash> {
    let root = library.root_id();
    let mut ids = vec![root];
    traverse(library, root, &mut ids);
    ids.iter()
        .filter_map(|id| library.folder(*id))
        .map(folder_hash)
        .collect()
}

/// `TraverseFolder` (286–296) from `node`: the direct children, then every
/// child's subtree in the children's own order.
///
/// An explicit stack and not recursion. The pin's own `TraverseFolder` recurses
/// one frame per level, and a library file can nest every folder under the
/// previous one, so the depth equals the folder count. The loader bounds a
/// library by bytes and not by a count — `library.file-bytes` 2 MiB per file
/// and `library.total-bytes` 8 MiB over at most `library.files` 64 files, with
/// no folder-count bound of its own (`docs/LIMITS.md`) — so a few hundred
/// thousand folders fit inside the allowance and the depth is whatever the file
/// says. Pushing the children in reverse and popping them answers the pin's
/// order exactly: the first child and its whole subtree come before the second,
/// which is what the recursive form's `for` loop does and what a depth-first
/// pre-order walk does not.
fn traverse(library: &Library, node: Uuid, out: &mut Vec<Uuid>) {
    let mut stack = vec![node];
    while let Some(current) = stack.pop() {
        let children: Vec<Uuid> = library
            .child_folders(current)
            .iter()
            .map(|folder| folder.id)
            .collect();
        out.extend(children.iter().copied());
        stack.extend(children.iter().rev().copied());
    }
}

/// One `LibraryFolder` as the reply's five keys (833–839). The library tree
/// stores the type and the version already widened to the `int` the cast
/// answers, so the casts are theirs and not here.
fn folder_hash(folder: &LibraryFolder) -> FolderHash {
    FolderHash {
        name: folder.name.clone(),
        parent_id: folder.parent_id.to_string(),
        version: folder.version,
        type_default: folder.type_code,
        folder_id: folder.id.to_string(),
    }
}

/// `GetLibraryOwner` (849–857): `Constants.m_MrOpenSimID`, and the folder it is
/// handed is not read. The pin's signature takes an `InventoryFolderImpl`;
/// Ferroan's takes nothing, because 853 passes `libFolder.Owner` as a comment
/// and 851 says the owner is random "for now".
pub fn get_library_owner() -> Vec<LibraryOwnerHash> {
    vec![LibraryOwnerHash {
        agent_id: LIBRARY_OWNER_ID.to_owned(),
    }]
}

/// `CapsUtil.GetCapsSeedPath` (CapsUtil.cs 41–45): `CAPS/<path>0000/`.
pub fn caps_seed_path(caps_object_path: &str) -> String {
    format!("CAPS/{caps_object_path}0000/")
}

/// `FillOutSeedCap` (415–418): the destination's `ServerURI` and the circuit's
/// CAPS path. The pin's third argument, `ipepClient`, is never read.
pub fn fill_out_seed_cap(destination: &Destination, caps_path: &str) -> String {
    format!("{}{}", destination.server_uri, caps_seed_path(caps_path))
}

/// The `home` and `lookAt` texts `string.Format` builds: the template with each
/// number in the current culture's general spelling.
///
/// The en-US culture the region runs under (`Culture.cs` 84, which
/// `Culture.SetCurrentCulture` sets at `Program.cs` 71 and which the oracle
/// harness sets for every recording) is the spelling [`float_text`] gives, so
/// the culture-sensitive float texts the row names are the same function the
/// agent-preferences and estate replies already compare against.
fn home_text(handle_x: i32, handle_y: i32, position: Vector3, look_at: Vector3) -> String {
    format!(
        "{{'region_handle':[r{hx},r{hy}], 'position':[r{px},r{py},r{pz}], 'look_at':[r{lx},r{ly},r{lz}]}}",
        hx = handle_x,
        hy = handle_y,
        px = float_text(position.x),
        py = float_text(position.y),
        pz = float_text(position.z),
        lx = float_text(look_at.x),
        ly = float_text(look_at.y),
        lz = float_text(look_at.z),
    )
}

/// `FillOutHomeData` (375–391): the home region's two coordinates or
/// `Util.RegionToWorldLoc(1000)` for both (377–378, 381–382), then the home
/// position and look.
pub fn fill_out_home_data(
    home: Option<&HomeRegion>,
    home_position: Vector3,
    home_look_at: Vector3,
) -> String {
    let (x, y) = match home {
        Some(region) => (region.region_loc_x, region.region_loc_y),
        None => (DEFAULT_HOME_REGION_LOC, DEFAULT_HOME_REGION_LOC),
    };
    home_text(x, y, home_position, home_look_at)
}

/// The `lookAt` at 273: `String.Format("[r{0},r{1},r{2}]")` over the three
/// floats. The default at 456 is a literal and not this format's output, which
/// is why [`DEFAULT_LOOK_AT`] carries the pin's own digits.
pub fn format_look_at(look_at: Vector3) -> String {
    format!(
        "[r{x},r{y},r{z}]",
        x = float_text(look_at.x),
        y = float_text(look_at.y),
        z = float_text(look_at.z),
    )
}

/// `FillOutActiveGestures` (359–373): `item_id` and `asset_id` per gesture, and
/// the empty list a null one leaves (361–362).
pub fn fill_out_active_gestures(gestures: Option<&[ItemBase]>) -> Vec<GestureHash> {
    let Some(gestures) = gestures else {
        return Vec::new();
    };
    gestures
        .iter()
        .map(|gesture| GestureHash {
            item_id: gesture.id.to_string(),
            asset_id: gesture.asset_id.to_string(),
        })
        .collect()
}

/// `TimeZoneInfo.FindSystemTimeZoneById` for an id the host's zone database
/// names.
///
/// .NET reads the IANA database on Linux and macOS and also resolves the
/// Windows ids there — the pin's default `DSTZone` lists
/// `Pacific Standard Time` second and the recording shows the host resolving
/// it. `chrono-tz` carries the IANA database and not the Windows names, so a
/// value that names only a Windows id resolves on the pin and not here. The
/// default lists an IANA id first and the switch stops at the first entry that
/// resolves (291–302), so the default and every other recorded value answer the
/// same zone on both;
/// `crates/ferroan-services/tests/login_sections.rs` names the one entry that
/// diverges, and D226 records the divergence as a decision.
fn resolve_zone(name: &str) -> Option<Tz> {
    Tz::from_str(name).ok()
}

/// Whether the host's zone database names `id`: what
/// `TimeZoneInfo.FindSystemTimeZoneById` answers for it, and the test the
/// switch's loop runs at 295. Public so a caller can tell a configured value
/// the host cannot resolve from one it can, and so the divergence
/// `docs/found/Q36e.md` records stays checked by a test and not by a comment.
pub fn zone_resolves(name: &str) -> bool {
    resolve_zone(name).is_some()
}

/// `IsDaylightSavingTime` for one zone at one instant: the DST component
/// `chrono-tz` carries for the timespan in effect there. A zone whose daylight
/// period adds no offset would answer `N` here where the pin's `isdst` flag
/// answers `Y`; no such zone is in the IANA database for the ids the pin's
/// default names.
fn is_daylight_saving(zone: Tz, instant: DateTime<Utc>) -> bool {
    !instant.with_timezone(&zone).offset().dst_offset().is_zero()
}

/// The host's own zone: `TimeZoneInfo.Local` on the pin (285, 308), which
/// chrono's `Local` reads from `TZ` over the system database and
/// `iana-time-zone` names. The name is resolved through the same database as a
/// configured id, so the two arms agree on what the host's zone is.
fn system_zone() -> Option<Tz> {
    resolve_zone(&iana_time_zone::get_timezone().ok()?)
}

fn system_answer(instant: DateTime<Utc>, fell_back: bool) -> DstAnswer {
    match system_zone() {
        Some(zone) => DstAnswer {
            flag: is_daylight_saving(zone, instant),
            zone: Some(zone.name().to_owned()),
            fell_back,
        },
        // A host with no readable zone database. The pin's `TimeZoneInfo.Local`
        // always exists, so this is a Ferroan-only answer: `N`, which is what
        // the `"none"` arm answers, and the warning says which path took it.
        None => {
            tracing::warn!("[LLOGIN RESPONSE]: No readable system timezone for DST, answering N");
            DstAnswer {
                flag: false,
                zone: None,
                fell_back,
            }
        }
    }
}

/// The DST switch (279–315).
///
/// `"none"` answers `N` without consulting any zone (281–283). `"local"` reads
/// the system zone (284–286). Every other value is split on `';'` and the first
/// entry the host resolves wins (287–302); when none resolves the pin warns and
/// falls back to the system zone (304–309). The split does not trim, so a
/// padded entry is the entry it is written as, and the empty value splits into
/// one empty entry that resolves nowhere.
///
/// The instant is a parameter, because the pin reads `DateTime.Now` (285, 308,
/// 312) and a recording cannot fix it: `request-sections.json` carries the rule
/// at the six instants the oracle records, and [`assemble`] is given the clock
/// for the same reason.
pub fn daylight_savings(dst_zone: &str, instant: DateTime<Utc>) -> DstAnswer {
    match dst_zone {
        "none" => DstAnswer {
            flag: false,
            zone: None,
            fell_back: false,
        },
        "local" => system_answer(instant, false),
        _ => {
            let mut winner: Option<Tz> = None;
            for name in dst_zone.split(';') {
                if winner.is_some() {
                    // The pin's loop breaks at the first entry that resolves
                    // (301), so it never asks about the ones after it.
                    break;
                }
                winner = resolve_zone(name);
            }
            match winner {
                Some(zone) => DstAnswer {
                    flag: is_daylight_saving(zone, instant),
                    zone: Some(zone.name().to_owned()),
                    fell_back: false,
                },
                None => {
                    // The pin logs the `string[]` itself (307), which .NET
                    // formats as the type's name and not as its entries;
                    // `docs/found/Q36e.md` records that, and this names the
                    // entries the warning was meant to carry. Splitting the
                    // configured text on `';'` and rejoining it on the same
                    // separator is the identity — for every input, the empty
                    // one included — so the text goes straight to the warning
                    // and this path allocates nothing of its own.
                    tracing::warn!(
                        "[LLOGIN RESPONSE]: No valid timezone found for DST in {}, falling back to system time.",
                        dst_zone
                    );
                    system_answer(instant, true)
                }
            }
        }
    }
}

/// The constructor (238–316) in its own order: the defaults first, through
/// `: this()` at 245 and the parameterless constructor's `SetDefaultValues`
/// (235), then the two fill methods, the identity assignments, the home, the
/// `lookAt`, the region, the seed and the DST switch.
///
/// `now` is the instant the DST switch reads. The pin reads `DateTime.Now` three
/// times (285, 308, 312); Ferroan reads the clock once, at the call, so the
/// answer is one instant and a test can fix it.
pub fn assemble(inputs: &ReplyInputs<'_>, now: DateTime<Utc>) -> ReplySections {
    let mut sections = set_default_values();

    // FillOutInventoryData (247, 318–357).
    match inputs.skeleton {
        Some(folders) => {
            let (hashes, root_id) = get_inventory_skeleton(folders);
            sections.inventory_root = vec![RootHash {
                folder_id: root_id.to_string(),
            }];
            sections.inventory_skeleton = hashes;
        }
        // The pin's `foreach` over a null list throws, and 326–333 logs the
        // warning and continues, leaving both lists at the empty ones the
        // parameterless constructor made (228, 230). The pin's second argument
        // is the caught exception, whose text is host- and runtime-local;
        // Ferroan names the cause instead. TB347 records the divergence.
        None => tracing::warn!(
            "[LLLOGIN SERVICE]: Error processing inventory skeleton of agent {} - the folder list is null",
            inputs.agent_id
        ),
    }
    if let Some(library) = inputs.library
        && library_root(library).is_some()
    {
        sections.inventory_lib_root = Some(vec![RootHash {
            folder_id: LIBRARY_ROOT_FOLDER_ID.to_owned(),
        }]);
        sections.inventory_lib_owner = get_library_owner();
        sections.inventory_library = get_inventory_library(library);
    }

    // FillOutActiveGestures (249, 359–373).
    sections.active_gestures = fill_out_active_gestures(inputs.gestures);

    // The identity assignments (251–270). `BuddList` (259) is the friend list,
    // whose keys are P1.13f's, and the three random uuids `SetDefaultValues`
    // leaves (471–473) are replaced here (254–256).
    sections.circuit_code = inputs.circuit_code;
    sections.last_name = inputs.last_name.to_owned();
    sections.first_name = inputs.first_name.to_owned();
    sections.agent_id = inputs.agent_id;
    sections.session_id = inputs.session_id;
    sections.secure_session_id = inputs.secure_session_id;
    sections.real_id = inputs.real_id;
    sections.welcome_message = inputs.message.to_owned();
    sections.start_location = inputs.start_location.to_owned();
    sections.map_tile_url = inputs.map_tile_url.to_owned();
    sections.profile_url = inputs.profile_url.to_owned();
    sections.open_id_url = inputs.open_id_url.to_owned();
    sections.destinations_url = inputs.destinations_url.to_owned();
    sections.avatars_url = inputs.avatars_url.to_owned();
    sections.search_url = inputs.search_url.to_owned();
    sections.currency = inputs.currency.to_owned();
    sections.classified_fee = inputs.classified_fee.to_owned();
    sections.max_agent_groups = inputs.max_agent_groups;

    // FillOutHomeData (272, 375–391) and the lookAt (273).
    sections.home = fill_out_home_data(inputs.home, inputs.home_position, inputs.home_look_at);
    sections.look_at = format_look_at(inputs.look_at);

    // FillOutRegionData (275, 397–413) and the debug line at 276. The
    // viewer-address selector at 401–406 is not ported (D65).
    fill_out_region_data(inputs.destination, &mut sections);

    // FillOutSeedCap (278, 415–418).
    sections.seed_capability = fill_out_seed_cap(inputs.destination, inputs.caps_path);

    // The DST switch (279–315).
    sections.dst = daylight_savings(inputs.dst_zone, now);

    sections
}

/// The reply `LLLoginService.cs` 673–689 constructs, ready for either
/// serializer (P1.13f, Q36f).
///
/// [`build`] is the response construction: [`assemble`] runs the
/// twenty-nine-argument constructor (238–316), and the two things the service
/// does around it are the welcome message's replacement (664–667), which the
/// caller has already applied to [`ReplyInputs::message`], and
/// `AgentAppearanceServiceURL` (685), which the comment at 684 says is set
/// after construction rather than threaded through the arguments.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    /// What the constructor leaves in the object.
    pub sections: ReplySections,
    /// `m_buddyList` (200). The constructor always answers a list here (259),
    /// so [`build`] always sets it; `None` is the null the `BuddList` setter
    /// (1117–1120) can leave and no path `LLLoginService` runs reaches. Both
    /// serializers test it (586, 717) and omit `buddy-list` for it.
    pub buddy_list: Option<BuddyList>,
    /// `(Int32)(DateTime.UtcNow - new DateTime(1970, 1, 1)).TotalSeconds`,
    /// which 525 and 631 read inside their own methods. [`build`] reads the
    /// clock once, at the same instant as the DST switch, for the same reason
    /// [`assemble`] takes it.
    pub seconds_since_epoch: i32,
}

/// `LLLoginService.cs` 656–662: the friends list is the empty array when no
/// friends service is configured, and `GetFriends` otherwise.
///
/// The pin's variable is never null, so `ConvertFriendListItem` (777–794) never
/// sees one and `buddy-list` is present and empty for a grid with no friends
/// service rather than absent. The harness account's list is empty on both
/// sides, which is why the row adds no P1.8 dependency.
pub fn friends_list(friends: Option<&[FriendInfo]>) -> &[FriendInfo] {
    friends.unwrap_or(&[])
}

/// `LLLoginService.cs` 664–667: the pin's
/// `m_WelcomeMessage.Replace("<USERNAME>", firstName + " " + lastName)`
///
/// .NET's `String.Replace` and Rust's `str::replace` both replace every
/// occurrence in one pass, and neither revisits the text it wrote, so a name
/// that itself carries `<USERNAME>` keeps it as written.
/// `the_welcome_replacement_is_the_pins_one_pass` in
/// `crates/ferroan-services/tests/login_keys.rs` drives that case and three
/// others through the recording.
pub fn welcome_message(template: &str, first: &str, last: &str) -> String {
    template.replace("<USERNAME>", &format!("{first} {last}"))
}

/// `(Int32)(DateTime.UtcNow - new DateTime(1970, 1, 1)).TotalSeconds` (525,
/// 631): the truncating cast, which saturates at both ends the way .NET's
/// `double` to `int` conversion does. Measured on the runtime the oracle
/// reports (`.NET 10.0.15`): `2147483648.0`, `3.0e9` and `double.MaxValue`
/// each answer `2147483647`, `-2147483649.0`, `-3.0e9` and `double.MinValue`
/// each answer `-2147483648`, and both infinities answer the end they point
/// at. An instant past 2038 therefore answers [`i32::MAX`] here and one before
/// 1901 [`i32::MIN`], which is the answer the pin gives; neither is a login.
/// The one row the probe adds that this function cannot reach is `NaN`, which
/// .NET answers `0`: `num_seconds` is an integer count of seconds and carries
/// no NaN, so no instant produces one.
fn epoch_seconds(now: DateTime<Utc>) -> i32 {
    let seconds = (now - DateTime::UNIX_EPOCH).num_seconds();
    i32::try_from(seconds).unwrap_or(if seconds < 0 { i32::MIN } else { i32::MAX })
}

/// The response construction (`LLLoginService.cs` 673–689).
///
/// `agent_appearance_service_url` is `m_AgentAppearanceServiceURL`, which the
/// service assigns to the finished reply at 685 rather than passing to the
/// constructor; [`assemble`] leaves the field at the empty text
/// `SetDefaultValues` gave it (484) and this writes it afterwards, which is the
/// same value at the same point.
pub fn build(
    inputs: &ReplyInputs<'_>,
    agent_appearance_service_url: &str,
    now: DateTime<Utc>,
) -> Reply {
    let mut sections = assemble(inputs, now);
    sections.agent_appearance_service_url = agent_appearance_service_url.to_owned();
    Reply {
        sections,
        buddy_list: Some(convert_friend_list_item(friends_list(inputs.friends))),
        seconds_since_epoch: epoch_seconds(now),
    }
}

/// `FillOutRegionData` (397–413) without the selector: `ExternalEndPoint`, then
/// the region id and size fields. A null endpoint returns at 400 and leaves
/// every field at the default, which is what the `no-endpoint` recording
/// carries.
fn fill_out_region_data(destination: &Destination, sections: &mut ReplySections) {
    let Some(endpoint) = destination.external_endpoint else {
        return;
    };
    sections.sim_address = Some(endpoint.ip().to_string());
    sections.sim_port = u32::from(endpoint.port());
    // `(uint)destination.RegionLocX` (409–410): an `int` to a `uint`, which
    // keeps the bits of a negative coordinate.
    sections.region_x = destination.region_loc_x as u32;
    sections.region_y = destination.region_loc_y as u32;
    sections.region_size_x = destination.region_size_x;
    sections.region_size_y = destination.region_size_y;
}

/// `SetDefaultValues` (420–489): every default the parameterless constructor
/// leaves in place.
///
/// Three of them are not reproducible and are replaced before the reply is
/// read: `SessionID`, `SecureSessionID` and `AgentID` are `UUID.Random()`
/// (471–473) and the constructor's arguments overwrite all three (254–256), so
/// this answers the zero uuid for each. `home` (439–455) and `lookAt` (456) are
/// replaced the same way (272–273); [`default_home`] builds the one at 439
/// exactly, because a reply with no home region carries it.
fn set_default_values() -> ReplySections {
    ReplySections {
        dst: DstAnswer {
            flag: false,
            zone: None,
            fell_back: false,
        },
        stipend_since_login: "N",
        gendered: "Y",
        ever_logged_in: "Y",
        login: "false",
        // `CircuitCode` is an `int` field with no default and no
        // `SetDefaultValues` line; 251 assigns it before anything reads it.
        circuit_code: 0,
        first_name: "Test".to_owned(),
        last_name: "User".to_owned(),
        agent_access: "M",
        agent_access_max: "A",
        start_location: "last".to_owned(),
        allow_first_life: "Y",
        error_message: DEFAULT_ERROR_MESSAGE,
        error_reason: DEFAULT_ERROR_REASON,
        welcome_message: DEFAULT_WELCOME_MESSAGE.to_owned(),
        seed_capability: String::new(),
        home: default_home(),
        look_at: DEFAULT_LOOK_AT.to_owned(),
        region_x: DEFAULT_REGION_X,
        region_y: DEFAULT_REGION_Y,
        classified_categories: CLASSIFIED_CATEGORIES.to_vec(),
        session_id: Uuid::nil(),
        secure_session_id: Uuid::nil(),
        agent_id: Uuid::nil(),
        real_id: Uuid::nil(),
        initial_outfit: vec![InitialOutfit {
            folder_name: INITIAL_OUTFIT_FOLDER_NAME,
            gender: INITIAL_OUTFIT_GENDER,
        }],
        map_tile_url: String::new(),
        profile_url: String::new(),
        open_id_url: String::new(),
        search_url: String::new(),
        // `destinationsURL` and `avatarsURL` have no default: the fields are
        // null until 264–265 assign them, and a null is not text. Ferroan
        // answers the empty text, which `ToHashtable`'s conditions (573–577)
        // read as "omit the key" where the pin's null reads as "add it nil".
        destinations_url: String::new(),
        avatars_url: String::new(),
        agent_appearance_service_url: String::new(),
        currency: String::new(),
        classified_fee: DEFAULT_CLASSIFIED_FEE.to_owned(),
        max_agent_groups: DEFAULT_MAX_AGENT_GROUPS,
        sim_address: None,
        sim_port: 0,
        region_size_x: 0,
        region_size_y: 0,
        inventory_root: Vec::new(),
        inventory_skeleton: Vec::new(),
        inventory_lib_root: None,
        inventory_lib_owner: Vec::new(),
        inventory_library: Vec::new(),
        active_gestures: Vec::new(),
        global_textures: GlobalTextures::default(),
    }
}

/// The default `home` (439–455): the fallback handle and the zero `UserInfo`'s
/// position and look. The handle goes through `Util.RegionToWorldLoc(1000)`'s
/// `int.ToString()` and the six floats through `Vector3`'s `float.ToString()`,
/// which is the general spelling [`float_text`] gives; the default `lookAt`'s
/// own digits (456) are not this format's output and stay a literal.
fn default_home() -> String {
    home_text(
        DEFAULT_HOME_REGION_LOC,
        DEFAULT_HOME_REGION_LOC,
        Vector3::ZERO,
        Vector3::ZERO,
    )
}
