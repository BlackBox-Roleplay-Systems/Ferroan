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
// Copyright (c) 2026 Ferroan contributors
//
// Ported to Rust for Ferroan from
//   Addons/OpenSim.Addons.Groups/GroupsExtendedData.cs 101-535 (the nine
//   record-to-dictionary forms this file answers with; of the
//   dictionary-to-record forms, `GroupRecord(Dictionary)` 133-193 is
//   `HandleAddOrUpdateGroup`'s request-side parse and lives in `http.rs`
//   (Q33e), while the other eight belong to the region-side connector that
//   parses these documents back and are no row of P1.10)
//   Addons/OpenSim.Addons.Groups/Remote/GroupsServiceRobustConnector.cs
//     549-553 (the two ban fields, which have no `GroupsDataUtils` form)
//   Source/OpenSim.Framework/GroupData.cs (the record classes and
//     structs the forms read and build: `GroupRecord`,
//     `GroupMembershipData`, `GroupMembersData`, `GroupRolesData`,
//     `GroupRoleMembersData`, `GroupBanData` and `GroupNoticeData`)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `GroupsDataUtils`' record forms: the `Dictionary<string, object>` each one
//! builds, as `BuildXmlResponse` renders it.

use ferroan_http::{Field, FieldMap};

use super::service::{
    BanRecord, FindHit, GroupRecord, InviteInfo, MemberRecord, MembershipRecord, NoticeInfo,
    NoticeRecord, RoleMemberRecord, RoleRecord,
};

/// `GroupsDataUtils.Sanitize` (103-106): a null renders as the empty text. The
/// service records already hold `""` for one, so this is the identity here and
/// is named so the ported line stays visible. The hypergrid client below calls
/// it on the three texts it sends (`hg.rs`), where the pin calls it too.
pub(crate) fn sanitize(text: &str) -> String {
    text.to_string()
}

/// `GroupsDataUtils.GroupRecord(ExtendedGroupRecord)` (108-131).
pub fn group_record(record: &GroupRecord) -> FieldMap {
    FieldMap::from_iter([
        (
            "AllowPublish".to_string(),
            Field::Bool(record.allow_publish),
        ),
        ("Charter".to_string(), Field::Str(sanitize(&record.charter))),
        (
            "FounderID".to_string(),
            Field::Uuid(record.founder_id.to_string()),
        ),
        (
            "FounderUUI".to_string(),
            Field::Str(sanitize(&record.founder_uui)),
        ),
        (
            "GroupID".to_string(),
            Field::Uuid(record.group_id.to_string()),
        ),
        (
            "GroupName".to_string(),
            Field::Str(sanitize(&record.group_name)),
        ),
        // The record's picture is answered under the name the wire uses.
        (
            "InsigniaID".to_string(),
            Field::Uuid(record.group_picture.to_string()),
        ),
        (
            "MaturePublish".to_string(),
            Field::Bool(record.mature_publish),
        ),
        (
            "MembershipFee".to_string(),
            Field::Int(record.membership_fee),
        ),
        (
            "OpenEnrollment".to_string(),
            Field::Bool(record.open_enrollment),
        ),
        (
            "OwnerRoleID".to_string(),
            Field::Uuid(record.owner_role_id.to_string()),
        ),
        (
            "ServiceLocation".to_string(),
            Field::Str(sanitize(&record.service_location)),
        ),
        // The record's `ShowInList` is answered as `ShownInList`.
        ("ShownInList".to_string(), Field::Bool(record.show_in_list)),
        ("MemberCount".to_string(), Field::Int(record.member_count)),
        ("RoleCount".to_string(), Field::Int(record.role_count)),
    ])
}

