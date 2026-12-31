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
//   Source/OpenSim.Region.CoreModules/Avatar/AvatarFactory/AvatarFactoryModule.cs
//     (SaveAppearance 884, SetAppearanceAssets 940)
//   Source/OpenSim.Services.Connectors/Avatar/AvatarServicesConnector.cs
//     (SetAppearance 93, SetAvatar 142, the `setavatar` form)
//   Source/OpenSim.Services.Interfaces/IAvatarService.cs (AvatarData 139,
//     ToKeyValuePairs, ToAvatarAppearance)
//   Source/OpenSim.Framework/AvatarAppearance.cs (the merge Q887 lands:
//     AppendAttachment 582, ReplaceAttachment 607, SetAttachment 634 and
//     DetachAttachment 724, at Pin10 7dbaf74dd6)
//   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
//     (AvatarFactoryModule.cs, AvatarServicesConnector.cs, IAvatarService.cs
//      and AvatarServerPostHandler.cs — the reply forms the tests below
//      drive — are byte-identical at Pin10 7dbaf74dd6, verified 9 December
//      2026; the connector's `setavatar`/`getavatar` forms and the reply
//      acceptance are observed at Pin10 by fixtures/avatar/connector.json,
//      recorded by `cargo xtask avatar connector-generate`)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's appearance save worker (Q52, P2.3c2).
//!
//! One task drains the save channel the frame's appearance timer fills, the way
//! `take_drive` drains the copy channel. Each job is one agent's deferred row
//! write (`SaveAppearance`): the worker re-reads the stored appearance
//! (`getavatar`), replaces its visual parameters, its height and its attachment
//! rows with the values the save fired on, and writes the row back through
//! `setavatar` (`AvatarServicesConnector.SetAvatar`'s form).
//!
//! C# resolves the `ScenePresence` when the timer fires and saves the appearance
//! it holds, resolving each worn item's asset id through the inventory service
//! first (`SetAppearanceAssets`). Ferroan keeps no per-agent wearable record, so
//! it reads the stored row at save time instead; for the default wearable set
//! the inventory resolution changes nothing, and the row it writes is the row C#
//! writes. The two flows part company when the presence's outfit differs from
//! the stored row — an agent who changed outfit on a C# region and teleported
//! here — and D171 records that gap and the rest of the appearance path's
//! unported pin behaviour.
//!
//! The attachments are the one part of the appearance the job carries rather
//! than reads, because the service's write replaces the stored rows instead of
//! adding to them: `AvatarService.SetAvatar` deletes every appearance row the
//! new appearance does not have
//! (`Source/OpenSim.Services.AvatarService/AvatarService.cs` 92 at Pin10
//! `7dbaf74dd6`, the delete at 112), so the rows the wearer has on travel on the
//! job and the ones a stored row holds but the presence does not are deleted, as
//! they are on the pin. A job carrying `None` instead is the one exception: the
//! frame never read that presence's rows — the login `getavatar` failed — so the
//! rows this worker read above are the only ones that know what the resident
//! wears, and they stand (Q571g). A failed read or write is logged and the worker
//! keeps draining, as C# ignores the `SetAppearance` result. Shutdown abandons a
//! write in flight, as it abandons a take copy.
//!
//! Standing is the right answer to a save nothing changed and the wrong one to a
//! save that did (Q887): a wear made after the failed read lives in the presence's
//! model and nowhere this worker can reach, so the job also carries the explicit
//! changes the wearer made — one per wear and per take-off, in order — and this
//! worker merges them into the rows it read back before it writes. The pin needs
//! no merge, because `SaveAppearance` persists the same appearance object
//! `ShowAttachInUserInventory` already wrote (`AvatarFactoryModule.cs` 923 over
//! `AttachmentsModule.cs` 1414); the merge is the price of Ferroan reading the row
//! back instead of holding one per agent. A job carrying neither a list nor a
//! change — the look-only save on a presence whose rows were never read — goes on
//! preserving the stored rows, as Q571g made it.

use std::collections::BTreeMap;

use ferroan_http::{Field, FieldMap};
use ferroan_scene::AttachmentChange;
use ferroan_scene::set_appearance::{AppearanceSave, WornAttachment};
use ferroan_services::avatar::{AppearanceItem, AvatarAppearance, AvatarData};
use ferroan_services::parse_i32;

use crate::grid::{GridError, service_fields, service_form};

/// One save job that could not be written. The worker logs it and continues.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error(transparent)]
    Http(#[from] GridError),
    #[error("avatar service reply has no appearance record")]
    Record,
    #[error("avatar service refused the row")]
    Refused,
}

/// Spawn the save worker. It drains `inbox` until the frame drops its sender,
/// then stops.
pub fn spawn(
    inbox: tokio::sync::mpsc::Receiver<AppearanceSave>,
    uri: String,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run(inbox, uri).await })
}

async fn run(mut inbox: tokio::sync::mpsc::Receiver<AppearanceSave>, uri: String) {
    while let Some(job) = inbox.recv().await {
        if let Err(error) = save(&uri, &job).await {
            tracing::warn!("ferroan-region: appearance save for {}: {error}", job.agent);
        }
    }
}

/// `SaveAppearance` for one agent: read the stored row, apply the change, write
/// it back. The endpoint is the same `/avatar` the login `getavatar` uses.
async fn save(uri: &str, job: &AppearanceSave) -> Result<(), SaveError> {
    let endpoint = format!("{}/avatar", uri.trim_end_matches('/'));
    let mut appearance = stored(&endpoint, job.agent).await?;
    appearance.visual_params = job.visual_params.clone();
    appearance.height = job.height;
    // `m_scene.AvatarService.SetAppearance(id, sp.Appearance)` (923): the
    // presence's own worn rows, which replace what the stored row holds. The
    // service deletes every row the written appearance does not carry
    // (`AvatarService.SetAvatar` 92, the delete at 112), so an agent who took an
    // attachment off loses it here and one who put it on keeps it, as on the
    // pin. `None` is a presence whose rows were never read (Q571g) — the login
    // `getavatar` failed and the frame had nothing to wear — and the read above
    // is then the only thing that knows what the resident wears, so the stored
    // rows stand and this write replaces the look alone.
    //
    // Q887: standing is not the whole of that answer. A wear made after the
    // failed read is in the presence's model and not in the rows read above, so
    // the job carries the explicit changes the wearer made beside the `None`, and
    // they are merged into the rows read back before the write. A job carrying
    // neither — the look-only save on an unread presence — goes on preserving
    // them, as Q571g made it.
    if let Some(rows) = &job.attachments {
        appearance.attachments = attachment_rows(rows);
    } else if !job.changes.is_empty() {
        apply_changes(&mut appearance.attachments, &job.changes);
    }
    let data = AvatarData::from_appearance(&appearance).map_err(|_| SaveError::Record)?;
    let mut fields = service_fields("setavatar");
    fields.insert("UserID".into(), Field::Str(job.agent.to_string()));
    fields.insert(
        "AvatarType".into(),
        Field::Str(data.avatar_type.to_string()),
    );
    for (name, value) in &data.fields {
        fields.insert(name.clone(), Field::Str(value.clone()));
    }
    let reply = service_form(&endpoint, &fields).await?;
    // The connector's own acceptance (`AvatarServicesConnector.SetAvatar`):
    // the reply's `result` equals `success` ignoring case. A missing field, an
    // empty reply or a transport failure returns false there, and each is
    // `Refused` here for the worker to log. The handler's forms are
    // `<result>Success</result>` / `<result>Failure</result>`
    // (`AvatarServerPostHandler`'s `SuccessResult`/`FailureResult`); the tests
    // below drive both over a stub endpoint.
    match reply.get("result") {
        Some(Field::Str(result)) if result.eq_ignore_ascii_case("success") => Ok(()),
        _ => Err(SaveError::Refused),
    }
}

