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
//   Source/OpenSim.Services.LLLoginService/LLLoginResponse.cs (ConvertFriendListItem 777-794,
//     BuddyList 1162-1209)
//   Source/OpenSim.Framework/Util.cs (ParseUniversalUserIdentifier 4333-4340)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `ConvertFriendListItem` and the `BuddyList` the reply's `buddy-list` key
//! carries (P1.13f, Q36f).
//!
//! The pin's constructor calls `ConvertFriendListItem(friendsList)` at
//! LLLoginResponse.cs 259 and stores the answer in `m_buddyList` (1117–1120),
//! so the list is never null on the path `LLLoginService` runs: an empty
//! friends array answers an empty list, and both serializers write
//! `buddy-list` as an empty array. The null the tests at 586 and 717 read is
//! reachable only through the `BuddList` setter, and
//! [`super::keys::to_hashtable`] and [`super::keys::to_osd_map`] answer it.
//!
//! Two of the pin's behaviours here are bugs it keeps, and both are recorded
//! in `fixtures/login/request-keys.json` and replayed by
//! `crates/ferroan-services/tests/login_keys.rs`:
//!
//! - `AddNewBuddy` (1166–1172) tests `Buddies.Contains(buddy)`. `BuddyInfo`
//!   (1184–1208) is a class that overrides neither `Equals` nor
//!   `GetHashCode`, so `List<BuddyInfo>.Contains` compares references and
//!   every entry `ConvertFriendListItem` builds is a fresh one. The dedupe
//!   never fires: two friends rows with the same identifier and the same two
//!   flag sets both reach the reply. TB384 records it.
//! - The `-1` test at 782 runs before the identifier test at 785, and the
//!   `BuddyInfo` the first builds at 784 is thrown away when the second
//!   refuses. Neither is observable — both entries are skipped — but the
//!   order is the pin's and [`convert_friend_list_item`] keeps it.
//!
//! `BuddyID` is overwritten at 788 with `friendID.ToString()`, the canonical
//! uuid text, so a `Friend` carrying the universal identifier's name, URL and
//! secret halves contributes the uuid alone. The raw string the constructor at
//! 784 stores never reaches the reply.

use crate::dotnet::universal_user_identifier;
use crate::friends::FriendInfo;

use super::keys::ReplyHash;

/// `BuddyList.BuddyInfo` (1184–1208): the two rights flags and the identifier.
///
/// The pin's field initialisers are `1` and `1` (1186–1187), and
/// `ConvertFriendListItem` overwrites both at 789–790 before the entry is
/// added, so no entry the reply carries holds a default.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuddyInfo {
    /// `BuddyRightsHave`, from `FriendInfo.TheirFlags` (789): the permissions
    /// the friend has granted this user.
    pub buddy_rights_have: i32,
    /// `BuddyRightsGiven`, from `FriendInfo.MyFlags` (790): the permissions
    /// this user has granted the friend.
    pub buddy_rights_given: i32,
    /// `BuddyID` (788): the canonical uuid text of `FriendInfo.Friend`.
    pub buddy_id: String,
}

impl BuddyInfo {
    /// `ToHashTable` (1200–1207): the three members in the order the pin adds
    /// them. The two rights are `int`s and the identifier a `string`, which is
    /// what [`HashValue`] carries to both serializers.
    pub fn to_hash_table(&self) -> ReplyHash {
        ReplyHash::Buddy {
            buddy_rights_have: self.buddy_rights_have,
            buddy_rights_given: self.buddy_rights_given,
            buddy_id: self.buddy_id.clone(),
        }
    }
}

/// `BuddyList` (1162–1209): the entries in the order `AddNewBuddy` added them.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BuddyList {
    /// `Buddies` (1164), the `List<BuddyInfo>` the reply reads in order.
    pub buddies: Vec<BuddyInfo>,
}

impl BuddyList {
    /// `AddNewBuddy` (1166–1172). The pin's `Contains` test is reference
    /// equality on a class with no `Equals` override, so it is always false
    /// for an entry this loop just built and every entry is added; see the
    /// module note and TB384.
    pub fn add_new_buddy(&mut self, buddy: BuddyInfo) {
        self.buddies.push(buddy);
    }

    /// `ToArray` (1174–1182): one hash per entry, in the list's order.
    pub fn to_array(&self) -> Vec<ReplyHash> {
        self.buddies.iter().map(BuddyInfo::to_hash_table).collect()
    }
}

/// `ConvertFriendListItem` (777–794): the reply's buddy list for one friends
/// fetch.
///
/// An entry is skipped when `TheirFlags` is `-1` (782–783) or when
/// `Util.ParseUniversalUserIdentifier` refuses its `Friend` (785–786, the
/// `junk entry` the pin's own comment names); the accepted entry's
/// `BuddyID` is the parsed uuid's text and not the stored string, and its two
/// flags come from `TheirFlags` and `MyFlags` (789–790).
///
/// `friends` is what `LLLoginService.cs` 656–662 fetched: empty when no
/// friends service is configured, so the answer is an empty list and not a
/// null one.
pub fn convert_friend_list_item(friends: &[FriendInfo]) -> BuddyList {
    let mut list = BuddyList::default();
    for friend in friends {
        if friend.their_flags == -1 {
            continue;
        }
        // The pin builds the entry here (784) and discards it when the
        // identifier below is junk; building it after the test answers the
        // same list and allocates nothing for a refused row.
        let Some(friend_id) = universal_user_identifier(&friend.friend) else {
            continue;
        };
        list.add_new_buddy(BuddyInfo {
            buddy_rights_have: friend.their_flags,
            buddy_rights_given: friend.my_flags,
            buddy_id: friend_id.to_string(),
        });
    }
    list
}
