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
//   Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs
//   Source/OpenSim.Server.Handlers/Inventory/XInventoryInConnector.cs
//   KanikaBreed/OpenSim-Tranquillity @ 40432e0f83d3802434f898a4e28687bd977d5cf5
// and, for GetItem and DeleteItems (Q73), re-read at
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Robust `xinventory` client. The region keeps no inventory store of its own.
//! A non-success HTTP status is a transport failure. `CheckReturn` false is a
//! null service result. Reply bodies are not copied into errors.

use std::time::Duration;

use ferroan_diag::{self, INVENTORY_CONTENT_ROWS, INVENTORY_REPLY, Kind};
use ferroan_http::{
    Field, FieldMap, build_query_string, parse_xml_response, parse_xml_response_stream, url_encode,
};
use uuid::Uuid;

const MAX_REPLY: usize = 8 * 1024 * 1024;
/// The rows one `GETFOLDERCONTENT` reply may carry (`inventory.content-rows`):
/// folder rows and item rows together. The same bound as `object.task-items` —
/// a folder holding more rows than any part can hold task items is past the
/// state the pin's own structures reach.
const MAX_CONTENT_ROWS: usize = 10_000;

#[derive(Debug, thiserror::Error)]
pub enum InventoryError {
    #[error("inventory service request failed")]
    Transport,
    #[error("inventory service reply could not be read")]
    Reply,
}

#[derive(Clone, Debug)]
pub struct InvFolder {
    pub id: Uuid,
    pub parent_id: Uuid,
    pub name: String,
    pub type_code: i32,
    pub version: i32,
    pub owner: Uuid,
}

#[derive(Clone, Debug)]
pub struct InvItem {
    pub id: Uuid,
    pub asset_id: Uuid,
    pub folder: Uuid,
    pub name: String,
    pub description: String,
    pub asset_type: i32,
    pub inv_type: i32,
    pub current_permissions: u32,
    pub next_permissions: u32,
    pub everyone_permissions: u32,
    pub base_permissions: u32,
    pub group_permissions: u32,
    pub flags: u32,
    pub creator_id: String,
    /// `CreatorData`, the `home_url;name` form. C#'s default is the empty
    /// string (`SceneObjectPart.cs` 573), never null.
    pub creator_data: String,
    pub owner: Uuid,
    pub group_id: Uuid,
    pub group_owned: bool,
    pub sale_price: i32,
    pub sale_type: i32,
    pub creation_date: i32,
    /// `ExperienceID`, the experience this item is linked to. Both verbs the
    /// pin's connector sends carry it — `AddItem` and `UpdateItem`
    /// (`XInventoryServicesConnector.cs` 442 and 475) — and the service reads
    /// it back as an optional parse that leaves the zero UUID absent or
    /// unparseable (`crates/ferroan-services/src/inventory/http.rs` 718–721),
    /// then stores the request's own value (`inventory/service.rs` 1304). An
    /// item built here rather than decoded from a reply therefore carries the
    /// zero UUID, which is what the pin's own constructor leaves
    /// (`docs/found/Q28f.md` 58).
    pub experience_id: Uuid,
}

#[derive(Clone, Debug)]
pub struct Collection {
    pub folder_id: Uuid,
    pub owner_id: Uuid,
    pub version: i32,
    pub folders: Vec<InvFolder>,
    pub items: Vec<InvItem>,
}

#[derive(Clone)]
pub struct InventoryClient {
    endpoint: String,
    http: reqwest::Client,
}

impl InventoryClient {
    pub fn endpoint(service_uri: &str) -> String {
        let trimmed = service_uri.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        if trimmed.ends_with('/') {
            format!("{trimmed}xinventory")
        } else {
            format!("{trimmed}/xinventory")
        }
    }

    pub fn new(service_uri: &str, http: reqwest::Client) -> Option<Self> {
        let endpoint = Self::endpoint(service_uri);
        if endpoint.is_empty() {
            None
        } else {
            Some(Self { endpoint, http })
        }
    }