/// `GroupsDataUtils.GroupMembershipData(ExtendedGroupMembershipData)` (195-221).
pub fn membership_record(record: &MembershipRecord) -> FieldMap {
    FieldMap::from_iter([
        (
            "AcceptNotices".to_string(),
            Field::Bool(record.accept_notices),
        ),
        (
            "AccessToken".to_string(),
            Field::Str(sanitize(&record.access_token)),
        ),
        ("Active".to_string(), Field::Bool(record.active)),
        (
            "ActiveRole".to_string(),
            Field::Uuid(record.active_role.to_string()),
        ),
        (
            "AllowPublish".to_string(),
            Field::Bool(record.allow_publish),
        ),
        ("Charter".to_string(), Field::Str(sanitize(&record.charter))),
        ("Contribution".to_string(), Field::Int(record.contribution)),
        (
            "FounderID".to_string(),
            Field::Uuid(record.founder_id.to_string()),
        ),
        (
            "GroupID".to_string(),
            Field::Uuid(record.group_id.to_string()),
        ),
        (
            "GroupName".to_string(),
            Field::Str(sanitize(&record.group_name)),
        ),
        (
            "GroupPicture".to_string(),
            Field::Uuid(record.group_picture.to_string()),
        ),
        // A `ulong`, so it is text and not an `Int`.
        (
            "GroupPowers".to_string(),
            Field::Str(record.group_powers.to_string()),
        ),
        (
            "GroupTitle".to_string(),
            Field::Str(sanitize(&record.group_title)),
        ),
        (
            "ListInProfile".to_string(),
            Field::Bool(record.list_in_profile),
        ),
        (
            "MaturePublish".to_string(),
            Field::Bool(record.mature_publish),
        ),
        (
            "MembershipFee".to_string(),
            Field::Int(record.membership_fee),
        ),
        (
            "OpenEnrollment".to_string(),
            Field::Bool(record.open_enrollment),
        ),
        ("ShowInList".to_string(), Field::Bool(record.show_in_list)),
    ])
}

/// `GroupsDataUtils.GroupMembersData(ExtendedGroupMembersData)` (295-310).
pub fn members_record(record: &MemberRecord) -> FieldMap {
    FieldMap::from_iter([
        (
            "AcceptNotices".to_string(),
            Field::Bool(record.accept_notices),
        ),
        (
            "AccessToken".to_string(),
            Field::Str(sanitize(&record.access_token)),
        ),
        // The extended member's `AgentID` is a string, not a `UUID`.
        (
            "AgentID".to_string(),
            Field::Str(sanitize(&record.agent_id)),
        ),
        (
            "AgentPowers".to_string(),
            Field::Str(record.agent_powers.to_string()),
        ),
        ("Contribution".to_string(), Field::Int(record.contribution)),
        ("IsOwner".to_string(), Field::Bool(record.is_owner)),
        (
            "ListInProfile".to_string(),
            Field::Bool(record.list_in_profile),
        ),
        (
            "OnlineStatus".to_string(),
            Field::Str(sanitize(&record.online_status)),
        ),
        ("Title".to_string(), Field::Str(sanitize(&record.title))),
    ])
}

/// `GroupsDataUtils.GroupRolesData(GroupRolesData)` (357-369).
pub fn roles_record(record: &RoleRecord) -> FieldMap {
    FieldMap::from_iter([
        (
            "Description".to_string(),
            Field::Str(sanitize(&record.description)),
        ),
        ("Members".to_string(), Field::Int(record.members)),
        ("Name".to_string(), Field::Str(sanitize(&record.name))),
        ("Powers".to_string(), Field::Str(record.powers.to_string())),
        (
            "RoleID".to_string(),
            Field::Uuid(record.role_id.to_string()),
        ),
        ("Title".to_string(), Field::Str(sanitize(&record.title))),
    ])
}

/// `GroupsDataUtils.GroupRoleMembersData(ExtendedGroupRoleMembersData)`
/// (405-412). `MemberID` is assigned without a `ToString`, as it already is a
/// string.
pub fn role_members_record(record: &RoleMemberRecord) -> FieldMap {
    FieldMap::from_iter([
        (
            "RoleID".to_string(),
            Field::Uuid(record.role_id.to_string()),
        ),
        ("MemberID".to_string(), Field::Str(record.member_id.clone())),
    ])
}

