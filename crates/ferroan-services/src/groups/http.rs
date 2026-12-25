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
//   Addons/OpenSim.Addons.Groups/Remote/GroupsServiceRobustConnector.cs
//     151-166 and 180-189 (ProcessRequest), 196-251 (Dispatch),
//     297-328 (GETGROUP), 389-444 (GETMEMBERSHIP), 446-479 (GETGROUPMEMBERS),
//     533-559 (GETBANS), 580-611 (GETGROUPROLES), 613-644 (GETROLEMEMBERS),
//     676-708 (GETAGENTROLES), 861-900 (GETNOTICES), 902-926 (FINDGROUPS),
//     931-943 (NullResult, FailureResult)
//     253-295 (PUTGROUP), 330-365 (ADDAGENTTOGROUP), 367-387
//     (REMOVEAGENTFROMGROUP), 481-513 (PUTROLE), 515-531 (REMOVEROLE),
//     561-578 (BAN), 646-674 (AGENTROLE), 710-751 (SETACTIVE),
//     753-771 (UPDATEMEMBERSHIP), 773-820 (INVITE), 822-859 (ADDNOTICE)
//   Addons/OpenSim.Addons.Groups/GroupsExtendedData.cs 133-193
//     (GroupRecord(Dictionary), the request-side parse PUTGROUP runs)
//   The two parts of ProcessRequest 141-189 Q33d left are ported now (P1.10f,
//     Q33f): the SecretKey gate at 143-149 answers a 403 with an empty body
//     when a key is set and the request does not carry the key header, and
//     the change-notifier branch at 173-179 tells `change_notice.rs`'s
//     notifier of each change to a group one of the nine write methods made.
//     The gate's refusal warning drops the pin's remote endpoint, which this
//     router does not carry; docs/found/Q33f.md records that and the rest.
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Source/OpenSim.Server.Base/ServerUtils.cs 293-353 (ParseQueryString)
//   and 417-458 (BuildXmlResponse) are a reference, not a ported source:
//   no code is copied from them, `ferroan-http` already ports both
//   (crates/ferroan-http/src/query.rs and crates/ferroan-http/src/xml.rs),
//   and this file calls those two.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `POST /groups`: the Groups V2 Robust connector's reads (Q33d) and writes
//! (Q33e, P1.10e).

use std::sync::OnceLock;

use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use ferroan_http::{Field, FieldMap, build_xml_response, parse_query_string};
use uuid::Uuid;

use super::service::{GroupsError, GroupsService};
use super::wire;

/// `groups.request-bytes`: the whole `POST /groups` body. The pin reads it with
/// a `StreamReader` and no cap.
pub const REQUEST_BYTES: usize = 1024 * 1024;

/// `groups.query-bytes`: the `FINDGROUPS` `Query` text. The pin passes it to a
/// bound `LIKE` parameter with no cap.
pub const QUERY_BYTES: usize = 8192;

/// `groups.ban-entries`: the entries one `BAN` request may carry. The pin
/// splits `AgentIDs` with no count bound (connector 571), so the body's own
/// bound caps the bytes and not the work each entry costs in `BanAgents` or
/// `UnbanAgents`; this one bounds the split itself — the `take` builds at
/// most one entry past the cap whatever the body carries — and refuses past
/// the cap before the first statement, answering the failure document as
/// `groups.query-bytes` does and reporting the capped count as the store's
/// bounds report one more than their cap.
pub const BAN_ENTRIES: usize = 4096;

/// The content type of every reply this file sends, the key gate's 403
/// included: `GroupsServicePostHandler` does not override `ContentType`, so
/// the server's default stands — `BaseRequestHandler.cs` 36-39 answers
/// `application/xml`, and `BaseHttpServer.cs` 729 sets it on the response
/// before `Handle` runs.
const CONTENT_TYPE: &str = "application/xml";

#[derive(Clone)]
pub struct GroupsHttp {
    service: std::sync::Arc<GroupsService>,
    /// `[Groups] SecretKey` (`GroupsServiceRobustConnector.cs` 60), empty
    /// when the key is absent or empty, which is when the gate at 143-149
    /// never runs (`m_secretKey.Length > 0`).
    secret_key: String,
    /// The change notifier the key selects (84-111), when one could be built:
    /// a key is set and a grid service answered for the region servers' list.
    notifier: Option<std::sync::Arc<dyn super::change_notice::ChangeNotifier>>,
    /// The grid pool the notifier's server list opened, closed with the
    /// service's own pools. The pin's connector never disposes its notifier
    /// either, and neither does this.
    grid_closer: Option<ferroan_db::PoolCloser>,
}

/// The handler threw, or the store refused: `Dispatch` catches the exception
/// and answers [`failure`], as `GroupsServiceRobustConnector.cs` 245-250 does.
struct Thrown;

impl From<GroupsError> for Thrown {
    fn from(error: GroupsError) -> Self {
        tracing::debug!("groups handler: {error}");
        Thrown
    }
}

type Handled = Result<FieldMap, Thrown>;

impl GroupsHttp {
    pub fn new(service: GroupsService) -> Self {
        Self {
            service: std::sync::Arc::new(service),
            secret_key: String::new(),
            notifier: None,
            grid_closer: None,
        }
    }

    /// The connector as `[Groups] SecretKey` leaves it: the key the gate at
    /// 143-149 compares, the notifier the key selects (84-111), and the grid
    /// pool the notifier's server list opened.
    pub fn with_key(
        service: GroupsService,
        secret_key: String,
        notifier: Option<std::sync::Arc<dyn super::change_notice::ChangeNotifier>>,
        grid_closer: Option<ferroan_db::PoolCloser>,
    ) -> Self {
        Self {
            service: std::sync::Arc::new(service),
            secret_key,
            notifier,
            grid_closer,
        }
    }

