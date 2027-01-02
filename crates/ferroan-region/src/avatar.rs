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
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Avatar/RemoteAvatarServiceConnector.cs
//   Source/OpenSim.Services.Connectors/Avatar/AvatarServicesConnector.cs (GetAvatar)
//   Source/OpenSim.Services.Interfaces/IAvatarService.cs (ToAvatarAppearance)
//   Source/OpenSim.Server.Base/ProtocolVersions.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `getavatar` the way `AvatarServicesConnector` calls the C# avatar service.
//! An empty store is the constructor appearance. A failed call keeps those
//! defaults and does not refuse the login: C# would throw from `GetAppearance`
//! on a null row, and this region still has to seat the avatar.

use ferroan_client::{AvatarWire, StoredAppearance};
use ferroan_http::{Field, FieldMap};
use ferroan_scene::attachments::StoredAttachment;
use ferroan_services::avatar::{AvatarAppearance, AvatarData, WearableLayers};
use uuid::Uuid;

use crate::grid::{GridError, service_fields, service_form};

/// `avatar.rows`: the attachment records an admitted appearance may carry. The
/// pin bounds none of the three array counts a packed appearance holds — the
/// layer resize (978), the attachment append loop (1053-1056) and the two
/// baked-cache walks (1013-1021, 1026-1034) — and neither does the
/// create-agent body's own parse: `attachments_from` (`simulation_client.rs`
/// 1751) collects what the `attachments` array holds, and the only cap between
/// that array and [`login_attachments`] is the 1 MiB `MAX_BODY` (71), which at
/// the 104 bytes one record carries on the wire admits a little over ten
/// thousand of them.
///
/// The same 4,096 the service's own reader answers under and the stored-row
/// unpack charges in `ferroan-scene`'s `appearance_data`, and no new id: the
/// row at `docs/limits/avatar.rows.md` names this site with the others.
const MAX_ROWS: u64 = 4096;

/// The route the refusal reports. The service's own reader answers under the
/// same one, so `avatar.rows`' readout names one door for the avatar half of
/// the login rather than two.
const ROUTE: &str = "avatar";