/// `GroupsDataUtils.GroupNoticeData(ExtendedGroupNoticeData)` (454-469).
pub fn notice_record(record: &NoticeRecord) -> FieldMap {
    FieldMap::from_iter([
        (
            "NoticeID".to_string(),
            Field::Uuid(record.notice_id.to_string()),
        ),
        // A `uint`, so it is text and not an `Int`.
        (
            "Timestamp".to_string(),
            Field::Str(record.timestamp.to_string()),
        ),
        (
            "FromName".to_string(),
            Field::Str(sanitize(&record.from_name)),
        ),
        ("Subject".to_string(), Field::Str(sanitize(&record.subject))),
        (
            "HasAttachment".to_string(),
            Field::Bool(record.has_attachment),
        ),
        (
            "AttachmentItemID".to_string(),
            Field::Uuid(record.attachment_item_id.to_string()),
        ),
        (
            "AttachmentName".to_string(),
            Field::Str(sanitize(&record.attachment_name)),
        ),
        (
            "AttachmentType".to_string(),
            Field::Int(i32::from(record.attachment_type)),
        ),
        (
            "AttachmentOwnerID".to_string(),
            Field::Str(sanitize(&record.attachment_owner_id)),
        ),
    ])
}

/// `GroupsDataUtils.GroupNoticeInfo(GroupNoticeInfo)` (491-499): the notice
/// record, then the two fields it adds.
pub fn notice_info(info: &NoticeInfo) -> FieldMap {
    let mut fields = notice_record(&info.record);
    fields.insert(
        "GroupID".to_string(),
        Field::Uuid(info.group_id.to_string()),
    );
    fields.insert("Message".to_string(), Field::Str(sanitize(&info.message)));
    fields
}

/// `GroupsDataUtils.DirGroupsReplyData(DirGroupsReplyData)` (512-522).
/// `SearchOrder` is the C# `float` default `0f`, which renders as `0`;
/// `FindGroups` never assigns it.
pub fn find_hit(hit: &FindHit) -> FieldMap {
    FieldMap::from_iter([
        ("GroupID".to_string(), Field::Uuid(hit.group_id.to_string())),
        ("Name".to_string(), Field::Str(hit.group_name.clone())),
        ("NMembers".to_string(), Field::Int(hit.members)),
        ("SearchOrder".to_string(), Field::Str("0".to_string())),
    ])
}

/// The two ban fields of `HandleGetBans`
/// (`GroupsServiceRobustConnector.cs` 549-553), which have no
/// `GroupsDataUtils` form of their own.
pub fn ban_record(record: &BanRecord) -> FieldMap {
    FieldMap::from_iter([
        ("AgentID".to_string(), Field::Str(record.agent_id.clone())),
        ("BanTime".to_string(), Field::Str(record.ban_time.clone())),
    ])
}

/// `GroupsDataUtils.GroupInviteInfo(GroupInviteInfo)` (427-437), which
/// `HandleInvite`'s `op == "GET"` branch (803-814) answers. The four keys keep
/// the pin's insertion order, which is not alphabetical; `AgentID` is the
/// stored principal text, unsanitized, because a hypergrid invitee is stored
/// by its `uuid;url;name` form (434 assigns it without `Sanitize`).
pub fn invite_info(info: &InviteInfo) -> FieldMap {
    FieldMap::from_iter([
        (
            "InviteID".to_string(),
            Field::Uuid(info.invite_id.to_string()),
        ),
        (
            "GroupID".to_string(),
            Field::Uuid(info.group_id.to_string()),
        ),
        ("RoleID".to_string(), Field::Uuid(info.role_id.to_string())),
        ("AgentID".to_string(), Field::Str(info.agent_id.clone())),
    ])
}

/// `dict["m-" + i++]`, the numbering of `HandleGetMembership` 433 and
/// `HandleGetGroupMembers` 468. The prefix carries the dash, as the C# literal
/// does: `"m-"`, `"b-"`, `"r-"`, `"rm-"` and `"n-"`.
pub fn numbered(prefix: &str, index: usize) -> String {
    format!("{prefix}{index}")
}