    pub fn service(&self) -> &GroupsService {
        &self.service
    }

    /// The key the gate at 143-149 compares, empty when none is set.
    #[cfg(test)]
    pub(crate) fn secret_key(&self) -> &str {
        &self.secret_key
    }

    /// The notifier the key selected (84-111), when one was built.
    #[cfg(test)]
    pub(crate) fn notifier(
        &self,
    ) -> Option<&std::sync::Arc<dyn super::change_notice::ChangeNotifier>> {
        self.notifier.as_ref()
    }

    pub fn pool_occupancy(&self) -> (u32, u32) {
        self.service.pool_occupancy()
    }

    /// Close both pools the service opened (see [`GroupsService::close`]),
    /// and the notifier's grid pool when the key opened one.
    pub async fn close(&self) {
        self.service.close().await;
        if let Some(closer) = &self.grid_closer {
            closer.clone().close().await;
        }
    }

    pub fn into_router(self) -> Router {
        Router::new()
            .route("/groups", axum::routing::post(post_groups))
            .with_state(self)
    }
}

async fn post_groups(
    State(http): State<GroupsHttp>,
    headers: axum::http::HeaderMap,
    body: Body,
) -> axum::response::Response {
    // `ProcessRequest` 143-149: the gate answers before the body is read,
    // and its 403 keeps the content type every reply here carries
    // (`BaseHttpServer.cs` 729 sets it before `Handle` runs). The pin's
    // warning names the remote endpoint with the refusal, and this router
    // does not carry connect info, so the line names neither
    // (`docs/found/Q33f.md`).
    if !http.secret_key.is_empty()
        && !super::change_notice::key_matches(
            &http.secret_key,
            headers
                .get(super::change_notice::KEY_HEADER)
                .and_then(|value| value.to_str().ok()),
        )
    {
        tracing::warn!(
            "[Groups.Handler]: refused a request: it did not carry the groups SecretKey"
        );
        return (
            StatusCode::FORBIDDEN,
            [(header::CONTENT_TYPE, CONTENT_TYPE)],
            Vec::new(),
        )
            .into_response();
    }
    // The bound gates the copy: `to_bytes` stops at the cap, so an oversized
    // body never becomes a String.
    let Ok(bytes) = axum::body::to_bytes(body, REQUEST_BYTES).await else {
        ferroan_diag::refuse(
            ferroan_diag::GROUPS_REQUEST_BYTES,
            ferroan_diag::Kind::Hard,
            REQUEST_BYTES as u64,
            (REQUEST_BYTES + 1) as u64,
            "groups",
        );
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    // `StreamReader` drops a UTF-8 byte order mark, and the body is trimmed.
    let text = String::from_utf8_lossy(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes));
    let reply = match parse_query_string(text.trim()) {
        Ok(request) => {
            let reply = dispatch(&http.service, &request).await;
            // The pin tells the notifier of a change after its dispatch
            // answered and returns that reply (173-179), a refusal included.
            if let Some(notifier) = &http.notifier {
                tell_of_change(notifier, &request);
            }
            reply
        }
        Err(_) => Err(Thrown),
    };
    let bytes = match reply {
        Ok(fields) => build_xml_response(&fields)
            .map(String::into_bytes)
            .unwrap_or_else(|_| failure()),
        Err(Thrown) => failure(),
    };
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, CONTENT_TYPE)],
        bytes,
    )
        .into_response()
}

/// The pin's change branch (173-179): a method that changes what a region
/// caches about a group, with a `GroupID` that parses, tells the notifier
/// after the dispatch answered. The id parses with `UUID.TryParse`'s
/// acceptance (174), not the constructor's the handlers use, so a tailed or a
/// hypergrid-spelled `GroupID` tells nothing; the zero id tells nothing (174);
/// and the agent is the `AgentID` text as the form stored it, `null` when the
/// key is absent (`aid?.ToString()`, 178), which [`ChangeNotifier::changed`]
/// drops when empty (`GroupsChangeNotice.cs` 228-229).
fn tell_of_change(
    notifier: &std::sync::Arc<dyn super::change_notice::ChangeNotifier>,
    request: &FieldMap,
) {
    let Some(method) = request.get("METHOD").map(form_text) else {
        return;
    };
    if !super::change_notice::changes_a_group(&method) {
        return;
    }
    let Some(group) = request.get("GroupID").map(form_text) else {
        return;
    };
    let Some(changed) = super::model::omv_uuid_parsed(&group) else {
        return;
    };
    if changed.is_nil() {
        return;
    }
    let agent = request.get("AgentID").map(form_text);
    notifier.changed(changed, agent.as_deref());
}

/// `FailureResult()` (937-943): the failure document, built once.
pub(crate) fn failure() -> Vec<u8> {
    static DOCUMENT: OnceLock<Vec<u8>> = OnceLock::new();
    DOCUMENT
        .get_or_init(|| {
            build_xml_response(&null_result("Unknown method"))
                .map(String::into_bytes)
                .unwrap_or_default()
        })
        .clone()
}

/// `NullResult(result, reason)` (931-935).
pub(crate) fn null_result(reason: &str) -> FieldMap {
    FieldMap::from_iter([
        ("RESULT".to_string(), Field::Str("NULL".to_string())),
        ("REASON".to_string(), Field::Str(reason.to_string())),
    ])
}

/// One record under `RESULT`.
pub(crate) fn result(fields: FieldMap) -> FieldMap {
    FieldMap::from_iter([("RESULT".to_string(), Field::Map(fields))])
}

/// `dict["m-" + i++]`, the numbered list a handler answers.
pub(crate) fn numbered(prefix: &str, records: Vec<FieldMap>) -> FieldMap {
    let mut dict = FieldMap::new();
    for (index, record) in records.into_iter().enumerate() {
        dict.insert(wire::numbered(prefix, index), Field::Map(record));
    }
    dict
}

