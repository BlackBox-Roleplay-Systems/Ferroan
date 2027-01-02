// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q970: the five first-hour steps whose doors [`super::people_travel`] left for
//! this module -- the landmark, the home, the offer, the people search and the
//! relogin.
//!
//! This file is a child of [`super`] for the reason [`super::people_travel`] is. It
//! reaches the walk's machinery -- [`super::HERE`], [`super::SLICE`],
//! [`super::Built`], [`super::Context`], [`super::Heard`], [`super::Knock`],
//! [`super::Read`], [`super::Where`], [`super::fetch_witness`] and
//! [`super::name_of_id`] -- without any of it becoming public, and the shared file
//! carries the delegation and nothing else. Five doors of five different shapes
//! rather than three of one shape between them, which is why they are a module and
//! not three more arms there.
//!
//! Three of the five spend [`super::people_travel`]'s travel machinery whole --
//! [`super::people_travel::AWAY`], [`super::people_travel::settle`],
//! [`super::people_travel::wait`], [`super::people_travel::teleport_read`] and
//! [`super::people_travel::horizontal_gap`] -- because the brief's rule for a
//! teleport step is that a teleport which refuses or lands elsewhere is never a
//! pass, and a second copy of a landing check is the one piece of it that would come
//! out subtly different. The two that move nobody -- the people search and the
//! relogin -- write their own bounded wait over the same slice, the same notes and
//! the same [`super::Read`], and return [`super::Knock::Heard`] so that
//! [`super::step_once`] runs no second wait behind them.
//!
//! * **`teleport-landmark`.** `Info.LandmarkID` is an **asset** id, not an inventory
//!   one: `LLClientView.HandleTeleportLandmarkRequest` (10709-10755 at Pin10
//!   `7dbaf74dd6`) takes a non-nil one to `m_assetService.Get(lmid.ToString())`
//!   (10717), to `FindAssetInUserAssetServer` (10724, defined 10763-10774) and then
//!   to `SendTeleportFailed("Could not find the landmark asset data")` (10730) or
//!   `("Could not read the landmark asset data")` (10743); a **nil** one is not a
//!   failure but the home request, `OnTeleportHomeRequest?.Invoke(c.m_agentId, c)` at
//!   10750. A readable one goes to `OnTeleportLandmarkRequest` (10754), wired at
//!   `EntityTransferModule.cs` 539 to `RequestTeleportLandmark` (1643-1668), whose
//!   `CompareRegionHandles` branch (1660-1664) is the same-region one and so sends
//!   `SendTeleportStart` and then `SendLocalTeleport` -- the same two packets
//!   [`super::people_travel::map`] reads. The asset is made without an upload:
//!   `InventoryAccessModule.CreateNewInventoryItem` (160-302) tests
//!   `invType == (sbyte)InventoryType.Landmark` at **205** and takes the branch to
//!   223, calling `GenerateLandmark(presence, ...)` (207, defined 304-313) for the
//!   text, `CreateAsset(name, description, assetType, data, remoteClient.AgentId)`
//!   (214) with the **request's** asset type, and `CreateNewInventoryItem` (216-222)
//!   with the **request's** folder and the new `asset.FullID`. So the door is five
//!   legs and not one: the walker walks out to [`super::people_travel::AWAY`], plants
//!   the landmark **where it stands**, walks off to [`super::HERE`] and is confirmed
//!   there, asks for the asset id it made, and has to be landed back at the planted
//!   place. `GenerateLandmark` builds the text from `presence.AbsolutePosition` (308)
//!   and its `prefix` and `suffix` are both empty in the base class (306-307; only
//!   `HGInventoryAccessModule.cs` 270 overrides them), and `RequestTeleportLandmark`
//!   teleports to `lm.Position`, the position stored in that asset
//!   (`EntityTransferModule.cs` 1660 and 1666), so the place the walker stands when it
//!   plants is the place the row witnesses. The third leg is what makes that witness
//!   worth reading: with the walker standing at the planted place, a region that
//!   answered the (65) out of the avatar's **presence** rather than out of the asset's
//!   stored position would land it where it already is and pass, and 16.97 m of
//!   confirmed walk is the least that tells the two apart. [`AWAY`] is spent for the
//!   reason [`AWAY`] is spent by the map step and not for a new one: both of the pin's
//!   position substitutions land on [`super::HERE`]'s (128, 128) column.
//! * **`teleport-home`.** `HandleSetStartLocationRequest` (9570-9594) substitutes the
//!   avatar's own X and Y for the 255.5 sentinel (9577-9590) and then hands
//!   `LocationPos`, `LocationLookAt` and `LocationID` to `OnSetStartLocationRequest`
//!   with a region handle of 0, wired at `LandManagementModule.cs` 224 to
//!   `ClientOnSetHome` (2646-2696): no land at the position or no grid user service
//!   gives `"Set Home request failed."` (2652), the allow chain at 2662-2673 gives
//!   `"You are not allowed to set your home location in this parcel."` (2695), and the
//!   write gives `"Home position set."` (2687) or a second `"Set Home request
//!   failed."` (2691). Every path sends **exactly one** alert, and it is an
//!   `AgentAlertMessage` (135) and not the 134 a death message uses, because
//!   `SendAlertToUser` (`DialogModule.cs` 84-87) calls `SendAgentAlertMessage`
//!   (3232-3244), and its slash rule at 3237-3238 is **not** inert over these six: it
//!   prepends a slash to a message that is not modal, carries neither `ALERT: ` nor
//!   `NOTIFY: ` and is not one of the two sentences the rule names itself --
//!   `"Home position set."` and `"You died and have been teleported to your home
//!   location"` -- and `SendAlertToUser` passes a literal `false` for `modal`. So the
//!   success at 2687 goes out exactly as it is written and each of the other five goes
//!   out prefixed: `"/Set Home request failed."`, `"/Set Home request failed. (User
//!   Lookup)"`, `"/Set Home request failed. (HG visitor)"`, the first again, and
//!   `"/You are not allowed to set your home location in this parcel."`. **Six
//!   sentences, two shapes on the wire.** [`HOME_SET`] is the un-prefixed one and
//!   [`home_read`] hands the wire form to the gate unaltered, which is why the gate
//!   compares against the constant and not against the sentence spelled a second time.
//!   The harness's account is the estate owner and the default parcel is the estate
//!   owner's (`LandManagementModule.CreateDefaultParcel` 312-325), so the land-owner
//!   case at 2666 lets the reference write it. The alert is therefore not the row: the
//!   row is what happens next, `TeleportLandmarkRequest` with a **nil** id, which
//!   `HandleTeleportLandmarkRequest` turns into the home request at 10750 and
//!   `EntityTransferModule.TeleportHome` (1679-1757) into a teleport to the grid user's
//!   own `HomePosition`. **No alert at all** inside the wait is a MISSING and not a
//!   FAIL: every one of the six paths sends exactly one, so a region that sent none did
//!   not answer, and the round trip behind it would own the row's answer on a home
//!   position the region never wrote. [`HOME`] is the place the walk sets home to and
//!   lands at, off the substitutions' column and not the sentinel.
//! * **`teleport-offer`.** A viewer sends an offer as `StartLure` (70), not as an
//!   instant message: `HandleStartLure` (12264-12278) loops `TargetData` and invokes
//!   `OnStartLure(Info.LureType, Utils.BytesToString(Info.Message),
//!   TargetData[i].TargetID, c)`, and `LureModule.OnStartLure` (144-190) builds
//!   `dest = Util.BuildFakeParcelID` (158-162) from the **offerer's** presence and not
//!   the target's, logs `lureType` and nothing else (164), and sends a
//!   `GridInstantMessage` in dialog `RequestTeleport` (22) or `GodLikeRequestTeleport`
//!   (25) through `m_TransferModule.SendInstantMessage` (187-188).
//!   `LLClientView.SendInstantMessage` (1167-1256) writes it with `MessageBlock.id`
//!   taking the constructor's `imSessionID` -- which is `dest`, since the
//!   `fromAgentID ^ toAgentID` at 1197-1202 runs only when the id is zero and the lure
//!   always passes one. The acceptor then sends `TeleportLureRequest` (71), read at
//!   `HandleTeleportLureRequest` (12280-12287) and handled by `OnTeleportLureRequest`
//!   (192-201), which `ParseFakeParcelID`s the lure id and calls
//!   `RequestTeleportLocation` (200). The offerer is therefore walked out to
//!   [`super::people_travel::AWAY`] first, for the reason the landmark step walks out:
//!   `dest` is built from the offerer's presence, so with both viewers at
//!   [`super::HERE`] a region that built `dest` from the **target** would send the
//!   acceptor to the same place and the row could not tell the two apart.
//!   the destination is not a fake parcel id here -- `crates/ferroan-region/src/parcel_id.rs`,
//!   `crates/ferroan-scene/src/land_id.rs` and `crates/ferroan-client/src/circuit.rs`
//!   all build one and none of the three is a dependency of this crate -- so the
//!   region in the tests answers with a constant non-nil id, and what the row
//!   witnesses is that the step **carries whatever the region answered** into the lure
//!   request rather than an id of its own.
//! * **`find-person`.** `AvatarPickerRequest` (26) → `HandleAvatarPickerRequest`
//!   (9527-9536, dispatch entry 8567) → `UserManagementModule.HandleAvatarPickerRequest`
//!   (240-247), which searches and then **always** sends `SendAvatarPickerReply`
//!   (3096-3160) -- an empty user list included, with `data[42] = 0` and
//!   `DataLength = 43` at 3106-3112. So zero rows is an answer and not silence, and the
//!   row is a [`crate::first_hour::Verdict::Fail`] and not a
//!   [`crate::first_hour::Verdict::Missing`]. The search itself is the account
//!   service's: `GetUserData` (276-323) matches `FirstName.StartsWith(q) ||
//!   LastName.StartsWith(q)` on the whole query and not per word (317), and
//!   `UserSearchWords.From` (41-42) drops words shorter than three characters and reads
//!   **more than two words as no search at all**, so the query is the observer's full
//!   name and two words, which is what a viewer sends and what the store can answer.
//! * **`log-out-in`.** `LogoutRequest` (252) → `HandleLogout` (12501-12506) →
//!   `LLUDPServer.LogoutHandler` (2021-2030), which calls `SendLogoutPacket()` at 2023
//!   (wired at 1806); `SendLogoutPacket` (`LLClientView.cs` 3414-3437) writes
//!   `AgentData.AgentID` and `SessionID` and **one** `InventoryData` block whose
//!   `ItemID` is `UUID.Zero`. The reply never reaches the inbox -- `Session::dispatch`
//!   decodes it, compares the two ids it wrote against the agent its own circuit carries
//!   and sets `logged_out` when they are the session's -- so the witness is
//!   [`crate::session::Session::logout`] and not a packet, and the step's other half is
//!   a fetch: the region that logged the viewer out has to still hold the item the
//!   landmark step planted, so the walk logs in again with [`super::enter`] and fetches
//!   [`Built::folder`] for it. **And the step is not only about the item.** The login
//!   that follows reads the saved last position out of `pinfo.LastPosition`
//!   (`LLLoginService.cs` 785-788 at Pin10) and the saved appearance out of
//!   `m_AvatarService.GetAppearance` (635), and those two are what the new session is
//!   launched with -- `ScenePresence.cs` 2451 hands the position to `MoveAgentIntoRegion`
//!   and 2496 sends the avatar's own appearance -- so the (250) and the
//!   `AvatarAppearance` that are already in the owner's inbox when [`super::enter`]
//!   returns are the region's answer to *did you put them back where they were*.
//!   **And the outfit is a third fact and not part of the look's bytes**:
//!   `AvatarFactoryModule.cs` 1344 stores the wearable list on the appearance object
//!   beside the visual parameters, and `Client_OnRequestWearables` (1275) answers a
//!   (381) out of that list four seconds later (1279) through `SendWearables` (1284),
//!   which is the only live caller of a (382) at the pin and whose one other call site
//!   is commented out at 1172 -- so a region can keep the bytes of the look and lose the
//!   shirt, and the relogin asks the new session for the list and compares the slot and
//!   the item against what Q937's clothes step proved it held. **And the position is
//!   three axes and not one**: `MoveAgentIntoRegion` (1059-1095) writes the position it
//!   was handed, a last login clamps `X` and `Y` only (`LLLoginService.cs` 786-787,
//!   `ScenePresence.cs` 1518-1533) and the one adjustment left to `Z` is the ground
//!   correction at 1549-1550, about a metre, so an arrival 500 m above the column the
//!   walker stood on is refused and the correction's own metre is not. **And the position
//!   is required and not merely compared**: a walk whose region never reported a place
//!   before the (252) went out has nothing to measure the arrival against, so the row
//!   withholds its answer on that shape the way it withholds one on a missing pair, and
//!   names the walk's own empty hand -- [`knock`] asks for the folder and the landmark
//!   and not for that. This is
//!   why the step is **last** of the five and the last knocked step whose predecessors
//!   it depends on: what was changed before it has to be there after it, and Q937's
//!   clothes step is what leaves the look to compare against.
//!
//! The order the walk does them in is the order of [`crate::first_hour::STEPS`], and
//! `log-out-in` is **last** of it at 39. Q937's `edit-shirt-save` moved from 39 to 38
//! to put it there: the relogin replaces the owner session and the shirt edit posts to
//! the capability the **first** login cached, `BunchOfCaps.cs` 246 registering a fresh
//! path and `CapsHandlers.cs` 139 removing the old POST handler, so an edit run after
//! the relogin gets an HTTP 404 before it can edit anything -- which both saved
//! recordings of 1 January 2027 show. The test at the bottom of this file holds the
//! order from the other side.
//!
//! Nothing here bounds a size of its own. Every packet is decoded by
//! `ferroan-protocol`, whose reader bounds every block against the body it was handed;
//! every string this module puts into a note -- a (135)'s text, a (254)'s author and
//! body, every row of a (28) -- is cut by [`crate::first_hour::cut_note`] when the row
//! is rendered; and the number of rows a note can name is the number in the one
//! datagram it was read from, bounded by the two picker ids `ferroan-diag` already
//! reports. The (382) the relogin now reads is scanned for one pair and not stored, so
//! the number of layers in it bounds neither a note nor an allocation --
//! [`super::q937::worn_read`] carries a listing of its own because its note names three
//! layers and [`outfit_of`] names none, only which of the four shapes the pair came
//! back as. The waits this module writes itself spend `first_hour::STEP_WAIT` and no
//! more. The three doors that travel, and `find-person` which moves nobody and so owes
//! no way back either, spend at most [`super::people_travel::SETTLE`]'s half second plus
//! four of them plus [`super::people_travel::RETURN_WAIT`]'s five: four and not two
//! because the landmark walks off the place it planted the landmark at before it asks
//! for it and has a landing leg of its own besides, and the offer awaits [`take_offer`]
//! inside itself. [`relogin`] is the fifth and the one that figure does not cover. It
//! owes no way back and spends three of them -- the logout's, the arrival's and the
//! fetch's -- and what it spends besides is
//! [`super::enter`]'s HTTP login, bounded by `login.rs`'s `REQUEST_TIMEOUT` of 90 s and
//! not by this module. That bound belongs to the shared walk and not to this door --
//! `enter` is the login every other scenario in `tools/bot` goes through, so a tighter
//! figure here would be a tighter figure for all of them -- and the login fails at once
//! in every shape this module drives, the harness naming no endpoint.

use std::cell::{Cell, RefCell};

use ferroan_protocol::msgs::{
    AgentAlertMessage, AgentMovementComplete, AgentWearablesRequest, AgentWearablesUpdate,
    AvatarAppearance, AvatarPickerReply, AvatarPickerRequest, ImprovedInstantMessage, LogoutReply,
    SetStartLocationRequest, StartLure, TeleportLandmarkRequest, TeleportLureRequest,
    agent_wearables_request, avatar_picker_reply, avatar_picker_request,
    set_start_location_request, start_lure, teleport_landmark_request, teleport_lure_request,
};
use ferroan_protocol::{IncomingPacket, Msg, field_str, str_field};
use glam::Vec3;
use uuid::Uuid;

use super::people_travel;
use super::{
    Built, Context, HERE, Harness, Heard, Knock, Read, Where, fetch_witness, first_hour_inventory,
};
use crate::first_hour::{self, Step};
use crate::scenario::{enter, region_handle};
use crate::session::{Agent, Session, SessionError};
use crate::world;

/// `AssetType.Landmark` and `InventoryType.Landmark`, both 3.
///
/// The two are the same number and not the same enum, for the reason
/// [`first_hour_inventory::ASSET_NOTECARD`] gives: the asset type is what
/// `InventoryAccessModule.CreateNewInventoryItem` tests the inventory type against
/// (`InventoryAccessModule.cs` 205 at Pin10 `7dbaf74dd6`) and what `CreateAsset`
/// stamps into the new `AssetBase.Type` (214), and the inventory type is what the item
/// carries. Neither enum is declared anywhere in the pin's own tree. The item ends up
/// holding the **asset's** type and not the inventory type anyway, because 216-222
/// hands `CreateNewInventoryItem` `asset.Type` in the `assetType` position and
/// `invType` in its own -- and the two are equal here, so which of them a reader
/// compares against is not a question the wire can answer. Ferroan records both from
/// `crates/ferroan-scene/src/landmark_asset.rs` 118 and
/// `crates/ferroan-region/src/inventory_ops_drive.rs` 1217.
const ASSET_LANDMARK: i8 = 3;
const INV_LANDMARK: i8 = 3;

/// The callback the landmark's create carries, beside the four the inventory family
/// uses and none of them.
///
/// 901-903 are the notecard, the script and the copy (`super::NOTE_CALLBACK`,
/// `super::SCRIPT_CALLBACK`, `super::COPY_CALLBACK`), and
/// [`first_hour_inventory::create_read`] matches a callback and no other, so a
/// landmark answered with one of those three would be another step's answer read by
/// the wrong step.
const LANDMARK_CALLBACK: u32 = 904;

/// What the walk names the landmark, in the "first hour \<Qid\> \<what\>" shape
/// [`super::CHAT_TEXT`], [`super::IM_TEXT`] and the four inventory steps use. The pin
/// prefixes nothing to it -- `GenerateLandmark`'s `prefix` is empty at 306 -- so the
/// name the item carries is this one.
const LANDMARK_NAME: &str = "first hour 970 landmark";

/// Where the home step sets home to.
///
/// Off [`super::HERE`]'s column and inside the region, for the reason [`AWAY`] gives:
/// the pin replaces a position failing `PositionIsInCurrentRegion` with
/// `(128, 128, 128)` and one of exactly `(128, 128, 22.5)` with the region's default
/// landing point (`EntityTransferModule.cs` 709-718), and
/// [`super::people_travel::horizontal_gap`] drops `Z`, so a home position on that
/// column would let a landing at the default point satisfy the check at 0.0 m. The
/// height is the region's anyway: `TeleportAgentWithinRegion` clamps it (726-737).
/// A test holds all three of those against [`HOME`] and against
/// [`super::people_travel::AWAY`], and the assertion below holds the region's own
/// bounds, which is the half a `f32::hypot` cannot be used for at compile time.
const HOME: Vec3 = Vec3::new(160.0, 96.0, 24.0);

const _: () = assert!(
    HOME.x > 0.0 && HOME.x < 256.0 && HOME.y > 0.0 && HOME.y < 256.0 && HOME.z > 0.0,
    "the home step's place is off the region"
);

/// The alert `ClientOnSetHome` sends when the grid write succeeded, and the one
/// sentence of the six it sends on the walk's own path.
///
/// `LandManagementModule.ClientOnSetHome` (2646-2696 at Pin10): the land lookup or a
/// missing grid user service gives `"Set Home request failed."` (2652), the allow
/// chain at 2662-2673 failing gives `"You are not allowed to set your home location in
/// this parcel."` (2695), `GetUserUUI` failing gives `"(User Lookup)"` (2678), a failed
/// `UUID.TryParse` gives `"(HG visitor)"` (2682), `SetHome` returning true gives
/// `"Home position set."` (2687) and returning false gives the first sentence again
/// (2691). The harness's account is the estate owner the parcel is owned by, so the
/// walk's own path is the last of the six and the alert the row expects is this one; a
/// region that sent any other is a wrong answer and the sentence it sent is what the
/// row carries.
///
/// Five of the six carry a slash in front of them on the wire and this one does not:
/// `SendAgentAlertMessage` (3237-3238) exempts `"Home position set."` and prefixes
/// every other non-modal message. The gate compares against this constant and not
/// against a second spelling, so each of the five prefixed forms falls to the
/// wrong-answer branch on its own.
const HOME_SET: &str = "Home position set.";

/// The text the offer carries, and the dialog byte the pin writes it in.
///
/// `InstantMessageDialog.RequestTeleport` is 22, measured and not read: the enum is
/// not declared under the pin's `Source/` and the bytes are recorded in
/// `crates/ferroan-region/src/grid_arms.rs` 152-163, where the note says so and names
/// the assembly they were measured from. `LureModule.OnStartLure` picks
/// `GodLikeRequestTeleport` (25) over it only when the offerer is an administrator
/// **and** a viewer-UI god **and** the target is not (`LureModule.cs` 168), which the
/// harness's estate-owner account is not, so 22 is the dialog and 25 is not.
const OFFER_TEXT: &str = "first hour 970 offer";
const OFFER_DIALOG: u8 = 22;

/// `Constants.TeleportFlags.ViaLure`, `Source/OpenSim.Framework/Constants.cs` 118 at
/// Pin10, and `1 << 2` is the pin's own spelling of it: the enum is the one the pin
/// declares (109-154), `ViaTelehub` is `1 << 6` at 126 and `ViaLogin` is `1 << 7` at
/// 128, so the bit is the lure's and not either of those two.
///
/// The acceptor's lure request carries it, and the pin gates on no lure flag anywhere
/// on the path -- `OnTeleportLureRequest` (192-201) passes `teleportFlags` through to
/// `RequestTeleportLocation` and reads nothing else -- so the value witnesses the step
/// and not the region's answer. Nothing reads it back off the wire either: the loopback
/// region's recorder holds the message number and the id the packet named, and the
/// (71)'s named id is the destination the offer's end-to-end test reads back, so a flag
/// beside it would be a second entry shape in a recorder that has one.
const VIA_LURE: u32 = 1 << 2;

/// The query id the people search carries, and the one the reply has to echo.
///
/// `HandleAvatarPickerRequest` (9527-9536) passes `Requestdata.QueryID` to
/// `SendAvatarPickerReply`, which writes it at offset 26 of the reply
/// (`LLClientView.cs` 3114-3120), so a reply numbered for another search is the region
/// answering a request this step never sent. Non-nil because a nil one is what every
/// other request in a walk that draws none carries, and a nil here would echo back
/// from a region that read no query id at all.
const PICKER_QUERY_ID: Uuid = Uuid::from_u128(0x970);

/// A place the offer names that is not a place.
///
/// The same fault [`super::people_travel::NO_LANDING`] refuses and not the same
/// sentence: that one is about a region landing an avatar and this is about a region
/// writing a position into a packet, so the walk is not standing anywhere near it.
const NO_OFFER_PLACE: &str = "the offer named a place that is not a finite point";

/// Why a door this module was handed is not one of its doors.
///
/// Reached by nothing: [`handled`] and [`door_of`] are the same ladder, and the test
/// at the bottom of this file holds [`HANDLED`] to it.
const NO_DOOR_HERE: &str = "Q970's module was handed a step it has no door for";

/// Why the landmark step had no folder to plant in.
const NO_FOLDER: &str = "the folder step left no folder to make the landmark in";

/// Why the relogin step had no folder to fetch after the relogin.
const NO_FOLDER_RELOGIN: &str = "the folder step left no folder to fetch after the relogin";

/// Why the relogin step had no item to fetch after the relogin.
const NO_LANDMARK: &str = "the landmark step left no item to fetch after the relogin";

/// The region logged the walker back in and sent an arrival position that is not a
/// finite point, which is the one arrival the place comparison cannot be made against.
///
/// A second copy of [`super::people_travel::NO_LANDING`] and reached by a different
/// packet: `LLClientView.MoveAgentIntoRegion` writes `m_position` from
/// `pinfo.LastPosition` and the position is clamped to the region on the way
/// (`LLLoginService.cs` 786-787 and `ScenePresence.cs` 1518-1533 at Pin10, both over
/// `X` and `Y` only), and a clamp over a non-finite input is a non-finite output --
/// `Math.Clamp` compares and a non-finite operand compares false, and the illegal-position
/// test at 1518 is `<` and `>=` -- so the position that comes back can be one of the
/// three the walk cannot compare. The guard is the same and the text is not: the
/// landing text says "landed the walker" and this one says "logged the walker back
/// in", and a row that carried the landing's words for a login would say the step
/// teleported the walker somewhere.
const NO_ARRIVAL_PLACE: &str =
    "the region logged the walker back in at a position that is not a finite point";

/// The clause every one of [`judged`]'s three outfit notes ends with.
///
/// A constant and not written three times, because the three shapes of [`Outfit`] differ
/// in what the region lost and not in where the list a (382) is built from came from, and
/// a reader comparing a red row against a red row from another run reads the same clause
/// out of both.
///
/// And as short as the sentence allows, because the walk's `row_of` cuts every row's note
/// at [`crate::first_hour::NOTE_BYTES`] and [`Outfit::OtherItem`]'s of the three already
/// carries a uuid of the region's own, 36 bytes of the 240: a byte this clause spends is
/// a byte of the note's own words the cut takes, and the cut takes them from the tail
/// -- which is where a citation sits.
const OUTFIT_APART: &str = "and `AvatarFactoryModule.cs` 1344 stores the list apart from the look";

/// The steps this module knocks on, in the walk's own order.
///
/// Read by [`handled`], which is the one question the shared walk asks of this module,
/// and held to [`door_of`] by the test at the bottom of this file. The last of the
/// three lists [`super::knock`] asks -- [`super::q937::HANDLED`] first,
/// [`super::people_travel::HANDLED`] second and this one third -- and the three are
/// disjoint: a step named in two would be delegated to the earlier and never reach
/// here, and a test in each file holds the three apart.
///
/// `log-out-in` is last of the five because it ends the session the other four run on,
/// and it is last of [`crate::first_hour::STEPS`] too: Q937's `edit-shirt-save` moved
/// from 39 to 38 to put it there, because the shirt edit posts to the capability the
/// first login cached and the relogin replaces it. The test at the bottom of this file
/// holds the order from the other side.
pub(super) const HANDLED: &[&str] = &[
    "teleport-landmark",
    "teleport-home",
    "teleport-offer",
    "find-person",
    "log-out-in",
];

/// Which door a step knocks on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Door {
    /// Walk out, plant, ask, land, walk back.
    Landmark,
    /// Set home, then ask for home with a nil landmark id, walk back.
    Home,
    /// Walk the offerer out, offer, let the acceptor take it, walk back.
    Offer,
    /// Search for the observer's name. Moves nobody.
    FindPerson,
    /// Log out and in again, then fetch. Moves nobody.
    Relogin,
}

fn door_of(id: &str) -> Option<Door> {
    match id {
        "teleport-landmark" => Some(Door::Landmark),
        "teleport-home" => Some(Door::Home),
        "teleport-offer" => Some(Door::Offer),
        "find-person" => Some(Door::FindPerson),
        "log-out-in" => Some(Door::Relogin),
        _ => None,
    }
}

pub(super) fn handled(id: &str) -> bool {
    HANDLED.contains(&id)
}

/// One step: which door it knocks on, and what the door spends.
///
/// The three travel doors are refused [`Knock::Unready`] with
/// [`people_travel::NO_HOME_REGION`] when the harness named no home region, which is
/// the standalone shape and not a run the brief asks for; the two that move nobody
/// never ask for a handle. The landmark and the relogin doors are refused when the
/// walk has nothing planted, which is the walk's own empty hand and not the region's
/// silence, and that is the difference [`Knock::Unready`] and [`Knock::Untried`] exist
/// to keep apart. Both refusals are decided in the match and not beside it, so that a
/// reader of the match can see which door each note belongs to without holding the
/// order of the guards in mind.
///
/// A door is reached through [`super::knock`], which delegates to it before
/// [`super::answers`]'s gate, so [`HANDLED`] and this ladder are the only two
/// questions the shared file asks.
pub(super) async fn knock(
    harness: &Harness,
    owner: &mut Session,
    chat: &mut Session,
    step: &'static Step,
    context: &Context,
    built: &mut Built,
) -> Knock {
    let Some(door) = door_of(step.id) else {
        return Knock::Untried(NO_DOOR_HERE);
    };
    people_travel::settle(owner, chat, built).await;
    let handle = harness
        .neighbour
        .as_ref()
        .map(|neighbour| region_handle(neighbour.home_x, neighbour.home_y));
    match (door, handle) {
        (Door::Landmark, Some(handle)) => match built.folder {
            Some(folder) => landmark(owner, chat, built, folder, handle).await,
            None => Knock::Unready(NO_FOLDER),
        },
        (Door::Home, Some(handle)) => home(owner, chat, built, handle).await,
        (Door::Offer, Some(handle)) => offer(harness, owner, chat, built, handle).await,
        (Door::FindPerson, _) => find_person(harness, owner, chat, built).await,
        (Door::Relogin, _) => match (built.folder, built.landmark) {
            (Some(folder), Some(created)) => {
                relogin(harness, owner, chat, context, built, folder, created).await
            }
            (None, _) => Knock::Unready(NO_FOLDER_RELOGIN),
            (Some(_), None) => Knock::Unready(NO_LANDMARK),
        },
        (Door::Landmark, None) | (Door::Home, None) | (Door::Offer, None) => {
            Knock::Unready(people_travel::NO_HOME_REGION)
        }
    }
}