/// The presence's worn rows as the appearance record holds them, grouped by
/// point the way `IAvatarService.ToKeyValuePairs` groups them (258–271 at Pin10)
/// before it writes one `_ap_<point>` row per point. The order inside a point is
/// the presence's own — `GetAttachments` (568–580) walks the point keys in order
/// and each list in insertion order — and the write emits it in that order,
/// because the service's reader appends (`AvatarAppearance.SetAttachment(point |
/// 0x80, …)` 411) and so a list's order is the order the avatar wears them in.
///
/// The asset is nil on every row the row can carry: `_ap_` holds item ids only,
/// and the pin's own reader answers the asset back as `UUID.Zero` (411), which
/// is what [`AppearanceItem`] holds here too.
fn attachment_rows(rows: &[WornAttachment]) -> BTreeMap<i32, Vec<AppearanceItem>> {
    let mut points: BTreeMap<i32, Vec<AppearanceItem>> = BTreeMap::new();
    for row in rows {
        points.entry(row.point).or_default().push(AppearanceItem {
            item: row.item,
            asset: uuid::Uuid::nil(),
        });
    }
    points
}

/// `AvatarAppearance.SetAttachment`'s append bit (675), which the change carries
/// in the point exactly as the write was given. `ferroan_scene::attachments`
/// keeps its own copy crate-private, so the merge names the bit here with its
/// citation rather than widening that module for one caller in another crate.
const APPEND_BIT: i32 = 0x80;
/// The mask `SetAttachment` strips the append bit with (661, 678), which recovers
/// the key the pin's reader writes the row under — it ORs the same bit back on
/// (`IAvatarService.cs` 411, `appearance.SetAttachment(point | 0x80, …)`), and
/// the reader before it clears the point's whole list through 646.
const POINT_MASK: i32 = 0x7F;

/// The explicit changes a presence made while its stored rows were unknown
/// (Q887), applied to the rows this worker read back.
///
/// The rules are `AvatarAppearance`'s own, run in the order the wearer made the
/// changes, because the merge has to reach the state the presence's model would
/// have reached had it started from these rows — and the pin's own model starts
/// from nothing, which is why Q571g's `None` and this merge are both needed:
/// the pin persists the object 1414 wrote, and Ferroan reads the row back.
///
/// * A wear runs `SetAttachment` (634–688). Its own lift of the record the item
///   already sits at (668–670, which is `DetachAttachment` 724–745 — the FIRST
///   match in key order) comes first, so an item moved from one point to another
///   leaves the point it was on; then the append bit at 675 picks
///   `AppendAttachment` (582–605), which skips a point that already carries the
///   item, or `ReplaceAttachment` (607–617), which drops the point's whole list
///   and leaves the record alone on it. The key is the point with `0x80`
///   stripped either way (678–684). The already-attached refusal at 661–665
///   cannot fire on these rows: the reader answers a stored row's asset back as
///   `UUID.Zero` (`IAvatarService.cs` 411), so the first of that line's two
///   conditions is false and 670's lift runs — which is the lift above.
/// * A take-off runs `DetachAttachment` (724–745) alone, which lifts by item and
///   not by point and takes the point's entry with it once the list runs empty
///   (736–738). The change's own point is not consulted, because the pin's lift
///   consults none; it rides for the readout and for the frame's own record.
///
/// 645–646's zero-item removal is not one of the merge's branches, because no
/// recorded change carries a nil item: the wear path refuses one at 1397–1401
/// before it reaches 1414, and `scene_attachments.rs` 1374–1379 ports that
/// refusal, while a take-off lifts by an item the frame's model never holds as
/// nil because its own reader skips one (`IAvatarService.cs` 409–411, 411 sitting
/// inside the `TryParse`). The reader's clear at 406 is the one nil-item call the
/// pin makes, and it is the login replay's, not a change the wearer made.
///
/// The merge is idempotent, so a second save for the same presence writes the
/// same rows: a wear whose item already sits at its point is skipped by
/// `AppendAttachment` or dropped by `ReplaceAttachment`, and a take-off whose
/// item is gone finds nothing to lift.
fn apply_changes(rows: &mut BTreeMap<i32, Vec<AppearanceItem>>, changes: &[AttachmentChange]) {
    for change in changes {
        // 668–670's lift for a wear, and 859–861's for a take-off.
        lift_item(rows, change.item);
        if !change.worn {
            continue;
        }
        let point = change.point & POINT_MASK;
        if change.point & APPEND_BIT == 0 {
            // 615: `m_attachments[attach.AttachPoint] = new List<…> { attach }`
            // is an indexer store, so the point's whole list is dropped.
            rows.insert(
                point,
                vec![AppearanceItem {
                    item: change.item,
                    asset: uuid::Uuid::nil(),
                }],
            );
        } else {
            let list = rows.entry(point).or_default();
            if !list.iter().any(|prev| prev.item == change.item) {
                list.push(AppearanceItem {
                    item: change.item,
                    asset: uuid::Uuid::nil(),
                });
            }
        }
    }
}

/// `AvatarAppearance.DetachAttachment` (724–745) over the rows this worker read
/// back: the first record in key order whose item matches leaves its list, and
/// the point's entry leaves with it once the list runs empty (736–738). It
/// answers nothing: whether a record was there is the frame's own answer, given
/// when it recorded the change, and the point the record sat at is re-read here
/// because the search and the lift are two borrows of the same map, as
/// `AppearanceAttachments::detach_attachment` makes them in `ferroan-scene`.
///
/// 736–738's removal has no readout, and the pin says why: `AvatarData`'s own
/// constructor builds the `_ap_` keys from `GetAttachments()` keeping only a
/// non-zero item and creating a point's list inside that test
/// (`IAvatarService.cs` 259–271, the guard at 263 and the list at 265–266), so a
/// point left behind holding an empty list posts no `_ap_<point>` key at all —
/// the same form as one taken away, and a later wear at the point reaches the
/// same list through `entry(..).or_default()` either way.
/// `AvatarData::from_appearance`
/// (`crates/ferroan-services/src/avatar/appearance.rs` 325–340, the nil filter
/// at 327 and the `if !ids.is_empty()` at 337) keeps both halves of it. No
/// posted form can tell the two apart, so
/// `a_lift_takes_the_emptied_point_with_it_and_a_later_wear_lands_in_one_list`
/// below runs `apply_changes` over the map itself and reads it back; that is the
/// only witness the branch has.
fn lift_item(rows: &mut BTreeMap<i32, Vec<AppearanceItem>>, item: uuid::Uuid) {
    let Some((&point, _)) = rows
        .iter()
        .find(|(_, list)| list.iter().any(|row| row.item == item))
    else {
        return;
    };
    let Some(list) = rows.get_mut(&point) else {
        return;
    };
    if let Some(index) = list.iter().position(|row| row.item == item) {
        list.remove(index);
    }
    if list.is_empty() {
        rows.remove(&point);
    }
}