/// `Dispatch` (196-251): the method switch, reads (Q33d) and writes (Q33e).
/// A method the switch does not name reaches the fall-through at 243-250 and
/// answers the failure document, as an unknown method does.
async fn dispatch(service: &GroupsService, request: &FieldMap) -> Handled {
    let method = match request.get("METHOD") {
        Some(field) => form_text(field),
        // `if (!request.ContainsKey("METHOD")) return FailureResult();` (165-166)
        None => return Err(Thrown),
    };
    match method.as_str() {
        "PUTGROUP" => put_group(service, request).await,
        "GETGROUP" => get_group(service, request).await,
        "ADDAGENTTOGROUP" => add_agent_to_group(service, request).await,
        "REMOVEAGENTFROMGROUP" => remove_agent_from_group(service, request).await,
        "GETMEMBERSHIP" => get_membership(service, request).await,
        "GETGROUPMEMBERS" => get_group_members(service, request).await,
        "PUTROLE" => put_role(service, request).await,
        "REMOVEROLE" => remove_role(service, request).await,
        "GETGROUPROLES" => get_group_roles(service, request).await,
        "GETROLEMEMBERS" => get_role_members(service, request).await,
        "AGENTROLE" => agent_role(service, request).await,
        "GETAGENTROLES" => get_agent_roles(service, request).await,
        "SETACTIVE" => set_active(service, request).await,
        "UPDATEMEMBERSHIP" => update_membership(service, request).await,
        "INVITE" => invite(service, request).await,
        "ADDNOTICE" => add_notice(service, request).await,
        "GETNOTICES" => get_notices(service, request).await,
        "FINDGROUPS" => find_groups(service, request).await,
        "GETBANS" => get_bans(service, request).await,
        "BAN" => ban(service, request).await,
        _ => {
            tracing::debug!("[GROUPS HANDLER]: unknown method request: {method}");
            Err(Thrown)
        }
    }
}

/// `GETGROUP` (297-328). The pin reads `RequestingAgentID` for presence and
/// then calls `.ToString()` on it (301-305), which no value from
/// `ParseQueryString` can make throw; `GetGroupRecord` ignores the text
/// (`GroupsService.cs` 250-262), so only the presence test is observable.
async fn get_group(service: &GroupsService, request: &FieldMap) -> Handled {
    if present(request, "RequestingAgentID").is_none() {
        return Ok(null_result("Bad network data"));
    }
    let mut record = None;
    if let Some(value) = present(request, "GroupID") {
        let group_id = parse_id(&form_text(value))?;
        record = service.group_by_id(group_id).await?;
    } else if let Some(value) = present(request, "Name") {
        record = service.group_by_name(&form_text(value)).await?;
    }
    match record {
        None => Ok(null_result("Group not found")),
        Some(record) => Ok(result(wire::group_record(&record))),
    }
}

/// `GETMEMBERSHIP` (389-444). The pin tests `RequestingAgentID` and `AgentID`
/// together (393) and reads `RequestingAgentID` at 401, which
/// `GetAgentActiveMembership`, `GetAgentGroupMembership` and
/// `GetAgentGroupMemberships` all ignore, so only the presence test is
/// observable. `ALL` is a presence test too, not a value (402).
async fn get_membership(service: &GroupsService, request: &FieldMap) -> Handled {
    let (Some(_requesting), Some(agent)) = (
        present(request, "RequestingAgentID"),
        present(request, "AgentID"),
    ) else {
        return Ok(null_result("Bad network data"));
    };
    let agent = form_text(agent);
    let mut group_id = Uuid::nil();
    if let Some(value) = present(request, "GroupID") {
        group_id = parse_id(&form_text(value))?;
    }
    // `bool all = request.ContainsKey("ALL");` — presence only, not the value.
    if present(request, "ALL").is_none() {
        let membership = if group_id.is_nil() {
            service.active_membership(&agent).await?
        } else {
            service.membership(&agent, group_id).await?
        };
        return Ok(match membership {
            None => null_result("No such membership"),
            Some(record) => result(wire::membership_record(&record)),
        });
    }
    let memberships = service.memberships(&agent).await?;
    if memberships.is_empty() {
        return Ok(null_result("No memberships"));
    }
    let records: Vec<FieldMap> = memberships.iter().map(wire::membership_record).collect();
    Ok(result(numbered("m-", records)))
}

/// `GETGROUPMEMBERS` (446-479).
async fn get_group_members(service: &GroupsService, request: &FieldMap) -> Handled {
    let Some((requesting, group_id)) = group_and_requester(request)? else {
        return Ok(null_result("Bad network data"));
    };
    let members = service.group_members(&requesting, group_id).await?;
    if members.is_empty() {
        return Ok(null_result("No members"));
    }
    let records: Vec<FieldMap> = members.iter().map(wire::members_record).collect();
    Ok(result(numbered("m-", records)))
}

/// `GETBANS` (533-559). Unlike the others it tests only for null, so a group
/// with no ban answers `RESULT` `OK` and an empty `BANS` list.
async fn get_bans(service: &GroupsService, request: &FieldMap) -> Handled {
    let Some(requesting) = present(request, "RequestingAgentID") else {
        return Ok(null_result("Bad network data"));
    };
    let Some(group) = present(request, "GroupID") else {
        return Ok(null_result("Bad network data"));
    };
    let bans = service
        .group_bans(&form_text(requesting), parse_id(&form_text(group))?)
        .await?;
    let Some(bans) = bans else {
        return Ok(null_result("Insufficient permission"));
    };
    let records: Vec<FieldMap> = bans.iter().map(wire::ban_record).collect();
    Ok(FieldMap::from_iter([
        ("RESULT".to_string(), Field::Str("OK".to_string())),
        ("BANS".to_string(), Field::Map(numbered("b-", records))),
    ]))
}