/// The landmark step: walk out, plant, walk off, ask for the asset, land there, walk
/// back.
///
/// Five legs. The first is [`people_travel::map`]'s outbound leg over
/// [`people_travel::AWAY`] and the last is [`back`], its return; the three between them
/// are the row and the move that makes the row mean something. Leg two answers with the
/// create the inventory family already reads, through [`landmark_answer`] over
/// [`first_hour_inventory::create_read`], and it plants the landmark **where the walker
/// stands**: `GenerateLandmark` builds its text from `presence.AbsolutePosition`
/// (`InventoryAccessModule.cs` 308 at Pin10) and `RequestTeleportLandmark` teleports to
/// `lm.Position`, the position stored in that asset (`EntityTransferModule.cs` 1660 and
/// 1666). Leg three walks the walker off to [`super::HERE`] and is confirmed before leg
/// four is sent. Leg four is a (65) naming that create's asset, answered with a (64)
/// landing at [`people_travel::AWAY`] -- 16.97 m from where the walker now stands, which
/// is the whole of what leg three bought.
///
/// A nil asset refuses leg four rather than being sent: a nil `LandmarkID` is the
/// **home** request at `LLClientView.cs` 10750, so sending one would ask a different
/// question and answer it, and [`landmark_answer`] makes that refusal the leg's own
/// wrong answer. Legs three and four are both skipped when leg two never answered --
/// nothing was planted, so there is no planted place to walk off and no asset to ask
/// for -- and [`back`] is spent whether they were or not, because leg one left the
/// walker at [`AWAY`] and only leg four's landing is the row's.
///
/// **Why leg three exists, and the hole it closes.** The other legs prove the step asked
/// for the asset and not the item, that a nil asset is refused, and that the landing is
/// measured at [`AWAY`] and not at [`HERE`]. What they did not prove is that the
/// landmark points *somewhere*: the walker planted the item where it stood and stayed
/// there until it asked, so a region that answered leg four with a landing at the
/// avatar's **current** position landed it at [`AWAY`] where it already stood, and the
/// landing is compared against the place asked for and the two were equal. Moving off
/// the planted place and confirming it is what makes a current-position reply a landing
/// [`people_travel::LANDING_TOLERANCE`] refuses. The defect it catches is region-side,
/// so the loopback region grows a shape that answers out of the presence
/// ([`Landmark::WhereItStands`]) and a test that fails on it.
async fn landmark(
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
    folder: Uuid,
    handle: u64,
) -> Knock {
    let agent = owner.agent();
    let mut heard = Heard::default();

    if let Err(error) = owner
        .send(
            &world::teleport_to(agent, handle, people_travel::AWAY),
            true,
        )
        .await
    {
        return Knock::Refused(error.to_string());
    }
    let away = people_travel::wait(
        owner,
        chat,
        built,
        first_hour::STEP_WAIT,
        |packet, arrived| {
            people_travel::teleport_read(
                packet,
                arrived,
                Where::Owner,
                agent.agent_id,
                people_travel::AWAY,
            )
        },
    )
    .await;
    heard.error = away.error;
    heard.wrong = away.wrong;
    if away.answer.is_none() {
        // [`people_travel::map`] returns here with all three fields empty and the row
        // records MISSING, which is the region's silence and not the walk's: no
        // landmark was asked for and nothing went out but a teleport.
        return Knock::Heard(heard);
    }

    let want = first_hour_inventory::Create {
        callback: LANDMARK_CALLBACK,
        folder,
        source: None,
    };
    let item: Cell<Uuid> = Cell::new(Uuid::nil());
    let asset: Cell<Uuid> = Cell::new(Uuid::nil());
    // A create the circuit refused is a wrong answer and not a refusal of the step,
    // for the reason [`take_offer`] gives for the same shape: leg one answered and
    // left the walker at [`people_travel::AWAY`], so [`back`] is owed the way home
    // exactly as it is owed when the region refused a create it was sent. The two are
    // told apart by the note and by nothing else, and the note is the difference
    // between a circuit that would not write and a region that answered no.
    //
    // **No test reaches this branch or [`offer`]'s, and the reason is kept here**
    // because the branch reads as an untested one. A send is refused only when
    // `Circuit::send` returns an error, and none of those is reachable between leg
    // one and here: `TooManyUnacked` wants 256 packets unacked at once, which is
    // `MAX_UNACKED` in `ferroan-protocol`'s reliability module, and this door sends
    // four; `TooLarge` and `Split` want a packet built out of this module's own
    // constants and no answer shape changes one; and `Closed` and `Departed` want the
    // circuit closed, whose one break a test can make from outside is the region's
    // socket going away -- measured not to close it, with the peer's port gone the
    // client's next three sends and a 300 ms drive all returned `Ok`. A circuit
    // broken before the step fails leg one first and returns [`Knock::Refused`]
    // above, a shape [`run`] panics on, so what is left is an arrangement that gives
    // the door a knob it has no other use for. Recorded rather than built.
    let created = if let Err(error) = owner
        .send(
            &first_hour_inventory::create_item(
                agent,
                folder,
                LANDMARK_CALLBACK,
                LANDMARK_NAME,
                ASSET_LANDMARK,
                INV_LANDMARK,
            ),
            true,
        )
        .await
    {
        heard
            .wrong
            .get_or_insert_with(|| format!("the region refused the landmark's create: {error}"));
        Heard::default()
    } else {
        people_travel::wait(
            owner,
            chat,
            built,
            first_hour::STEP_WAIT,
            |packet, arrived| {
                landmark_answer(packet, arrived, agent.agent_id, &want, &item, &asset)
            },
        )
        .await
    };
    heard.error = heard.error.or(created.error);
    heard.wrong = heard.wrong.or(created.wrong);
    let mut moved = Heard::default();
    let mut landed = Heard::default();
    if created.answer.is_some() {
        built.landmark = Some(first_hour_inventory::Created {
            item: item.get(),
            asset: asset.get(),
        });
        // Leg three: walk off the place the landmark was planted at, and confirm it.
        // The walk is the row's precondition and not its scenery. A leg that did not
        // answer leaves the planted place unmeasured, so leg four is not sent behind
        // it: the (65) would be a question about a walk that never happened, and a
        // region answering out of the presence would answer it at the planted place
        // the walker never left.
        if let Err(error) = owner
            .send(&world::teleport_to(agent, handle, HERE), true)
            .await
        {
            moved.wrong.get_or_insert_with(|| {
                format!("the region refused the walk off the planted place: {error}")
            });
        } else {
            moved = people_travel::wait(
                owner,
                chat,
                built,
                first_hour::STEP_WAIT,
                |packet, arrived| {
                    people_travel::teleport_read(
                        packet,
                        arrived,
                        Where::Owner,
                        agent.agent_id,
                        HERE,
                    )
                },
            )
            .await;
        }
        heard.error = heard.error.or(moved.error);
        heard.wrong = heard.wrong.or(moved.wrong);
    }
    if moved.answer.is_some() {
        if let Err(error) = owner
            .send(&landmark_request(agent, asset.get()), true)
            .await
        {
            landed
                .wrong
                .get_or_insert_with(|| format!("the region refused the landmark request: {error}"));
        } else {
            landed = people_travel::wait(
                owner,
                chat,
                built,
                first_hour::STEP_WAIT,
                landing_at(agent.agent_id, people_travel::AWAY),
            )
            .await;
        }
        heard.error = heard.error.or(landed.error);
        heard.wrong = heard.wrong.or(landed.wrong);
    }
    // Leg one put the walker at [`people_travel::AWAY`] and leg three at [`super::HERE`],
    // so where [`back`] finds it depends on which legs answered: a create the region
    // never numbered, one it refused or one the circuit would not write leaves the
    // walker at [`AWAY`] with legs three and four unspent; a confirmed leg three behind
    // a landmark request the region refused, or one the circuit would not write, leaves
    // it at [`HERE`] and the walk home is a second request for the place it is already
    // at; and a leg four that answered leaves it at the planted place. [`back`] is spent
    // for all three. Only `row` changes, and `row` is leg four -- a landing the region
    // sent for the way back is not the landmark's answer.
    back(
        owner,
        chat,
        built,
        handle,
        &mut heard,
        landed.answer.is_some(),
    )
    .await;
    Knock::Heard(heard)
}

/// The home step: set home, ask for home with a nil landmark id, walk back.
///
/// Two legs and a gate, and the gate is the alert. `ClientOnSetHome` writes a row of
/// grid state and sends no packet of its own on the circuit but the alert, and the
/// alert is what the pin sends on **six** paths of which five are failures
/// (`LandManagementModule.cs` 2646-2696 at Pin10), so the sentence is the only witness
/// of the half of this step the teleport cannot say. It is spent **before** the
/// teleport and a wrong one ends the step rather than being folded into it, for the
/// reason [`back`] gives: the round trip owns the row's answer, so a wrong alert behind
/// a teleport that worked would record PASS and lose the only witness of the set-home
/// half. The walker has not moved when the gate closes, so no way back is owed either.
///
/// **The gate has three outcomes and not two.** The sentence the walk's own path sends,
/// `"Home position set."` (2687), lets the step on. Any other of the six is a wrong
/// answer and ends the step with the region's own sentence as the note. And **no alert
/// at all** ends the step too, with [`Heard`] as empty as the wait left it, so the row
/// is a [`crate::first_hour::Verdict::Missing`] and not a FAIL: the wait ran its whole
/// [`first_hour::STEP_WAIT`] and the region said nothing, which is the no-answer verdict
/// and not a verdict about a sentence. A circuit that broke on the way has already put
/// its cause in [`heard`], and `resolve` ranks an error above an answer, so the third
/// shape is a FAIL carrying its cause. Writing a wrong answer over the silence -- which
/// is what this step did before -- bought a FAIL out of a region that never answered,
/// and a MISSING is the one verdict a gaps line excuses.
///
/// The teleport leg is [`landmark_request`] with a nil id, which is
/// `HandleTeleportLandmarkRequest`'s home request at 10750, and the region resolves
/// the home from its own grid user -- so no region handle is needed for the leg and
/// [`HOME`] is only the place the walk asked for it to be set to.
///
/// `modal` is not read off the alert. `SendAlertToUser` (`DialogModule.cs` 84-87)
/// passes a literal `false` and `ClientOnSetHome` has one path to it, so there is no
/// region that could send the other and no decision to witness.
async fn home(owner: &mut Session, chat: &mut Session, built: &mut Built, handle: u64) -> Knock {
    let agent = owner.agent();
    let mut heard = Heard::default();

    let request = SetStartLocationRequest {
        agent_data: set_start_location_request::AgentData {
            agent_id: agent.agent_id,
            session_id: agent.session_id,
        },
        start_location_data: set_start_location_request::StartLocationData {
            // Not read: `HandleSetStartLocationRequest` (9570-9594 at Pin10) takes the
            // position, the look-at and `LocationID` off the packet and hands them to
            // `OnSetStartLocationRequest` with a region handle of 0, and
            // `ClientOnSetHome`'s body never reads the id it arrives as.
            sim_name: Vec::new(),
            location_id: 0,
            location_pos: HOME,
            location_look_at: Vec3::X,
        },
    };
    if let Err(error) = owner.send(&request, true).await {
        return Knock::Refused(error.to_string());
    }
    let seen: Cell<Option<String>> = Cell::new(None);
    let set = people_travel::wait(
        owner,
        chat,
        built,
        first_hour::STEP_WAIT,
        |packet, arrived| home_read(packet, arrived, Where::Owner, agent.agent_id, &seen),
    )
    .await;
    heard.error = set.error;
    heard.wrong = set.wrong;
    let alert = seen.into_inner();
    match alert.as_deref() {
        Some(HOME_SET) => {}
        Some(text) => {
            heard.wrong.get_or_insert(if text.is_empty() {
                people_travel::NO_ALERT_TEXT.to_string()
            } else {
                text.to_string()
            });
        }
        None => {
            // No alert at all inside the wait, which is the region's silence and not a
            // door it left closed: [`ClientOnSetHome`] sends exactly one on every one of
            // its six paths, so a region that sent none did not answer, and a wait that
            // ran its whole [`first_hour::STEP_WAIT`] with nothing in it is the one shape
            // [`super::resolve`] reads as MISSING. The step ends here rather than going
            // on to the round trip that would own the row's answer, because the nil
            // landmark request behind it can succeed on a region that never wrote the
            // home position -- [`HOME`] is what the walk asked for and not what the
            // region stored, and a stale home from an earlier run lands the walker
            // somewhere and passes.
            //
            // A circuit that broke on the way has already put its cause in [`heard`],
            // and `resolve` ranks an error above an answer, so that third shape is a FAIL
            // carrying its cause and not this one.
            return Knock::Heard(heard);
        }
    }
    if heard.wrong.is_some() {
        // The gate. The alert is the step's own witness of the set-home half and the
        // round trip behind it would own the row's answer, so a step that got this far
        // with a wrong sentence is over: the walker has not moved, [`back`] is not
        // owed, and the region's own sentence is the note.
        return Knock::Heard(heard);
    }

    if let Err(error) = owner
        .send(&landmark_request(agent, Uuid::nil()), true)
        .await
    {
        heard
            .wrong
            .get_or_insert_with(|| format!("the region refused the home request: {error}"));
        return Knock::Heard(heard);
    }
    let landed = people_travel::wait(
        owner,
        chat,
        built,
        first_hour::STEP_WAIT,
        landing_at(agent.agent_id, HOME),
    )
    .await;
    heard.error = heard.error.or(landed.error);
    heard.wrong = heard.wrong.or(landed.wrong);
    if landed.answer.is_none() {
        // Leg three is the only leg of this step that moves the walker, and it did
        // not, so the walker is still standing at [`super::HERE`] where the set-home
        // leg left it and owes no way back. The alert leg above has already recorded
        // which of the six sentences of `ClientOnSetHome` the region sent, which is
        // the half of this step that the teleport cannot say.
        return Knock::Heard(heard);
    }
    // The alert leg owns the half of the step the teleport cannot say; [`back`] owns
    // the round trip, and `row` is true because the leg that answered is the leg the
    // row records.
    back(owner, chat, built, handle, &mut heard, true).await;
    Knock::Heard(heard)
}

/// The four facts the offer step needs from the offerer, and the place it stands in.
///
/// Bundled rather than passed as four more arguments, which [`offer_read`] would take
/// alongside the packet, the circuit it arrived on and the cell carrying the
/// destination out.
#[derive(Clone)]
struct Offer {
    from: Uuid,
    to: Uuid,
    name: String,
    at: Vec3,
}

/// The offer step: walk the offerer out, offer, let the acceptor take it, walk back.
///
/// Four legs and one witness, and the witness is leg three's landing. Leg one is
/// [`people_travel::map`]'s outbound leg over [`people_travel::AWAY`], and it is
/// load-bearing rather than scenic: `LureModule.OnStartLure` builds `dest` from the
/// **offerer's** presence (158-162), so with the offerer at [`AWAY`] and the acceptor
/// at [`super::HERE`] a region that built `dest` from the target would send the
/// acceptor 16.97 m off the place asked for and
/// [`people_travel::LANDING_TOLERANCE`] would refuse it. With both viewers at
/// [`HERE`] the hole is invisible, which is why the map step's place is spent here and
/// not a place of this module's own.
///
/// Leg two reads the (254) on the **acceptor's** circuit, because
/// `MessageTransferModule.SendInstantMessage` sends to `toAgentID`'s client and
/// `LureModule.OnStartLure` hands it the message (187-188). Leg three is [`take_offer`],
/// the acceptor's (71) carrying whatever `dest` leg two answered with, and its (64) is
/// the row's answer. [`back`] walks the offerer home and the acceptor does not: nothing
/// after step 18 reads the observer's place, and a walk back for both would spend
/// another [`people_travel::RETURN_WAIT`] on a fact no later step consults. The offerer
/// is walked home whether or not leg two or leg three was answered, because leg one
/// left it at [`AWAY`] and the next step starts from there.
async fn offer(
    harness: &Harness,
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
    handle: u64,
) -> Knock {
    let offerer = owner.agent();
    let acceptor = chat.agent();
    let offer = Offer {
        from: offerer.agent_id,
        to: acceptor.agent_id,
        name: format!("{} {}", harness.owner.first_name, harness.owner.last_name),
        at: people_travel::AWAY,
    };
    let mut heard = Heard::default();

    if let Err(error) = owner
        .send(
            &world::teleport_to(offerer, handle, people_travel::AWAY),
            true,
        )
        .await
    {
        return Knock::Refused(error.to_string());
    }
    let away = people_travel::wait(
        owner,
        chat,
        built,
        first_hour::STEP_WAIT,
        |packet, arrived| {
            people_travel::teleport_read(
                packet,
                arrived,
                Where::Owner,
                offerer.agent_id,
                people_travel::AWAY,
            )
        },
    )
    .await;
    heard.error = away.error;
    heard.wrong = away.wrong;
    if away.answer.is_none() {
        return Knock::Heard(heard);
    }

    let request = StartLure {
        agent_data: start_lure::AgentData {
            agent_id: offerer.agent_id,
            session_id: offerer.session_id,
        },
        info: start_lure::Info {
            // Logged and read by nothing else on the path: `OnStartLure` receives it as
            // `lureType` and writes it into one debug line (164).
            lure_type: 0,
            message: str_field(OFFER_TEXT),
        },
        target_data: vec![start_lure::TargetData {
            target_id: offer.to,
        }],
        omitted_trailing_blocks: 0,
    };
    let dest: Cell<Uuid> = Cell::new(Uuid::nil());
    // The same shape as [`landmark`]'s create and for the same reason, and the reason
    // [`take_offer`] is its own function and not three statements at the end of this
    // one: leg one answered and left the offerer at [`people_travel::AWAY`], so a
    // `return` here would leave it there with no way back and the step after this one
    // would start from [`AWAY`]. Neither this branch nor [`landmark`]'s is reached by a
    // test, for the reason [`landmark`]'s comment gives.
    let offered = if let Err(error) = owner.send(&request, true).await {
        heard
            .wrong
            .get_or_insert_with(|| format!("the region refused the offer: {error}"));
        Heard::default()
    } else {
        people_travel::wait(
            owner,
            chat,
            built,
            first_hour::STEP_WAIT,
            |packet, arrived| offer_read(packet, arrived, Where::Chat, &offer, &dest),
        )
        .await
    };
    heard.error = heard.error.or(offered.error);
    heard.wrong = heard.wrong.or(offered.wrong);
    // The silence a region with no arm for the (70) leaves is left as [`Heard`]'s
    // emptiness and not written up as a wrong answer, and the live run of 1 January
    // 2027 is what proved it. That run recorded this step FAIL under a verdict whose
    // own legend reads "the region answered, and it is not this" while the note beside
    // it said the acceptor was given no instant message at all -- a note contradicting
    // the verdict it sat under. `resolve` gives MISSING to the one wait that ran its
    // whole [`first_hour::STEP_WAIT`] with no failure and no reply, which is exactly
    // what happened, and a MISSING is the one verdict a gaps line excuses: the door is
    // Q863's, which has `StartLure` (70) and landed the `TeleportLureRequest` (71) the
    // acceptor answers with. Writing a wrong answer here would have taken that door
    // away from the item that owns it. The wrong-circuit shape does **not** land in the
    // same place as that silence, and the difference is the packet: [`offer_read`]
    // hands a (254) on the offerer's circuit to [`misrouted`], which recognizes this
    // request's invitation and reports the routing, so the acceptor is left with
    // nothing **and** the row carries a wrong answer, while a region with no arm for
    // the (70) leaves the wait empty and the row a MISSING.
    // [`first_hour::Verdict::Fail`] is earned on this step by a misrouted invitation,
    // by a (254) that arrives and is not the pin's, by a refused send and by a landing
    // off the place leg two answered with.
    //
    // [`take_offer`] is spent only when the offer came back, because a (71) carrying
    // the nil lure id leg two would have answered with is a question the pin never
    // asks; [`back`] is spent whether it was or not, because leg one left the offerer
    // at [`people_travel::AWAY`] either way. `row` is leg three for the same reason it
    // is in [`landmark`]: the acceptor's landing is this step's answer and the
    // offerer's way back is not.
    let mut taken = Heard::default();
    if offered.answer.is_some() {
        taken = take_offer(owner, chat, built, dest.get()).await;
        heard.error = heard.error.or(taken.error);
        heard.wrong = heard.wrong.or(taken.wrong);
    }
    back(
        owner,
        chat,
        built,
        handle,
        &mut heard,
        taken.answer.is_some(),
    )
    .await;
    Knock::Heard(heard)
}

/// Leg three of [`offer`]: the acceptor takes the offer, and this leg's (64) is the row.
///
/// Its own function and not three statements at the end of [`offer`], because the
/// offerer has already walked out to [`people_travel::AWAY`] by the time it is spent
/// and a `return` out of [`offer`] anywhere past that would leave the offerer there
/// with no way back. The leg hands its [`Heard`] back and [`offer`] decides; a send the
/// circuit refused is the leg's own wrong answer and not a refusal of the step, for the
/// reason [`super::people_travel`] gives for the same shape there.
async fn take_offer(
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
    dest: Uuid,
) -> Heard {
    let acceptor = chat.agent();
    let lure = TeleportLureRequest {
        info: teleport_lure_request::Info {
            agent_id: acceptor.agent_id,
            session_id: acceptor.session_id,
            lure_id: dest,
            teleport_flags: VIA_LURE,
        },
    };
    if let Err(error) = chat.send(&lure, true).await {
        return Heard {
            wrong: Some(format!(
                "the circuit refused the acceptor's lure request: {error}"
            )),
            ..Default::default()
        };
    }
    people_travel::wait(
        owner,
        chat,
        built,
        first_hour::STEP_WAIT,
        |packet, arrived| {
            people_travel::teleport_read(
                packet,
                arrived,
                Where::Chat,
                acceptor.agent_id,
                people_travel::AWAY,
            )
        },
    )
    .await
}

/// The people search: ask for the observer's name and read the reply.
///
/// One leg, and the query is the observer's **full name** rather than either word of
/// it. `UserSearchWords.From` (`OpenSim.Data/UserSearchWords.cs` 41-42 at Pin10)
/// splits the query, drops every word shorter than three characters and reads **more
/// than two words as no search at all**, so a single word can be dropped before it
/// reaches the store and three words are a refusal; two words match
/// `FirstName like 'w0%' OR LastName like 'w1%'` through
/// `UserAccountServicesConnector.GetUsers` (133-196) and
/// `UserManagementModule.GetUserData` (276-323), whose own match at 317 is the whole
/// query and not a word of it.
///
/// The answer is a (28) whose rows include the observer's principal id, and a wrong
/// answer naming every row it answered with rather than a count: a count says the
/// search found somebody and not who, which is the whole of the row.
async fn find_person(
    harness: &Harness,
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
) -> Knock {
    let agent = owner.agent();
    let want = harness.chat.principal_id;
    let request = AvatarPickerRequest {
        agent_data: avatar_picker_request::AgentData {
            agent_id: agent.agent_id,
            session_id: agent.session_id,
            query_id: PICKER_QUERY_ID,
        },
        data: avatar_picker_request::Data {
            name: str_field(&format!(
                "{} {}",
                harness.chat.first_name, harness.chat.last_name
            )),
        },
    };
    if let Err(error) = owner.send(&request, true).await {
        return Knock::Refused(error.to_string());
    }
    let heard = people_travel::wait(
        owner,
        chat,
        built,
        first_hour::STEP_WAIT,
        |packet, arrived| picker_read(packet, arrived, Where::Owner, agent.agent_id, want),
    )
    .await;
    Knock::Heard(heard)
}

/// The relogin step: log out, log in again, fetch the item the landmark step planted,
/// and -- between the logout and the fetch -- be told where and in what look the
/// region put the walker when it logged it back in.
///
/// **The position and the outfit are the third and fourth halves and not a second
/// look at the item**, which is what the parent row asks for at `WORK_QUEUE.md` 1138:
/// position, outfit and inventory. `LLUDPServer.LoginHandler` reads the saved last
/// position out of `pinfo.LastPosition` (`LLLoginService.cs` 785-788 at Pin10) and the
/// saved appearance out of `m_AvatarService.GetAppearance` (635), and those two are
/// what the new session is launched with: `ScenePresence.cs` 2451 calls
/// `MoveAgentIntoRegion(m_scene.RegionInfo, AbsolutePosition, look)` and 2496 sends the
/// avatar's own `AvatarAppearance`, so the (250) carries the saved position and the
/// appearance carries the saved look. A region that logged the walker back in at the
/// region's own landing point, or restored the default outfit, still answers the (252),
/// still holds the item, and would pass a step that only checked the item. Both
/// packets are **already in the owner's inbox** when [`enter`] returns `Ok`, because
/// `Session::run_until_ready` (`tools/bot/src/session.rs` 290-334) does not return
/// without one and `dispatch` does not drop it -- the same pair
/// [`super::super::require_avatar`] waits eight seconds for and
/// [`super::super::run_login_observed`] reads out of `poll_inbox` the instant `enter`
/// is `Ok`. So this wait costs no wire time on a region that answered.
///
/// The logout is not a packet this module reads. `Session::logout`
/// (`tools/bot/src/session.rs` 406-420) sends the (252), pumps until `Session::dispatch`
/// has seen the (253) and set `logged_out`, and returns; a `LogoutReply` is one of the
/// two packets `dispatch` does not push into the inbox (599-729), so there is nothing
/// to slice and no [`super::Read`] to write.
///
/// A decodable (253) is not yet this session's acknowledgement, and `dispatch` says so
/// rather than the step: `SendLogoutPacket` writes the departing agent and session at
/// `LLClientView.cs` 3425-3426, and the arm compares both against the agent its own
/// circuit carries before setting `logged_out`. The two viewers the walk logs in share
/// a region, so a reply naming the other one is a real packet on the wire and no
/// acknowledgement for the session being closed -- and a step that read any decodable
/// reply as its own would go on to a login and a fetch and record a row the region had
/// never answered for. Everything the four halves can each go wrong is folded by
/// [`relogin_row`], which is a pure function and has a test per case, because three of
/// the four halves need a login server and a loopback region between them.
///
/// **Nothing is compared that the walk does not hold.** [`Built::walker`]'s `at` is the
/// region's own last report of the walker's position, [`Built::look`] is what Q937's
/// `change-clothes` proved the region had stored and [`Built::worn`] the slot and item
/// it proved it had worn in that slot, and a walk whose clothes step never answered has
/// none of the three. The first two comparisons are therefore skipped on their own when
/// their value is missing, and the row says which it compared -- which is why the fold
/// is handed a [`Restored`] and not a boolean: a PASS has to name what it witnessed and
/// not only that it witnessed something, and a missing value that turned into a FAIL
/// would turn an upstream `change-clothes` failure into this step's failure, the way
/// [`Built::moved`] is already coupled to the build step and run the wrong direction.
/// **A skipped comparison and an earned PASS are not the same thing, and two of the three
/// are now asked for.**
/// **The third is not skipped and cannot be**, which is the review's first FIX: the
/// review reproduced a PASS on a position, a successful fetch and no outfit of the
/// walk's own, and a region can keep the bytes of the look and lose the shirt since
/// `AvatarFactoryModule.cs` 1344 stores the two apart. A missing pair therefore
/// withholds the answer rather than narrowing the claim, and [`relogin_row`] names the
/// walk's own empty hand and not the region's silence, because the clothes step is
/// thirty-four steps upstream of this one. The wait still asks for **both** arrival
/// packets on either shape, because an arrival the region never sent is not a fact about
/// the look and [`super::super::require_avatar`] asks for the same pair over eight
/// seconds, and asks for the (382) as a third when the pair is held -- sent **before**
/// the wait and not from inside its reader, which is an `Fn` and cannot send.
/// **The first is skipped and still asked for**, which is this round's FIX: the walk with
/// no reported position took the remaining two comparisons and, with the look and the
/// pair matching, a PASS whose own note said the region had reported no place to compare.
/// It still withholds rather than fails the walk -- [`knock`] asks for the folder and the
/// landmark and not for a position, so a step upstream that missed its own report leaves
/// the walk here with none, in the same thirty-four steps -- and the look alone stays a
/// skipped comparison the row claims, which is the asymmetry the two reviews leave
/// between them.
///
/// The relogin is skipped when the logout was not answered, because a session whose
/// circuit never got a reply is not one worth logging in over, and the arrival and the
/// fetch are both skipped when the logout was not answered **or** the relogin failed,
/// because there is no session to read an arrival off or fetch with. Both are recorded
/// as a circuit failure and not as silence.
///
/// The guards are nested inside the logout's and not written beside it as
/// `matches!(logout, Logout::Answered) && reenter.is_ok()`, because `reenter` is only
/// ever written inside that branch: a flat second guard reads `Ok(())` on the two
/// shapes that never logged in and spends [`fetch_witness`]'s own
/// [`first_hour::STEP_WAIT`] on a session with no circuit, to be thrown away by the
/// fold's first two arms. Nested, the two skips cannot drift apart again.
///
/// **The arrival is read before the fetch and not after**, and the order is load-bearing
/// rather than tidy: [`fetch_witness`] drives both circuits through
/// [`super::super::drive_both`], which polls both inboxes and keeps only what
/// [`Built::walker`] and [`Built::known`] note, so a fetch that ran first would drain
/// the (250) and the `AvatarAppearance` and leave the arrival wait nothing to compare.
async fn relogin(
    harness: &Harness,
    owner: &mut Session,
    chat: &mut Session,
    context: &Context,
    built: &mut Built,
    folder: Uuid,
    created: first_hour_inventory::Created,
) -> Knock {
    // All three values are read out of the walk before the (252) goes out and not after
    // the new session is up, because [`people_travel::slice`] notes every packet it
    // reads into `built.walker`, and the arrival packets the region sends the new
    // session are exactly the packets that would overwrite the position the walk's last
    // report held.
    let was = Restored {
        place: built.walker.at,
        look: built.look.clone(),
        worn: built.worn,
    };
    let logout = match owner.logout(first_hour::STEP_WAIT).await {
        Ok(()) => Logout::Answered,
        Err(SessionError::Timeout(_)) => Logout::Silent,
        Err(error) => Logout::Broken(error.to_string()),
    };
    let mut reenter = Ok(());
    let mut restored = Heard::default();
    let mut fetched = Heard::default();
    if matches!(logout, Logout::Answered) {
        match enter(&context.http, harness, &harness.owner, "last").await {
            Ok((session, _reply)) => *owner = session,
            Err(error) => reenter = Err(error),
        }
        if reenter.is_ok() {
            // The new session's own ids and not the departing one's: a region that
            // answered the (250) with the session it was closing is the region reporting
            // the logout and not the login, and the walk has already been told about
            // that session. `agent` is copied out because the reader is an `Fn` and the
            // circuit it reads belongs to `owner`, which the borrow of `built` needs.
            let agent = owner.agent();
            let seen = Arrived::default();
            // The (381) goes out **before** the wait and not from inside its reader, for
            // one mechanical reason and one worth of its own: a reader is an `Fn` and
            // cannot send, and the pin answers one four seconds after it
            // (`AvatarFactoryModule.cs` 1279), so asking before the wait would not have
            // saved a byte of the wait and asking from inside it would have needed a
            // second circuit borrow. It goes out only when the walk holds a pair to
            // compare the answer against, since [`relogin_row`] withholds the answer on
            // that shape in any case and a listing with nothing to compare it to is a
            // listing the row cannot use. The presence the pin looks up four seconds
            // later is there by now: `Session::run_until_ready` does not return without a
            // fresh (250) for this agent and session on this circuit, and the (250) is
            // written by `MoveAgentIntoRegion` off a presence `GetScenePresence` (1281)
            // has already found.
            let mut refused = None;
            if was.worn.is_some() {
                let request = AgentWearablesRequest {
                    agent_data: agent_wearables_request::AgentData {
                        agent_id: agent.agent_id,
                        session_id: agent.session_id,
                    },
                };
                if let Err(error) = owner.send(&request, true).await {
                    refused = Some(error.to_string());
                }
            }
            restored = people_travel::wait(
                owner,
                chat,
                built,
                first_hour::STEP_WAIT,
                |packet, arrived| restored_read(packet, arrived, Where::Owner, agent, &was, &seen),
            )
            .await;
            // A wait that ends on its deadline says nothing about **which** of the three
            // facts it was waiting for, and the fold's own silent arm would then describe
            // it as one it knew the answer to. See [`name_the_silence`].
            name_the_silence(&mut restored, was.worn, &seen);
            // A circuit that refused the send is a circuit the wait drove too, and
            // [`people_travel::slice`] records the failure it hits. See [`stood_in`].
            stood_in(&mut restored, refused);
            let want = first_hour_inventory::Shown::Present(created.item);
            fetched = fetch_witness(context, owner, chat, built, folder, &want).await;
        }
    }
    Knock::Heard(relogin_row(logout, reenter, restored, &was, fetched))
}

/// What the logout returned.
enum Logout {
    /// The (253) naming this agent and session arrived, and the circuit is closed.
    Answered,
    /// The circuit drove to the deadline and no (253) naming this session came -- either
    /// none at all, or one naming another viewer's session, which `dispatch` drops
    /// before this half sees it.
    Silent,
    /// The circuit itself broke.
    Broken(String),
}