/// `GetAvatar` (`AvatarServicesConnector.GetAvatar`) read back as the appearance
/// record. The write replaces the visual parameters, the height and the
/// attachment rows from the job and keeps this row's wearable set and serial.
async fn stored(endpoint: &str, agent: uuid::Uuid) -> Result<AvatarAppearance, SaveError> {
    let mut fields = service_fields("getavatar");
    fields.insert("UserID".into(), Field::Str(agent.to_string()));
    let reply = service_form(endpoint, &fields).await?;
    record(&reply)
}

/// The `result` map of a `getavatar` reply, through the avatar service's own
/// reader so the row Ferroan writes is the row the service stores.
fn record(reply: &FieldMap) -> Result<AvatarAppearance, SaveError> {
    let Some(Field::Map(data)) = reply.get("result") else {
        return Err(SaveError::Record);
    };
    // The reply is outside input, and the pinned handler always carries the
    // field: `AvatarServerPostHandler.GetAvatar` (114) puts
    // `avatar.ToKeyValuePairs()` in the `result` element, and
    // `ToKeyValuePairs` (`IAvatarService.cs` 182) writes `AvatarType`
    // unconditionally — the capture's stored replies carry
    // `<AvatarType>1</AvatarType>`. C#'s own reader is lenient (165–166:
    // an absent field keeps the default, an unparseable value is zeroed by
    // `Int32.TryParse`), but C# never writes a read-back `AvatarType` — its
    // writer builds from the appearance and sets 1 (215) — so no pinned
    // behaviour backs a default here, and writing one back would corrupt the
    // stored row. A missing or unparseable `AvatarType` therefore fails the
    // save (`SaveError::Record`, which `run` logs). The parse is the pin's
    // `Int32.TryParse` itself (`ferroan_services::parse_i32`): it strips the
    // edges .NET's integer parsers strip — the whitespace U+0009 through
    // U+000D and U+0020, then trailing NULs, then the whitespace again — and
    // no others, so a value padded with the Unicode whitespace .NET refuses
    // (`char::is_whitespace` counts it, the parsers do not) fails the save
    // rather than being trimmed and written back.
    let avatar_type = match data.get("AvatarType") {
        Some(field) => parse_i32(&field_text(field)?).ok_or(SaveError::Record)?,
        None => return Err(SaveError::Record),
    };
    let mut fields = Vec::with_capacity(data.len());
    for (name, field) in data {
        if name == "AvatarType" {
            continue;
        }
        fields.push((name.clone(), field_text(field)?));
    }
    let data = AvatarData {
        avatar_type,
        fields,
    };
    data.to_appearance()
        .map_err(|_| SaveError::Record)?
        .ok_or(SaveError::Record)
}