/// `GETGROUPROLES` (580-611). The empty answer's reason is the pin's own
/// `"No members"`, a copy of the members handler's.
async fn get_group_roles(service: &GroupsService, request: &FieldMap) -> Handled {
    let Some((_requesting, group_id)) = group_and_requester(request)? else {
        return Ok(null_result("Bad network data"));
    };
    let roles = service.group_roles(group_id).await?;
    if roles.is_empty() {
        return Ok(null_result("No members"));
    }
    let records: Vec<FieldMap> = roles.iter().map(wire::roles_record).collect();
    Ok(result(numbered("r-", records)))
}

/// `GETROLEMEMBERS` (613-644).
async fn get_role_members(service: &GroupsService, request: &FieldMap) -> Handled {
    let Some((requesting, group_id)) = group_and_requester(request)? else {
        return Ok(null_result("Bad network data"));
    };
    let members = service.group_role_members(&requesting, group_id).await?;
    if members.is_empty() {
        return Ok(null_result("No members"));
    }
    let records: Vec<FieldMap> = members.iter().map(wire::role_members_record).collect();
    Ok(result(numbered("rm-", records)))
}

/// `GETAGENTROLES` (676-708). `GetAgentGroupRoles` ignores
/// `RequestingAgentID` (`GroupsService.cs` 699-724), so the pin's read of it at
/// 686 is not observable.
async fn get_agent_roles(service: &GroupsService, request: &FieldMap) -> Handled {
    let (Some(_requesting), Some(group), Some(agent)) = (
        present(request, "RequestingAgentID"),
        present(request, "GroupID"),
        present(request, "AgentID"),
    ) else {
        return Ok(null_result("Bad network data"));
    };
    let roles = service
        .agent_roles(&form_text(agent), parse_id(&form_text(group))?)
        .await?;
    if roles.is_empty() {
        return Ok(null_result("No members"));
    }
    let records: Vec<FieldMap> = roles.iter().map(wire::roles_record).collect();
    Ok(result(numbered("r-", records)))
}

/// `GETNOTICES` (861-900): one notice by id, or every notice of a group.
/// `NoticeID` is tested before `GroupID` (869, 878). Both service reads ignore
/// `RequestingAgentID` (`GroupsService.cs` 897-922), so the pin's reads of it
/// are not observable.
async fn get_notices(service: &GroupsService, request: &FieldMap) -> Handled {
    if present(request, "RequestingAgentID").is_none() {
        return Ok(null_result("Bad network data"));
    }
    if let Some(value) = present(request, "NoticeID") {
        let notice = service.notice(parse_id(&form_text(value))?).await?;
        return Ok(match notice {
            None => null_result("NO such notice"),
            Some(info) => result(wire::notice_info(&info)),
        });
    }
    if let Some(value) = present(request, "GroupID") {
        let notices = service.notices(parse_id(&form_text(value))?).await?;
        if notices.is_empty() {
            return Ok(null_result("No notices"));
        }
        let records: Vec<FieldMap> = notices.iter().map(wire::notice_record).collect();
        return Ok(result(numbered("n-", records)));
    }
    Ok(null_result("Bad OP in request"))
}

/// `FINDGROUPS` (902-926). The C# has no `else` after its
/// `NullResult(result, "Bad network data")` at 907, so the handler falls
/// through to `FindGroups`, whose `request["Query"]` throws for the missing key
/// and `Dispatch` answers the failure document. A missing `RequestingAgentID`
/// or a missing `Query` therefore answers `Unknown method`, never
/// `Bad network data`; both reads below throw, and the discarded
/// `NullResult` is unobservable because `FailureResult` builds a new document.
async fn find_groups(service: &GroupsService, request: &FieldMap) -> Handled {
    let Some(requesting) = present(request, "RequestingAgentID") else {
        return Err(Thrown);
    };
    let Some(query) = present(request, "Query") else {
        return Err(Thrown);
    };
    let _ = form_text(requesting);
    let query = form_text(query);
    let bytes = query.len();
    if bytes > QUERY_BYTES {
        ferroan_diag::refuse(
            ferroan_diag::GROUPS_QUERY_BYTES,
            ferroan_diag::Kind::Hard,
            QUERY_BYTES as u64,
            bytes as u64,
            "groups",
        );
        return Err(Thrown);
    }
    let hits = service.find_groups(&query).await?;
    if hits.is_empty() {
        return Ok(null_result("No hits"));
    }
    let records: Vec<FieldMap> = hits.iter().map(wire::find_hit).collect();
    Ok(result(numbered("n-", records)))
}

// ------------------------------------------------------------ the writes

/// `HandleAddOrUpdateGroup` (253-295). `GroupsDataUtils.GroupRecord(request)`
/// (257) runs before the two key tests (258), so a record whose text does not
/// parse answers the failure document even when `RequestingAgentID` or `OP` is
/// missing, and an `op` that is neither `ADD` nor `UPDATE` answers the record
/// of the request's own `GroupID` unchanged — or the null result of its empty
/// reason when that id is zero or absent.
async fn put_group(service: &GroupsService, request: &FieldMap) -> Handled {
    let record = group_request(request)?;
    let (Some(requesting), Some(op)) = (
        present(request, "RequestingAgentID"),
        present(request, "OP"),
    ) else {
        return Ok(null_result("Bad network data"));
    };
    let requesting = form_text(requesting);
    let op = form_text(op);
    // `grec.GroupID`, which the `ADD` branch overwrites with the new group's
    // id and the other two leave as the request carried it.
    let mut group_id = record.group_id;
    let mut reason = String::new();
    if op == "ADD" {
        let (id, why) = service
            .create_group(
                &requesting,
                &record.group_name,
                &record.charter,
                record.show_in_list,
                record.group_picture,
                record.membership_fee,
                record.open_enrollment,
                record.allow_publish,
                record.mature_publish,
                record.founder_id,
            )
            .await?;
        group_id = id;
        reason = why;
    } else if op == "UPDATE" {
        service
            .update_group(
                &requesting,
                record.group_id,
                &record.charter,
                record.show_in_list,
                record.group_picture,
                record.membership_fee,
                record.open_enrollment,
                record.allow_publish,
                record.mature_publish,
            )
            .await?;
    }
    if !group_id.is_nil() {
        // `grec = m_GroupsService.GetGroupRecord(RequestingAgentID,
        // grec.GroupID);` (281): the record after the write, or the pin's
        // "Internal Error" when the read answers none.
        return Ok(match service.group_by_id(group_id).await? {
            None => null_result("Internal Error"),
            Some(group) => result(wire::group_record(&group)),
        });
    }
    Ok(null_result(&reason))
}