/// The row the relogin step says, out of its four halves.
///
/// Split out of [`relogin`] so that every shape below can be read without a login
/// server: the fold is the whole of the step's reasoning, and the two halves it drives
/// -- the arrival and the fetch -- are the two this file's loopback region cannot reach,
/// because `harness_with_neighbour` names no login endpoint and [`enter`] fails with
/// "http: error sending request" before either runs. The three driven relogin tests
/// below witness the logout half over a real circuit and nothing past it.
///
/// A silent logout is a [`crate::first_hour::Verdict::Missing`] -- no answer within
/// [`first_hour::STEP_WAIT`] s -- and it is the one shape a gaps line could excuse,
/// which is right: the region that never sends a (253) is a region that did not answer.
/// A broken logout and a failed relogin are both a circuit failure and both carry the
/// cause, though [`super::resolve`] prefixes the second with "the circuit failed" and a
/// failed login is not one, which is an imperfect prefix and not an imperfect note. The
/// silent and broken arms return before either driven half is read, and [`relogin`] does
/// not run them on those two shapes at all, so what they discard is the default and not
/// a spent wait.
///
/// **The two driven halves then give four shapes and not two**, and the third of them is
/// the one the review asked for. Both answering is a PASS naming the message the step's
/// witness is -- `LogoutReply`'s own name, since the reply is not in the inbox for
/// [`super::name_of_id`] to be handed a packet of -- and what the walker came back as,
/// out of [`Restored::claims`]. The fetch not showing the item is a wrong answer for the
/// reason [`super::fetch_witness`] gives: the write may not have landed yet.
///
/// **The arrival not answering while the fetch does is a wrong answer and not a PASS**,
/// and it is the shape a fold reading only the fetch could not see: the region logged
/// the viewer out, still holds the item, and never told the walker where it put them or
/// what it was wearing. That is the hole [`Restored`] exists to close, and closing it in
/// the fold rather than in [`restored_read`] is what makes it testable without a login
/// server. Both silent is a wrong answer naming both.
///
/// **And the arrival answering is not a PASS either**, which is the review's second FIX:
/// the fold's first arm asked two questions and the arrival's answer was one of them, so
/// a row could record a PASS on a position, a successful fetch and no evidence of the
/// outfit at all. The review reproduced that verdict and the test below expected the
/// success message for that case before the fix went in. The third axis is whether
/// [`Restored::worn`] holds a pair, and a walk with no pair takes the wrong answer
/// instead -- [`super::q937::clothes`] is what sets it and the relogin at 39 is
/// thirty-four steps later, so the missing pair is the walk's own empty hand and not the
/// region's silence, and the note says which of the two it is. Pin10 keeps the wearable
/// list apart from the visual parameters (`AvatarFactoryModule.cs` 1344) and answers a
/// (381) out of that list (1284), so the look's bytes and the worn pair are two facts
/// and a row claims only the one it compared.
///
/// **And the arrival answering is not a PASS on a walk with no place either**, which is
/// the same hole read from the first axis: [`judged`] skips the place comparison when
/// [`Restored::place`] holds nothing, so a walk whose region never reported a position
/// before the (252) went out was awarded a PASS on the look and the outfit alone. The
/// review reproduced that verdict with an arrival at (128, 128, 524), matching visual
/// parameters, the correct shirt slot and item and a successful inventory fetch, and the
/// row's own note said "the region having reported no place to compare" while its verdict
/// said PASS. Nothing stops the walk reaching the door without one -- [`knock`] asks for
/// the folder and the landmark and not for that, and a step upstream that missed its own
/// position report carries on -- and `LLLoginService.cs` 785 reads the saved last
/// position out of `pinfo.LastPosition` on the branch a last login takes, with
/// `ScenePresence.cs` 2451 sending it, so the hole is the walk's own empty hand again
/// and not the region's silence. The note names that hand the way the withheld pair's
/// does.
///
/// Two axes therefore sit in the fold and not in [`Restored::claims`], and that function
/// keeps its four sentences over the two values it was built for: on the arms where one
/// is withheld the note below says so, and on the arm where all three are held the PASS
/// names the slot beside the claim. A third and a fourth axis inside [`Restored::claims`]
/// would have grown its sentences from four to sixteen to say, on those arms, what the
/// arms themselves say -- and the two place-less sentences used to carry the reason in
/// their own words, which is now the place arm's, so the arm no longer composes the same
/// missing fact twice.
///
/// **Every one of the six notes below has to survive [`crate::first_hour::NOTE_BYTES`]**,
/// and the bound is the reason two of them say less than they could and none of them
/// quotes a uuid. [`super::resolve`] opens a lone wrong answer with 41 bytes of head and a
/// PASS with 20, and [`super::row_of`] cuts the composed note at 240, keeping a note of
/// exactly 240 whole -- so a wrong answer has 199 bytes of its own and a PASS 220.
/// [`Restored::claims`] runs to 64 characters over its four sentences and that widest one
/// is what each arm is measured against, in `every_fold_note_survives_the_rows_bound`
/// below as well as here: a uuid is 36 bytes and [`super::fetch_witness`]'s answer is 59,
/// so a note carrying the claims sentence and the fetch's own words composes to 258 and
/// the walk records it cut with the tail -- the reason -- gone. The five wrong arms name
/// the walk's item the way [`judged`]'s three outfit notes do, "the item the walk held",
/// and the pin's citation for the withheld arm stays in this paragraph and in
/// [`OUTFIT_APART`], where no cut can take it. What the fetch answered is therefore
/// matched and not quoted: [`super::fetch_witness`] writes the sentence
/// [`first_hour_inventory::describe`] gives for the witness it was handed, and the row
/// already says which item it is looking for.
fn relogin_row(
    logout: Logout,
    reenter: Result<(), String>,
    restored: Heard,
    compared: &Restored,
    fetched: Heard,
) -> Heard {
    let mut heard = Heard::default();
    match logout {
        Logout::Answered => {}
        Logout::Silent => return heard,
        Logout::Broken(error) => {
            heard.error = Some(error);
            return heard;
        }
    }
    if let Err(error) = reenter {
        heard.error = Some(error);
        return heard;
    }
    heard.error = heard.error.or(restored.error).or(fetched.error);
    // Both, and not the arrival's alone: `fetch_witness` writes an error or an answer
    // and never a wrong answer -- a listing that does not show the witness falls
    // through to its deadline with all three fields empty, which is why the (None, _)
    // arms below build the wrong answer themselves. Merging is the shape that survives
    // that changing.
    heard.wrong = heard.wrong.or(restored.wrong).or(fetched.wrong);
    let name = super::name_of_id(LogoutReply::ID);
    match (
        restored.answer,
        compared.place.is_some(),
        compared.worn,
        fetched.answer,
    ) {
        (Some(_), true, Some((slot, _)), Some(_)) => {
            heard.answer = Some(format!(
                "{name}, the walker came back {}, with the item it had on in wearable type \
                 {slot}, and the fetch shows the walk's item",
                compared.claims()
            ));
        }
        (Some(_), false, _, _) => {
            heard.wrong.get_or_insert_with(|| {
                format!(
                    "the region answered {name}, the walker came back {}, and the walk holds no \
                     place of its own to compare the arrival against",
                    compared.claims()
                )
            });
        }
        (Some(_), true, None, Some(_)) => {
            heard.wrong.get_or_insert_with(|| {
                format!(
                    "the region answered {name}, the walker came back {}, and the walk holds no \
                     worn outfit to compare against",
                    compared.claims()
                )
            });
        }
        (Some(_), _, _, None) => {
            heard.wrong.get_or_insert_with(|| {
                format!(
                    "the region answered {name}, the walker came back {}, and the fetch does not \
                     show the item the walk held",
                    compared.claims()
                )
            });
        }
        (None, _, _, Some(_)) => {
            heard.wrong.get_or_insert_with(|| {
                format!(
                    "the region answered {name}, the fetch shows the item the walk held, and the \
                     new session sent neither an arrival position nor an arrival look in the wait"
                )
            });
        }
        (None, _, _, None) => {
            heard.wrong.get_or_insert_with(|| {
                format!(
                    "the region answered {name}, the fetch does not show the item the walk held, \
                     and the new session sent neither an arrival position nor an arrival look in \
                     the wait"
                )
            });
        }
    }
    heard
}

/// What the walk held before it logged out, and what the new session was sent when it
/// came back.
///
/// The two halves are the same facts, one of them read before the (252) and the other
/// off the packets the region sends on arrival, which is what makes a comparison possible
/// at all. `LLLoginService.cs` 785-788 reads the saved last position out of
/// `pinfo.LastPosition` and 635 reads the saved appearance out of
/// `m_AvatarService.GetAppearance`, and `ScenePresence.cs` 2451 hands the first to
/// `MoveAgentIntoRegion` and 2496 sends the second as the avatar's own appearance, so
/// what the walk held and what the new session is sent are both the region's saved
/// values -- the position clamped on `X` and `Y` and raised on `Z` under the ground
/// (`LLLoginService.cs` 786-787, `ScenePresence.cs` 1518-1533 and 1549-1550, and
/// [`judged`] for what follows from that) and the look as `AvatarFactoryModule.cs` 238
/// left it on the object 267 saves.
struct Restored {
    /// The position the region last reported for the walker, `None` when it never
    /// reported one.
    ///
    /// **Required for the row's answer, and not a third skipped comparison.** [`judged`]
    /// still skips the place comparison on that shape and measures what it can, but
    /// [`relogin_row`] withholds the answer, for the reason it withholds one on a missing
    /// [`Restored::worn`]: the position is the first of the three facts the row compares,
    /// a walk that never heard one before the (252) has nothing to measure the arrival
    /// against, and `LLLoginService.cs` 785 reads that position out of
    /// `pinfo.LastPosition` on the branch a last login takes -- so the hole is the walk's
    /// own empty hand and not the region's silence. [`Built::walker`]'s `at` is what fills
    /// it, and [`knock`] asks for the folder and the landmark beside it and not for that,
    /// so a step upstream that missed its own position report leaves the walk here with
    /// none and the walk carries on.
    place: Option<Vec3>,
    /// The visual parameters [`super::q937::clothes`] proved the region had stored,
    /// `None` when the clothes step's rebroadcast never answered and the walk's
    /// comparison of looks is skipped.
    look: Option<Vec<u8>>,
    /// The wearable slot and the item the same step's first probe proved the region had
    /// stored, `None` when that probe never answered and the row's claim of a restored
    /// outfit is withheld.
    ///
    /// **Required, and not a third skipped comparison.** The two fields above are both
    /// skipped when the walk holds nothing and [`judged`] measures what it can; this one
    /// is asked for, because [`Built::look`] is the appearance's visual parameters and
    /// Pin10 stores the wearable list **apart** from them -- `AvatarFactoryModule.cs`
    /// 1344 assigns `sp.Appearance.Wearables` out of the merge and
    /// `LLClientView.SendWearables` (4552-4586) writes that array out one block per
    /// layer with `WearableType = (byte)i` -- so a region can keep every byte of the
    /// look and lose the shirt, and a comparison of the look alone would not see it. The
    /// review's second FIX asked for the observed worn slot and item to be compared
    /// across the two sessions and for a missing baseline to leave the row without a
    /// PASS, which is [`relogin_row`]'s second arm.
    worn: Option<(u8, Uuid)>,
}

impl Restored {
    /// What the row may claim came back, in the words the PASS and the wrong answer it
    /// becomes are built from.
    ///
    /// Four sentences and not one, because a row has to name what it witnessed and the
    /// walk holds neither value on every shape. A single sentence would have the PASS
    /// claim a comparison that was skipped, which is the same defect a step recording a
    /// PASS for a teleport it never sent has: the row says more than the wait saw.
    ///
    /// **The two place-less sentences name what was witnessed and not why.** They used to
    /// carry the reason as well -- "the region having reported no place to compare" and
    /// "the walk having neither a place nor a look of its own to compare" -- and
    /// [`relogin_row`] now says it on an arm of its own, since a walk holding no place
    /// never reaches a PASS. Left where it was, the place arm would have composed the same
    /// missing fact twice in one sentence, and paid the bound for the second telling -- 48
    /// bytes on the look arm and 66 on the bare one, the widest of the four falling from 79
    /// characters to 64 -- out of the room the citations need.
    fn claims(&self) -> &'static str {
        match (self.place.is_some(), self.look.is_some()) {
            (true, true) => "at the place it stood and in the look it was wearing",
            (true, false) => "at the place it stood, the walk having no stored look to compare",
            (false, true) => "in the look it was wearing",
            (false, false) => "to the region",
        }
    }
}

/// What the new session has been sent so far, the three arrival facts apart.
///
/// `RefCell` and not a plain `Option`, and not `Cell` either: [`people_travel::wait`]'s
/// reader is an `Fn` and not an `FnMut`, so the reader cannot own the accumulating state
/// and [`Restored::claims`] is not `Copy`-able. A `Cell<Option<Vec<u8>>>` would need the
/// bytes copied in and out of it on every packet, and `Vec<u8>` is not `Copy`.
#[derive(Default)]
struct Arrived {
    place: RefCell<Option<Vec3>>,
    look: RefCell<Option<Vec<u8>>>,
    /// What the (382) the walk asked for on the new session said about
    /// [`Restored::worn`], `None` until one arrives and `None` for the rest of the wait
    /// when the walk held no pair and so sent no request.
    ///
    /// The verdict and not the listing, because the listing is the region's and runs to
    /// every layer it has, and a note built out of it would be cut by
    /// [`crate::first_hour::cut_note`] inside the first uuid -- the defect
    /// [`super::q937::not_stored`] bounds a listing against by naming three layers and
    /// the total beside them.
    outfit: RefCell<Option<Outfit>>,
}

/// What the new session's `AgentWearablesUpdate` (382) said about [`Restored::worn`].
///
/// Four shapes and not a boolean, because a row that failed on the outfit has to say
/// **which** half of the pair the region lost: the slot carrying another item is a region
/// that stored the slot and put something else in it, the item sitting in another slot is
/// a region that stored the pair and put it in the wrong place, and neither is a region
/// that never heard of it. [`super::q937::worn_read`] tells the last two apart the same
/// way out of a listing it has to carry; the difference here is that the pair is the
/// walk's own and already known, so what comes back is a shape and not a listing.
#[derive(Debug)]
enum Outfit {
    /// The slot the walk held, carrying the item it held.
    Matched,
    /// The slot the walk held, carrying another item.
    OtherItem(Uuid),
    /// The item the walk held, sitting in another slot.
    OtherSlot(u8),
    /// Neither the slot nor the item anywhere in what the region answered.
    Absent,
}

/// The relogin step's arrival predicate: the (250), the `AvatarAppearance` and the
/// (382) the region sends the arriving agent on the circuit it arrived on.
///
/// All three are matched on identity before any of them is believed, and on the **new**
/// session's ids and not the departing one's. `LLClientView.MoveAgentIntoRegion` writes
/// `m_agentId` and `m_sessionId` at 1067 and 1071 and `Session::dispatch` compares both
/// against the agent its own circuit carries before it counts an arrival
/// (`tools/bot/src/session.rs` 676-687), so a (250) naming the session being closed is
/// the region reporting the logout and not the login -- and the walk has already been
/// told about that session. The appearance's sender block is written from `UUID` at
/// `ScenePresence.cs` 4613 and matched the same way [`super::super::require_avatar`]
/// matches it at 775. `SendWearables` writes the agent's at 4555 and the session's at
/// 4557, and the session is read here for the same reason the (250)'s is: a listing
/// naming the session being closed is the departing session's set arriving late on the
/// circuit the walk has just taken.
///
/// The (382) is the one packet of the three the walk asked for. [`relogin`] sends the
/// (381) on the new session before this wait begins, and it is read here and not in a
/// wait of its own because [`people_travel::wait`] already drives the circuit for the
/// whole of [`first_hour::STEP_WAIT`] and the pin answers a (381) four seconds into it
/// (`AvatarFactoryModule.cs` 1279), so a second wait would have cost a second budget for
/// a packet that is already inside the first. [`super::q937::worn_read`] reads the same
/// packet against the same kind of question and checks the agent id alone, which is
/// enough there because that step sends the request on a circuit of its own and nothing
/// else can be in flight on it; here the walk has just logged out and back in on this
/// circuit, so both ids are read.
///
/// No packet is the row's answer on its own. [`judged`] is called once all three are in
/// hand and answers then, because a region that restored the position and dropped the
/// outfit has answered half of the question and a row that recorded a PASS on the half it
/// saw would be the hole this comparison exists to close, read from the other side.
fn restored_read(
    packet: &IncomingPacket,
    arrived: Where,
    on: Where,
    agent: Agent,
    was: &Restored,
    seen: &Arrived,
) -> Read {
    if arrived != on {
        return Read::Other;
    }
    if packet.id == AgentMovementComplete::ID {
        let Ok(movement) = packet.decode::<AgentMovementComplete>() else {
            return Read::Wrong(people_travel::UNDECODABLE.to_string());
        };
        if movement.agent_data.agent_id != agent.agent_id
            || movement.agent_data.session_id != agent.session_id
        {
            return Read::Other;
        }
        let place = movement.data.position;
        // The guard goes in front of the comparison and not inside it, for the reason
        // [`people_travel::teleport_read`] gives: a non-finite place makes every
        // comparison against it false, so an unguarded `horizontal_gap` would read the
        // region's own `NaN` as the place it was asked for.
        if !place.is_finite() {
            return Read::Wrong(NO_ARRIVAL_PLACE.to_string());
        }
        *seen.place.borrow_mut() = Some(place);
        return judged(was, seen);
    }
    if packet.id == AvatarAppearance::ID {
        let Ok(appearance) = packet.decode::<AvatarAppearance>() else {
            return Read::Wrong(people_travel::UNDECODABLE.to_string());
        };
        if appearance.sender.id != agent.agent_id {
            return Read::Other;
        }
        // The whole block and not the bytes it happens to hold: `LLClientView` writes
        // `Appearance.VisualParams` at 4631-4635, one `U8` per parameter, and the
        // length is the region's. `cut_note` bounds what a note built out of it can
        // carry, as every other string in this module's notes is bounded.
        let look: Vec<u8> = appearance
            .visual_param
            .iter()
            .map(|param| param.param_value)
            .collect();
        *seen.look.borrow_mut() = Some(look);
        return judged(was, seen);
    }
    if packet.id == AgentWearablesUpdate::ID {
        // The guard goes in front of the decode and not behind it. A walk holding no
        // pair sent no request, and at the pin a (382) has exactly one caller --
        // `Client_OnRequestWearables` at `AvatarFactoryModule.cs` 1284, with the only
        // other call site commented out at 1172 -- so a listing with nothing asked for
        // it is not an answer to any question this step put: recording it would put a
        // verdict in [`Arrived::outfit`] that [`judged`] has no pair to read it against,
        // and behind the decode that held for the well-formed listing alone, a pairless
        // walk reading an undecodable one took [`people_travel::UNDECODABLE`] for the
        // row's wrong answer, which is a claim about the step's own answer and not about
        // traffic nobody requested.
        let Some(worn) = was.worn else {
            return Read::Other;
        };
        let Ok(update) = packet.decode::<AgentWearablesUpdate>() else {
            return Read::Wrong(people_travel::UNDECODABLE.to_string());
        };
        if update.agent_data.agent_id != agent.agent_id
            || update.agent_data.session_id != agent.session_id
        {
            return Read::Other;
        }
        *seen.outfit.borrow_mut() = Some(outfit_of(worn, &update));
        return judged(was, seen);
    }
    Read::Other
}

/// What `update` says about the pair `worn`, which is the walk's own and not the
/// region's.
///
/// The four shapes are asked for in the order [`super::q937::resolved_read`] asks for
/// them -- the pair as a whole first, then the item on its own, then the slot -- because
/// the first two are the same question at two widths and a listing carrying neither has
/// to be read once at the end and not three times over.
fn outfit_of(worn: (u8, Uuid), update: &AgentWearablesUpdate) -> Outfit {
    let (slot, item) = worn;
    if update
        .wearable_data
        .iter()
        .any(|layer| layer.wearable_type == slot && layer.item_id == item)
    {
        return Outfit::Matched;
    }
    if let Some(layer) = update
        .wearable_data
        .iter()
        .find(|layer| layer.item_id == item)
    {
        return Outfit::OtherSlot(layer.wearable_type);
    }
    if let Some(layer) = update
        .wearable_data
        .iter()
        .find(|layer| layer.wearable_type == slot)
    {
        return Outfit::OtherItem(layer.item_id);
    }
    Outfit::Absent
}

/// Compare what the new session was sent with what the walk held, once all three are in
/// hand.
///
/// `Other` until they are, because [`judged`]'s two callers are packet handlers and a
/// comparison made on one fact alone is a comparison against a hole: the (250), the
/// `AvatarAppearance` and the (382) arrive in any order and any of them can be the later
/// one. The third is owed only when [`Restored::worn`] holds a pair, and that is the
/// one shape a wait can end on without it: a walk with no pair sent no (381), and a
/// comparison held open for a packet nobody asked for would run the whole of
/// [`first_hour::STEP_WAIT`] to withhold a PASS [`relogin_row`] withholds anyway.
///
/// The place is measured with [`people_travel::horizontal_gap`] against
/// [`people_travel::LANDING_TOLERANCE`] and not compared for equality, and the tolerance
/// is the same bound and not a new one, for the reason that bound's own paragraph gives.
///
/// **`Z` is measured against the same bound and not left out of the place**, which is the
/// review's second FIX: the horizontal gap discards the axis, nothing put its place, and
/// a region that logged the walker back 500 m above the column it stood on answered a
/// question the row never asked. The pin does move `Z` on the way in, and by exactly one
/// amount. A last login carries `TeleportFlags.ViaLogin` and nothing else
/// (`LLLoginService.cs` 706, and the `pinfo.LastPosition` branch at 783-789 clamps `X`
/// and `Y` only and adds no flag), so `checkPhysics`'s disjunction at `ScenePresence.cs`
/// 1552-1558 is false and neither the physics raycast nor `CheckAndAdjustLandingPoint_OS`'s
/// landing-point substitution (7023-7041) moves the walker. The illegal-position clamp at
/// 1518-1533 is `X` and `Y` only too, and what is left is the ground correction at
/// 1549-1550 -- `if (!carried && groundHeight > pos.Z) pos.Z = groundHeight`, a **raise**
/// and not a lowering, by the terrain under the column plus the avatar's own half height
/// and a hundredth (1536 and 1544-1548), which is about a metre on a human avatar.
/// `MoveAgentIntoRegion` (1059-1095) then writes the position it was handed, substituting
/// `m_startpos` only when all three of its components are zero. So the height that comes
/// back is the walk's own raised by at most about a metre, this bound covers the raise,
/// and the review's 500 m is refused: one bound over one question, which is what
/// [`people_travel::LANDING_TOLERANCE`] says of itself.
///
/// The look is compared byte for byte, because `params_read`
/// (`tools/bot/src/scenario/first_hour_q937.rs` 966) already answers on an exact match
/// and a tolerance over bytes would be a tolerance over nothing. The pair is compared
/// through [`Outfit`] and not through a listing, because the slot and the item are two
/// facts and the four shapes say which of them the region lost.
///
/// **A mismatch is a [`Read::Wrong`] and not a [`Read::Answer`], and it costs the rest
/// of the wait.** [`people_travel::slice`] ends a wait on an answer only, so a region
/// that logged the walker back in somewhere else runs the full [`first_hour::STEP_WAIT`]
/// rather than returning at once. That is the price and it is the right one: a (250) is
/// reliable and the pin resends one, and a second arrival naming a corrected position
/// has to be able to turn the wrong answer back into the answer, which a `Wrong` that
/// ended the wait would have refused. The wrong answer survives as the first one, and
/// [`super::resolve`] turns `(wrong, None)` into a FAIL.
fn judged(was: &Restored, seen: &Arrived) -> Read {
    let place = seen.place.borrow();
    let look = seen.look.borrow();
    let outfit = seen.outfit.borrow();
    let (Some(place), Some(look)) = (place.as_ref(), look.as_ref()) else {
        return Read::Other;
    };
    if was.worn.is_some() && outfit.is_none() {
        return Read::Other;
    }
    let mut wrong: Option<String> = None;
    if let Some(was) = was.place {
        let off = people_travel::horizontal_gap(*place, was);
        if off > people_travel::LANDING_TOLERANCE {
            wrong = Some(format!(
                "the region logged the walker back in {off:.1} m from the place it last reported \
                 them at, and `LLLoginService.cs` 785 reads the saved last position out of \
                 `pinfo.LastPosition` for a last login"
            ));
        }
        // Z and not the horizontal gap: the pair above is two axes of one measure and
        // this is the third, and the reason the third is inside the same bound is in the
        // paragraph above. `place.z` is finite by the (250) arm's guard and so is
        // `was.z`, which was itself a reported position, so the difference is too and
        // `direction` cannot fall between the two words.
        let raised = place.z - was.z;
        let height = raised.abs();
        if height > people_travel::LANDING_TOLERANCE {
            let direction = if raised > 0.0 { "above" } else { "below" };
            wrong.get_or_insert_with(|| {
                format!(
                    "the region logged the walker back {height:.1} m {direction} the place it \
                     last reported them at, and a last login raises Z by the ground correction \
                     alone (`ScenePresence.cs` 1549-1550)"
                )
            });
        }
    }
    if let Some(was) = was.look.as_deref()
        && look.as_slice() != was
    {
        wrong.get_or_insert_with(|| {
            format!(
                "the region logged the walker back in the look {look:?} and not the {was:?} the \
                 clothes step proved, and `LLLoginService.cs` 635 reads the appearance out of \
                 `m_AvatarService.GetAppearance`"
            )
        });
    }
    if let Some((slot, _)) = was.worn
        && let Some(outfit) = outfit.as_ref()
    {
        // The slot and not the item in the three notes below: [`Outfit::OtherItem`]'s already
        // carries one uuid of the region's own, 36 bytes of the 240, and a second would put
        // the citation past [`crate::first_hour::NOTE_BYTES`], which is the cut
        // [`super::q937::not_stored`] bounds a listing against, while the other two would
        // spend the same 36 on the walk's own item to say what "the item the walk held" says
        // in four words. [`Restored::worn`] is where it came from.
        let note = match outfit {
            Outfit::Matched => None,
            Outfit::OtherItem(other) => Some(format!(
                "the region logged the walker back wearing {other} in wearable type {slot} and \
                 not the item the walk held, {OUTFIT_APART}"
            )),
            Outfit::OtherSlot(other) => Some(format!(
                "the region logged the walker back with the item the walk held in wearable type \
                 {other} and not in the {slot} it stored, {OUTFIT_APART}"
            )),
            Outfit::Absent => Some(format!(
                "the region logged the walker back listing neither the item the walk held nor \
                 wearable type {slot} among the layers it answered with, {OUTFIT_APART}"
            )),
        };
        // `or` and not `get_or_insert_with`, which is the shape the two notes above use
        // because each of them is built inside a closure: `note` is here either way, and
        // the place and look win over the outfit because they are the first two facts the
        // walk compared and this is the third.
        wrong = wrong.or(note);
    }
    match wrong {
        Some(wrong) => Read::Wrong(wrong),
        None => Read::Answer,
    }
}

/// A wait that ran to its deadline with all three [`Heard`] fields empty says nothing
/// about **which** of the facts it was waiting for, and [`relogin_row`]'s two silent arms
/// would then describe it as one it knew the answer to.
///
/// [`judged`] answers only with all three in hand, so a silent wait leaves one of four
/// shapes and [`Arrived`] holds which: whether the (250) arrived, whether the
/// `AvatarAppearance` arrived, and -- when the walk held a pair and so sent a (381) --
/// whether the (382) did. The note is written here and not in the fold because the fold
/// is handed a [`Heard`] and not an [`Arrived`].
///
/// **Three of the four are named here and the fourth is the fold's.** Both arrival facts
/// in hand and no (382) is the note below: a region that answered the arrival and never
/// answered the (381). Exactly one of the two arrived now names the observation that is
/// missing, which is the review's follow-up -- the fold's sentence says **neither** and
/// would be false on that shape, and which packet a timeout was still waiting for is the
/// one fact the row cannot get anywhere else. Neither arrived is left to the fold, whose
/// sentence is the true one there. A wrong or an error already recorded, or an answer,
/// returns before any of it and leaves the fold's own `get_or_insert_with` to keep
/// whichever note is first; and a walk with no pair never sent the request, in which case
/// [`judged`] answers on the two arrival facts alone and the (382) shape never reaches a
/// silent wait at all.
fn name_the_silence(restored: &mut Heard, worn: Option<(u8, Uuid)>, seen: &Arrived) {
    if restored.answer.is_some() || restored.wrong.is_some() || restored.error.is_some() {
        return;
    }
    let place = seen.place.borrow().is_some();
    let look = seen.look.borrow().is_some();
    if place != look {
        // Exactly one of the two arrived, and which one is the whole of what a timed-out
        // wait can say. The flag is the fact that arrived and the note names the one that
        // did not, so the two branches read the other way round from the guard: a position
        // in hand makes the missing one the look, and a look in hand makes it the position.
        // Neither note interpolates, and so neither is a `format!`.
        if place {
            restored.wrong = Some(
                "the new session sent the arrival position within the wait and no arrival look, \
                 which `ScenePresence.cs` 2496 sends as the avatar's own appearance"
                    .to_string(),
            );
        } else {
            restored.wrong = Some(
                "the new session sent the arrival look within the wait and no arrival position, \
                 which `ScenePresence.cs` 2451 hands to `MoveAgentIntoRegion` off the saved last \
                 position"
                    .to_string(),
            );
        }
        return;
    }
    if !place {
        // Neither arrived, and there is nothing here to name: the fold's own sentence
        // says **neither**, and on that shape it is the true one, so this function
        // returns and leaves it standing. Both arrived and the pair is held, which is
        // the shape the note below is for.
        return;
    }
    let Some((slot, _)) = worn else {
        // Unreachable on the shape this guards, since [`judged`] answers on the two
        // arrival facts alone when no pair was ever asked about. Guarded rather than
        // unwrapped because the note would have to name an item the walk never held.
        return;
    };
    // The slot and not the item, because the note is a wrong answer and [`super::resolve`]
    // prefixes it with "the region answered, and it is not this: " and cuts the tail at
    // [`crate::first_hour::NOTE_BYTES`]; naming the walk's own item as well would put a
    // second uuid in front of the citation and push the citation out.
    restored.wrong = Some(format!(
        "the new session sent the position and the look within the wait and no \
         `AgentWearablesUpdate` naming wearable type {slot}, which the pin answers four seconds \
         after a 381 (`AvatarFactoryModule.cs` 1279)"
    ));
}

/// A circuit that refused the (381) is a circuit the wait drove too, and
/// [`people_travel::slice`] records the failure it hits, so a row carrying only the
/// wait's words would drop the send's. They stand in **only where the wait recorded
/// nothing**, which is the shape where the circuit broke between the two and left the
/// wait nothing to read; a wait that recorded a failure of its own keeps it, having
/// driven the same circuit after the send and so holding the later fact.
///
/// A function and not the three lines it is, for the reason [`name_the_silence`] is one:
/// both write onto a [`Heard`] a fact the fold cannot see, and neither can be reached
/// from a wait that had nothing to read.
fn stood_in(restored: &mut Heard, refused: Option<String>) {
    if restored.error.is_none() {
        restored.error = refused;
    }
}

/// The walk's way back, spent by the three travel doors.
///
/// [`people_travel::map`] writes this leg and it is written once here for three
/// doors: send the walker home, read the (64) at [`super::HERE`] under
/// [`people_travel::RETURN_WAIT`], and fold what came back.
///
/// **It runs whether or not the step's own leg was answered**, and that is the one
/// place the three doors differ from [`map`]. `map`'s outbound leg *is* the way
/// out, so a leg that never answered leaves the avatar where it stood and a second
/// request would teleport an avatar that is where it already is; here leg one is
/// the way out and each door's own leg is a second teleport from the same place, so
/// the avatar is standing at [`people_travel::AWAY`] either way and the walk owes
/// it a way back either way. [`landmark`] is the one door with a leg of its own
/// between the two: a confirmed leg three leaves the avatar at [`super::HERE`] when
/// its landing leg goes unanswered, so the way back there is a second request for the
/// place it is already at. It is spent regardless, because `row` is false in that
/// shape and only the error and the wrong answer fold in.
///
/// `row` says what the way back is the answer **for**, and it is the step's own
/// leg's answer that decides it. True: the landmark or the home request carried the
/// walker somewhere and the return carries it home, so the row is the round trip
/// and [`map`]'s rule that the return owns the verdict holds -- a row named
/// "teleport by landmark" that passed on a landmark the region refused and a way
/// back it did not would not be that behaviour. False: the step's own leg never
/// answered, so the return's landing would be a PASS for a teleport the step never
/// got, and only the return's error and wrong answer fold in.
///
/// The answer is therefore overwritten and not merged, and the caller's leg answer
/// is cleared here rather than at three call sites. [`Heard`]'s error and wrong
/// answer are not: the first of them wins, so a reason the step's own leg left
/// behind stands in front of one the way back found.
///
/// Three assignments and not the `heard.error.or(back.error)` the three doors above
/// use, because `heard` is behind a mutable reference here and that would move the
/// receiver out of a borrow.
async fn back(
    owner: &mut Session,
    chat: &mut Session,
    built: &mut Built,
    handle: u64,
    heard: &mut Heard,
    row: bool,
) {
    let agent = owner.agent();
    heard.answer = None;
    if let Err(error) = owner
        .send(&world::teleport_to(agent, handle, HERE), true)
        .await
    {
        heard
            .wrong
            .get_or_insert_with(|| format!("the region refused the walk's way back: {error}"));
        return;
    }
    let back = people_travel::wait(
        owner,
        chat,
        built,
        people_travel::RETURN_WAIT,
        |packet, arrived| {
            people_travel::teleport_read(packet, arrived, Where::Owner, agent.agent_id, HERE)
        },
    )
    .await;
    if heard.error.is_none() {
        heard.error = back.error;
    }
    if heard.wrong.is_none() {
        heard.wrong = back.wrong;
    }
    if !row {
        return;
    }
    heard.answer = back.answer;
    if heard.answer.is_none() {
        heard.wrong.get_or_insert_with(|| {
            format!(
                "the region teleported the walker away and gave no answer to the way back within \
                 {} s",
                people_travel::RETURN_WAIT.as_secs()
            )
        });
    }
}

