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
use ferroan_scene::outfit::AppearanceItem;
use uuid::Uuid;

use crate::grid::{GridError, service_fields, service_form};

#[derive(Debug, thiserror::Error)]
pub enum AvatarError {
    #[error(transparent)]
    Http(#[from] ferroan_http::HttpError),
    #[error("avatar service reply has no appearance")]
    InvalidReply,
    #[error("avatar service appearance could not be read")]
    InvalidAppearance,
}

/// What one `getavatar` read answers (Q899). The three halves are separate
/// because they answer differently: a failed read and the pin's null both leave
/// the constructor appearance and say the rows are *unknown*, while a reply that
/// read and carries nothing says the resident wears nothing.
#[derive(Debug)]
pub struct Arrival {
    /// The wire the arrival builds its look from.
    pub wire: AvatarWire,
    /// The stored `_ap_` rows (`IAvatarService.ToAvatarAppearance` 397–413).
    /// Q571e posts them to the frame between the viewer's attach and its
    /// arrival, so the caller hands them on. The `None` is not an empty list
    /// (Q571g): the presence remembers it never read the rows, so the next
    /// appearance save leaves the resident's stored rows alone instead of
    /// replacing them with a list nobody read (`AvatarService.SetAvatar` deletes
    /// every row the written appearance does not carry, `AvatarService.cs` 112
    /// at Pin10 `7dbaf74dd6`).
    pub attachments: Option<Vec<StoredAttachment>>,
    /// The wearable layers the same method reads (280–441), one layer per
    /// wearable type. Empty is the failed read and the pin's null; a reply that
    /// read and carries no rows answers the four default layers the method
    /// fills where a layer is still empty, which is not the same answer.
    pub wearables: Vec<Vec<AppearanceItem>>,
}

/// Fetch when `AvatarServerURI` is set. An empty URI is the constructor appearance.
/// The caller assigns the region local ID after attaching to the frame and before sending.
///
/// The answer carries the wire beside the stored `_ap_` rows
/// (`IAvatarService.ToAvatarAppearance` 397–413) and the wearable layers it
/// reads off the same reply (280–441, Q899). The look the viewer packets carry
/// has no attachment half, as at the pin where the appearance and the presence
/// keep separate lists (`ScenePresence.cs` 300).
///
/// A failed fetch keeps the constructor appearance, as C# keeps the appearance a
/// null row leaves, but it did not answer that the resident wears nothing: it
/// failed. An empty vector is the different answer — the service replied and the
/// reply carries no rows, which is what an empty URI and a null result both say
/// — and the frame wears it and saves it.
pub async fn load(uri: &str, agent_id: Uuid, first_name: &str, last_name: &str) -> Arrival {
    let mut wire = AvatarWire::standing(agent_id, 0, first_name, last_name);
    if uri.is_empty() {
        // No service is configured, so the constructor appearance is the whole
        // answer and there are no rows to have missed.
        return Arrival {
            wire,
            attachments: Some(Vec::new()),
            wearables: Vec::new(),
        };
    }
    match fetch(uri, agent_id).await {
        Ok(stored) => {
            wire.apply_stored(&stored);
            Arrival {
                wire,
                attachments: Some(stored.attachments),
                wearables: stored.wearables,
            }
        }
        Err(error) => {
            tracing::error!("ferroan-region: avatar getavatar: {error}");
            Arrival {
                wire,
                attachments: None,
                wearables: Vec::new(),
            }
        }
    }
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
        Field::Null => Ok(StoredAppearance::default()),
        Field::Str(text) if text.eq_ignore_ascii_case("null") => Ok(StoredAppearance::default()),
        Field::Map(data) => stored_from_map(data),
        _ => Err(AvatarError::InvalidReply),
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
        attachments: parse_attachments(data),
        wearables: parse_wearables(data)?,
    })
}