fn field_text(field: &Field) -> Result<String, SaveError> {
    match field {
        Field::Str(text) => Ok(text.clone()),
        Field::Int(number) => Ok(number.to_string()),
        Field::Uuid(text) => Ok(text.clone()),
        _ => Err(SaveError::Record),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `result` map a `getavatar` reply carries is read back as the
    /// record. A constructed reply: the two wearable rows carry the pinned
    /// `DEFAULT_BODY_ITEM`/`DEFAULT_SKIN_ITEM` pairs (`AvatarWearable.cs`
    /// 78–85), and the `VisualParams` list is a short synthetic one — the
    /// pinned default (`SetDefaultParams`) is the long array
    /// `ferroan_types::DEFAULT_VISUAL_PARAMS` carries, which the
    /// connector-capture test in `fixtures/avatar/connector.json` exercises
    /// for real.
    #[test]
    fn a_getavatar_reply_reads_as_the_stored_record() {
        let reply: FieldMap = FieldMap::from([(
            "result".into(),
            Field::Map(FieldMap::from_iter([
                ("AvatarType".into(), Field::Str("1".into())),
                ("Serial".into(), Field::Str("0".into())),
                ("AvatarHeight".into(), Field::Str("1.9".into())),
                (
                    "VisualParams".into(),
                    Field::Str("128,128,128,64,32,16,8,4,2,1,0,0,0,0,0,0,0,0,0,0,0".into()),
                ),
                (
                    "Wearable 0:0".into(),
                    Field::Str(
                        "66c41e39-38f9-f75a-024e-585989bfaba9:66c41e39-38f9-f75a-024e-585989bfab73"
                            .into(),
                    ),
                ),
            ])),
        )]);
        let appearance = record(&reply).unwrap();
        assert_eq!(appearance.serial, 0);
        assert_eq!(appearance.height, 1.9);
        assert_eq!(appearance.wearables[0].items().len(), 1);
        assert!(!appearance.visual_params.is_empty());
    }

    /// A reply with no `result` map, one the service cannot read, or a row
    /// whose `AvatarType` is unparseable or absent is a record error the
    /// worker logs; it never panics on the reply, and it never writes a
    /// default `AvatarType` back into the stored row.
    #[test]
    fn a_malformed_reply_is_a_record_error() {
        let empty: FieldMap = FieldMap::new();
        assert!(matches!(record(&empty), Err(SaveError::Record)));
        let null: FieldMap = FieldMap::from([("result".into(), Field::Null)]);
        assert!(matches!(record(&null), Err(SaveError::Record)));
        let row = |avatar_type: Option<Field>| {
            let mut data = FieldMap::from([
                ("Serial".into(), Field::Str("0".into())),
                ("AvatarHeight".into(), Field::Str("1.9".into())),
            ]);
            if let Some(field) = avatar_type {
                data.insert("AvatarType".into(), field);
            }
            FieldMap::from([("result".into(), Field::Map(data))])
        };
        assert!(matches!(
            record(&row(Some(Field::Str("one".into())))),
            Err(SaveError::Record)
        ));
        assert!(matches!(record(&row(None)), Err(SaveError::Record)));
    }

    /// The pin's `Int32.TryParse` edges decide what counts as unparseable:
    /// the ASCII-space padding and the trailing NUL parse here as they parse
    /// there (probed on .NET 10, `crates/ferroan-services/src/dotnet.rs`),
    /// and a value padded with the Unicode whitespace .NET's integer parsers
    /// refuse fails the save instead of being trimmed and written back.
    #[test]
    fn the_avatar_type_parse_uses_the_pinned_int32_edges() {
        let reply = |avatar_type: &str| -> FieldMap {
            FieldMap::from([(
                "result".into(),
                Field::Map(FieldMap::from_iter([
                    ("AvatarType".into(), Field::Str(avatar_type.to_owned())),
                    ("Serial".into(), Field::Str("0".into())),
                ])),
            )])
        };
        for ok in [" 1 ", "\t1\r\n", "1\0", "0001"] {
            assert!(
                record(&reply(ok)).is_ok(),
                "{ok:?}: the pin parses it, so the save must continue"
            );
        }
        for refused in ["1\u{a0}", "\u{a0}1", "1\u{200b}", "\0 1", "1,024"] {
            assert!(
                matches!(record(&reply(refused)), Err(SaveError::Record)),
                "{refused:?}: the pin refuses it, so the save must fail"
            );
        }
    }

    use std::sync::{Arc, Mutex};

    /// The two `setavatar` reply forms the pinned handler writes:
    /// `AvatarServerPostHandler.SuccessResult` (224) and `FailureResult` (246),
    /// both `Util.DocToBytes` of a `<ServerResponse><result>…</result>` document
    /// — the same bytes `ferroan-services`' `griduser::wire` SUCCESS_XML and
    /// FAILURE_XML carry. The connector accepts only `result` equal to `success`
    /// ignoring case (AvatarServicesConnector.cs 170), so `Success` passes and
    /// `Failure` does not.
    const SUCCESS_XML: &str =
        "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <result>Success</result>\n</ServerResponse>";
    const FAILURE_XML: &str =
        "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <result>Failure</result>\n</ServerResponse>";

    /// The agents the stub answers for: the write succeeds, the write is
    /// refused, the write carries no `result` field, the read carries no
    /// record, and the read carries an unreadable `AvatarType`.
    const WRITTEN: u128 = 101;
    const REFUSED: u128 = 102;
    const RESULTLESS: u128 = 103;
    const UNREADABLE: u128 = 104;
    const BAD_TYPE: u128 = 105;
    /// The agent whose stored row carries an attachment the wearer has taken
    /// off and whose job carries one they have put on (Q571g's first FIX).
    const WORN: u128 = 106;
    /// The agent whose stored row carries an attachment and whose job carries no
    /// list at all, because the login read failed (Q571g's third FIX).
    const UNREAD: u128 = 107;

    /// One inventory item id of an attachment row, in the `00000000-0000-4000-
    /// 8000-…` shape `fixtures/avatar/appearance.json`'s write cases use.
    fn worn_id(n: u128) -> uuid::Uuid {
        uuid::Uuid::from_u128(0x5711_0000_0000_4000_8000_0000_0000_0000 | n)
    }

    /// A constructed stored row the stub reads back for the failure-path
    /// tests, in the wire form the pinned C# writes:
    /// `AvatarServerPostHandler.GetAvatar` puts `avatar.ToKeyValuePairs()` in
    /// a `result` element typed `List`, and `ServerUtils.BuildXmlData` (441)
    /// encodes every element name with `XmlConvert.EncodeLocalName`, so the
    /// space and colon of `Wearable 0:0` travel as `_x0020_` and `_x003a_` —
    /// the escaping `parse_xml_response` decodes back. Its row content is
    /// synthetic; the pinned-form test serves the capture's `stored_reply`
    /// instead, and `fixtures/avatar/connector.json` is the reference for the
    /// row's real shape.
    const STORED_XML: &str = concat!(
        "<?xml version=\"1.0\"?><ServerResponse><result type=\"List\">",
        "<AvatarType>1</AvatarType><Serial>0</Serial><AvatarHeight>1.9</AvatarHeight>",
        "<VisualParams>128,128,128,64,32,16,8,4,2,1,0,0,0,0,0,0,0,0,0,0,0</VisualParams>",
        "<Wearable_x0020_0_x003a_0>66c41e39-38f9-f75a-024e-585989bfaba9:66c41e39-38f9-f75a-024e-585989bfab73</Wearable_x0020_0_x003a_0>",
        "<Wearable_x0020_1_x003a_0>77c41e39-38f9-f75a-024e-585989bfabc9:77c41e39-38f9-f75a-024e-585989bbabbb</Wearable_x0020_1_x003a_0>",
        "</result></ServerResponse>"
    );

    /// A reply with no `result` field: the connector logs "does not contain
    /// result field" and returns false (AvatarServicesConnector.cs 168..177).
    const NO_RESULT_XML: &str =
        "<?xml version=\"1.0\"?><ServerResponse><note>1</note></ServerResponse>";

    /// The stub `/avatar` endpoint's state.
    #[derive(Default)]
    struct Stub {
        /// The `setavatar` forms received, decoded, in arrival order.
        posts: Vec<Vec<(String, String)>>,
        /// The `getavatar` forms received, decoded, in arrival order.
        reads: Vec<Vec<(String, String)>>,
        /// The agents whose `setavatar` reply is the failure form.
        refuse: Vec<String>,
        /// The agents whose `setavatar` reply carries no `result` field.
        resultless: Vec<String>,
        /// The agents whose `getavatar` reply carries no record.
        unreadable: Vec<String>,
        /// The `getavatar` reply the pinned-form test serves instead of
        /// `STORED_XML`: the capture's `stored_reply`.
        stored_reply: Option<String>,
        /// The `setavatar` reply it serves instead of the built-in forms: the
        /// capture's `write_reply`.
        write_reply: Option<String>,
    }

    /// A stub avatar service on loopback. `getavatar` reads back
    /// `STORED_XML` (or the `stored_reply` override the pinned-form test
    /// supplies), except for an `unreadable` agent. `setavatar` is recorded —
    /// with its form — and answered with the pinned reply forms,
    /// `SUCCESS_XML`/`FAILURE_XML` (or the `write_reply` override), the
    /// `Util.DocToBytes` of `<result>Success</result>` / `<result>Failure</result>`
    /// that `AvatarServerPostHandler`'s `SuccessResult` (224) and
    /// `FailureResult` (246) build, and that the connector accepts at
    /// `AvatarServicesConnector.cs` 170 (`result.ToString().ToLower() ==
    /// "success"`). Returns the base uri, the shared state and the serve task.
    async fn spawn_stub(stub: Stub) -> (String, Arc<Mutex<Stub>>, tokio::task::JoinHandle<()>) {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = socket.local_addr().unwrap().port();
        let stub = Arc::new(Mutex::new(stub));
        let handler_state = Arc::clone(&stub);
        let app = axum::Router::new().route(
            "/avatar",
            axum::routing::post(move |body: String| {
                let stub = Arc::clone(&handler_state);
                async move {
                    let fields = form_fields(&body);
                    let value = |name: &str| {
                        fields
                            .iter()
                            .find(|(key, _)| key == name)
                            .map(|(_, value)| value.clone())
                            .unwrap_or_default()
                    };
                    let mut state = stub.lock().unwrap_or_else(|poison| poison.into_inner());
                    match value("METHOD").as_str() {
                        "getavatar" => {
                            let unreadable = state
                                .unreadable
                                .iter()
                                .any(|agent| *agent == value("UserID"));
                            state.reads.push(fields);
                            let stored = state.stored_reply.clone();
                            drop(state);
                            if unreadable {
                                NO_RESULT_XML.to_owned()
                            } else {
                                stored.unwrap_or_else(|| STORED_XML.to_owned())
                            }
                        }
                        "setavatar" => {
                            let user = value("UserID");
                            state.posts.push(fields);
                            let refused = state.refuse.contains(&user);
                            let resultless = state.resultless.contains(&user);
                            let write = state.write_reply.clone();
                            drop(state);
                            if refused {
                                FAILURE_XML.to_owned()
                            } else if resultless {
                                NO_RESULT_XML.to_owned()
                            } else {
                                write.unwrap_or_else(|| SUCCESS_XML.to_owned())
                            }
                        }
                        _ => NO_RESULT_XML.to_owned(),
                    }
                }
            }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        (format!("http://127.0.0.1:{port}"), stub, task)
    }

    /// The percent-decoded form fields of a posted body: `build_query_string`
    /// writes `+` for a space and `%xx` (lowercase) for every other unsafe byte.
    fn form_fields(body: &str) -> Vec<(String, String)> {
        body.split('&')
            .filter(|pair| !pair.is_empty())
            .map(|pair| {
                let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
                (decode_form(name), decode_form(value))
            })
            .collect()
    }

    fn decode_form(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut index = 0;
        while index < bytes.len() {
            match bytes[index] {
                b'+' => {
                    out.push(b' ');
                    index += 1;
                }
                b'%' if index + 3 <= bytes.len() => {
                    let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap();
                    out.push(u8::from_str_radix(hex, 16).unwrap());
                    index += 3;
                }
                byte => {
                    out.push(byte);
                    index += 1;
                }
            }
        }
        String::from_utf8(out).unwrap()
    }

    /// The `fixtures/avatar/connector.json` capture, with its pin: the
    /// recorded forms, replies and rows the pinned connector ran against the
    /// pinned Robust avatar service.
    fn connector_fixture() -> serde_json::Value {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/avatar/connector.json"
        );
        let fixture: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(
            fixture["pin"],
            ferroan_http::REFERENCE_TRANQUILLITY_REVISION
        );
        fixture
    }

    /// A recorded form's `fields` as ordered (name, value) pairs.
    fn pairs(value: &serde_json::Value) -> Vec<(String, String)> {
        value
            .as_array()
            .expect("a recorded form's fields")
            .iter()
            .map(|pair| {
                (
                    pair[0].as_str().expect("a field name").to_owned(),
                    pair[1].as_str().expect("a field value").to_owned(),
                )
            })
            .collect()
    }

    /// `save()` posts the `setavatar` form the pinned connector posts
    /// (`AvatarServicesConnector.cs` 142: VERSIONMIN, VERSIONMAX, METHOD,
    /// UserID, then the row's key-value pairs), field for field, in the
    /// connector's order and count, and takes its `Success` reply.
    ///
    /// The expectations are the reference's, not this run's: the stub serves
    /// the capture's `stored_reply` and `write_reply`, and the worker's read
    /// and write forms must equal the capture's `read_form` and `write_form`
    /// exactly. The capture is recorded by `cargo xtask avatar
    /// connector-generate`: the pinned `AvatarServicesConnector`, pointed at
    /// a recording handler in front of the pinned Robust avatar service
    /// (`AvatarServerPostHandler` + `AvatarService` + the SQLite plugin) at
    /// Pin10 `7dbaf74dd6`, runs the deferred-save scenario end to end — seed
    /// the row, read it back, apply the packet's visual parameters and size,
    /// write it back, read it back — so the stored wearable rows, the default
    /// slots C#'s `ToAvatarAppearance` fills, the field count and the reply
    /// bytes are all the pinned C#'s own. A worker that wrote a form the
    /// pinned service would reject, or one that dropped or added a field,
    /// diverges from the capture and fails here. The capture's fifth step, the
    /// read-back after the write, is not consulted here: every value an
    /// assertion on it could take is already pinned by those exact comparisons,
    /// and `the_capture_stores_the_job_it_records` checks that row against the
    /// job on its own terms. The two scenarios differ:
    /// "partial" stores only the two default wearable rows, so the form must
    /// carry the HAIR and EYES defaults C# fills into the empty slots;
    /// "defaults" stores the whole default appearance, so every stored row
    /// must survive and no slot be filled.
    #[tokio::test]
    async fn a_save_posts_the_pinned_setavatar_form_and_takes_success() {
        let fixture = connector_fixture();
        let scenarios = fixture["scenarios"].as_array().expect("the scenarios");
        assert_eq!(scenarios.len(), 2, "two recorded scenarios");
        for scenario in scenarios {
            let name = scenario["name"].as_str().expect("a scenario name");
            assert_eq!(
                scenario["write_accepted"],
                serde_json::json!(true),
                "{name}: the pinned service did not accept its own captured form"
            );
            let agent = uuid::Uuid::parse_str(scenario["agent"].as_str().expect("the agent"))
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            let job = AppearanceSave {
                agent,
                visual_params: scenario["job"]["visual_params"]
                    .as_array()
                    .expect("the job's visual parameters")
                    .iter()
                    .map(|value| value.as_u64().expect("a parameter byte") as u8)
                    .collect(),
                height: scenario["job"]["height"]
                    .as_f64()
                    .expect("the job's height") as f32,
                // Neither recorded scenario wears an attachment, so neither
                // its stored reply nor its write form carries an `_ap_` row
                // and the job has read them and none to hand on. Neither job
                // carries a change either: a presence whose rows were read
                // records none (Q887).
                attachments: Some(Vec::new()),
                changes: Vec::new(),
            };
            let stub = Stub {
                stored_reply: Some(
                    scenario["stored_reply"]
                        .as_str()
                        .expect("the captured stored reply")
                        .to_owned(),
                ),
                write_reply: Some(
                    scenario["write_reply"]
                        .as_str()
                        .expect("the captured write reply")
                        .to_owned(),
                ),
                ..Default::default()
            };
            let (uri, stub, task) = spawn_stub(stub).await;
            save(&uri, &job)
                .await
                .unwrap_or_else(|error| panic!("{name}: the save failed: {error}"));
            task.abort();

            let state = stub.lock().unwrap_or_else(|poison| poison.into_inner());
            assert_eq!(state.reads.len(), 1, "{name}: one read arrives");
            assert_eq!(state.posts.len(), 1, "{name}: one write arrives");
            assert_eq!(
                state.reads[0],
                pairs(&scenario["read_form"]["fields"]),
                "{name}: the getavatar form differs from the connector's"
            );
            let write = &scenario["write_form"];
            assert_eq!(
                write["method"].as_str(),
                Some("setavatar"),
                "{name}: the capture's write form is not a setavatar"
            );
            assert_eq!(
                state.posts[0].len(),
                write["count"].as_u64().expect("the count") as usize,
                "{name}: the form count differs from the connector's"
            );
            assert_eq!(
                state.posts[0],
                pairs(&write["fields"]),
                "{name}: the setavatar form differs from the connector's"
            );
            // The capture's fifth step — the row the pinned service read back
            // after the write — is deliberately not consulted here. Every value
            // an assertion on it could take is already pinned by the two exact
            // comparisons above, so such an assertion cannot fail for anything
            // `save()` does; `the_capture_stores_the_job_it_records` below checks
            // that row on its own terms, against the job.
        }
    }

    /// The capture's own consistency, not the worker's: the row the pinned
    /// service read back after the write carries the job's height and visual
    /// parameters. This test cannot fail for anything `save()` does, and that is
    /// its purpose — a regenerated capture that recorded the read before the
    /// write, or from another agent, fails here instead of leaving the test above
    /// to pass against a row that never happened. Numeric rather than textual,
    /// because `1.95` and `1.950` are the same height and a string comparison
    /// would call them different.
    #[test]
    fn the_capture_stores_the_job_it_records() {
        let fixture = connector_fixture();
        let scenarios = fixture["scenarios"].as_array().expect("the scenarios");
        assert_eq!(scenarios.len(), 2, "two recorded scenarios");
        for scenario in scenarios {
            let name = scenario["name"].as_str().expect("a scenario name");
            let reply = ferroan_http::parse_xml_response(
                scenario["stored_after_reply"]
                    .as_str()
                    .expect("the captured stored-after reply"),
            )
            .unwrap_or_else(|error| panic!("{name}: {error}"));
            let result = match reply.get("result") {
                Some(Field::Map(map)) => map,
                other => panic!("{name}: the stored-after reply has no result map: {other:?}"),
            };
            let stored = |field: &str| match result.get(field) {
                Some(Field::Str(text)) => text.as_str(),
                other => panic!("{name}: the stored row has no readable {field}: {other:?}"),
            };
            let stored_height = stored("AvatarHeight")
                .parse::<f64>()
                .unwrap_or_else(|error| panic!("{name}: AvatarHeight is not a number: {error}"));
            let job_height = scenario["job"]["height"]
                .as_f64()
                .expect("the job's height");
            assert!(
                (stored_height - job_height).abs() < 1e-6,
                "{name}: the row the service stored is height {stored_height}, not the job's {job_height}"
            );
            let stored_params: Vec<u64> = stored("VisualParams")
                .split(',')
                .map(|part| part.trim().parse::<u64>().ok())
                .collect::<Option<Vec<u64>>>()
                .unwrap_or_else(|| panic!("{name}: VisualParams is not a list of bytes"));
            let job_params: Vec<u64> = scenario["job"]["visual_params"]
                .as_array()
                .expect("the job's visual parameters")
                .iter()
                .map(|value| value.as_u64().expect("a parameter byte"))
                .collect();
            assert_eq!(
                stored_params, job_params,
                "{name}: the row the service stored is not the job's parameters"
            );
        }
    }

    /// The presence's worn rows replace the stored row's, which is what the
    /// pin's write does. `SaveAppearance` hands the service the presence's own
    /// appearance (`AvatarFactoryModule.cs` 923 at Pin10 `7dbaf74dd6`), and
    /// `AvatarService.SetAvatar` deletes every appearance row the written
    /// appearance does not carry
    /// (`Source/OpenSim.Services.AvatarService/AvatarService.cs` 92), because
    /// `ToAvatarAppearance` reads them additively (its own comment at 100–105
    /// names the shirt that has been taken off). So the posted form carries the
    /// job's `_ap_` rows and none of
    /// the stored row's: the item the wearer put on arrives, and the one they
    /// took off is left for the service to delete.
    ///
    /// The rows themselves are the pinned C#'s: `fixtures/avatar/appearance.json`'s
    /// "constructed" write case records `ToKeyValuePairs` (`IAvatarService.cs`
    /// 258–271) writing `_ap_7` as two comma-joined item ids in the presence's
    /// own order and `_ap_3` alone, and
    /// `constructed_appearances_write_the_pin8_rows`
    /// (`crates/ferroan-services/src/avatar/appearance_tests.rs`) holds
    /// `AvatarData::from_appearance` and the service's own stored row to those
    /// bytes. An `_ap_` name needs no `XmlConvert.EncodeLocalName` escape — an
    /// underscore and digits are already legal — so the stub serves the key as
    /// the pinned handler writes it.
    #[tokio::test]
    async fn a_save_writes_the_presence_s_attachment_rows_over_the_stored_ones() {
        let taken_off = worn_id(0xa1);
        let worn = [worn_id(7), worn_id(8)];
        let stored = STORED_XML.replace(
            "</result></ServerResponse>",
            &format!("<_ap_5>{taken_off}</_ap_5></result></ServerResponse>"),
        );
        let job = AppearanceSave {
            agent: uuid::Uuid::from_u128(WORN),
            visual_params: vec![9, 8, 7],
            height: 1.95,
            // Two rows at one point, in the presence's own order, as
            // `GetAttachments` (568–580) hands them and `ToKeyValuePairs`
            // writes them.
            attachments: Some(
                worn.iter()
                    .map(|item| WornAttachment {
                        point: 7,
                        item: *item,
                    })
                    .collect(),
            ),
            changes: Vec::new(),
        };
        let stub = Stub {
            stored_reply: Some(stored),
            ..Default::default()
        };
        let (uri, stub, task) = spawn_stub(stub).await;
        save(&uri, &job).await.expect("the write is accepted");
        task.abort();

        let posts = stub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .posts
            .clone();
        assert_eq!(posts.len(), 1, "one write arrives");
        let field = |name: &str| {
            posts[0]
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            field("_ap_7").as_deref(),
            Some(format!("{},{}", worn[0], worn[1]).as_str()),
            "the presence's two rows at one point travel in its own order"
        );
        assert_eq!(
            field("_ap_5"),
            None,
            "the row the wearer took off is not written back, so the service's \
             delete-every-row write removes it"
        );
        assert_eq!(
            field("Wearable 0:0").as_deref(),
            Some("66c41e39-38f9-f75a-024e-585989bfaba9:66c41e39-38f9-f75a-024e-585989bfab73"),
            "the overwrite reaches the attachment rows and not the stored wearable set"
        );
    }

    /// A job carrying `None` keeps the stored rows instead of replacing them
    /// (Q571g's third FIX). `None` is a presence whose rows were never read —
    /// the login `getavatar` failed — so the read this worker makes above is the
    /// only thing that knows what the resident wears, and writing an empty set
    /// over it would take the saved attachments off: the service deletes every
    /// appearance row the written one does not carry (`AvatarService.cs` 112 at
    /// Pin10 `7dbaf74dd6`). The pin has no such write to make, its connector
    /// answering a failed call with `null` (`AvatarServicesConnector.cs` 99–140)
    /// and the appearance never built from it, and it states the same rule for
    /// the wearable half of this same save: an item this region cannot resolve
    /// "is a statement about the inventory lookup, not about what the avatar is
    /// wearing", and the slot keeps the wearable already in it
    /// (`AvatarFactoryModule.cs` 968–985, the rule at 979).
    ///
    /// Q887 keeps this leg exactly as it is and adds the one beside it: a job
    /// carrying `None` **and** a change merges that change into the rows read
    /// back, and a job carrying `None` and no change — the look-only save below,
    /// which is what an unread presence that wore and took nothing off sends —
    /// goes on preserving them.
    #[tokio::test]
    async fn a_save_with_rows_never_read_keeps_the_stored_ones() {
        let held = worn_id(0xb5);
        let stored = STORED_XML.replace(
            "</result></ServerResponse>",
            &format!("<_ap_5>{held}</_ap_5></result></ServerResponse>"),
        );
        let job = AppearanceSave {
            agent: uuid::Uuid::from_u128(UNREAD),
            visual_params: vec![9, 8, 7],
            height: 1.95,
            attachments: None,
            changes: Vec::new(),
        };
        let stub = Stub {
            stored_reply: Some(stored),
            ..Default::default()
        };
        let (uri, stub, task) = spawn_stub(stub).await;
        save(&uri, &job).await.expect("the write is accepted");
        task.abort();

        let posts = stub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .posts
            .clone();
        assert_eq!(posts.len(), 1, "one write arrives");
        let field = |name: &str| {
            posts[0]
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            field("_ap_5").as_deref(),
            Some(held.to_string().as_str()),
            "the stored row stands, because no list was read over it"
        );
        assert_eq!(
            field("VisualParams").as_deref(),
            Some("9,8,7"),
            "and the look the job carries is still written"
        );

        // The read-back is not run here. Q887's review FIX 3 named this exact
        // shape — the posted fields handed to Ferroan's own decoder — as the
        // reason a broken relog path could still pass a closing test, and the
        // decoder is the product under test rather than a witness of it. The
        // look-only save's next login is witnessed instead by
        // `a_failed_login_read_saves_a_wear_a_take_off_and_a_look` in `main.rs`,
        // where a real second admission reads the rows back out of what a real
        // worker wrote and compares them against the pin's own `relog`
        // observation for the same operation.
    }

    /// The saved attachment rows for every operation Q887's deferred save can
    /// make, each one compared against the pin's own observation of it.
    ///
    /// Q887's review FIX 3 named the shape this replaces: these tests built
    /// their jobs by hand, served rows of their own construction and read the
    /// relog back through Ferroan's own decoder, so a worker that wrote the
    /// wrong row — or none — could still pass. Every input and every
    /// expectation here comes from `fixtures/avatar/appearance.json`'s
    /// `operations`, which `cargo xtask avatar appearance-generate` records at
    /// Pin10 `7dbaf74dd6` by running the pin's own reader
    /// (`IAvatarService.ToAvatarAppearance` 398–412) and the pin's own writer
    /// (`AvatarData(AvatarAppearance)` 213–275) over the same stored fields: the
    /// fields the service holds before the operation, the form the write then
    /// persists, and the appearance the next login reads back out of them. The
    /// job is built from the recorded `kind`, `point` and `item` — which are
    /// Ferroan's `AttachmentChange`'s own three fields, the append bit riding in
    /// the point exactly as it does there — and not restated here, so no id or
    /// point exists on only one side of the comparison.
    ///
    /// Three tests went with it, and the coverage they carried is the fixture's:
    /// `a_wear_after_a_failed_read_reaches_the_rows_the_next_login_reads` and
    /// `a_take_off_after_a_failed_read_does_not_come_back_at_the_relog` read the
    /// relog back through the helper `relog`, which handed the posted fields to
    /// Ferroan's own `AvatarData::to_appearance` — the round trip FIX 3 names —
    /// and both operations are recorded here at the pin and walked for real in
    /// `main.rs`; `a_wear_with_no_append_bit_replaces_the_whole_point` is the
    /// fifth operation, "wear replacing the stored item", whose recorded fields
    /// keep only the replacement at `_ap_5` where the stored pair held two
    /// items. The helpers `stored_at_5`, `stored_at_points`, `field_of`,
    /// `relog` and `items_at` went with them, each used by those three alone.
    ///
    /// What is compared is the attachment rows and nothing else. The rest of the
    /// posted form — the wearable slots C# fills into the empty ones, the field
    /// count, the reply bytes — is the connector capture's, compared term for
    /// term by `a_save_posts_the_pinned_setavatar_form_and_takes_success`, and
    /// restating it here would put a second copy of that observation in the
    /// fixture for no new witness.
    ///
    /// The relog is not run here either: it needs a decoder, and the one this
    /// crate has is the product under test. `main.rs`'s
    /// `a_failed_login_read_saves_a_wear_a_take_off_and_a_look` admits a real
    /// second session, lets a real stub serve a real worker's write back, and
    /// compares the rows that arrival reads against the pin's `relog` for the
    /// same operation.
    #[tokio::test]
    async fn the_worker_writes_the_attachment_rows_the_pin_writes_for_each_operation() {
        let fixture = appearance_fixture();
        let operations = fixture["operations"]
            .as_array()
            .expect("the recorded operations");
        assert_eq!(operations.len(), 6, "the six recorded operations");
        for operation in operations {
            let name = operation["name"].as_str().expect("an operation name");
            let kind = operation["kind"].as_str().expect("an operation kind");
            let point = operation["point"].as_i64().expect("an operation point") as i32;
            let item = operation["item"].as_str();
            // The three doors a wearer's packet reaches, as the pin recorded
            // them. A look records no change at all: it is the save an unread
            // presence that wore and took nothing off sends.
            let changes = match kind {
                "wear" => vec![AttachmentChange::worn(point, recorded_item(name, item))],
                "take-off" => vec![AttachmentChange::taken_off(
                    point,
                    recorded_item(name, item),
                )],
                "look" => Vec::new(),
                other => panic!("{name}: no door for the recorded kind {other}"),
            };
            let job = AppearanceSave {
                agent: uuid::Uuid::from_u128(UNREAD),
                visual_params: vec![9, 8, 7],
                height: 1.95,
                attachments: None,
                changes,
            };
            let (uri, stub, task) = spawn_stub(stored_reply(&operation["stored"])).await;
            save(&uri, &job)
                .await
                .unwrap_or_else(|error| panic!("{name}: the write was refused: {error:?}"));
            task.abort();

            let posts = stub
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .posts
                .clone();
            assert_eq!(posts.len(), 1, "{name}: one write arrives");
            // Both directions, because the two take-offs and the look-only save
            // differ from every other operation by a key the pin does not write
            // at all: a row the pin posts must be there with its value, and a
            // row it does not post must not be invented.
            let written = rows_of(&posts[0]);
            let expected = rows_of_object(operation["fields"].as_object().expect("the form"));
            assert_eq!(
                written, expected,
                "{name} ({kind} at {point}): the saved attachment rows"
            );
        }
    }

    /// The `fixtures/avatar/appearance.json` observations, with its pin: what the
    /// pinned reader and the pinned writer do to a set of stored fields.
    fn appearance_fixture() -> serde_json::Value {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/avatar/appearance.json"
        );
        let fixture: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(
            fixture["pin"],
            ferroan_http::REFERENCE_TRANQUILLITY_REVISION
        );
        fixture
    }

    /// The `getavatar` reply the stub serves for one recorded operation: the
    /// stored fields the pin read before it, written the way the pinned handler
    /// writes them — `AvatarServerPostHandler.GetAvatar` puts
    /// `avatar.ToKeyValuePairs()` in a `result` element typed `List`. The rows
    /// are the pin's own and not a Ferroan construction, which is the other half
    /// of what FIX 3 asked for: the read the worker makes is the read the
    /// service makes, over the fields the service was recorded as holding.
    fn stored_reply(stored: &serde_json::Value) -> Stub {
        let mut rows = String::new();
        for pair in stored.as_array().expect("the stored fields") {
            let key = pair[0].as_str().expect("a stored field name");
            let value = pair[1].as_str().expect("a stored field value");
            // `_ap_<point>` and nothing else. The rows are spliced into
            // `STORED_XML` rather than written through
            // `ferroan_http::build_xml_response`, which is the only writer that
            // runs `encode_local_name` over a name, so a recorded key carrying a
            // space or a colon would go out as an invalid element name, the
            // reader's `catch` would answer the empty map and the save would
            // fail on a read that looks like it succeeded. That is the shape
            // `main.rs`'s `stored_avatar_xml` hit and this refuses by name
            // instead.
            assert!(
                key.bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'),
                "{key}: a stored key this reply cannot name without escaping"
            );
            rows.push('<');
            rows.push_str(key);
            rows.push('>');
            rows.push_str(value);
            rows.push_str("</");
            rows.push_str(key);
            rows.push('>');
        }
        Stub {
            stored_reply: Some(STORED_XML.replace(
                "</result></ServerResponse>",
                &format!("{rows}</result></ServerResponse>"),
            )),
            ..Default::default()
        }
    }

    /// One recorded item id, with the operation's name in the panic: an id the
    /// pin could not have parsed would otherwise surface further down as a
    /// comparison against a row nothing wrote.
    fn recorded_item(operation: &str, item: Option<&str>) -> uuid::Uuid {
        let item = item.expect("a wear and a take-off each name an item");
        uuid::Uuid::parse_str(item).unwrap_or_else(|error| {
            panic!("{operation}: the recorded item {item:?} is not a uuid: {error}")
        })
    }

    /// The attachment rows of one posted form, in key order: every `_ap_` key
    /// and its comma-joined ids, which is the whole of what the service stores
    /// about what the avatar wears.
    fn rows_of(post: &[(String, String)]) -> Vec<(String, String)> {
        let mut rows: Vec<(String, String)> = post
            .iter()
            .filter(|(key, _)| key.starts_with("_ap_"))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        rows.sort();
        rows
    }

    /// The same rows read out of one recorded form.
    fn rows_of_object(
        fields: &serde_json::Map<String, serde_json::Value>,
    ) -> Vec<(String, String)> {
        let mut rows: Vec<(String, String)> = fields
            .iter()
            .filter(|(key, _)| key.starts_with("_ap_"))
            .map(|(key, value)| {
                (
                    key.clone(),
                    value.as_str().expect("a recorded row").to_owned(),
                )
            })
            .collect();
        rows.sort();
        rows
    }
    /// The merge's own two rules off the rows map and not off the wire, because
    /// one of them has no readout: a posted form cannot tell a point whose entry
    /// 736–738 took away from one left behind holding an empty list, since the
    /// writer posts no key for an empty list either way. The map can, and this
    /// is the only test that reads it.
    #[test]
    fn a_lift_takes_the_emptied_point_with_it_and_a_later_wear_lands_in_one_list() {
        let held = worn_id(0xb5);
        let put_on = worn_id(0xc1);
        let mut rows = std::collections::BTreeMap::from([(
            5,
            vec![AppearanceItem {
                item: held,
                asset: uuid::Uuid::nil(),
            }],
        )]);

        // The take-off's lift, and 736–738 with it: the last record leaves and
        // so does the point.
        apply_changes(&mut rows, &[AttachmentChange::taken_off(5, held)]);
        assert!(
            rows.is_empty(),
            "736–738 takes the point's entry with the last record"
        );

        // A wear at that point now starts from nothing, and `AppendAttachment`
        // 582–605 creates the point with the record rather than finding a list
        // already there.
        apply_changes(&mut rows, &[AttachmentChange::worn(0x80 | 5, put_on)]);
        assert_eq!(
            rows.get(&5).map(|list| list.len()),
            Some(1),
            "the wear lands in one list, not in two"
        );
        assert_eq!(rows.get(&5).map(|list| list[0].item), Some(put_on));
    }

    /// A refused write (the `Failure` form) and a write reply with no `result`
    /// field are both `Refused`: the connector returns false in either case
    /// (AvatarServicesConnector.cs 168..177) and the worker logs it. The
    /// acceptance is the connector's own — `result` equal to `success`,
    /// compared without regard to case, which the pinned `Success` spelling
    /// passes.
    #[tokio::test]
    async fn a_refused_or_resultless_write_is_a_save_error() {
        let stub = Stub {
            refuse: vec![uuid::Uuid::from_u128(REFUSED).to_string()],
            resultless: vec![uuid::Uuid::from_u128(RESULTLESS).to_string()],
            ..Default::default()
        };
        let (uri, _stub, task) = spawn_stub(stub).await;
        let job = |agent: u128| AppearanceSave {
            agent: uuid::Uuid::from_u128(agent),
            visual_params: vec![9, 8, 7],
            height: 1.95,
            attachments: Some(Vec::new()),
            changes: Vec::new(),
        };
        assert!(matches!(
            save(&uri, &job(REFUSED)).await,
            Err(SaveError::Refused)
        ));
        assert!(matches!(
            save(&uri, &job(RESULTLESS)).await,
            Err(SaveError::Refused)
        ));
        task.abort();
    }

    /// A `getavatar` reply whose `AvatarType` is unparseable or absent fails
    /// the save before any write goes out: the reply is outside input, and
    /// the pinned handler always carries the field (`ToKeyValuePairs`,
    /// `IAvatarService.cs` 182 — the capture's stored replies carry
    /// `<AvatarType>1</AvatarType>`), so a row without a readable one is
    /// corrupt, and writing a default back would replace the stored value
    /// with the worker's guess. The worker logs the error and the row is
    /// left as it is.
    #[tokio::test]
    async fn an_unreadable_avatar_type_fails_the_save_and_posts_nothing() {
        let unparseable =
            STORED_XML.replace("<AvatarType>1</AvatarType>", "<AvatarType>one</AvatarType>");
        let absent = STORED_XML.replace("<AvatarType>1</AvatarType>", "");
        for (name, reply) in [("unparseable", unparseable), ("absent", absent)] {
            let job = AppearanceSave {
                agent: uuid::Uuid::from_u128(BAD_TYPE),
                visual_params: vec![9, 8, 7],
                height: 1.95,
                attachments: Some(Vec::new()),
                changes: Vec::new(),
            };
            let stub = Stub {
                stored_reply: Some(reply),
                ..Default::default()
            };
            let (uri, stub, task) = spawn_stub(stub).await;
            let result = save(&uri, &job).await;
            task.abort();
            assert!(
                matches!(result, Err(SaveError::Record)),
                "{name}: {result:?}"
            );
            let state = stub.lock().unwrap_or_else(|poison| poison.into_inner());
            assert_eq!(state.reads.len(), 1, "{name}: the read arrives");
            assert!(
                state.posts.is_empty(),
                "{name}: no setavatar form is posted"
            );
        }
    }

    /// The worker keeps draining after a failed read or write: a job whose
    /// `getavatar` carries no record and a job whose write is refused are both
    /// logged, and the next job is still written — C# ignores the
    /// `SetAppearance` result and continues.
    #[tokio::test]
    async fn the_worker_keeps_draining_after_a_failed_read_or_write() {
        let stub = Stub {
            unreadable: vec![uuid::Uuid::from_u128(UNREADABLE).to_string()],
            refuse: vec![uuid::Uuid::from_u128(REFUSED).to_string()],
            ..Default::default()
        };
        let (uri, stub, task) = spawn_stub(stub).await;
        let job = |agent: u128| AppearanceSave {
            agent: uuid::Uuid::from_u128(agent),
            visual_params: vec![9, 8, 7],
            height: 1.95,
            attachments: Some(Vec::new()),
            changes: Vec::new(),
        };
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(job(UNREADABLE)).await.unwrap();
        tx.send(job(REFUSED)).await.unwrap();
        tx.send(job(WRITTEN)).await.unwrap();
        drop(tx);
        // `run` returns once the frame's sender is gone.
        run(rx, uri).await;
        task.abort();

        let posts = stub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .posts
            .clone();
        assert_eq!(
            posts.len(),
            2,
            "the failed read posted nothing; the refused and good writes did"
        );
        let user = |fields: &[(String, String)]| {
            fields
                .iter()
                .find(|(key, _)| key == "UserID")
                .map(|(_, value)| value.clone())
                .unwrap_or_default()
        };
        assert_eq!(user(&posts[0]), uuid::Uuid::from_u128(REFUSED).to_string());
        assert_eq!(user(&posts[1]), uuid::Uuid::from_u128(WRITTEN).to_string());
    }
}