/// The (65) a travel door sends: `landmark_id` is an asset id, or [`Uuid::nil`] for the
/// home request.
fn landmark_request(agent: Agent, landmark_id: Uuid) -> TeleportLandmarkRequest {
    TeleportLandmarkRequest {
        info: teleport_landmark_request::Info {
            agent_id: agent.agent_id,
            session_id: agent.session_id,
            landmark_id,
        },
    }
}

/// The reader the two travel doors hand to [`people_travel::wait`], and the place is
/// the whole of what they differ in.
///
/// [`landmark`] and [`home`] both ask the region to teleport by landmark with a (65)
/// and read the (64) back on the walker's own circuit through
/// [`people_travel::teleport_read`]; what they expect is not the same, because
/// `GenerateLandmark` builds its text from `presence.AbsolutePosition` (`LureModule`-
/// side `InventoryAccessModule.cs` 308 at Pin10) and `RequestTeleportLandmark` reads
/// that position back out of the asset (`EntityTransferModule.cs` 1660 and 1666), so
/// the asset's landmark lands the walker at [`people_travel::AWAY`] -- the place it
/// planted from and **not** the place it stands at when the request is sent, which is
/// what [`landmark`]'s leg three is for -- while home lands it at [`HOME`], the
/// position the set-home leg asked the region to write.
///
/// A function and not two inline closures for the reason [`Offer`] is a struct: the
/// closure is ten lines and the two copies would differ in one argument, and an
/// argument a reader cannot see at the call site is an argument a mutation can change.
fn landing_at(who: Uuid, at: Vec3) -> impl Fn(&IncomingPacket, Where) -> Read {
    move |packet, arrived| people_travel::teleport_read(packet, arrived, Where::Owner, who, at)
}

/// A reader of the landmark's create answer.
///
/// [`first_hour_inventory::create_read`] over the same checks the notecard, script,
/// copy and rename steps use, with two additions. The circuit is the walker's, and
/// that is an addition and not a restatement of the family's rule:
/// [`super::created_item`] drives only that circuit, while this leg waits through
/// [`people_travel::wait`], which alternates the two, so the filter has to live here.
/// `SendInventoryItemCreateUpdate` goes to `remoteClient` and not to a broadcast
/// (`Scene.Inventory.cs` 1775-1777 at Pin10), so a create on the observer's circuit
/// is the region reporting the walker's own create to the wrong viewer and is traffic
/// and not a wrong answer.
///
/// The second addition is that an answer whose `AssetID` is nil is a wrong answer and not one the step can act on,
/// because `CreateNewInventoryItem`'s landmark branch stores the asset at 215-216 and
/// hands `asset.FullID` to the item at 216-222, so a region that numbered no asset has
/// also made a landmark that points nowhere -- and a nil landmark id sent on to
/// `HandleTeleportLandmarkRequest` is the **home** request at 10750, so the step would
/// ask a different question and answer it.
///
/// No new check goes inside `create_read` for either. The folder check holds because
/// `Scene.AddInventoryItem` (`Scene.Inventory.cs` 610-672) returns at 616 as soon as
/// `item.Folder` is not zero and the add succeeded, so a landmark planted in a folder
/// is not moved to a folder of its type the way a folderless item is; and the nil asset
/// is this step's own concern and not the family's, since the other four creates make
/// an item out of nothing and read no asset back.
fn landmark_answer(
    packet: &IncomingPacket,
    arrived: Where,
    who: Uuid,
    want: &first_hour_inventory::Create,
    item: &Cell<Uuid>,
    asset: &Cell<Uuid>,
) -> Read {
    if arrived != Where::Owner {
        return Read::Other;
    }
    match first_hour_inventory::create_read(packet, who, want) {
        first_hour_inventory::CreateRead::Answer(created) if created.asset.is_nil() => {
            Read::Wrong(format!(
                "an inventory create for callback {LANDMARK_CALLBACK} that numbered no asset for \
                 the landmark to point at"
            ))
        }
        first_hour_inventory::CreateRead::Answer(created) => {
            item.set(created.item);
            asset.set(created.asset);
            Read::Answer
        }
        first_hour_inventory::CreateRead::Wrong(reason) => Read::Wrong(reason),
        first_hour_inventory::CreateRead::Other => Read::Other,
    }
}

/// A reader of the (135) the home step waits for, carrying the alert's text out through
/// `seen`.
///
/// The text cannot be the [`super::Read`]'s payload, because [`super::Read::Wrong`]
/// does not end a wait and [`super::Read::Answer`] does: a wait that returned the text
/// as a wrong answer would spend the whole of [`first_hour::STEP_WAIT`] on a region
/// that had answered in the first millisecond. So the first decodable alert of this
/// walker's ends the wait and the text decides afterwards whether it became a wrong
/// answer.
fn home_read(
    packet: &IncomingPacket,
    arrived: Where,
    on: Where,
    who: Uuid,
    seen: &Cell<Option<String>>,
) -> Read {
    if arrived != on {
        return Read::Other;
    }
    if packet.id != AgentAlertMessage::ID {
        return Read::Other;
    }
    let Ok(alert) = packet.decode::<AgentAlertMessage>() else {
        return Read::Wrong(people_travel::UNDECODABLE.to_string());
    };
    if alert.agent_data.agent_id != who {
        return Read::Other;
    }
    seen.set(Some(field_str(&alert.alert_data.message)));
    Read::Answer
}

/// A reader of the (254) the offer step waits for, carrying the destination out through
/// `dest`.
///
/// Eight checks and the pin's own write order, `LLClientView.SendInstantMessage`
/// (1167-1256 at Pin10): the sender into `AgentData.AgentID` (1182), the session id
/// (1183, which the pin writes as `UUID.Zero` with a `// zero?? TO check` beside it),
/// `toAgentID` (1189), `Position` (1192), `dialog` (1194), `MessageBlock.id`
/// (1197-1202, which takes the constructor's `imSessionID` -- the lure's `dest` -- and
/// only XORs two agent ids when that is zero), `fromAgentName` (1206) and `message`
/// (1211).
///
/// Seven fields are not read and each is skipped for a stated reason: `from_group` and
/// `offline` are the pin's own zero, `parent_estate_id` and `region_id` are
/// `GridInstantMessage` defaults the lure never sets, `timestamp` is a wall clock and
/// not a fact about the step, `binary_bucket` is `Array.Empty<byte>()` from the lure's
/// constructor, and `estate_block` is four zero bytes (1248-1251).
///
/// A 254 on the **offerer's** circuit is not discarded before it is examined either.
/// `MessageTransferModule.SendInstantMessage` selects the **recipient's** presence by
/// `toAgentID` (160-162 at Pin10) and sends to that client's circuit (168), so one
/// that arrives at the offerer is either this request's invitation delivered to the
/// wrong viewer -- a routing failure, and [`misrouted`] says so -- or somebody else's
/// traffic. The circuit check goes first because it is the cheapest and because a
/// verdict read off a circuit the step is not listening on would be a verdict about a
/// packet nobody sent it; [`misrouted`] is what keeps the first of the two from
/// reading as the second.
fn offer_read(
    packet: &IncomingPacket,
    arrived: Where,
    on: Where,
    offer: &Offer,
    dest: &Cell<Uuid>,
) -> Read {
    if arrived != on {
        return misrouted(packet, arrived, on, offer);
    }
    if packet.id != ImprovedInstantMessage::ID {
        return Read::Other;
    }
    let Ok(message) = packet.decode::<ImprovedInstantMessage>() else {
        return Read::Wrong(people_travel::UNDECODABLE.to_string());
    };
    if message.agent_data.agent_id != offer.from {
        if message.agent_data.agent_id.is_nil() {
            return Read::Wrong("an offer with no sender at all".to_string());
        }
        return Read::Other;
    }
    if !message.agent_data.session_id.is_nil() {
        return Read::Wrong(format!(
            "an offer from {} that carried session {} where the pin writes none",
            offer.from, message.agent_data.session_id
        ));
    }
    if message.message_block.to_agent_id != offer.to {
        return Read::Wrong(format!(
            "an offer from {} addressed to {} and not to the acceptor {}",
            offer.from, message.message_block.to_agent_id, offer.to
        ));
    }
    let at = message.message_block.position;
    if !at.is_finite() {
        return Read::Wrong(NO_OFFER_PLACE.to_string());
    }
    let off = people_travel::horizontal_gap(at, offer.at);
    if off > people_travel::LANDING_TOLERANCE {
        return Read::Wrong(format!(
            "an offer that named a place {:.1} m from where the offerer stands",
            off
        ));
    }
    if message.message_block.dialog != OFFER_DIALOG {
        return Read::Wrong(format!(
            "an offer in dialog {} and not the {} the pin's RequestTeleport is",
            message.message_block.dialog, OFFER_DIALOG
        ));
    }
    if message.message_block.id.is_nil() {
        return Read::Wrong(
            "an offer that numbered no destination for the acceptor to teleport to".to_string(),
        );
    }
    dest.set(message.message_block.id);
    let name = field_str(&message.message_block.from_agent_name);
    if name != offer.name {
        return Read::Wrong(format!(
            "an offer from {} under the name {}",
            offer.from, name
        ));
    }
    let text = field_str(&message.message_block.message);
    if text != OFFER_TEXT {
        return Read::Wrong(format!(
            "an offer carrying {:?} and not the text the offerer sent",
            text
        ));
    }
    Read::Answer
}

/// The verdict on a 254 that arrived on a circuit the offer step is not waiting on.
///
/// [`offer_read`] refuses everything off the acceptor's circuit before examining it,
/// and that was too much: `MessageTransferModule.cs` 160-168 at Pin10 selects the
/// recipient's presence by `toAgentID` and sends to that client's circuit, so an
/// invitation the region built for the acceptor and delivered to the **offerer** is a
/// routing failure and not traffic. Every field that identifies this request is
/// checked here -- the sender, the recipient, the dialog, the name and the text -- and
/// a packet carrying all five on the wrong circuit is the step's own invitation
/// delivered to the wrong viewer, which is a [`Read::Wrong`] and a
/// [`crate::first_hour::Verdict::Fail`].
///
/// The identity is the five fields and not the packet's contents: the destination and
/// the position are what the invitation is *worth*, and a misrouted one carrying a
/// stale position or no destination at all is still this request's invitation on the
/// wrong circuit. Checking them here would let a region that misrouted **and** built
/// the invitation badly read as unrelated traffic, which is the one shape the review
/// of this step found it could not tell apart.
///
/// Everything else on the circuit stays ignorable: another viewer's instant message, a
/// group invitation, a `BusyAutoResponse` echoed back by a delivery relay
/// (`Where::Delivery`'s note at `LLClientView.cs` 181-186), a termination, and a
/// packet that is not a 254 or would not decode. A delivery relay that failed and
/// echoed this same invitation back to its sender is the same shape on the wire and
/// reads the same way, and the note names the routing, which is the observable fact.
///
/// Genuine silence never reaches here: no packet means no read, the wait ends empty
/// and [`resolve`] gives the step a MISSING.
fn misrouted(packet: &IncomingPacket, arrived: Where, on: Where, offer: &Offer) -> Read {
    if packet.id != ImprovedInstantMessage::ID {
        return Read::Other;
    }
    let Ok(message) = packet.decode::<ImprovedInstantMessage>() else {
        return Read::Other;
    };
    if message.agent_data.agent_id != offer.from
        || message.message_block.to_agent_id != offer.to
        || message.message_block.dialog != OFFER_DIALOG
        || field_str(&message.message_block.from_agent_name) != offer.name
        || field_str(&message.message_block.message) != OFFER_TEXT
    {
        return Read::Other;
    }
    Read::Wrong(format!(
        "an offer from {} addressed to {} that the region routed to {} instead of {}, where \
         `MessageTransferModule.SendInstantMessage` 160-168 sends it",
        offer.from,
        offer.to,
        circuit(arrived),
        circuit(on)
    ))
}

/// [`Where`] named in a note, which its derived `Debug` does not give: `Owner` beside
/// `Chat` leaves the reader to guess which circuit is whose, and the two are the
/// offerer's and the acceptor's on this step.
fn circuit(who: Where) -> &'static str {
    match who {
        Where::Either => "either circuit",
        Where::Owner => "the offerer's circuit",
        Where::Chat => "the acceptor's circuit",
        Where::Delivery => "the two circuits of a delivery",
    }
}

/// A reader of the (28) the people search waits for.
///
/// `SendAvatarPickerReply` (`LLClientView.cs` 3096-3160 at Pin10) always answers, so a
/// reply with no row in it is the region's answer and not its silence: zero rows is a
/// wrong answer naming no rows, and the row is a [`crate::first_hour::Verdict::Fail`]
/// and not a [`crate::first_hour::Verdict::Missing`].
fn picker_read(packet: &IncomingPacket, arrived: Where, on: Where, who: Uuid, want: Uuid) -> Read {
    if arrived != on {
        return Read::Other;
    }
    if packet.id != AvatarPickerReply::ID {
        return Read::Other;
    }
    let Ok(reply) = packet.decode::<AvatarPickerReply>() else {
        return Read::Wrong(people_travel::UNDECODABLE.to_string());
    };
    if reply.agent_data.agent_id != who {
        return Read::Other;
    }
    if reply.agent_data.query_id != PICKER_QUERY_ID {
        return Read::Wrong(format!(
            "a people search answered for query {} and not for the {} this step asked",
            reply.agent_data.query_id, PICKER_QUERY_ID
        ));
    }
    if reply.data.iter().any(|row| row.avatar_id == want) {
        return Read::Answer;
    }
    Read::Wrong(rows_of(&reply.data, want))
}