    /// `None` is a null connector result, the one `CheckReturn` false gives at
    /// 248-249. A transport error is `Err`, and both callers read it as the
    /// all-null array 320-325 answers: one null slot per id, which is what the
    /// walk goes on with and what `fetch_caps`'s empty slots are.
    pub async fn folders_content(
        &self,
        principal: Uuid,
        ids: &[Uuid],
    ) -> Result<Option<Vec<Option<Collection>>>, InventoryError> {
        let folders = ids
            .iter()
            .map(Uuid::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let body = format!(
            "METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL={principal}&FOLDERS={folders}&COUNT={}",
            ids.len()
        );
        // The stream decode, because `GetMultipleFoldersContent` reaches the
        // connector through `MakeRequest(string)` (705-708) and so through the
        // same `MakePostDicRequest` that reads at 841: a body the reader refuses
        // throws out of 847 and is caught at 320-323, and 325 returns the
        // all-null array 241 built. Reading it as `ParseXmlResponse(string)`
        // answers `{}` instead, which `check_return` reads as the `CheckReturn`
        // false at 248 — a refusal the pin never saw, because the pin's request
        // had already been answered and its reply was merely unreadable.
        let reply = self.post_raw_stream(&body).await?;
        if !check_return(&reply) {
            return Ok(None);
        }
        let mut collections = Vec::with_capacity(ids.len());
        for id in ids {
            collections.push(collection_at(&reply, id));
        }
        Ok(Some(collections))
    }

    /// Aligned with `ids`. A null slot is a missing item. `Ok(None)` means the
    /// connector returned null.
    pub async fn items(
        &self,
        principal: Uuid,
        ids: &[Uuid],
    ) -> Result<Option<Vec<Option<InvItem>>>, InventoryError> {
        if ids.is_empty() {
            return Ok(Some(Vec::new()));
        }
        let listed = ids
            .iter()
            .map(Uuid::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let body = format!(
            "METHOD=GETMULTIPLEITEMS&PRINCIPAL={principal}&ITEMS={listed}&COUNT={}",
            ids.len()
        );
        let reply = self.post_raw(&body).await?;
        if !check_return(&reply) {
            return Ok(None);
        }
        let mut slots = Vec::new();
        for (key, value) in &reply {
            if !key.starts_with("item_") {
                continue;
            }
            slots.push(match value {
                Field::Map(map) => Some(build_item(map)),
                _ => None,
            });
        }
        Ok(Some(slots))
    }

    /// `GetItem` (`XInventoryServicesConnector.cs` 536–560): one item of the
    /// principal. `Ok(None)` is the service answering null, a refusal or an
    /// exception the connector catches; `Err` is a transport failure the
    /// caller treats the same way, as the pin's caught exception does.
    pub async fn get_item(
        &self,
        principal: Uuid,
        id: Uuid,
    ) -> Result<Option<InvItem>, InventoryError> {
        let body = format!("METHOD=GETITEM&ID={id}&PRINCIPAL={principal}");
        let reply = self.post_raw(&body).await?;
        if !check_return(&reply) {
            return Ok(None);
        }
        Ok(match reply.get("item") {
            Some(Field::Map(map)) => Some(build_item(map)),
            _ => None,
        })
    }

    pub async fn folder(
        &self,
        principal: Uuid,
        folder: Uuid,
    ) -> Result<Option<InvFolder>, InventoryError> {
        let body = format!("METHOD=GETFOLDER&ID={folder}&PRINCIPAL={principal}");
        let reply = self.post_raw(&body).await?;
        if !check_return(&reply) {
            return Ok(None);
        }
        Ok(match reply.get("folder") {
            Some(Field::Map(map)) => Some(build_folder(map)),
            _ => None,
        })
    }

    /// `GetFolderForType` (`XInventoryServicesConnector.cs` 190–199): the
    /// principal's folder of a type, or `Ok(None)` when the service has none.
    /// The connector catches nothing in 190–199, so a body the reader cannot
    /// parse is [`Decode::Throwing`] here and answers `Err` rather than the
    /// empty map a refusal reads: `Scene.AddInventoryItem` (614–672) has no
    /// `try` either, and 628–629's lookup therefore ends that method and the
    /// packet behind it (Q912 FIX 2).
    ///
    /// `Ok(None)` is the *empty document* and one thing only. The service builds
    /// its reply from a dictionary it fills only when the service answered a
    /// folder (`XInventoryInConnector.cs` 296–310), so a principal with no folder
    /// of that type is answered `<ServerResponse />` with no `RESULT`, [`check_return`]
    /// reads that as false at 134 and the connector returns null. A reply that
    /// passes `CheckReturn` and names no folder is a different state and not this
    /// one: 198 indexes `ret["folder"]` rather than looking it up, so it throws
    /// `KeyNotFoundException`, and a value that is not a dictionary throws
    /// `InvalidCastException` on the same line. Neither is caught between there
    /// and the caller, so both are the [`InventoryError::Reply`] below and not a
    /// folder to fall through to (Q912 FIX 2).
    pub async fn folder_for_type(
        &self,
        principal: Uuid,
        type_code: i32,
    ) -> Result<Option<InvFolder>, InventoryError> {
        let body = format!("METHOD=GETFOLDERFORTYPE&PRINCIPAL={principal}&TYPE={type_code}");
        let reply = self.post_raw_stream(&body).await?;
        if !check_return(&reply) {
            return Ok(None);
        }
        match reply.get("folder") {
            Some(Field::Map(map)) => Ok(Some(build_folder(map))),
            _ => Err(InventoryError::Reply),
        }
    }

    /// `GetRootFolder` (180–188): the principal's root folder. The connector
    /// catches nothing in 180–188, so this is [`Decode::Throwing`] for the same
    /// reason [`Self::folder_for_type`] is, and 639's root lookup lets the throw
    /// end the add as the type lookup at 628–629 ends it.
    ///
    /// The same two answers as [`Self::folder_for_type`] and for the same reason:
    /// the empty document is `Ok(None)`, and a success whose `folder` 187 indexes
    /// is missing or is not a dictionary the [`InventoryError::Reply`] the pin's
    /// `KeyNotFoundException` and `InvalidCastException` raise there (Q912
    /// FIX 2). `HandleGetRootFolder` (`XInventoryInConnector.cs` 280–294) fills
    /// its dictionary the same way 296–310 does.
    pub async fn root_folder(&self, principal: Uuid) -> Result<Option<InvFolder>, InventoryError> {
        let body = format!("METHOD=GETROOTFOLDER&PRINCIPAL={principal}");
        let reply = self.post_raw_stream(&body).await?;
        if !check_return(&reply) {
            return Ok(None);
        }
        match reply.get("folder") {
            Some(Field::Map(map)) => Ok(Some(build_folder(map))),
            _ => Err(InventoryError::Reply),
        }
    }

    /// `GetFolderContent` (`XInventoryServicesConnector.cs` 201–236): the
    /// principal's folder content. The connector reads the `FOLDERS` and
    /// `ITEMS` map values — the `folder_i` and `item_i` keys are ignored — and
    /// answers the reply's `FID` and `VERSION` nothing, so this carries the
    /// same two lists and no more. A refusal is `Ok(None)`, as the connector's
    /// null is; a transport failure is the `Err` the caller reads the pin's
    /// null-dereference from.
    pub async fn folder_content(
        &self,
        principal: Uuid,
        folder: Uuid,
    ) -> Result<Option<(Vec<InvFolder>, Vec<InvItem>)>, InventoryError> {
        let body = format!("METHOD=GETFOLDERCONTENT&PRINCIPAL={principal}&FOLDER={folder}");
        let reply = self.post_raw(&body).await?;
        if !check_return(&reply) {
            return Ok(None);
        }
        content_rows(&reply).map(Some)
    }

    /// `GetAssetPermissions` (`XInventoryServicesConnector.cs` 669–688): the
    /// bitwise OR of `inventoryCurrentPermissions` over every inventory row the
    /// principal owns that references `asset`. The OR is the service's and not
    /// this client's — `XInventoryService.cs` 802–805 hands the pair straight to
    /// the store, whose three arms compute it three ways: SQLite selects the
    /// column row by row and ORs in the plugin (`SQLiteXInventoryData.cs`
    /// 219–243), MySQL runs the pin's `bit_or` aggregate grouped by `assetID`
    /// and reads the one group (`MySQLXInventoryData.cs` 206–238), and
    /// PostgreSQL the same (`PGSQLXInventoryData.cs` 187–225). The reply carries
    /// one number and this reads it.
    ///
    /// The request is the interpolation the connector writes at 672, term for
    /// term and in its own order: `METHOD=GETASSETPERMISSIONS&PRINCIPAL=` the
    /// principal and `&ASSET=` the asset, with no URL-encoding, because a
    /// uuid's hex and hyphens are url-safe. The handler is
    /// `HandleGetAssetPermissions` (`XInventoryInConnector.cs` 705–720), which
    /// reads both keys with `UUID.TryParse` at 709 and 711 — a value that is not
    /// uuid text is the zero UUID and not a refusal — and answers `RESULT` as
    /// the number's text at 715.
    ///
    /// **No matching row answers 0**, and 0 is this method's answer for every
    /// face the connector cannot read as a number. `SQLiteXInventoryData.cs` 232
    /// initialises `perms` to 0 and ORs into it inside `while (reader.Read())` at
    /// 234–237, so an empty result leaves that 0; the two aggregate arms do the
    /// same (`MySQLXInventoryData.cs` 226–233, `PGSQLXInventoryData.cs`
    /// 213–220); and the interface's own doc says it
    /// (`IInventoryService.cs` 212–213, "The permissions or 0 if no such asset
    /// is found in the user's inventory"). On the wire the connector answers 0
    /// three ways — `RESULT` absent (678's `TryGetValue` false), `RESULT` not a
    /// string (680's `is string`), and `RESULT` a string `int.TryParse` refuses
    /// (682) — and all three are `Ok(0)` here and not an error. The third face
    /// is the handler's own Failure document, `<RESULT>False</RESULT>`, which
    /// `fixtures/inventory/service.json` records twice: the steps "permissions
    /// with no asset" and "permissions with no principal", each a request missing
    /// one of the two keys the handler requires. [`check_return`] is therefore
    /// **not** applied, for the reason the connector's own comment at 674 gives:
    /// "valid values for RESULT are \"false\" (in the case of request failure) or
    /// an int", and [`check_return`] reads a `RESULT` that is not `true` as a
    /// refusal, which would turn a permissions number into a failure.
    ///
    /// A number the connector parses as a negative `int` keeps its bits. The
    /// column is a signed `integer` (`fixtures/db/postgres/schema.sql` 451) and
    /// both callers of the connector cast the answer to a `uint` unchecked —
    /// `(uint)perms` at `Scene.Inventory.cs` 810 and `InventoryAccessModule.cs`
    /// 370 — so the two's-complement image is what the pin's own permission test
    /// compares against `PermissionMask.Transfer | PermissionMask.Copy`. Answering
    /// 0 instead would collide with the no-row face above and read as "no
    /// permissions" where the pin reads every bit set. The parse is `i32` and not
    /// wider, as the connector's `int.TryParse` is — a digit string past int32
    /// refuses there and answers 0 at 687, where a wider parse would carry a number
    /// the pin cannot hold — and it trims by that rule and not `str::trim`'s.
    ///
    /// The reply goes through [`Decode::Throwing`], as [`update_item`]'s and
    /// [`move_items`]' do, and this is the eleventh site: `GetAssetPermissions`
    /// (669–688) catches nothing, `MakeRequest(string)` (705–711) catches nothing,
    /// and `MakePostDicRequest` rethrows what it catches at 844–848. Neither
    /// caller of the connector method catches either —
    /// `Scene.CapsUpdateItemAsset`'s AnimationSet arm (`Scene.Inventory.cs`
    /// 801–818, the call at 806, wired as `ItemUpdatedCall` at `BunchOfCaps.cs`
    /// 156) and `InventoryAccessModule`'s (361–378, the call at 366) both run it
    /// inside the lambda `AnimationSet.Validate` takes, and neither method has a
    /// `try` — so a body the reader cannot parse **under a declared length** is
    /// an `Err` here and not a 0. A reply that names no length never reaches the
    /// reader: `post` answers the empty map at 757, `RESULT` is absent, and this
    /// answers `Ok(0)`, which is the connector's own 687.
    pub async fn get_asset_permissions(
        &self,
        owner: Uuid,
        asset: Uuid,
    ) -> Result<u32, InventoryError> {
        let body = format!("METHOD=GETASSETPERMISSIONS&PRINCIPAL={owner}&ASSET={asset}");
        let reply = self.post_raw_stream(&body).await?;
        // `text_field` takes `Field::Str` and `Field::Uuid` and nothing else, as the
        // connector's `retRes is string res` at 680 does, and the parser hands an element's
        // text over as `Field::Str` whatever it reads (`crates/ferroan-http/src/xml.rs`
        // 700–705), so the captured `<RESULT>63</RESULT>` arrives as text and not a number.
        // The parse is the pin's own and not `str::trim`'s: `ferroan_services::parse_i32`
        // is `Int32.TryParse`, which trims U+0009–U+000D and U+0020 and a trailing NUL,
        // while `trim` strips every Unicode white, so `\u{a0}63` is 0 here as at 687.
        let permissions = text_field(&reply, "RESULT")
            .and_then(ferroan_services::parse_i32)
            .unwrap_or(0);
        Ok(permissions as u32)
    }

    /// `CreateUserInventory` (`XInventoryServicesConnector.cs` 148-153): the
    /// raw query `MakeRequest` posts — `METHOD=CREATEUSERINVENTORY&PRINCIPAL=`
    /// and the principal, with no URL-encoding of a value that is a uuid — then
    /// [`check_return`], the connector's `CheckReturn` (132-146): false on an
    /// empty reply, a `RESULT` cell that is not `true`, and a refusal.
    /// `CreateUser` warns on that face and still succeeds
    /// (`RemoteAdminPlugin.cs` 2612-2615). An `Err` is not that face and is
    /// not folded into it: the helper the post goes through rethrows what a
    /// transport failure or a non-success status raised (835-847),
    /// `CreateUser` does not catch it, and the create therefore takes the
    /// method's fault path with the account already stored — the pin's own
    /// message there is its HTTP client's, which no port can spell
    /// (docs/found/Q694c.md).
    pub async fn create_user_inventory(&self, principal: Uuid) -> Result<bool, InventoryError> {
        let body = format!("METHOD=CREATEUSERINVENTORY&PRINCIPAL={principal}");
        let reply = self.post_raw(&body).await?;
        Ok(check_return(&reply))
    }

    /// `AddFolder` (344–358): the dictionary form `ServerUtils.BuildQueryString`
    /// encodes, so every value rides URL-encoded and an empty one takes no
    /// `=`. The answer is the service's `RESULT`. The buy's move ignores it,
    /// as the pin's `MoveTaskInventoryItems` does (2261).
    pub async fn add_folder(&self, folder: &InvFolder) -> Result<bool, InventoryError> {
        let mut fields = FieldMap::new();
        let mut put = |key: &str, value: String| {
            fields.insert(key.to_owned(), Field::Str(value));
        };
        put("METHOD", "ADDFOLDER".to_owned());
        put("ParentID", folder.parent_id.to_string());
        put("Type", folder.type_code.to_string());
        put("Version", folder.version.to_string());
        put("Name", folder.name.clone());
        put("Owner", folder.owner.to_string());
        put("ID", folder.id.to_string());
        let body = build_query_string(&fields).map_err(|_| InventoryError::Transport)?;
        let reply = self.post_raw(&body).await?;
        Ok(check_return(&reply))
    }

    /// `AddItem` (`XInventoryServicesConnector.cs` 413–445): the twenty-two
    /// fields the pin builds, and `CheckReturn` of the service's `RESULT`. The
    /// connector catches nothing in 413–445 — `MakePostDicRequest`'s `catch` at
    /// 844–848 logs and rethrows at 847 — so a body the reader cannot parse
    /// is [`Decode::Throwing`] here and answers `Err` and not the empty map a
    /// refusal reads as (Q912 FIX 2). The distinction is the whole of it: the
    /// pin's `Scene.AddInventoryItem` (614–672) has no `try` either, so a throw
    /// from 616's add ends the method and the packet behind it, while a `false`
    /// from the same add falls through to the 625–650 fallback folder and a
    /// **second** add at 652. Folding the two is what let a malformed reply
    /// write an item twice where the pin wrote it never.
    pub async fn add_item(&self, item: &InvItem) -> Result<bool, InventoryError> {
        let mut fields = FieldMap::new();
        let mut put = |key: &str, value: String| {
            fields.insert(key.to_owned(), Field::Str(value));
        };
        put("METHOD", "ADDITEM".to_owned());
        put("AssetID", item.asset_id.to_string());
        put("AssetType", item.asset_type.to_string());
        put("Name", item.name.clone());
        put("Owner", item.owner.to_string());
        put("ID", item.id.to_string());
        put("InvType", item.inv_type.to_string());
        put("Folder", item.folder.to_string());
        put("CreatorId", item.creator_id.clone());
        put("CreatorData", item.creator_data.clone());
        put("Description", item.description.clone());
        put("NextPermissions", item.next_permissions.to_string());
        put("CurrentPermissions", item.current_permissions.to_string());
        put("BasePermissions", item.base_permissions.to_string());
        put("EveryOnePermissions", item.everyone_permissions.to_string());
        put("GroupPermissions", item.group_permissions.to_string());
        put("GroupID", item.group_id.to_string());
        put(
            "GroupOwned",
            if item.group_owned { "True" } else { "False" }.to_owned(),
        );
        put("SalePrice", item.sale_price.to_string());
        put("SaleType", item.sale_type.to_string());
        put("Flags", item.flags.to_string());
        put("CreationDate", item.creation_date.to_string());
        put("ExperienceID", item.experience_id.to_string());
        let body = build_query_string(&fields).map_err(|_| InventoryError::Transport)?;
        let reply = self.post_raw_stream(&body).await?;
        Ok(check_return(&reply))
    }

    /// `UpdateItem` (`XInventoryServicesConnector.cs` 448–485): the same
    /// twenty-two fields as `AddItem` under `METHOD=UPDATEITEM`, in the pin's
    /// own order, and the same answer — `CheckReturn` of the service's
    /// `RESULT`. Two differences are the pin's, not this port's. The connector
    /// sets `item.CreatorData ??= string.Empty` before building (450), which
    /// here is already the field's type: `InvItem::creator_data` is a
    /// `String`, and its doc at 86–88 records the pin's default as the empty
    /// string. And the connector caches the item on success (481); this client
    /// holds no item cache, so the region's next read goes to the service.
    ///
    /// Q571h (P2.13f1) adds it for the worn attachment's save:
    /// `AttachmentsModule.UpdateKnownItem` (1028) repoints the item at a new
    /// asset and calls `InventoryAccessModule.UpdateInventoryItemAsset`
    /// (`Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs`
    /// 422–440), whose two service calls the pin discards. The service side of
    /// the verb has been served since Q73; this is the client half.
    ///
    /// A third difference is Q912 FIX 2 and not the pin's: the connector's
    /// `UpdateItem` (448–485) catches nothing, so a body the reader cannot parse
    /// is [`Decode::Throwing`] here and answers `Err`. `Scene.UpdateInventoryItem`
    /// (1016–1166) has no `try` either, so 1141's throw ends the method and the
    /// blocks behind it in the packet are not written, where the empty map read
    /// as `CheckReturn`'s `false` only logged and let the next block run.
    ///
    /// The reply goes through [`Decode::Throwing`], as [`move_items`]' and
    /// [`delete_folders`]' do, because the pin's `UpdateItem` (448–485) catches
    /// nothing and what it reaches rethrows at 847: a body the reader cannot
    /// parse **under a declared length** escapes as an exception. What the escape
    /// costs differs by caller, and each caller knows it. `GesturesModule`'s two
    /// arms (82–110) catch nothing either, and neither does the handler loop that
    /// raises them (`LLClientView.cs` 11514, 11530), so at the pin a thrown
    /// update ends the packet and the blocks behind it go unwalked —
    /// [`crate::gesture_save::perform_gesture`]'s `Err` arm ends the walk the
    /// same way (Q929). A reply that names no length never reaches the reader:
    /// the gate at 838 answers the empty dictionary at 862, [`check_return`] reads
    /// it as the refusal the module discards at 90 and 105, and the walk goes on.
    pub async fn update_item(&self, item: &InvItem) -> Result<bool, InventoryError> {
        let mut fields = FieldMap::new();
        let mut put = |key: &str, value: String| {
            fields.insert(key.to_owned(), Field::Str(value));
        };
        put("METHOD", "UPDATEITEM".to_owned());
        put("AssetID", item.asset_id.to_string());
        put("AssetType", item.asset_type.to_string());
        put("Name", item.name.clone());
        put("Owner", item.owner.to_string());
        put("ID", item.id.to_string());
        put("InvType", item.inv_type.to_string());
        put("Folder", item.folder.to_string());
        put("CreatorId", item.creator_id.clone());
        put("CreatorData", item.creator_data.clone());
        put("Description", item.description.clone());
        put("NextPermissions", item.next_permissions.to_string());
        put("CurrentPermissions", item.current_permissions.to_string());
        put("BasePermissions", item.base_permissions.to_string());
        put("EveryOnePermissions", item.everyone_permissions.to_string());
        put("GroupPermissions", item.group_permissions.to_string());
        put("GroupID", item.group_id.to_string());
        put(
            "GroupOwned",
            if item.group_owned { "True" } else { "False" }.to_owned(),
        );
        put("SalePrice", item.sale_price.to_string());
        put("SaleType", item.sale_type.to_string());
        put("Flags", item.flags.to_string());
        put("CreationDate", item.creation_date.to_string());
        put("ExperienceID", item.experience_id.to_string());
        let body = build_query_string(&fields).map_err(|_| InventoryError::Transport)?;
        let reply = self.post_raw_stream(&body).await?;
        Ok(check_return(&reply))
    }

    /// `DeleteFolders` (`XInventoryServicesConnector.cs` 375–378, which
    /// forwards to the three-argument form at 385–404): the principal and the
    /// folder ids, which `ServerUtils.BuildQueryString` encodes as repeated
    /// `FOLDERS[]=` pairs the way `DeleteItems` encodes `ITEMS`. The pin's own
    /// remarks at 380–384 record that `ONLYIFTRASH` is sent only when it is
    /// false, so an older Robust that does not know the field keeps its
    /// trash-only behaviour; `Scene.RemoveInventoryFolder`
    /// (`Scene.Inventory.cs` 1874) calls the two-argument form, which passes
    /// `true` and so sends no such key, and this client has no parameter for
    /// one. The answer is the service's `RESULT`, which the pin discards.
    ///
    /// The reply goes through [`Decode::Throwing`], as [`move_items`]' does, and
    /// only where the pin reads one at all: `MakePostDicRequest` (791) hands a
    /// body to the stream overload at 841 only when the reply names a nonzero
    /// `Content-Length` (the gate at 838) and answers the empty dictionary at 862
    /// when it does not, so `post` returns before any read and
    /// [`check_return`] reads that as the refusal, which 1874 discards and which
    /// stops nothing. What is left is the connector's own: `MakeRequest`
    /// (697–703) reaches 791, which rethrows what it catches at 844–848, and
    /// neither `DeleteFolders` nor `Scene.RemoveInventoryFolder` (1871–1875)
    /// catches — so a body the reader cannot parse **under a declared length**
    /// escapes the packet handler and the ids behind it in the list are never
    /// attempted (Q855). A reply that names no length never reaches the reader
    /// and cannot throw, which is the framing Q855's review posted this leg at.
    pub async fn delete_folders(
        &self,
        principal: Uuid,
        ids: &[Uuid],
    ) -> Result<bool, InventoryError> {
        let mut fields = FieldMap::new();
        fields.insert("METHOD".to_owned(), Field::Str("DELETEFOLDERS".to_owned()));
        fields.insert("PRINCIPAL".to_owned(), Field::Str(principal.to_string()));
        fields.insert(
            "FOLDERS".to_owned(),
            Field::List(ids.iter().map(Uuid::to_string).collect()),
        );
        let body = build_query_string(&fields).map_err(|_| InventoryError::Transport)?;
        let reply = self.post_raw_stream(&body).await?;
        Ok(check_return(&reply))
    }

    /// `DeleteItems` (`XInventoryServicesConnector.cs` 516–534): the ids are
    /// a list, which `ServerUtils.BuildQueryString` encodes as repeated
    /// `ITEMS[]=` pairs. The answer is the service's `RESULT`; the pin's rez
    /// ignores it, and its only caller here logs a refusal.
    pub async fn delete_items(
        &self,
        principal: Uuid,
        ids: &[Uuid],
    ) -> Result<bool, InventoryError> {
        let mut fields = FieldMap::new();
        fields.insert("METHOD".to_owned(), Field::Str("DELETEITEMS".to_owned()));
        fields.insert("PRINCIPAL".to_owned(), Field::Str(principal.to_string()));
        fields.insert(
            "ITEMS".to_owned(),
            Field::List(ids.iter().map(Uuid::to_string).collect()),
        );
        let body = build_query_string(&fields).map_err(|_| InventoryError::Transport)?;
        let reply = self.post_raw(&body).await?;
        Ok(check_return(&reply))
    }

    /// `MoveItems` (`XInventoryServicesConnector.cs` 487–514): the principal
    /// and two parallel lists, `IDLIST` and `DESTLIST`, which
    /// `ServerUtils.BuildQueryString` encodes as repeated `KEY[]=` pairs the
    /// way `DeleteItems` encodes `ITEMS`. The pin pairs them by slot inside
    /// its own loop and the service re-pairs them the same way
    /// (`inventory/http.rs` `move_items`); one pair per call is what the
    /// module's own arms make (370, 324). `Scene.MoveInventoryItem`
    /// (`Scene.Inventory.cs` 1691) hands the viewer's whole list to one call
    /// and the connector sends it as one request with one `KEY[]=` pair per
    /// block, so the lists hold as many pairs as the packet carried (Q854):
    /// the template gives `MoveInventoryItem.InventoryData` a one-byte block
    /// count, so at most 255. The answer is the service's `RESULT`, which the
    /// pin discards except for the warning at 1692.
    ///
    /// The reply goes through [`Decode::Throwing`], because this is the first
    /// call whose pin site catches nothing ([`Decode`] lists the eleven): a body
    /// the reader cannot parse throws inside the connector and reaches
    /// `Scene.MoveInventoryItem`, so 1691 exits and the read-backs at 1694
    /// never run. An empty map would read as `RESULT False` through
    /// [`check_return`] and take the refusal road instead, sending both rows
    /// for a move that never landed (Q854's independent review).
    pub async fn move_items(
        &self,
        principal: Uuid,
        moves: &[(Uuid, Uuid)],
    ) -> Result<bool, InventoryError> {
        let mut fields = FieldMap::new();
        fields.insert("METHOD".to_owned(), Field::Str("MOVEITEMS".to_owned()));
        fields.insert("PRINCIPAL".to_owned(), Field::Str(principal.to_string()));
        fields.insert(
            "IDLIST".to_owned(),
            Field::List(moves.iter().map(|(id, _)| id.to_string()).collect()),
        );
        fields.insert(
            "DESTLIST".to_owned(),
            Field::List(moves.iter().map(|(_, folder)| folder.to_string()).collect()),
        );
        let body = build_query_string(&fields).map_err(|_| InventoryError::Transport)?;
        let reply = self.post_raw_stream(&body).await?;
        Ok(check_return(&reply))
    }

    /// `MoveFolder` (`XInventoryServicesConnector.cs` 368–373): the parent the
    /// folder moves under, the folder's id, and the principal as its owner.
    /// The pin writes this one by string interpolation rather than the
    /// dictionary form, which for a uuid's hex and hyphens encodes to the same
    /// bytes; the answer is the service's `RESULT`, which the pin discards
    /// apart from the two log lines its caller spends it on.
    ///
    /// The reply goes through [`Decode::Throwing`], as [`update_folder`]'s and
    /// [`move_items`]' do: the pin's site (370–371) catches nothing,
    /// `MakePostDicRequest` tests the length at 838, hands the stream to the
    /// throwing overload at 841, catches at 844, logs at 846 and rethrows at
    /// 847 — and `Scene.PacketHandlers.HandleMoveInventoryFolder`
    /// (`Scene.PacketHandlers.cs` 681–696) has no `try` of its own, so a body
    /// the reader cannot parse escapes the per-block raise loop
    /// (`LLClientView.cs` 10404–10408) and the blocks behind it are neither read
    /// nor moved (Q911 finding 4). An `Ok(false)` is the other answer and the
    /// walk carries on past it: 687's `if` spends a false on 688's `LogWarning`
    /// and a true on 690's debug, and neither stops the loop — which is the
    /// pin's behaviour this keeps, and the reason the two answers have to stay
    /// two.
    pub async fn move_folder(&self, folder: &InvFolder) -> Result<bool, InventoryError> {
        let mut fields = FieldMap::new();
        let mut put = |key: &str, value: String| {
            fields.insert(key.to_owned(), Field::Str(value));
        };
        put("METHOD", "MOVEFOLDER".to_owned());
        put("ParentID", folder.parent_id.to_string());
        put("ID", folder.id.to_string());
        put("PRINCIPAL", folder.owner.to_string());
        let body = build_query_string(&fields).map_err(|_| InventoryError::Transport)?;
        let reply = self.post_raw_stream(&body).await?;
        Ok(check_return(&reply))
    }

    /// `UpdateFolder` (`XInventoryServicesConnector.cs` 360–366): the query
    /// the connector writes by string interpolation, in the pin's own order
    /// and encoding — `METHOD`, `ParentID`, `Type`, `Version`, `Name`,
    /// `Owner`, `ID`, with `Name` alone through [`url_encode`], which is
    /// `HttpUtility.UrlEncode` byte for byte. A uuid's hex and hyphens and an
    /// integer's digits are all url-safe, so the six terms that are not
    /// `Name` build to the same bytes the dictionary form would, and this
    /// body is built by interpolation anyway because one term differs: an
    /// empty `Name` still writes `Name=` at the pin, while
    /// [`build_query_string`] writes a bare key with no `=` and no value for
    /// an empty term (Q911).
    ///
    /// The reply goes through [`Decode::Throwing`], as [`move_items`]' and
    /// [`delete_folders`]' do: the pin's site (362) catches nothing,
    /// `MakePostDicRequest` rethrows what it catches at 844–848, and
    /// `Scene.PacketHandlers.HandleUpdateInventoryFolder`
    /// (`Scene.PacketHandlers.cs` 666–678) has no `try` of its own, so a
    /// body the reader cannot parse escapes the per-raise walk and the raises
    /// behind it are never attempted. The caller builds the row this sends —
    /// `GetFolder` at 666, then `Name`, `Type` and `ParentID` written at
    /// 669–671 — and spends the answer on the `LogError` at 674–676.
    pub async fn update_folder(&self, folder: &InvFolder) -> Result<bool, InventoryError> {
        let body = format!(
            "METHOD=UPDATEFOLDER&ParentID={}&Type={}&Version={}&Name={}&Owner={}&ID={}",
            folder.parent_id,
            folder.type_code,
            folder.version,
            url_encode(&folder.name),
            folder.owner,
            folder.id
        );
        let reply = self.post_raw_stream(&body).await?;
        Ok(check_return(&reply))
    }

    /// `PurgeFolder` (`XInventoryServicesConnector.cs` 406–411): the query is
    /// the interpolation `METHOD=PURGEFOLDER&ID=` over the folder's id and
    /// nothing else — no principal, no owner, no encoding, because a uuid's
    /// hex and hyphens are url-safe. The pin's caller is
    /// `PurgeFolderAsync` (`Scene.PacketHandlers.cs` 720–735), which the
    /// purge handler's `FireAndForget` (709–712) runs on the thread pool
    /// inside its own `try`: a body the reader cannot parse throws inside
    /// `MakePostDicRequest`, which rethrows at 844–848, and the `catch` at
    /// 731–734 logs the exception line — so this decodes strictly
    /// ([`Decode::Throwing`]) and an `Err` here is that line, while `Ok(false)`
    /// is the `LogWarning` at 729 and `Ok(true)` the debug at 727.
    pub async fn purge_folder(&self, folder: &InvFolder) -> Result<bool, InventoryError> {
        let body = format!("METHOD=PURGEFOLDER&ID={}", folder.id);
        let reply = self.post_raw_stream(&body).await?;
        Ok(check_return(&reply))
    }

    /// The calls whose pin site catches the reader's throw and then answers what
    /// a refusal answers, so the reply is decoded as the pin's
    /// `ParseXmlResponse(string)` decodes it: a body the reader cannot parse
    /// answers the empty map and [`check_return`] reads it as a refusal. See
    /// [`Decode`] for which sites that matches and which do not.
    async fn post_raw(&self, body: &str) -> Result<FieldMap, InventoryError> {
        self.post(body, Decode::Swallowing).await
    }

    /// The calls that keep a body the reader cannot parse as a failure and not as
    /// a refusal: [`folders_content`] (Q907), [`move_items`] and
    /// [`delete_folders`] (Q854, Q855), [`update_folder`] and [`purge_folder`]
    /// (Q911), [`move_folder`] (Q911, on the reading finding 4 made: the port
    /// gave it the decoder beside it, and one malformed reply moved every folder
    /// in the packet), and [`folder_for_type`], [`root_folder`],
    /// [`add_item`], [`update_item`] (Q912 FIX 2) and
    /// [`get_asset_permissions`] (Q931). All but the first name a connector
    /// method with no `try` in it, reached from a scene method with no `try` in
    /// it either, so the throw the pin lets escape ends the packet rather than
    /// reading as one block's refusal. Q912 FIX 2 added its four.
    /// [`folders_content`] is caught at 320-323 and its all-null array is what
    /// both its callers read an `Err` as, so the refusal the empty map would
    /// give is not the pin's answer. [`move_folder`] is the same shape and was
    /// reached the same way: `MoveFolder` (368–373) catches nothing,
    /// `HandleMoveInventoryFolder` (`Scene.PacketHandlers.cs` 681–696) catches
    /// nothing over it, and the raise loop at `LLClientView.cs` 10404–10408
    /// carries no `try` either. [`get_asset_permissions`] is the same shape over
    /// a read rather than a write: `GetAssetPermissions` (669–688) catches
    /// nothing, and neither do the two AnimationSet arms that call it.
    async fn post_raw_stream(&self, body: &str) -> Result<FieldMap, InventoryError> {
        self.post(body, Decode::Throwing).await
    }

    async fn post(&self, body: &str, decode: Decode) -> Result<FieldMap, InventoryError> {
        let response = self
            .http
            .post(&self.endpoint)
            .timeout(Duration::from_secs(30))
            .header(
                reqwest::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .body(body.to_owned())
            .send()
            .await
            .map_err(|_| InventoryError::Transport)?;
        if !response.status().is_success() {
            return Err(InventoryError::Transport);
        }
        // `MakePostDicRequest` (791) reads a reply only when it names a nonzero
        // length: `if ((responseMessage.Content.Headers.ContentLength is long
        // contentLength) && contentLength != 0)` at 838, and the empty
        // dictionary `respDic ?? new Dictionary<string, object>()` answers at
        // 862 when the header is absent. A reply that names no length is
        // therefore never handed to either `ParseXmlResponse` overload, so it
        // cannot raise: a chunked move reply is `CheckReturn`'s false — a
        // refusal — and `Scene.MoveInventoryItem` goes on to its read-backs at
        // 1694 whatever the false said. Ferroan read every body whatever the
        // framing and put it through the decode the call site picked, so the one
        // body Q854's independent review posted both ways answered the pin's
        // exception fixed-length and its refusal chunked, and Ferroan's move
        // answered the exception both ways.
        //
        // The check sits in `MakePostDicRequest` and not in `MoveItems`, so it
        // belongs to every call the connector makes and this applies it to both
        // decodes rather than to the move alone. On the read-back the two roads
        // meet — `GetItem`'s catch at 550-555 folds an exception into the same
        // null an empty map reads as — which
        // `fixtures/inventory-move-reply`'s `getitem-truncated-chunked` records
        // beside `move-truncated-chunked`'s refusal.
        //
        // The pin reads the same header in a second requester and not only this
        // one: `SynchronousRestFormsRequester.MakeRequest` reads a body only
        // when its `Content-Length` is non-zero (`WebUtil.cs` 1280-1284, and
        // 1369, 1519 and 1613 carry the check through the other helpers), which
        // [docs/found/Q725.md](../../../docs/found/Q725.md) records against the
        // estate's own posts. Ferroan carries it in both places and the two are
        // not each other's caller: `post_form_with_client_text` in
        // `crates/ferroan-http/src/client.rs` answers the empty string for a
        // reply that declares no length, and this answers the empty map for the
        // same reply.
        //
        // Nothing is read here, so there is nothing to bound: the reply the
        // connector would discard is the reply that never reaches
        // [`read_limited`], and a service that streams an unbounded body at a
        // connection that names no length costs Ferroan one header and no
        // allocation.
        match response.content_length() {
            Some(0) | None => return Ok(FieldMap::new()),
            Some(_) => {}
        }
        let bytes = read_limited(response).await?;
        let text = std::str::from_utf8(&bytes).map_err(|_| InventoryError::Reply)?;
        let reply = match decode {
            Decode::Swallowing => parse_xml_response(text),
            Decode::Throwing => parse_xml_response_stream(text),
        };
        reply.map_err(|_| InventoryError::Reply)
    }
}

/// Which of `ServerUtils`'s two `ParseXmlResponse` overloads a connector
/// reply goes through (`ServerUtils.cs` 509-526 and 537-545).
///
/// `XInventoryServicesConnector.MakePostDicRequest` (791) reads a reply through
/// the stream overload at 841 whenever the reply names a nonzero `Content-Length`
/// — the gate at 838 — and answers the empty dictionary at 862 when it names
/// none, so a body that names no length is never handed to either reader and
/// cannot throw; `post` returns before any read and [`check_return`]
/// reads the empty map as a refusal. What the gate lets through, the stream
/// overload has no `catch` for, so a body the reader cannot parse throws and 847
/// rethrows it. What that throw costs is a fact about the calling method and not
/// about the bytes: `MoveItems`
/// (487-514) catches nothing, so it reaches `Scene.MoveInventoryItem` and 1691
/// exits before the read-backs at 1694; `GetItem` (536-561) catches at
/// 550-555 and answers null, which is the same nothing its caller sends for a
/// missing block.
///
/// `MoveItems` and `GetItem` are the two sites a fixture measures —
/// `fixtures/inventory-move-reply` — and only the first asks for
/// [`Decode::Throwing`]. Q855 read `DeleteFolders` (375–378 over 385–404) over
/// the same road without a fixture: the connector form reaches `MakeRequest`
/// (697–703) and so the same `MakePostDicRequest`, and `Scene.RemoveInventoryFolder`
/// (1871–1875) catches nothing, so the throw escapes as it does for the move.
/// That one asks for [`Decode::Throwing`] on the reading, and so does
/// `UpdateItem` (448–485) as of Q929: the connector form reaches
/// `MakePostDicRequest`, `UpdateItem` catches nothing, and neither do
/// `GesturesModule`'s two arms (82–110) or the handler loop that raises them
/// (`LLClientView.cs` 11512–11517, 11528–11532), so a thrown update ends the
/// packet and the blocks behind it go unwalked. `DeleteItems`
/// (516–534) is the same shape and its scene caller (1862) catches nothing
/// either, but it keeps the empty map: three shipped Ferroan doors reach it and
/// all three log and carry on for either answer, so what a switch would move is
/// their log line and nothing else, which belongs with those doors and not with
/// the removals.
///
/// Q912 FIX 2 read the remaining four and all four now ask for
/// [`Decode::Throwing`], each because the connector method catches nothing and
/// the scene method that calls it catches nothing either: `GetRootFolder`
/// (180–188) at `Scene.AddInventoryItem`'s 639, `GetFolderForType` (190–199) at
/// 628–629, `AddItem` (413–445) at 616 and 652, and `UpdateItem` (448–485) at
/// `Scene.UpdateInventoryItem`'s (1016–1166) 1141.
///
/// Q911 finding 4 read the ninth. `MoveFolder` (368–373) catches nothing at its
/// own site, `HandleMoveInventoryFolder` (`Scene.PacketHandlers.cs` 681–696)
/// catches nothing over it, and the raise loop at `LLClientView.cs`
/// 10404–10408 carries no `try` either, so the throw escapes the walk and the
/// blocks behind it are neither read nor moved. `move_folder` read its reply
/// through the swallowing decoder and answered the empty map as 688's refusal —
/// which the walk carries on past — so one malformed reply moved every folder in
/// the packet instead of stopping at the one before it. A service that answers
/// `false` is still 688's warning and the walk still carries on: the two answers
/// are two because the pin's are, and the fold this removes is the one that made
/// an undecodable document look like the second.
///
/// [`GetMultipleFoldersContent`] (239–326) joins the throwing side as of Q907 and
/// is the one site here the connector *does* catch. It reaches the connector
/// through `MakeRequest(string)` (705–708), so a refused body throws out of 847,
/// is caught at 320–323, and 325 returns the all-null array 241 built — one null
/// slot per folder the reply named nothing about, which is that array's answer
/// and not a refusal. A swallowing read answered `{}` instead, which
/// [`check_return`] reads as the `CheckReturn` false at 248–249: a refusal the pin
/// never saw, because its request had been answered and only its reply was
/// unreadable. The stock service writes such a reply on its own —
/// `ServerUtils.BuildXmlResponse` emits a control character in an item's name as
/// `&#x1;`, and the reader refuses a character reference to one — so the cost was
/// a whole offer lost while the sending region had already been answered `TRUE`.
///
/// Q931 read the eleventh, and it is a read rather than a write.
/// `XInventoryServicesConnector.GetAssetPermissions` (669–688) catches nothing,
/// `MakeRequest(string)` (705–711) catches nothing and `MakePostDicRequest`
/// rethrows at 847, and neither AnimationSet arm that calls it catches anything:
/// `Scene.CapsUpdateItemAsset` (743–860, wired as `ItemUpdatedCall` at
/// `BunchOfCaps.cs` 156) runs the call at 806 inside the lambda
/// `AnimationSet.Validate` takes at 804 with no `try` over the method, and
/// `InventoryAccessModule.CapsUpdateInventoryItemAsset` does the same at 366. So
/// an undecodable body under a declared length is an `Err` and not a 0. What the
/// two answers cost differs from the writes above and is worth stating: 0 is this
/// verb's *no matching row* answer (`SQLiteXInventoryData.cs` 232) as well as its
/// unreadable-`RESULT` answer (687), so folding a throw into 0 would tell the
/// caller an asset it holds is an asset it holds no permissions on — and both
/// callers compare that against `PermissionMask.Transfer | PermissionMask.Copy`
/// and refuse the upload (`Scene.Inventory.cs` 808–809,
/// `InventoryAccessModule.cs` 368–369).
///
/// The distinction those four carry is not a log line. `AddItem` answering
/// `false` falls through to 625's fallback folder and a **second** add at 652, so
/// folding a throw into the `false` wrote an item twice where the pin wrote it
/// never. `UpdateItem` answering `false` only logged at 1141 and let the packet's
/// next block run, where the pin's throw ended the method there and left the
/// blocks behind it unwritten.
///
/// `GetFolder` (630–648) is the other site these three handlers reach and it
/// joins `GetItem` on the string overload: it catches at 641–645 and answers
/// null, the same nothing its caller sends for a folder nobody holds. That is
/// also why [`Decode::Throwing`]'s calls do not make the parent read at 680 throw
/// — a failing parent read is the pin's `parent is not null` false at 684, and
/// the alert simply has no " under " clause.
#[derive(Clone, Copy)]
enum Decode {
    /// `ParseXmlResponse(string)` (509-526): an undecodable document is an
    /// empty map, logged and not raised.
    Swallowing,
    /// `ParseXmlResponse(Stream)` (537-545): an undecodable document is an
    /// error, because nothing between here and the caller catches it.
    Throwing,
}

async fn read_limited(mut response: reqwest::Response) -> Result<Vec<u8>, InventoryError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| InventoryError::Reply)? {
        let next = bytes.len().saturating_add(chunk.len());
        if next > MAX_REPLY {
            ferroan_diag::refuse(
                INVENTORY_REPLY,
                Kind::Hard,
                MAX_REPLY as u64,
                next as u64,
                "inventory",
            );
            return Err(InventoryError::Reply);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub(crate) fn check_return(reply: &FieldMap) -> bool {
    if reply.is_empty() {
        return false;
    }
    match reply.get("RESULT") {
        Some(Field::Str(text)) => matches!(text.to_ascii_lowercase().as_str(), "true"),
        Some(_) => true,
        None => true,
    }
}

fn collection_at(reply: &FieldMap, id: &Uuid) -> Option<Collection> {
    let Field::Map(folder) = reply.get(&format!("F_{id}"))? else {
        return None;
    };
    let folder_id = uuid_field(folder, "FID")?;
    let owner_id = uuid_field(folder, "OWNER")?;
    let version = match folder.get("VERSION") {
        Some(Field::Str(text)) => text.trim().parse().unwrap_or(-1),
        _ => -1,
    };
    let mut folders = Vec::new();
    if let Some(Field::Map(children)) = folder.get("FOLDERS") {
        for value in children.values() {
            if let Field::Map(child) = value {
                folders.push(build_folder(child));
            }
        }
    }
    let mut items = Vec::new();
    if let Some(Field::Map(children)) = folder.get("ITEMS") {
        for value in children.values() {
            if let Field::Map(child) = value {
                items.push(build_item(child));
            }
        }
    }
    Some(Collection {
        folder_id,
        owner_id,
        version,
        folders,
        items,
    })
}

/// One `GETFOLDERCONTENT` reply's rows: the `FOLDERS` and `ITEMS` children in
/// the reply's own order, under the shared cap (`inventory.content-rows`).
/// The pin's connector reads every row the service answers; Ferroan refuses a
/// reply past the cap before the rows grow — the same shape as the reply's
/// byte ceiling, which refuses a larger document (`inventory.reply`) — so no
/// partial folder rides a buy's update and the readout names the count that
/// broke the rule. The buyer's root folder gains one folder per contents buy
/// and never loses one, so without the cap the read and the descendents
/// fan-out it produces grow across the region's life.
fn content_rows(reply: &FieldMap) -> Result<(Vec<InvFolder>, Vec<InvItem>), InventoryError> {
    let folder_count = child_count(reply.get("FOLDERS"));
    let item_count = child_count(reply.get("ITEMS"));
    let total = folder_count.saturating_add(item_count);
    if total > MAX_CONTENT_ROWS {
        ferroan_diag::refuse(
            INVENTORY_CONTENT_ROWS,
            Kind::Hard,
            MAX_CONTENT_ROWS as u64,
            total as u64,
            "inventory",
        );
        return Err(InventoryError::Reply);
    }
    let mut folders = Vec::with_capacity(folder_count);
    if let Some(Field::Map(children)) = reply.get("FOLDERS") {
        for value in children.values() {
            if let Field::Map(child) = value {
                folders.push(build_folder(child));
            }
        }
    }
    let mut items = Vec::with_capacity(item_count);
    if let Some(Field::Map(children)) = reply.get("ITEMS") {
        for value in children.values() {
            if let Field::Map(child) = value {
                items.push(build_item(child));
            }
        }
    }
    Ok((folders, items))
}

/// One reply collection's row count: the children that are maps, the only
/// values the collectors take.
fn child_count(value: Option<&Field>) -> usize {
    match value {
        Some(Field::Map(children)) => children
            .values()
            .filter(|value| matches!(value, Field::Map(_)))
            .count(),
        _ => 0,
    }
}

fn build_folder(data: &FieldMap) -> InvFolder {
    InvFolder {
        parent_id: uuid_field(data, "ParentID").unwrap_or(Uuid::nil()),
        type_code: i32::from(int_field(data, "Type").unwrap_or(0) as i16),
        version: i32::from(int_field(data, "Version").unwrap_or(0) as u16),
        name: text_field(data, "Name").unwrap_or_default().to_owned(),
        owner: uuid_field(data, "Owner").unwrap_or(Uuid::nil()),
        id: uuid_field(data, "ID").unwrap_or(Uuid::nil()),
    }
}

fn build_item(data: &FieldMap) -> InvItem {
    InvItem {
        asset_id: uuid_field(data, "AssetID").unwrap_or(Uuid::nil()),
        asset_type: int_field(data, "AssetType").unwrap_or(0),
        name: text_field(data, "Name").unwrap_or_default().to_owned(),
        owner: uuid_field(data, "Owner").unwrap_or(Uuid::nil()),
        id: uuid_field(data, "ID").unwrap_or(Uuid::nil()),
        inv_type: int_field(data, "InvType").unwrap_or(0),
        folder: uuid_field(data, "Folder").unwrap_or(Uuid::nil()),
        creator_id: text_field(data, "CreatorId").unwrap_or_default().to_owned(),
        creator_data: text_field(data, "CreatorData")
            .unwrap_or_default()
            .to_owned(),
        next_permissions: uint_field(data, "NextPermissions"),
        current_permissions: uint_field(data, "CurrentPermissions"),
        base_permissions: uint_field(data, "BasePermissions"),
        everyone_permissions: uint_field(data, "EveryOnePermissions"),
        group_permissions: uint_field(data, "GroupPermissions"),
        group_id: uuid_field(data, "GroupID").unwrap_or(Uuid::nil()),
        group_owned: matches!(text_field(data, "GroupOwned"), Some(text) if text.eq_ignore_ascii_case("true")),
        sale_price: int_field(data, "SalePrice").unwrap_or(0),
        sale_type: int_field(data, "SaleType").unwrap_or(0),
        flags: uint_field(data, "Flags"),
        creation_date: int_field(data, "CreationDate").unwrap_or(0),
        experience_id: uuid_field(data, "ExperienceID").unwrap_or(Uuid::nil()),
        description: text_field(data, "Description")
            .unwrap_or_default()
            .to_owned(),
    }
}

fn text_field<'a>(map: &'a FieldMap, key: &str) -> Option<&'a str> {
    match map.get(key) {
        Some(Field::Str(text) | Field::Uuid(text)) => Some(text),
        _ => None,
    }
}

fn uuid_field(map: &FieldMap, key: &str) -> Option<Uuid> {
    text_field(map, key).and_then(|text| Uuid::parse_str(text.trim()).ok())
}

fn int_field(map: &FieldMap, key: &str) -> Option<i32> {
    text_field(map, key).and_then(|text| text.trim().parse().ok())
}

fn uint_field(map: &FieldMap, key: &str) -> u32 {
    text_field(map, key)
        .and_then(|text| text.trim().parse::<u64>().ok())
        .map(|value| value as u32)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The refusal counter is process-global, so the row-cap test takes this
    /// lock the way the buy bound's test does.
    fn refuse_count(snapshot: &str, limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
        snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    #[test]
    fn check_return_matches_the_connector() {
        let mut empty = FieldMap::new();
        assert!(!check_return(&empty));
        empty.insert("VERSION".into(), Field::Str("1".into()));
        assert!(check_return(&empty));
        empty.insert("RESULT".into(), Field::Str("true".into()));
        assert!(check_return(&empty));
        empty.insert("RESULT".into(), Field::Str("no".into()));
        assert!(!check_return(&empty));
        empty.insert("RESULT".into(), Field::Int(0));
        assert!(check_return(&empty));
    }

    #[test]
    fn folder_content_is_looked_up_by_the_requested_id() {
        let id = Uuid::parse_str("00000000-0000-4000-8000-000000000010").unwrap();
        let xml = format!(
            r#"<?xml version="1.0"?><ServerResponse>
            <RESULT>True</RESULT>
            <F_{id} type="List">
              <FID>{id}</FID>
              <OWNER>00000000-0000-4000-8000-000000000001</OWNER>
              <VERSION>3</VERSION>
              <FOLDERS type="List">
                <folder_0 type="List">
                  <ParentID>{id}</ParentID>
                  <Type>0</Type>
                  <Version>1</Version>
                  <Name>Textures</Name>
                  <Owner>00000000-0000-4000-8000-000000000001</Owner>
                  <ID>00000000-0000-4000-8000-000000000011</ID>
                </folder_0>
              </FOLDERS>
              <ITEMS type="List" />
            </F_{id}>
            </ServerResponse>"#
        );
        let reply = parse_xml_response(&xml).unwrap();
        let collection = collection_at(&reply, &id).unwrap();
        assert_eq!(collection.version, 3);
        assert_eq!(collection.folders.len(), 1);
        assert_eq!(collection.folders[0].name, "Textures");
        assert!(collection.items.is_empty());
    }

    /// The folder-content read's row cap (`inventory.content-rows`): the
    /// folders and the items count together, a reply at the cap collects
    /// whole, and a reply past it — from one list or across the two — is
    /// refused before the rows grow, the same shape as the byte ceiling's
    /// refusal. The readout carries the count that broke the rule: LIMITS.md
    /// promises "the row count the reply carried", so the test reads the
    /// refusal counter and the rendered line, and the mixed reply's observed
    /// — a total neither list carries alone — tells the sum apart from
    /// either count.
    #[test]
    fn the_folder_content_read_refuses_past_its_row_cap() {
        static CONTENT_ROWS_METRICS: Mutex<()> = Mutex::new(());
        let _guard = CONTENT_ROWS_METRICS
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let cell = || Field::Map(FieldMap::new());
        let count = || refuse_count(&ferroan_diag::metrics(), INVENTORY_CONTENT_ROWS);

        let mut at = FieldMap::new();
        let mut folders = FieldMap::new();
        for index in 0..MAX_CONTENT_ROWS / 2 {
            folders.insert(format!("folder_{index}"), cell());
        }
        let mut items = FieldMap::new();
        for index in 0..MAX_CONTENT_ROWS / 2 {
            items.insert(format!("item_{index}"), cell());
        }
        at.insert("FOLDERS".into(), Field::Map(folders));
        at.insert("ITEMS".into(), Field::Map(items));
        let before = count();
        let (built, collected) = content_rows(&at).expect("the cap collects whole");
        assert_eq!(built.len(), MAX_CONTENT_ROWS / 2, "the folders collect");
        assert_eq!(collected.len(), MAX_CONTENT_ROWS / 2, "the items collect");
        assert_eq!(
            count(),
            before,
            "a reply at the cap collects without a report"
        );

        // The mixed reply leads the refusals: the ring holds the first hit
        // for an id in the minute, so the rendered line is this reply's — and
        // its observed, 5,000 folders and 5,002 items counting 10,002
        // together, is a value neither list carries alone, so a readout that
        // took one list's count instead of the sum reddens here.
        let mut mixed = FieldMap::new();
        let mut folders = FieldMap::new();
        for index in 0..MAX_CONTENT_ROWS / 2 {
            folders.insert(format!("folder_{index}"), cell());
        }
        mixed.insert("FOLDERS".into(), Field::Map(folders));
        let mut items = FieldMap::new();
        for index in 0..MAX_CONTENT_ROWS / 2 + 2 {
            items.insert(format!("item_{index}"), cell());
        }
        mixed.insert("ITEMS".into(), Field::Map(items));
        assert!(
            matches!(content_rows(&mixed), Err(InventoryError::Reply)),
            "the mixed reply past the cap is refused"
        );
        assert_eq!(count(), before + 1, "the refusal reports");
        let report = ferroan_diag::render();
        assert!(
            report.contains(
                "limit inventory.content-rows hard refuse configured=10000 observed=10002 route=inventory"
            ),
            "{report}"
        );

        let mut over = FieldMap::new();
        let mut folders = FieldMap::new();
        for index in 0..=MAX_CONTENT_ROWS {
            folders.insert(format!("folder_{index}"), cell());
        }
        over.insert("FOLDERS".into(), Field::Map(folders));
        assert!(
            matches!(content_rows(&over), Err(InventoryError::Reply)),
            "one list past the cap is refused"
        );
        assert_eq!(count(), before + 2, "the single list reports");

        let mut split = FieldMap::new();
        let mut folders = FieldMap::new();
        for index in 0..MAX_CONTENT_ROWS - 1 {
            folders.insert(format!("folder_{index}"), cell());
        }
        split.insert("FOLDERS".into(), Field::Map(folders));
        let mut items = FieldMap::new();
        items.insert("item_0".to_owned(), cell());
        items.insert("item_1".to_owned(), cell());
        split.insert("ITEMS".into(), Field::Map(items));
        assert!(
            matches!(content_rows(&split), Err(InventoryError::Reply)),
            "the two lists count together"
        );
        assert_eq!(count(), before + 3, "each refusal reports");
    }

    /// The recording `query-build-sweep.json` is: one `BuildQueryString` call over
    /// a value carrying every character U+0000..U+007F, whose `built` is
    /// `System.Web.HttpUtility.UrlEncode`'s whole answer for that value. The pin
    /// encodes each term of the query with it (`ServerUtils.cs` 367, 374 and
    /// 393–395 and the scalar arm below them, at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), and `cargo xtask http` wrote
    /// the row from that C#. `crates/ferroan-http`'s
    /// `every_http_fixture_matches_serverutils` already re-drives the row through
    /// the port; what no test re-drives is the one term
    /// `XInventoryServicesConnector.UpdateFolder` (360–366) encodes at 363 and the
    /// five it leaves bare, which is what the two tests below do.
    const ENCODE_SWEEP: &str = include_str!("../../../fixtures/http/query-build-sweep.json");

    /// The non-ASCII character the sweep does not reach, in a row of its own:
    /// `query-unicode.json` parses `n=%C3%A9` and rebuilds it as `n=%c3%a9`, so
    /// its value is one character and its answer is the whole term.
    const UNICODE_ROW: &str = include_str!("../../../fixtures/http/query-unicode.json");

    /// The two-character row that pins the second of the two: `query-bmp-raw.json`
    /// answers `éü` with `%c3%a9%c3%bc`, which reads as the first row's `é` and
    /// then `ü` only once the first is known.
    const BMP_RAW_ROW: &str = include_str!("../../../fixtures/http/query-bmp-raw.json");

    /// The row that says which verb the pin's body is: `BuildQueryString` answers
    /// an empty term with a bare key, where the pin's interpolation writes `Name=`.
    const EMPTY_VALUE_ROW: &str =
        include_str!("../../../fixtures/http/query-build-empty-value.json");

    /// The other .NET encoder, recorded beside this one: `fixtures/webutil-encoding`
    /// is `System.Net.WebUtility`'s answers on the same runtime, and the two
    /// differ in the hex case ([docs/found/Q33f.md](../../../../docs/found/Q33f.md)).
    const WEBCUTIL_ROW: &str = include_str!("../../../fixtures/webutil-encoding/encoding.json");

    /// One answer per character of an ASCII value, read out of one recorded row.
    ///
    /// The scan reads the recording's own shape and assumes nothing of the encoder
    /// beyond it: `%` and two hex digits is one escaped byte, and any other single
    /// byte is itself. It is checked against the row rather than trusted — every
    /// character of the value is consumed, every byte of that value's `built` is
    /// consumed with it, a one-byte answer is either that character or `+` for a
    /// space, and a three-byte answer starts with `%` and carries two hex digits —
    /// so a misreading runs out on one side or the other and reddens here instead
    /// of composing a wrong expectation in the tests below.
    fn scanned_row(value: &str, built: &str) -> Vec<(char, String)> {
        let mut answers = Vec::new();
        let mut rest = built;
        // A `for` and not `while let Some(..) = source.next()`, which clippy is
        // right about — and the assertion that shape carried after the loop,
        // `source.next().is_none()`, is dropped rather than translated, because it
        // could not fire in either dress: a loop that consumes an iterator to
        // exhaustion leaves nothing behind to ask, so it read as a check on the
        // value being fully scanned while witnessing nothing at all. The property
        // it meant to state has a real witness one caller up, where the answers
        // land in a `BTreeMap` keyed by the character: there a scan that answered
        // two characters into one entry collapses them and
        // `answers.len() == value.chars().count()` reddens, which a `Vec` inside
        // this function cannot show because one push per character makes the
        // length structural. What can still move here is the other side, `rest`,
        // and it is asserted below.
        for character in value.chars() {
            let hex = rest.len() >= 3
                && rest.as_bytes()[1].is_ascii_hexdigit()
                && rest.as_bytes()[2].is_ascii_hexdigit();
            let width = if rest.starts_with('%') && hex {
                3
            } else {
                rest.chars()
                    .next()
                    .expect("the row's built ran out before its value did")
                    .len_utf8()
            };
            let answer = rest[..width].to_owned();
            rest = &rest[width..];
            if answer.chars().count() == 1 {
                assert!(
                    answer.starts_with(character) || (character == ' ' && answer == "+"),
                    "the row answers {character:?} as {answer:?}"
                );
            } else {
                assert!(
                    answer.starts_with('%') && answer.len() == 3,
                    "the row answers {character:?} as {answer:?}"
                );
            }
            answers.push((character, answer));
        }
        assert!(
            rest.is_empty(),
            "the row's built carries {rest:?} past the scan"
        );
        answers
    }

    /// Every character the recording answers, and the two it answers in a row of
    /// their own.
    fn recorded_escapes() -> std::collections::BTreeMap<char, String> {
        let mut answers = std::collections::BTreeMap::new();

        let sweep: serde_json::Value =
            serde_json::from_str(ENCODE_SWEEP).expect("the sweep parses");
        assert_eq!(sweep["kind"].as_str(), Some("query-build"));
        let value = sweep["input"]["s"]["v"]
            .as_str()
            .expect("the sweep's value");
        assert_eq!(
            value.chars().count(),
            0x80,
            "the sweep carries every character below U+0080"
        );
        let built = sweep["built"]
            .as_str()
            .expect("the sweep's built")
            .strip_prefix("s=")
            .expect("the sweep's one term");
        for (character, answer) in scanned_row(value, built) {
            assert!(
                answers.insert(character, answer).is_none(),
                "the sweep answers {character:?} twice"
            );
        }
        assert_eq!(
            answers.len(),
            value.chars().count(),
            "every character answered"
        );

        // `é`, alone in its row, so the answer is the whole term and not a scan.
        let unicode: serde_json::Value =
            serde_json::from_str(UNICODE_ROW).expect("the unicode row parses");
        assert_eq!(unicode["kind"].as_str(), Some("query-parse"));
        let alone = unicode["parsed"]["n"]["v"]
            .as_str()
            .expect("the row's value");
        let mut characters = alone.chars();
        let accented = characters.next().expect("the row carries a value");
        assert!(
            characters.next().is_none(),
            "the row's value is {alone:?}, which is not one character"
        );
        let accented_answer = unicode["built"]
            .as_str()
            .expect("the row's built")
            .strip_prefix("n=")
            .expect("the row's one term")
            .to_owned();
        assert!(
            answers.insert(accented, accented_answer.clone()).is_none(),
            "U+{:04X} is answered twice",
            accented as u32
        );

        // The other .NET encoder writes the same character in upper-case hex, and
        // the pin's `UPDATEFOLDER` takes the lower-case one at 363. The two are
        // told apart by the recordings and not by a note about them, so a port
        // that reached for `WebUtility`'s spelling — the pair
        // `crates/ferroan-services/src/groups/change_notice.rs` carries — writes a
        // body the test below refuses.
        let web: serde_json::Value =
            serde_json::from_str(WEBCUTIL_ROW).expect("the webutil recording parses");
        assert_eq!(web["pin"].as_str(), Some(ferroan_diag::TRANQUILLITY_PIN));
        let web_answer = web["encode"]
            .as_array()
            .expect("the recording's cases")
            .iter()
            .find(|case| case["input"].as_str() == Some("é"))
            .and_then(|case| case["output"].as_str())
            .expect("the webutil recording answers é")
            .to_owned();
        assert_ne!(
            web_answer, accented_answer,
            "the two encoders agree on U+{:04X}, so the body test no longer says which one the pin uses",
            accented as u32
        );

        // `ü`, after `é`: the two-character row leads with the answer the one-character
        // row pins, and what follows is the second character's.
        let bmp: serde_json::Value = serde_json::from_str(BMP_RAW_ROW).expect("the bmp row parses");
        let pair = bmp["parsed"]["n"]["v"].as_str().expect("the row's value");
        let pair_built = bmp["built"]
            .as_str()
            .expect("the row's built")
            .strip_prefix("n=")
            .expect("the row's one term");
        assert!(
            pair.starts_with(accented) && pair_built.starts_with(&accented_answer),
            "the two-character row does not lead with the character the one-character row answers alone: {pair:?} -> {pair_built:?}"
        );
        let mut characters = pair.chars();
        characters.next();
        let second = characters.next().expect("the row carries two characters");
        assert!(
            characters.next().is_none(),
            "the row carries more than {pair:?}"
        );
        answers.insert(second, pair_built[accented_answer.len()..].to_owned());

        answers
    }

    /// A folder name's spelling, assembled from the recording and refusing any
    /// character no recorded row answers.
    fn recorded_name_escape(name: &str) -> String {
        let answers = recorded_escapes();
        let mut out = String::new();
        for character in name.chars() {
            match answers.get(&character) {
                Some(answer) => out.push_str(answer),
                None => panic!(
                    "U+{:04X} in {name:?} is answered by no recorded row",
                    character as u32
                ),
            }
        }
        out
    }

    /// A loopback `xinventory` stub: every body posted to it is recorded, and
    /// every reply is `reply`.
    async fn stub_inventory_with(
        reply: String,
    ) -> (std::sync::Arc<Mutex<Vec<String>>>, InventoryClient) {
        let recorded: std::sync::Arc<Mutex<Vec<String>>> = std::sync::Arc::default();
        let service = axum::Router::new().route(
            "/xinventory",
            axum::routing::post({
                let recorded = std::sync::Arc::clone(&recorded);
                let reply = reply.clone();
                move |body: String| {
                    let recorded = std::sync::Arc::clone(&recorded);
                    let reply = reply.clone();
                    async move {
                        recorded
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .push(body);
                        (axum::http::StatusCode::OK, reply)
                    }
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let client = InventoryClient::new(&base, http).expect("the stub names an endpoint");
        (recorded, client)
    }

    /// The same stub with the `True` the pin's `CheckReturn` reads as success.
    async fn stub_inventory_service() -> (std::sync::Arc<Mutex<Vec<String>>>, InventoryClient) {
        stub_inventory_with("<ServerResponse><RESULT>True</RESULT></ServerResponse>".to_owned())
            .await
    }

    /// `UpdateFolder`'s body over a real socket: the name's space, `&`, `=` and
    /// its non-ASCII character spelled as the recording spells them, and the six
    /// terms around them left bare.
    ///
    /// Expectation source: the four `fixtures/http` rows named above, written by
    /// `cargo xtask http` from `ServerUtils.cs` at Pin10, which encodes each term
    /// of the query with `System.Web.HttpUtility.UrlEncode` — the encoder the
    /// pin's `UpdateFolder` calls on the name alone at 363. Nothing here is
    /// transcribed: [`recorded_name_escape`] refuses a character no recorded row
    /// answers, so a name the recording does not cover reddens here rather than
    /// being spelled by hand.
    ///
    /// The mutation this reddens is deleting the call. The raw name puts a space,
    /// an `&` and an `=` into the body, which both the whole-body comparison and
    /// the two term counts refuse. Swapping the verb for [`build_query_string`] is
    /// *not* what this reddens: every other term is a uuid's hex and hyphens or an
    /// integer's digits, all url-safe, so the dictionary builder writes the same
    /// bytes here — the empty-name test below is the one that says which verb the
    /// pin's body came from.
    #[tokio::test]
    async fn the_update_folder_body_encodes_the_folder_name_alone() {
        let (recorded, client) = stub_inventory_service().await;
        let parent = Uuid::parse_str("00000000-0000-4000-8000-000000000010").unwrap();
        let owner = Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
        let id = Uuid::parse_str("00000000-0000-4000-8000-000000000011").unwrap();
        let name = "Big Region & Co = Café";
        let folder = InvFolder {
            id,
            parent_id: parent,
            name: name.to_owned(),
            type_code: 4,
            version: 7,
            owner,
        };

        assert!(
            client
                .update_folder(&folder)
                .await
                .expect("the stub answers")
        );

        let bodies = recorded.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(bodies.len(), 1, "one request, recorded once");
        assert_eq!(
            bodies[0],
            format!(
                "METHOD=UPDATEFOLDER&ParentID={parent}&Type=4&Version=7&Name={}&Owner={owner}&ID={id}",
                recorded_name_escape(name)
            ),
            "the pin's seven terms in its own order, the name encoded and the rest bare"
        );
        assert_eq!(
            bodies[0].matches('&').count(),
            6,
            "no `&` escaped from the name into a separator: {}",
            bodies[0]
        );
        assert_eq!(
            bodies[0].matches('=').count(),
            7,
            "no `=` escaped from the name into a separator: {}",
            bodies[0]
        );
    }

    /// An empty name still writes the term: `Name=`, and not the bare `Name` the
    /// dictionary builder writes for an empty term.
    ///
    /// This is the verb's witness, and the reason the pin's body is an
    /// interpolation at all. `fixtures/http/query-build-empty-value.json` records
    /// `BuildQueryString` answering `a` — a bare key, no `=` and no value — for an
    /// empty term, while the pin interpolates `&Name={HttpUtility.UrlEncode(folder.Name)}&`
    /// at 363 and so writes `Name=` for the same empty name. A port that built
    /// this body with [`build_query_string`] writes the first and reddens here;
    /// the test above cannot tell the two verbs apart.
    #[tokio::test]
    async fn an_empty_folder_name_still_writes_the_term() {
        let (recorded, client) = stub_inventory_service().await;
        let parent = Uuid::parse_str("00000000-0000-4000-8000-000000000010").unwrap();
        let owner = Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
        let id = Uuid::parse_str("00000000-0000-4000-8000-000000000011").unwrap();
        let folder = InvFolder {
            id,
            parent_id: parent,
            name: String::new(),
            type_code: 4,
            version: 1,
            owner,
        };

        assert!(
            client
                .update_folder(&folder)
                .await
                .expect("the stub answers")
        );

        let bodies = recorded.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(bodies.len(), 1, "one request, recorded once");
        assert_eq!(
            bodies[0],
            format!(
                "METHOD=UPDATEFOLDER&ParentID={parent}&Type=4&Version=1&Name=&Owner={owner}&ID={id}"
            ),
            "the interpolation writes the term an empty name leaves empty"
        );
        assert!(
            !bodies[0].contains("&Name&"),
            "the bare key the dictionary builder writes for an empty term: {}",
            bodies[0]
        );
        let row: serde_json::Value =
            serde_json::from_str(EMPTY_VALUE_ROW).expect("the empty-value row parses");
        assert_eq!(
            row["built"].as_str(),
            Some("a"),
            "the recording's bare key, which this body must not be"
        );
    }

    /// `fixtures/inventory/service.json`, the pin's handler answering over
    /// SQLite: the capture every `GETASSETPERMISSIONS` test below reads its
    /// bytes from.
    ///
    /// `cargo xtask inventory service-generate` records it by driving
    /// `tools/inventory-oracle` against
    /// `Source/OpenSim.Server.Handlers/Inventory/XInventoryInConnector.cs` at
    /// Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, and
    /// `cargo xtask inventory service-verify` replays it against the Rust
    /// handler. The pin is asserted here and not left to the xtask, so a fixture
    /// re-recorded at another revision cannot feed these tests unnoticed.
    fn inventory_service_fixture() -> &'static serde_json::Value {
        static FIXTURE: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
        FIXTURE.get_or_init(|| {
            let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/inventory/service.json");
            let value: serde_json::Value = serde_json::from_slice(
                &std::fs::read(&path).expect("the inventory service fixture"),
            )
            .expect("the inventory service fixture parses");
            assert_eq!(
                value["pin"].as_str(),
                Some(ferroan_diag::TRANQUILLITY_PIN),
                "{} was recorded at another pin",
                path.display()
            );
            value
        })
    }

    /// One recorded step, by the label `tools/inventory-oracle/Service.cs`'s
    /// `post(...)` gave it.
    fn recorded_step(label: &str) -> serde_json::Value {
        inventory_service_fixture()["steps"]
            .as_array()
            .expect("the fixture's steps")
            .iter()
            .find(|step| step["label"].as_str() == Some(label))
            .unwrap_or_else(|| panic!("the fixture has no step labelled {label:?}"))
            .clone()
    }

    /// The bytes one recorded step's reply carries, unhexed. Nothing below
    /// transcribes a reply: the stub serves these.
    fn recorded_reply(label: &str) -> String {
        let hex = recorded_step(label)["reply"]
            .as_str()
            .expect("the step's reply")
            .to_owned();
        assert!(
            hex.len().is_multiple_of(2),
            "the recorded reply is not whole hex bytes: {hex}"
        );
        let bytes = hex
            .as_bytes()
            .chunks(2)
            .map(|pair| {
                u8::from_str_radix(std::str::from_utf8(pair).expect("a hex pair"), 16)
                    .expect("a hex pair")
            })
            .collect::<Vec<u8>>();
        String::from_utf8(bytes).expect("the recorded reply is text")
    }

    /// The permissions the pin's own statement answers for one principal and
    /// asset, computed here from the recording's rows and never written down.
    ///
    /// The predicate is `SQLiteXInventoryData.cs` 225's `where avatarID =
    /// :PrincipalID and assetID = :AssetID`; the accumulation is 232–237's
    /// `int perms = 0;` then `while (reader.Read()) perms |=
    /// Convert.ToInt32(reader["inventoryCurrentPermissions"])`, so an empty set
    /// leaves the 0 and the count returned beside it witnesses how many rows the
    /// loop ran over. The rows are the fixture's seed snapshot — step 45,
    /// "seed the NULL creatorID item", the last of the seed steps and the only
    /// one carrying a table before the five permission steps at 173–177, so it
    /// is the state those reads ran against.
    fn recorded_permissions(owner: &Uuid, asset: &Uuid) -> (usize, i32) {
        let rows = inventory_service_fixture()["steps"]
            .as_array()
            .expect("the fixture's steps")
            .iter()
            .find_map(|step| step["table"]["items"].as_array().cloned())
            .expect("the fixture's seed snapshot");
        let owner = owner.to_string();
        let asset = asset.to_string();
        let mut matched = 0;
        let mut permissions = 0i32;
        for row in rows {
            let cell = |key: &str| row[key].as_str().unwrap_or_default();
            if cell("avatarID") != owner || cell("assetID") != asset {
                continue;
            }
            matched += 1;
            permissions |= cell("inventoryCurrentPermissions")
                .parse::<i32>()
                .expect("a seeded permission is an integer");
        }
        (matched, permissions)
    }

    /// Agent A and the two assets the capture's permission steps name, from
    /// `tools/inventory-oracle/Service.cs` 45, 86 and 87.
    const AGENT_A: &str = "11111111-1111-4111-8111-111111111111";
    /// The asset the capture seeds two permission rows for: `PermLow` at 26 and
    /// `PermHigh` at 37 (`tools/inventory-oracle/Service.cs` 1076–1077).
    const PERM_ASSET: &str = "99999999-9999-4999-8999-999999999999";
    /// The asset every other seeded item of Agent A falls back to
    /// (`tools/inventory-oracle/Service.cs` 1821, `asset ?? CreatorUuid`).
    const FALLBACK_ASSET: &str = "2a4880b6-b7a3-690a-2049-bfbe38eafb9f";

    /// `GETASSETPERMISSIONS` over a real socket, both halves of the exchange
    /// taken from the capture: the multi-row OR.
    ///
    /// Agent A holds two rows for [`PERM_ASSET`] at `inventoryCurrentPermissions`
    /// 26 and 37, and the pin's statement ORs them
    /// (`SQLiteXInventoryData.cs` 225–237), which is 63. Neither half is
    /// transcribed: the body this asserts is the step "permissions of A's
    /// asset"'s own `body`, the reply the stub serves is that step's own `reply`
    /// unhexed, and the 63 is [`recorded_permissions`]' OR over the recording's
    /// own two rows under the pin's own predicate.
    ///
    /// The mutations this reddens are the verb and the terms. `ASSET` for
    /// `ASSETID`, the two terms exchanged, or the principal and the asset
    /// exchanged each write a body no recorded step carries; reading the reply
    /// through [`check_return`] instead of as a number answers `false` for it,
    /// because `RESULT` here is `63` and not `True`.
    #[tokio::test]
    async fn the_asset_permissions_read_replays_the_captured_multi_row_or() {
        const LABEL: &str = "permissions of A's asset";
        let owner = Uuid::parse_str(AGENT_A).expect("the capture's agent");
        let asset = Uuid::parse_str(PERM_ASSET).expect("the capture's asset");

        let step = recorded_step(LABEL);
        assert_eq!(
            step["body"].as_str(),
            Some(format!("METHOD=GETASSETPERMISSIONS&PRINCIPAL={owner}&ASSET={asset}").as_str()),
            "the pair this test sends is not the pair the capture carries"
        );
        let (rows, permissions) = recorded_permissions(&owner, &asset);
        assert_eq!(rows, 2, "the capture seeds two rows for this asset");
        assert_eq!(permissions, 63, "26 | 37, the two rows the capture seeds");

        let (recorded, client) = stub_inventory_with(recorded_reply(LABEL)).await;
        assert_eq!(
            client
                .get_asset_permissions(owner, asset)
                .await
                .expect("the stub answers"),
            permissions as u32,
            "the capture's reply, read as the capture's rows OR to"
        );

        let bodies = recorded.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(bodies.len(), 1, "one request, recorded once");
        assert_eq!(
            bodies[0],
            step["body"].as_str().expect("the step's body"),
            "the pin's three terms in its own order, unencoded"
        );
    }

    /// The single row's own value, from the capture's second answer.
    ///
    /// The capture holds no asset with exactly one matching row, and this is the
    /// closest witness it has: ten of Agent A's rows fall back to
    /// [`FALLBACK_ASSET`], nine of them at `inventoryCurrentPermissions` 0 and
    /// one — `Wave`, seeded at 1
    /// (`tools/inventory-oracle/Service.cs` 1069) — so `perms |=` over the loop
    /// leaves that one row's own value, which is what one iteration over a single
    /// row leaves. [`recorded_permissions`] counts the ten and ORs them to 1, and
    /// the step's recorded reply is `<RESULT>1</RESULT>`.
    ///
    /// The step's own label reads "permissions of an asset A has none of", which
    /// the recording's rows contradict — ten rows match and the answer is 1, not
    /// 0. The test does not rely on the label beyond finding the step, and the
    /// mislabel is reported rather than fixed here: it belongs to
    /// `tools/inventory-oracle/Service.cs` 1371.
    #[tokio::test]
    async fn a_single_row_answers_its_own_permissions() {
        const LABEL: &str = "permissions of an asset A has none of";
        let owner = Uuid::parse_str(AGENT_A).expect("the capture's agent");
        let asset = Uuid::parse_str(FALLBACK_ASSET).expect("the capture's fallback asset");

        let (rows, permissions) = recorded_permissions(&owner, &asset);
        assert_eq!(rows, 10, "the capture seeds ten rows for this asset");
        assert_eq!(permissions, 1, "nine zeros and `Wave` at 1");
        assert!(
            recorded_reply(LABEL).contains("<RESULT>1</RESULT>"),
            "the capture's answer is not the row's own value"
        );

        let (recorded, client) = stub_inventory_with(recorded_reply(LABEL)).await;
        assert_eq!(
            client
                .get_asset_permissions(owner, asset)
                .await
                .expect("the stub answers"),
            1,
            "one row's permissions, which the OR of the set cannot raise"
        );

        let bodies = recorded.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(bodies.len(), 1, "one request, recorded once");
        assert_eq!(
            bodies[0],
            format!("METHOD=GETASSETPERMISSIONS&PRINCIPAL={owner}&ASSET={asset}"),
            "the pin's three terms in its own order"
        );
    }

    /// No matching row answers 0, and 0 is not a failure.
    ///
    /// The capture's third answer is the step "permissions with a bad asset",
    /// whose `ASSET=not-a-uuid` the handler's `UUID.TryParse` at
    /// `XInventoryInConnector.cs` 711 turns into the zero UUID; no row of Agent
    /// A carries that asset, so the statement matches nothing and
    /// `SQLiteXInventoryData.cs` 232's `int perms = 0` stands through the loop at
    /// 234–237. [`recorded_permissions`] counts the zero rows and answers 0 with
    /// them. This test sends the zero UUID the handler resolves to and is served
    /// that step's recorded reply.
    ///
    /// The mutation this reddens is folding an unreadable or empty result into an
    /// error: 0 is the pin's answer here and an `Err` would tell a caller the
    /// service failed where it answered.
    #[tokio::test]
    async fn no_matching_row_answers_zero() {
        const LABEL: &str = "permissions with a bad asset";
        let owner = Uuid::parse_str(AGENT_A).expect("the capture's agent");
        let asset = Uuid::nil();

        let (rows, permissions) = recorded_permissions(&owner, &asset);
        assert_eq!(rows, 0, "the capture seeds no row under the zero UUID");
        assert_eq!(
            permissions, 0,
            "232's initialiser, which the loop never touches"
        );

        let (recorded, client) = stub_inventory_with(recorded_reply(LABEL)).await;
        assert_eq!(
            client
                .get_asset_permissions(owner, asset)
                .await
                .expect("an empty result is an answer and not a failure"),
            0
        );

        let bodies = recorded.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(bodies.len(), 1, "one request, recorded once");
        assert_eq!(
            bodies[0],
            format!("METHOD=GETASSETPERMISSIONS&PRINCIPAL={owner}&ASSET={asset}"),
            "the pin's three terms in its own order"
        );
    }

    /// A `RESULT` that is not a number is 0 and not an error, and the capture
    /// holds the document that proves it: the handler's own Failure
    /// answer, `<RESULT>False</RESULT>`, recorded twice at the steps
    /// "permissions with no asset" and "permissions with no principal" — each a
    /// request missing one of the two keys `HandleGetAssetPermissions`
    /// (`XInventoryInConnector.cs` 705–720) requires, which throws on
    /// `request["PRINCIPAL"]` at 709 and is caught by the dispatcher at 175–178
    /// and answered `FailureResult()`.
    ///
    /// This is the step [`check_return`] must not be applied to. The connector's
    /// own comment at `XInventoryServicesConnector.cs` 674 says why — "valid
    /// values for RESULT are \"false\" (in the case of request failure) or an
    /// int" — and 682's `int.TryParse` refusing `False` falls through to 687's
    /// `return 0`. A port that gated on [`check_return`] would read `False` as a
    /// refusal and answer something other than 0; a port that made an
    /// unparseable `RESULT` an error would answer `Err` where the pin answers 0.
    #[tokio::test]
    async fn a_result_that_is_not_a_number_answers_zero() {
        let owner = Uuid::parse_str(AGENT_A).expect("the capture's agent");
        let asset = Uuid::parse_str(PERM_ASSET).expect("the capture's asset");
        let refusal = recorded_reply("permissions with no asset");
        assert!(
            refusal.contains("<RESULT>False</RESULT>"),
            "the capture's failure document: {refusal}"
        );
        // The two recorded refusals are the same document, so one serves both
        // bodies the handler can be missing a key for.
        assert_eq!(
            refusal,
            recorded_reply("permissions with no principal"),
            "the capture answers both missing keys the same way"
        );

        let (recorded, client) = stub_inventory_with(refusal).await;
        assert_eq!(
            client
                .get_asset_permissions(owner, asset)
                .await
                .expect("False is the pin's 0 and not a failure"),
            0
        );

        let bodies = recorded.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(bodies.len(), 1, "one request, recorded once");
        assert_eq!(
            bodies[0],
            format!("METHOD=GETASSETPERMISSIONS&PRINCIPAL={owner}&ASSET={asset}"),
            "the verb and the two terms, whatever the service answers"
        );
    }

    /// A `RESULT` the connector parses as a negative `int` keeps its bits.
    ///
    /// The column is a signed `integer` (`fixtures/db/postgres/schema.sql` 451)
    /// and both callers of the connector cast the answer to a `uint` unchecked —
    /// `(uint)perms` at `Scene.Inventory.cs` 810 and `InventoryAccessModule.cs`
    /// 370 — so the pin's own permission test compares the two's-complement
    /// image against `PermissionMask.Transfer | PermissionMask.Copy`. Answering 0
    /// instead would collide with the no-row answer and read as "no permissions"
    /// where the pin reads every bit set, which is the one direction this cast
    /// cannot be wrong in the other.
    ///
    /// The digits are not the capture's: no recorded row carries a negative
    /// cell, and this document is the capture's own shape with a negative
    /// `RESULT`. What is captured is that the handler writes the number's text
    /// (`XInventoryInConnector.cs` 715, `perms.ToString()`), sign included.
    #[tokio::test]
    async fn a_negative_result_keeps_its_bits() {
        let owner = Uuid::parse_str(AGENT_A).expect("the capture's agent");
        let asset = Uuid::parse_str(PERM_ASSET).expect("the capture's asset");
        let (_, client) = stub_inventory_with(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>-1</RESULT></ServerResponse>"
                .to_owned(),
        )
        .await;

        assert_eq!(
            client
                .get_asset_permissions(owner, asset)
                .await
                .expect("the stub answers"),
            u32::MAX,
            "the pin's `(uint)(-1)`, not the 0 an unreadable result answers"
        );
    }

    /// Every spelling the pinned runtime itself answered for `Int32`, driven end
    /// to end through a service reply (Q931's first-pass review).
    ///
    /// `NumberStyles.Integer` trims U+0009 through U+000D and U+0020 and nothing
    /// else, and `str::trim` strips every Unicode `White_Space` character, so the
    /// two parsers part company on a `RESULT` wrapped in a non-breaking space, a
    /// next line or a figure space: the number under a `trim()` and 0 under the
    /// pin's rule. The read is the second of the two, and the expectations here
    /// are the fixture's own recorded answers —
    /// `fixtures/friends/dotnet-parse.json`'s `integer_cases`, written by
    /// `cargo xtask friends parse-generate` from the pin's assemblies under both
    /// cultures — and not literals copied out of a document.
    ///
    /// Eight of the twenty spellings are skipped, and the reason is the pin's own
    /// reader and not this one's: a NUL and the controls below U+0020 other than
    /// tab, LF and CR sit outside the XML 1.0 `Char` production, so the document
    /// is unreadable at `push_xml_char` (`crates/ferroan-http/src/xml.rs` 291–298
    /// over `is_xml_char` 245–250) and `int.TryParse` never sees the spelling end
    /// to end at either parser. `ferroan_services` holds those eight against the
    /// same recording.
    ///
    /// The document's shape is `a_negative_result_keeps_its_bits`'s, and that test
    /// is what proves the shape reaches the parse rather than a `None`: it
    /// answers `u32::MAX` and not the 0 an unreadable `RESULT` would. The four
    /// spellings that carry the divergence are each asserted to be one
    /// `str::trim` changes, so the loop cannot pass by carrying a case both
    /// parsers read the same.
    #[tokio::test]
    async fn every_recorded_result_spelling_answers_as_the_pin_does() {
        let owner = Uuid::parse_str(AGENT_A).expect("the capture's agent");
        let asset = Uuid::parse_str(PERM_ASSET).expect("the capture's asset");
        let recorded: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/friends/dotnet-parse.json"))
                .expect("the friends fixture parses");
        assert_eq!(
            recorded["revision"].as_str(),
            Some("7dbaf74dd6d4c520d31875b7e37a31fade29323a"),
            "the fixture was recorded at the row's pin"
        );
        let cases = recorded["integer_cases"]
            .as_array()
            .expect("the recorded integer cases are a list");
        assert!(
            !cases.is_empty(),
            "the fixture records the spellings this read has to survive"
        );

        let mut compared = 0;
        let mut skipped = 0;
        let mut witnessed = Vec::new();
        for case in cases {
            let id = case["label"]
                .as_str()
                .unwrap_or_else(|| panic!("every recorded case carries a label"));
            let spelling = case["spelling"]
                .as_str()
                .unwrap_or_else(|| panic!("{id}: the spelling is text"));
            if spelling
                .chars()
                .any(|ch| ch < '\u{20}' && !matches!(ch, '\t' | '\n' | '\r'))
            {
                skipped += 1;
                continue;
            }

            let answer = &case["answers"]["invariant"];
            let ok = answer["ok"]
                .as_bool()
                .unwrap_or_else(|| panic!("{id}: the recorded answer carries `ok`"));
            let want = answer["value"]
                .as_i64()
                .unwrap_or_else(|| panic!("{id}: the recorded answer carries a value"));
            for culture in ["invariant", "en_us"] {
                let other = &case["answers"][culture];
                assert_eq!(
                    other["ok"].as_bool(),
                    Some(ok),
                    "{id}: the pin's two cultures agree on whether it parsed"
                );
                assert_eq!(
                    other["value"].as_i64(),
                    Some(want),
                    "{id}: the pin's two cultures agree on the number"
                );
            }

            let (_, client) = stub_inventory_with(format!(
                "<?xml version=\"1.0\"?><ServerResponse><RESULT>{spelling}</RESULT>\
                     </ServerResponse>"
            ))
            .await;
            let got = client
                .get_asset_permissions(owner, asset)
                .await
                .unwrap_or_else(|error| {
                    panic!("{id}: the stub serves a document the reader carries: {error}")
                });
            assert_eq!(
                got,
                if ok { want as u32 } else { 0 },
                "{id}: the pin answered {ok} {want} for {spelling:?}"
            );

            if matches!(
                id,
                "nbsp-leading" | "nbsp-trailing" | "nel-leading" | "figure-space-trailing"
            ) {
                assert_ne!(
                    spelling.trim(),
                    spelling,
                    "{id} must be a spelling `str::trim` changes, or the case witnesses \
                     nothing"
                );
                witnessed.push(id);
            }
            compared += 1;
        }

        assert_eq!(
            compared + skipped,
            cases.len(),
            "every recorded case was compared or skipped for the reason above"
        );
        assert_eq!(
            witnessed,
            [
                "nbsp-leading",
                "nbsp-trailing",
                "nel-leading",
                "figure-space-trailing"
            ],
            "the four spellings that tell the two parsers apart were all compared"
        );
        assert!(
            skipped > 0,
            "the reader refuses the NUL spellings, so the skip branch ran: {skipped}"
        );
    }

    /// A body the reader cannot parse under a declared length is an error and not
    /// a 0 — the [`Decode::Throwing`] this read takes, and the eleventh site
    /// [`Decode`] names.
    ///
    /// `XInventoryServicesConnector.GetAssetPermissions` (669–688) catches
    /// nothing, `MakeRequest(string)` (705–711) catches nothing and
    /// `MakePostDicRequest` rethrows what it catches at 844–848, and neither
    /// AnimationSet arm that calls it has a `try` — `Scene.CapsUpdateItemAsset`
    /// (743–860) at 806 and `InventoryAccessModule` at 366. So the exception
    /// escapes and 0 is not what the caller gets.
    ///
    /// The document is a mismatched end tag, which `crates/ferroan-http`'s reader
    /// refuses as `Fail::Bad` (`xml.rs` 871–887's `expect_end`) and the stream
    /// overload answers as an error (`xml.rs` 112–118) where the string overload
    /// would answer the empty map. An empty map here would read as no `RESULT`
    /// and answer `Ok(0)` — the no-row answer — for a service that said nothing
    /// readable at all.
    #[tokio::test]
    async fn an_undecodable_reply_is_a_failure_and_not_a_zero() {
        let owner = Uuid::parse_str(AGENT_A).expect("the capture's agent");
        let asset = Uuid::parse_str(PERM_ASSET).expect("the capture's asset");
        let (recorded, client) =
            stub_inventory_with("<ServerResponse><RESULT>63</ServerResponse>".to_owned()).await;

        assert!(
            matches!(
                client.get_asset_permissions(owner, asset).await,
                Err(InventoryError::Reply)
            ),
            "a body the reader cannot parse is a failure"
        );

        let bodies = recorded.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(bodies.len(), 1, "the request still went out once");
        assert_eq!(
            bodies[0],
            format!("METHOD=GETASSETPERMISSIONS&PRINCIPAL={owner}&ASSET={asset}"),
            "the body is unchanged by what the service answers"
        );
    }
}