/// `ToAvatarAppearance`'s wearable read (`IAvatarService.cs` 280–441), the half
/// of the stored appearance beside the two fields and the `_ap_` rows above:
/// `ClearWearables` (280) drops the constructor's six defaults, the thirteen
/// legacy `<Key>Item`/`<Key>Asset` slots go through `AvatarWearable.Wear`, which
/// clears the layer it writes (296–352), then every `Wearable <type>:<index>`
/// row is collected, sorted by (type, index) — a row store owes no order at all
/// and several wearables of one type layer in index order (376–379) — and added
/// (418–428), and the four defaults the method fills where a layer is still
/// empty land last (429–441).
///
/// Ferroan reads it through the avatar service's own port of the method,
/// [`ferroan_services::avatar::AvatarData::to_appearance`], which already carries
/// `ClearWearables`, the `Wear`-and-`Add` distinction and the bounds, and takes
/// the appearance's `wearables` and nothing else: the `_ap_` half is read beside
/// it and not through it, because the frame replays those rows' clears through
/// the presence's live model (Q571e, `parse_attachments` above) and
/// `AvatarAppearance`'s attachment map carries no clear.
///
/// What bounds it is `avatar.rows`: the method's `Array.Resize` (421) is
/// unbounded, so a reply carrying `Wearable 2000000000:0` would ask for two
/// billion layers, and the service that wrote the row refuses the same key past
/// 4,096 before it answers. The pin bounds neither. A row the method cannot read
/// answers its `catch`'s null (452–457), which this reads as
/// [`AvatarError::InvalidAppearance`] and [`load`] keeps the constructor
/// appearance over, as the connector does.
fn parse_wearables(data: &FieldMap) -> Result<Vec<Vec<AppearanceItem>>, AvatarError> {
    let fields = data
        .iter()
        .map(|(key, value)| Ok((key.clone(), field_text(value)?)))
        .collect::<Result<Vec<(String, String)>, AvatarError>>()?;
    // `avatar_type` is outside `Data` (the comment above) and the method reads
    // none of it, so the field the service's own type carries is unused here.
    let info = ferroan_services::avatar::AvatarData {
        avatar_type: 0,
        fields,
    };
    match info.to_appearance() {
        Ok(Some(appearance)) => Ok(appearance
            .wearables
            .iter()
            .map(|layer| layer.items().to_vec())
            .collect()),
        // The pin's null: nothing was read, which is not the same as layers
        // read and found empty. A bound the service's own reader reports lands
        // here too, and the log names it.
        Ok(None) => Err(AvatarError::InvalidAppearance),
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the avatar reply's wearable rows were refused: {error}"
            );
            Err(AvatarError::InvalidAppearance)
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
        assert!(stored.attachments.is_empty());
    }

    fn stored_item(text: &str) -> Uuid {
        Uuid::parse_str(text).unwrap()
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
            vec![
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
            ]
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
            vec![
                StoredAttachment {
                    point: 5,
                    item: None,
                },
                StoredAttachment {
                    point: 5,
                    item: Some(stored_item("11111111-1111-1111-1111-111111111111")),
                },
            ]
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
            vec![
                StoredAttachment {
                    point: 5,
                    item: None,
                },
                StoredAttachment {
                    point: 5,
                    item: Some(stored_item("00000000-0000-4000-8000-00000000002b")),
                },
            ]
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
            vec![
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
            ]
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
            vec![StoredAttachment {
                point: 7,
                item: None,
            }]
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

    /// A stub `/avatar` endpoint answering every `getavatar` with `reply`, so a
    /// case can drive the login read's failure and tell it apart from the two
    /// answers that are not one.
    async fn spawn_avatar_stub(reply: &str) -> (String, tokio::task::JoinHandle<()>) {
        let reply = reply.to_owned();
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

    /// A failed login read answers `None`, and `None` is not an empty list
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

        let read = load(&uri, AGENT, "Wearer", "One").await;
        stub.abort();

        assert!(
            read.attachments.is_none(),
            "the read failed, so nothing was read"
        );
        assert_eq!(read.wire.agent_id, AGENT, "the login is not refused on it");
        assert!(
            read.wearables.is_empty(),
            "and neither half of the outfit is a read that answered"
        );
    }

    /// A record that reads and carries no `_ap_` key is the other answer: the
    /// resident wears nothing, the presence wears nothing, and the save writes
    /// the empty set the pin's write writes.
    #[tokio::test]
    async fn a_read_that_answers_no_rows_is_an_empty_list() {
        let (uri, stub) = spawn_avatar_stub(NO_ROWS).await;

        let read = load(&uri, AGENT, "Wearer", "One").await;
        stub.abort();

        assert_eq!(read.attachments.as_deref(), Some(&[][..]));
    }

    /// The wearable half of the same read (Q899): a reply that carries
    /// `Wearable <type>:<index>` rows answers those layers through `Add`, and
    /// `ClearWearables` (280) has emptied the constructor's six defaults without
    /// shortening the array, so the answer is still fifteen layers and
    /// `Array.Resize` (421) grows it only past the last type the rows name. The
    /// four defaults the method fills where a layer is still empty (429–441)
    /// reach the first four slots and no further. The element names carry the
    /// `XmlConvert.EncodeLocalName` escaping the service's reply is written
    /// with, as `appearance_save.rs`'s `STORED_XML` records.
    ///
    /// The two ids each empty layer is filled with are written out here and not
    /// read from `ferroan_services::avatar::DEFAULT_ITEMS`, the constant the
    /// fill itself walks: an expectation taken from the table it checks would
    /// pass on a wrong table and on a default landing in the wrong slot. Both
    /// are the pin's, recorded independently — `fixtures/outfit/outfits.txt`
    /// carries them as the `layer 1` and `layer 3` of the `save` case, which
    /// `fixtures/outfit/README.md` names as two of the four `SetDefaultWearables`
    /// (`AvatarAppearance.cs` 327–330) defaults this repository never wrote.
    #[tokio::test]
    async fn a_reply_that_wears_rows_answers_the_layers_and_the_defaults_below() {
        let xml = concat!(
            "<ServerResponse><result type=\"List\"><AvatarType>1</AvatarType>",
            "<Wearable_x0020_0_x003a_0>11111111-1111-1111-1111-111111111111:22222222-2222-2222-2222-222222222222</Wearable_x0020_0_x003a_0>",
            "<Wearable_x0020_2_x003a_0>33333333-3333-3333-3333-333333333333:44444444-4444-4444-4444-444444444444</Wearable_x0020_2_x003a_0>",
            "</result></ServerResponse>"
        );
        let (uri, stub) = spawn_avatar_stub(xml).await;

        let read = load(&uri, AGENT, "Wearer", "One").await;
        stub.abort();

        assert_eq!(
            read.wearables.len(),
            15,
            "the clear empties the layers and the resize never shortens them"
        );
        assert_eq!(
            read.wearables[0],
            vec![AppearanceItem {
                item: stored_item("11111111-1111-1111-1111-111111111111"),
                asset: stored_item("22222222-2222-2222-2222-222222222222"),
            }],
            "the row's own item, through `Add` and not `Wear`, so the body \
             default is gone"
        );
        assert_eq!(
            read.wearables[1],
            vec![AppearanceItem {
                item: stored_item("77c41e39-38f9-f75a-024e-585989bfabc9"),
                asset: stored_item("77c41e39-38f9-f75a-024e-585989bbabbb"),
            }],
            "a layer the rows leave empty takes the default the method fills, \
             and that default is SKIN, the pin's own at the fixture's `layer 1`"
        );
        assert_eq!(
            read.wearables[2],
            vec![AppearanceItem {
                item: stored_item("33333333-3333-3333-3333-333333333333"),
                asset: stored_item("44444444-4444-4444-4444-444444444444"),
            }]
        );
        assert_eq!(
            read.wearables[3],
            vec![AppearanceItem {
                item: stored_item("cdc31054-eed8-4021-994f-4e0c6e861b50"),
                asset: stored_item("4bb6fa4d-1cd2-498a-a84c-95c1a0e745a7"),
            }],
            "the fourth slot is the last the defaults reach, EYES at the \
             fixture's `layer 3`; the fill walks `DEFAULT_ITEMS[..4]` and \
             `Unpack`'s constructor fills slot 5 too, which this method does not"
        );
        assert!(
            read.wearables[4..].iter().all(Vec::is_empty),
            "and past the fourth slot the defaults do not reach"
        );
    }

    /// No service configured is a third answer and not a failure: the
    /// constructor appearance is the whole of it, and there are no rows to have
    /// missed. The save queue is closed on this region anyway, so nothing writes
    /// over a stored row.
    #[tokio::test]
    async fn an_empty_uri_answers_the_constructor_appearance_and_no_rows() {
        let read = load("", AGENT, "Wearer", "One").await;

        assert_eq!(read.attachments.as_deref(), Some(&[][..]));
        assert!(
            read.wearables.is_empty(),
            "no service was called, so no layer was read"
        );
    }
}