/// Every row a people search answered with, and none of them the avatar asked for.
///
/// The id and both names of every row and not a count, because the count is what
/// [`picker_read`] had and it says the search found somebody and not who. The row
/// count is **this datagram's** and not the search's: `SendAvatarPickerReply` flushes
/// at `MAXPAYLOAD - 120` (3137), rewriting the count byte and continuing with a fresh
/// buffer, so a search whose answer needs two datagrams is read here as two searches
/// and the second still finds the avatar -- a [`super::Read::Wrong`] does not end a
/// wait.
///
/// The note is bounded three times over: `field_str` cuts each name at its first
/// terminator and lossily, the rows are the ones in one datagram the protocol reader
/// bounded, and [`crate::first_hour::cut_note`] cuts the finished note when the row is
/// rendered.
fn rows_of(rows: &[avatar_picker_reply::Data], want: Uuid) -> String {
    if rows.is_empty() {
        return format!("a people search answered with no row at all, none of them {want}");
    }
    let listed = rows
        .iter()
        .map(|row| {
            format!(
                "{} {} {}",
                row.avatar_id,
                field_str(&row.first_name),
                field_str(&row.last_name)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "a people search answered with {} row(s) and none of them is {want}: {listed}",
        rows.len()
    )
}
/// The tests of this module: one ladder test per list, one per reader, one per door
/// over a loopback region that writes the packets the pin writes.
///
/// The region is written here and not borrowed from [`super::people_travel::tests`],
/// for the reason that file's comment on the widening gives: it answers one door over
/// one peer, and this module has five doors and two viewers on one socket, because the
/// offer's (254) is routed to the **target's** peer and no other. What is borrowed is
/// the harness, the two packet builders, the recorder and the read-out.
///
/// Every region holds the facts the pin's region holds and reads no step's own: the
/// place it last landed each avatar, which is what `GenerateLandmark`'s
/// `presence.AbsolutePosition` (`InventoryAccessModule.cs` 308 at Pin10) plants a
/// landmark at; the position the last set-home request wrote, which is what
/// `TeleportHome` reads back out of `uinfo.HomePosition` (1753-1754); the table
/// `Util.ParseFakeParcelID` looks a lure id up in; and the two accounts its user
/// management holds. A step that asked for the wrong thing is therefore answered about
/// the thing it asked for and the row fails, which is the whole of what these tests can
/// witness without a C# server.
#[cfg(test)]
mod tests {
    use super::super::q937::WORN_SLOT;
    use super::super::resolve;
    use super::people_travel::tests::{
        Saw, failed_from, harness_with_neighbour, landing, loopback_session_on, packet_of,
        send_packet, short_body, stranger, wrong_of,
    };
    use super::people_travel::{AWAY, LANDING_TOLERANCE, NO_ALERT_TEXT, NO_HOME_REGION};
    use super::*;
    use ferroan_protocol::msgs::{
        CreateInventoryItem, LogoutReply, LogoutRequest, PacketAck, TeleportLocationRequest,
        TeleportStart, UpdateCreateInventoryItem, agent_wearables_update, avatar_appearance,
        logout_reply, logout_request, teleport_start, update_create_inventory_item,
    };
    use std::collections::BTreeMap;
    use std::net::SocketAddr;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    /// The folder the walk's folder step left, which is the folder the landmark is made
    /// in and the folder the relogin step fetches.
    const FOLDER: Uuid = Uuid::from_u128(0x0009_7010);

    /// The item the region numbers for the landmark's create.
    const ITEM: Uuid = Uuid::from_u128(0x0009_7011);

    /// The asset the region numbers for the landmark's create, and the id the (65)
    /// carries: `Info.LandmarkID` is an asset id and not an inventory one
    /// (`LLClientView.cs` 10709-10755 at Pin10).
    const ASSET: Uuid = Uuid::from_u128(0x0009_7012);

    /// The fake parcel id the offer's destination stands for.
    ///
    /// `LureModule.OnStartLure` builds `dest` with `Util.BuildFakeParcelID` from the
    /// offerer's presence (158-162 at Pin10) and `OnTeleportLureRequest` takes it apart
    /// with `Util.ParseFakeParcelID` (197), and neither builder is reachable from this
    /// crate: `crates/ferroan-region/src/parcel_id.rs`, `crates/ferroan-scene/src/land_id.rs`
    /// and `crates/ferroan-client/src/circuit.rs` are all server crates. So the
    /// destination is a non-nil constant and the region holds the place the constant
    /// stands for -- a lookup of an id in a table, which is the shape
    /// `ParseFakeParcelID` has, and not a packet carrying a position.
    const DEST: Uuid = Uuid::from_u128(0x0009_7001);

    /// The chat viewer's session id, which [`stage`] gives the second circuit.
    ///
    /// [`Closing::AnotherSession`] writes it into the (253) the region answers the
    /// owner's logout with, so the reply is a decodable packet naming a session
    /// that is not the one being closed and the two ids at `LLClientView.cs`
    /// 3425-3426 are the whole of what tells them apart.
    const CHAT_SESSION: Uuid = Uuid::from_u128(3);

    /// The session the relogin logged the walker back in on, and the one the arrival
    /// packets have to name to be this step's arrival.
    ///
    /// `LLClientView.MoveAgentIntoRegion` writes `m_sessionId` at 1071 and
    /// `Session::dispatch` compares it against the agent its own circuit carries
    /// (`tools/bot/src/session.rs` 680-683) before it counts an arrival, so a (250)
    /// naming the session being closed is the region reporting the logout and not the
    /// login. It is a different constant from [`CHAT_SESSION`] and not a second one
    /// because the two negative cases are different packets: this one is the
    /// **departing** session on the owner's own circuit, and [`CHAT_SESSION`] is the
    /// **other viewer's** on the (253).
    const NEW_SESSION: Uuid = Uuid::from_u128(0x0009_7013);

    /// The item a region that lost the walk's shirt put on in its place.
    ///
    /// A constant of its own and not [`ITEM`] or [`ASSET`] reused, because the three
    /// shapes of [`Outfit`] the reader tests below build are told apart by an id that
    /// is neither the walk's item nor nil: a listing carrying the walk's item under a
    /// different slot and a listing carrying a different item under the walk's slot are
    /// two different faults, and a fixture whose "other" id was one of the two ids the
    /// comparison already knows would not tell them apart.
    const OTHER: Uuid = Uuid::from_u128(0x0009_7014);

    /// What the loopback region answers a `TeleportLocationRequest` with.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Travel {
        /// The (73) and then the (64) at the place the request itself asked for, which
        /// is what 752 and 759 send back to back when the teleport succeeds. Each leg's
        /// request carries that leg's own place, so the region answers a round trip
        /// without being told there are two legs.
        LandWhereAsked,
        /// The (73) and nothing else: the leg is left without the one packet that can
        /// answer it. 73 carries no agent id and says only that a teleport began, so a
        /// step that read the announce as the answer would pass here and fail everywhere
        /// else.
        Silence,
    }

    /// What the loopback region answers a non-nil `TeleportLandmarkRequest` with.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Landmark {
        /// A (64) at the place the **asset** names, which is where the region planted
        /// the landmark and has not moved since. `RequestTeleportLandmark` compares the
        /// asset's handle against the request's at `EntityTransferModule.cs` 1660 and
        /// then teleports to `lm.Position` at 1666, or to a handle the compare found at
        /// 1662 -- either way the destination comes out of the asset and not out of the
        /// presence, which is what makes it the pin's own shape.
        Land,
        /// A (64) at the place the avatar **stands at** when the request arrives: a
        /// region answering the request out of the presence instead of out of the asset,
        /// or one that ignores the destination and reports the current position. Leg
        /// three of [`landmark`] moves the avatar [`LANDING_TOLERANCE`] metres' worth --
        /// 16.97 m -- off the planted place before the request is sent, so the two differ
        /// by more than the tolerance and [`landmark`] fails rather than reading a
        /// loopback as a teleport.
        WhereItStands,
        /// A (74) carrying "Could not find the landmark asset data", the sentence 10730
        /// sends when neither the asset service nor the user's own asset server holds
        /// the id.
        Refuse,
    }

    /// What the loopback region's store answers the landmark's create with.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Create {
        /// A (267) naming the item, the folder and the asset, which is what
        /// `SendInventoryItemCreateUpdate` writes at 2877-2889.
        Numbered,
        /// The same create with `AssetID` zero: a create that numbered no asset, which
        /// [`landmark_answer`] refuses rather than sending a nil landmark id and asking
        /// the **home** step's question with it.
        NoAsset,
    }

    /// Where the loopback region routes the offer's (254), and whose presence the
    /// destination it carries is built from.
    ///
    /// A separate name from the module's own [`Offer`] struct and not a second spelling
    /// of it: one is the packet's contents and the other is a region's behaviour about
    /// it, and the two are read by different sides of a test.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Routing {
        /// `Position` from the **offerer's** presence (158-162 at Pin10), routed to the
        /// target's peer (187-188). The pin's own.
        AsThePinWritesIt,
        /// `Position` from the **target** instead, which is what a step building `dest`
        /// from the acceptor would buy: 16.97 m off the place asked for, and
        /// [`LANDING_TOLERANCE`] would refuse it if the offerer had not been walked out
        /// to [`AWAY`] first.
        PositionOfTheTarget,
        /// The same packet routed to the offerer's own peer, which is a region sending
        /// an instant message to the wrong viewer. [`misrouted`] recognizes it on the
        /// offerer's circuit and the row is a FAIL and not a MISSING; `Unanswered`
        /// below is the shape that reads as silence, and the one the live run got.
        RoutedToTheOfferer,
        /// No (254) at all, because the region has no arm for the (70): the offer half
        /// of the lure is not ported -- `crates/ferroan-scene/src/frame/scene_lure.rs`
        /// says so outright -- and Q863 landed the `TeleportLureRequest` (71) the
        /// acceptor answers with and left `StartLure` out. The acceptor is left with
        /// nothing to read and the wait runs out, so the step is a MISSING and not a
        /// FAIL, which is what `fixtures/first-hour/gaps.txt` needs a line for.
        Unanswered,
    }

    /// What the loopback region's user management answers a people search with.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Rows {
        /// The query looked up in the accounts the region holds, and the avatar whose
        /// name it is answered with. A name it holds no account for finds nobody, which
        /// is a reply with no row in it and not a refusal.
        Found,
        /// Two strangers and neither of the accounts it holds.
        SomebodyElse,
        /// No row at all, which `SendAvatarPickerReply` still sends (3106-3112 at
        /// Pin10): the count byte is zero and the datagram goes out.
        Empty,
    }

    /// What the loopback region answers a `LogoutRequest` (252) with, and whose
    /// session id the (253) it sends carries.
    ///
    /// `SendLogoutPacket` writes the departing agent and session at
    /// `LLClientView.cs` 3425-3426, so the two ids are the whole of what a reply
    /// says about which session it closes. A separate name from the module's own
    /// [`Logout`] fold input for the same reason [`Routing`] is separate from
    /// [`Offer`]: one is the step's verdict about a logout and the other is a
    /// region's behaviour about one, and the first is read from a `Heard` while
    /// the second is written by the test.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Closing {
        /// The request's own session id back, which is the pin's.
        ItsOwn,
        /// The **other** viewer's session id, which `stage` gives the second
        /// circuit. The reply decodes and is a (253) and names neither half of the
        /// session being closed, so the session that reads it has no
        /// acknowledgement and its wait runs out.
        AnotherSession(Uuid),
        /// No (253) at all.
        Silent,
    }

    /// The session id [`closing_session_id`] writes into the (253), and `None` for a
    /// region that sends no (253).
    fn closing_session_id(closing: Closing, request: &LogoutRequest) -> Option<Uuid> {
        match closing {
            Closing::ItsOwn => Some(request.agent_data.session_id),
            Closing::AnotherSession(session) => Some(session),
            Closing::Silent => None,
        }
    }

    /// What the loopback region answers each of the five doors with. Every field
    /// defaults to the pin's own behaviour on that door, so a test names the one door
    /// it breaks and leaves the other four alone.
    #[derive(Clone, Copy)]
    struct Shapes {
        travel: Travel,
        landmark: Landmark,
        create: Create,
        /// The sentence `ClientOnSetHome` sends, and `None` for the region that sends
        /// no alert at all. `Some("")` is an alert with no text in it, which
        /// `Util.StringToBytes256` hands back as an empty field.
        alert: Option<&'static str>,
        offer: Routing,
        rows: Rows,
        closing: Closing,
    }

    impl Default for Shapes {
        fn default() -> Self {
            Self {
                travel: Travel::LandWhereAsked,
                landmark: Landmark::Land,
                create: Create::Numbered,
                alert: Some(HOME_SET),
                offer: Routing::AsThePinWritesIt,
                rows: Rows::Found,
                closing: Closing::ItsOwn,
            }
        }
    }

    /// One account the loopback region's user service holds.
    struct Person {
        first: String,
        last: String,
    }

    // -- the ladder ------------------------------------------------------------------

    #[test]
    fn the_handled_list_and_the_door_ladder_agree() {
        // [`HANDLED`] and [`door_of`] are two spellings of one list, and the walk asks
        // [`handled`] and reaches [`door_of`] through it: a step named in one and not
        // the other is either delegated to a module that has no door for it or knocked
        // on by a module that was never told. The list is held apart from the two
        // beside it, [`super::q937::HANDLED`] and [`super::people_travel::HANDLED`], in
        // the same loop: `knock` asks those two before this one, so a step either of
        // them claims would never reach here.
        let doors = [
            ("teleport-landmark", Door::Landmark),
            ("teleport-home", Door::Home),
            ("teleport-offer", Door::Offer),
            ("find-person", Door::FindPerson),
            ("log-out-in", Door::Relogin),
        ];
        for (id, door) in doors {
            assert_eq!(door_of(id), Some(door), "{id} has no door of its own");
            assert!(handled(id), "{id} is not in the handled list");
            assert!(
                !super::people_travel::handled(id),
                "{id} is handled by two modules, and the walk asks the first one"
            );
            assert!(
                !super::super::q937::handled(id),
                "{id} is handled by two modules, and the walk asks the first one"
            );
        }
        assert_eq!(
            doors.len(),
            HANDLED.len(),
            "this module's ladder and its handled list are different lengths"
        );
        for id in [
            "",
            "walk",
            "select-land",
            "create-group",
            "join-group",
            "leave-group",
        ] {
            assert!(
                door_of(id).is_none(),
                "{id} has a door it is not handled by"
            );
            assert!(!handled(id), "{id} is in the handled list and has no door");
        }
        // The two lists beside this one, read off their own modules and not written out
        // here, so a step either of them grows is held against this one without this
        // test being told about it.
        for id in super::super::q937::HANDLED
            .iter()
            .chain(super::people_travel::HANDLED.iter())
        {
            assert!(
                door_of(id).is_none(),
                "{id} is claimed by another module and has a door of this module's"
            );
            assert!(!handled(id), "{id} is in the handled list and has no door");
        }
    }

    #[test]
    fn every_handled_step_is_a_step_of_the_walk_and_is_knocked() {
        // A step this module knocks on that is not in [`crate::first_hour::STEPS`] would
        // be refused by [`Step::find`] at run time and would never be reached, and one
        // that is in the list but not in [`crate::first_hour::KNOCKED`] would be read
        // off the page as untried by the compare side while this walk did it.
        for id in HANDLED {
            let step = Step::find(id).unwrap_or_else(|| panic!("{id} is not a step of the walk"));
            assert_eq!(step.id, *id);
            assert!(
                first_hour::KNOCKED.contains(id),
                "{id} is handled but the walk does not say it knocks on it"
            );
        }
    }

    #[test]
    fn the_relogin_step_is_the_last_step_of_the_walk() {
        // The item's order rule, held from the end of the list: `log-out-in` ends the
        // session the other four doors run on, so whatever they changed has to be
        // changed before it and nothing may be walked after it. Q931's
        // `edit-shirt-save` used to sit behind it at 39 and broke the rule rather than
        // preserving it, because the edit posts to a capability the **first** login
        // cached -- `BunchOfCaps.cs` 246 registers a fresh path on the new login and
        // `CapsHandlers.cs` 139 removes the old POST handler -- so an edit run after
        // the relogin gets an HTTP 404 before it can edit anything, which both saved
        // recordings of 1 January 2027 show. The two traded places and the test now
        // holds the rule at the end of the list instead of at the one knocked step
        // behind the relogin.
        let order: Vec<&str> = first_hour::STEPS.iter().map(|step| step.id).collect();
        let here = order
            .iter()
            .position(|id| *id == "log-out-in")
            .expect("the walk does not knock on the relogin");
        assert_eq!(
            order[here], "log-out-in",
            "the relogin is not where this test looked for it"
        );
        assert_eq!(
            order[order.len() - 1],
            "log-out-in",
            "a step was put behind the relogin, so whatever it changes is changed in a \
             session the relogin replaced"
        );
        for id in HANDLED {
            if *id == "log-out-in" {
                continue;
            }
            let at = order
                .iter()
                .position(|step| *step == *id)
                .expect("a handled step that is not a step of the walk");
            assert!(
                at < here,
                "{id} is walked after the relogin, so what it changed is gone before it runs"
            );
        }
        // And the step immediately in front of it is the one that traded places with
        // it, which is the pair the rule is about and not an inference from the two
        // assertions above: either of them alone would still hold with the shirt edit
        // anywhere in front.
        assert_eq!(
            order[here - 1],
            "edit-shirt-save",
            "the shirt edit is no longer the step immediately in front of the relogin"
        );
    }

    #[test]
    fn the_two_travel_places_are_off_the_column_the_pin_substitutes_on() {
        // The pin replaces a position failing `PositionIsInCurrentRegion` with
        // `(128, 128, 128)` and one of exactly `(128, 128, 22.5)` with the region's
        // default landing point (`EntityTransferModule.cs` 709-718 at Pin10), and
        // [`super::people_travel::horizontal_gap`] drops `Z`, so both read as
        // `(128, 128)` and a landing at either satisfies a check for any place on that
        // column at zero metres.
        //
        // [`super::HERE`] **is** on that column and is not in the loop, which is a fact
        // about the pin and not a hole this module leaves: 709-713 substitutes a
        // position that is not inside the region, and `HERE` is inside it, so a request
        // for `HERE` is never the position substituted. The substituted place is a
        // position read out of a landmark's text or handed over from another region, and
        // [`super::people_travel`]'s own substituted-place test holds that case for the
        // leg that asks for [`AWAY`]. What this loop holds is the two places the steps
        // here ask for that are not `HERE`, neither of which is on the column.
        for (name, at) in [("the home place", HOME), ("the away place", AWAY)] {
            for (substituted, what) in [
                (
                    Vec3::new(128.0, 128.0, 128.0),
                    "the substitution of 709-713",
                ),
                (
                    Vec3::new(128.0, 128.0, 30.0),
                    "the default landing point of 709-718",
                ),
            ] {
                let off = super::people_travel::horizontal_gap(at, substituted);
                assert!(
                    off > LANDING_TOLERANCE,
                    "{name} is {off:.1} m from {what} on the same column, so a landing \
                     there would satisfy the check at zero metres"
                );
            }
        }
        // And the two places the walk uses are apart, which is what makes the offer
        // step's load-bearing: a `dest` built from the target would name a place this
        // far from the offerer's and [`offer_read`] would refuse it.
        let off = super::people_travel::horizontal_gap(HERE, AWAY);
        assert!(
            off > LANDING_TOLERANCE,
            "the two places the walk teleports between are {off:.1} m apart, so an offer \
             built from either viewer would name the same place and the hole would be \
             invisible"
        );
    }

    /// The waits [`budget`] carries, held against the waits the slowest door can spend,
    /// counted off this file's own source.
    ///
    /// A door's chunk runs from its declaration to the next one, and a wait is a line
    /// that names `first_hour::STEP_WAIT` and does not begin with a slash: the module's
    /// prose names the constant often and only an argument spends it. The offer door is
    /// `offer` and the [`take_offer`] it awaits, because the walk awaits one inside the
    /// other, and the way back is no door of its own -- [`back`] spends
    /// [`super::people_travel::RETURN_WAIT`], which [`budget`] carries once for every
    /// door and not once per wait.
    ///
    /// The count is a text and not a run because the overshoot it holds is unreachable on
    /// every shape the driven tests hand a region: a leg that ran out returns without
    /// spending the rest and a leg whose answer never came is not spent at all, so only
    /// one of the four can be long and no door reaches the budget. A region answering
    /// all four legs late does reach it -- that is how the two-wait budget was found --
    /// and holding it with a run would put 54 s of sleeps into every run of this suite
    /// against a 12 s margin on a loaded host.
    ///
    /// What the count does not see is the relogin's spend that is not a wait of this
    /// file: [`super::super::fetch_witness`]'s own wait, the third of the three the door
    /// spends and the one the count cannot see because it is spent in a function of
    /// [`super::super`], and [`super::super::enter`]'s HTTP login, whose 90 s allowance
    /// is `login.rs`'s and not the module's. That login is why the header states the
    /// figure for the four doors that travel and names the relogin beside it, and why the
    /// count here is of waits and not of seconds: a scan of this file can see a wait and
    /// cannot see an allowance spent inside a function of [`super::super`]'s.
    #[test]
    fn the_budget_carries_the_waits_the_slowest_door_can_spend() {
        let source = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/scenario/first_hour_teleports.rs"
        ));
        let waits_in = |name: &str| -> usize {
            let needle = format!("async fn {name}(");
            let at = source
                .find(&needle)
                .unwrap_or_else(|| panic!("the module's own source declares no `{needle}`"));
            let body = &source[at..];
            let end = body.find("\nasync fn ").unwrap_or(body.len());
            body[..end]
                .lines()
                .filter(|line| {
                    let text = line.trim_start();
                    !text.starts_with("//") && text.contains("first_hour::STEP_WAIT")
                })
                .count()
        };

        let slowest = [
            ("the landmark door", waits_in("landmark")),
            ("the home door", waits_in("home")),
            (
                "the offer door and the take_offer it awaits",
                waits_in("offer") + waits_in("take_offer"),
            ),
            ("the people search", waits_in("find_person")),
            ("the relogin", waits_in("relogin")),
        ]
        .into_iter()
        .max_by_key(|(_, waits)| *waits)
        .expect("five doors were measured");

        let slack = super::people_travel::SETTLE + super::people_travel::RETURN_WAIT + SLACK;
        let carried = budget().saturating_sub(slack).as_secs() / first_hour::STEP_WAIT.as_secs();
        assert!(
            carried >= slowest.1 as u64,
            "{}: {} waits of STEP_WAIT, and the region's budget carries {}",
            slowest.0,
            slowest.1,
            carried,
        );
    }

    // -- the readers -----------------------------------------------------------------

    /// A (267) naming `who`'s item `item` under `callback`, stored in `folder` and
    /// pointing at `asset` -- the shape `SendInventoryItemCreateUpdate` writes.
    fn created(
        who: Uuid,
        item: Uuid,
        callback: u32,
        folder: Uuid,
        asset: Uuid,
    ) -> UpdateCreateInventoryItem {
        let mut update = UpdateCreateInventoryItem::default();
        update.agent_data.agent_id = who;
        update.agent_data.sim_approved = true;
        update
            .inventory_data
            .push(update_create_inventory_item::InventoryData {
                item_id: item,
                folder_id: folder,
                callback_id: callback,
                asset_id: asset,
                ..Default::default()
            });
        update
    }

    /// A (135) alerting `who` with `text` **as it goes on the wire**, which is what
    /// makes this a builder of the packet and not of the sentence.
    ///
    /// `SendAgentAlertMessage`'s rule at 3237 at Pin10 puts a slash in front of a
    /// message that is not modal, carries neither `ALERT: ` nor `NOTIFY: ` and is not
    /// one of the two sentences the rule names itself -- and `Home position set.` is one
    /// of those two, so the alert the successful write sends is the sentence with no
    /// slash while the one a failed write sends is `"/Set Home request failed."`. The
    /// rule is the region's writer and [`home_read`] is not, which is why the builder
    /// takes the wire form and the call sites spell the slash themselves.
    fn alerting(who: Uuid, text: &str) -> AgentAlertMessage {
        let mut alert = AgentAlertMessage::default();
        alert.agent_data.agent_id = who;
        alert.alert_data.message = str_field(text);
        alert
    }

    /// A (254) `from` sent to `to`, carrying `name` under the offer's text at `at` and
    /// [`DEST`] as its destination -- `LureModule.OnStartLure`'s shape, and the one
    /// every wrong-answer case below starts from and then changes one field of.
    fn offering(from: Uuid, to: Uuid, name: &str, at: Vec3) -> ImprovedInstantMessage {
        let mut message = ImprovedInstantMessage::default();
        message.agent_data.agent_id = from;
        // 1183 at Pin10: `UUID.Zero.ToBytes(data, 26); // 42  sessionID  zero?? TO check`.
        message.agent_data.session_id = Uuid::nil();
        message.message_block.to_agent_id = to;
        message.message_block.position = at;
        message.message_block.dialog = OFFER_DIALOG;
        // 1197-1202: the constructor's `imSessionID`, which the lure hands `dest`, and
        // the XOR of the two agent ids only when it is zero.
        message.message_block.id = DEST;
        message.message_block.from_agent_name = str_field(name);
        message.message_block.message = str_field(OFFER_TEXT);
        message
    }

    /// One row of a (28).
    fn row(avatar: Uuid, first: &str, last: &str) -> avatar_picker_reply::Data {
        avatar_picker_reply::Data {
            avatar_id: avatar,
            first_name: str_field(first),
            last_name: str_field(last),
        }
    }

    #[test]
    fn a_landmark_create_numbers_the_asset_and_a_nil_one_refuses_the_request() {
        let want = first_hour_inventory::Create {
            callback: LANDMARK_CALLBACK,
            folder: FOLDER,
            source: None,
        };
        let item = Cell::new(Uuid::nil());
        let asset = Cell::new(Uuid::nil());
        let read = landmark_answer(
            &packet_of(
                UpdateCreateInventoryItem::ID,
                &created(walker_of(), ITEM, LANDMARK_CALLBACK, FOLDER, ASSET),
            ),
            Where::Owner,
            walker_of(),
            &want,
            &item,
            &asset,
        );
        assert!(
            matches!(read, Read::Answer),
            "a create that numbered the asset was not the answer"
        );
        assert_eq!(
            item.get(),
            ITEM,
            "the item the step holds is not the one the region numbered"
        );
        assert_eq!(
            asset.get(),
            ASSET,
            "the step holds the asset and not the item, because the (65) carries an asset \
             id at 10709-10755"
        );

        let item = Cell::new(Uuid::nil());
        let asset = Cell::new(Uuid::nil());
        let read = landmark_answer(
            &packet_of(
                UpdateCreateInventoryItem::ID,
                &created(walker_of(), ITEM, LANDMARK_CALLBACK, FOLDER, Uuid::nil()),
            ),
            Where::Owner,
            walker_of(),
            &want,
            &item,
            &asset,
        );
        assert_eq!(
            wrong_of(read),
            "an inventory create for callback 904 that numbered no asset for the landmark \
             to point at",
            "a nil asset is the **home** request at 10750, so sending one would ask a \
             different step's question and answer it"
        );
        assert!(
            item.get().is_nil() && asset.get().is_nil(),
            "a refused create wrote ids the step would then send"
        );
    }

    #[test]
    fn a_landmark_create_that_is_not_this_step_s_answer_is_traffic() {
        let want = first_hour_inventory::Create {
            callback: LANDMARK_CALLBACK,
            folder: FOLDER,
            source: None,
        };
        let item = Cell::new(Uuid::nil());
        let asset = Cell::new(Uuid::nil());
        // Another callback of this walk's -- 901 to 903 are the notecard, the script and
        // the copy -- which is `CreateRead::Other` and not a wrong answer.
        let read = landmark_answer(
            &packet_of(
                UpdateCreateInventoryItem::ID,
                &created(walker_of(), ITEM, LANDMARK_CALLBACK + 1, FOLDER, ASSET),
            ),
            Where::Owner,
            walker_of(),
            &want,
            &item,
            &asset,
        );
        assert!(
            matches!(read, Read::Other),
            "another step's create was read as this one's"
        );
        // A create on the observer's circuit is traffic for the same reason a landing is.
        let read = landmark_answer(
            &packet_of(
                UpdateCreateInventoryItem::ID,
                &created(walker_of(), ITEM, LANDMARK_CALLBACK, FOLDER, ASSET),
            ),
            Where::Chat,
            walker_of(),
            &want,
            &item,
            &asset,
        );
        assert!(
            matches!(read, Read::Other),
            "a create on the other circuit was read"
        );
        // A create naming another agent is `CreateRead::Wrong` and passes through.
        let read = landmark_answer(
            &packet_of(
                UpdateCreateInventoryItem::ID,
                &created(stranger(), ITEM, LANDMARK_CALLBACK, FOLDER, ASSET),
            ),
            Where::Owner,
            walker_of(),
            &want,
            &item,
            &asset,
        );
        assert!(
            wrong_of(read).contains("an inventory create for"),
            "a create for another agent was not passed through as a wrong answer"
        );
        assert!(item.get().is_nil());
        // And one that would not decode is a wrong answer, because the message number
        // has already been matched.
        let read = landmark_answer(
            &short_body(UpdateCreateInventoryItem::ID, 3),
            Where::Owner,
            walker_of(),
            &want,
            &item,
            &asset,
        );
        assert_eq!(wrong_of(read), "an inventory create that would not decode");
    }

    #[test]
    fn the_set_home_alert_ends_the_wait_and_carries_its_text_out() {
        // The text cannot be the [`super::Read`]'s payload, because a wrong answer does
        // not end a wait and an answer does: a reader that returned the sentence as a
        // wrong answer would spend the whole of [`first_hour::STEP_WAIT`] on a region
        // that had answered in the first millisecond.
        let seen = Cell::new(None);
        let read = home_read(
            &packet_of(AgentAlertMessage::ID, &alerting(walker_of(), HOME_SET)),
            Where::Owner,
            Where::Owner,
            walker_of(),
            &seen,
        );
        assert!(
            matches!(read, Read::Answer),
            "the alert the pin sends is not the answer"
        );
        assert_eq!(
            seen.take().as_deref(),
            Some(HOME_SET),
            "the text was not carried out, so the gate below [`home`] would read the \
             successful write as a wrong one"
        );

        // The slash rule is the region's and not the step's: `SendAgentAlertMessage`
        // writes 3237 and `home_read` reads what it finds, so the failed write's sentence
        // arrives with a slash in front of it and the reader carries the slash out too.
        let seen = Cell::new(None);
        let read = home_read(
            &packet_of(
                AgentAlertMessage::ID,
                &alerting(walker_of(), "/Set Home request failed."),
            ),
            Where::Owner,
            Where::Owner,
            walker_of(),
            &seen,
        );
        assert!(matches!(read, Read::Answer));
        assert_eq!(seen.take().as_deref(), Some("/Set Home request failed."));

        // An alert with no text at all, which `Util.StringToBytes256` hands back empty.
        let seen = Cell::new(None);
        let read = home_read(
            &packet_of(AgentAlertMessage::ID, &alerting(walker_of(), "")),
            Where::Owner,
            Where::Owner,
            walker_of(),
            &seen,
        );
        assert!(matches!(read, Read::Answer));
        assert_eq!(seen.take().as_deref(), Some(""));
    }

    #[test]
    fn an_alert_that_is_not_this_walker_s_is_traffic() {
        let seen = Cell::new(None);
        let read = home_read(
            &packet_of(AgentAlertMessage::ID, &alerting(stranger(), HOME_SET)),
            Where::Owner,
            Where::Owner,
            walker_of(),
            &seen,
        );
        assert!(
            matches!(read, Read::Other),
            "an alert for another avatar ended the wait"
        );
        assert!(
            seen.take().is_none(),
            "another avatar's text was carried out"
        );
        // The other circuit.
        let read = home_read(
            &packet_of(AgentAlertMessage::ID, &alerting(walker_of(), HOME_SET)),
            Where::Chat,
            Where::Owner,
            walker_of(),
            &seen,
        );
        assert!(matches!(read, Read::Other));
        // Another message number.
        let read = home_read(
            &packet_of(LogoutReply::ID, &LogoutReply::default()),
            Where::Owner,
            Where::Owner,
            walker_of(),
            &seen,
        );
        assert!(matches!(read, Read::Other));
        // A (135) that would not decode.
        let read = home_read(
            &short_body(AgentAlertMessage::ID, 3),
            Where::Owner,
            Where::Owner,
            walker_of(),
            &seen,
        );
        assert_eq!(wrong_of(read), people_travel::UNDECODABLE);
    }

    #[test]
    fn an_offer_the_pin_writes_is_the_answer_and_carries_the_destination_out() {
        let offer = offer_of(walker_of(), Uuid::from_u128(0xB5), AWAY);
        let dest = Cell::new(Uuid::nil());
        let read = offer_read(
            &packet_of(
                ImprovedInstantMessage::ID,
                &offering(walker_of(), Uuid::from_u128(0xB5), "First Resident", AWAY),
            ),
            Where::Chat,
            Where::Chat,
            &offer,
            &dest,
        );
        assert!(
            matches!(read, Read::Answer),
            "the pin's own offer was not the answer"
        );
        assert_eq!(
            dest.get(),
            DEST,
            "the destination was not carried out, so [`take_offer`] would send a nil lure \
             id and ask the home step's question"
        );
    }

    #[test]
    fn an_offer_that_is_not_the_pin_s_is_a_wrong_answer() {
        let offer = offer_of(walker_of(), Uuid::from_u128(0xB5), AWAY);
        let reader = |message: &ImprovedInstantMessage| {
            let dest = Cell::new(Uuid::nil());
            offer_read(
                &packet_of(ImprovedInstantMessage::ID, message),
                Where::Chat,
                Where::Chat,
                &offer,
                &dest,
            )
        };
        // `dest` is checked before the name and the text, so a wrong name or text still
        // answers and the destination is carried out: eight checks in the pin's own
        // write order and the first seven are all before it.
        let mut message = offering(walker_of(), Uuid::from_u128(0xB5), "First Resident", AWAY);
        message.agent_data.session_id = Uuid::from_u128(7);
        assert!(
            wrong_of(reader(&message)).contains("carried session"),
            "a session id where the pin writes none was not refused"
        );
        let message = offering(walker_of(), stranger(), "First Resident", AWAY);
        assert!(
            wrong_of(reader(&message)).contains("not to the acceptor"),
            "an offer addressed to another avatar was not refused"
        );
        let message = offering(walker_of(), Uuid::from_u128(0xB5), "First Resident", HERE);
        assert!(
            wrong_of(reader(&message)).contains("m from where the offerer stands"),
            "an offer naming a place 16.97 m off was not refused, which is the hole a `dest` \
             built from the target opens"
        );
        let message = offering(
            walker_of(),
            Uuid::from_u128(0xB5),
            "First Resident",
            Vec3::NAN,
        );
        assert!(
            wrong_of(reader(&message)) == NO_OFFER_PLACE,
            "a place that is not finite was not refused in front of the comparison, which \
             is false against it however far the walker is"
        );
        let mut message = offering(walker_of(), Uuid::from_u128(0xB5), "First Resident", AWAY);
        message.message_block.dialog = 25;
        assert!(
            wrong_of(reader(&message)).contains("and not the 22"),
            "the god-like dialog was not refused"
        );
        let mut message = offering(walker_of(), Uuid::from_u128(0xB5), "First Resident", AWAY);
        message.message_block.id = Uuid::nil();
        assert!(
            wrong_of(reader(&message)).contains("numbered no destination"),
            "an offer with no destination was not refused, and a nil lure id is the home \
             request"
        );
        let message = offering(walker_of(), Uuid::from_u128(0xB5), "Chat Resident", AWAY);
        assert!(
            wrong_of(reader(&message)).contains("under the name"),
            "an offer under another name was not refused"
        );
        let mut message = offering(walker_of(), Uuid::from_u128(0xB5), "First Resident", AWAY);
        message.message_block.message = str_field("some other offer");
        assert!(
            wrong_of(reader(&message)).contains("and not the text the offerer sent"),
            "an offer carrying another text was not refused"
        );
        // A (254) that would not decode, and one that is not a (254) at all.
        let read = offer_read(
            &short_body(ImprovedInstantMessage::ID, 3),
            Where::Chat,
            Where::Chat,
            &offer,
            &Cell::new(Uuid::nil()),
        );
        assert_eq!(wrong_of(read), people_travel::UNDECODABLE);
    }

    #[test]
    fn a_254_on_the_offerer_s_circuit_is_a_routing_failure_and_not_traffic() {
        // `MessageTransferModule.SendInstantMessage` selects the recipient's presence by
        // `toAgentID` (160-162 at Pin10) and sends to that client's circuit (168), so a
        // (254) that arrives at the offerer is a region routing it to the wrong viewer.
        // [`misrouted`] recognizes this request's invitation on the wrong circuit and
        // reports the routing, and everything else there stays ignorable: a packet that
        // is not a (254), one that would not decode, and one carrying any of the five
        // fields that identify the request differently.
        let offer = offer_of(walker_of(), Uuid::from_u128(0xB5), AWAY);
        let reader = |packet: &IncomingPacket| {
            offer_read(
                packet,
                Where::Owner,
                Where::Chat,
                &offer,
                &Cell::new(Uuid::nil()),
            )
        };
        let read = reader(&packet_of(
            ImprovedInstantMessage::ID,
            &offering(walker_of(), Uuid::from_u128(0xB5), "First Resident", AWAY),
        ));
        assert_eq!(
            wrong_of(read),
            format!(
                "an offer from {} addressed to {} that the region routed to the offerer's \
                 circuit instead of the acceptor's circuit, where \
                 `MessageTransferModule.SendInstantMessage` 160-168 sends it",
                walker_of(),
                Uuid::from_u128(0xB5)
            ),
            "this request's invitation on the offerer's circuit was not reported as a \
             routing failure"
        );
        // The destination and the position are not part of the identity: a misrouted
        // invitation carrying neither is still this request's on the wrong circuit.
        let mut message = offering(walker_of(), Uuid::from_u128(0xB5), "First Resident", AWAY);
        message.message_block.id = Uuid::nil();
        message.message_block.position = HERE;
        assert!(
            wrong_of(reader(&packet_of(ImprovedInstantMessage::ID, &message)))
                .contains("routed to"),
            "a misrouted invitation with no destination and a stale position was not \
             recognized"
        );
        // Everything else on the circuit, each one field of the packet above.
        for traffic in [
            packet_of(LogoutReply::ID, &LogoutReply::default()),
            short_body(ImprovedInstantMessage::ID, 3),
            packet_of(
                ImprovedInstantMessage::ID,
                &offering(stranger(), Uuid::from_u128(0xB5), "First Resident", AWAY),
            ),
            packet_of(
                ImprovedInstantMessage::ID,
                &offering(walker_of(), stranger(), "First Resident", AWAY),
            ),
        ] {
            assert!(
                matches!(reader(&traffic), Read::Other),
                "traffic on the offerer's circuit was read as a routing failure"
            );
        }
        let mut message = offering(walker_of(), Uuid::from_u128(0xB5), "First Resident", AWAY);
        message.message_block.dialog = 25;
        assert!(matches!(
            reader(&packet_of(ImprovedInstantMessage::ID, &message)),
            Read::Other
        ));
        let message = offering(walker_of(), Uuid::from_u128(0xB5), "Chat Resident", AWAY);
        assert!(matches!(
            reader(&packet_of(ImprovedInstantMessage::ID, &message)),
            Read::Other
        ));
        let mut message = offering(walker_of(), Uuid::from_u128(0xB5), "First Resident", AWAY);
        message.message_block.message = str_field("some other offer");
        assert!(matches!(
            reader(&packet_of(ImprovedInstantMessage::ID, &message)),
            Read::Other
        ));
    }

    #[test]
    fn an_offer_with_no_sender_is_a_wrong_answer_and_another_agent_s_is_traffic() {
        // The sender check on the acceptor's own circuit, and the order it sits in: a
        // nil sender is a wrong answer and another agent's is traffic, so the two are
        // read apart by the nil and not by the comparison.
        let offer = offer_of(walker_of(), Uuid::from_u128(0xB5), AWAY);
        let reader = |message: &ImprovedInstantMessage| {
            offer_read(
                &packet_of(ImprovedInstantMessage::ID, message),
                Where::Chat,
                Where::Chat,
                &offer,
                &Cell::new(Uuid::nil()),
            )
        };
        let mut message = offering(Uuid::nil(), Uuid::from_u128(0xB5), "First Resident", AWAY);
        message.message_block.id = Uuid::nil();
        assert!(
            wrong_of(reader(&message)) == "an offer with no sender at all",
            "an offer with no sender was read as another agent's traffic"
        );
        let message = offering(stranger(), Uuid::from_u128(0xB5), "First Resident", AWAY);
        assert!(
            matches!(reader(&message), Read::Other),
            "another agent's offer on the acceptor's circuit was read as a wrong answer"
        );
    }

    #[test]
    fn a_people_search_that_finds_the_avatar_answers() {
        let want = Uuid::from_u128(0xB5);
        let read = picker_read(
            &packet_of(
                AvatarPickerReply::ID,
                &picking(
                    walker_of(),
                    PICKER_QUERY_ID,
                    &[row(want, "Chat", "Resident")],
                ),
            ),
            Where::Owner,
            Where::Owner,
            walker_of(),
            want,
        );
        assert!(matches!(read, Read::Answer));
        // The row is looked for and not counted: a search that answered with the avatar
        // in the third place still answers.
        let read = picker_read(
            &packet_of(
                AvatarPickerReply::ID,
                &picking(
                    walker_of(),
                    PICKER_QUERY_ID,
                    &[
                        row(stranger(), "Nobody", "Resident"),
                        row(want, "Chat", "Resident"),
                    ],
                ),
            ),
            Where::Owner,
            Where::Owner,
            walker_of(),
            want,
        );
        assert!(matches!(read, Read::Answer));
    }

    #[test]
    fn a_people_search_that_finds_somebody_else_is_a_wrong_answer_naming_every_row() {
        let want = Uuid::from_u128(0xB5);
        let read = picker_read(
            &packet_of(
                AvatarPickerReply::ID,
                &picking(
                    walker_of(),
                    PICKER_QUERY_ID,
                    &[
                        row(stranger(), "Nobody", "Resident"),
                        row(stranger(), "Nobody", "Else"),
                    ],
                ),
            ),
            Where::Owner,
            Where::Owner,
            walker_of(),
            want,
        );
        let listed = wrong_of(read);
        assert!(
            listed.contains("2 row(s) and none of them is"),
            "the note carries a count and not the rows: {listed}"
        );
        assert!(
            listed.contains("Nobody Resident") && listed.contains("Nobody Else"),
            "a row's names are not in the note: {listed}"
        );
        // No row at all is the region's answer and not its silence, and it names no rows.
        let read = picker_read(
            &packet_of(
                AvatarPickerReply::ID,
                &picking(walker_of(), PICKER_QUERY_ID, &[]),
            ),
            Where::Owner,
            Where::Owner,
            walker_of(),
            want,
        );
        assert!(
            wrong_of(read).starts_with("a people search answered with no row at all"),
            "an empty reply was not named as one"
        );
    }

    #[test]
    fn a_people_search_that_is_not_this_step_s_reply_is_traffic_or_wrong() {
        let want = Uuid::from_u128(0xB5);
        // Another query, which is the region answering a search this step never sent.
        let read = picker_read(
            &packet_of(
                AvatarPickerReply::ID,
                &picking(
                    walker_of(),
                    Uuid::from_u128(9),
                    &[row(want, "Chat", "Resident")],
                ),
            ),
            Where::Owner,
            Where::Owner,
            walker_of(),
            want,
        );
        assert!(
            wrong_of(read).contains("and not for the"),
            "a reply numbered for another query was not refused"
        );
        // Another requester, which is traffic.
        let read = picker_read(
            &packet_of(
                AvatarPickerReply::ID,
                &picking(
                    stranger(),
                    PICKER_QUERY_ID,
                    &[row(want, "Chat", "Resident")],
                ),
            ),
            Where::Owner,
            Where::Owner,
            walker_of(),
            want,
        );
        assert!(
            matches!(read, Read::Other),
            "a reply for another requester was read"
        );
        // The other circuit.
        let read = picker_read(
            &packet_of(
                AvatarPickerReply::ID,
                &picking(
                    walker_of(),
                    PICKER_QUERY_ID,
                    &[row(want, "Chat", "Resident")],
                ),
            ),
            Where::Chat,
            Where::Owner,
            walker_of(),
            want,
        );
        assert!(matches!(read, Read::Other));
        // A (28) that would not decode.
        let read = picker_read(
            &short_body(AvatarPickerReply::ID, 3),
            Where::Owner,
            Where::Owner,
            walker_of(),
            want,
        );
        assert_eq!(wrong_of(read), people_travel::UNDECODABLE);
    }

    #[test]
    fn the_relogin_fold_says_one_thing_per_shape() {
        // Six invocations over six of the fold's eight shapes, and the fold is the
        // whole of the step's reasoning: three of its four halves need a login server
        // and a loopback region between them, so the shapes that need neither are read
        // here. The two the review asked for are in
        // `the_relogin_step_does_not_pass_on_the_fetch_alone` below, the arm the
        // required baseline withholds a PASS on is in
        // `the_relogin_step_does_not_pass_without_a_worn_outfit` after that, and the
        // four sentences the PASS is built from are in the test after that one.
        let arrived = || Heard {
            answer: Some("an arrival".to_string()),
            ..Default::default()
        };
        let fetch_shown = || Heard {
            answer: Some("the item".to_string()),
            ..Default::default()
        };
        // All three of the walk's own values held, which is the shape a walk whose
        // `change-clothes` answered and whose region reported a position reaches: the
        // look at `first_hour_q937.rs` 620 before the first probe and the pair beside
        // it after the probe answered, so one holding a pair and the other not is not a
        // shape the walk can produce.
        let both = Restored {
            place: Some(HERE),
            look: Some(vec![9, 8, 7]),
            worn: Some((WORN_SLOT, ITEM)),
        };

        let silent = relogin_row(
            Logout::Silent,
            Ok(()),
            fetch_shown(),
            &both,
            Heard::default(),
        );
        assert!(silent.answer.is_none() && silent.wrong.is_none() && silent.error.is_none());
        assert!(matches!(
            resolve(&silent),
            (first_hour::Verdict::Missing, _)
        ));

        let broken = relogin_row(
            Logout::Broken("the circuit went away".to_string()),
            Ok(()),
            Heard::default(),
            &both,
            Heard::default(),
        );
        assert_eq!(broken.error.as_deref(), Some("the circuit went away"));
        assert!(matches!(resolve(&broken), (first_hour::Verdict::Fail, _)));

        let refused = relogin_row(
            Logout::Answered,
            Err("the login endpoint refused".to_string()),
            Heard::default(),
            &both,
            Heard::default(),
        );
        assert_eq!(refused.error.as_deref(), Some("the login endpoint refused"));

        let unshown = relogin_row(Logout::Answered, Ok(()), arrived(), &both, Heard::default());
        assert!(unshown.answer.is_none());
        assert!(
            unshown
                .wrong
                .as_deref()
                .is_some_and(|note| note.contains("does not show the item")),
            "the fetch's silence was not recorded as a wrong answer"
        );

        let shown = relogin_row(Logout::Answered, Ok(()), arrived(), &both, fetch_shown());
        assert_eq!(shown.wrong, None);
        // The name is a literal and not `super::super::name_of_id(LogoutReply::ID)`
        // written a second time: the fold builds its row with that helper, so a test that
        // rebuilds the expected text with it reads the answer out of the code under test,
        // and a `name_of_id` that misnamed the message would move both sides together and
        // leave this green. The literal is the pin's own name for the reply
        // `SendLogoutPacket` writes out of `PacketType.LogoutReply`
        // (`LLClientView.cs` 3414-3437 at Pin10), and the capture at
        // `fixtures/child-view/trace.json` 119-124 spells it the same.
        assert_eq!(
            shown.answer.as_deref(),
            Some(
                "LogoutReply, the walker came back at the place it stood and in the look it was \
                 wearing, with the item it had on in wearable type 4, and the fetch shows the walk's item"
            ),
            "the PASS does not name the message the step's witness is, what the walker came back \
             as, or the slot the walk's pair held. The 4 is the pin's `AvatarWearable.SHIRT` \
             (`AvatarWearable.cs` 50-55) written out here and not interpolated from \
             [`WORN_SLOT`], for the reason the literal `LogoutReply` above is: an expectation \
             built out of the value the test handed the fold moves with it"
        );
        assert!(matches!(resolve(&shown), (first_hour::Verdict::Pass, _)));

        // The arrival's own wrong answer stands in front of the fold's, which is what
        // merging `restored.wrong` buys: a region that logged the walker back in
        // somewhere else has answered, and the row has to say where it put them and
        // not only that the item is there.
        let off = relogin_row(
            Logout::Answered,
            Ok(()),
            Heard {
                wrong: Some("the region logged the walker back in 16.9 m from the place it last reported them at".to_string()),
                ..Default::default()
            },
            &both,
            fetch_shown(),
        );
        assert!(off.answer.is_none());
        assert_eq!(
            off.wrong.as_deref(),
            Some(
                "the region logged the walker back in 16.9 m from the place it last reported them at"
            ),
            "the arrival's wrong answer did not stand in front of the fold's"
        );
    }

    /// **The shape the review asked for**, and the one a fold reading only the fetch
    /// cannot see: the region logged the viewer out, still holds the item, and the new
    /// session sent no arrival for either fact.
    ///
    /// Its own test and not a sub-case of the fold above, and the reason is a
    /// reproduction's: libtest stops a test at its first panic, the fold's PASS
    /// assertion for the all-good shape sits in front of these two, and on the same
    /// unfixed code it fails for a related but different reason -- its text no longer
    /// names what the walker came back as. Split, the unfixed fold fails both and this
    /// one fails on the finding alone.
    #[test]
    fn the_relogin_step_does_not_pass_on_the_fetch_alone() {
        // All three of the walk's own values held, so none of the three comparisons is
        // skipped and the shape is the one a walk whose `change-clothes` answered
        // reaches. Neither shape below turns on the pair -- both have an arrival that
        // never answered -- and it is held anyway, because a fold that reached these
        // two arms with nothing in [`Restored::worn`] would be reached by the row the
        // required-baseline arm withholds a PASS on as well.
        let both = Restored {
            place: Some(HERE),
            look: Some(vec![9, 8, 7]),
            worn: Some((WORN_SLOT, ITEM)),
        };
        let fetch_shown = Heard {
            answer: Some("the item".to_string()),
            ..Default::default()
        };

        let no_arrival = relogin_row(
            Logout::Answered,
            Ok(()),
            Heard::default(),
            &both,
            fetch_shown,
        );
        assert!(
            no_arrival.answer.is_none(),
            "the row passed on the fetch alone: {:?}",
            no_arrival.answer
        );
        assert!(matches!(
            resolve(&no_arrival),
            (first_hour::Verdict::Fail, _)
        ));
        assert!(
            no_arrival.wrong.as_deref().is_some_and(
                |note| note.contains("neither an arrival position nor an arrival look")
            ),
            "the arrival's silence was not recorded as a wrong answer"
        );

        let neither = relogin_row(
            Logout::Answered,
            Ok(()),
            Heard::default(),
            &both,
            Heard::default(),
        );
        assert!(matches!(resolve(&neither), (first_hour::Verdict::Fail, _)));
        assert!(
            neither
                .wrong
                .as_deref()
                .is_some_and(|note| note.contains("does not show the item")
                    && note.contains("neither an arrival position nor an arrival look")),
            "the two silences were not named together: {:?}",
            neither.wrong
        );
    }

    /// One sentence per combination of the two values the walk held before the logout,
    /// and the four of them distinct.
    ///
    /// A single sentence for all four would let a PASS claim a comparison that was
    /// skipped: the walk holds no look when `change-clothes`'s rebroadcast never
    /// answered and no place when its region never reported the avatar, and both are
    /// ordinary shapes rather than defects. Held apart from the fold above because the
    /// four are a property of [`Restored`] and not of the fold's arms, and a fold that
    /// stopped calling `claims` would leave it green here and wrong there.
    ///
    /// **A pair is held on all four**, which is not a fifth combination: the fold
    /// withholds a PASS on a walk with no [`Restored::worn`], so the four sentences are
    /// only ever reached through a row that holds one. [`claims`] keeps its four arms
    /// over the two values it was built for and both axes are the fold's own, for the
    /// reason [`relogin_row`]'s paragraph gives.
    ///
    /// **Two of the four are reached through a PASS and two through a wrong answer**,
    /// which is what this round changed and is not a second property: the place is
    /// required, so `look_only` and `neither` -- the two with no place -- take the arm
    /// that withholds it, and their sentences are read off the wrong answer and not off
    /// the answer. `claims` still returns four distinct sentences and the fold still
    /// composes each of them into a row, so a fold that dropped the place arm turns the
    /// last two expectations back into PASSes and fails on the first of them.
    #[test]
    fn the_relogin_row_says_which_of_the_two_facts_it_compared() {
        let row_of = |restored: &Restored| {
            relogin_row(
                Logout::Answered,
                Ok(()),
                Heard {
                    answer: Some("an arrival".to_string()),
                    ..Default::default()
                },
                restored,
                Heard {
                    answer: Some("the item".to_string()),
                    ..Default::default()
                },
            )
        };
        // The sentence the row says, out of whichever of the two fields carries it: a
        // PASS is the answer and a withheld one is the wrong answer beside it, and the
        // four below are one property of [`Restored`] read through both.
        let said = |row: &Heard| {
            row.answer
                .as_deref()
                .or(row.wrong.as_deref())
                .unwrap_or_default()
                .to_string()
        };

        let both = row_of(&Restored {
            place: Some(HERE),
            look: Some(vec![9, 8, 7]),
            worn: Some((WORN_SLOT, ITEM)),
        });
        let place_only = row_of(&Restored {
            place: Some(HERE),
            look: None,
            worn: Some((WORN_SLOT, ITEM)),
        });
        let look_only = row_of(&Restored {
            place: None,
            look: Some(vec![9, 8, 7]),
            worn: Some((WORN_SLOT, ITEM)),
        });
        let neither = row_of(&Restored {
            place: None,
            look: None,
            worn: Some((WORN_SLOT, ITEM)),
        });
        assert_eq!(
            said(&both),
            "LogoutReply, the walker came back at the place it stood and in the look it was wearing, with the item it had on in wearable type 4, and the fetch shows the walk's item"
        );
        assert_eq!(
            said(&place_only),
            "LogoutReply, the walker came back at the place it stood, the walk having no stored look to compare, with the item it had on in wearable type 4, and the fetch shows the walk's item"
        );
        assert_eq!(
            said(&look_only),
            "the region answered LogoutReply, the walker came back in the look it was wearing, and the walk holds no place of its own to compare the arrival against"
        );
        assert_eq!(
            said(&neither),
            "the region answered LogoutReply, the walker came back to the region, and the walk holds no place of its own to compare the arrival against"
        );
        // The place is required, so the two sentences with no place of the walk's own
        // are no longer PASSes.
        assert!(
            matches!(
                (
                    both.answer.is_some(),
                    place_only.answer.is_some(),
                    look_only.answer.is_some(),
                    neither.answer.is_some(),
                ),
                (true, true, false, false)
            ),
            "a walk with no place of its own was awarded a PASS on the look and the outfit"
        );
        assert!(
            matches!(
                (
                    said(&both).contains("at the place"),
                    said(&both).contains("in the look"),
                    said(&place_only).contains("at the place"),
                    said(&place_only).contains("in the look"),
                    said(&look_only).contains("at the place"),
                    said(&look_only).contains("in the look"),
                ),
                (true, true, true, false, false, true)
            ),
            "the four sentences do not each name the fact they compared"
        );
    }

    /// **The shape the review reproduced with no outfit baseline**: a place, no stored
    /// look, an arrival that answers and a fetch that shows the item.
    ///
    /// The review ran this verdict by hand and named the test above as the one that
    /// expects it -- `place_only` there asserts the success message for this shape -- and
    /// the fix leaves that assertion standing: `place_only` above now holds a pair, so
    /// it is the shape a walk whose first probe answered reaches, and what is withheld
    /// here is the shape the review reproduced, one field apart from it. The walk's
    /// outfit evidence is the pair [`super::q937::clothes`] proved at its first probe,
    /// the slot and the item, and Pin10 stores that list **apart** from the visual
    /// parameters (`AvatarFactoryModule.cs` 1344 assigns `sp.Appearance.Wearables` and
    /// 1284 returns it) and answers a 381 from it 4 seconds later (1279), so a server
    /// can keep every byte of the look and lose the shirt without the look's comparison
    /// saying a word. A missing baseline is therefore not a skipped comparison: it is
    /// the row's own reason to withhold the answer.
    #[test]
    fn the_relogin_step_does_not_pass_without_a_worn_outfit() {
        let arrived = || Heard {
            answer: Some("an arrival".to_string()),
            ..Default::default()
        };
        let fetch_shown = || Heard {
            answer: Some("the item".to_string()),
            ..Default::default()
        };
        // A place and nothing else, which is an ordinary shape and not a defect: a
        // `change-clothes` step whose rebroadcast never answered leaves no look at 620
        // and never reaches the probe that would record the pair after it, so the two
        // `None`s go together and the walk holds neither half of the outfit's evidence.
        let place_only = Restored {
            place: Some(HERE),
            look: None,
            worn: None,
        };

        let row = relogin_row(
            Logout::Answered,
            Ok(()),
            arrived(),
            &place_only,
            fetch_shown(),
        );
        assert!(
            row.answer.is_none(),
            "the row passed on a position and a fetch and no outfit of its own: {:?}",
            row.answer
        );
        assert!(matches!(resolve(&row), (first_hour::Verdict::Fail, _)));
        assert!(
            row.wrong
                .as_deref()
                .is_some_and(|note| note.contains("worn outfit")),
            "the missing baseline was not named as the reason: {:?}",
            row.wrong
        );
    }

    /// **The shape the review reproduced with no place of the walk's own**: no position
    /// before the (252), a stored look the arrival matches, the pair the walk held and a
    /// fetch that shows the item.
    ///
    /// Its own test and not a sub-case of the claims test above, for the reason
    /// [`the_relogin_step_does_not_pass_on_the_fetch_alone`] gives: libtest stops a test
    /// at its first panic, and on the same unfixed code the claims test fails first on
    /// its own `look_only` expectation rather than on this shape.
    ///
    /// The review ran the verdict by hand -- an arrival at (128, 128, 524), matching
    /// visual parameters, the correct shirt slot and item and a successful inventory
    /// fetch -- and got a PASS whose own note said "the region having reported no place
    /// to compare". `LLLoginService.cs` 785 reads the saved last position out of
    /// `pinfo.LastPosition` on the branch a last login takes and `ScenePresence.cs` 2451
    /// sends it, so the arrival is the region's answer about a place, and a walk that
    /// never heard one before the (252) has nothing to compare it against. The height
    /// FIX refuses a 500 m change only where the walk holds a position: on this shape the
    /// comparison at [`judged`] is skipped, the remaining two match, and the success arm
    /// awarded the row anyway. Nothing stops the walk reaching the door this way, since
    /// [`knock`] asks for the folder and the landmark and not for a position.
    #[test]
    fn the_relogin_step_does_not_pass_without_a_place() {
        // A look and a pair, and no place -- the region having reported no position
        // before the (252), which is the walk's own empty hand and not the region's
        // silence.
        let no_place = Restored {
            place: None,
            look: Some(vec![9, 8, 7]),
            worn: Some((WORN_SLOT, ITEM)),
        };

        let row = relogin_row(
            Logout::Answered,
            Ok(()),
            Heard {
                answer: Some("an arrival".to_string()),
                ..Default::default()
            },
            &no_place,
            Heard {
                answer: Some("the item".to_string()),
                ..Default::default()
            },
        );
        assert!(
            row.answer.is_none(),
            "the row passed on the look and the outfit alone: {:?}",
            row.answer
        );
        assert!(matches!(resolve(&row), (first_hour::Verdict::Fail, _)));
        let wrong = row
            .wrong
            .as_deref()
            .expect("the missing place was not recorded as a wrong answer");
        assert!(
            wrong.contains("holds no place of its own"),
            "the note does not name the walk's own empty hand: {wrong}"
        );
        // The walk's hand and not the region's silence: the arrival answered here, so a
        // note about an arrival that never came would be false beside it.
        assert!(
            !wrong.contains("neither an arrival position nor an arrival look"),
            "the note is the fold's silent sentence and not the missing place: {wrong}"
        );
        // And the row carries it whole. [`resolve`] opens a lone wrong answer with its
        // own head and `row_of` cuts the composed note at [`crate::first_hour::NOTE_BYTES`],
        // so the assertion is on the composed note and not on the one above.
        let (_, note) = resolve(&row);
        assert_eq!(
            crate::first_hour::cut_note(&note),
            note,
            "the row cut the note the missing place wrote, and the tail it took is the reason"
        );
    }

    /// **Every one of the six notes [`relogin_row`] writes survives the cut
    /// [`crate::first_hour::NOTE_BYTES`] makes**, and over the widest [`Restored::claims`]
    /// sentence each arm can reach.
    ///
    /// A note that reaches the bound loses its tail, and the tail of a note is its reason.
    /// [`resolve`] opens a lone wrong answer with 41 bytes of head and a PASS with 20, and
    /// [`super::row_of`] cuts the composed note at 240, keeping a note of exactly 240 whole
    /// -- so a wrong answer has 199 bytes of its own and a PASS 220. [`Restored::claims`]
    /// runs to 64 characters over its four sentences, and the widest of them is "at the
    /// place it stood, the walk having no stored look to compare", which a walk holding a
    /// place and no look reaches: that is the [`Restored`] the three arms carrying a claim
    /// are measured over. The place arm is measured over the widest it can compose, which
    /// is "in the look it was wearing", since a walk with no place never reaches either of
    /// the two place-holding sentences, and the PASS over the pair it holds as well.
    ///
    /// Measured against the narrowest sentence, which is the one a walk whose
    /// `change-clothes` answered and whose region reported a position writes, the five
    /// notes of the round before were all over: the withheld arm by 347, the fetch's
    /// silence by 46, the two silent-arrival arms by 64 and 87, and the PASS by 9 of its
    /// 220 -- and against the widest the withheld arm was over by 374, which is the whole
    /// of the pin's citation and then the rest of the sentence.
    ///
    /// A test and not six more assertions in the five fold tests above, and the reason is
    /// that each of those five builds the [`Restored`] its own shape needs and none of
    /// them asserts the cut, so a note measured only there is measured against whichever
    /// sentence that shape happens to compose. The verdict is asserted beside the cut
    /// because a row the fold returned empty would resolve to a MISSING whose note is 24
    /// characters and would pass every assertion here without having written a note at all.
    #[test]
    fn every_fold_note_survives_the_rows_bound() {
        // A place and no look and no pair, the shape `claims` tells in 64 characters --
        // the widest of the four, and the one the two arms carrying a claim and a missing
        // baseline are measured over.
        let bare = Restored {
            place: Some(HERE),
            look: None,
            worn: None,
        };
        // The same with the pair held, which is the arm the PASS is on and the only one
        // that reaches it.
        let paired = Restored {
            place: Some(HERE),
            look: None,
            worn: Some((WORN_SLOT, ITEM)),
        };
        // No place at all, the shape the arm added this round withholds a PASS on, and a
        // look and a pair so that the arm is measured over the widest [`claims`] sentence
        // it can compose rather than over the shortest.
        let placeless = Restored {
            place: None,
            look: Some(vec![9, 8, 7]),
            worn: Some((WORN_SLOT, ITEM)),
        };
        let arrived = || Heard {
            answer: Some("an arrival".to_string()),
            ..Default::default()
        };
        let fetch_shown = || Heard {
            answer: Some("the item".to_string()),
            ..Default::default()
        };
        let rows = [
            (
                "the withheld baseline",
                first_hour::Verdict::Fail,
                relogin_row(Logout::Answered, Ok(()), arrived(), &bare, fetch_shown()),
            ),
            (
                "the fetch's silence",
                first_hour::Verdict::Fail,
                relogin_row(Logout::Answered, Ok(()), arrived(), &bare, Heard::default()),
            ),
            (
                "the arrival's silence with the item still in the folder",
                first_hour::Verdict::Fail,
                relogin_row(
                    Logout::Answered,
                    Ok(()),
                    Heard::default(),
                    &bare,
                    fetch_shown(),
                ),
            ),
            (
                "the arrival's silence with neither fact",
                first_hour::Verdict::Fail,
                relogin_row(
                    Logout::Answered,
                    Ok(()),
                    Heard::default(),
                    &bare,
                    Heard::default(),
                ),
            ),
            (
                "the withheld place",
                first_hour::Verdict::Fail,
                relogin_row(
                    Logout::Answered,
                    Ok(()),
                    arrived(),
                    &placeless,
                    fetch_shown(),
                ),
            ),
            (
                "the PASS",
                first_hour::Verdict::Pass,
                relogin_row(Logout::Answered, Ok(()), arrived(), &paired, fetch_shown()),
            ),
        ];
        for (what, verdict, row) in rows {
            let (got, note) = resolve(&row);
            assert_eq!(got, verdict, "{what} did not resolve the way its arm says");
            assert_eq!(
                crate::first_hour::cut_note(&note),
                note,
                "the row cut {what}'s note, and the tail it took is the reason: {note}"
            );
        }
    }

    /// A (250) `MoveAgentIntoRegion` wrote for `agent` on session `session` at `at`:
    /// `LLClientView.cs` 1059-1090 at Pin10, `m_agentId` at 1067, `m_sessionId` at
    /// 1071 and `m_position` at 1080.
    fn arriving(agent: Uuid, session: Uuid, at: Vec3) -> AgentMovementComplete {
        let mut movement = AgentMovementComplete::default();
        movement.agent_data.agent_id = agent;
        movement.agent_data.session_id = session;
        movement.data.position = at;
        movement
    }

    /// The `AvatarAppearance` the region sends the arriving agent, `sender` as its
    /// sender block and `params` as the visual parameters: `ScenePresence.cs` 2496
    /// sends the avatar's own appearance and 4613 writes the sender block from `UUID`,
    /// and `LLClientView.cs` 4631-4635 writes the parameters.
    fn worn(sender: Uuid, params: &[u8]) -> AvatarAppearance {
        AvatarAppearance {
            sender: avatar_appearance::Sender {
                id: sender,
                is_trial: false,
            },
            visual_param: params
                .iter()
                .map(|param_value| avatar_appearance::VisualParam {
                    param_value: *param_value,
                })
                .collect(),
            ..Default::default()
        }
    }

    /// An `AgentWearablesUpdate` answering `session` for `agent`, carrying one block per
    /// layer and the three fields in the order `SendWearables` writes them
    /// (`LLClientView.cs` 4571-4577 at Pin10: `WearableType = (byte)i`, then `AssetID`
    /// and `ItemID` from the layer). The agent and the session are parameters and not
    /// this step's own, because the two negatives in
    /// [`the_arrival_read_asks_for_the_outfit_the_walk_held`]
    /// witnesses are a listing naming another agent and one naming the departing session,
    /// and a builder that could only write the right ids could not write either. A nil
    /// asset and a serial of zero are not read by [`outfit_of`], so both stay at their
    /// default.
    fn wearing(agent: Uuid, session: Uuid, layers: &[(u8, Uuid)]) -> AgentWearablesUpdate {
        let mut update = AgentWearablesUpdate::default();
        update.agent_data.agent_id = agent;
        update.agent_data.session_id = session;
        update.wearable_data = layers
            .iter()
            .map(|(kind, item)| agent_wearables_update::WearableData {
                item_id: *item,
                asset_id: Uuid::nil(),
                wearable_type: *kind,
            })
            .collect();
        update
    }

    /// What the walk held before the logout, as the reader tests hold it: a place, a
    /// look, and **no pair**.
    ///
    /// The pair being `None` is not a hole in those tests, it is the shape they are
    /// about: [`judged`] owes no (382) to a walk that never sent a (381), so the two
    /// arrival facts are the whole of what it measures and the order of the (250) and
    /// the `AvatarAppearance` is the only thing left to witness. The third fact has its
    /// own test below and holds a pair.
    fn two_facts() -> Restored {
        Restored {
            place: Some(HERE),
            look: Some(vec![9, 8, 7]),
            worn: None,
        }
    }

    /// The two arrival facts both in hand and both matching what the walk held, which
    /// is the shape a region that restored the position and the look answers with.
    #[test]
    fn the_arrival_read_answers_only_once_both_facts_are_in_hand() {
        let agent = Agent {
            agent_id: walker_of(),
            session_id: NEW_SESSION,
            circuit_code: 42,
        };
        let was = two_facts();

        // Each fact alone is not a judgement, and the order is the reader's own: the
        // (250) and the appearance arrive in either order and either can be the later
        // one, so a comparison made on one alone is a comparison against a hole.
        let seen = Arrived::default();
        assert!(
            matches!(
                restored_read(
                    &packet_of(
                        AgentMovementComplete::ID,
                        &arriving(walker_of(), NEW_SESSION, HERE)
                    ),
                    Where::Owner,
                    Where::Owner,
                    agent,
                    &was,
                    &seen,
                ),
                Read::Other
            ),
            "an arrival position alone was judged, and the look was not in hand"
        );
        assert_eq!(
            seen.place.borrow().as_ref(),
            Some(&HERE),
            "the position was not held for the second fact to be judged against"
        );
        let seen = Arrived::default();
        assert!(
            matches!(
                restored_read(
                    &packet_of(AvatarAppearance::ID, &worn(walker_of(), &[9, 8, 7])),
                    Where::Owner,
                    Where::Owner,
                    agent,
                    &was,
                    &seen,
                ),
                Read::Other
            ),
            "an arrival look alone was judged, and the position was not in hand"
        );

        // Both, and both matching.
        let seen = Arrived::default();
        restored_read(
            &packet_of(
                AgentMovementComplete::ID,
                &arriving(walker_of(), NEW_SESSION, HERE),
            ),
            Where::Owner,
            Where::Owner,
            agent,
            &was,
            &seen,
        );
        assert!(
            matches!(
                restored_read(
                    &packet_of(AvatarAppearance::ID, &worn(walker_of(), &[9, 8, 7])),
                    Where::Owner,
                    Where::Owner,
                    agent,
                    &was,
                    &seen,
                ),
                Read::Answer
            ),
            "a region that logged the walker back in at the place it stood and in the look it was \
             wearing did not answer"
        );

        // Both, and in the other order: the appearance first.
        let seen = Arrived::default();
        restored_read(
            &packet_of(AvatarAppearance::ID, &worn(walker_of(), &[9, 8, 7])),
            Where::Owner,
            Where::Owner,
            agent,
            &was,
            &seen,
        );
        assert!(
            matches!(
                restored_read(
                    &packet_of(
                        AgentMovementComplete::ID,
                        &arriving(walker_of(), NEW_SESSION, HERE)
                    ),
                    Where::Owner,
                    Where::Owner,
                    agent,
                    &was,
                    &seen,
                ),
                Read::Answer
            ),
            "the two arrival packets were judged in one order only"
        );
    }

    /// The row a lone wrong answer becomes: [`resolve`]'s own head over the note, cut at
    /// [`crate::first_hour::NOTE_BYTES`] the way the walk's `row_of` cuts every row's
    /// note. A note that reaches the cut loses its tail, and every citation this module
    /// writes sits at the end of its note. All six of [`judged`]'s notes hold this, and the
    /// three [`name_the_silence`] writes hold it in its own test.
    fn row_note(wrong: &str) -> String {
        let (_, note) = resolve(&Heard {
            wrong: Some(wrong.to_string()),
            ..Default::default()
        });
        crate::first_hour::cut_note(&note)
    }

    /// The four faults of an arrival the walk held a value for: a position that is not
    /// the place it stood, a look that is not the one it wore, both at once, and a
    /// position that is not a place at all.
    #[test]
    fn the_arrival_read_names_a_position_or_a_look_the_walk_did_not_hold() {
        let agent = Agent {
            agent_id: walker_of(),
            session_id: NEW_SESSION,
            circuit_code: 42,
        };
        let was = two_facts();
        let read = |place: Vec3, params: &[u8]| {
            let seen = Arrived::default();
            restored_read(
                &packet_of(
                    AgentMovementComplete::ID,
                    &arriving(walker_of(), NEW_SESSION, place),
                ),
                Where::Owner,
                Where::Owner,
                agent,
                &was,
                &seen,
            );
            restored_read(
                &packet_of(AvatarAppearance::ID, &worn(walker_of(), params)),
                Where::Owner,
                Where::Owner,
                agent,
                &was,
                &seen,
            )
        };

        // `AWAY` is [`super::people_travel::AWAY`], 16.97 m along the ground from
        // [`HERE`], which is more than [`LANDING_TOLERANCE`] and is the same distance
        // the landmark's leg three walks.
        //
        // The figure is spelled out and not rebuilt with
        // [`super::people_travel::horizontal_gap`], because the note is built with that
        // function: a test computing its expected text with it reads the answer out of
        // the code under test, and a `horizontal_gap` that summed the two axes instead
        // of taking the hypotenuse would move both sides together and leave this green.
        // `{:.1}` rounds 16.97 to 17.0, and the landmark step's own test spells the
        // same figure out for the same reason.
        let wrong = wrong_of(read(AWAY, &[9, 8, 7]));
        assert!(
            wrong.contains("logged the walker back in 17.0 m from the place"),
            "the note does not carry the gap the position missed by: {wrong}"
        );
        assert!(
            !row_note(&wrong).ends_with('…'),
            "the row cut the position's note, and the tail it took is the citation"
        );

        let wrong = wrong_of(read(HERE, &[1, 2, 3]));
        assert!(
            wrong.contains("the look [1, 2, 3] and not the [9, 8, 7]"),
            "the note does not name the two looks: {wrong}"
        );
        assert!(
            !row_note(&wrong).ends_with('…'),
            "the row cut the look's note, and the tail it took is the citation"
        );

        // Both at once, and the position's note stands in front: [`super::slice`] keeps
        // the first wrong answer, so a region that restored neither is told about the
        // position and not about both.
        let wrong = wrong_of(read(AWAY, &[1, 2, 3]));
        assert!(
            wrong.contains("m from the place") && !wrong.contains("[1, 2, 3]"),
            "the two faults were not told apart, and the first did not win: {wrong}"
        );

        // A non-finite position is refused in front of the comparison, for the reason
        // [`people_travel::teleport_read`] gives: every comparison against it is false,
        // so an unguarded gap would read the region's own NaN as the place asked for.
        let seen = Arrived::default();
        assert_eq!(
            wrong_of(restored_read(
                &packet_of(
                    AgentMovementComplete::ID,
                    &arriving(walker_of(), NEW_SESSION, Vec3::new(f32::NAN, 0.0, 0.0)),
                ),
                Where::Owner,
                Where::Owner,
                agent,
                &was,
                &seen,
            )),
            NO_ARRIVAL_PLACE,
            "a position that is not a finite point was compared rather than refused"
        );
        assert!(
            seen.place.borrow().is_none(),
            "a non-finite position was held as the arrival position, and the look arriving \
             after it would then be judged against it"
        );
    }

    /// **The height the review asked for**: the same column as [`HERE`], 500 m up.
    ///
    /// [`people_travel::horizontal_gap`] discards `Z` and the review ran the verdict
    /// path with a saved position of (128, 128, 24), an arrival at (128, 128, 524),
    /// matching appearance bytes and a successful fetch, and got a PASS. The two
    /// figures are the review's own and [`HERE`] is the first of them.
    ///
    /// The bound is [`LANDING_TOLERANCE`] and not a new one, and what the pin allows
    /// on this path is stated in [`judged`]'s paragraph: a last login carries
    /// `TeleportFlags.ViaLogin` and nothing else (`LLLoginService.cs` 706 and 783-788,
    /// which clamps X and Y only), so `checkPhysics` at `ScenePresence.cs` 1552-1558
    /// is false and the one height adjustment left is 1549-1550, which raises Z to the
    /// ground under the place plus half the avatar. The control is a raise of that
    /// order and has to answer.
    #[test]
    fn the_arrival_read_refuses_a_height_the_region_did_not_raise_to() {
        let agent = Agent {
            agent_id: walker_of(),
            session_id: NEW_SESSION,
            circuit_code: 42,
        };
        let was = two_facts();
        let read = |at: Vec3| {
            let seen = Arrived::default();
            restored_read(
                &packet_of(
                    AgentMovementComplete::ID,
                    &arriving(walker_of(), NEW_SESSION, at),
                ),
                Where::Owner,
                Where::Owner,
                agent,
                &was,
                &seen,
            );
            restored_read(
                &packet_of(AvatarAppearance::ID, &worn(walker_of(), &[9, 8, 7])),
                Where::Owner,
                Where::Owner,
                agent,
                &was,
                &seen,
            )
        };

        let high = read(Vec3::new(128.0, 128.0, 524.0));
        assert!(
            matches!(high, Read::Wrong(_)),
            "an arrival 500 m above the place the walk was last reported at was judged as an \
             answer, on the same column and with the same look"
        );
        let wrong = wrong_of(high);
        assert!(
            wrong.contains("500.0 m above the place"),
            "the note does not carry the height the arrival missed by: {wrong}"
        );
        assert!(
            !row_note(&wrong).ends_with('…'),
            "the row cut the height's note, and the tail it took is the citation"
        );

        // The control: the correction at 1549-1550 raises Z and the saved height
        // already carries the one the region gave the walker there, so a raise of the
        // correction's own order is the region's and not a defect.
        assert!(
            matches!(read(Vec3::new(HERE.x, HERE.y, HERE.z + 1.0)), Read::Answer),
            "the ground correction's own metre was refused, and the bound is over the \
             height the region may raise Z to and not over the saved one"
        );
    }

    /// **The third fact**, and the review's first FIX: the walk holds a pair, so the
    /// (381) went out on the new session and what the (382) says decides the answer.
    ///
    /// The four shapes of [`Outfit`] and the note each of the three wrong ones carries,
    /// against the one shape the four reader tests above hold instead -- no pair, no
    /// request, and two facts that are the whole of the question. The packet is
    /// [`wearing`]'s and its three fields are the pin's.
    #[test]
    fn the_arrival_read_asks_for_the_outfit_the_walk_held() {
        let agent = Agent {
            agent_id: walker_of(),
            session_id: NEW_SESSION,
            circuit_code: 42,
        };
        let was = Restored {
            place: Some(HERE),
            look: Some(vec![9, 8, 7]),
            worn: Some((WORN_SLOT, ITEM)),
        };
        // A pair is held, so the two arrival facts alone do not answer and the (382) is
        // owed before [`judged`] will: the wait is not over, and a verdict made on two
        // of the three is a verdict against a hole.
        let owed = Arrived::default();
        for packet in [
            packet_of(
                AgentMovementComplete::ID,
                &arriving(walker_of(), NEW_SESSION, HERE),
            ),
            packet_of(AvatarAppearance::ID, &worn(walker_of(), &[9, 8, 7])),
        ] {
            assert!(
                matches!(
                    restored_read(&packet, Where::Owner, Where::Owner, agent, &was, &owed),
                    Read::Other
                ),
                "a pair was held and the arrival was judged without the (382) it asked for"
            );
        }
        assert!(
            owed.outfit.borrow().is_none(),
            "no (382) had come, and the reader held one anyway"
        );

        // The (382) decides. Each call drives the whole arrival: the two facts and then
        // the listing, so the shape below is [`Outfit`]'s and not the order the packets
        // came in.
        let read = |update: &AgentWearablesUpdate| {
            let seen = Arrived::default();
            restored_read(
                &packet_of(
                    AgentMovementComplete::ID,
                    &arriving(walker_of(), NEW_SESSION, HERE),
                ),
                Where::Owner,
                Where::Owner,
                agent,
                &was,
                &seen,
            );
            restored_read(
                &packet_of(AvatarAppearance::ID, &worn(walker_of(), &[9, 8, 7])),
                Where::Owner,
                Where::Owner,
                agent,
                &was,
                &seen,
            );
            let read = restored_read(
                &packet_of(AgentWearablesUpdate::ID, update),
                Where::Owner,
                Where::Owner,
                agent,
                &was,
                &seen,
            );
            (seen, read)
        };

        // The pair as a whole: the slot the walk held carrying the item it held.
        let (seen, matched) = read(&wearing(walker_of(), NEW_SESSION, &[(WORN_SLOT, ITEM)]));
        assert!(
            matches!(matched, Read::Answer),
            "the region logged the walker back wearing exactly what the walk held and the row \
             did not answer"
        );
        assert!(
            matches!(seen.outfit.borrow().as_ref(), Some(Outfit::Matched)),
            "the shape the reader held was not [`Outfit::Matched`]: {:?}",
            *seen.outfit.borrow()
        );

        // The slot carrying another item.
        let (seen, other) = read(&wearing(walker_of(), NEW_SESSION, &[(WORN_SLOT, OTHER)]));
        let note = wrong_of(other);
        assert!(
            matches!(
                seen.outfit.borrow().as_ref(),
                Some(Outfit::OtherItem(id)) if *id == OTHER
            ),
            "the shape the reader held was not [`Outfit::OtherItem`] naming {OTHER}: {:?}",
            *seen.outfit.borrow()
        );
        // The phrase and not the bare digit: `WORN_SLOT` is 4 and each of the three
        // outfit notes ends with `OUTFIT_APART`, whose citation is
        // "`AvatarFactoryModule.cs` 1344", so a `contains("4")` is satisfied by the
        // citation alone and a note that dropped the slot would pass here and again in
        // the empty-listing case further down. The other-slot case below already holds
        // the phrase, for the 7 its note names, and
        // [`the_silent_wait_names_the_outfit_and_not_the_arrival`] holds it for the note
        // [`name_the_silence`] writes.
        assert!(
            note.contains(&OTHER.to_string())
                && note.contains(&format!("wearable type {WORN_SLOT}")),
            "the note does not name the item the region put on and the slot it put it in: \
             {note}"
        );
        assert!(
            !row_note(&note).ends_with('…'),
            "the row cut the other-item note, and the tail it took is the citation: {note}"
        );

        // The item sitting in another slot.
        let (seen, moved) = read(&wearing(walker_of(), NEW_SESSION, &[(7, ITEM)]));
        let note = wrong_of(moved);
        assert!(
            matches!(seen.outfit.borrow().as_ref(), Some(Outfit::OtherSlot(7))),
            "the shape the reader held was not [`Outfit::OtherSlot`] naming 7: {:?}",
            *seen.outfit.borrow()
        );
        assert!(
            note.contains("wearable type 7") && !note.contains(&ITEM.to_string()),
            "the note names the slot the region put the item in and not the walk's own: {note}"
        );
        assert!(
            !row_note(&note).ends_with('…'),
            "the row cut the other-slot note, and the tail it took is the citation: {note}"
        );

        // Neither the slot nor the item anywhere in what the region answered.
        let (seen, absent) = read(&wearing(walker_of(), NEW_SESSION, &[]));
        let note = wrong_of(absent);
        assert!(
            matches!(seen.outfit.borrow().as_ref(), Some(Outfit::Absent)),
            "the shape the reader held was not [`Outfit::Absent`]: {:?}",
            *seen.outfit.borrow()
        );
        assert!(
            note.contains(&format!("wearable type {WORN_SLOT}"))
                && !note.contains(&ITEM.to_string()),
            "an empty listing was not named as the absence of both halves of the pair: {note}"
        );
        assert!(
            !row_note(&note).ends_with('…'),
            "the row cut the empty-listing note, and the tail it took is the citation: {note}"
        );

        // A listing naming another agent, and one naming the departing session: neither
        // is this circuit's answer. A (382) has exactly one caller at the pin
        // (`AvatarFactoryModule.cs` 1284, the only other call site commented out at
        // 1172), so a listing naming neither this agent nor this session is traffic the
        // region wrote for somebody else's circuit.
        for update in [
            wearing(stranger(), NEW_SESSION, &[(WORN_SLOT, ITEM)]),
            wearing(walker_of(), CHAT_SESSION, &[(WORN_SLOT, ITEM)]),
        ] {
            let (seen, read) = read(&update);
            assert!(
                matches!(read, Read::Other),
                "a listing naming neither this agent nor this session was read as this step's \
                 answer"
            );
            assert!(
                seen.outfit.borrow().is_none(),
                "a listing naming neither this agent nor this session was held as the third \
                 fact"
            );
        }

        // The other side of the same question: a walk holding **no** pair, which sent no
        // (381), and a listing arriving anyway, well-formed or not. [`two_facts`] is the
        // shape the four reader tests above hold and never feed a (382); this is what
        // they would see if one turned up, and [`judged`] answers on the two arrival
        // facts and holds no verdict it has no pair to read against. The malformed one
        // is in the list for the reason the pair guard sits in front of the decode: a
        // listing nobody asked for is not this step's answer whether or not it decodes,
        // and behind the decode it was `UNDECODABLE` the row recorded as a wrong answer.
        let bare = Arrived::default();
        for packet in [
            packet_of(
                AgentMovementComplete::ID,
                &arriving(walker_of(), NEW_SESSION, HERE),
            ),
            packet_of(AvatarAppearance::ID, &worn(walker_of(), &[9, 8, 7])),
            packet_of(
                AgentWearablesUpdate::ID,
                &wearing(walker_of(), NEW_SESSION, &[]),
            ),
            short_body(AgentWearablesUpdate::ID, 3),
        ] {
            let read = restored_read(
                &packet,
                Where::Owner,
                Where::Owner,
                agent,
                &two_facts(),
                &bare,
            );
            if matches!(packet.id, AvatarAppearance::ID) {
                assert!(
                    matches!(read, Read::Answer),
                    "a walk holding no pair was held waiting for a (382) it never asked for"
                );
            } else {
                assert!(matches!(read, Read::Other), "the two facts did not judge");
            }
        }
        assert!(
            bare.outfit.borrow().is_none(),
            "a (382) nobody asked for was held as the third fact"
        );
    }

    /// A wait that ran to its deadline says nothing about **which** of the facts it was
    /// waiting for, and [`relogin_row`]'s two silent arms would then record the step as a
    /// MISSING -- the one verdict a gaps line excuses -- for a region that answered the
    /// arrival and never answered the (381). [`name_the_silence`] turns what it can into
    /// the wrong answer it is, and this holds it over every shape it decides between,
    /// which is all eight of them.
    ///
    /// **Eight, and not the seven of the round before.** Three shapes return before
    /// anything is read, a walk holding no pair returns on the fold's words, both arrival
    /// facts in hand and no (382) is the note below, and the two shapes where exactly one
    /// arrival fact came now each name the observation that is missing -- the review's
    /// follow-up, since the fold's own sentence says **neither** an arrival position nor
    /// an arrival look and a wait that received one of the two reached it as well, which
    /// blamed the region for an arrival it had half answered. [`Arrived`] holds which one
    /// came, and which packet a timed-out wait was still waiting for is the one fact the
    /// row cannot get anywhere else. The eighth, neither arrived, is left to the fold,
    /// whose sentence is the true one there.
    #[test]
    fn the_silent_wait_names_the_outfit_and_not_the_arrival() {
        let arrived = || {
            let seen = Arrived::default();
            *seen.place.borrow_mut() = Some(HERE);
            *seen.look.borrow_mut() = Some(vec![9, 8, 7]);
            seen
        };
        let pair = Some((WORN_SLOT, ITEM));

        // The shape it fires on: all three [`Heard`] fields empty, both arrival facts in
        // hand and a pair the walk held, so the (381) went out and the (382) did not come.
        let mut heard = Heard::default();
        name_the_silence(&mut heard, pair, &arrived());
        let wrong = heard
            .wrong
            .as_deref()
            .expect("a silent wait with both arrival facts in hand named nothing");
        assert!(
            wrong.contains(&format!("wearable type {WORN_SLOT}")),
            "the note does not name the slot the walk held: {wrong}"
        );
        assert!(
            wrong.contains("AgentWearablesUpdate"),
            "the note does not name the packet the region never answered: {wrong}"
        );
        assert!(
            heard.answer.is_none() && heard.error.is_none(),
            "the note was written over an answer or a failure the wait had recorded"
        );
        // The outfit's note and not the fold's. The fold's own silent sentence says the
        // walk heard **neither** arrival packet, and here both arrived and the third did
        // not, so a row carrying that sentence would blame the region for an arrival it
        // had already answered.
        assert!(
            !wrong.contains("neither an arrival position nor an arrival look"),
            "the note is the fold's silent sentence and not the (382) that never came: {wrong}"
        );
        // And the row carries it whole. [`resolve`] opens a lone wrong answer with its own
        // head and `row_of` cuts the composed note at [`crate::first_hour::NOTE_BYTES`], so
        // the assertion is on the composed note and not on the one above: the bound is
        // spent on the head and on this function's words both, and a note that reaches the
        // cut loses its citation, which is the tail of every one of them.
        let (_, note) = resolve(&heard);
        assert_eq!(
            crate::first_hour::cut_note(&note),
            note,
            "the row cut the note the silent wait wrote, and the tail it took is the citation"
        );

        // The three shapes it returns on before the pair is ever read, each leaving the
        // field it writes as the one it was handed.
        let no_place = || {
            let seen = arrived();
            *seen.place.borrow_mut() = None;
            seen
        };
        let no_look = || {
            let seen = arrived();
            *seen.look.borrow_mut() = None;
            seen
        };
        for (why, mut heard, seen) in [
            (
                "an answer already recorded",
                Heard {
                    answer: Some("an arrival".to_string()),
                    ..Default::default()
                },
                arrived(),
            ),
            (
                "a wrong answer already recorded",
                Heard {
                    wrong: Some("the place".to_string()),
                    ..Default::default()
                },
                arrived(),
            ),
            (
                "a failure already recorded",
                Heard {
                    error: Some("the circuit".to_string()),
                    ..Default::default()
                },
                arrived(),
            ),
        ] {
            // What each of the three leaves is that the field [`name_the_silence`] writes
            // is still the one it was handed: `None` for the answer and the failure, and
            // "the place" for the wrong answer, which is the one of the three a test
            // asserting `is_none()` would have failed on before the function was ever
            // called. [`Heard`] derives `Default` and nothing else, so the field is copied
            // and not the struct.
            let before = heard.wrong.clone();
            name_the_silence(&mut heard, pair, &seen);
            assert_eq!(
                heard.wrong, before,
                "{why} was overwritten with the missing (382)"
            );
        }

        // **One of the two arrived and the other did not**, the shape the review's follow-up
        // named. Each note says what the wait received, what it did not, and the pin site of
        // the packet it was still waiting for; the fold's own sentence says **neither** and
        // beside it would have been false.
        for (why, seen, received, missing, sends) in [
            (
                "no arrival position",
                no_place(),
                "the arrival look",
                "no arrival position",
                "`ScenePresence.cs` 2451",
            ),
            (
                "no arrival look",
                no_look(),
                "the arrival position",
                "no arrival look",
                "`ScenePresence.cs` 2496",
            ),
        ] {
            let mut heard = Heard::default();
            name_the_silence(&mut heard, pair, &seen);
            let wrong = heard
                .wrong
                .as_deref()
                .unwrap_or_else(|| panic!("{why} named nothing"));
            assert!(
                wrong.contains(received) && wrong.contains(missing),
                "{why}: the note does not say which of the two the wait had: {wrong}"
            );
            assert!(
                wrong.contains(sends),
                "{why}: the note does not name the packet the wait was still waiting for: {wrong}"
            );
            assert!(
                !wrong.contains("neither an arrival position nor an arrival look"),
                "{why}: the note is the fold's silent sentence and not the missing fact: {wrong}"
            );
            // And the row carries it whole, for the reason the (382) note's does above.
            let (_, note) = resolve(&heard);
            assert_eq!(
                crate::first_hour::cut_note(&note),
                note,
                "{why}: the row cut the note the silent wait wrote, and the tail it took is the citation"
            );
        }

        // **Neither arrived**, and there is nothing here to name: the fold's own sentence
        // says **neither** and on this shape it is the true one.
        let mut heard = Heard::default();
        name_the_silence(&mut heard, pair, &Arrived::default());
        assert!(
            heard.wrong.is_none(),
            "a wait with neither arrival fact named one of them: {:?}",
            heard.wrong
        );

        // The last one is not the fold's words but the walk's own empty hand: a walk that
        // held no pair never asked, so the note would name an item it never held.
        let mut heard = Heard::default();
        name_the_silence(&mut heard, None, &arrived());
        assert!(
            heard.wrong.is_none(),
            "a walk holding no pair was told the region never answered a request it never sent"
        );
    }

    /// A (381) the circuit refused stands in for the wait's failure only where the wait
    /// recorded nothing. The send goes out **before** the wait, so a circuit that broke
    /// between the two leaves the wait nothing to read and the send's words are the only
    /// fact the row has; a wait that did record a failure drove the same circuit after the
    /// send and keeps its later words.
    #[test]
    fn a_refused_send_stands_in_only_where_the_wait_recorded_nothing() {
        let refused = || Some("the circuit refused the 381".to_string());

        let mut heard = Heard::default();
        stood_in(&mut heard, refused());
        assert_eq!(
            heard.error.as_deref(),
            Some("the circuit refused the 381"),
            "a refused send left a row with no failure at all"
        );

        let mut heard = Heard {
            error: Some("the wait's own".to_string()),
            ..Default::default()
        };
        stood_in(&mut heard, refused());
        assert_eq!(
            heard.error.as_deref(),
            Some("the wait's own"),
            "the wait's own failure was overwritten by the send's"
        );

        let mut heard = Heard::default();
        stood_in(&mut heard, None);
        assert!(
            heard.error.is_none(),
            "a send that was not refused wrote a failure of its own"
        );
    }

    /// A packet naming somebody else, and a packet on the circuit the step is not
    /// listening on: neither is this step's arrival.
    #[test]
    fn the_arrival_read_ignores_another_agent_and_the_other_circuit() {
        let agent = Agent {
            agent_id: walker_of(),
            session_id: NEW_SESSION,
            circuit_code: 42,
        };
        let was = two_facts();
        let ignored = |packet: &IncomingPacket, arrived: Where| {
            let seen = Arrived::default();
            assert!(
                matches!(
                    restored_read(packet, arrived, Where::Owner, agent, &was, &seen),
                    Read::Other
                ),
                "a packet this step is not listening for was read as an arrival"
            );
            assert!(
                seen.place.borrow().is_none() && seen.look.borrow().is_none(),
                "a packet this step is not listening for was held as one of the two facts"
            );
        };

        // The **departing** session, on the owner's own circuit: the region reporting
        // the logout and not the login.
        ignored(
            &packet_of(
                AgentMovementComplete::ID,
                &arriving(walker_of(), CHAT_SESSION, AWAY),
            ),
            Where::Owner,
        );
        // Another agent's look, parameters and all.
        ignored(
            &packet_of(AvatarAppearance::ID, &worn(stranger(), &[9, 8, 7])),
            Where::Owner,
        );
        // The walker's own arrival on the **other** circuit, which is where the offer
        // step's landing comes from and where a landing this step did not ask for would
        // arrive.
        ignored(
            &packet_of(
                AgentMovementComplete::ID,
                &arriving(walker_of(), NEW_SESSION, HERE),
            ),
            Where::Chat,
        );
        ignored(
            &packet_of(AvatarAppearance::ID, &worn(walker_of(), &[9, 8, 7])),
            Where::Chat,
        );
        // A body too short for either message is a wrong answer and not traffic: the
        // message number is the region's answer to this step and the body is not it.
        let seen = Arrived::default();
        assert_eq!(
            wrong_of(restored_read(
                &short_body(AgentMovementComplete::ID, 3),
                Where::Owner,
                Where::Owner,
                agent,
                &was,
                &seen,
            )),
            people_travel::UNDECODABLE,
            "a (250) that would not decode was not recorded as one"
        );
        assert_eq!(
            wrong_of(restored_read(
                &short_body(AvatarAppearance::ID, 3),
                Where::Owner,
                Where::Owner,
                agent,
                &was,
                &seen,
            )),
            people_travel::UNDECODABLE,
            "an appearance that would not decode was not recorded as one"
        );
        // Traffic that is neither: the home step's alert, still in the inbox when the
        // relogin runs. A wait begins on a circuit that is not empty, and a packet
        // neither of the two arrival message numbers is the step's business.
        ignored(
            &packet_of(
                AgentAlertMessage::ID,
                &alerting(walker_of(), "Home position set."),
            ),
            Where::Owner,
        );
    }

    /// A [`Built`] holding the folder the walk's folder step left, which is the folder
    /// the landmark is made in and the folder the relogin step fetches out of it after
    /// the session is closed. One helper and not seven initializers, and an initializer
    /// rather than a default with fields assigned to it afterwards, because
    /// `clippy::field_reassign_with_default` refuses the second form and the folder is
    /// the one field every region test in this module sets.
    fn foldered() -> Built {
        Built {
            folder: Some(FOLDER),
            ..Default::default()
        }
    }

    /// The (267) [`landmark_answer`] and the readers are handed, for the walker of
    /// [`super::people_travel::tests`] rather than for one of this module's own.
    fn walker_of() -> Uuid {
        super::people_travel::tests::walker()
    }

    /// The offer the readers are handed: the walker offering to the harness's second
    /// viewer, standing at [`AWAY`].
    fn offer_of(from: Uuid, to: Uuid, at: Vec3) -> Offer {
        Offer {
            from,
            to,
            name: "First Resident".to_string(),
            at,
        }
    }

    /// A (28) answered to `who` for `query`, holding `rows`.
    fn picking(who: Uuid, query: Uuid, rows: &[avatar_picker_reply::Data]) -> AvatarPickerReply {
        let mut reply = AvatarPickerReply::default();
        reply.agent_data.agent_id = who;
        reply.agent_data.query_id = query;
        reply.data = rows.to_vec();
        reply
    }

    // -- the region ------------------------------------------------------------------

    /// How long a test drives the walker's circuit before the step runs.
    const SLACK: Duration = Duration::from_secs(1);

    /// How long a loopback region keeps answering.
    ///
    /// The figure is the one this module's header states for the four doors that travel:
    /// [`super::people_travel::SETTLE`]'s half second, four waits of
    /// [`first_hour::STEP_WAIT`] and [`super::people_travel::RETURN_WAIT`]'s five. Four
    /// and not two: the landmark door spends one on the way out, one on the walk off the
    /// place the landmark was planted at, one on the create and one on its landing leg,
    /// and the offer door one on the way out, one on the (254) and one inside
    /// [`super::take_offer`], while a door whose first leg ran out returns without
    /// spending the rest and the wait after the four is the way back. The relogin is
    /// inside the figure and not covered by it: it spends three waits, the logout's, the
    /// arrival's and [`super::super::fetch_witness`]'s, and the login between the first
    /// two is an HTTP one the region has no part in, failing at once in every shape here
    /// because the harness names no endpoint. A wall clock of its own and not a fixed
    /// one, for the reason [`super::people_travel::tests`] gives.
    fn budget() -> Duration {
        super::people_travel::SETTLE
            + 4 * first_hour::STEP_WAIT
            + super::people_travel::RETURN_WAIT
            + SLACK
    }

    /// A (73), which `SendTeleportStart` sends before every teleport the pin starts
    /// (752 at Pin10) and which carries no agent id.
    fn announcing() -> TeleportStart {
        TeleportStart {
            info: teleport_start::Info { teleport_flags: 16 },
        }
    }

    /// Answer a teleport: the (73) always, and the (64) only when
    /// [`Travel::LandWhereAsked`] says so.
    ///
    /// Three doors teleport an avatar -- a `TeleportLocationRequest`, a non-nil landmark
    /// request and the acceptor's lure request -- and all three answer with the same two
    /// packets, so the announce and the landing go out together here and not at three
    /// call sites. The announce goes out even in the silent shape, because 752 sends it
    /// before 759 and a region that skipped it would be answering a question of its own
    /// about packet order rather than the one this module's readers ask.
    async fn land(
        region: &Arc<tokio::net::UdpSocket>,
        shapes: Shapes,
        from: SocketAddr,
        seq: &mut u32,
        landed: &mut BTreeMap<Uuid, Vec3>,
        agent: Uuid,
        at: Vec3,
    ) {
        send_packet(region, from, seq, &announcing(), true).await;
        if shapes.travel == Travel::LandWhereAsked {
            landed.insert(agent, at);
            send_packet(region, from, seq, &landing(agent, at), true).await;
        }
    }

    /// A loopback region this test owns, and the two viewers on it.
    struct Stage {
        owner: Session,
        chat: Session,
        region: Region,
        saw: Arc<Saw>,
    }

    /// Two viewers on one region socket, and a region that answers the five doors.
    ///
    /// `Circuit::bind` binds `127.0.0.1:0` per call, so two calls on one address are two
    /// peers and not two handles on one, and each viewer's own bound address is the peer
    /// address the region's `recv_from` reports -- which is the only way the offer's
    /// (254) can be routed to a target that has sent nothing but its `UseCircuitCode`.
    async fn stage(harness: &Harness, shapes: Shapes) -> Stage {
        let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let (owner, socket) = loopback_session_on(
            socket,
            Agent {
                agent_id: harness.owner.principal_id,
                session_id: Uuid::from_u128(2),
                circuit_code: 42,
            },
        )
        .await;
        let (chat, socket) = loopback_session_on(
            socket,
            Agent {
                agent_id: harness.chat.principal_id,
                session_id: CHAT_SESSION,
                circuit_code: 43,
            },
        )
        .await;
        let mut peers: BTreeMap<Uuid, SocketAddr> = BTreeMap::new();
        peers.insert(owner.agent().agent_id, owner.local_addr().unwrap());
        peers.insert(chat.agent().agent_id, chat.local_addr().unwrap());
        let people = BTreeMap::from([
            (
                harness.owner.principal_id,
                Person {
                    first: harness.owner.first_name.clone(),
                    last: harness.owner.last_name.clone(),
                },
            ),
            (
                harness.chat.principal_id,
                Person {
                    first: harness.chat.first_name.clone(),
                    last: harness.chat.last_name.clone(),
                },
            ),
        ]);
        let saw = Arc::new(Saw::default());
        let region = Region::start(socket, shapes, peers, people, saw.clone());
        Stage {
            owner,
            chat,
            region,
            saw,
        }
    }

    /// One door of one step, and the row it recorded.
    ///
    /// [`Knock`] carries no `Debug`, so each of the five arms that is not [`Knock::Heard`]
    /// names itself: a step the ladder does not know, a walk with nothing planted or a
    /// harness with no home region, and a circuit that would not take the packet.
    async fn run(
        stage: &mut Stage,
        harness: &Harness,
        context: &Context,
        id: &str,
        built: &mut Built,
    ) -> Heard {
        let step = Step::find(id).unwrap_or_else(|| panic!("{id} is not a step of the walk"));
        match knock(
            harness,
            &mut stage.owner,
            &mut stage.chat,
            step,
            context,
            built,
        )
        .await
        {
            Knock::Heard(heard) => heard,
            Knock::Sent(_) => panic!("{id} ran no wait"),
            Knock::Fetched(_) => panic!("{id} was fetched rather than knocked"),
            Knock::Untried(why) => panic!("{id} was untried: {why}"),
            Knock::Unready(why) => panic!("{id} was not ready: {why}"),
            Knock::Refused(why) => panic!("the circuit refused {id}: {why}"),
        }
    }

    /// The smallest [`Context`] [`relogin`] can be called with: no gaps and no untried
    /// list to consult, a client with nothing posted on it, and a root the fetch never
    /// reaches because the relogin in front of it fails.
    fn context() -> Context {
        Context {
            gaps: Vec::new(),
            untried: Vec::new(),
            http: reqwest::Client::new(),
            root: Uuid::nil(),
        }
    }

    struct Region {
        task: tokio::task::JoinHandle<()>,
        socket: Arc<tokio::net::UdpSocket>,
    }

    impl Region {
        /// Spawn the answering loop. Not an `async fn`: `tokio::spawn` is not awaited,
        /// and the two viewers are already bound by the time it is called.
        fn start(
            socket: tokio::net::UdpSocket,
            shapes: Shapes,
            peers: BTreeMap<Uuid, SocketAddr>,
            people: BTreeMap<Uuid, Person>,
            saw: Arc<Saw>,
        ) -> Self {
            let socket = Arc::new(socket);
            let task = tokio::spawn(answer_region(
                Arc::clone(&socket),
                shapes,
                peers,
                people,
                saw,
                budget(),
            ));
            Self { task, socket }
        }

        /// Stop the region and require that it answers nothing afterwards.
        async fn stopped<M: Msg>(&self, owner: &mut Session, saw: &Saw, request: &M) {
            self.task.abort();
            assert!(
                self.socket.local_addr().is_ok(),
                "the region's port went away, so the request below proves nothing"
            );
            let before = saw.count();
            let _ = owner.send(request, true).await;
            let _ = owner.drive(Duration::from_millis(400)).await;
            assert_eq!(
                saw.count(),
                before,
                "the region answered a request sent after the step was over"
            );
        }
    }

    impl Drop for Region {
        fn drop(&mut self) {
            self.task.abort();
        }
    }

    /// Answer every request of the five doors until [`budget`] runs out, recording in
    /// `saw` each one that was not traffic and the id it named.
    ///
    /// The region acks what it receives reliably, because a circuit that is never acked
    /// resends. A packet of no door of this region is traffic: acked when it asks to be
    /// and recorded nowhere, because a count of everything read would say nothing about
    /// what the walk asked for.
    async fn answer_region(
        region: Arc<tokio::net::UdpSocket>,
        shapes: Shapes,
        peers: BTreeMap<Uuid, SocketAddr>,
        people: BTreeMap<Uuid, Person>,
        saw: Arc<Saw>,
        budget: Duration,
    ) {
        // The peer address each viewer's circuit is bound to, and the only way a packet
        // the region writes can be routed to the right one.
        let mut by_addr: BTreeMap<SocketAddr, Uuid> = BTreeMap::new();
        for (agent, addr) in &peers {
            by_addr.insert(*addr, *agent);
        }
        // What `Util.ParseFakeParcelID` looks a lure id up in: the destination the offer
        // names and the place it stands for. One entry, because the walk offers once,
        // and an id the table holds no place for is one this region cannot resolve.
        let mut dests: BTreeMap<Uuid, Vec3> = BTreeMap::new();
        dests.insert(DEST, AWAY);
        // Where the region last landed each avatar, which is what
        // `GenerateLandmark`'s `presence.AbsolutePosition` is and so what a non-nil
        // landmark request sends an avatar back to. Seeded at [`HERE`], which is where
        // both viewers stand before the walk moves them: an avatar the region has never
        // teleported still has a presence position, and a `None` here would make the
        // offer step's wrong-position case send no (254) at all and be witnessed as
        // silence rather than as the gap it is there to witness.
        let mut landed: BTreeMap<Uuid, Vec3> = peers.keys().map(|agent| (*agent, HERE)).collect();
        // Where each avatar **stood when its create arrived**, which is what
        // `GenerateLandmark` writes into the asset's text and so what a non-nil landmark
        // request has to send it back to -- `RequestTeleportLandmark` reads `lm.Position`
        // out of the asset at `EntityTransferModule.cs` 1666 and never looks at the
        // presence again. Held apart from `landed` because `landed` keeps moving: leg
        // three of [`landmark`] walks the avatar off the planted place before the (65) is
        // sent, and a region that read `landed` here would answer that request with the
        // place it stands at, which is the loopback a landmark step used to pass without
        // ever leaving. Empty rather than seeded, because an avatar with no create has no
        // planted landmark and the region has nothing to answer from.
        let mut planted: BTreeMap<Uuid, Vec3> = BTreeMap::new();
        // The position the last set-home request wrote, which is what `TeleportHome`
        // reads back out of `uinfo.HomePosition` (1753-1754).
        let mut home: Option<Vec3> = None;
        let mut buf = [0u8; 4096];
        let mut seq = 1u32;
        let deadline = Instant::now() + budget;
        while Instant::now() < deadline {
            let Ok(Ok((len, from))) =
                tokio::time::timeout(Duration::from_millis(200), region.recv_from(&mut buf)).await
            else {
                continue;
            };
            let Ok(packet) = ferroan_protocol::parse_packet(&buf[..len]) else {
                continue;
            };
            if packet.reliable() {
                let mut ack = PacketAck::default();
                ack.packets
                    .push(ferroan_protocol::msgs::packet_ack::Packets {
                        id: packet.sequence,
                    });
                send_packet(&region, from, &mut seq, &ack, false).await;
            }
            let Some(agent) = by_addr.get(&from).copied() else {
                continue;
            };

            // (63): the walk's way out and its way back, and the only door that is
            // asked twice by a travel step.
            if packet.id == TeleportLocationRequest::ID {
                saw.record(packet.id, Uuid::nil());
                let Ok(request) = packet.decode::<TeleportLocationRequest>() else {
                    continue;
                };
                let asked = request.info.position;
                // The place is read out of the request and not taken from a constant, so
                // the region answers each leg with that leg's own place the way 759 does.
                land(&region, shapes, from, &mut seq, &mut landed, agent, asked).await;
                continue;
            }

            // (324): the set-home request, answered with the alert
            // `ClientOnSetHome` sends on every one of its six paths.
            if packet.id == SetStartLocationRequest::ID {
                saw.record(packet.id, Uuid::nil());
                let Ok(request) = packet.decode::<SetStartLocationRequest>() else {
                    continue;
                };
                home = Some(request.start_location_data.location_pos);
                if let Some(text) = shapes.alert {
                    send_packet(&region, from, &mut seq, &alerting(agent, text), true).await;
                }
                continue;
            }

            // (205): the landmark's create, answered with the (267) on the circuit that
            // asked. The folder is the region's own and not the request's, so a step
            // that asked for another folder is answered about this one.
            if packet.id == CreateInventoryItem::ID {
                let Ok(request) = packet.decode::<CreateInventoryItem>() else {
                    continue;
                };
                let callback = request.inventory_block.callback_id;
                saw.record(packet.id, Uuid::from_u128(u128::from(callback)));
                // `GenerateLandmark` writes `presence.AbsolutePosition` into the text it
                // stores, and the presence is wherever the region last landed this
                // avatar, so the planted place is recorded here and not at the (65).
                if let Some(at) = landed.get(&agent).copied() {
                    planted.insert(agent, at);
                }
                let asset = match shapes.create {
                    Create::Numbered => ASSET,
                    Create::NoAsset => Uuid::nil(),
                };
                let mut reply = UpdateCreateInventoryItem::default();
                reply.agent_data.agent_id = agent;
                reply.agent_data.sim_approved = true;
                reply
                    .inventory_data
                    .push(update_create_inventory_item::InventoryData {
                        item_id: ITEM,
                        folder_id: FOLDER,
                        callback_id: callback,
                        asset_id: asset,
                        ..Default::default()
                    });
                send_packet(&region, from, &mut seq, &reply, true).await;
                continue;
            }

            // (65): nil is the home request at 10750 and answered out of the home
            // position, and a non-nil id is the landmark's.
            if packet.id == TeleportLandmarkRequest::ID {
                let Ok(request) = packet.decode::<TeleportLandmarkRequest>() else {
                    continue;
                };
                saw.record(packet.id, request.info.landmark_id);
                if request.info.landmark_id.is_nil() {
                    // `uinfo.HomePosition`, read back out of what the set-home leg wrote
                    // and not out of the request, for the reason `TeleportHome` reads it
                    // out of `uinfo` at 1753-1754. A region that never had a set-home
                    // request has no home position and answers nothing.
                    if let Some(at) = home {
                        land(&region, shapes, from, &mut seq, &mut landed, agent, at).await;
                    }
                } else {
                    match shapes.landmark {
                        Landmark::Refuse => {
                            send_packet(&region, from, &mut seq, &announcing(), true).await;
                            send_packet(
                                &region,
                                from,
                                &mut seq,
                                &failed_from(agent, b"Could not find the landmark asset data\0"),
                                true,
                            )
                            .await;
                        }
                        Landmark::Land | Landmark::WhereItStands => {
                            // The place the **asset** names, or the place the avatar
                            // stands at now. `Land` is the pin's: `GenerateLandmark`
                            // planted it and nothing has moved it since, so it is read out
                            // of `planted` and not out of the table that keeps moving.
                            let table = match shapes.landmark {
                                Landmark::WhereItStands => &landed,
                                _ => &planted,
                            };
                            if let Some(at) = table.get(&agent).copied() {
                                land(&region, shapes, from, &mut seq, &mut landed, agent, at).await;
                            }
                        }
                    }
                }
                continue;
            }

            // (70): the offer, answered with the (254) `OnStartLure` writes.
            if packet.id == StartLure::ID {
                let Ok(request) = packet.decode::<StartLure>() else {
                    continue;
                };
                let target = request
                    .target_data
                    .first()
                    .map_or(Uuid::nil(), |block| block.target_id);
                saw.record(packet.id, target);
                // A region with no arm for the lure records the request and answers
                // nothing, which is the shape Ferroan is in today.
                if shapes.offer == Routing::Unanswered {
                    continue;
                }
                // `dest` is built from the offerer's presence at 158-162 and not from
                // the target's, which is the fact the offer step spends.
                let at = match shapes.offer {
                    Routing::PositionOfTheTarget => landed.get(&target).copied(),
                    _ => landed.get(&agent).copied(),
                };
                let Some(at) = at else { continue };
                let to = match shapes.offer {
                    Routing::RoutedToTheOfferer => agent,
                    _ => target,
                };
                let Some(peer) = peers.get(&to).copied() else {
                    continue;
                };
                let name = people
                    .get(&agent)
                    .map(|person| format!("{} {}", person.first, person.last))
                    .unwrap_or_default();
                send_packet(
                    &region,
                    peer,
                    &mut seq,
                    &offering(agent, target, &name, at),
                    true,
                )
                .await;
                // The one packet this region **sends** rather than answers a request
                // with, and recorded because a test has to be able to say the region
                // sent it: the `Unanswered` shape above is a `continue` inside the
                // branch that writes this, and "no (254) went out" is the claim that
                // branch makes. An empty recorder cannot make a claim of that form,
                // which is why the assertion beside it needed this line and not only
                // the two assertions on the requests the region received.
                saw.record(ImprovedInstantMessage::ID, DEST);
                continue;
            }

            // (71): the acceptor takes the offer, and `ParseFakeParcelID` at 197 takes
            // the destination apart.
            if packet.id == TeleportLureRequest::ID {
                let Ok(request) = packet.decode::<TeleportLureRequest>() else {
                    continue;
                };
                saw.record(packet.id, request.info.lure_id);
                // `Util.ParseFakeParcelID` at 197 taking the destination apart into the
                // place `RequestTeleportLocation` is then handed at 200.
                if let Some(at) = dests.get(&request.info.lure_id).copied() {
                    land(&region, shapes, from, &mut seq, &mut landed, agent, at).await;
                }
                continue;
            }

            // (26): the people search, answered with the rows the region's user
            // management holds for the name it was asked.
            if packet.id == AvatarPickerRequest::ID {
                let Ok(request) = packet.decode::<AvatarPickerRequest>() else {
                    continue;
                };
                saw.record(packet.id, request.agent_data.query_id);
                let query = field_str(&request.data.name);
                let mut reply = picking(agent, request.agent_data.query_id, &[]);
                match shapes.rows {
                    Rows::SomebodyElse => {
                        reply.data = [
                            row(stranger(), "Nobody", "Resident"),
                            row(stranger(), "Nobody", "Else"),
                        ]
                        .to_vec();
                    }
                    Rows::Empty => {}
                    Rows::Found => {
                        if let Some((found, person)) = people.iter().find(|(_, person)| {
                            query == format!("{} {}", person.first, person.last)
                        }) {
                            reply.data = vec![row(*found, &person.first, &person.last)];
                        }
                    }
                }
                send_packet(&region, from, &mut seq, &reply, false).await;
                continue;
            }

            // (252): the logout, answered with the (253) `SendLogoutPacket` writes at
            // 3414-3437 -- the agent id, the session id and one `InventoryData` holding
            // `UUID.Zero`, sent at once and not queued. Which session id goes in is
            // [`closing_session_id`]'s and not always the request's own, because a
            // region that wrote another viewer's id would still be sending a (253).
            if packet.id == LogoutRequest::ID {
                saw.record(packet.id, Uuid::nil());
                if let Ok(request) = packet.decode::<LogoutRequest>()
                    && let Some(session_id) = closing_session_id(shapes.closing, &request)
                {
                    let mut reply = LogoutReply::default();
                    reply.agent_data.agent_id = request.agent_data.agent_id;
                    reply.agent_data.session_id = session_id;
                    reply.inventory_data.push(logout_reply::InventoryData {
                        item_id: Uuid::nil(),
                    });
                    send_packet(&region, from, &mut seq, &reply, false).await;
                }
                continue;
            }
        }
    }

    // -- the refusals decided in the match -------------------------------------------

    #[tokio::test]
    async fn a_travel_step_with_no_home_region_is_not_ready() {
        // The standalone shape and not a run the brief asks for: the three travel doors
        // need a region handle to teleport to and the harness named no home region. The
        // two that move nobody never ask for one and are not refused here.
        let harness = Harness {
            neighbour: None,
            ..harness_with_neighbour()
        };
        let mut stage = stage(&harness, Shapes::default()).await;
        for id in ["teleport-landmark", "teleport-home", "teleport-offer"] {
            let mut built = foldered();
            let step = Step::find(id).expect("every handled step is a step of the walk");
            match knock(
                &harness,
                &mut stage.owner,
                &mut stage.chat,
                step,
                &context(),
                &mut built,
            )
            .await
            {
                Knock::Unready(why) => assert_eq!(
                    why, NO_HOME_REGION,
                    "{id} was refused for a reason of its own and not for the missing \
                     home region"
                ),
                _ => panic!("{id} ran with no home region"),
            }
        }
        let request = world::teleport_to(stage.owner.agent(), 0, AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    #[tokio::test]
    async fn the_landmark_and_the_relogin_steps_with_an_empty_hand_are_not_ready() {
        // The walk's own empty hand and not the region's silence, which is the
        // difference [`Knock::Unready`] and [`Knock::Missing`] exist to keep apart. The
        // relogin step is refused twice over and the two notes are different: no folder
        // to fetch in, and no item to fetch once there is one.
        let harness = harness_with_neighbour();
        let mut stage = stage(&harness, Shapes::default()).await;
        let mut built = Built::default();
        for (id, why) in [
            ("teleport-landmark", NO_FOLDER),
            ("log-out-in", NO_FOLDER_RELOGIN),
        ] {
            let step = Step::find(id).expect("every handled step is a step of the walk");
            match knock(
                &harness,
                &mut stage.owner,
                &mut stage.chat,
                step,
                &context(),
                &mut built,
            )
            .await
            {
                Knock::Unready(given) => {
                    assert_eq!(given, why, "{id} was refused for another reason")
                }
                _ => panic!("{id} ran with an empty hand"),
            }
        }
        // A folder and no landmark: the relogin step fetches the **item**, so the two
        // halves of [`Built::landmark`] are asked of two different steps.
        built.folder = Some(FOLDER);
        let step = Step::find("log-out-in").expect("every handled step is a step of the walk");
        match knock(
            &harness,
            &mut stage.owner,
            &mut stage.chat,
            step,
            &context(),
            &mut built,
        )
        .await
        {
            Knock::Unready(why) => assert_eq!(why, NO_LANDMARK),
            _ => panic!("the relogin step ran with a folder and no landmark"),
        }
        let request = world::teleport_to(stage.owner.agent(), 0, AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    // -- the landmark door -----------------------------------------------------------

    #[tokio::test]
    async fn a_region_that_walks_out_plants_a_landmark_asks_for_it_and_walks_back_answers_the_step()
    {
        let harness = harness_with_neighbour();
        let mut stage = stage(&harness, Shapes::default()).await;
        let mut built = foldered();
        let heard = run(
            &mut stage,
            &harness,
            &context(),
            "teleport-landmark",
            &mut built,
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Pass),
            "the landmark step recorded {verdict:?} ({note}) against a region that did \
             every leg of 752, 759, 2877-2889 and 10709-10755"
        );
        assert_eq!(
            built.landmark,
            Some(first_hour_inventory::Created {
                item: ITEM,
                asset: ASSET,
            }),
            "the step did not hold both halves of the create, and the relogin step behind \
             it fetches the item while this one sends the asset"
        );
        // The (65) carries the **asset** and not the item: `Info.LandmarkID` is an asset
        // id (`LLClientView.cs` 10709-10755 at Pin10), and a step that sent the item's
        // id would be asking for an asset the store never numbered.
        assert_eq!(
            stage.saw.named_of(TeleportLandmarkRequest::ID),
            vec![ASSET],
            "the landmark request did not name the asset the create numbered"
        );
        assert_eq!(
            stage.saw.named_of(CreateInventoryItem::ID),
            vec![Uuid::from_u128(u128::from(LANDMARK_CALLBACK))],
            "the create did not carry the callback this step alone uses"
        );
        // Out, walk off, create, ask, back.
        assert_eq!(stage.saw.count(), 5, "the five legs were not five requests");
        let request = world::teleport_to(stage.owner.agent(), home_handle(&harness), AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    #[tokio::test]
    async fn a_region_that_answers_the_landmark_request_where_it_stands_is_a_wrong_landing() {
        // Leg three and [`Landmark::WhereItStands`] together, and the reason both exist.
        //
        // `RequestTeleportLandmark` reads the destination out of the **asset** at
        // `EntityTransferModule.cs` 1666 and never looks at the presence again, so a
        // region answering out of the presence -- or one that ignores the destination and
        // reports the avatar's current position, which is what this module's own region
        // did before leg three was spent -- lands the walker where it already stands. The
        // step asks from [`HERE`] and expects to be back at [`people_travel::AWAY`], and
        // [`LANDING_TOLERANCE`] refuses the two 16.97 m apart.
        //
        // Without leg three the shape is invisible: the walker plants the landmark at
        // wherever it stands and then asks for it from there, and a loopback reads as a
        // teleport that worked. The passing loopback case above is the witness of that,
        // and it passes for the reason it always did.
        let harness = harness_with_neighbour();
        let mut stage = stage(
            &harness,
            Shapes {
                landmark: Landmark::WhereItStands,
                ..Shapes::default()
            },
        )
        .await;
        let mut built = foldered();
        let heard = run(
            &mut stage,
            &harness,
            &context(),
            "teleport-landmark",
            &mut built,
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Fail),
            "the landmark step recorded {verdict:?} ({note}) against a region that answered \
             the request at the place the walker already stood"
        );
        // The figure is a literal and not
        // [`super::people_travel::horizontal_gap`] called a second time, for the reason
        // the arrival read's own test gives: the note is built with that function, so a
        // test rebuilding the expected text with it reads the answer out of the code
        // under test.
        assert!(
            note.contains("landed the walker 17.0 m from the place this step asked for"),
            "the note does not carry the gap the landing missed by: {note}"
        );
        assert!(
            built.landmark.is_some(),
            "the create was refused too, and the two faults are told apart by this one"
        );
        // Out, walk off, create, ask, back.
        assert_eq!(stage.saw.count(), 5, "the five legs were not five requests");
        let request = world::teleport_to(stage.owner.agent(), home_handle(&harness), AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    #[tokio::test]
    async fn a_region_that_numbers_no_asset_for_the_landmark_does_not_answer_the_step() {
        // A nil `LandmarkID` is the **home** request at 10750, so a create that
        // numbered no asset has to refuse leg four rather than send the nil and ask a
        // different step's question with it. The region then answers no (65) at all, and
        // leg three is never spent either: nothing was planted, so there is no planted
        // place to walk off.
        let harness = harness_with_neighbour();
        let mut stage = stage(
            &harness,
            Shapes {
                create: Create::NoAsset,
                ..Shapes::default()
            },
        )
        .await;
        let mut built = foldered();
        let heard = run(
            &mut stage,
            &harness,
            &context(),
            "teleport-landmark",
            &mut built,
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Fail),
            "the landmark step recorded {verdict:?} ({note}) against a create that numbered \
             no asset"
        );
        assert!(
            note.contains("numbered no asset"),
            "the note does not carry the create's own fault: {note}"
        );
        assert!(built.landmark.is_none(), "a refused create was still held");
        assert!(
            stage.saw.named_of(TeleportLandmarkRequest::ID).is_empty(),
            "a nil landmark id went out, and the region would have answered the home step"
        );
        // Out, create, back: the way back is spent whether or not leg three was, because
        // leg one left the walker at [`AWAY`].
        assert_eq!(
            stage.saw.count(),
            3,
            "the legs were not out, create and back"
        );
        let request = world::teleport_to(stage.owner.agent(), home_handle(&harness), AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    #[tokio::test]
    async fn a_region_that_refuses_the_landmark_request_does_not_let_the_way_back_answer_it() {
        // The `row` flag of [`back`], witnessed. Leg three is refused with 10730's own
        // sentence, the way back is answered at [`super::HERE`], and a step that read the
        // return's landing as the row's would record PASS for a teleport the region
        // refused and the acceptor... the walker never made.
        let harness = harness_with_neighbour();
        let mut stage = stage(
            &harness,
            Shapes {
                landmark: Landmark::Refuse,
                ..Shapes::default()
            },
        )
        .await;
        let mut built = foldered();
        let heard = run(
            &mut stage,
            &harness,
            &context(),
            "teleport-landmark",
            &mut built,
        )
        .await;
        assert!(
            heard.answer.is_none(),
            "the way back's landing became the row's answer: {}",
            heard.answer.unwrap_or_default()
        );
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Fail),
            "the landmark step recorded {verdict:?} ({note}) against a region that refused \
             the landmark request"
        );
        assert!(
            note.contains("Could not find the landmark asset data"),
            "the note does not carry the region's own reason: {note}"
        );
        // Out, walk off, create, ask, back.
        assert_eq!(stage.saw.count(), 5, "the five legs were not five requests");
        let request = world::teleport_to(stage.owner.agent(), home_handle(&harness), AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    #[tokio::test]
    async fn a_region_silent_on_the_way_out_does_not_answer_the_landmark_step() {
        // The (73) says only that a teleport began, so a step that read the announce as
        // the answer would pass here. Leg one unanswered also ends the step before the
        // create, and the row is MISSING: the region's silence and not the walk's, since
        // nothing went out but a teleport.
        let harness = harness_with_neighbour();
        let mut stage = stage(
            &harness,
            Shapes {
                travel: Travel::Silence,
                ..Shapes::default()
            },
        )
        .await;
        let mut built = foldered();
        let heard = run(
            &mut stage,
            &harness,
            &context(),
            "teleport-landmark",
            &mut built,
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Missing),
            "the landmark step recorded {verdict:?} ({note}) against a region that sent the \
             announce and nothing else"
        );
        assert_eq!(
            stage.saw.count(),
            1,
            "the create went out behind an unanswered leg"
        );
        let request = world::teleport_to(stage.owner.agent(), home_handle(&harness), AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    // -- the offer door --------------------------------------------------------------

    #[tokio::test]
    async fn a_region_that_offers_and_lets_the_acceptor_take_it_answers_the_step() {
        let harness = harness_with_neighbour();
        let mut stage = stage(&harness, Shapes::default()).await;
        let mut built = Built::default();
        let heard = run(
            &mut stage,
            &harness,
            &context(),
            "teleport-offer",
            &mut built,
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Pass),
            "the offer step recorded {verdict:?} ({note}) against a region that wrote the \
             (254) `OnStartLure` writes and resolved the destination `ParseFakeParcelID` \
             would"
        );
        assert_eq!(
            stage.saw.named_of(StartLure::ID),
            vec![harness.chat.principal_id],
            "the offer did not name the acceptor as its target"
        );
        // The destination the (254) carried and not a constant of the step's own: leg
        // three's `lure_id` has to be the one leg two answered with.
        assert_eq!(
            stage.saw.named_of(TeleportLureRequest::ID),
            vec![DEST],
            "the acceptor's lure request did not carry the destination the offer named"
        );
        assert_eq!(
            stage.saw.count(),
            5,
            "out, the offer the region sent, take and back are five packets on the wire, \
             four of them requests: the (254) is the one packet this region sends, and the \
             recorder holds what the region put on the wire and not only what it received"
        );
        let request = world::teleport_to(stage.owner.agent(), home_handle(&harness), AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    #[tokio::test]
    async fn a_region_that_builds_the_offer_from_the_target_does_not_answer_the_step() {
        // `dest` is built from the **offerer's** presence (`LureModule.cs` 158-162 at
        // Pin10), and the offerer has been walked out to [`AWAY`] first, so a region
        // building it from the target names a place 16.97 m off and the landing check
        // refuses it. With both viewers at [`super::HERE`] the hole would be invisible.
        let harness = harness_with_neighbour();
        let mut stage = stage(
            &harness,
            Shapes {
                offer: Routing::PositionOfTheTarget,
                ..Shapes::default()
            },
        )
        .await;
        let mut built = Built::default();
        let heard = run(
            &mut stage,
            &harness,
            &context(),
            "teleport-offer",
            &mut built,
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Fail),
            "the offer step recorded {verdict:?} ({note}) against an offer built from the \
             target's presence"
        );
        assert!(
            note.contains("m from where the offerer stands"),
            "the note does not carry the gap: {note}"
        );
        assert!(
            stage.saw.named_of(TeleportLureRequest::ID).is_empty(),
            "a destination was sent for an offer that never came back"
        );
        let request = world::teleport_to(stage.owner.agent(), home_handle(&harness), AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    #[tokio::test]
    async fn a_region_that_routes_the_offer_to_the_offerer_is_a_routing_failure() {
        // `MessageTransferModule.SendInstantMessage` sends to `toAgentID`'s client, so a
        // (254) at the offerer is a region routing it to the wrong viewer. The acceptor
        // is left without the one packet that can answer it and the wait runs out -- but
        // the packet **did** arrive, on the other circuit, and it is this request's own
        // invitation, so [`misrouted`] reports the routing and [`resolve`] gives the row
        // a FAIL under "the region answered, and it is not this" rather than the MISSING
        // below. The two are told apart by the packet and not by the silence: the
        // `Unanswered` region sends nothing at all, and that is the shape
        // `fixtures/first-hour/gaps.txt` needs a line for.
        //
        // The wait runs its whole [`first_hour::STEP_WAIT`] here, because a
        // [`Read::Wrong`] does not end one and the acceptor never answers: 15 s of this
        // test is the shape and not the harness.
        let harness = harness_with_neighbour();
        let mut stage = stage(
            &harness,
            Shapes {
                offer: Routing::RoutedToTheOfferer,
                ..Shapes::default()
            },
        )
        .await;
        let mut built = Built::default();
        let heard = run(
            &mut stage,
            &harness,
            &context(),
            "teleport-offer",
            &mut built,
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Fail),
            "the offer step recorded {verdict:?} ({note}) against a region that routed the \
             offer to the offerer"
        );
        assert!(
            note.contains("routed to the offerer's circuit"),
            "the note does not carry the routing: {note}"
        );
        assert!(
            stage.saw.named_of(TeleportLureRequest::ID).is_empty(),
            "the acceptor took an offer it was never sent"
        );
        let request = world::teleport_to(stage.owner.agent(), home_handle(&harness), AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    /// A region with no arm for the (70) at all, which is what Ferroan is in today:
    /// `crates/ferroan-scene/src/frame/scene_lure.rs` says the offer half is not
    /// ported, and Q863 landed the `TeleportLureRequest` (71) the acceptor answers with
    /// and left `StartLure` out. The row is a MISSING and not a FAIL, and the two
    /// assertions beside it are the pair the live run of 1 January 2027 got wrong --
    /// the request went out, so silence is a MISSING, and nothing came back, so nothing
    /// is a wrong answer. `fixtures/first-hour/gaps.txt` names Q863 against this step.
    #[tokio::test]
    async fn a_region_with_no_arm_for_the_lure_does_not_answer_the_step() {
        let harness = harness_with_neighbour();
        let mut stage = stage(
            &harness,
            Shapes {
                offer: Routing::Unanswered,
                ..Shapes::default()
            },
        )
        .await;
        let mut built = Built::default();
        let heard = run(
            &mut stage,
            &harness,
            &context(),
            "teleport-offer",
            &mut built,
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Missing),
            "the offer step recorded {verdict:?} ({note}) against a region that never answered \
             the lure request"
        );
        assert!(
            note.contains("no answer within"),
            "the note does not say the wait ran out: {note}"
        );
        assert!(
            !stage.saw.named_of(StartLure::ID).is_empty(),
            "the offer never went out, and silence over a request that was never sent is \
             not a MISSING"
        );
        assert!(
            stage.saw.named_of(ImprovedInstantMessage::ID).is_empty(),
            "the region sent an instant message it had no arm for"
        );
        assert!(
            stage.saw.named_of(TeleportLureRequest::ID).is_empty(),
            "the acceptor took an offer it was never sent"
        );
        let request = world::teleport_to(stage.owner.agent(), home_handle(&harness), AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    // -- the home door ---------------------------------------------------------------

    #[tokio::test]
    async fn a_region_that_sets_home_and_teleports_there_answers_the_step() {
        let harness = harness_with_neighbour();
        let mut stage = stage(&harness, Shapes::default()).await;
        let mut built = Built::default();
        let heard = run(
            &mut stage,
            &harness,
            &context(),
            "teleport-home",
            &mut built,
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Pass),
            "the home step recorded {verdict:?} ({note}) against a region that wrote the \
             home position, alerted it and teleported there"
        );
        // The nil landmark id, which is `HandleTeleportLandmarkRequest`'s home request
        // at 10750 and not the landmark step's.
        assert_eq!(
            stage.saw.named_of(TeleportLandmarkRequest::ID),
            vec![Uuid::nil()],
            "the home request did not carry a nil landmark id"
        );
        assert_eq!(
            stage.saw.count(),
            3,
            "set home, teleport and back are three requests"
        );
        let request = world::teleport_to(stage.owner.agent(), home_handle(&harness), AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    #[tokio::test]
    async fn a_region_that_sets_home_and_says_the_write_failed_does_not_answer_the_step() {
        // The gate. `ClientOnSetHome` sends the same sentence when the land lookup fails
        // (2652) and when `SetHome` returns false (2691), and the alert is the only
        // witness of the half of the step the teleport cannot say -- so a wrong one ends
        // the step in front of the round trip that would otherwise own the row's answer
        // and record PASS. The walker has not moved, so no way back is owed either.
        let harness = harness_with_neighbour();
        let mut stage = stage(
            &harness,
            Shapes {
                alert: Some("/Set Home request failed."),
                ..Shapes::default()
            },
        )
        .await;
        let mut built = Built::default();
        let heard = run(
            &mut stage,
            &harness,
            &context(),
            "teleport-home",
            &mut built,
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Fail),
            "the home step recorded {verdict:?} ({note}) against a region that said the \
             write failed"
        );
        assert!(
            note.contains("Set Home request failed"),
            "the note does not carry the region's own sentence: {note}"
        );
        assert_eq!(
            stage.saw.count(),
            1,
            "the round trip ran behind a wrong alert and would have answered the row"
        );
        let request = world::teleport_to(stage.owner.agent(), home_handle(&harness), AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    #[tokio::test]
    async fn a_region_that_sets_home_and_sends_no_alert_does_not_answer_the_step() {
        // Every one of the six paths of `ClientOnSetHome` sends exactly one alert, so
        // none is a region that did not answer and not a door it left closed: the wait
        // ran its whole [`first_hour::STEP_WAIT`] with no (135) in it, which is the
        // no-answer verdict and not a verdict about a sentence. The step ends at the
        // gate rather than going on to the nil landmark request, which would own the
        // row's answer on a home position the region never wrote -- a stale one from an
        // earlier run still lands the walker somewhere and passes.
        let harness = harness_with_neighbour();
        let mut stage = stage(
            &harness,
            Shapes {
                alert: None,
                ..Shapes::default()
            },
        )
        .await;
        let mut built = Built::default();
        let heard = run(
            &mut stage,
            &harness,
            &context(),
            "teleport-home",
            &mut built,
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Missing),
            "the home step recorded {verdict:?} ({note}) against a region that sent no alert"
        );
        assert!(
            note.contains("no answer within"),
            "the note does not say the wait ran out: {note}"
        );
        // Set home and nothing else: the round trip did not run behind the silence, and
        // it would have owned the row's answer.
        assert_eq!(
            stage.saw.count(),
            1,
            "the round trip ran behind an unanswered alert and would have answered the row"
        );
        let request = world::teleport_to(stage.owner.agent(), home_handle(&harness), AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    #[tokio::test]
    async fn a_region_that_sends_an_alert_with_no_text_does_not_answer_the_step() {
        // `Util.StringToBytes256` hands empty content an empty field rather than a lone
        // terminator (`Util.cs` 2851-2868 at Pin10), so an alert with no text is one the
        // region sent and this crate could not read an answer out of -- and a note of ""
        // would be a row that says nothing.
        let harness = harness_with_neighbour();
        let mut stage = stage(
            &harness,
            Shapes {
                alert: Some(""),
                ..Shapes::default()
            },
        )
        .await;
        let mut built = Built::default();
        let heard = run(
            &mut stage,
            &harness,
            &context(),
            "teleport-home",
            &mut built,
        )
        .await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Fail),
            "the home step recorded {verdict:?} ({note}) against an alert with no text"
        );
        assert!(
            note.contains(NO_ALERT_TEXT),
            "the note does not name the empty alert: {note}"
        );
        let request = world::teleport_to(stage.owner.agent(), home_handle(&harness), AWAY);
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    // -- the people search -----------------------------------------------------------

    #[tokio::test]
    async fn a_region_that_finds_the_avatar_answers_the_step() {
        let harness = harness_with_neighbour();
        let mut stage = stage(&harness, Shapes::default()).await;
        let mut built = Built::default();
        let heard = run(&mut stage, &harness, &context(), "find-person", &mut built).await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Pass),
            "the people search recorded {verdict:?} ({note}) against a region that holds \
             the account it was asked for"
        );
        assert_eq!(
            stage.saw.named_of(AvatarPickerRequest::ID),
            vec![PICKER_QUERY_ID],
            "the search did not carry the query id the reply has to echo"
        );
        assert_eq!(stage.saw.count(), 1, "one search is one request");
        let request = picking_request(stage.owner.agent());
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    #[tokio::test]
    async fn a_region_that_finds_somebody_else_does_not_answer_the_step() {
        // The row is looked for and not counted, and the note names every row the search
        // answered with: a count says the search found somebody and not who, which is the
        // whole of the row.
        let harness = harness_with_neighbour();
        let mut stage = stage(
            &harness,
            Shapes {
                rows: Rows::SomebodyElse,
                ..Shapes::default()
            },
        )
        .await;
        let mut built = Built::default();
        let heard = run(&mut stage, &harness, &context(), "find-person", &mut built).await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Fail),
            "the people search recorded {verdict:?} ({note}) against a region that found \
             two strangers"
        );
        assert!(
            note.contains("none of them is") && note.contains("Nobody Resident"),
            "the note carries a count and not the rows: {note}"
        );
        let request = picking_request(stage.owner.agent());
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    #[tokio::test]
    async fn a_region_that_answers_a_search_with_no_row_does_not_answer_the_step() {
        // `SendAvatarPickerReply` always answers (3096-3160 at Pin10): an empty user list
        // still goes out with the count byte at zero, so no row is the region's answer
        // and the row is a FAIL and not a MISSING.
        let harness = harness_with_neighbour();
        let mut stage = stage(
            &harness,
            Shapes {
                rows: Rows::Empty,
                ..Shapes::default()
            },
        )
        .await;
        let mut built = Built::default();
        let heard = run(&mut stage, &harness, &context(), "find-person", &mut built).await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Fail),
            "the people search recorded {verdict:?} ({note}) against a region that answered \
             with no row"
        );
        assert!(
            note.contains("no row at all"),
            "the note does not name the empty reply: {note}"
        );
        let request = picking_request(stage.owner.agent());
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    /// A (26) for the `stopped` witness, which is the search's own door and not another
    /// one's: a region that answers only one door leaves a request of another door
    /// uncounted however long it runs.
    fn picking_request(agent: Agent) -> AvatarPickerRequest {
        AvatarPickerRequest {
            agent_data: avatar_picker_request::AgentData {
                agent_id: agent.agent_id,
                session_id: agent.session_id,
                query_id: PICKER_QUERY_ID,
            },
            data: avatar_picker_request::Data {
                name: str_field("Chat Resident"),
            },
        }
    }

    // -- the relogin door ------------------------------------------------------------

    #[tokio::test]
    async fn a_region_that_answers_the_logout_and_the_walk_never_gets_back_in_does_not_answer_the_step()
     {
        // The logout half and the relogin half, over the real circuit: the (252) goes
        // out, the (253) comes back, `Session::dispatch` sets `logged_out` and
        // `Session::logout` returns -- and then there is no login server, because
        // `harness_with_neighbour` names no endpoint. The relogin is a failed one and is
        // recorded as a circuit failure and not as silence, since the step went out.
        let harness = Harness {
            login_uri: "http://127.0.0.1:1/".to_string(),
            ..harness_with_neighbour()
        };
        let mut stage = stage(&harness, Shapes::default()).await;
        let mut built = Built {
            folder: Some(FOLDER),
            landmark: Some(first_hour_inventory::Created {
                item: ITEM,
                asset: ASSET,
            }),
            ..Default::default()
        };
        let heard = run(&mut stage, &harness, &context(), "log-out-in", &mut built).await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Fail),
            "the relogin step recorded {verdict:?} ({note}) against a region that answered \
             the logout and a grid with no login endpoint"
        );
        assert!(
            note.contains("the circuit failed"),
            "the note does not carry the failed login: {note}"
        );
        assert_eq!(
            stage.saw.named_of(LogoutRequest::ID),
            vec![Uuid::nil()],
            "the logout was not the step's own request"
        );
        assert_eq!(stage.saw.count(), 1, "the logout was not one request");
        let request = LogoutRequest {
            agent_data: logout_request::AgentData {
                agent_id: stage.owner.agent().agent_id,
                session_id: stage.owner.agent().session_id,
            },
        };
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    #[tokio::test]
    async fn a_region_that_never_answers_the_logout_is_a_missing() {
        // The one shape of the five a gaps line could excuse, and right that it is: a
        // region that never sends a (253) did not answer. `Session::logout` drives to
        // its deadline and returns `SessionError::Timeout`, and the relogin is skipped
        // because a session whose circuit never got a reply is not one worth logging in
        // over.
        let harness = harness_with_neighbour();
        let mut stage = stage(
            &harness,
            Shapes {
                closing: Closing::Silent,
                ..Shapes::default()
            },
        )
        .await;
        let mut built = Built {
            folder: Some(FOLDER),
            landmark: Some(first_hour_inventory::Created {
                item: ITEM,
                asset: ASSET,
            }),
            ..Default::default()
        };
        let heard = run(&mut stage, &harness, &context(), "log-out-in", &mut built).await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Missing),
            "the relogin step recorded {verdict:?} ({note}) against a region that never \
             answered the logout"
        );
        assert_eq!(stage.saw.count(), 1, "the logout was not one request");
        let request = LogoutRequest {
            agent_data: logout_request::AgentData {
                agent_id: stage.owner.agent().agent_id,
                session_id: stage.owner.agent().session_id,
            },
        };
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    #[tokio::test]
    async fn a_logout_reply_naming_another_session_is_not_an_acknowledgement() {
        // The same verdict as the shape above and for a different reason, which is what
        // makes it worth a test of its own: the (253) **does** arrive, it decodes and
        // it is a (253), and its session id is the chat viewer's and not the owner's.
        // `Session::dispatch` reads the two ids at `LLClientView.cs` 3425-3426, so
        // `logged_out` stays down, `Session::logout` drives to its deadline and the
        // relogin is skipped -- a MISSING and not the FAIL below.
        //
        // Before the id match this is the FAIL: a session that took any decodable reply
        // as its own acknowledgement advanced to the login, and with a grid that has no
        // login endpoint the row read "the circuit failed" beside a note about a step
        // that had never been acknowledged. The harness names no endpoint in both
        // tests, so the only thing between them is the id.
        let harness = Harness {
            login_uri: "http://127.0.0.1:1/".to_string(),
            ..harness_with_neighbour()
        };
        let mut stage = stage(
            &harness,
            Shapes {
                closing: Closing::AnotherSession(CHAT_SESSION),
                ..Shapes::default()
            },
        )
        .await;
        let mut built = Built {
            folder: Some(FOLDER),
            landmark: Some(first_hour_inventory::Created {
                item: ITEM,
                asset: ASSET,
            }),
            ..Default::default()
        };
        let heard = run(&mut stage, &harness, &context(), "log-out-in", &mut built).await;
        let (verdict, note) = resolve(&heard);
        assert!(
            matches!(verdict, first_hour::Verdict::Missing),
            "the relogin step recorded {verdict:?} ({note}) against a region whose (253) \
             named another session"
        );
        assert_eq!(stage.saw.count(), 1, "the logout was not one request");
        let request = LogoutRequest {
            agent_data: logout_request::AgentData {
                agent_id: stage.owner.agent().agent_id,
                session_id: stage.owner.agent().session_id,
            },
        };
        stage
            .region
            .stopped(&mut stage.owner, &stage.saw, &request)
            .await;
    }

    /// The region handle the travel steps teleport to: the harness's own home tiles,
    /// read the way [`knock`] reads them and not as a second constant.
    fn home_handle(harness: &Harness) -> u64 {
        let neighbour = harness
            .neighbour
            .as_ref()
            .expect("the test harness names a home region");
        region_handle(neighbour.home_x, neighbour.home_y)
    }
}