/// `HandleAddAgentToGroup` (330-365). The success reply is the joiner's
/// membership read back through `GetAgentGroupMembership` (353), and the
/// refusal carries the service's own reason.
async fn add_agent_to_group(service: &GroupsService, request: &FieldMap) -> Handled {
    let (Some(requesting), Some(agent), Some(group), Some(role)) = (
        present(request, "RequestingAgentID"),
        present(request, "AgentID"),
        present(request, "GroupID"),
        present(request, "RoleID"),
    ) else {
        return Ok(null_result("Bad network data"));
    };
    let group_id = parse_id(&form_text(group))?;
    let role_id = parse_id(&form_text(role))?;
    let agent = form_text(agent);
    let requesting = form_text(requesting);
    // `if (request.ContainsKey("AccessToken")) token = ...` (346-347).
    let token = match present(request, "AccessToken") {
        Some(field) => form_text(field),
        None => String::new(),
    };
    let (ok, reason) = service
        .add_agent_to_group(&requesting, &agent, group_id, role_id, &token)
        .await?;
    if !ok {
        return Ok(null_result(&reason));
    }
    Ok(match service.membership(&agent, group_id).await? {
        None => null_result("Internal error"),
        Some(record) => result(wire::membership_record(&record)),
    })
}

/// `HandleRemoveAgentFromGroup` (367-387). The refusal's reason carries the
/// request's own `AgentID` text (380), not the member principal the service
/// resolved.
async fn remove_agent_from_group(service: &GroupsService, request: &FieldMap) -> Handled {
    let (Some(requesting), Some(agent), Some(group)) = (
        present(request, "RequestingAgentID"),
        present(request, "AgentID"),
        present(request, "GroupID"),
    ) else {
        return Ok(null_result("Bad network data"));
    };
    let group_id = parse_id(&form_text(group))?;
    let agent = form_text(agent);
    if !service
        .remove_agent_from_group(&form_text(requesting), &agent, group_id)
        .await?
    {
        return Ok(null_result(&format!("Insufficient permissions. {agent}")));
    }
    Ok(result_str("true"))
}

/// `HandlePutRole` (481-513). The service's `reason` has no reader here —
/// `HandlePutRole` never looks at it (499, 504) — so a refusal answers
/// `False` and nothing else.
async fn put_role(service: &GroupsService, request: &FieldMap) -> Handled {
    let (
        Some(requesting),
        Some(group),
        Some(role),
        Some(name),
        Some(description),
        Some(title),
        Some(powers),
        Some(op),
    ) = (
        present(request, "RequestingAgentID"),
        present(request, "GroupID"),
        present(request, "RoleID"),
        present(request, "Name"),
        present(request, "Description"),
        present(request, "Title"),
        present(request, "Powers"),
        present(request, "OP"),
    )
    else {
        return Ok(null_result("Bad network data"));
    };
    let op = form_text(op);
    let mut success = false;
    if op == "ADD" {
        success = service
            .add_group_role(
                &form_text(requesting),
                parse_id(&form_text(group))?,
                parse_id(&form_text(role))?,
                &form_text(name),
                &form_text(description),
                &form_text(title),
                powers_u64(powers)?,
            )
            .await?;
    } else if op == "UPDATE" {
        success = service
            .update_group_role(
                &form_text(requesting),
                parse_id(&form_text(group))?,
                parse_id(&form_text(role))?,
                &form_text(name),
                &form_text(description),
                &form_text(title),
                powers_u64(powers)?,
            )
            .await?;
    }
    Ok(result_str(if success { "True" } else { "False" }))
}

/// `HandleRemoveRole` (515-531). The void service call answers `"true"` even
/// when the permission test or the Everyone and owners-role guards (434-464)
/// refused, because the handler assigns it after the call unconditionally
/// (526).
async fn remove_role(service: &GroupsService, request: &FieldMap) -> Handled {
    let (Some(requesting), Some(group), Some(role)) = (
        present(request, "RequestingAgentID"),
        present(request, "GroupID"),
        present(request, "RoleID"),
    ) else {
        return Ok(null_result("Bad network data"));
    };
    service
        .remove_group_role(
            &form_text(requesting),
            parse_id(&form_text(group))?,
            parse_id(&form_text(role))?,
        )
        .await?;
    Ok(result_str("true"))
}