// ------------------------------------------------------------- the record readers
//
// The four `GroupsDataUtils` readers the other grid's client calls on a reply
// (`GroupsServiceHGConnector.cs` 116, 139, 166 and 194, Q37f1). Each is the
// inverse of the writer above it, and the round trip is what proves it: the
// writers are exercised by `fixtures/groups/service.json` through the pinned
// handler, the readers by `fixtures/groups/hg-groups.json` through
// `GroupsServiceHGConnector`, and this file's own
// `a_record_survives_its_own_reader` puts every record type through its writer
// and its reader with values the fixtures never hold.
//
// The pin throws on a reply element it cannot parse — `FormatException` from
// `bool.Parse`, `Int32.Parse` or `UInt64.Parse`, `InvalidCastException` from
// `UUID.Parse` — and its client lets the throw reach the caller, which the
// hypergrid service's own `try`/`catch` then answers as a refusal. All three
// are the same observable answer, so [`ReadError`] is one error and not three.

/// A reply element a record reader throws on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a value in the reply is not of the type its record field takes")]
pub struct ReadError;

/// `dict[key] != null`, the second half of every test in the readers: the key
/// must be present and must not hold the C# null. A `Field::Null` is that null
/// and answers `None`; every other variant, an empty text included, is a value
/// and is read.
///
/// A null *dictionary* is not handled, because none of the four is reachable
/// with one: the client's `ContainsKey("RESULT")` and its cast to
/// `Dictionary<string, object>` both exclude it, and `GroupRoleMembersData`
/// (414-425) has no guard for it at all and would throw a `NullReferenceException`.
fn value<'a>(fields: &'a FieldMap, key: &str) -> Option<&'a Field> {
    fields
        .get(key)
        .filter(|field| !matches!(field, Field::Null))
}

/// `bool.Parse(dict[key].ToString())`, only when the key holds a value.
fn bool_field(fields: &FieldMap, key: &str) -> Result<Option<bool>, ReadError> {
    let Some(field) = value(fields, key) else {
        return Ok(None);
    };
    crate::dotnet::parse_bool(&super::http::form_text(field))
        .map(Some)
        .ok_or(ReadError)
}

/// `Int32.Parse(dict[key].ToString())`, only when the key holds a value.
fn i32_field(fields: &FieldMap, key: &str) -> Result<Option<i32>, ReadError> {
    let Some(field) = value(fields, key) else {
        return Ok(None);
    };
    crate::dotnet::parse_i32(&super::http::form_text(field))
        .map(Some)
        .ok_or(ReadError)
}

/// `UInt64.Parse(dict[key].ToString())`, only when the key holds a value. The
/// same edges `model::parse_u64` carries for the stored `Powers` column.
fn u64_field(fields: &FieldMap, key: &str) -> Result<Option<u64>, ReadError> {
    let Some(field) = value(fields, key) else {
        return Ok(None);
    };
    super::model::parse_u64(&super::http::form_text(field))
        .map(Some)
        .map_err(|_| ReadError)
}

/// `UUID.Parse(dict[key].ToString())`, only when the key holds a value. The
/// acceptance is [`super::model::omv_uuid_ctor`]'s, which is wider than
/// `UUID.TryParse`'s: a leading id with a tail parses to its head.
fn uuid_field(fields: &FieldMap, key: &str) -> Result<Option<uuid::Uuid>, ReadError> {
    let Some(field) = value(fields, key) else {
        return Ok(None);
    };
    super::model::omv_uuid_ctor(&super::http::form_text(field))
        .map(Some)
        .map_err(|_| ReadError)
}

/// A text the reader assigns, through `Sanitize` where the pin calls it.
/// `Sanitize` (103-106) is the identity on a non-null string and this reader
/// only reaches it with one, so applying it always is free: the pin sanitizes
/// `AgentID` at 328 and takes `MemberID` (422) raw, and both come through.
/// `None` is the absent-or-null key, which the C# answers with the field's own
/// default at the call site.
fn text_field(fields: &FieldMap, key: &str) -> Option<String> {
    value(fields, key).map(|field| sanitize(&super::http::form_text(field)))
}