#[derive(Debug, thiserror::Error)]
pub enum AvatarError {
    #[error(transparent)]
    Http(#[from] ferroan_http::HttpError),
    #[error("avatar service reply has no appearance")]
    InvalidReply,
    #[error("avatar service appearance could not be read")]
    InvalidAppearance,
}

/// Fetch when `AvatarServerURI` is set. An empty URI is the constructor appearance.
/// The caller assigns the region local ID after attaching to the frame and before sending.
///
/// The answer carries the wire beside the stored `_ap_` rows
/// (`IAvatarService.ToAvatarAppearance` 397–413) and the stored wearable rows
/// (373–429), neither of which the wire holds: the look the viewer packets carry
/// has no attachment half and no outfit, as at the pin where the appearance and
/// the presence keep separate lists (`ScenePresence.cs` 300). Q571e posts the
/// attachment rows to the frame between the viewer's attach and its arrival and
/// Q917 posts the outfit beside them, so the caller hands both on.
///
/// `attachments` is an `Option` and its `None` is not an empty list (Q571g). Two
/// legs answer `None`, and they are one leg: a failed fetch, and a URI the grid
/// configured no service for. Neither read anything, so neither says the resident
/// wears nothing — the first failed and the second never asked — and the
/// constructor appearance is the whole of the answer for both. An empty vector is
/// the different answer: the service replied and the reply carries no rows, which
/// is what a null result says, and the frame wears it and saves it. A `None`
/// reaches the frame the same way and the presence remembers it never read the
/// rows, so the next appearance save leaves the resident's stored rows alone
/// instead of replacing them with a list nobody read (`AvatarService.SetAvatar`
/// deletes every row the written appearance does not carry, `AvatarService.cs`
/// 112 at Pin10 `7dbaf74dd6`). The caller turns a no read's constructor
/// appearance into the outfit through [`login_outfit`] rather than posting an
/// empty baseline: C# keeps `new AvatarAppearance()` for a null row
/// (`LLLoginService.cs` 1070-1073), which is not an empty list.
///
/// Q899's review FIX 1 moved the empty-URI leg onto `None`, and the reason is
/// the frame's rather than this module's. The leg used to answer `Some(vec![])`
/// — "the service was asked and said nothing" — and `circuit_dispatch.rs` 1903
/// posted that to the presence it was arriving into, which drained the empty
/// list into its model and marked the model read. Both owner copy doors then
/// substituted that empty model for the admitted records the look carried, so a
/// grid with no avatar-service URI seated an owner whose admitted attachments
/// were gone from the list both copy doors read, and the next save wrote an
/// empty outfit over them. The pin reaches that leg no differently from any
/// other: `Scene.cs` 3436 seats the circuit's appearance into the presence it
/// creates and `BotManager.cs` 1610 copies the presence's one object, whatever
/// the read did.
pub async fn load(
    uri: &str,
    agent_id: Uuid,
    first_name: &str,
    last_name: &str,
) -> (AvatarWire, StoredAppearance) {
    let mut wire = AvatarWire::standing(agent_id, 0, first_name, last_name);
    // The rows start unread, and a leg that never read them leaves them so: the
    // `None` is the failure and the no-service leg below, and the empty vector a
    // fetch answers is the answer.
    let mut stored = StoredAppearance::default();
    if uri.is_empty() {
        // No service is configured, so the constructor appearance is the whole
        // answer and no read happened to have missed rows. The leg returns before
        // it fetches, which is the `None` a failed read leaves and not the empty
        // vector an answered read does: an empty vector says the service was
        // asked, and here nothing asked it.
        return (wire, stored);
    }
    match fetch(uri, agent_id).await {
        Ok(found) => {
            wire.apply_stored(&found);
            stored = found;
        }
        Err(error) => {
            tracing::error!("ferroan-region: avatar getavatar: {error}");
        }
    }
    (wire, stored)
}

/// The outfit the frame folds the viewer's first `AgentIsNowWearing` into
/// (Q917 FIX 3), chosen in the order the pin's own appearances are.
///
/// [`load`]'s read is this region's second one of the row the login service
/// already fetched, and it is the one that can fail:
/// `AvatarServicesConnector.GetAvatar` 116-137 answers null on an empty
/// reply, on a transport failure and on a reply whose `result` is missing or
/// not a dictionary, and this region's own reader answers no rows for a
/// malformed one. Each of those keeps the constructor look with no rows. The
/// pin never starts a presence with an empty
/// list. `MakeAgent` (`LLLoginService.cs` 1070-1073) gives a login whose avatar
/// service returned null `new AvatarAppearance()`, whose parameterless
/// constructor calls `SetDefaultWearables` (`AvatarAppearance.cs` 180-185) and
/// so holds `AvatarWearable.DefaultWearables`; `Scene.cs` 3436 hands that
/// appearance to `CreateAndAddChildScenePresence` and `ScenePresence.cs` 1239
/// assigns it. `MergeNowWearing` 1391-1396 then keeps every slot the viewer's
/// list did not name, so an empty baseline takes the body, the skin, the hair
/// and the eyes down with the one slot the viewer did change, and the next save
/// writes them back that way.
///
/// The admitted outfit is the second chance and not the first. It is the same
/// row the login service packed into `packed_appearance`
/// (`launch.rs` 1261-1264, over `AvatarAppearance.Pack`'s own 795-823 split),
/// so it agrees with this region's read whenever both answered. Where they
/// differ the read is the wider of the two: the pack cuts the slot list to the
/// viewer's protocol version — fifteen slots below 0.6, sixteen at 0.6 and
/// above, and the tail past sixteen moved to `wrbls8` only at 0.8 and above —
/// while the row carries every slot the record holds. An empty admitted list
/// replaces nothing, as `AvatarAppearance.Unpack` (939) replaces the
/// constructor list only when the packed array is non-empty
/// (`simulation_client.rs` 135-140, whose `seated_bake` reads the same rule
/// for the bake). Each slot follows `AvatarWearable.Add` (151-165) through
/// `WearableLayers::add`, so a zero item is dropped, a repeated item keeps its
/// first place and takes the last asset, and a slot keeps five items.
pub fn login_outfit(
    stored: &[WearableLayers],
    admitted: Option<&crate::simulation_client::Appearance>,
) -> Vec<WearableLayers> {
    if !stored.is_empty() {
        return stored.to_vec();
    }
    let Some(appearance) = admitted.filter(|admitted| !admitted.wearables.is_empty()) else {
        return AvatarAppearance::default().wearables;
    };
    appearance
        .wearables
        .iter()
        .map(|items| {
            let mut layer = WearableLayers::default();
            for worn in items {
                layer.add(ferroan_services::avatar::AppearanceItem {
                    item: worn.item,
                    asset: worn.asset,
                });
            }
            layer
        })
        .collect()
}

/// The attachment records the arriving look carries — [`login_outfit`]'s
/// attachment half, and for the same reason (Q899 FIX 1).
///
/// The pin has one source and not two. `MakeAgent`
/// (`LLLoginService.cs` 1070-1073) packs the appearance the login fetched,
/// `Scene.cs` 3436 hands that packed appearance to
/// `CreateAndAddChildScenePresence`, `ScenePresence.cs` 1239 assigns it to the
/// presence, and `Unpack` appends every element of the `attachments` array
/// (1049-1062) through `AppendAttachment` (582-605) in the array's own order.
/// Ferroan reads the same records a second time, as the stored `_ap_` rows, and
/// the two answers have to agree or the look a bot is cloned from an owner and
/// the presence that owner sits in wear different objects.
///
/// The rows are the first chance and the admitted appearance the second, for
/// the reason [`login_outfit`] gives: this region's read is the one that can
/// fail, and a login the service answered nothing for still has the appearance
/// its circuit carried. The two chances are told apart by the [`Option`] and not
/// by the length of what it holds, and that is the pin's line:
/// `ToAvatarAppearance` builds a fresh `new AvatarAppearance()` (276), returns it
/// untouched only when the row's `Data` is empty (278), and otherwise clears the
/// wearables (281) and adds an attachment for every `_ap_` key it finds
/// (397–413), so a valid record whose last attachment was removed answers no rows
/// and the appearance the circuit carried is not in the answer.
/// `fixtures/avatar/appearance.json` records that for the thirteen reads whose
/// fields carry no `_ap_` key and record an appearance, every one of them
/// `attachments: []`, the fixture's nine malformed reads recording no appearance
/// at all. An admission that carried none, and a read that answered none over no
/// admission, leave the empty vector — which is what `new AvatarAppearance()`
/// holds, its parameterless constructor building an empty dictionary (190) and
/// filling no attachment.
///
/// The layers are the one half that keeps no such line, [`login_outfit`] taking a
/// slice and not an [`Option`]. The records cannot collapse the same way: the
/// frame's drain reads this same `Option` to decide whether the presence was ever
/// told, so the two halves of one answer have to name the same leg.
///
/// The admitted records are projected through `AppendAttachment` and not
/// through the `_ap_` row's clear rule, because that is the routine the pin's
/// own reader calls: `Unpack` appends each element with the point as written
/// and no `0x80` strip (1055), so a point the array carries with the bit set
/// stays set here, and a second element naming an item the same point already
/// holds is dropped (596-600) exactly as it is there. `None` is the stale leg
/// and the failed read alike — Q917 FIX 6 replaces the rows with it when a
/// write was still in flight — and both fall through to the admission, which
/// is this session's own and not the session before it's.
///
/// The admitted array's own length is charged here and nowhere else, under
/// [`MAX_ROWS`], and it is charged over the array and not over the records this
/// answers. The duplicate test below is a scan of every record against every
/// record already held, so the count drives a quadratic walk as well as the
/// allocation: a body carrying one record repeated ten thousand times answers
/// one record and still walks the lot. The records go on to seed
/// `AppearanceAttachments` on the frame's arrival, where one distinct point
/// costs one entry-array slot (`ferroan-scene`'s `frame/scene_detach.rs`,
/// `take_slot`), and that model is the one both owner copies read — so this is
/// the bound on a third writer to it and not only on the look. A refusal
/// answers what an admission that carried none answers, and reports the
/// observed length under [`ROUTE`].
pub fn login_attachments(
    stored: Option<&[StoredAttachment]>,
    admitted: Option<&crate::simulation_client::Appearance>,
) -> Vec<ferroan_scene::AttachmentRecord> {
    // A read that answered is the whole answer, and an answer that carries no rows
    // carries none: `worn_attachments` over the empty slice is the empty vector,
    // which is what the pin's fresh appearance holds when no `_ap_` key matched
    // one of its rows. Only the `None` below falls through to the admission.
    if let Some(rows) = stored {
        return ferroan_scene::worn_attachments(rows);
    }
    let Some(appearance) = admitted else {
        return Vec::new();
    };
    // 1053-1056 appends every element with no bound, and the array reached here
    // is the create-agent body's own and not a stored row's, so nothing between
    // the wire and this loop charges it.
    let observed = appearance.attachments.len() as u64;
    if observed > MAX_ROWS {
        ferroan_diag::refuse(
            ferroan_diag::AVATAR_ROWS,
            ferroan_diag::Kind::Hard,
            MAX_ROWS,
            observed,
            ROUTE,
        );
        return Vec::new();
    }
    let mut records: Vec<ferroan_scene::AttachmentRecord> = Vec::new();
    for attachment in &appearance.attachments {
        let held = records
            .iter()
            .any(|record| record.point == attachment.point && record.item == attachment.item);
        if held {
            continue;
        }
        records.push(ferroan_scene::AttachmentRecord {
            point: attachment.point,
            item: attachment.item,
            asset: attachment.asset,
        });
    }
    records
}

async fn fetch(uri: &str, agent_id: Uuid) -> Result<StoredAppearance, AvatarError> {
    let endpoint = format!("{}/avatar", uri.trim_end_matches('/'));
    let mut fields = service_fields("getavatar");
    fields.insert("UserID".into(), Field::Str(agent_id.to_string()));
    let reply = service_form(&endpoint, &fields)
        .await
        .map_err(avatar_error)?;
    parse_appearance(&reply)
}

fn avatar_error(error: GridError) -> AvatarError {
    match error {
        GridError::Http(http) => AvatarError::Http(http),
        GridError::Rejected { .. } | GridError::InvalidReply | GridError::Store(_) => {
            AvatarError::InvalidReply
        }
    }
}

pub(crate) fn parse_appearance(reply: &FieldMap) -> Result<StoredAppearance, AvatarError> {
    let Some(result) = reply.get("result") else {
        return Err(AvatarError::InvalidReply);
    };
    match result {
        Field::Null => Ok(answered_with_no_rows()),
        Field::Str(text) if text.eq_ignore_ascii_case("null") => Ok(answered_with_no_rows()),
        Field::Map(data) => stored_from_map(data),
        _ => Err(AvatarError::InvalidReply),
    }
}

/// A reply that answered with no rows: the service replied and the reply carries
/// none, which is what a null result and a record with no `_ap_` key both say.
/// It is an answer and not a failure — the `None` [`load`] leaves on a read that
/// never came back is the failure, and the two must not meet at the same write
/// (`AvatarService.SetAvatar` deletes every row the written appearance does not
/// carry, `AvatarService.cs` 112 at Pin10 `7dbaf74dd6`).
fn answered_with_no_rows() -> StoredAppearance {
    StoredAppearance {
        attachments: Some(Vec::new()),
        ..Default::default()
    }
}

fn stored_from_map(data: &FieldMap) -> Result<StoredAppearance, AvatarError> {
    // AvatarType is outside Data. An empty Data map is the constructor appearance.
    let visual_params = match data.get("VisualParams") {
        None => None,
        Some(field) => Some(parse_params(&field_text(field)?)?),
    };
    let height = match data.get("AvatarHeight") {
        None => None,
        Some(field) => Some(parse_height(&field_text(field)?)?),
    };
    Ok(StoredAppearance {
        visual_params,
        height,
        attachments: Some(parse_attachments(data)),
        wearables: parse_wearables(data),
    })
}

/// `ToAvatarAppearance`'s wearable read (373–429), the half of the stored
/// appearance beside the two fields and the `_ap_` rows above: every
/// `Wearable <type>:<index>` key contributes one row, the rows are ordered by
/// type and then index, and each is added to the layer its type names, growing
/// the set when a type past its length appears.
///
/// This is the avatar service's own reader (`ferroan_services::avatar::
/// AvatarData::to_appearance`), which is the port of that method whole — the
/// legacy `{Body,Skin,…}Item` keys, the empty-slot defaults and the ordering
/// included — because the ordering is .NET's unstable `Array.Sort` over
/// `(type, index)` and a tie is reachable: `Wearable 4` and `Wearable 4:0` both
/// land on index 0, and only the pinned comparator's own permutation says which
/// the row keeps. Reading it a second way here would answer that differently.
///
/// A row the reader refuses, past `avatar.rows` or malformed, contributes no
/// outfit and is logged: the same row makes the save worker refuse its write, so
/// a region that cannot read the outfit cannot corrupt it either. The empty list
/// is that refusal and nothing else — a row the reader took always answers the
/// constructor's fifteen layers, refilled or not — so [`login_outfit`] reads it
/// as "no read" and seeds the fold from the admitted outfit or the constructor's
/// own, rather than letting the viewer's first `AgentIsNowWearing` fold into a
/// half-read set or into none.
fn parse_wearables(data: &FieldMap) -> Vec<WearableLayers> {
    let mut fields = Vec::with_capacity(data.len());
    for (name, field) in data {
        let Ok(text) = field_text(field) else {
            continue;
        };
        fields.push((name.clone(), text));
    }
    let stored = AvatarData {
        avatar_type: 1,
        fields,
    };
    match stored.to_appearance() {
        Ok(Some(appearance)) => appearance.wearables,
        Ok(None) | Err(_) => {
            tracing::warn!(
                "ferroan-region: the stored avatar row's wearable rows could not be read; the login seeds the fold from the admitted appearance or the constructor's defaults"
            );
            Vec::new()
        }
    }
}

/// `ToAvatarAppearance`'s attachment read (397–413), the half of the stored
/// appearance beside the two fields above: every `_ap_<point>` key whose
/// suffix parses contributes a clear row (`item: None`) and then one row per
/// comma-separated id that parses, in the reply's key order and each value's
/// id order. A key with no prefix, a suffix that is not a number and an id
/// that is not a uuid are each skipped where the pin's `TryParse` guards skip
/// them, and a value the pin's dictionary could not hold (a list or a map)
/// reads as no rows, the clear included.
///
/// The pin clears the raw point before each key's appends (406,
/// `SetAttachment(point, UUID.Zero, UUID.Zero)`), and that removal lands on
/// the appearance the service is building: a later key at the same raw point
/// takes the map key as given (`AvatarAppearance.cs` 645–646) and deletes the
/// earlier key's appends — the "empty and extended slots" fixture keeps
/// `…0032` alone at point 5. The rows carry the clear so the frame's replay
/// lifts what the pin lifts, through the model's one write path
/// (`AppearanceAttachments::load`, Q571e); the clear lands on a presence that
/// already holds rows too, because `Request::Arrive` replays onto the
/// existing model.
///
/// What bounds the count is the reply and the service behind it: `getavatar`
/// reads under `grid`'s 1 MiB service-reply cap, and a service that is
/// Ferroan's own refuses the read past `avatar.rows` before it answers
/// (`docs/limits/avatar.rows.md`). The pin bounds neither, and this row adds
/// no cap of its own (`TASKS.md` P2.13e argues the loop's bound from the
/// stored rows' own).
fn parse_attachments(data: &FieldMap) -> Vec<StoredAttachment> {
    let mut rows = Vec::new();
    for (key, value) in data {
        let Some(point) = stored_point(key) else {
            continue;
        };
        let Ok(text) = field_text(value) else {
            continue;
        };
        // 406: the clear goes in ahead of the key's own appends, so a later
        // key at the same raw point lifts the appends an earlier key left
        // (AvatarAppearance.cs 645–646).
        rows.push(StoredAttachment { point, item: None });
        for id in text.split(',') {
            if let Some(item) = stored_id(id) {
                rows.push(StoredAttachment {
                    point,
                    item: Some(item),
                });
            }
        }
    }
    rows
}

/// `Int32.TryParse` (402) over the key suffix. The C# trims whitespace and
/// takes a sign; this trims the same ASCII whitespace the avatar service's own
/// read of these keys trims (`ferroan-services`, `numeric_text`) and parses a
/// sign, so a key the pin reads and a key this reads are the same keys.
fn stored_point(key: &str) -> Option<i32> {
    let suffix = key.strip_prefix("_ap_")?;
    suffix
        .trim_matches(|c| matches!(c, '\t'..='\r' | ' '))
        .parse()
        .ok()
}

/// OpenMetaverse's `UUID.TryParse` (410): ASCII spaces around the uuid are
/// accepted and nothing else is — every character past the 36 of the hyphen
/// form or the 32 of the compact one has to be a space (`UUID.cs` 873–882,
/// 1006–1012), so a value carrying a tail the parse does not answer true for
/// is skipped where the pin's `TryParse` answers false. The avatar service's
/// own read of these keys is the same rule (`try_id`, in `ferroan-services`).
fn stored_id(text: &str) -> Option<Uuid> {
    let text = text.trim_matches(' ');
    if !matches!(text.len(), 32 | 36) {
        return None;
    }
    Uuid::parse_str(text).ok()
}

fn field_text(field: &Field) -> Result<String, AvatarError> {
    match field {
        Field::Str(text) => Ok(text.clone()),
        Field::Int(number) => Ok(number.to_string()),
        _ => Err(AvatarError::InvalidAppearance),
    }
}

fn parse_params(text: &str) -> Result<Vec<u8>, AvatarError> {
    let mut params = Vec::new();
    for part in text.split(',') {
        let value = part
            .trim()
            .parse::<i32>()
            .map_err(|_| AvatarError::InvalidAppearance)?;
        params.push(value as u8);
    }
    if params.is_empty() {
        return Err(AvatarError::InvalidAppearance);
    }
    Ok(params)
}

fn parse_height(text: &str) -> Result<f32, AvatarError> {
    // `AvatarData.TryParseHeight` (Tranquillity #520, TB44): a C# peer writes
    // the height in its own culture, so a value with no dot and at most one
    // comma reads the comma as the decimal mark.
    let trimmed = text.trim();
    let dotted;
    let text = if !trimmed.contains('.') && trimmed.matches(',').count() <= 1 {
        dotted = trimmed.replace(',', ".");
        dotted.as_str()
    } else {
        trimmed
    };
    let height = text
        .parse::<f32>()
        .map_err(|_| AvatarError::InvalidAppearance)?;
    if !height.is_finite() {
        return Err(AvatarError::InvalidAppearance);
    }
    // ToAvatarAppearance replaces a stored 0 with the constructor height.
    if height == 0.0 { Ok(1.9) } else { Ok(height) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The agent the login-read cases fetch for.
    const AGENT: Uuid = Uuid::from_u128(0x5711_0000_0000_4000_8000_0000_0000_0001);

    #[test]
    fn a_comma_height_reads_as_a_decimal() {
        assert_eq!(parse_height("1,8125").unwrap(), 1.8125);
        assert_eq!(parse_height("1.8125").unwrap(), 1.8125);
        assert_eq!(parse_height("0").unwrap(), 1.9);
        assert!(parse_height("1,8,1").is_err());
        assert!(parse_height("1.8,1").is_err());
    }

    #[test]
    fn empty_store_keeps_constructor_fields_absent() {
        let xml = "<ServerResponse><result type=\"List\"><AvatarType>1</AvatarType></result></ServerResponse>";
        let reply = ferroan_http::parse_xml_response(xml).unwrap();
        let stored = parse_appearance(&reply).unwrap();
        assert!(stored.visual_params.is_none());
        assert!(stored.height.is_none());
        assert_eq!(stored.attachments.as_deref(), Some(&[][..]));
    }

    fn stored_item(text: &str) -> Uuid {
        Uuid::parse_str(text).unwrap()
    }

    /// The constructor's own outfit as the pin recorded it: the `constructor`
    /// read of `fixtures/avatar/appearance.json`, fifteen slots holding the six
    /// defaults in the first six and nothing in the rest —
    /// `AvatarAppearance`'s parameterless constructor over `SetDefaultWearables`
    /// (327-329) and `AvatarWearable.DefaultWearables`.
    fn recorded_constructor() -> Vec<WearableLayers> {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/avatar/appearance.json"))
                .expect("the captured appearance fixture reads");
        assert_eq!(
            fixture["pin"]
                .as_str()
                .expect("the fixture names its revision"),
            ferroan_diag::TRANQUILLITY_PIN,
            "the fixture was captured against another revision of the reference"
        );
        let read = fixture["reads"]
            .as_array()
            .expect("the fixture carries reads")
            .iter()
            .find(|read| read["name"].as_str() == Some("constructor"))
            .expect("the fixture carries the constructor read");
        read["appearance"]["wearables"]
            .as_array()
            .expect("the constructor read carries its slots")
            .iter()
            .map(|slot| {
                let mut layer = WearableLayers::default();
                for item in slot.as_array().expect("a recorded slot is an array") {
                    layer.add(ferroan_services::avatar::AppearanceItem {
                        item: stored_item(item[0].as_str().expect("the item is a uuid")),
                        asset: stored_item(item[1].as_str().expect("the asset is a uuid")),
                    });
                }
                layer
            })
            .collect()
    }

    /// Q917 FIX 3, the two legs that answer before the constructor's: this
    /// region's read of the stored row is the first chance and the wider of the
    /// two, because the pack the login admitted is cut to the viewer's protocol
    /// version (`launch.rs` 1306-1327) while the row carries every slot the
    /// record holds; and an admitted list that holds no slots
    /// replaces nothing, which is `AvatarAppearance.Unpack`'s own rule
    /// (`simulation_client.rs` 135-140).
    #[test]
    fn the_login_outfit_takes_the_stored_row_then_the_admission() {
        let mut stored_slot = WearableLayers::default();
        stored_slot.add(ferroan_services::avatar::AppearanceItem {
            item: stored_item("00000000-0000-4000-8000-000000000911"),
            asset: stored_item("00000000-0000-4000-8000-000000000a57"),
        });
        let stored = vec![stored_slot];
        let admitted = crate::simulation_client::appearance_from_json(&serde_json::json!({
            "wearables": [[{
                "item": "00000000-0000-4000-8000-000000000010",
                "asset": "66c41e39-38f9-f75a-024e-585989bfab73"
            }]]
        }));
        assert_eq!(
            login_outfit(&stored, Some(&admitted)),
            stored,
            "the row the service answered wins over the outfit the login packed"
        );

        let mut admitted_slot = WearableLayers::default();
        admitted_slot.add(ferroan_services::avatar::AppearanceItem {
            item: stored_item("00000000-0000-4000-8000-000000000010"),
            asset: stored_item("66c41e39-38f9-f75a-024e-585989bfab73"),
        });
        assert_eq!(
            login_outfit(&[], Some(&admitted)),
            vec![admitted_slot],
            "a failed read takes the outfit the login admitted, as the pin's presence starts from the circuit appearance"
        );

        let empty = crate::simulation_client::appearance_from_json(&serde_json::json!({
            "wearables": []
        }));
        assert_eq!(
            login_outfit(&[], Some(&empty)),
            recorded_constructor(),
            "an admitted list with no slots replaces nothing, so the constructor's stands"
        );
    }

    /// Q917 FIX 3, the leg the finding is about. A login the avatar service
    /// answered nothing for and whose admission carried no outfit still starts
    /// from the constructor's fifteen slots, so the viewer's first
    /// `AgentIsNowWearing` folds into them and `MergeNowWearing` 1391-1396 keeps
    /// every slot the list did not name; an empty baseline instead takes the
    /// body, the skin, the hair and the eyes down with the one slot the viewer
    /// did change, and the next save writes them back that way.
    #[test]
    fn a_login_with_no_read_and_no_admission_wears_the_constructors_outfit() {
        assert_eq!(login_outfit(&[], None), recorded_constructor());
        assert_eq!(
            login_outfit(&[], None).len(),
            15,
            "the constructor's list is the fifteen slots `AvatarWearable.DefaultWearables` builds (226-232), as the captured read holds"
        );
    }

    /// Q899 FIX 1's attachment half, and the review's FIX on it: the row's own
    /// records when the read answered with rows, **nothing** when it answered and
    /// carried none, and the admitted appearance's records only when no read
    /// answered at all.
    ///
    /// The empty `Some` and the `None` are told apart by the `Option` and not by
    /// the length of what it holds, and the difference is a valid avatar record
    /// whose last attachment was removed. `ToAvatarAppearance` builds a fresh
    /// `AvatarAppearance` (`IAvatarService.cs` 276) and adds an attachment only
    /// for a `_ap_` key it finds (398), so the answer carries nothing the circuit
    /// carried. `fixtures/avatar/appearance.json` records that answer for the
    /// thirteen reads whose fields carry no `_ap_` key and record an appearance,
    /// "tied layers across 48 rows" among them.
    ///
    /// `None` is the failed read and Q917 FIX 6's stale leg alike, and both take
    /// the admission: the rows the stale leg drops belong to the session before
    /// it, and the appearance the circuit carried is this session's own.
    #[test]
    fn the_login_attachments_take_the_stored_rows_then_the_admission() {
        let rows = vec![
            StoredAttachment {
                point: 6,
                item: None,
            },
            StoredAttachment {
                point: 6,
                item: Some(stored_item("33333333-3333-3333-3333-333333333333")),
            },
        ];
        let admitted = crate::simulation_client::appearance_from_json(&serde_json::json!({
            "attachments": [{
                "point": 4,
                "item": "11111111-1111-1111-1111-111111111111",
                "asset": "22222222-2222-2222-2222-222222222222"
            }]
        }));
        let admitted_record = ferroan_scene::AttachmentRecord {
            point: 4,
            item: stored_item("11111111-1111-1111-1111-111111111111"),
            asset: stored_item("22222222-2222-2222-2222-222222222222"),
        };

        assert_eq!(
            login_attachments(Some(&rows), Some(&admitted)),
            ferroan_scene::worn_attachments(&rows),
            "the rows the service answered win, and they go through the row \
             reader's own clear rule (645-646) and not the admission's append"
        );
        assert_eq!(
            login_attachments(Some(&[]), Some(&admitted)),
            Vec::new(),
            "the read answered and carried no rows, which is an answer and not a \
             silence: a fresh appearance the pin builds at 276 takes an attachment \
             only from a `_ap_` key it finds at 398, so the admission does not \
             stand in for it and the resident wears nothing"
        );
        assert_eq!(
            login_attachments(None, Some(&admitted)),
            vec![admitted_record],
            "the failed read and the stale leg alike fall through to the admission"
        );
        assert_eq!(
            login_attachments(None, None),
            Vec::new(),
            "neither answered: `new AvatarAppearance()` holds an empty dictionary"
        );
        assert_eq!(
            login_attachments(Some(&[]), None),
            Vec::new(),
            "an empty row read and no admission carry nothing between them"
        );
    }

    /// The admitted records are projected through `AppendAttachment` (582-605)
    /// and not through the row reader's clear rule, because that is the routine
    /// the pin's own reader calls for a packed appearance: `Unpack` appends each
    /// element with the point as written and no `0x80` strip (1055), a second
    /// element naming an item the same point already holds is dropped (596-600),
    /// and the same item at another point is a second record. A missing `item`
    /// or `asset` reads `UUID.Zero` (74-80) and is *not* dropped, which is the
    /// one place this projection differs from `AvatarWearable.Add`'s.
    #[test]
    fn the_admitted_attachments_keep_the_pins_append_rule() {
        let admitted = crate::simulation_client::appearance_from_json(&serde_json::json!({
            "attachments": [
                {"point": 4, "item": "11111111-1111-1111-1111-111111111111",
                 "asset": "aaaaaaaa-0000-4000-8000-000000000001"},
                {"point": 4, "item": "11111111-1111-1111-1111-111111111111",
                 "asset": "bbbbbbbb-0000-4000-8000-000000000001"},
                {"point": 6, "item": "11111111-1111-1111-1111-111111111111",
                 "asset": "cccccccc-0000-4000-8000-000000000001"},
                {"point": 132, "item": "33333333-3333-3333-3333-333333333333"},
                {"item": "44444444-4444-4444-4444-444444444444",
                 "asset": "dddddddd-0000-4000-8000-000000000001"}
            ]
        }));
        assert_eq!(
            login_attachments(None, Some(&admitted)),
            vec![
                ferroan_scene::AttachmentRecord {
                    point: 4,
                    item: stored_item("11111111-1111-1111-1111-111111111111"),
                    asset: stored_item("aaaaaaaa-0000-4000-8000-000000000001"),
                },
                ferroan_scene::AttachmentRecord {
                    point: 6,
                    item: stored_item("11111111-1111-1111-1111-111111111111"),
                    asset: stored_item("cccccccc-0000-4000-8000-000000000001"),
                },
                ferroan_scene::AttachmentRecord {
                    point: 132,
                    item: stored_item("33333333-3333-3333-3333-333333333333"),
                    asset: Uuid::nil(),
                },
                ferroan_scene::AttachmentRecord {
                    point: 0,
                    item: stored_item("44444444-4444-4444-4444-444444444444"),
                    asset: stored_item("dddddddd-0000-4000-8000-000000000001"),
                },
            ],
            "the repeated item at point 4 is dropped and its first asset kept, \
             point 132 keeps the bit the row reader's strip would have taken, \
             and the element with no point or no asset reads zero for it as \
             `AvatarAttachment.Unpack` does (70-80)"
        );
    }

    /// The admitted array's length is charged under [`MAX_ROWS`] before the
    /// projection walks it, and the charge is over the array and not over the
    /// records the projection answers.
    ///
    /// Both halves are the witness. One record past the bound refuses the
    /// admission whole and answers what an admission that carried none answers,
    /// and one step below the bound answers every record it holds — so the empty
    /// answer is the bound's and not the parse's, and not 596-600's duplicate
    /// rule emptying it. The records are distinct in both arrays, which is what
    /// makes the at-bound leg a reading of the bound rather than of the
    /// projection, and they carry points past a `u8` as well, which is the shape
    /// the frame's arrival seeds from and not the wear door's.
    #[test]
    fn an_admitted_attachment_array_past_the_bound_is_refused_and_leaves_nothing() {
        let array = |count: usize| -> serde_json::Value {
            serde_json::Value::Array(
                (0..count)
                    .map(|index| {
                        serde_json::json!({
                            "point": index as i32,
                            "item": format!("{index:032x}"),
                            "asset": format!("{:032x}", index + 1),
                        })
                    })
                    .collect::<Vec<_>>(),
            )
        };

        let at_bound = crate::simulation_client::appearance_from_json(&serde_json::json!({
            "attachments": array(MAX_ROWS as usize)
        }));
        assert_eq!(
            login_attachments(None, Some(&at_bound)).len(),
            MAX_ROWS as usize,
            "an array at the bound answers every record it holds"
        );

        let over = crate::simulation_client::appearance_from_json(&serde_json::json!({
            "attachments": array(MAX_ROWS as usize + 1)
        }));
        assert_eq!(
            login_attachments(None, Some(&over)),
            Vec::new(),
            "one record past the bound refuses the admission whole"
        );
    }

    /// Each key contributes its clear row (406) ahead of the appends its own
    /// ids parse to (411), in the reply's key order and each value's id order.
    #[test]
    fn stored_attachment_rows_read_in_reply_order() {
        let xml = concat!(
            "<ServerResponse><result type=\"List\"><AvatarType>1</AvatarType>",
            "<_ap_4>11111111-1111-1111-1111-111111111111,22222222-2222-2222-2222-222222222222</_ap_4>",
            "<_ap_6>33333333-3333-3333-3333-333333333333</_ap_6>",
            "</result></ServerResponse>"
        );
        let reply = ferroan_http::parse_xml_response(xml).unwrap();
        let stored = parse_appearance(&reply).unwrap();
        assert_eq!(
            stored.attachments,
            Some(vec![
                StoredAttachment {
                    point: 4,
                    item: None,
                },
                StoredAttachment {
                    point: 4,
                    item: Some(stored_item("11111111-1111-1111-1111-111111111111")),
                },
                StoredAttachment {
                    point: 4,
                    item: Some(stored_item("22222222-2222-2222-2222-222222222222")),
                },
                StoredAttachment {
                    point: 6,
                    item: None,
                },
                StoredAttachment {
                    point: 6,
                    item: Some(stored_item("33333333-3333-3333-3333-333333333333")),
                },
            ])
        );
    }

    #[test]
    fn a_stored_attachment_key_or_id_that_does_not_parse_is_skipped() {
        // The pin's guards: a suffix that is not a number skips the whole key
        // (402), a key of the prefix alone is outside the read (398), and an id
        // that is not a uuid skips that id and keeps the rest (410). The key
        // that parses still carries its clear row (406).
        let xml = concat!(
            "<ServerResponse><result type=\"List\"><AvatarType>1</AvatarType>",
            "<_ap_>11111111-1111-1111-1111-111111111111</_ap_>",
            "<_ap_nope>11111111-1111-1111-1111-111111111111</_ap_nope>",
            "<_ap_5>11111111-1111-1111-1111-111111111111,not-a-uuid,</_ap_5>",
            "</result></ServerResponse>"
        );
        let reply = ferroan_http::parse_xml_response(xml).unwrap();
        let stored = parse_appearance(&reply).unwrap();
        assert_eq!(
            stored.attachments,
            Some(vec![
                StoredAttachment {
                    point: 5,
                    item: None,
                },
                StoredAttachment {
                    point: 5,
                    item: Some(stored_item("11111111-1111-1111-1111-111111111111")),
                },
            ])
        );
    }

    #[test]
    fn a_stored_attachment_id_reads_a_uuid_and_rejects_trailing_text() {
        // `UUID.TryParse` (410) accepts spaces around the uuid and every
        // character past the 36 of the hyphen form, or the 32 of the compact
        // one, has to be a space (`UUID.cs` 873–882, 1006–1012), so a tail
        // the parse does not answer true for is skipped, not read past.
        assert_eq!(
            stored_id("  11111111-1111-1111-1111-111111111111tail"),
            None
        );
        assert_eq!(
            stored_id("11111111111111111111111111111111"),
            Some(stored_item("11111111-1111-1111-1111-111111111111"))
        );
        assert_eq!(stored_id("11111111-1111-1111-1111-11111111111"), None);
        assert_eq!(
            stored_id("  11111111-1111-1111-1111-111111111111  "),
            Some(stored_item("11111111-1111-1111-1111-111111111111"))
        );
        assert_eq!(stored_point("_ap_ 7"), Some(7));
        assert_eq!(stored_point("_ap_-2"), Some(-2));
        assert_eq!(stored_point("_ap_"), None);
        assert_eq!(stored_point("VisualParams"), None);
    }

    #[test]
    fn the_uuid_parsing_fixture_case_keeps_only_the_id_that_parses() {
        // `fixtures/avatar/appearance.json`, "UUID parsing": `_ap_5` holds
        // `00000000-0000-4000-8000-00000000002asuffix, 00000000-0000-4000-8000-00000000002b `
        // and the recorded appearance keeps `…02b` alone at point 5: the rows
        // carry the key's clear (406) ahead of the one id that parses (411).
        let xml = concat!(
            "<ServerResponse><result type=\"List\"><AvatarType>1</AvatarType>",
            "<_ap_5>00000000-0000-4000-8000-00000000002asuffix, 00000000-0000-4000-8000-00000000002b </_ap_5>",
            "</result></ServerResponse>"
        );
        let reply = ferroan_http::parse_xml_response(xml).unwrap();
        let stored = parse_appearance(&reply).unwrap();
        assert_eq!(
            stored.attachments,
            Some(vec![
                StoredAttachment {
                    point: 5,
                    item: None,
                },
                StoredAttachment {
                    point: 5,
                    item: Some(stored_item("00000000-0000-4000-8000-00000000002b")),
                },
            ])
        );
    }

    /// `fixtures/avatar/appearance.json`, "empty and extended slots": `_ap_5`
    /// holds `…0005,…0006` and `_ap_05` holds `…0032`. Both suffixes parse as
    /// 5, and each key carries its clear row (406), so the replay lifts the
    /// first key's appends and the recorded appearance keeps `…0032` alone at
    /// point 5.
    #[test]
    fn the_empty_and_extended_slots_fixture_keys_carry_their_clear_rows() {
        let xml = concat!(
            "<ServerResponse><result type=\"List\"><AvatarType>1</AvatarType>",
            "<_ap_5>00000000-0000-4000-8000-000000000005,00000000-0000-4000-8000-000000000006</_ap_5>",
            "<_ap_05>00000000-0000-4000-8000-000000000032</_ap_05>",
            "</result></ServerResponse>"
        );
        let reply = ferroan_http::parse_xml_response(xml).unwrap();
        let stored = parse_appearance(&reply).unwrap();
        assert_eq!(
            stored.attachments,
            Some(vec![
                StoredAttachment {
                    point: 5,
                    item: None,
                },
                StoredAttachment {
                    point: 5,
                    item: Some(stored_item("00000000-0000-4000-8000-000000000005")),
                },
                StoredAttachment {
                    point: 5,
                    item: Some(stored_item("00000000-0000-4000-8000-000000000006")),
                },
                StoredAttachment {
                    point: 5,
                    item: None,
                },
                StoredAttachment {
                    point: 5,
                    item: Some(stored_item("00000000-0000-4000-8000-000000000032")),
                },
            ])
        );
    }

    /// The clear (406) runs per key once the suffix parses and before the id
    /// loop, so a key whose ids all fail still lifts the raw point on the
    /// replay.
    #[test]
    fn a_key_whose_ids_do_not_parse_still_carries_its_clear_row() {
        let xml = concat!(
            "<ServerResponse><result type=\"List\"><AvatarType>1</AvatarType>",
            "<_ap_7>not-a-uuid</_ap_7>",
            "</result></ServerResponse>"
        );
        let reply = ferroan_http::parse_xml_response(xml).unwrap();
        let stored = parse_appearance(&reply).unwrap();
        assert_eq!(
            stored.attachments,
            Some(vec![StoredAttachment {
                point: 7,
                item: None,
            }])
        );
    }

    #[test]
    fn stored_params_and_zero_height_follow_to_avatar_appearance() {
        let xml = "<ServerResponse><result type=\"List\"><AvatarType>1</AvatarType><AvatarHeight>0</AvatarHeight><VisualParams>9, 300</VisualParams></result></ServerResponse>";
        let reply = ferroan_http::parse_xml_response(xml).unwrap();
        let stored = parse_appearance(&reply).unwrap();
        assert_eq!(stored.visual_params.unwrap(), vec![9, 44]);
        assert_eq!(stored.height.unwrap(), 1.9);
    }

    #[test]
    fn a_bad_param_list_is_rejected() {
        let xml = "<ServerResponse><result type=\"List\"><VisualParams>nope</VisualParams></result></ServerResponse>";
        let reply = ferroan_http::parse_xml_response(xml).unwrap();
        assert!(parse_appearance(&reply).is_err());
    }

    /// `fixtures/viewer-bakes/cases.json`, the recording `tools/viewer-bakes-oracle`
    /// writes against the pinned reference, and the assertion that it was taken
    /// against the pin this crate's headers name.
    fn viewer_bakes_fixture() -> serde_json::Value {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/viewer-bakes/cases.json"
        ))
        .unwrap();
        let fixture: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            fixture["revision"].as_str().unwrap(),
            ferroan_http::REFERENCE_TRANQUILLITY_REVISION,
            "the recording was taken against another revision of the reference"
        );
        fixture
    }

    /// Every non-empty row of a stored set as `(type, index, item, asset)`, the
    /// shape the oracle records. A layer holds no index of its own, so the index
    /// is an item's position in its slot — which is how
    /// `AvatarData::from_appearance` re-derives it when it writes a row back.
    fn stored_rows(layers: &[WearableLayers]) -> Vec<(usize, usize, Uuid, Uuid)> {
        layers
            .iter()
            .enumerate()
            .flat_map(|(ty, layer)| {
                layer
                    .items()
                    .iter()
                    .enumerate()
                    .map(move |(index, item)| (ty, index, item.item, item.asset))
            })
            .collect()
    }

    fn recorded_rows(rows: &serde_json::Value) -> Vec<(usize, usize, Uuid, Uuid)> {
        rows.as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    row["type"].as_u64().unwrap() as usize,
                    row["index"].as_u64().unwrap() as usize,
                    Uuid::parse_str(row["item"].as_str().unwrap()).unwrap(),
                    Uuid::parse_str(row["asset"].as_str().unwrap()).unwrap(),
                )
            })
            .collect()
    }

    /// The stored row form, held to the recording. The oracle's `StoredCase`
    /// writes each outfit through `AvatarData`'s constructor
    /// (`IAvatarService.cs` 214-272) and reads it back through
    /// `ToAvatarAppearance` (274-429), recording every key with the
    /// `XmlConvert.EncodeLocalName` form `ServerUtils.BuildXmlResponse` (441)
    /// puts on the document beside the key's own name, because that is the form
    /// `ScanXmlResponse` (473-481) decodes on the way back. This feeds the
    /// recorded document through this crate's reader and holds it to the rows,
    /// the width and the height the pin read back.
    ///
    /// The escape is what the cases are for. A reader matching the raw name finds
    /// `Wearable 4:0` where the wire carries `Wearable_x0020_4_x003A_0` and reads
    /// no outfit at all, so every key the recording holds with a space or a colon
    /// in its name is checked to have reached the document escaped, and the set is
    /// checked to carry at least one such key. `empty` is the case with none — an
    /// outfit with nothing in it writes no wearable key, and its four rows are the
    /// reader's defaults. `a-slot-past-fifteen` is the width: the writer is driven
    /// off the array's own length (231), so Physics (15) and Universal (16) are
    /// written and read back, and a port bounded at the legacy fifteen answers 15
    /// where the pin answers 17. `a-two-item-shirt` is the second item in a slot,
    /// which is the index the rows carry.
    #[test]
    fn a_stored_outfit_reads_back_as_the_pinned_service_wrote_it() {
        let fixture = viewer_bakes_fixture();
        let cases = fixture["is_now_wearing"]["stored"].as_array().unwrap();
        assert!(!cases.is_empty(), "the recording carries stored cases");
        let mut escaped = 0usize;
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let fields = case["fields"].as_array().unwrap();
            for field in fields {
                let raw = field["name"].as_str().unwrap();
                let encoded = field["encoded"].as_str().unwrap();
                // `empty` is the case with no wearable key at all: the writer emits
                // nothing for an outfit with nothing in it, so the reader's four
                // default rows come from `DEFAULT_ITEMS` and not from the document.
                // The escape is witnessed by the cases that do carry a key, and
                // asserted below over the set rather than per case.
                if raw.contains([' ', ':']) {
                    assert_ne!(raw, encoded, "{name}: {raw} reached the document unescaped");
                    escaped += usize::from(raw != encoded);
                }
            }

            let mut document = String::from(
                "<?xml version=\"1.0\"?><ServerResponse><result type=\"List\"><AvatarType>1</AvatarType>",
            );
            for field in fields {
                let key = field["encoded"].as_str().unwrap();
                let value = field["value"].as_str().unwrap();
                assert!(
                    !value.contains(['<', '>', '&']),
                    "{name}: {key} carries a character a text node cannot hold raw"
                );
                document.push_str(&format!("<{key}>{value}</{key}>"));
            }
            document.push_str("</result></ServerResponse>");

            let reply = ferroan_http::parse_xml_response(&document).unwrap_or_else(|error| {
                panic!("{name}: the recorded document will not parse: {error}")
            });
            let stored = parse_appearance(&reply).unwrap_or_else(|error| {
                panic!("{name}: the recorded document is refused: {error}")
            });
            assert_eq!(
                stored.wearables.len(),
                case["read_len"].as_u64().unwrap() as usize,
                "{name}: the width the pin read back"
            );
            assert_eq!(
                stored_rows(&stored.wearables),
                recorded_rows(&case["read"]),
                "{name}: the rows the pin read back"
            );
            assert_eq!(
                stored.height,
                Some(
                    case["height"]
                        .as_str()
                        .unwrap()
                        .parse::<f32>()
                        .unwrap_or_else(|error| panic!(
                            "{name}: the recorded height will not read: {error}"
                        ))
                ),
                "{name}: the height the pin read back"
            );
        }
        assert!(
            escaped > 0,
            "no case in the recording carries a key the service escapes, so nothing here witnesses the round trip"
        );
    }

    /// A stub `/avatar` endpoint answering every `getavatar` with `reply`, so a
    /// case can drive the login read's failure and tell it apart from the two
    /// answers that are not one.
    async fn spawn_avatar_stub(reply: &'static str) -> (String, tokio::task::JoinHandle<()>) {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = socket.local_addr().unwrap().port();
        let app = axum::Router::new().route(
            "/avatar",
            axum::routing::post(move || async move { reply.to_owned() }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        (format!("http://127.0.0.1:{port}"), task)
    }

    /// A reply with no record in it: the shape `AvatarServerPostHandler`
    /// answers when the service holds no row, and the shape a transport failure
    /// leaves the connector with (`AvatarServicesConnector.cs` 99–137 answers a
    /// failed call with `null` the same way).
    const NO_RECORD: &str =
        "<?xml version=\"1.0\"?><ServerResponse><note>1</note></ServerResponse>";

    /// A record that reads and carries no `_ap_` key: the resident has worn
    /// nothing, which is an answer and not a failure.
    const NO_ROWS: &str = "<ServerResponse><result type=\"List\"><AvatarType>1</AvatarType></result></ServerResponse>";

    /// A failed login read leaves the rows `None`, and `None` is not an empty list
    /// (Q571g's third FIX). The look keeps the constructor appearance, as C#
    /// keeps the appearance a null row leaves, but the rows are unknown: the
    /// service did not say the resident wears nothing, it did not answer. The
    /// presence the arrival builds from this marks itself unread, and the next
    /// appearance save then leaves the resident's stored rows alone instead of
    /// replacing them with a list nobody read
    /// (`AvatarService.SetAvatar` deletes every row the written appearance does
    /// not carry, `AvatarService.cs` 112 at Pin10 `7dbaf74dd6`).
    #[tokio::test]
    async fn a_failed_login_read_answers_no_rows_rather_than_empty_ones() {
        let (uri, stub) = spawn_avatar_stub(NO_RECORD).await;

        let (wire, stored) = load(&uri, AGENT, "Wearer", "One").await;
        stub.abort();

        assert!(
            stored.attachments.is_none(),
            "the read failed, so nothing was read"
        );
        assert_eq!(wire.agent_id, AGENT, "the login is not refused on it");
    }

    /// A record that reads and carries no `_ap_` key is the other answer: the
    /// resident wears nothing, the presence wears nothing, and the save writes
    /// the empty set the pin's write writes.
    #[tokio::test]
    async fn a_read_that_answers_no_rows_is_an_empty_list() {
        let (uri, stub) = spawn_avatar_stub(NO_ROWS).await;

        let (_wire, stored) = load(&uri, AGENT, "Wearer", "One").await;
        stub.abort();

        assert_eq!(stored.attachments.as_deref(), Some(&[][..]));
    }

    /// No service configured is not a third answer at all: the leg returns before
    /// it fetches, so no read happened and the `None` a failed read leaves is the
    /// honest answer for it too. The constructor appearance is the whole of what
    /// the resident wears, and [`login_attachments`] projects it either way.
    ///
    /// Q899's review FIX 1 is why the two legs now answer alike. The leg used to
    /// set `Some(vec![])` — "the service was asked and said nothing" — and the
    /// frame took that for an answer: it drained the empty list into the
    /// presence's model, marked the model read, and both owner copy doors then
    /// substituted the empty model for the admitted records the look carried. A
    /// grid with no avatar-service URI seated an owner whose admitted attachments
    /// were gone from the list both doors read, and the next save wrote an empty
    /// outfit over them.
    #[tokio::test]
    async fn an_empty_uri_answers_the_constructor_appearance_and_no_rows() {
        let (_wire, stored) = load("", AGENT, "Wearer", "One").await;

        assert!(
            stored.attachments.is_none(),
            "nothing was asked, so nothing was read: `None` and not the empty list \
             an answered read leaves"
        );
    }
}