/// `HandleBan` (561-578). `OP == "ADD"` bans and every other OP unbans (572),
/// and the handler discards the service's reason (`out _`, 573).
async fn ban(service: &GroupsService, request: &FieldMap) -> Handled {
    let (Some(requesting), Some(group), Some(op), Some(agents)) = (
        present(request, "RequestingAgentID"),
        present(request, "GroupID"),
        present(request, "OP"),
        present(request, "AgentIDs"),
    ) else {
        return Ok(null_result("Bad network data"));
    };
    let requester = form_text(requesting);
    let group_id = parse_id(&form_text(group))?;
    // `Split(',', StringSplitOptions.RemoveEmptyEntries |
    // StringSplitOptions.TrimEntries)` (571): .NET's `TrimEntries` takes
    // every Unicode whitespace character, as Rust's `str::trim` does, and the
    // empty entries the split leaves are dropped.
    let agents: Vec<String> = form_text(agents)
        .split(',')
        .map(str::trim)
        .filter(|agent| !agent.is_empty())
        .map(str::to_string)
        .take(BAN_ENTRIES + 1)
        .collect();
    if agents.len() > BAN_ENTRIES {
        ferroan_diag::refuse(
            ferroan_diag::GROUPS_BAN_ENTRIES,
            ferroan_diag::Kind::Hard,
            BAN_ENTRIES as u64,
            agents.len() as u64,
            "groups",
        );
        return Err(Thrown);
    }
    let done = if form_text(op) == "ADD" {
        service.ban_agents(&requester, group_id, &agents).await?
    } else {
        service.unban_agents(&requester, group_id, &agents).await?
    };
    // `done.ToString().ToLowerInvariant()` (575).
    Ok(result_str(if done { "true" } else { "false" }))
}

/// `HandleAgentRole` (646-674). An `op` that is neither `ADD` nor `DELETE`
/// leaves `success` false (658) and answers `False`.
async fn agent_role(service: &GroupsService, request: &FieldMap) -> Handled {
    let (Some(requesting), Some(group), Some(role), Some(agent), Some(op)) = (
        present(request, "RequestingAgentID"),
        present(request, "GroupID"),
        present(request, "RoleID"),
        present(request, "AgentID"),
        present(request, "OP"),
    ) else {
        return Ok(null_result("Bad network data"));
    };
    let op = form_text(op);
    let mut success = false;
    if op == "ADD" {
        success = service
            .add_agent_to_group_role(
                &form_text(requesting),
                &form_text(agent),
                parse_id(&form_text(group))?,
                parse_id(&form_text(role))?,
            )
            .await?;
    } else if op == "DELETE" {
        success = service
            .remove_agent_from_group_role(
                &form_text(requesting),
                &form_text(agent),
                parse_id(&form_text(group))?,
                parse_id(&form_text(role))?,
            )
            .await?;
    }
    Ok(result_str(if success { "True" } else { "False" }))
}

/// `HandleSetActive` (710-751). The `op == "ROLE"` branch without `RoleID`
/// (741), and any `op` that is neither `GROUP` nor `ROLE`, answer a document
/// with no `RESULT` key at all: the handler builds the response from the
/// empty `result` dictionary (748), which `BuildXmlResponse` renders as an
/// empty `ServerResponse`.
async fn set_active(service: &GroupsService, request: &FieldMap) -> Handled {
    let (Some(requesting), Some(group), Some(agent), Some(op)) = (
        present(request, "RequestingAgentID"),
        present(request, "GroupID"),
        present(request, "AgentID"),
        present(request, "OP"),
    ) else {
        return Ok(null_result("Bad network data"));
    };
    let op = form_text(op);
    if op == "GROUP" {
        let group_id = parse_id(&form_text(group))?;
        return Ok(
            match service
                .set_agent_active_group(&form_text(requesting), &form_text(agent), group_id)
                .await?
            {
                None => null_result("Internal error"),
                Some(record) => result(wire::membership_record(&record)),
            },
        );
    }
    if op == "ROLE"
        && let Some(role) = present(request, "RoleID")
    {
        service
            .set_agent_active_group_role(
                &form_text(requesting),
                &form_text(agent),
                parse_id(&form_text(group))?,
                parse_id(&form_text(role))?,
            )
            .await?;
        return Ok(result_str("true"));
    }
    Ok(FieldMap::new())
}

/// `HandleUpdateMembership` (753-771). The void service call answers
/// `"true"` even when the self test (868-872) or the membership test
/// (874-876) refused.
async fn update_membership(service: &GroupsService, request: &FieldMap) -> Handled {
    let (Some(requesting), Some(agent), Some(group), Some(accept), Some(list)) = (
        present(request, "RequestingAgentID"),
        present(request, "AgentID"),
        present(request, "GroupID"),
        present(request, "AcceptNotices"),
        present(request, "ListInProfile"),
    ) else {
        return Ok(null_result("Bad network data"));
    };
    let accept_notices = csharp_bool(accept)?;
    let list_in_profile = csharp_bool(list)?;
    service
        .update_membership(
            &form_text(requesting),
            &form_text(agent),
            parse_id(&form_text(group))?,
            accept_notices,
            list_in_profile,
        )
        .await?;
    Ok(result_str("true"))
}

/// `HandleInvite` (773-820). The first test is `RequestingAgentID` and
/// `InviteID` (777); `OP` is then read and throws on the missing key (785),
/// which `Dispatch` answers as the failure document. The `InviteID` itself is
/// parsed only inside the branch that runs, so an op the switch does not
/// know answers `Bad OP in request` even behind an id that would not parse —
/// and an `ADD` missing one of its three keys falls through the whole chain
/// to the same answer (816).
async fn invite(service: &GroupsService, request: &FieldMap) -> Handled {
    let (Some(requesting), Some(invite_field)) = (
        present(request, "RequestingAgentID"),
        present(request, "InviteID"),
    ) else {
        return Ok(null_result("Bad network data"));
    };
    let op = match present(request, "OP") {
        Some(field) => form_text(field),
        None => return Err(Thrown),
    };
    let requesting = form_text(requesting);
    if op == "ADD" {
        if let (Some(group), Some(role), Some(agent)) = (
            present(request, "GroupID"),
            present(request, "RoleID"),
            present(request, "AgentID"),
        ) {
            let success = service
                .add_agent_to_group_invite(
                    &requesting,
                    parse_id(&form_text(invite_field))?,
                    parse_id(&form_text(group))?,
                    parse_id(&form_text(role))?,
                    &form_text(agent),
                )
                .await?;
            return Ok(result_str(if success { "True" } else { "False" }));
        }
    } else if op == "DELETE" {
        service
            .remove_agent_to_group_invite(&requesting, parse_id(&form_text(invite_field))?)
            .await?;
        return Ok(result_str("true"));
    } else if op == "GET" {
        return Ok(
            match service
                .agent_to_group_invite(parse_id(&form_text(invite_field))?)
                .await?
            {
                Some(info) => result(wire::invite_info(&info)),
                None => result_str("NULL"),
            },
        );
    }
    Ok(null_result("Bad OP in request"))
}