/// `GroupsDataUtils.GroupRecord(Dictionary<string, object>)` (133-193): the
/// `ExtendedGroupRecord`, so `MemberCount`, `RoleCount`, `ServiceLocation` and
/// `FounderUUI` come with it. The four absent-or-null texts take the empty
/// string rather than the C# `null`, because [`GroupRecord`] holds no null.
pub fn group_record_of(fields: &FieldMap) -> Result<GroupRecord, ReadError> {
    Ok(GroupRecord {
        allow_publish: bool_field(fields, "AllowPublish")?.unwrap_or_default(),
        charter: text_field(fields, "Charter").unwrap_or_default(),
        founder_id: uuid_field(fields, "FounderID")?.unwrap_or_default(),
        founder_uui: text_field(fields, "FounderUUI").unwrap_or_default(),
        group_id: uuid_field(fields, "GroupID")?.unwrap_or_default(),
        group_name: text_field(fields, "GroupName").unwrap_or_default(),
        group_picture: uuid_field(fields, "InsigniaID")?.unwrap_or_default(),
        mature_publish: bool_field(fields, "MaturePublish")?.unwrap_or_default(),
        membership_fee: i32_field(fields, "MembershipFee")?.unwrap_or_default(),
        open_enrollment: bool_field(fields, "OpenEnrollment")?.unwrap_or_default(),
        owner_role_id: uuid_field(fields, "OwnerRoleID")?.unwrap_or_default(),
        service_location: text_field(fields, "ServiceLocation").unwrap_or_default(),
        show_in_list: bool_field(fields, "ShownInList")?.unwrap_or_default(),
        member_count: i32_field(fields, "MemberCount")?.unwrap_or_default(),
        role_count: i32_field(fields, "RoleCount")?.unwrap_or_default(),
    })
}

/// `GroupsDataUtils.GroupMembersData(Dictionary<string, object>)` (312-355).
/// `AgentID` is the only field whose absent-or-null answer is not the empty
/// text: it is `UUID.Zero.ToString()` (330), and it is a *string* here because
/// `ExtendedGroupMembersData.AgentID` is the one field of the family that is
/// (`GroupsExtendedData.cs` 55-56) — a hypergrid member's row holds the
/// universal identifier its own grid stored.
pub fn members_record_of(fields: &FieldMap) -> Result<MemberRecord, ReadError> {
    Ok(MemberRecord {
        accept_notices: bool_field(fields, "AcceptNotices")?.unwrap_or_default(),
        access_token: text_field(fields, "AccessToken").unwrap_or_default(),
        agent_id: match text_field(fields, "AgentID") {
            Some(agent) => agent,
            None => uuid::Uuid::nil().to_string(),
        },
        agent_powers: u64_field(fields, "AgentPowers")?.unwrap_or_default(),
        contribution: i32_field(fields, "Contribution")?.unwrap_or_default(),
        is_owner: bool_field(fields, "IsOwner")?.unwrap_or_default(),
        list_in_profile: bool_field(fields, "ListInProfile")?.unwrap_or_default(),
        online_status: text_field(fields, "OnlineStatus").unwrap_or_default(),
        title: text_field(fields, "Title").unwrap_or_default(),
    })
}

/// `GroupsDataUtils.GroupRolesData(Dictionary<string, object>)` (371-403).
pub fn roles_record_of(fields: &FieldMap) -> Result<RoleRecord, ReadError> {
    Ok(RoleRecord {
        description: text_field(fields, "Description").unwrap_or_default(),
        members: i32_field(fields, "Members")?.unwrap_or_default(),
        name: text_field(fields, "Name").unwrap_or_default(),
        powers: u64_field(fields, "Powers")?.unwrap_or_default(),
        role_id: uuid_field(fields, "RoleID")?.unwrap_or_default(),
        title: text_field(fields, "Title").unwrap_or_default(),
    })
}