/// `HandleAddNotice` (822-859). `HasAttachment` is one of the seven required
/// keys (826-828); the four attachment fields are read only when present
/// (839-846), each with the parse the pin names: `byte.Parse`, the text, the
/// constructor's id, and the text.
async fn add_notice(service: &GroupsService, request: &FieldMap) -> Handled {
    let (
        Some(requesting),
        Some(group),
        Some(notice),
        Some(from),
        Some(subject),
        Some(message),
        Some(has_attachment),
    ) = (
        present(request, "RequestingAgentID"),
        present(request, "GroupID"),
        present(request, "NoticeID"),
        present(request, "FromName"),
        present(request, "Subject"),
        present(request, "Message"),
        present(request, "HasAttachment"),
    )
    else {
        return Ok(null_result("Bad network data"));
    };
    let has_att = csharp_bool(has_attachment)?;
    let mut att_type = 0u8;
    let mut att_name = String::new();
    let mut att_owner = String::new();
    let mut att_item = Uuid::nil();
    if let Some(field) = present(request, "AttachmentType") {
        att_type = csharp_u8(field)?;
    }
    if let Some(field) = present(request, "AttachmentName") {
        att_name = form_text(field);
    }
    if let Some(field) = present(request, "AttachmentItemID") {
        att_item = parse_id(&form_text(field))?;
    }
    if let Some(field) = present(request, "AttachmentOwnerID") {
        att_owner = form_text(field);
    }
    let success = service
        .add_group_notice(
            &form_text(requesting),
            parse_id(&form_text(group))?,
            parse_id(&form_text(notice))?,
            &form_text(from),
            &form_text(subject),
            &form_text(message),
            has_att,
            att_type,
            &att_name,
            att_item,
            &att_owner,
        )
        .await?;
    Ok(result_str(if success { "True" } else { "False" }))
}

/// `result["RESULT"] = text` (382, 526, 745, 766, 800), the bare-value
/// answers, in the pin's own casing.
fn result_str(text: &str) -> FieldMap {
    FieldMap::from_iter([("RESULT".to_string(), Field::Str(text.to_string()))])
}

/// `GroupsDataUtils.GroupRecord(Dictionary<string, object>)` (133-193): the
/// request-side parse `HandleAddOrUpdateGroup` runs at 257. Every id is
/// `UUID.Parse` (148, 156, 164 and 176), and the pin's own assembly answers
/// `Parse` with the constructor's acceptance — a leading id with any tail
/// constructs, the tail ignored, measured over thirty-eight spellings beside
/// `TryParse` on `UtopiaSkye.OpenMetaverse.Types` 1.2.9 in
/// `docs/found/Q33e.md` — so these ids take [`parse_id`]'s acceptance too;
/// the flags are `bool.Parse` (140, 167, 173, 184) and the fee and the two
/// counts `Int32.Parse` (170, 187, 190), so a request whose id, flag or
/// number does not parse answers the failure document even where the value it
/// carries is one PUTGROUP never reads: `MemberCount`, `RoleCount`,
/// `OwnerRoleID`, `FounderUUI` and `ServiceLocation` join the rest as fields
/// the handler parses or reads and discards.
struct GroupRequest {
    allow_publish: bool,
    charter: String,
    founder_id: Uuid,
    founder_uui: String,
    group_id: Uuid,
    group_name: String,
    group_picture: Uuid,
    mature_publish: bool,
    membership_fee: i32,
    open_enrollment: bool,
    owner_role_id: Uuid,
    service_location: String,
    show_in_list: bool,
    member_count: i32,
    role_count: i32,
}

/// The fifteen keys, each read as the pin reads it: present and parseable or
/// the C# default — `GroupRecord`'s field initializers (`GroupData.cs` 37-38,
/// 43), so the three enrollment and publish flags start true and `ShowInList`
/// false. A `ParseQueryString` value is never null, so the pin's `!= null`
/// half of each test (139 and after) is always taken for a key that is
/// present, and a list answers .NET's type name, which no parse accepts.
fn group_request(request: &FieldMap) -> Result<GroupRequest, Thrown> {
    let mut parsed = GroupRequest {
        allow_publish: true,
        charter: String::new(),
        founder_id: Uuid::nil(),
        founder_uui: String::new(),
        group_id: Uuid::nil(),
        group_name: String::new(),
        group_picture: Uuid::nil(),
        mature_publish: true,
        membership_fee: 0,
        open_enrollment: true,
        owner_role_id: Uuid::nil(),
        service_location: String::new(),
        show_in_list: false,
        member_count: 0,
        role_count: 0,
    };
    if let Some(field) = present(request, "AllowPublish") {
        parsed.allow_publish = csharp_bool(field)?;
    }
    if let Some(field) = present(request, "Charter") {
        parsed.charter = form_text(field);
    }
    if let Some(field) = present(request, "FounderID") {
        parsed.founder_id = parse_id(&form_text(field))?;
    }
    if let Some(field) = present(request, "FounderUUI") {
        parsed.founder_uui = form_text(field);
    }
    if let Some(field) = present(request, "GroupID") {
        parsed.group_id = parse_id(&form_text(field))?;
    }
    if let Some(field) = present(request, "GroupName") {
        parsed.group_name = form_text(field);
    }
    if let Some(field) = present(request, "InsigniaID") {
        parsed.group_picture = parse_id(&form_text(field))?;
    }
    if let Some(field) = present(request, "MaturePublish") {
        parsed.mature_publish = csharp_bool(field)?;
    }
    if let Some(field) = present(request, "MembershipFee") {
        parsed.membership_fee = csharp_i32(field)?;
    }
    if let Some(field) = present(request, "OpenEnrollment") {
        parsed.open_enrollment = csharp_bool(field)?;
    }
    if let Some(field) = present(request, "OwnerRoleID") {
        parsed.owner_role_id = parse_id(&form_text(field))?;
    }
    if let Some(field) = present(request, "ServiceLocation") {
        parsed.service_location = form_text(field);
    }
    if let Some(field) = present(request, "ShownInList") {
        parsed.show_in_list = csharp_bool(field)?;
    }
    if let Some(field) = present(request, "MemberCount") {
        parsed.member_count = csharp_i32(field)?;
    }
    if let Some(field) = present(request, "RoleCount") {
        parsed.role_count = csharp_i32(field)?;
    }
    Ok(parsed)
}

/// `bool.Parse(request[key].ToString())` (140, 167, 173, 184, 764 and 834):
/// the pinned runtime's boolean rule [`crate::dotnet::parse_bool`] carries.
fn csharp_bool(field: &Field) -> Result<bool, Thrown> {
    crate::dotnet::parse_bool(&form_text(field)).ok_or_else(|| {
        tracing::debug!("[GROUPS HANDLER]: a boolean in the request is not a boolean");
        Thrown
    })
}

/// `Int32.Parse(request[key].ToString())` (170, 187 and 190).
fn csharp_i32(field: &Field) -> Result<i32, Thrown> {
    crate::dotnet::parse_i32(&form_text(field)).ok_or_else(|| {
        tracing::debug!("[GROUPS HANDLER]: an integer in the request is not an integer");
        Thrown
    })
}

/// `UInt64.Parse(request["Powers"].ToString())` (499 and 504): the .NET
/// unsigned-integer edges [`super::model::parse_u64`] carries, the same rule
/// the stored `Powers` column is read with.
fn powers_u64(field: &Field) -> Result<u64, Thrown> {
    super::model::parse_u64(&form_text(field)).map_err(|_| {
        tracing::debug!(
            "[GROUPS HANDLER]: a Powers value in the request is not an unsigned integer"
        );
        Thrown
    })
}

/// `byte.Parse(request["AttachmentType"].ToString())` (840).
fn csharp_u8(field: &Field) -> Result<u8, Thrown> {
    crate::dotnet::parse_u8(&form_text(field)).ok_or_else(|| {
        tracing::debug!("[GROUPS HANDLER]: an attachment type in the request is not a byte");
        Thrown
    })
}

/// The two keys `GETGROUPMEMBERS`, `GETGROUPROLES` and `GETROLEMEMBERS` all
/// test first, and the id they parse: `request["RequestingAgentID"].ToString()`
/// and `new UUID(request["GroupID"].ToString())`. `None` is the pin's
/// `"Bad network data"`; a `GroupID` that is not an id throws instead.
fn group_and_requester(request: &FieldMap) -> Result<Option<(String, Uuid)>, Thrown> {
    let (Some(requesting), Some(group)) = (
        present(request, "RequestingAgentID"),
        present(request, "GroupID"),
    ) else {
        return Ok(None);
    };
    Ok(Some((form_text(requesting), parse_id(&form_text(group))?)))
}

/// `request.ContainsKey(key)`, which is what every handler tests first.
fn present<'a>(request: &'a FieldMap, key: &str) -> Option<&'a Field> {
    request.get(key)
}

/// `request[key].ToString()` for a value `ParseQueryString` can store. A list
/// or a nested map answers .NET's type name, which no id, integer or boolean
/// accepts, so the C# throws on it and this refuses it the same way.
pub(crate) fn form_text(field: &Field) -> String {
    match field {
        Field::Str(text) => text.clone(),
        Field::Bool(true) => "True".to_string(),
        Field::Bool(false) => "False".to_string(),
        Field::Int(number) => number.to_string(),
        Field::Uuid(text) => text.clone(),
        Field::List(_) => "System.Collections.Generic.List`1[System.String]".to_string(),
        Field::Map(_) => {
            "System.Collections.Generic.Dictionary`2[System.String,System.Object]".to_string()
        }
        Field::Null => String::new(),
    }
}

/// `new UUID(request[key].ToString())`, which throws on text the constructor
/// refuses. That acceptance is [`super::model::omv_uuid_ctor`]'s, and it is
/// wider than `UUID.TryParse`'s: a leading id with trailing text constructs, so
/// `…00000000000ax`, `…00000000000a%0A` and the Hypergrid UUI form
/// `…00000000000a;http://grid/;Name` all reach the record, and
/// `fixtures/groups/service.json` records each one against the pin.
/// `group_request`'s four record ids come here too: the pin reads them with
/// `UUID.Parse` (`GroupsExtendedData.cs` 148, 156, 164 and 176), and the pin's
/// own assembly answers `Parse` with this acceptance — thirty-eight spellings
/// probed side by side with `TryParse`, every tail included, in
/// `docs/found/Q33e.md`.
fn parse_id(text: &str) -> Result<Uuid, Thrown> {
    super::model::omv_uuid_ctor(text).map_err(|_| {
        tracing::debug!("[GROUPS HANDLER]: an id in the request is not a UUID");
        Thrown
    })
}