/// `GroupsDataUtils.GroupRoleMembersData(Dictionary<string, object>)`
/// (414-425). `RoleID` is the one id here read with `new UUID(...)`, the
/// constructor and not `UUID.Parse`; on the pin's own assembly the two answer
/// alike for every text either accepts, which is what
/// [`super::model::omv_uuid_ctor`] carries and what `docs/found/Q33e.md` probed.
/// `MemberID` holds a universal identifier and the pin assigns it without a
/// `Sanitize` call (422); [`text_field`] goes through it, and `Sanitize` is the
/// identity, so the identifier comes back unchanged.
pub fn role_members_record_of(fields: &FieldMap) -> Result<RoleMemberRecord, ReadError> {
    Ok(RoleMemberRecord {
        role_id: uuid_field(fields, "RoleID")?.unwrap_or_default(),
        member_id: text_field(fields, "MemberID").unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The key order is the order the C# inserts them in, which is also
    /// alphabetical for every record form except `GroupNoticeInfo` and
    /// `GroupRecord`'s two renamed fields. `IndexMap` keeps insertion order,
    /// and `BuildXmlData` walks the dictionary in it.
    #[test]
    fn the_record_forms_keep_the_pins_key_order() {
        let record = GroupRecord {
            allow_publish: true,
            charter: "c".into(),
            founder_id: uuid::Uuid::nil(),
            founder_uui: String::new(),
            group_id: uuid::Uuid::nil(),
            group_name: "n".into(),
            group_picture: uuid::Uuid::nil(),
            mature_publish: false,
            membership_fee: 0,
            open_enrollment: true,
            owner_role_id: uuid::Uuid::nil(),
            service_location: String::new(),
            show_in_list: false,
            member_count: 1,
            role_count: 3,
        };
        let fields = group_record(&record);
        let keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "AllowPublish",
                "Charter",
                "FounderID",
                "FounderUUI",
                "GroupID",
                "GroupName",
                "InsigniaID",
                "MaturePublish",
                "MembershipFee",
                "OpenEnrollment",
                "OwnerRoleID",
                "ServiceLocation",
                "ShownInList",
                "MemberCount",
                "RoleCount",
            ]
        );
        let rendered = ferroan_http::build_xml_response(&fields).expect("xml");
        assert!(rendered.starts_with("<?xml version=\"1.0\"?><ServerResponse>"));
        assert!(rendered.contains("<AllowPublish>True</AllowPublish>"));
        assert!(rendered.contains("<ShownInList>False</ShownInList>"));
        assert!(rendered.contains("<MembershipFee>0</MembershipFee>"));
    }

    /// `GroupNoticeInfo` appends after the notice record, so `GroupID` and
    /// `Message` come last and are not alphabetical.
    #[test]
    fn the_notice_info_appends_its_two_fields() {
        let info = NoticeInfo {
            record: NoticeRecord {
                notice_id: uuid::Uuid::nil(),
                timestamp: 7,
                from_name: "f".into(),
                subject: "s".into(),
                has_attachment: false,
                attachment_item_id: uuid::Uuid::nil(),
                attachment_name: String::new(),
                attachment_type: 0,
                attachment_owner_id: String::new(),
            },
            group_id: uuid::Uuid::nil(),
            message: "m".into(),
        };
        let fields = notice_info(&info);
        let keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        assert_eq!(
            &keys[keys.len() - 2..],
            ["GroupID", "Message"],
            "the two added fields come after the nine of the notice record"
        );
        assert_eq!(keys.len(), 11);
    }

    #[test]
    fn the_numbering_matches_the_handler() {
        assert_eq!(numbered("m-", 0), "m-0");
        assert_eq!(numbered("rm-", 12), "rm-12");
        assert_eq!(numbered("b-", 3), "b-3");
    }

    /// An id of the simple spelling. The record forms render `UUID.ToString()`,
    /// which is the dashed spelling of whatever the id holds, so which of the
    /// two a test starts from proves nothing about the round trip.
    fn id(number: u128) -> uuid::Uuid {
        uuid::Uuid::from_u128(number)
    }

    /// A map holding one text under one key, the shape a reply element of the
    /// wrong type arrives in.
    fn one_text(key: &str, text: &str) -> FieldMap {
        FieldMap::from_iter([(key.to_string(), Field::Str(text.to_string()))])
    }

    /// The four readers are the inverse of the four writers, and this is what
    /// proves it: every record type goes out through its writer and comes back
    /// through its reader equal to what went in. The values are the ones the
    /// pin's read path can produce and no default — a universal identifier in
    /// the two string id fields, because `ExtendedGroupMembersData.AgentID` and
    /// `ExtendedGroupRoleMembersData.MemberID` hold the identifier a hypergrid
    /// member's own grid stored and neither reader parses it; the two renamed
    /// keys `InsigniaID` and `ShownInList`; both powers at their extremes and
    /// `Contribution` at the bottom of its range; and a fee that is negative.
    ///
    /// The fixture drives these through the connector with the seed rows' own
    /// values (`fixtures/groups/hg-groups.json`, the four record forms); this
    /// holds the ones a seed never holds.
    #[test]
    fn a_record_survives_its_own_reader() {
        let uui = "00000000-0000-4000-8000-000000000004;http://home.example/;Resident One";
        let group = GroupRecord {
            allow_publish: true,
            charter: "a charter with & and < in it".into(),
            founder_id: id(5),
            founder_uui:
                "00000000-0000-4000-8000-000000000005;http://west.example:8002/;Owner Oflocal"
                    .into(),
            group_id: id(2),
            group_name: "West Users @ west.example:8002".into(),
            group_picture: id(209),
            mature_publish: false,
            membership_fee: -1,
            open_enrollment: true,
            owner_role_id: id(179),
            service_location: "http://west.example:8002/".into(),
            show_in_list: false,
            member_count: 7,
            role_count: 3,
        };
        assert_eq!(
            group_record_of(&group_record(&group)).expect("the record"),
            group
        );

        let member = MemberRecord {
            accept_notices: false,
            access_token: "proxy-token".into(),
            agent_id: uui.into(),
            agent_powers: u64::MAX,
            contribution: i32::MIN,
            is_owner: true,
            list_in_profile: false,
            online_status: "Online".into(),
            title: "Resident One".into(),
        };
        assert_eq!(
            members_record_of(&members_record(&member)).expect("the member"),
            member
        );

        let role = RoleRecord {
            description: String::new(),
            members: 0,
            name: "West Users".into(),
            powers: u64::MAX,
            role_id: id(179),
            title: "Owner".into(),
        };
        assert_eq!(
            roles_record_of(&roles_record(&role)).expect("the role"),
            role
        );

        let role_member = RoleMemberRecord {
            role_id: id(179),
            member_id: uui.into(),
        };
        assert_eq!(
            role_members_record_of(&role_members_record(&role_member)).expect("the member"),
            role_member
        );

        // A record of nothing but defaults comes back as nothing but defaults,
        // which is the other half: the reader's `unwrap_or_default` and the
        // writer's `Field::Bool(false)` agree on every field.
        let plain = GroupRecord {
            group_id: id(2),
            group_name: "Local Users".into(),
            ..GroupRecord {
                allow_publish: false,
                charter: String::new(),
                founder_id: uuid::Uuid::nil(),
                founder_uui: String::new(),
                group_id: uuid::Uuid::nil(),
                group_name: String::new(),
                group_picture: uuid::Uuid::nil(),
                mature_publish: false,
                membership_fee: 0,
                open_enrollment: false,
                owner_role_id: uuid::Uuid::nil(),
                service_location: String::new(),
                show_in_list: false,
                member_count: 0,
                role_count: 0,
            }
        };
        assert_eq!(
            group_record_of(&group_record(&plain)).expect("the record"),
            plain
        );
    }

    /// A key the reply does not hold, or holds as the C# null, is the field's
    /// own default and not a throw — the `dict[key] != null` half of every test
    /// in the readers ([`value`] 372-385). One key of each of the four field
    /// helpers is asked, present and then null: `value` is the one function all
    /// four go through, so a key that fell through to a parse would throw here
    /// and a key that kept a written value would not read as the default. Each
    /// reader is given a reply holding one key and nothing else, which is also
    /// the absent case for the other fourteen, eight, five and one.
    #[test]
    fn an_absent_or_null_key_answers_the_default() {
        let group = group_record_of(&one_text("AllowPublish", "True")).expect("a bool key");
        assert!(group.allow_publish, "the key the reply holds is read");
        assert_eq!(
            group.membership_fee, 0,
            "the fourteen keys the reply does not hold are the default"
        );
        assert_eq!(group.group_id, uuid::Uuid::nil());
        assert_eq!(group.charter, "");
        let record = group_record_of(&FieldMap::from_iter([(
            "AllowPublish".to_string(),
            Field::Null,
        )]))
        .expect("a null is a value the reader skips");
        assert!(!record.allow_publish, "a null key answers the default");

        let member = members_record_of(&FieldMap::from_iter([(
            "AgentID".to_string(),
            Field::Str("00000000-0000-4000-8000-000000000004".to_string()),
        )]))
        .expect("a string key");
        assert_eq!(member.agent_id, "00000000-0000-4000-8000-000000000004");
        assert_eq!(member.agent_powers, 0);
        // `AgentID` is the one field whose absent answer is not the empty text:
        // it is `UUID.Zero.ToString()` (330), because the C# field is a string.
        assert_eq!(
            members_record_of(&FieldMap::new())
                .expect("an empty reply")
                .agent_id,
            "00000000-0000-0000-0000-000000000000"
        );

        let role = roles_record_of(&FieldMap::from_iter([(
            "Powers".to_string(),
            Field::Str("140737488355336".to_string()),
        )]))
        .expect("a u64 key");
        assert_eq!(role.powers, 140737488355336);
        assert_eq!(role.members, 0);
        assert_eq!(role.name, "");

        let role_member = role_members_record_of(&FieldMap::from_iter([(
            "MemberID".to_string(),
            Field::Str(
                "00000000-0000-4000-8000-000000000004;http://home.example/;Resident One"
                    .to_string(),
            ),
        )]))
        .expect("an identifier key");
        assert_eq!(
            role_member.member_id,
            "00000000-0000-4000-8000-000000000004;http://home.example/;Resident One"
        );
        assert_eq!(role_member.role_id, uuid::Uuid::nil());
    }

    /// The pin throws on a reply element it cannot parse — `FormatException`
    /// from `bool.Parse`, `Int32.Parse` or `UInt64.Parse`,
    /// `InvalidCastException` from `UUID.Parse` — and its client lets the throw
    /// reach the caller, which the hypergrid service answers as one refusal. All
    /// of them are the same observable answer, so [`ReadError`] is one error and
    /// not three (363-367). Each reader is asked with a text its field's parse
    /// refuses, and with the one text the constructor takes where
    /// `UUID.TryParse` would not.
    #[test]
    fn a_reader_refuses_what_its_field_cannot_take() {
        for (key, text) in [
            ("AllowPublish", "maybe"),
            ("MembershipFee", "1.5"),
            ("GroupID", "not-an-id"),
        ] {
            assert!(
                group_record_of(&one_text(key, text)).is_err(),
                "{key}={text:?} is refused"
            );
        }
        for (key, text) in [
            ("AcceptNotices", "yes"),
            ("Contribution", "9223372036854775808"),
            ("AgentPowers", "-1"),
            ("AgentPowers", "18446744073709551616"),
        ] {
            assert!(
                members_record_of(&one_text(key, text)).is_err(),
                "{key}={text:?} is refused"
            );
        }
        for (key, text) in [
            ("Powers", "-1"),
            ("Members", ""),
            ("RoleID", "00000000-0000-4000-8000-00000000000"),
        ] {
            assert!(
                roles_record_of(&one_text(key, text)).is_err(),
                "{key}={text:?} is refused"
            );
        }
        assert!(role_members_record_of(&one_text("RoleID", "")).is_err());

        // A leading id with a tail constructs, where `UUID.TryParse` would
        // refuse the whole (`omv_uuid_ctor` 419-427), so the role member's id
        // reaches the record as its head.
        assert_eq!(
            role_members_record_of(&one_text(
                "RoleID",
                "00000000-0000-0000-0000-0000000000b3;http://home.example/;Resident One"
            ))
            .expect("the constructor takes a head"),
            RoleMemberRecord {
                role_id: id(179),
                member_id: String::new(),
            }
        );
    }
}
