// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Stable limit ids. `docs/LIMITS.md` must list every one, and `cargo xtask
//! check` fails when a const here is missing from that file or from a call site.

pub const AVATAR_ROWS: &str = "avatar.rows";
pub const AVATAR_ROW_BYTES: &str = "avatar.row-bytes";
pub const BAKES_BYTES: &str = "bakes.bytes";
pub const BAKES_ID_BYTES: &str = "bakes.id-bytes";
pub const BAKES_UPLOAD_BYTES: &str = "bakes.upload-bytes";
pub const BAKES_LOCAL_ASSETS: &str = "bakes.local-assets";
pub const HTTP_POST_BODY: &str = "http.post-body";
pub const HTTP_ASSET_BODY: &str = "http.asset-body";
pub const HTTP_XML_CHARS: &str = "http.xml-chars";
pub const HTTP_XML_DEPTH: &str = "http.xml-depth";
pub const HTTP_QUERY_BYTES: &str = "http.query-bytes";
pub const HTTP_FIELDS: &str = "http.fields";
pub const HTTP_LIST_ITEMS: &str = "http.list-items";
pub const HTTP_BUILT_BYTES: &str = "http.built-bytes";
pub const HTTP_RESPONSE_BODY: &str = "http.response-bytes";
/// Silence on an accepted connection before its first request line arrives
/// (`http.header-timeout`, Q822): the pin's `TimeoutFirstLine`
/// (`HttpClientContext.cs` 42, Pin10 `7dbaf74dd6`), 10 s, measured from
/// `LastActivityTimeMS` while `FirstRequestLineReceived` is false
/// (`ContextTimeoutManager.cs` 267-275). The readout's configured value is the
/// budget in milliseconds and the observed value is the elapsed milliseconds.
pub const HTTP_HEADER_TIMEOUT: &str = "http.header-timeout";
/// Silence on an accepted connection after its first request line and before
/// its header block ends (`http.request-timeout`, Q822): the pin's
/// `TimeoutRequestReceived` (`HttpClientContext.cs` 43), 30 s, measured from
/// `LastActivityTimeMS` while `FullRequestReceived` is false
/// (`ContextTimeoutManager.cs` 278-286).
pub const HTTP_REQUEST_TIMEOUT: &str = "http.request-timeout";
/// Silence on a connection whose header block has ended and whose response has
/// not been written yet (`http.max-idle`, Q822): the pin's `TimeoutMaxIdle`
/// (`HttpClientContext.cs` 45), 3 minutes, measured from `LastActivityTimeMS`
/// (`ContextTimeoutManager.cs` 311-316). This is the bound a slow handler runs
/// under, so it is the one a grid's own database waits have to fit inside.
pub const HTTP_MAX_IDLE: &str = "http.max-idle";
/// Silence on an idle keep-alive connection after its response was written
/// (`http.idle-timeout`, Q822): the pin's `TimeoutKeepAlive`
/// (`HttpClientContext.cs` 46, 58-65), which `HttpResponse.Send` overwrites
/// with `m_keepAlive * 1000` on every keep-alive response
/// (`HttpResponse.cs` 328-346) from the 60 s default at `HttpResponse.cs` 19,
/// and clamps at `MAXKEEPALIVE`, 120 s (`HttpClientContext.cs` 21).
pub const HTTP_IDLE_TIMEOUT: &str = "http.idle-timeout";
/// Open connections one Ferroan process holds across all of its listeners
/// (`http.connections`, Q822). The pin caps nothing: `OSHttpListener`'s accept
/// loop has no connection counter and `HttpContextFactory.m_activeContexts` is
/// written and removed from but its `Count` is never read
/// (`HttpListener.cs` 123-209, `HttpContextFactory.cs` 15, 49, 63).
pub const HTTP_CONNECTIONS: &str = "http.connections";
/// Open connections one peer address holds on one Ferroan process
/// (`http.connections-per-peer`, Q822). The pin's only per-client concurrency
/// bound is `BasicDosProtectorOptions.MaxConcurrentSessions`
/// (`BasicDOSProtector.cs` 266), which no site in the pin sets above its 0
/// default, so no per-address bound is active there either.
pub const HTTP_CONNECTIONS_PER_PEER: &str = "http.connections-per-peer";
pub const INVENTORY_FETCH_FOLDERS: &str = "inventory.fetch-folders";
pub const INVENTORY_FETCH_ITEMS: &str = "inventory.fetch-items";
pub const INVENTORY_FETCH_LLSD: &str = "inventory.fetch-llsd";
pub const INVENTORY_REPLY: &str = "inventory.reply";
pub const INVENTORY_ROWS: &str = "inventory.rows";
pub const INVENTORY_ROW_BYTES: &str = "inventory.row-bytes";
pub const INVENTORY_FIELDS: &str = "inventory.fields";
pub const INVENTORY_MULTI_IDS: &str = "inventory.multi-ids";
pub const INVENTORY_REPLY_ROWS: &str = "inventory.reply-rows";
pub const INVENTORY_CONTENT_ROWS: &str = "inventory.content-rows";
pub const INVENTORY_PARENT_WALK: &str = "inventory.parent-walk";
pub const INVENTORY_PURGE_DEPTH: &str = "inventory.purge-depth";
/// The nil folder ids a viewer removal packet carried, checked before the
/// delete (Q855). A rule and not a capacity: no nil id is admissible, so the
/// configured value is 0 and the observed one is the count that broke it, under
/// the convention `parcel.divide-walk` records. The pin has no such check.
pub const INVENTORY_REMOVE_NIL_FOLDER: &str = "inventory.remove-nil-folder";
/// A given copy's name or description in the bulk-update element's text
/// (`inventory.give-element-text`).
pub const INVENTORY_GIVE_ELEMENT_TEXT: &str = "inventory.give-element-text";
/// Bytes one prim's contents file may hold (`task-inventory.file-bytes`, Q856).
/// `RequestInventoryFile` assembles the whole text before it registers any of it
/// (`SceneObjectPartInventory.cs` 1582-1673 at Pin10) and caps nothing: the item
/// count is bounded only by `object.task-items` at 10,000 rows, and the two
/// variable-length fields the builder appends — each item's name and description,
/// 1658-1659 — are read out of the region database with no cut at all
/// (`createItemsTable` 1453-1454 declares both `typeof(String)` with no length,
/// and `buildItem` 1969-1999 takes them raw). Ferroan charges the text against
/// this bound while it is being built and refuses the file past it, so the
/// assembly cannot grow with whatever the stored text holds. The figure is the
/// download engine's own per-file bound (`xfer.file-bytes`), so a contents file
/// this builder admits is always one the engine would accept, and at
/// `object.task-items`' 10,000 items it leaves about a kilobyte of stored name and
/// description text per item. Charged on the refusal, under the route
/// `task-inventory`.
pub const TASK_INVENTORY_FILE_BYTES: &str = "task-inventory.file-bytes";
/// Bytes every prim's contents file may hold together
/// (`task-inventory.files-bytes`, Q856). The cache the pin does not need to bound
/// keeps one file per part that has ever been asked
/// (`SceneObjectPartInventory.cs` 44-49 and 62), and Ferroan's map outlives the
/// parts on the paths that remove a group without retiring the entry, so the
/// retained total grows with departures rather than with the parts the region
/// holds. Ferroan charges the total against this bound before a built file is
/// registered or cached. The figure is the download engine's own total
/// (`xfer.files-bytes`), so the cache never holds more bytes than the engine it
/// feeds. Charged on the refusal, under the route `task-inventory`.
pub const TASK_INVENTORY_FILES_BYTES: &str = "task-inventory.files-bytes";
/// Reads one viewer may hold open at once (`transfer.inflight`, Q939). The pin
/// bounds nothing: `MakeAssetRequest` (`LLClientView.cs` 13292-13309 at Pin10)
/// calls `m_assetService.Get` for every `TransferRequest` it admits and
/// `LocalAssetServiceConnector.Get` (231-265) hands each miss straight to the
/// connector's delegate, with no concurrency count, no queue depth and no
/// per-client figure anywhere in the asset layer, while `HandleTransferRequest`
/// (10192-10221) sends every `SimInventoryItem` request through
/// `Util.FireAndForget` onto the process-wide pool. Ferroan's frame thread does no
/// I/O (D39), so an admitted read leaves the frame as a job and the region's
/// transfer worker answers it, and this is the per-circuit half of the row's two
/// bounds: one viewer is one circuit's login scene, the count is kept per agent,
/// and a viewer that opens eight notecards at once holds its own whole allowance
/// and none of another's. The slot is taken before the job is queued and freed
/// when the answer lands, so a viewer at the bound hears nothing at all — which
/// is the pin's own answer to a read it has not served yet. Charged on the
/// refusal, under the route `transfer`.
pub const TRANSFER_INFLIGHT: &str = "transfer.inflight";
/// Bytes of transfer answer one viewer's feed still carries
/// (`transfer.bytes`, Q939). The pin has no figure: `SendAsset`
/// (`LLClientView.cs` 3726-3808 at Pin10) chunks the whole of `AssetInf.Data` at
/// 600 bytes a packet with no total in sight, and the only ceiling on what it
/// will carry is the asset service's own document, which `AssetClient` caps at
/// 16 MiB (`crates/ferroan-region/src/remote_asset.rs` 45) — so one viewer could
/// ask for sixteen megabytes eight times over and the region would send all of
/// it, paced by `ThrottleRates.Asset` (10500 B/s) and never dropped by it.
/// Ferroan measures an answer's size before it is chunked, where the figure is
/// first known, against what that viewer's feed still holds, and a viewer past
/// it is told nothing: the pin has no partial answer to fall back on either,
/// since `TransferInfo` and its `TransferPacket`s are cut together. The figure
/// is bytes **outstanding** and not bytes spent — `AvatarPackets` charges a
/// chunk as it queues it and gives it back as the circuit takes it
/// (`crates/ferroan-scene/src/avatars.rs` 1065-1190) — so it dies with the seat
/// rather than with the tally, and a relogin starts from zero with nothing to
/// clear. A session total would be a different and wrong bound: the circuit
/// drains the feed, so the total never comes down and the 129th read of an
/// ordinary session is refused forever. Charged on the refusal, under the route
/// `transfer`.
pub const TRANSFER_BYTES: &str = "transfer.bytes";
/// The asset-transfer jobs one region's queue holds and its transfer worker has
/// not taken yet (`region.transfer-jobs`, Q939). The pin queues nothing: every
/// admitted read runs on the process-wide thread pool
/// (`Util.FireAndForget` 10203-10207) or on the asset connector's own delegate
/// thread, and neither has a depth. Ferroan's frame posts the read and keeps
/// serving, so the queue is bounded here and a full one refuses the read the
/// silence the pin's refusals keep — no `TransferInfo`, no `TransferPacket`, no
/// `TransferAbort` — and reports here. The worker's inbox frees a slot as it
/// takes the job. A closed queue, no worker holding the receiver, is not this
/// bound: the frame logs its own line and the read is refused the same way. The
/// worker is the region's one transfer task
/// (`crates/ferroan-region/src/asset_transfer_drive.rs`).
pub const REGION_TRANSFER_JOBS: &str = "region.transfer-jobs";
pub const MAPIMAGE_POST_BODY: &str = "mapimage.post-body";
pub const MAPIMAGE_DATA_BYTES: &str = "mapimage.data-bytes";
pub const MAPIMAGE_IMAGE_SIZE: &str = "mapimage.image-size";
pub const MAPIMAGE_COORDS: &str = "mapimage.coords";
pub const MAPIMAGE_GET_FILE_NAME: &str = "mapimage.get-file-name";
pub const MAPIMAGE_TILE_FILE_BYTES: &str = "mapimage.tile-file-bytes";
pub const MAPIMAGE_ZOOM_QUEUE: &str = "mapimage.zoom-queue";
pub const MAPIMAGE_GET_WAIT: &str = "mapimage.get-wait";
/// The header walk's marker-iteration cap (`MAX_MARKER_SEGMENTS`, Q30). The
/// pin leaves the 256x256 test to Skia's `DecodeBounds` and bounds nothing,
/// while the port re-reads the markers itself, so a malformed file's walk
/// stops here instead of running on; the answer is the pin's — the water or
/// missing-tile fallback — and the readout is what tells that fallback apart
/// from a file that simply is not a maptile. The route names the service and
/// not one handler, because both the served GET and the zoom worker's
/// read-back reach the walk. The observed value is the cap plus one: the walk
/// stops at the cap, so the file's true marker count is unknown past it.
pub const MAPIMAGE_MARKER_SEGMENTS: &str = "mapimage.marker-segments";
pub const REGION_DISPATCH: &str = "region.dispatch";
pub const REGION_DISPATCH_CHILDREN: &str = "region.dispatch-children";
pub const REGION_OVERLAPPING_LOGINS: &str = "region.overlapping-logins";
/// One circuit's queued movement-complete events for the region's Hypergrid
/// arrival listener, past whose depth a fired event drops with this readout
/// (`crates/ferroan-client/src/circuit.rs` fires, `crates/ferroan-region`
/// arms and drains).
pub const REGION_MOVEMENT_LISTENER: &str = "region.movement-listener";
pub const UDP_CIRCUIT_INBOX: &str = "udp.circuit-inbox";
pub const UDP_PENDING_LOGINS: &str = "udp.pending-logins";
pub const UDP_PENDING_LOGIN_BURST: &str = "udp.pending-login-burst";
pub const UDP_DATAGRAM: &str = "udp.datagram";
/// The variable block count one datagram's count byte carries
/// (`ferroan_protocol::split::COUNT_MAX`). C# writes `(byte)Count` and wraps
/// past it; Ferroan's splitter caps a section per datagram and continues in
/// the next, so this fires only on a message the pin does not split, whose
/// list then refuses with `SplitError::ListTooLong` (`LLUDPServer.cs`
/// `SendPacket`, `Packet.ToBytesMultiple` in libopenmetaverse). The observed
/// value is the list's own length (Q884).
pub const UDP_COUNT_BYTE: &str = "udp.count-byte";
/// The fixed part of one split message — the header, the message number, the
/// Single and Multiple blocks and one count byte per Variable section —
/// against `Packet.MTU` (`ferroan_protocol::split::PACKET_MTU`). At or over
/// it no block can join any datagram; C# then repeats zero-count datagrams
/// for ever and Ferroan refuses with `SplitError::PrefixTooLarge`. The
/// observed value is the fixed length (Q884).
pub const UDP_SPLIT_PREFIX: &str = "udp.split-prefix";
/// The datagrams one split message may answer with, against the reliable
/// window's 256 (`ferroan_protocol::split::MAX_DATAGRAMS`, which is
/// `reliability::MAX_UNACKED`). C#'s `Packet.ToBytesMultiple` loops until
/// every block is written and `SendPacket` sends as many datagrams as that
/// answers, so the pin allocates one per block it cannot fit; Ferroan stops at
/// the budget with `SplitError::TooManyDatagrams` instead, because no
/// admission can ever take a message that leaves as more. The observed value
/// is the budget (Q884).
pub const UDP_SPLIT_DATAGRAMS: &str = "udp.split-datagrams";
/// The blocks one Variable section may hold for that budget to be worth
/// encoding them (`ferroan_protocol::split::MAX_SECTION_BLOCKS`, the budget
/// times `split::COUNT_MAX`). Every datagram writes one count byte per section
/// and caps it at 255, so a longer section can never leave in the budget and
/// is refused before a block is copied rather than after the packing has
/// allocated the datagrams that would carry it. The observed value is the
/// section's own length (Q884).
pub const UDP_SPLIT_SECTION: &str = "udp.split-section";
pub const UDP_ZERO_EXPANSION: &str = "udp.zero-expansion";
pub const UDP_PENDING_TELEPORTS: &str = "udp.pending-teleports";
pub const UDP_DEREZ_TRANSACTIONS: &str = "udp.derez-transactions";
pub const UDP_IMAGE_SEQUENCES: &str = "udp.image-sequences";
pub const UDP_WEARABLES_PENDING: &str = "udp.wearables-pending";
/// Queued world-map block requests for one agent (`WorldMapModule.cs` 975).
pub const UDP_MAP_BLOCK_QUEUE: &str = "udp.map-block-queue";
/// A world-map block request dropped for an agent inside its 30 second spam
/// block (`WorldMapModule.cs` 901 and 979).
pub const UDP_MAP_BLOCK_SPAM: &str = "udp.map-block-spam";
/// Queued map name searches for the region (`MapSearchModule.cs` 96-163). The
/// pin has no queue: the handler runs on the client's own thread and its grid
/// call blocks that thread. Ferroan's grid call runs on the region's name
/// worker, and this bound is what keeps a slow grid from growing its queue
/// without end.
pub const UDP_MAP_NAME_QUEUE: &str = "udp.map-name-queue";
pub const UDP_UNACKED: &str = "udp.unacked";
/// The datagrams one circuit's task outbox holds waiting to be sent
/// (`crates/ferroan-client/src/circuit.rs` `MAX_TASK_OUTBOX`). Every writer of
/// that queue is inside the bound, and the five are not alike: a message that
/// leaves as one datagram joins the outbox whatever the reliable window leaves,
/// because that is the entry the window's own sends already count slot by slot
/// and refusing it would drop the local teleport a backlog is queued behind, so
/// the outbox is what bounds it while the task throttle stalls and `drain_task`
/// puts the head back (`State::admits_whole`, which gates the two reply paths);
/// the entity and avatar paths take the window's remaining room and so cannot
/// exceed the window's 256 on their own; and the name search's alert in
/// `State::drain_map_blocks` is refused whole here too, being the last writer
/// that could push past the bound on its own. C#'s
/// `LLUDPClient.EnqueueOutgoing` queues on an unbounded
/// `DoubleLocklessQueue<OutgoingPacket>` and bounds nothing. The observed value
/// is the datagrams already waiting (Q884).
pub const UDP_TASK_OUTBOX: &str = "udp.task-outbox";
/// The avatar message one circuit holds while the reliable window is short of
/// the slots its whole message needs (`crates/ferroan-client/src/circuit.rs`
/// `held_avatar`). C# never holds: `SendPacket` splits and enqueues every
/// datagram it makes, so a reply whose datagrams do not all fit leaves anyway
/// and the viewer gets part of it. Ferroan refuses a split reply whole
/// (`udp.unacked`), which would drop a valid reply the window could carry once
/// it drains, so the head waits here — one message, never a queue — and the
/// messages behind it stay in the feed in the order the region sent them. The
/// observed value is 1 while a message waits (Q884).
pub const UDP_AVATAR_HOLD: &str = "udp.avatar-hold";
/// The datagrams the land bucket and the reliable window may hold together
/// before an avatar message that would join the bucket waits
/// (`State::land_room` and `State::bucket_room` gate `take_avatar_packets`;
/// `State::take_terrain_patches` takes the same room for the frame's patches).
/// The bucket is a queue of its own that `drain_land` empties on the ack gate
/// and the Land token bucket, so what it holds is a window commitment exactly as
/// the task outbox's is, and a producer that does not count it grows the bucket
/// past the window: the dwell replies a region writes for the avatar join it
/// (`OutPacket(pd, ThrottleOutPacketType.Land)`, `LLClientView.cs` 4437-4450)
/// accumulated 4,096 datagrams against a 256 window while the outstanding count
/// stayed at 51 (Q884). C# bounds the Land category's rate and not its depth:
/// `EnqueueOutgoing` appends to `m_packetOutboxes[Land]`, an unbounded
/// `DoubleLocklessQueue<OutgoingPacket>` (`LLUDPClient.cs` 156, 513-528), and
/// `DequeueOutgoing` spends the category's token bucket on what is already
/// queued there (546-580). The observed value is the datagrams the bucket and
/// the window hold when the message waits (Q884).
pub const UDP_LAND_ADMISSION: &str = "udp.land-admission";
/// The region-handle replies one circuit holds while the land bucket has no
/// room for them (`State::teleport_region_handle_resolved`,
/// `State::held_land`, `State::take_held_land`). A viewer asks for the handle of
/// a region before it shows or uses a landmark, and the pin writes that reply on
/// the Land category (`LLClientView.SendRegionHandle`, `LLClientView.cs` 3833 at
/// Pin10 `7dbaf74dd6`) and queues it there (`LLUDPClient.EnqueueOutgoing`,
/// `LLUDPClient.cs` 520), so it waits behind the bucket's ack gate and LAND
/// budget like every other Land message. `pending_land` is that queue and
/// [udp.land-admission](udp.land-admission.md) bounds what may join it; a reply
/// refused there would be lost for good, because the viewer's landmark list
/// waits on it and no later acknowledgement brings it back, so it waits in here
/// instead and leaves when the bucket resumes. The bound is the depth of the
/// seat's own queue (`server_teleport::SERVER_TELEPORT_QUEUE`), which is the
/// most replies a circuit can be holding at once, and both of this id's reports
/// carry it as the configured value. What the observed value is depends on
/// which of the two fired: 1 while a reply waits, reported when the hold is
/// taken and once per episode rather than again on every reply the stall holds,
/// and the cap plus one, `LAND_HOLD_REFUSED_DEPTH`, when the full hold refuses
/// one — the figure [udp.land-reply-hold](udp.land-reply-hold.md) records (Q916).
pub const UDP_LAND_REPLY_HOLD: &str = "udp.land-reply-hold";
/// The map replies one circuit holds while the land bucket has no room for the
/// rest of that request's set (`State::drain_map_blocks`, `State::held_map`).
/// One request's reply set and never a queue of sets: the pass takes another
/// set only once the one before it has gone whole, so a request's replies keep
/// the order `WorldMapModule.cs` 1095-1105 wrote them in — ten blocks to a
/// `SendMapBlock` call and the last region alone in the final call — and the
/// sets behind it wait in the worker's channel under
/// `region.map-block-replies`. The set's size is the grid read's own bound and
/// no cap is added on the rows, a `MapBlockRequest` returning what the pin
/// sends for it. C# holds nothing here either: `EnqueueOutgoing` appends to an
/// unbounded `DoubleLocklessQueue<OutgoingPacket>` (`LLUDPClient.cs` 156,
/// 513-528), so the pin's 261st reply for a 51 × 51 rectangle queues late and
/// still arrives, while the refusal this replaced let the bucket's 256
/// datagrams through and dropped the other five. The observed value is 1 while
/// a set waits, reported when the tail is held and once per episode rather than
/// again on every frame it stays held (Q884).
pub const UDP_MAP_HOLD: &str = "udp.map-hold";
/// The member rows one circuit holds while the task outbox has no room for the
/// rest of a (366)'s blocks (`State::held_members`, admitted by
/// `State::take_member_blocks`). A member list leaves as blocks of 25 and the
/// pin loses none of them however long it is: `HandleGroupMembersRequest` reads
/// `members.Count` once (`LLClientView.cs` 11950), writes that number into every
/// block's `GroupData.MemberCount` (11967) and walks the whole list with
/// `while (indx < memberCount)` (11952), and each packet it builds goes to
/// `LLUDPClient.EnqueueOutgoing`, which appends to an unbounded
/// `DoubleLocklessQueue<OutgoingPacket>` (`LLUDPClient.cs` 156, 513-528). A
/// refusal of the tail would therefore contradict the count the head advertises,
/// so the tail waits here and leaves as `State::drain_task` empties the outbox —
/// the hold-and-resume `udp.avatar-hold` and `udp.map-hold` give — and the
/// outbox's own bound is not moved: `udp.task-outbox` still refuses a message
/// that would push past its 1,024 queued datagrams, and a block that does not
/// fit waits here instead of being dropped.
///
/// The bound is over the **sum across lists** and not over one list, and a lone
/// list is admitted whatever its length: `groups.store-rows` bounds one read at
/// 100,000 rows, so a count of this circuit's on a single list would refuse a
/// list the pin answers, the refusal Q824 took back off the service's notice
/// path. What the sum bounds is the number of answers a circuit can hold at
/// once, which `client.group-requests` does not — that counts bridges in flight
/// and releases the slot when the bridge answers, before the blocks it answered
/// with have left. The observed value is the rows held when a block waits,
/// reported once per episode rather than again on every pass the tail stays
/// held, and the rows a refused list would have added when the sum is what
/// refused it; both are soft, a delay and a refusal respectively.
pub const UDP_GROUP_MEMBER_HOLD: &str = "udp.group-member-hold";
/// The (role, member) pairs one circuit may hold across every (373) answer
/// waiting for the task outbox (Q763, row P5.25). The same bound as
/// `udp.group-member-hold` over the same queue and the same configured figure,
/// and a separate id because the held rows are a different list: the two share
/// one policy in `State::take_member_blocks` and differ in the block they cut —
/// 32 pairs to the (374), 25 member rows to the (367) — so a readout that named
/// only one of them would leave the operator to guess which request had waited.
///
/// `HandleGroupRoleMembersRequest` (`LLClientView.cs` 12024-12068) reads
/// `mappings.Count` once at 12034, writes that number into every packet's
/// `AgentData.TotalPairs` at 12049 and walks the whole list with
/// `while (mappings.Count > 0)` at 12036, cutting 32 pairs to a packet at
/// 12039-12040. Each packet goes to `LLUDPClient.EnqueueOutgoing`, which bounds
/// nothing (`LLUDPClient.cs` 156, 513-528), so a refusal of the tail would
/// contradict the count the head advertises. What binds is the count and not the
/// width: a full block is the 1,087-byte datagram the recording measures, so
/// 3,125 packets —
/// the 100,000 rows `groups.store-rows` admits — cross `udp.task-outbox`'s 1,024
/// and `udp.unacked`'s 256 is not what stops them, a single-datagram message
/// bypassing the window check by design. The tail waits here and leaves as
/// `State::drain_task` empties the outbox, in the order the handler wrote it.
pub const UDP_GROUP_ROLE_MEMBER_HOLD: &str = "udp.group-role-member-hold";
pub const UDP_RETRIES: &str = "udp.retries";
pub const CLIENT_CHAT_QUEUE: &str = "client.chat-queue";
pub const CLIENT_GROUP_UPDATES: &str = "client.group-updates";
/// The group request bridges one circuit may have in flight (Q758): the 368
/// activate, the 237 name lookup, the 375 title list and the 351 profile. C#
/// registers all four async (`LLClientView.cs` 8534 and 8680-8683) and runs them
/// on the client's `m_asyncPacketProcess` job queue, bounded at 5000 jobs per
/// client and dropped past that (`JobEngine.cs` 66, 182-215). Every Ferroan
/// bridge holds one or two HTTP calls with 30 s timeouts, so the per-circuit cap
/// is much tighter. This counts a different queue from `client.group-updates`,
/// which is the 386's and whose bound Q745 chose.
pub const CLIENT_GROUP_REQUESTS: &str = "client.group-requests";
/// The `UUIDNameBlock` entries one `UUIDGroupNameRequest` (237) carries. The
/// pin's handler walks the packet's block list with no bound
/// (`LLClientView.cs` 8967-8981) and fires one group lookup per entry, so an
/// unbounded list is an unbounded fan-out from a single datagram on a remote
/// connector. Ferroan's own bound under AGENTS.md section 6; the pin has no
/// counterpart, and a request past it is refused whole rather than answered
/// partway.
pub const CLIENT_GROUP_NAMES: &str = "client.group-names";
/// The `InviteDataBlock` entries one `InviteGroupRequest` (349) carries (Q760,
/// row P5.26). `HandleInviteGroupRequest` (`LLClientView.cs` 12247-12260 at
/// Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) walks the packet's block
/// list with no bound and runs `GroupsModule.InviteGroup` (1408-1456) once per
/// entry, and each entry is a group read, an invite store and an instant message,
/// so an unbounded list is an unbounded fan-out from a single datagram on a
/// remote connector. The same 64 as `client.group-names`, being the same shape of
/// unbounded block list on the same queue. Ferroan's own bound under AGENTS.md
/// section 6; the pin has no counterpart, and a request past it is refused whole
/// rather than honoured partway.
pub const CLIENT_GROUP_INVITES: &str = "client.group-invites";
/// The text one `CreateGroupReply` (340) message field carries (Q759, row
/// P5.24c). `LLClientView.SendCreateGroupReply` (4469-4481 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) writes the message through the
/// one-argument `Utils.StringToBytes` overload, which has no cap of its own, and
/// the field is `Variable 1` in the template, so the pin writes a one-byte
/// length over text that can be longer and the reader takes the rest of the
/// packet for the next field — the shape `client.profile-text-bytes` records for
/// the (42) and the (184), which TB354 captured. Five call sites feed it in
/// `GroupsModule.CreateGroup` (968-1022): four are its own literals or one of
/// them with the configured `LevelGroupCreate` appended (974, 987, 999 and
/// 1013), all far under the width, and the fifth (1019) is the groups service's
/// own refusal reason, which on a remote connector is text from the grid.
/// Ferroan cuts the field to the width the template gives — 254 text bytes and
/// the NUL, on a character boundary — and reports the cut, the same decision
/// `client.profile-text-bytes` records for the same library behaviour. The
/// configured count is the bound and the observed count is the text's length in
/// bytes before the cut.
pub const CLIENT_GROUP_REPLY_BYTES: &str = "client.group-reply-bytes";
/// The two string fields one (59) notice block carries
/// (`client.group-notice-text-bytes`, Q767). `GroupNoticesListReply`'s `Data`
/// block is `Variable 2` over both strings, and the pin writes each through
/// `Util.StringToBytes256` (`LLClientView.cs` 12159-12160 at Pin10
/// `7dbaf74dd6`), the one-line wrapper `Util.cs` 2880-2882 defines over
/// `Utils.StringToBytes(str, 255)`: the first U+0000 ends the text, 254 bytes of
/// it fit, and the terminator is the 255th. Both fields are stored rows, and
/// `os_groups_notices.FromName` and `Subject` are `varchar(255)` at
/// `os_groups_Store.migrations` 68-69 — characters and not bytes, so a 128-character
/// three-byte subject is 384 UTF-8 bytes — with SQLite enforcing no length at all.
/// The cap is the pin's and Ferroan's bytes are the pin's; what was missing was the
/// readout, because `string_to_bytes` clipped silently. A text the stored row's own
/// NUL ended is the pin's rule and not a bound of Ferroan's and is not reported,
/// and neither is a text at or under the bound; only a cut the length bound took is,
/// with the action `truncate`. The configured count is the bound and the observed
/// count is the stored text's length in bytes before the cut.
pub const CLIENT_GROUP_NOTICE_TEXT_BYTES: &str = "client.group-notice-text-bytes";
/// The `GenericMessage` (261) bridges one circuit may have in flight (Q862).
/// C# registers 261 async (`LLClientView.cs` 8536) and runs every method on the
/// client's `m_asyncPacketProcess` job queue, bounded at 5000 jobs per client and
/// dropped past that (`JobEngine.cs` 66, 182-216). Every Ferroan bridge holds one
/// presence-service call with a 30 s timeout, so the per-circuit cap is much
/// tighter, and it counts a different queue from `client.group-requests` and from
/// `client.group-updates`: the two are never added together. A request past the
/// cap is dropped with a readout and that message gets no reply, which is what
/// the pin's 5000-job drop looks like from the viewer.
pub const CLIENT_GENERIC_REQUESTS: &str = "client.generic-requests";
/// The profile requests one circuit may have out at once (Q860, row
/// P5.107): the four generic-message methods `UserProfileModule` registers
/// (`UserProfileModule.cs` 433, 439, 440 and 445 at Pin10) — `avatarclassifiedsrequest`,
/// `avatarpicksrequest`, `pickinforequest` and `avatarnotesrequest`. C# runs them
/// on the client's `m_asyncPacketProcess` job queue, bounded at 5000 jobs per
/// client and dropped past that (`JobEngine.cs` 66, 182-215), and runs them **one
/// at a time**: the packet is registered async (`LLClientView.cs` 8536, queued at
/// 786) and `new JobEngine(name, name, 5000)` (555) passes the idle timeout and
/// leaves `m_concurrency` at its default of 1 (71, 75-81), so one JSON-RPC call
/// with its ten-second timeout (`WebUtil.PostToService(uri, request, 10000, true)`,
/// `JsonRpcRequestManager.cs` 90) holds that single worker while every later
/// message waits. The jobs of this row are not the whole of the queue they
/// travel on: since Q860's review fix the four methods and Q862's presence method
/// are **one queue and one worker**, because the pin's one engine carries both
/// halves of the one dictionary, so a flood of either does occupy the worker the
/// other needs — which is what happens at the pin too — and the two counts stay
/// their own. `client.group-requests` is a queue of the same shape beside them
/// and a third one, because the group bridges answer from another service; unlike
/// that one, which spawns a task per request, this has a worker and so its eight
/// are one running and seven queued.
/// The configured count is the bound and the observed count is the requests out
/// plus the one refused.
pub const CLIENT_PROFILE_REQUESTS: &str = "client.profile-requests";
/// The finished answers one circuit's serve loop has not yet written
/// (`client.async-answers`, Q860's review fix). Q860's fix put the two halves of
/// the pin's generic-message dictionary on one queue and one worker, because
/// `m_asyncPacketProcess` is one per client (`LLClientView.cs` 555) at a
/// concurrency of one (`JobEngine.cs` 71 and 75-81) and `HandleGenericMessage`
/// invokes whichever handler the one dictionary named inline (9006) inside the one
/// job `ProcessPacketMethod` queued (786); the answers those jobs finish come back
/// on one channel for the same reason, and its depth is the three admission caps
/// added, `client.generic-requests`, `client.profile-requests` and
/// `client.avatar-pickers`, 8, 8 and 4 — Q920 registered `PacketType.AvatarPickerRequest`
/// async on the pin's same engine (`LLClientView.cs` 8567) and put its jobs on
/// this queue as the (261) methods' are.
///
/// This is a bound of its own and not a restatement of those three, because the
/// worker lowers a row's count when it **sends** an answer and not when the serve
/// loop **drains** it. A loop that is slow or stopped lets finished answers pile
/// up while the counts fall back, and a later job's answer then finds the channel
/// full and is dropped: the viewer never gets a reply the region already sent,
/// which is the shape the pin's 5000-job drop has from the viewer at a far tighter
/// figure. The rows' own full arms are unreachable by contrast, an admitted
/// job occupying a slot of the same depth until the worker finishes it, and all
/// three stay reported rather than swallowed so a cap that moves without its
/// queue leaves a readout behind.
/// The configured count is the bound and the observed count is the bound plus the
/// one answer dropped.
pub const CLIENT_ASYNC_ANSWERS: &str = "client.async-answers";
/// The text one profile reply field carries (`client.profile-text-bytes`, Q860,
/// row P5.107). Two of the four replies write a string through the one-argument
/// `Utils.StringToBytes` overload, which has no cap of its own:
/// `SendAvatarClassifiedReply`'s `Name` (`LLClientView.cs` 4430) and
/// `SendPickInfoReply`'s `SimName` (4537). Both fields are `Variable 1` in the
/// template, so the pin writes a one-byte length over text that can be longer
/// and the reader takes the rest of the packet for the next field — the capture
/// `fixtures/parcel-info/observations.json` records for `RegionInfo.SimName`
/// (TB354). Ferroan cuts both to the width the template gives, 254 text bytes
/// and the NUL on a character boundary, and reports the cut. The other six
/// fields go through the two-argument overload at the width the pin passes and
/// need no bound. The configured count is the bound and the observed count is
/// the text's length in bytes before the cut.
pub const CLIENT_PROFILE_TEXT_BYTES: &str = "client.profile-text-bytes";
/// The one email the (400) `UserInfoReply` carries
/// (`client.user-info-email-bytes`, Q921). `SendUserInfoReply` writes it through
/// the one-argument `Utils.StringToBytes` (`LLClientView.cs` 4463 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), which caps nothing, over a
/// `Variable 2` template field, so the array the pin allocates is as long as the
/// text the profile service answered and the count it writes cannot hold it past
/// 65535. Ferroan narrows the array to that width before allocating it and
/// reports the narrowing. The configured count is the bound and the observed
/// count is the text's length in bytes before the cut.
pub const CLIENT_USER_INFO_EMAIL_BYTES: &str = "client.user-info-email-bytes";
/// The one description the (44) `ClassifiedInfoReply` carries
/// (`client.classified-desc-bytes`, Q921). `SendClassifiedInfoReply` writes it
/// through the one-argument `Utils.StringToBytes` (`LLClientView.cs` 4333 at
/// Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), which caps nothing, over a
/// `Variable 2` template field, so the array the pin allocates is as long as the
/// description the profile service answered and the count it writes cannot hold
/// it past 65535. The packet's other three texts are `Variable 1` and are
/// bounded under [`CLIENT_PROFILE_TEXT_BYTES`] instead; this id is the one field
/// of the (44) whose width is not 255. Ferroan narrows the array to 65535 before
/// allocating it and reports the narrowing. The configured count is the bound and
/// the observed count is the text's length in bytes before the cut.
pub const CLIENT_CLASSIFIED_DESC_BYTES: &str = "client.classified-desc-bytes";
/// The bridges one circuit has running for the viewer's (169)
/// (`client.avatar-properties`, Q885, row P5.47d). `LLClientView.cs` 8542
/// registers `PacketType.AvatarPropertiesRequest` async
/// (`new(HandleAvatarPropertiesRequest, true)`) and so runs it on the client's
/// one `m_asyncPacketProcess` engine (555), bounded at 5000 jobs per client and
/// dropped past that with a warning (`JobEngine.cs` 66, 182-215). Ferroan
/// spawns each bridge off the circuit loop and caps the in-flight bridges at 4
/// per circuit, because every one holds a post to the frame thread and the pin
/// runs these one at a time at a concurrency of one; a request past the cap is
/// dropped with a readout and that (169) gets no reply, which is the shape the
/// pin's 5000-job drop has from the viewer at a far tighter figure. A finished
/// answer past the channel's 4 slots is dropped with the same readout. This
/// counts a queue of its own and not `client.group-requests` or
/// `client.profile-requests`: the pin's one engine carries all three, but each
/// answers from a different place — the groups connector, the profile service
/// and the frame — and a cap shared between them would let a flood of one starve
/// the other two of slots they had not used. The configured count is the bound
/// and the observed count is the bridges out plus the one refused.
pub const CLIENT_AVATAR_PROPERTIES: &str = "client.avatar-properties";
/// The outbound room one (171)+(172) pair reserves before either packet is
/// queued (`client.avatar-properties-outbound`, Q885, row P5.47d). The NPC arm
/// raises two packets for every answered (169) (`UserProfileModule.cs`
/// 1650-1654) and both ride the task outbox, which `enqueue_task` appends to
/// with no capacity check, so a viewer that stops acknowledging — `drain_task`
/// holds while the unacked feed is past `ACK_STALL` — or a stalled task throttle
/// would let finished answers accumulate past every bound this row has. The
/// reservation is the reliable window's own headroom, `MAX_UNACKED` less the
/// task queue and the unacked feed, the measure `take_avatar_packets` and
/// `take_entity_updates` already take before they queue: a pair goes out only
/// while two slots are free and neither packet is queued when they are not.
/// C# has no outbound queue on this path to bound — `LLClientView.OutPacket`
/// (12928-12971) hands the packet to `LLUDPServer.SendPacket` (687-709) on the
/// calling thread and both replies leave there — so `pending_task` is
/// Ferroan's own queue and this bound is Ferroan's own figure, two being the
/// pair's width and no room for traffic that never came. The configured count
/// is the pair's width and the observed count is the window's free slots when
/// the pair was refused.
pub const CLIENT_AVATAR_PROPERTIES_OUTBOUND: &str = "client.avatar-properties-outbound";
/// The viewer's (26) picker jobs one circuit may have admitted and not yet
/// finished (`client.avatar-pickers`, Q920, row P6.46). C# registers
/// `PacketType.AvatarPickerRequest` async (`LLClientView.cs` 8567,
/// `new(HandleAvatarPickerRequest, true)`) and runs it on the client's one
/// `m_asyncPacketProcess` engine (555), bounded at 5000 jobs per client and
/// dropped past that with a warning (`JobEngine.cs` 66, 182-215) at a
/// concurrency of one (71, 75-81). Unlike the (169), whose NPC arm reads three
/// fields off a presence this region holds and calls no service
/// (`UserProfileModule.cs` 1647-1655), `UserManagementModule.GetUserData`
/// (`UserManagementModule.cs` 276-323 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) holds an HTTP post to the
/// account service, so the job rides this circuit's existing `AsyncEngine`
/// queue rather than a spawned task, and this counts a queue of its own and not
/// `client.group-requests`, `client.profile-requests` or
/// `client.avatar-properties`: the pin's one engine carries all four, but each
/// answers from a different place, and a cap shared between them would let a
/// flood of one starve the other three of slots they had not used. Four is
/// Ferroan's own figure and not the pin's, whose queue is 5000. The pin has **no
/// refusal path at all** — it queues the job and answers eventually — so a
/// request past this cap is dropped with a readout and that (26) gets no (28),
/// which is the shape the pin's 5000-job drop has from the viewer at a far
/// tighter figure; the divergence is recorded in [docs/found/Q920.md]. The
/// configured count is the bound and the observed count is the jobs in flight
/// plus the one refused.
pub const CLIENT_AVATAR_PICKERS: &str = "client.avatar-pickers";
/// The datagrams one (26) reply may leave as (`client.avatar-picker-datagrams`,
/// Q920). `LLClientView.SendAvatarPickerReply`
/// (`LLClientView.cs` 3096-3160 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) writes the whole reply into one
/// `UDPPacketBuffer` by hand and flushes it every time `pos` reaches
/// `LLUDPServer.MAXPAYLOAD - 120`, 1080 (3137 over `LLUDPServer.cs` 239), each
/// flush leaving on the Task category (3110, 3141, 3158). Nothing in the pin
/// bounds how many flushes one search makes: `UDPPacketBuffer.BUFFER_SIZE`
/// bounds a segment and not their number, and the list comes from the account
/// service and the name cache, cut only by `region.avatar-picker-rows`. 256 is
/// the arithmetic's own ceiling and no more — the widest row the (28) can carry
/// is 528 bytes (16 of id, a one-byte length and 255 of each name), so the
/// threshold fires after **two** rows and a 500-row reply leaves 250 of them;
/// the narrowest row, two empty names, is 18 bytes and 58 fit one flush, which
/// leaves 9. The figure is above the widest legal case and at the reliable
/// window's own reach (`udp.unacked`, `MAX_UNACKED` 256 at
/// `crates/ferroan-protocol/src/reliability.rs` 49), so it is a backstop and not
/// a cut, and the outer bound stays `udp.task-outbox`'s 1024. Ferroan's own
/// queue, not the pin's: the pin hands each buffer straight to `SendUDPPacket`.
/// The configured count is the bound and the observed count is the datagrams
/// the reply wanted.
pub const CLIENT_AVATAR_PICKER_DATAGRAMS: &str = "client.avatar-picker-datagrams";
/// One name field of one (28) row (`client.avatar-picker-name-bytes`, Q920).
/// `Utils.StringToBytes(name)` answers the text's whole UTF-8 length plus one
/// for the terminator (`UtilsConversions.cs` 1976-1988 at the libopenmetaverse
/// pin `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`), and the pin writes that
/// length through `(byte)tmp.Length` (`LLClientView.cs` 3122 and 3129), so a
/// name of 255 UTF-8 bytes makes a 256-byte array, a length byte of **0** and
/// 256 bytes copied after it — the datagram then misaligns by 257 and
/// [TB471](../../../docs/tranquillity-bugs/tb471-the-picker-writes-a-name-with-an-uncapped-length-byte.md)
/// records the same write throwing past a 4096-byte buffer. Ferroan cuts the
/// array to the one-byte field's width before it is allocated and reports every
/// cut, which is stricter than the pin and identical to it for every name the
/// request side's own `Variable 1` prefix can carry. The configured count is the
/// bound and the observed count is the array the pin would have written.
pub const CLIENT_AVATAR_PICKER_NAME_BYTES: &str = "client.avatar-picker-name-bytes";
/// The rows one (42) carries (`client.classifieds-rows`, Q860, row P5.107).
/// `LLClientView.SendAvatarClassifiedReply` builds
/// `new DataBlock[classifieds.Count]` with no cap (`LLClientView.cs` 4425 at
/// Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), and the count is one byte
/// on the wire, so a list of 256 or more cannot be named truthfully. The pinned
/// writer does not notice: `UtopiaSkye.OpenMetaverse` 1.2.9 serialises every row
/// and writes `count % 256`, measured at 256 rows under a count of 0, 257 under
/// 1 and 300 under 44, so a viewer reads a short list of the wrong rows. The
/// (178) beside it cuts to `Constants.MaxProfilePicks` (4389) and the pin gives
/// this one nothing to cut to. Ferroan cuts the list to the count byte's reach —
/// 255 rows, which is also every row the generated encoder would write — and
/// reports the cut, because a count that lies is worse than a list that is short.
/// A list longer than the datagram carries is refused by `udp.datagram` as every
/// variable-block packet in this crate is, so the two bounds compose and neither
/// is silent. The configured count is the bound and the observed count is the
/// list's length before the cut.
pub const CLIENT_CLASSIFIEDS_ROWS: &str = "client.classifieds-rows";
/// A server-initiated teleport command dropped for an agent whose circuit
/// seat queue is full (Q482c). The pin's `EntityTransferModule.Teleport` and
/// `TeleportHome` run synchronously and have no queue; Ferroan's frame-to-
/// circuit seat does, and `SetInTransit`'s per-agent refusal is its nearest
/// bound.
pub const CLIENT_SERVER_TELEPORT_QUEUE: &str = "client.server-teleport-queue";
/// A server-initiated teleport command dropped for an agent whose circuit
/// already runs its sixteen home reads in flight (Q482c). A command drained
/// into a read leaves the seat queue while the read runs, so the queue's
/// bound does not bound the reads; this is the concurrent-read bound, the
/// `client.group-updates` shape. The pin runs `TeleportHome` synchronously
/// and has no matching cap.
pub const CLIENT_SERVER_TELEPORT_HOME_READS: &str = "client.server-teleport-home-reads";
/// A server-initiated teleport command dropped for an agent whose circuit
/// already runs its sixteen region-by-name reads in flight (Q511). The same
/// argument as the home reads one step further along the pin's path:
/// `Scene.RequestTeleportLocation`'s name overload runs
/// `GridService.GetRegionByName` synchronously (`Scene.cs` 5402-5409 at Pin10
/// `7dbaf74dd6`), and the `os*` region-name bodies reach it from
/// `Util.FireAndForget`'s thread, so Ferroan's circuit runs it off its own
/// loop and the seat queue's bound does not bound it either.
pub const CLIENT_SERVER_TELEPORT_NAME_READS: &str = "client.server-teleport-name-reads";
/// A server-initiated teleport command dropped for an agent whose circuit
/// already runs its sixteen landmark reads in flight (Q482e). The same
/// argument as the name reads one step further along the pin's path:
/// `EntityTransferModule.RequestTeleportLandmark` runs
/// `GridService.GetRegionByUUID(UUID.Zero, lm.RegionID)` synchronously
/// (`EntityTransferModule.cs` 1652 at Pin10 `7dbaf74dd6`), and its caller is
/// the viewer's own packet thread — the module subscribes the method to
/// `OnTeleportLandmarkRequest` (539) and `HandleTeleportLandmarkRequest`
/// invokes it (`LLClientView.cs` 10754) — so only that one viewer's packets
/// can be reading at once. Ferroan's seat decouples the frame's push from the
/// loop's drain, so the seat queue's bound does not bound a drained read
/// either.
pub const CLIENT_SERVER_TELEPORT_LANDMARK_READS: &str = "client.server-teleport-landmark-reads";
/// A `TeleportLandmarkRequest` dropped for an agent whose circuit already runs
/// its sixteen landmark asset reads in flight (Q916). The same argument as
/// [`CLIENT_SERVER_TELEPORT_LANDMARK_READS`] one step earlier along the pin's
/// path: `HandleTeleportLandmarkRequest` runs `c.m_assetService.Get(lmid)`
/// synchronously on the viewer's own packet thread (`LLClientView.cs` 10717 at
/// Pin10 `7dbaf74dd6`) and only then invokes the module whose destination read
/// the sibling bound covers (10754), so the two reads are sequential per viewer
/// and each needs its own count. Ferroan bounds both because its circuit loop
/// must not block on HTTP (D6) and its seat queue's bound does not bound a read
/// drained out of it. A dropped request is silent, where the pin's own null
/// asset leg is not: the pin answers a grid outage with
/// `SendTeleportFailed("Could not find the landmark asset data")` (10730) and
/// Ferroan drops the request.
pub const CLIENT_SERVER_TELEPORT_ASSET_READS: &str = "client.server-teleport-landmark-asset-reads";
/// A `RegionHandleRequest` dropped for an agent whose circuit already runs its
/// sixteen region-handle reads in flight (Q916). The pin has the same shape and
/// no count: `ServiceThrottleModule.OnRegionHandleRequest` queues the row read
/// on its processor job engine (`ServiceThrottleModule.cs` 110-131 at Pin10
/// `7dbaf74dd6`) rather than running it on the packet thread, so its bound is
/// that engine's worker count and a request past it waits. Ferroan counts the
/// reads its own task holds instead, the four teleport siblings' shape, and
/// answers a request past the cap with the silence the pin answers a missing row
/// with: no packet, and the viewer's own landmark list times out.
pub const CLIENT_REGION_HANDLE_READS: &str = "client.region-handle-reads";
pub const EVENT_BYTES: &str = "event.bytes";
pub const EVENT_QUEUE: &str = "event.queue";
pub const EVENT_QUEUE_BYTES: &str = "event.queue-bytes";
pub const CONTROL_HOSTS: &str = "control.hosts";
pub const CONTROL_HOST_BYTES: &str = "control.host-bytes";
pub const CONTROL_ADDRESSES: &str = "control.addresses";
pub const TIMER_MILLISECONDS: &str = "timer.milliseconds";
pub const TIMER_SECONDS: &str = "timer.seconds";
pub const LIBRARY_FILES: &str = "library.files";
pub const LIBRARY_FILE_BYTES: &str = "library.file-bytes";
pub const LIBRARY_TOTAL_BYTES: &str = "library.total-bytes";
pub const LIBRARY_ENTITIES: &str = "library.entities";
pub const LIBRARY_ENTITY_DEPTH: &str = "library.entity-depth";
pub const LIBRARY_ENTITY_BYTES: &str = "library.entity-bytes";
pub const LIBRARY_ELEMENT_DEPTH: &str = "library.element-depth";
pub const LIBRARY_ELEMENT_ATTRS: &str = "library.element-attrs";
pub const LIBRARY_NS_DECLS: &str = "library.ns-decls";
pub const OAR_MEMBERS: &str = "oar.members";
pub const OAR_MEMBER_BYTES: &str = "oar.member-bytes";
pub const OAR_ASSET_BYTES: &str = "oar.asset-bytes";
pub const OAR_XML_DEPTH: &str = "oar.xml-depth";
pub const OAR_PATH_BYTES: &str = "oar.path-bytes";
pub const OAR_CONTROL_BYTES: &str = "oar.control-bytes";
pub const OAR_OBJECT_BYTES: &str = "oar.object-bytes";
pub const OAR_TERRAIN_BYTES: &str = "oar.terrain-bytes";
pub const OAR_TERRAIN_MEMBER: &str = "oar.terrain-member";
pub const OAR_SETTINGS_BYTES: &str = "oar.settings-bytes";
pub const OAR_LANDDATA_BYTES: &str = "oar.landdata-bytes";
pub const OAR_SAVE_MEMBERS: &str = "oar.save-members";
pub const OAR_SAVE_PATH_BYTES: &str = "oar.save-path-bytes";
pub const OAR_SAVE_MEMBER_BYTES: &str = "oar.save-member-bytes";
pub const OAR_SAVE_CONTROL_BYTES: &str = "oar.save-control-bytes";
pub const OAR_SAVE_ASSET_MEMBERS: &str = "oar.save-asset-members";
pub const OAR_SAVE_ASSET_BYTES: &str = "oar.save-asset-bytes";
pub const OAR_SAVE_BYTES: &str = "oar.save-bytes";
pub const IAR_MEMBERS: &str = "iar.members";
pub const IAR_MEMBER_BYTES: &str = "iar.member-bytes";
pub const IAR_PATH_BYTES: &str = "iar.path-bytes";
pub const IAR_LOAD_FOLDERS: &str = "iar.load-folders";
pub const IAR_LOAD_ITEMS: &str = "iar.load-items";
pub const IAR_OSPA_NOTICE_BYTES: &str = "iar.ospa-notice-bytes";
/// One `archive.xml` control file of an IAR load.
pub const IAR_CONTROL_BYTES: &str = "iar.control-bytes";
/// One `inventory/` member of an IAR load.
pub const IAR_ITEM_BYTES: &str = "iar.item-bytes";
/// One `_object.xml` asset member of an IAR load, the member whose body the
/// load parses, rewrites and stores.
pub const IAR_OBJECT_BYTES: &str = "iar.object-bytes";
/// Elements in one trailing fragment of an IAR object asset's XML.
pub const IAR_XML_DEPTH: &str = "iar.xml-depth";
/// The deferred-link buffer one IAR load retains.
pub const IAR_LINK_BYTES: &str = "iar.link-bytes";
/// The bytes one `http` or `https` fetch of an IAR load path retains.
pub const IAR_FETCH_BYTES: &str = "iar.fetch-bytes";
/// The bytes one local file an IAR load path names retains.
pub const IAR_LOCAL_FILE_BYTES: &str = "iar.local-file-bytes";
/// The folders one client-update walk collects from the inventory service.
pub const IAR_WALK_FOLDERS: &str = "iar.walk-folders";
/// The items one client-update walk collects from the inventory service.
pub const IAR_WALK_ITEMS: &str = "iar.walk-items";
/// The members one IAR save writes.
pub const IAR_SAVE_MEMBERS: &str = "iar.save-members";
/// One IAR save member path.
pub const IAR_SAVE_PATH_BYTES: &str = "iar.save-path-bytes";
/// One IAR save member body.
pub const IAR_SAVE_MEMBER_BYTES: &str = "iar.save-member-bytes";
/// The `archive.xml` control file one IAR save writes.
pub const IAR_SAVE_CONTROL_BYTES: &str = "iar.save-control-bytes";
/// The folder directory members one IAR save walk writes.
pub const IAR_SAVE_FOLDERS: &str = "iar.save-folders";
/// The item members one IAR save walk writes.
pub const IAR_SAVE_ITEMS: &str = "iar.save-items";
/// The member bodies and paths one IAR save's report retains.
pub const IAR_SAVE_RETAINED_BYTES: &str = "iar.save-retained-bytes";
/// The redirects one asset GET may follow (`ASSET_REDIRECTS` in
/// `crates/ferroan-region/src/remote_asset.rs`). `WebUtil`'s shared handler sets
/// `AllowAutoRedirect = true` and `MaxAutomaticRedirections = 10` (`WebUtil.cs`
/// 213-214 at Pin10 `7dbaf74dd6`), and that is the handler the asset
/// requester's client runs on (1592), so a configured asset service that answers
/// a redirect is followed there with the GET — and the redirect is a deployment
/// the pin supports, not an error: `AssetServerConnector.cs` 69 reads the
/// configured `RedirectURL` and `AssetServerGetHandler.cs` 152-160 sends it as a
/// 302 at 158 when the asset is held on another asset server. Ferroan runs the
/// same ceiling on the landmark door's client
/// (`GridLandmarkAssetSource::new`); a chain past it is refused, reported here
/// and answered with the door's own transport failure, which the circuit tells
/// the viewer as the pin's connector null is told (`LLClientView.cs` 10719 into
/// 10730). The configured count is the ceiling and the observed count is the hop
/// the ceiling refused (Q916).
pub const ASSET_REDIRECT_HOPS: &str = "asset.redirect-hops";
pub const ASSET_REMOTE_BODY: &str = "asset.remote-body";
pub const ASSET_XML_DEPTH: &str = "asset.xml-depth";
pub const ASSET_XML_ELEMENTS: &str = "asset.xml-elements";
pub const ASSET_XML_NAME: &str = "asset.xml-name";
pub const ASSET_METADATA_ROWS: &str = "asset.metadata-rows";
pub const ASSET_LOADER_FILES: &str = "asset.loader-files";
pub const ASSET_LOADER_FILE_BYTES: &str = "asset.loader-file-bytes";
pub const ASSET_LOADER_TOTAL_BYTES: &str = "asset.loader-total-bytes";
pub const ASSET_FSASSETS_SPOOL_PASS: &str = "asset.fsassets-spool-pass";
pub const ASSET_FSASSETS_IMPORT_ROW: &str = "asset.fsassets-import-row";
pub const OTLP_QUEUE: &str = "otlp.queue";
pub const OTLP_DNS: &str = "otlp.dns";
pub const OTLP_LOOKUPS: &str = "otlp.lookups";
pub const OTLP_HOST_BYTES: &str = "otlp.host-bytes";
pub const OTLP_ENDPOINT_BYTES: &str = "otlp.endpoint-bytes";
pub const LLSD_PARSED_BYTES: &str = "llsd.parsed-bytes";
pub const LLSD_BINARY_DEPTH: &str = "llsd.binary-depth";
pub const LLSD_XML_DEPTH: &str = "llsd.xml-depth";
pub const LLSD_XML_ATTRS: &str = "llsd.xml-attrs";
pub const LLSD_XML_NS_DECLS: &str = "llsd.xml-ns-decls";
pub const LLSD_NOTATION_DEPTH: &str = "llsd.notation-depth";
pub const DB_POOL: &str = "db.pool";
pub const DB_TIMEZONE: &str = "db.timezone";
pub const TEXTURE_BYTES: &str = "texture.bytes";
pub const TEXTURE_FACES: &str = "texture.faces";
pub const TEXTURE_BITFIELD: &str = "texture.bitfield";
pub const MAPTILE_TEXTURE_SAMPLES: &str = "maptile.texture-samples";
pub const MAPTILE_PRIM_COUNT: &str = "maptile.prim-count";
pub const MAPTILE_TEXTURE_CHANNEL: &str = "maptile.texture-channel";
pub const MAPTILE_EDGE_BOUND: &str = "maptile.edge-bound";
pub const EXTRA_BYTES: &str = "extra.bytes";
pub const REDACT_SECRETS: &str = "log.redact-secrets";
pub const LOG_RECORD_BYTES: &str = "log.record-bytes";
pub const CONSOLE_SESSIONS: &str = "console.sessions";
/// One answer kept for an open question (`RemoteConsole.cs` `m_InputData`, line
/// 116, holds whatever `/SessionCommand` posts with no bound).
pub const CONSOLE_ANSWER_BYTES: &str = "console.answer-bytes";
/// One question open at a time, the admission the pin's single console thread
/// gives for free (`RegionConsoleRunnerService.cs` 74–88).
pub const CONSOLE_PROMPT_OPEN: &str = "console.prompt-open";
/// How long one question waits for an answer. `RemoteConsole.cs` 281 waits on
/// `m_DataEvent` with no deadline.
pub const CONSOLE_PROMPT_WAIT: &str = "console.prompt-wait";
pub const TERRAIN_EDGE: &str = "terrain.edge";
pub const TERRAIN_BLOB: &str = "terrain.blob";
/// Bytes one file-level heightmap load may read (`terrain.file-bytes`, Q734).
/// `TerrainModule.LoadFromFile` (355-400 at Pin10) hands the caller's own name
/// to the loaders' `LoadFile`, which opens it and reads it whole with no
/// ceiling, and the remote admin's `admin_load_heightmap` passes that name
/// through unchanged. Ferroan charges the file's declared length before it
/// opens the file at all and bounds the read itself one byte past the ceiling,
/// so a name pointing at a multi-gigabyte path is refused before the region
/// allocates it. The value is the 250 MiB this repository gives the other two
/// whole outside bodies it keeps — `iar.local-file-bytes` over a local archive
/// and `remote-admin.url-fetch-bytes` over a fetched one, the latter being the
/// same heightmap load's URL branch — so a heightmap file may weigh no more
/// than the body the URL branch may fetch.
pub const TERRAIN_FILE_BYTES: &str = "terrain.file-bytes";
pub const TERRAIN_IMAGE_BYTES: &str = "terrain.image-bytes";
pub const TERRAIN_IMAGE_EDGE: &str = "terrain.image-edge";
pub const TERRAIN_TERRAGEN_EDGE: &str = "terrain.terragen-edge";
/// Bytes one terrain download's viewer file name may carry
/// (`terrain.download-name-bytes`, Q737). `HandleTerrainRequest`
/// (`EstateManagementModule.cs` 1858-1891 at Pin10 `7dbaf74dd6`) hands the
/// viewer's own `download filename` text to `SendInitiateDownload`, which
/// fills the `InitiateDownload.ViewerFilename` `Variable 1` field with
/// `Utils.StringToBytes` — the one-argument overload of TB298's shape, with
/// no length limit — into a field whose one length byte cannot carry past
/// 255, so the widest name that can arrive (255 bytes, the `(260)`
/// parameter being itself a `Variable 1`) would write a count of 256 under
/// a length byte of 0. The download's own file is named by `SimFilename`,
/// the random Xfer key the same handler registers, and the viewer name only
/// tells that viewer what to save the bytes as, so Ferroan cuts at the
/// field's width and reports it under this id rather than refusing the
/// download the way `xfer-upload.name-bytes` refuses an upload whose name
/// would run under a cut. Charged on the cut, under the route
/// `terrain-download`.
pub const TERRAIN_DOWNLOAD_NAME_BYTES: &str = "terrain.download-name-bytes";
pub const PHYSICS_CONTACTS: &str = "physics.contacts";
/// The contact reports the dispatch holds for a reader of the raw door that has
/// not taken them yet (Q842b1, P4.20d2a), counted apart from `physics.contacts`
/// because the two bounds have different causes and different remedies. That id
/// counts a report the *engine* could not keep — one past the resolved contact
/// buffer or past the region scene's report ring. This one counts the other place
/// a report can be lost: the dispatch drains the ring on every heartbeat, as the
/// pin's `ReportStep` drains it, so what a reader of `Physics::scene_contacts`
/// has not taken is held beside the dispatch until it does, bounded by the ring's
/// own cap and refusing the newest past it, the end `JoltContactListener.Push`
/// (`JoltPhysicsBackend.cs` 5351-5359 at Pin9) refuses and counts. A hit here
/// says nobody opened the door rather than that the region's contacts outran a
/// buffer the pin sizes, and a region that never opens it reaches the cap and
/// then refuses every report after it, once per heartbeat, throttled to one line
/// per interval by the diagnostics helper's own rate. The reports retained stop
/// at the cap, so the cost is bounded and the readout names the bound reached
/// instead of turning the ring's counter into a permanent report.
pub const PHYSICS_CONTACT_HOLD: &str = "physics.contact-hold";
pub const PHYSICS_COMPLEXITY_REFUSALS: &str = "physics.complexity-refusals";
pub const PHYSICS_MESH_POINTS: &str = "physics.mesh-points";
pub const PHYSICS_PRIM_POINTS: &str = "physics.prim-points";
pub const PHYSICS_METRICS_REGIONS: &str = "physics.metrics-regions";
pub const PHYSICS_PROBE_TOKEN_BYTES: &str = "physics.probe-token-bytes";
pub const PHYSICS_PRIM_CELLS: &str = "physics.prim-cells";
pub const PHYSICS_OBSERVATION_WALL: &str = "physics.observation-wall";
/// The wall time a physics test that witnesses a hang allows before it calls
/// the run a hang, reports the hit and ends it. The operation it guards cannot
/// be interrupted from Rust, so the wait needs a deadline of its own.
pub const PHYSICS_HANG_WITNESS_WALL: &str = "physics.hang-witness-wall";
pub const REGION_ENVIRONMENT_ALTITUDES: &str = "region.environment-altitudes";
pub const REGION_ENVIRONMENT_BYTES: &str = "region.environment-bytes";
/// The keyframes in one of the five track lists, counted as they are pushed.
pub const REGION_ENVIRONMENT_TRACK_ENTRIES: &str = "region.environment-track-entries";
pub const REGION_ENVIRONMENT_FRAMES: &str = "region.environment-frames";
/// The entries in one of the two frame dictionaries, counted as they are stored.
pub const REGION_ENVIRONMENT_FRAME_ENTRIES: &str = "region.environment-frame-entries";
/// The parts one "Release Keys" press walks for the hosts of its released script
/// items (Q930's review FIX). The pin's engine resolves a released item by its id
/// out of its own map of loaded instances and reads no group
/// (`PhloxExecutionScheduler.cs` 2661 at Pin10), so a part that has left the group
/// its registration recorded is still the host of its own script; Ferroan keeps no
/// item-to-part index and walks the region for the ids the recorded group cannot
/// answer. The cap is the region's own object bound, which every creation path
/// enforces, so the refusal is unreachable in a region that admits no more parts
/// than the cap and the readout carries the population past it.
pub const REGION_RELEASE_HOST_WALKS: &str = "region.release-host-walks";
pub const ROOT_AGENTS: &str = "region.root-agents";
pub const ROOT_BYPASS: &str = "region.root-bypass";
/// Root presences one scene may hold before an NPC create is refused:
/// `[NPC] MaxNumberNPCsPerScene`, field initial 40 (`NPCModule.cs` 48). The
/// gate is `m_MaxNumberNPCperScene > 0` (162–166), so a configured 0 and a
/// negative value are both unlimited (Q627).
pub const NPC_CAP: &str = "region.npc-cap";
/// Visual-parameter and baked-texture bytes one NPC create or NPC appearance
/// change may carry in total (Q628). The pin's module reads no cap off the
/// `AvatarAppearance` it copies (`NPCModule.cs` 137–139, 204–212); Ferroan
/// bounds the bytes before it keeps them, at the same 1 MiB the avatar service
/// puts on stored appearance rows (`avatar.row-bytes`).
pub const NPC_APPEARANCE_BYTES: &str = "region.npc-appearance-bytes";
/// Bytes one NPC name or group title may carry at the create door (Q628). The
/// pin's module reads no cap. 255 is the class the pin itself writes these
/// strings in: `SendAgentDataUpdate` carries first, last and group title
/// through `Util.StringToBytes256`, which truncates at 255
/// (`LLClientView.cs` 3174–3178, `Util.cs` 2880–2883). The avatar block's
/// NameValue is a two-byte length field (`LLClientView.cs` 7560–7561), so
/// text with no bound would eventually wrap the block it lands in.
pub const NPC_NAME_BYTES: &str = "region.npc-name-bytes";
/// Bytes one NPC chat line may carry at a say, shout, whisper or broadcast
/// door (Q630). The pin reads no cap: `SendOnChatFromClient`
/// (`NPCAvatar.cs` 255–278) only trims and raises what it is given, and the
/// chat module then cuts the line to its first 1000 UTF-16 code units past
/// 1100 (`ChatModule.cs` 260–261), the cut Ferroan's viewer path applies too.
/// The cut only runs past 1100, so a line of 1100 units or fewer arrives whole
/// and what the module emits is at most 1100 code units. One code unit carries
/// at most three UTF-8 bytes — a BMP code point above U+07FF is three, and an
/// astral pair is two units for four — so that is at most 3300 bytes, the cut
/// alone leaving at most 1000 units and 3000. What a viewer receives is
/// narrower still:
/// `SendChatMessage` writes the line through `Util.StringToBytes1024`
/// (`LLClientView.cs` 1137, `Util.cs` 2905–2916), truncated to 1024 bytes, and
/// Ferroan's `chat_packet` caps the same field (`chat.rs` 587–590). 4096 sits
/// above each of these, so the bound never truncates or shortens a line it
/// admits, which is either admitted whole or refused. A line past it is one the
/// pin would have cut and delivered, so refusing it is a divergence and the
/// shape every size from outside takes here; 4096 is the class the viewer's own
/// chat arrives in (`udp.datagram`, 4096 bytes). An admitted line past 1100
/// UTF-16 code units is cut to 1000 for the viewer and is past
/// `script.listen-text-bytes`'s 1024, so no listen sees it either. Charged
/// before the text is trimmed, copied or kept, under the route `npc.chat`.
pub const NPC_CHAT_BYTES: &str = "region.npc-chat-bytes";
/// Bytes one outfit name may carry at the bot create door (Q631). The pin reads
/// no cap: `BotManager.cs` 491-504 folds and hashes the name into the outfit
/// key (326) and the writes `SaveOutfitToDatabase` (1594-1625) and
/// `SaveBotOutfit` (1628-1650) keep it as a map key. 255 is the class
/// the pin writes the strings beside it in (`Util.StringToBytes256` truncates
/// there, `Util.cs` 2880-2883). Charged before the name is folded, hashed or
/// kept, under the route `bot.create` and, from Q638's save door, under
/// `bot.save-outfit`.
pub const BOT_OUTFIT_NAME_BYTES: &str = "region.bot-outfit-name-bytes";
/// Outfit entries one owner may hold in the region's bot session (Q515). The
/// name bound above bounds each entry's text and not their number, and the pin
/// reads no count cap at all: `BotManager.cs` 1611-1622 inserts under the owner's
/// entry for the folded key with no test on how many it holds, so a script that
/// varies the name grows both maps and a copy of the owner's look with every
/// entry. 1024 is the class `region.bot-nav-points` keeps and is far past any
/// avatar's wardrobe. An owner already holding the key is replacing an entry and
/// is never refused. Charged before the write, under the route `bot.create` by
/// the store, `bot.save-appearance` by the two `os*SaveAppearance` doors and
/// `bot.save-outfit` by the save door Q638 adds.
pub const BOT_OUTFIT_ENTRIES: &str = "region.bot-outfit-entries";
/// Bytes one stored outfit entry's copied look may carry at the two
/// `os*SaveAppearance` doors (Q515) and the save door Q638 adds. Every entry
/// owns a copy of the source's look — `BotManager.cs` 1610 copies the whole
/// `AvatarAppearance` per entry, 1638 copies the bot's seat appearance, and
/// 1611-1622 and 1639-1647 keep every copy — and the entry bound above counts
/// entries and not their bytes, while the pin reads no cap on any of it.
/// 1 MiB is the measurement and the value the NPC create door's
/// `region.npc-appearance-bytes` keeps, the same the avatar service puts on
/// stored appearance rows (`avatar.row-bytes`). Charged on the copied look's
/// visual-parameter and baked-texture bytes before the write, under the route
/// `bot.save-appearance` and, from Q638's save door, `bot.save-outfit`.
pub const BOT_OUTFIT_APPEARANCE_BYTES: &str = "region.bot-outfit-appearance-bytes";
/// Bytes one bot tag may carry at the tag doors (Q638). The pin reads no cap:
/// `BotManager.cs` 1708-1713 stores the tag the door was given in the record's
/// `HashSet<string>` (67) and nothing bounds its length, so a script that varies
/// the tag grows the set's text with every distinct one, and the two walks
/// (`GetBotsWithTag` 1736-1754, `RemoveBotsWithTag` 1756-1776) read every tag
/// every record holds. 255 is the class `region.bot-outfit-name-bytes` keeps and
/// the pin writes the strings beside it in (`Util.StringToBytes256` truncates
/// there, `Util.cs` 2880-2883). Charged before the set keeps the tag, under the
/// route `bot.tag`.
pub const BOT_TAG_BYTES: &str = "region.bot-tag-bytes";
/// Tags one bot may hold in the region's bot session (Q638). The byte bound
/// above bounds each tag's text and not their number, and the pin reads no count
/// cap either: every distinct tag `AddTagToBot` (1708-1713) is given grows the
/// record's set, and a re-add of a tag the set holds answers without growth, as
/// `HashSet.Add` does. 1024 is the class `region.bot-outfit-entries` keeps and
/// is far past any avatar's wardrobe; it bounds the set at a number the pin's
/// own listing (`GetBotTags` 1729-1734) would still carry whole. Charged before
/// the add grows the set, under the route `bot.tag`; a re-add is never refused.
pub const BOT_TAGS_PER_BOT: &str = "region.bot-tags-per-bot";
/// Active persistent bots one parcel may hold (Q632). `[BotPersistence]
/// MaxPerParcel`, default 10 (`BotPersistenceManager.cs` 137). The pin reads no
/// unlimited gate: `CheckCapacityLimits` 629-638 compares `count >= cap` over
/// the parcel's active rows, so a configured 0 and a negative value both refuse
/// every bot, unlike the NPC cap's `> 0` test. `region.bot-persistent-per-owner`
/// and `region.bot-persistent-per-region` are the other two of the three; the
/// capacity test reports whichever it reaches first, in the pin's order.
pub const BOT_PERSISTENT_PER_PARCEL: &str = "region.bot-persistent-per-parcel";
/// Active persistent bots one owner may hold in one region (Q632).
/// `[BotPersistence] MaxPerOwner`, default 15 (`BotPersistenceManager.cs` 138),
/// counted over the owner's active rows in this region (616-626). Same
/// `>=` test and no unlimited gate as `region.bot-persistent-per-parcel`.
pub const BOT_PERSISTENT_PER_OWNER: &str = "region.bot-persistent-per-owner";
/// Active persistent bots one region may hold (Q632). `[BotPersistence]
/// MaxPerRegion`, default 50 (`BotPersistenceManager.cs` 139), counted over the
/// region's active rows (606-613). The pin tests it first, so a store at both
/// this cap and the owner's answers `REGION_CAP`; the same `>=` test and no
/// unlimited gate as the other two.
pub const BOT_PERSISTENT_PER_REGION: &str = "region.bot-persistent-per-region";
/// Active persistent-bots rows one region read may carry (Q633). The pin reads
/// every active row of the region with no `LIMIT` (`BotPersistenceManager.cs`
/// 922-931 for the load, 806 for the orphan sweep, 1296-1301 for the list), and
/// the only thing keeping that read bounded is the write-side invariant: a row
/// is inserted only while the region's active count is below `MaxPerRegion`
/// (606-613, `region.bot-persistent-per-region`). A store file holding more
/// active rows than the cap — a cap lowered between restarts, or one seeded from
/// elsewhere — breaks that invariant, and the three reads
/// (`load_persistent_bots`, `RunCleanup`'s orphan sweep, `ListActiveBots`) would
/// each size a `Vec`, a per-row loop and the respawn queue from the unbounded
/// count. Each read is therefore bounded at the configured `MaxPerRegion` (one
/// row past it is fetched to tell "at the cap" from "over it"), reporting this
/// id and keeping the cap's worth when the file holds more. A legitimate region
/// — active rows at or below the cap — is never truncated and never reports, so
/// the bound changes nothing the pin's own write path allows; it only bounds the
/// read of a file that already violates the invariant the write maintains.
/// Charged under the route of the read that hit it (`bot.load-persistent`,
/// `bot.cleanup`, `bot.admin`).
pub const BOT_PERSISTENT_ACTIVE_ROWS: &str = "region.bot-persistent-active-rows";
/// Bytes one stored bot appearance may carry (Q632). The pin reads no cap:
/// `SetPersistent` packs the presence's appearance and writes the result
/// (`BotPersistenceManager.cs` 294-310, 353-354) whatever its size. 1 MiB is
/// the class `region.npc-appearance-bytes` puts on an NPC create, and the bound
/// is charged before any byte is bound into the insert, under the route
/// `bot.set-persistent`.
pub const BOT_APPEARANCE_BYTES: &str = "region.bot-appearance-bytes";
/// Bytes each of a stored bot's two names may carry (Q632). The pin reads no
/// cap: `SetPersistent` writes `sp.Firstname ?? "Bot"` and
/// `sp.Lastname ?? "Resident"` (`BotPersistenceManager.cs` 344-345) whatever
/// their length. 255 is the class the pin writes these strings in, and the same
/// number `region.npc-name-bytes` and `region.bot-outfit-name-bytes` use.
/// Charged before either name is bound into the insert, under the route
/// `bot.set-persistent`. Q633 charges the same bound again on the two reads
/// that fetch the columns back — `load_persistent_bots` and `ListActiveBots`
/// (`RunCleanup`'s orphan sweep reads no name) — each SELECT fetching the cell
/// through `substr(CAST(cell AS BLOB), 1, 256)` so an over-length name in a file
/// seeded elsewhere never reaches a Rust `String`.
pub const BOT_NAME_BYTES: &str = "region.bot-name-bytes";
/// Bytes one other stored cell of `persistent_bots` may carry on a read (Q633).
/// The pin reads no cap on any of them: the six uuid cells are `UUID.Parse` of
/// `reader.GetString` (`BotPersistenceManager.cs` 940-945 for the load,
/// 1310-1311 and 1316 for the list), the three timestamps are `DateTime.Parse`
/// (965-968), and `tags`/`custom_data` are `GetString` behind an `IsDBNull` test
/// (953-954) — and the table declares none of them a length SQLite enforces
/// (188-215). 64 KiB is far past the widest cell the pin's own writers produce
/// (36 characters for a `UUID.ToString()`, the round-trip timestamp's 28, NULL
/// for `custom_data` on every insert at 357, and a JSON array of tag strings for
/// `tags` at 313-316) and is the same number `extra.bytes` puts on a stored
/// per-object payload. Each of the three reads fetches every such cell through
/// `substr(CAST(cell AS BLOB), 1, 65537)`, so a wide cell in a file seeded
/// elsewhere is never materialised, and charges it per cell under the route of
/// the read that fetched it (`bot.load-persistent`, `bot.cleanup`,
/// `bot.admin`). A refused uuid or timestamp cell refuses its row, a refused
/// `tags`/`custom_data` cell degrades to the pin's own NULL, and a refused
/// `expires_at` refuses its row rather than reading as no expiry.
pub const BOT_PERSISTENT_CELL_BYTES: &str = "region.bot-persistent-cell-bytes";
/// Waypoints one `SetBotNavigationPoints` call may carry (Q634). The pin reads
/// no cap: `BotManager.cs` 628 keeps the list as given and the nav poll walks
/// it (749–837). The parallel travel-mode list (629, read per index at
/// 706–708) rides the same script input and is charged against the same bound;
/// Ferroan refuses either list past the cap before any of it is kept. 1024 is
/// far past any patrolled route and bounds the teleport chain's recursion
/// (713–720) at the same number. Charged under the route `bot.navigation`.
pub const BOT_NAV_POINTS: &str = "region.bot-nav-points";
/// Bytes one profile text field may carry at the two bot profile doors (Q637).
/// The pin reads no cap on any of the three: `BotManager.cs` 1547-1550 stores
/// `aboutText`, `email` and `profileURL` as given, and only `NPCAvatar`'s own
/// `profileAbout` setter cuts, to the first 255 characters (101-111), which is
/// at most 765 UTF-8 bytes and is a cap on the copy the NPC keeps and not on
/// the `BotData` field beside it. Nothing sends any of the three from Ferroan's
/// side: the fields are written only here, read only by `GetBotProfile`
/// (1573-1576), and Ferroan answers no avatar-properties request. At the pin the
/// bot's own client sends nothing either — `NPCAvatar.SendAvatarProperties`
/// (1001-1005) is empty — but the recipient of a viewer's request is not the bot:
/// `UserProfileModule` (1650-1652) writes the about text and the image into a
/// reply addressed to the client that asked, and the builder cuts the text on
/// the way (`Util.StringToBytes1024` at `LLClientView.cs` 3387), so no packet
/// field is sized from the stored copy. 1024 is therefore a bound on a stored
/// string and it is the class the packet builder writes profile text in
/// (`LLClientView.cs` 3380-3397, `Util.cs` 2905-2916) — above the pin's own
/// 255-character cut, so a text the pin keeps whole this keeps whole too.
/// Charged before any of the three is copied or kept, under the route
/// `bot.profile`.
pub const BOT_PROFILE_BYTES: &str = "region.bot-profile-bytes";
pub const REGION_PENDING_UPLOADS: &str = "region.pending-uploads";
pub const REGION_AGENT_UPLOADS: &str = "region.agent-uploads";
/// One saved asset's bytes on a saver's uploader — the two Q857 built,
/// `UpdateNotecardAgentInventory` and `UpdateScriptAgent`, and the three Q929
/// adds, gesture, settings and material (253, 261, 273, 265 and 269):
/// `SimpleBinaryHandler`'s `MaxDataSize = 10000000` at `UpdateItemAsset.cs` 131,
/// the cap the pin sets on every saver whose delegate runs and on neither
/// `NewFileAgentInventory`'s. The anim-set name (257) is the sixth the block
/// registers and the one whose delegate never runs, so it adds no uploader and
/// never charges this. Charged under the route `save-asset`.
pub const REGION_SAVE_UPLOAD_BYTES: &str = "region.save-upload-bytes";
/// Waiting savers one region may hold (Q857). The pin holds none: every offer
/// adds an `ItemUpdater` that `ExpiringCapBase.Start(30000)` removes, so the
/// count is bounded by the expiry alone. Ferroan bounds it too and reports the
/// refusal. Charged under the route `save-asset`.
pub const REGION_SAVE_PENDING_UPLOADS: &str = "region.save-pending-uploads";
/// Waiting savers one agent may hold (Q857), the same guard as
/// `region.pending-uploads` on the same route.
pub const REGION_SAVE_AGENT_UPLOADS: &str = "region.save-agent-uploads";
/// One saved-asset capability reply (Q857), the same 2 MiB
/// `inventory.fetch-llsd`, `region.object-media-llsd` and
/// `region.experience-llsd` carry, on the savers' own route.
pub const REGION_SAVE_LLSD: &str = "region.save-llsd";
/// A `task_id`-bearing POST on either saver (Q857). The pin serves it: it
/// saves into the object's task inventory through
/// `Scene.CapsUpdateItemAsset` (`Scene.Inventory.cs` 750-770). Ferroan's
/// object arm needs a task-inventory read and repoint door on the frame thread
/// and has none yet, so the request is refused and reported rather than saved
/// somewhere else. Configured 0 — nothing is served.
pub const REGION_SAVE_TASK_REQUESTS: &str = "region.save-task-requests";
/// The compile target one script offer names (Q857): the `target` text of the
/// offer's own body, trimmed, in UTF-16 code units. The pin bounds nothing
/// here — `UpdateItemAsset.cs` 67-69 takes the field with `OSD.AsString()` and
/// `ScriptCompileTargets.Parse` (`ScriptCompileTarget.cs` 123-133) reads it
/// whole — and Ferroan cannot retain it whole, because the offer body arrives
/// under `region.cap-body-bytes` and a waiting saver holds the text. A target
/// past the bound refuses the offer with an empty 404 rather than being cut
/// short, since the rule reads the text to decide a script's engine and a cut
/// text decides a different one. Charged under the route `save-asset`.
pub const REGION_SAVE_COMPILE_TARGET: &str = "region.save-compile-target";
/// The transport's own read bound on a saved item's uploader path
/// (`SAVE_BODY_LIMIT`, `crates/ferroan-client/src/caps.rs`), 16 MiB and charged
/// under the route `uploader` (Q857). The pin carries the limit on the handler
/// instead, so the transport has to hand the handler a body past `MaxDataSize`
/// for the handler to be the one that refuses it; that refusal is
/// `region.save-upload-bytes`. `region.cap-body-bytes` is every other
/// capability POST, including an ordinary inventory completion on the same
/// route.
pub const REGION_SAVE_BODY_BYTES: &str = "region.save-body-bytes";
pub const REGION_CAP_BODY_BYTES: &str = "region.cap-body-bytes";
/// The seed and event-queue poll request body (`SEED_BODY_LIMIT`,
/// `crates/ferroan-client/src/caps.rs`), charged under the routes `seed` and
/// `poll` (Q569d). `region.cap-body-bytes` covers every capability POST other
/// than the seed; the two environment cap names the light-share push reads
/// arrive in this body.
pub const REGION_SEED_BODY_BYTES: &str = "region.seed-body-bytes";
pub const REGION_AGENT_CAPS: &str = "region.agent-caps";
pub const OBJECT_MEDIA_LLSD: &str = "region.object-media-llsd";
pub const OBJECT_MEDIA_UPDATE_BYTES: &str = "region.object-media-update-bytes";
pub const OBJECT_MEDIA_WHITELIST_BYTES: &str = "region.object-media-whitelist-bytes";
pub const OBJECT_MEDIA_URL_BYTES: &str = "region.object-media-url-bytes";
pub const OBJECT_MEDIA_UPDATE_FACES: &str = "region.object-media-update-faces";
pub const OBJECT_MEDIA_WHITELIST_ENTRIES: &str = "region.object-media-whitelist-entries";
/// The ids one build-window request names (`Q919`). The three capabilities
/// `BunchOfCaps.RegisterRegionServiceHandlers` (192-199) registers —
/// `GetObjectPhysicsData`, `GetObjectCost` and `ResourceCostSelected` — each
/// walk a list the request carries, and the pin caps nothing: it converts every
/// element with `OSD.AsUUID` and looks every one up, so the byte cap does not
/// bound the work: a list of some 170 000 entries — 49 bytes an id in the
/// recorded form, inside `region.cap-body-bytes`' 8 MiB — would buy a reply near
/// 49 MB and a group walk per distinct linkset it names. Ferroan refuses the
/// count past 16 384 with this readout and the bad request the handler uses for
/// a refusal, a status the pin would not have sent for such a request, which it
/// caps nothing and answers in full. The bound admits one whole linkset —
/// `MAX_LINKSET_PRIMS` is 10 000, and `GetObjectCost` is asked per selected
/// part, so selecting a single large linkset is the case it exists for — with
/// room for a second. The reply is proportional to the count and the recording
/// measures both ends of it: `GetObjectCost`'s entries are 286 bytes each and
/// `GetObjectPhysicsData`'s 252, so 16 384 ids hold a reply to 4.5 MiB and
/// 3.9 MiB while the request itself is 784 KiB. Charged under each cap's own
/// name as the route.
pub const BUILD_COST_IDS: &str = "region.build-cost-ids";
/// The two bounds the build window's three cost caps put on the JSON arm of
/// their body sniff (`Q919`). `SimpleOSDMapHandler.cs` 99 reads a body through
/// `OSDParser.Deserialize`, whose fourth arm is LitJson, and
/// `crates/ferroan-region/src/object_costs.rs` carries that arm through
/// `ferroan_services::profiles::wire::deserialize_json` — the port of
/// `OSDParser.DeserializeJson` at libopenmetaverse `a3596616`, which is the
/// reader the pin's arm runs. That port refuses two things the pin does not: it
/// reads no body past `MAX_RPC_BODY_BYTES`, 1 MiB, and nests no value past
/// `MAX_RPC_DEPTH`, 128, because LitJson's reader recurses one level per nested
/// bracket and would run until the stack overflows. The outer bound is
/// `region.cap-body-bytes`, 8 MiB, so a JSON body between the two is refused
/// here and not there, and both refusals answer the 400 the pin's own `catch`
/// at 101-105 answers for a body `Deserialize` will not read. A legal request
/// stays well inside both: an id is 39 bytes in JSON, the dashed uuid in quotes
/// and its comma, so 16 384 of them under `region.build-cost-ids` are 624 KiB
/// against the XML form's 784 KiB, and each of the three handlers reads one
/// flat list of ids and no nesting of its own. Charged under each cap's own
/// name as the route.
pub const CAP_JSON_BYTES: &str = "region.cap-json-bytes";
/// The nesting half of [`CAP_JSON_BYTES`]: the same call site, the same reader
/// and the same reason. `JsonError::Depth` carries no depth, so as at
/// `profiles.rpc-depth` the observed count is the ceiling plus one for every
/// over-deep body rather than the depth that body reached.
pub const CAP_JSON_DEPTH: &str = "region.cap-json-depth";
pub const EXPERIENCE_LLSD: &str = "region.experience-llsd";
/// The serialised document one `SimulatorFeatures` GET answers
/// (`MAX_REPLY_BYTES`, `crates/ferroan-region/src/simulator_features.rs`), 2
/// MiB and charged under the route `SimulatorFeatures` (Q918). The pin bounds
/// nothing on that path and the feature map itself carries no bound, which is
/// the pin's shape (D235); what this bounds is the copy one request serialises,
/// and only region code grows it. `region.experience-llsd` and
/// `region.object-media-llsd` are the same guard on the two other caps that
/// answer a whole LLSD document.
pub const REGION_SIMULATOR_FEATURES_BYTES: &str = "region.simulator-features-bytes";
/// The agent entries `ExperienceModule.m_ExperiencePermissions` (25) holds,
/// filled at connect by `OnNewClient` (113-116) and read by the permission
/// cache's consumers (Q644). The pin caps nothing and never removes an agent
/// entry; Ferroan keeps the soonest-connected agent out when a new one arrives
/// past the cap, and the evicted agent's next read answers as an agent the
/// cache never saw — the empty lists and `None` the pin answers for one.
pub const EXPERIENCE_PERMISSION_CACHE: &str = "region.experience-permission-cache";
/// The rows one agent entry of `ExperienceModule.m_ExperiencePermissions` (25)
/// holds. The pin's per-agent dictionary caps nothing: an `OnNewClient` fill
/// (113-116) stores every pair the service reply carries and
/// `SetExperiencePermissions` (367-387) adds one row per successful service
/// write. Ferroan keeps 4096 rows per entry — a fill past the bound keeps the
/// reply's first rows and a write past it stores nothing, the service write's
/// answer untouched — each reporting the drop on the route of the write that
/// hit it (Q644). `experience.list-rows` bounds the in-process service's
/// store reads and covers neither the remote connector's replies nor these
/// writes.
pub const EXPERIENCE_PERMISSION_ROWS: &str = "region.experience-permission-rows";
/// The `ExperiencePreferences` PUT body `HandlePutExperiencePreferences` 242
/// reads whole and deserialises (Q669). The pin caps nothing:
/// `OSDParser.DeserializeLLSDXml` reads the request stream to its end, and the
/// transport bound is `region.cap-body-bytes`. Ferroan charges 64 KiB — the
/// count `region.object-media-whitelist-bytes` keeps — before the parse builds
/// a tree from the bytes, and refuses past it.
pub const EXPERIENCE_PREFERENCES_BODY: &str = "region.experience-preferences-body";
/// The `UpdateExperience` POST body `UpdateExperiencePostHandler` 1043 reads
/// through `ReadFully` (1520–1537) and sniffs (1045) (Q669). The same transport
/// bound and the same uncapped read; Ferroan charges `http.post-body`'s 1 MiB
/// before the parse.
pub const EXPERIENCE_UPDATE_BODY: &str = "region.experience-update-body";
/// The `GetMetadata` POST body `GetMetadataPostHandler` 974 reads through the
/// same `ReadFully` and parses with `DeserializeLLSDXml` (978) (Q669). Its
/// content is two ids, so Ferroan charges 16 KiB — the count
/// `region.object-media-url-bytes` keeps — before the parse.
pub const EXPERIENCE_METADATA_BODY: &str = "region.experience-metadata-body";
/// The block walks one region's frame has not answered yet (Q721's review FIX 4),
/// spent before `ExperienceModule.cs` 382's post is made and given back when the
/// frame answers it. The pin caps nothing: 382 runs on the CAPS handler's own
/// thread and the walk is a synchronous `ForEachSOG` inside it, so a block costs
/// one walk and no queue. Ferroan's walk runs on the frame thread and the post
/// rides the frame's unbounded request channel, so the number of scans waiting is
/// a count of its own; 16 is the figure `estate.experience-inflight` gives for
/// requests the frame has not answered, and one unit here is heavier — a
/// whole-region scan rather than one viewer packet.
pub const REGION_EXPERIENCE_REVOKE_INFLIGHT: &str = "region.experience-revoke-inflight";
/// The `experience_permissions_denied` posts the frame holds while the script
/// thread's shared command queue is full (Q721's review FIX 5), and the high-water
/// report a revocation walk makes when it ends holding more of them than
/// `ferroan_scripting::COMMAND_QUEUE`'s own depth (Q721's review FIX on the denial
/// bound). Nothing is refused: the figure is a report, the list's own bound is one
/// held denial per item, and every grant the walk reached is cleared at 707-708
/// whatever the queue did. The pin's `PostEvent` (`PhloxExecutionScheduler.cs` 757
/// at Pin10) enqueues on an unbounded queue and
/// cannot refuse, so it holds nothing and has no bound; the only depth it tests
/// is the recipient script's own runtime queue at dequeue (1828), which is a
/// different bound on a different thing.
pub const REGION_EXPERIENCE_DENIED_PENDING: &str = "region.experience-denied-pending";
pub const REGION_CHILD_DESTINATIONS: &str = "region.child-destinations";
pub const REGION_CHILD_NOTICES: &str = "region.child-notices";
pub const REGION_CHILD_ADMISSIONS: &str = "region.child-admissions";
/// Transport attempts one serve-end Presence logout may make
/// (`region.presence-logout`, Q269). Only a transport failure retries; a
/// refused reply is the service's verdict and is returned without one. The
/// report counts the attempts the exhausted logout spent.
pub const REGION_PRESENCE_LOGOUT: &str = "region.presence-logout";
pub const PROBE_SERVICE_ATTEMPT: &str = "probe.service-attempt";
/// How many entries of one run's presence call log a failed settle's error
/// lists, in the order the run's proxies saw them (`probe.presence-call-log`,
/// Q974). An entry is one call, or one run of consecutive calls that posted the
/// same form, and a dropped call never extends the entry listed before it. The
/// rest are counted and named as a count and never as text, and the drop is reported
/// through this id because the bound is the one place the line can lose the call
/// that explains a leftover row. The pin has no matching cap -- it has no
/// harness, no settle and no failure text -- so the bound is ours, and it is a
/// count and a width because the two grow from different places: an unbounded
/// `getagents` poll runs every 100 ms for the whole 40-second settle window, and
/// a session id is a credential.
pub const PROBE_PRESENCE_CALL_LOG: &str = "probe.presence-call-log";
/// How many of one principal's logged-in sessions a single lost-logout
/// recovery probes and clears (`grid.recovery-candidates`, Q812). The
/// invocation's ledger holds one entry per login the bot made, so the bound is
/// on the POSTs one failed settle may make rather than on the sessions it saw;
/// the oldest entries past it are not probed and the drop is reported.
pub const GRID_RECOVERY_CANDIDATES: &str = "grid.recovery-candidates";
pub const REGION_PARCELS: &str = "region.parcels";
/// The permission questions one `llRequestPermissions` may leave open against
/// a granter's viewer (Q809, P4.12a;
/// `crates/ferroan-scene/src/frame/scene_permissions.rs`). A question is open
/// only for a script the script thread holds, and the thread holds 64
/// (`script.region-held`), so 64 is the count a region can legitimately reach.
/// The pin caps nothing here: its one `m_waitingForScriptAnswer` and one
/// `m_requestedPerms` (`LSLSystemAPI.cs` 3166-3168 at Pin10) are per script
/// instance and die with it, and `CancelPermissionRequests` (3186-3194) ends
/// the question on a reset, an unload and an owner change. Ferroan's registry
/// is scene state and outlives a stopped script until that script's answer
/// arrives, so the cap is the bound; a request that would open one more is
/// refused under this id and the call answers the pin's silent return — no
/// question to the granter and no `run_time_permissions` to the script.
pub const REGION_PERMS_OPEN_QUESTIONS: &str = "region.perms-open-questions";
/// One `ScriptQuestion`'s two text fields (Q809, P4.12a): the root part's name
/// and the owner's name, each cut the way `Util.StringToBytes256` cuts at the
/// pin (`Util.cs` 2880-2883 → `Utils.StringToBytes(str, 255)`), 254 bytes of
/// text and a NUL, because the template's `Variable 1` field carries a one-byte
/// length (`message_template.msg` 4253-4254) and a longer text cannot be
/// written at all. The part's name is the script's own — `llSetObjectName`
/// writes it — so the cut is a bound on external input, reported through
/// `ferroan_scene::create_update::text_field_with`'s own truncate action.
pub const REGION_PERMS_QUESTION_TEXT: &str = "region.perms-question-text";
/// The per-parcel `SendLandUpdateToAvatarsOverMe` walks (`LandObject.cs`
/// 1002-1026) one estate environment clear runs
/// (`crates/ferroan-scene/src/frame/scene_estate_flag_write.rs`, Q716). The
/// pin caps none of them: `LandChannel.ClearAllEnvironments` (216-221) walks
/// every parcel and `LandObject.StoreEnvironment` (2152-2168) runs the walk
/// for every parcel whose environment version moved, so at the 65,536-parcel
/// bound `region.parcels` allows a single `estatechangeinfo` or
/// `EstateChangeInfo` write could start that many walks on the frame thread,
/// each over every attached viewer. Ferroan stops the clear's walks at this
/// budget and reports the drop under this id with the moved count as the
/// observed value; every parcel is still cleared — the budget bounds the
/// sends, not the map replacement.
pub const REGION_ESTATE_CLEAR_WALKS: &str = "region.estate-clear-walks";
/// The direction rule the ban-enforcement nearest-point march runs under
/// (Q653): after the pin's `Normalize` (`LandObject.cs` 199), the march's
/// direction must be finite in both components and not the zero pair. The
/// pin marches on whatever the normalisation leaves — a non-finite
/// direction spins the loop or throws on the bitmap index, and an
/// underflowed one steps nowhere (TB402) — while Ferroan refuses the march,
/// which falls to the centre leg the pin's own `nearestPoint ??=`
/// (`Scene.cs` 6176-6177) provides. The refusal reports one direction
/// measured and the one that broke the rule, the rule convention.
pub const REGION_BAN_MARCH_DIRECTION: &str = "region.ban-march-direction";
/// The iteration cap the ban-enforcement march runs under (Q653): twice the
/// parcel's box cell count plus eight steps. The pin's loop
/// (`LandObject.cs` 252-263) carries no cap of its own. A unit-normalised
/// direction cannot reach the cap — its dominant component moves at least
/// 1/√2 per step, so the walk leaves the box within √2·min(W,H)+2 steps,
/// under twice the box's cells plus eight — so the cap bounds a direction
/// some future caller slips past the direction guard's id, and past it the
/// march refuses, reporting the cap and the step count.
pub const REGION_BAN_MARCH_STEPS: &str = "region.ban-march-steps";
pub const REGION_SPAWN_POINTS: &str = "region.spawn-points";
pub const GROUPS_REQUEST_BYTES: &str = "groups.request-bytes";
pub const GROUPS_QUERY_BYTES: &str = "groups.query-bytes";
/// The region's own bound on the viewer's group-search text (Q749): the
/// `GroupsModule.FindGroups` entry (`crates/ferroan-region/src/groups.rs`)
/// measures the decoded text in bytes before any search runs and answers the
/// empty list past 8,192, reporting the hit here. [`GROUPS_QUERY_BYTES`]
/// bounds the same text at the service's Robust entry and answers the failure
/// document past it, which the pin's connector shape reads as no hits; the
/// region's figure is the service's, so a search the region lets through is
/// one the remote service would not refuse either, and both arms answer the
/// same for text past it. The pin caps no text on this path —
/// `SQLiteGroupsData.cs` 74-82 binds the `LIKE` parameter with no length
/// limit — so this is Ferroan's own bound under AGENTS.md section 6, and the
/// refusal searches nothing and truncates nothing.
pub const GROUPS_FIND_QUERY_BYTES: &str = "groups.find-query-bytes";
pub const GROUPS_REPLY_ROWS: &str = "groups.reply-rows";
pub const GROUPS_STORE_ROWS: &str = "groups.store-rows";
pub const GROUPS_STORE_ROW_BYTES: &str = "groups.store-row-bytes";
/// The durable group creates one region's store runs at once, shared by every
/// circuit (Q759 FIX 7, row P5.24c). `GroupsService.CreateGroup` stores the group
/// row and then its three roles and its founder's membership as six separate
/// statements with no transaction around them (`GroupsService.cs` 197-212 at
/// Pin10 `7dbaf74dd6`; the pin's `SQLiteGroupsData` has none either), so a create
/// whose circuit has gone away is waited out across the write and not cancelled
/// inside it: dropping it between two statements leaves the name taken with no
/// founder in it and every later create of that name refused as a duplicate.
/// Every circuit gets its own worker and its own in-flight count
/// (`spawn_group_requests`, bounded per circuit by `client.group-requests`), so
/// waiting one out per departed circuit retains one worker and one admitted
/// request each with no aggregate figure over them. The shared place is that
/// figure: a driver takes one before the write begins and gives it back when the
/// write returns, so a worker is retained only while its driver holds one and at
/// most `MAX_CREATE_WRITE_SLOTS` workers can be retained for the whole region.
/// Everything in front of the place — the duplicate-name read, the level gate and
/// the wait for the place itself — is cancelled with the driver, so a circuit that
/// leaves during any of them writes nothing and retains nothing. The pin bounds
/// none of this path: its `JobEngine` runs one job per client (`JobEngine.cs` 71,
/// 75-81) over a 5000-job collection whose overflow is dropped with a warning
/// (182-215), and its SQLite store serialises writers itself, so this is Ferroan's
/// own bound under AGENTS.md section 6. A create past the figure **waits and is
/// not refused** — the pin admits every create its gates allow, and refusing one
/// here would refuse what the reference accepts — so the kind is soft and the
/// action a delay: the configured figure and the places held when the wait began.
pub const GROUPS_CREATE_WRITE_SLOTS: &str = "groups.create-write-slots";
pub const GROUPS_MAX_BANS: &str = "groups.max-bans";
pub const GROUPS_BAN_ENTRIES: &str = "groups.ban-entries";
pub const GROUPS_NOTICE_REPLY_BYTES: &str = "groups.notice-reply-bytes";
pub const GROUPS_GATHER_PENDING: &str = "groups.gather-pending";
/// The whole `POST /hg-groups` body (Q37f1). `HGGroupsServiceRobustConnector.ProcessRequest`
/// reads it with a `StreamReader` and no cap, exactly as it reads `POST /groups`,
/// so this is the same allowance the sibling bound makes and for the same
/// reason: the grids that call this one are other grids, and the body arrives
/// from outside the trust boundary `ControlPlaneAccess` draws.
pub const GROUPS_HG_REQUEST_BYTES: &str = "groups.hg-request-bytes";
/// The notices one `GETNOTICES` reply answers before Ferroan keeps its newest
/// and reports the rest (Q824). [`GROUPS_REPLY_ROWS`] bounds the same 4,096 and
/// refuses past it; this id is separate because what the notice list does past
/// its cap is not a refusal but a readout beside a list of the newest notices,
/// and one id carries one kind and one action.
pub const GROUPS_NOTICE_LIST_ROWS: &str = "groups.notice-list-rows";
/// The stored attachment name a group notice's message bucket carries (Q767).
/// `GroupsModule.CreateGroupNoticeIM` (Pin10 `7dbaf74dd6`, `GroupsModule.cs`
/// 1179-1180) writes `Encoding.UTF8.GetBytes(info.noticeData.AttachmentName)`
/// whole into a `19 + name.Length` array, so the name the notice was stored with
/// decides the size of the instant message every recipient of that notice gets,
/// and no cap stands between the stored row and the wire. Ferroan cuts the name
/// at the 255 bytes `Util.StringToBytes256` gives the same message's two strings
/// and answers the cut notice with a readout under this id rather than a message
/// too large to queue; the bound is soft, because a name past it still describes
/// a notice and a viewer is better served the truncated name than none.
pub const GROUPS_NOTICE_ATTACHMENT_NAME: &str = "groups.notice-attachment-name";
pub const REGION_PARCEL_ACCESS: &str = "region.parcel-access";
/// Access and ban rows one parcel may hold when a `ParcelAccessListUpdate`
/// appends to the live list (Q651). The pin places no cap on this path:
/// `LandObject.UpdateAccessList` (`LandObject.cs` 1155-1165) appends every
/// entry of the packet to a copy of `LandData.ParcelAccessList`, and the
/// module's gates (683-730) read the `0x1B` mask, the estate's `TaxFree`, the
/// powers the flags ask for and `CanEditParcelProperties` and nothing else.
/// The only bounds the path is subject to are the wire's — the entry count is
/// one byte, so one update carries at most 255 entries, and the 4096-byte
/// `UDPPacketBuffer` the pin receives straight into without comparing `nbytes`
/// against it (`OpenSimUDPBase.cs` 298-311) caps a non-compressible update near
/// 167 — and neither bounds what a parcel
/// accumulates across updates, because a resend of a transaction id inside its
/// 30 s window appends again with no dedup (1126-1152). Ferroan bounds **one
/// parcel's** stored list at the 65,536 the region load (`region.parcel-access`)
/// and the archive load (`oar.parcel-access`) also use: the three share the
/// value and not the reach, those two counting a region's rows on load and one
/// load's parcel files while this counts a single parcel, so the aggregate
/// across parcels grown by updates is bounded by none of them. It counts live
/// rows — an update the cap refuses first drops, on the work copy, the rows
/// `LandObject.ExpireAccessList` (2126-2129) would have taken — and it records
/// no transaction id, so the next packet of a refused transaction is a first
/// packet and clears again.
pub const REGION_PARCEL_ACCESS_UPDATE: &str = "region.parcel-access-update";
/// Access and ban rows one parcel may hold when `ClientOnParcelEjectUser`
/// bans its target (Q658a). The pin places no cap on this path either:
/// `LandManagementModule.ClientOnParcelEjectUser`
/// (`LandManagementModule.cs` 2618-2627) builds a `LandAccessEntry` carrying
/// the target's id, `AccessList.Ban` and `Expires = 0` and adds it to
/// `land.LandData.ParcelAccessList`, and `LandData.cs` 574-584 is a plain
/// property over one field, so nothing counts the list — no count, limit or
/// eviction appears on the path. The handler's gates are the target's presence
/// (2598-2600), the target's administratorship (2603) and the caller's parcel
/// power or its own administratorship (2607-2610), and none of them bounds
/// what a parcel accumulates: the entry is a fresh row every time, with no
/// flags-equality find and no replace, so one eject with the lowest bit set
/// adds one row however many times the same caller repeats it. That is the
/// shape `region.parcel-access-update`'s transaction resend has, and this path
/// shares the update path's other half too — the pin's `Add` fires no
/// `TriggerLandObjectUpdated`, so the row lives only as long as the region's
/// land objects, and Ferroan queues no store for it either. Ferroan bounds one
/// parcel's stored list at the 65,536 `region.parcel-access` (the region load),
/// `oar.parcel-access` (the archive load) and `region.parcel-access-update`
/// (the live update) already use, and an eject that would take a parcel past it
/// still moves its target and still sends both alerts, because 2614-2616 run
/// before the ban at 2618, and stores no row. Unlike the update path this cap
/// does not reap first: `removed_by_expiry` reaps on the update path because a
/// viewer's resend inside its 30 s window is a common writer and one expired
/// row standing would refuse it forever, while reaching 65,536 rows here takes
/// 65,536 power-gated eject packets against one parcel, by which point every
/// writer of that parcel is already at its room. `docs/found/Q658a.md` records
/// the divergence from the pin.
pub const REGION_PARCEL_ACCESS_EJECT: &str = "region.parcel-access-eject";
pub const REGION_PARCEL_BYTES: &str = "region.parcel-bytes";
/// Land removals the frame's pending queue holds at once (Q224). One entry is
/// one parcel's global id, waiting for the region task to run the pin's
/// `RemoveLandObject`. The pin places no cap here: `LandManagementModule.Clear`
/// (`LandManagementModule.cs` 874-897) collects every parcel's `GlobalID` into
/// a list and fires `TriggerLandObjectRemoved` for each, so the count is the
/// region's parcel count and the pin's own list is unbounded. Ferroan bounds it
/// at the 65,536 `region.parcels` already puts on a region's stored parcels:
/// one pass can remove no parcel the region does not hold. A refused excess is
/// dropped with the warning the queue records, because a removal the writer
/// never runs leaves a `land` row the next load reads back as a parcel the
/// region no longer holds.
pub const REGION_LAND_REMOVALS: &str = "region.land-removals";
/// Parcel store writes the frame's pending list holds at once (Q224). One entry
/// is one parcel's `StoreLandObject` write waiting for the region task, the list
/// Q648's single slot became so that a divide's two parcels cannot drop one of
/// each other behind a full writer channel. The pin holds no such queue: its
/// store is a synchronous call on the edit's own thread, so the bound is
/// Ferroan's and it is small — the list only grows while the writer's four-slot
/// channel is full, and 64 entries are 32 divides' worth of stores behind a
/// writer that has taken no message. A refused excess is dropped and reported
/// here with the observed count; the parcel's `land` row then keeps the bytes it
/// arrived with, which for a divide's cut leaves the region coming back
/// undivided rather than as two overlapping rows.
pub const REGION_LAND_STORES: &str = "region.land-stores";
/// Entries the `ParcelInfoRequest` reply cache holds (Q701b). One entry is
/// one parcel id's snapshot of the land, its parsed x/y and the region access
/// the miss captured; the pin's cache is unbounded, so the bound is Ferroan's.
pub const REGION_PARCEL_INFO_CACHE: &str = "region.parcel-info-cache";
/// The text bytes the `ParcelInfoRequest` reply cache's entries retain
/// (Q701b). One entry's charge is its snapshot's Name and Description UTF-8
/// lengths; the pin's entries hold a reference to the live `LandData` and
/// never duplicate the text, so the bound is Ferroan's.
pub const REGION_PARCEL_INFO_TEXT_BYTES: &str = "region.parcel-info-text-bytes";
pub const REGION_OBJECTS: &str = "region.objects";
/// The sim-wide prim count one parcel's land allows
/// (`region.simwide-prims`, Q851). The bound is
/// `LandObject.GetSimulatorMaxPrimCount` (`LandObject.cs` 463-483 at Pin10):
/// the parcel's `SimwideArea` over the region's area, times
/// `RegionInfo.ObjectCapacity` and `RegionSettings.ObjectBonus`, then clamped
/// to the region capacity. `PrimLimitsModule.DoCommonChecks` (197-198) refuses
/// a ground rez whose part count plus the parcel owner's sim-wide tally is
/// greater than it, while `PrimLimitsModule` is listed in the region's
/// `permissionmodules` (56-68, 74-86). The pin sends this same number as the
/// `SimWideMaxPrims` element (`LLClientView.cs` 6830) and Ferroan already
/// computes it in `ParcelMap::parcel_properties`; this is the second reader,
/// and a refusal here reports the capacity as configured and the wanted count
/// as observed.
pub const REGION_SIMWIDE_PRIMS: &str = "region.simwide-prims";
pub const REGION_TAKE_JOBS: &str = "region.take-jobs";
/// Buy jobs the frame's queue holds (`region.buy-jobs`, Q711). One job is one
/// admitted `ObjectBuy` block whose sale type sends the item to the inventory
/// or asset services (a Copy or a Contents buy); an Original buy never queues.
pub const REGION_BUY_JOBS: &str = "region.buy-jobs";
/// Set-home requests the frame's queue holds (`region.set-home-jobs`, Q658b).
/// One request is one admitted `SetStartLocationRequest` (packet 324) whose
/// parcel and telehub the frame has frozen and whose remaining service calls
/// the region's worker still owes. The pin runs `ClientOnSetHome`
/// (`LandManagementModule.cs` 2646-2696) on the viewer's own thread and caps
/// nothing; Ferroan's frame thread does no I/O (D6), so the hand-off is bounded
/// and a request past the bound is refused and reported. A refusal is the one
/// path in that handler the pin has no counterpart for, and it answers the
/// string the pin answers when a request cannot be honoured (2691) rather than
/// leaving the viewer with nothing, as the buy pass's refused send does.
pub const REGION_SET_HOME_JOBS: &str = "region.set-home-jobs";
/// Notecard assets the frame's queue holds (`region.notecard-assets`, Q537).
/// One job is one admitted `osMakeNotecard` whose asset is on its way to the
/// asset service's `Store`. The pin stores synchronously inside the deferred
/// call and cannot queue; Ferroan's frame thread does no I/O (D6), so the
/// hand-off is bounded and a job past the bound is refused and reported while
/// the inventory item still lands — the pin's own store failure leaves the
/// item pointing at an asset the service never took, and this leaves it the
/// same way.
pub const REGION_NOTECARD_ASSETS: &str = "region.notecard-assets";
pub const REGION_CROSS_JOBS: &str = "region.cross-jobs";
/// Sit queries the frame holds at once, queued for the physics worker or
/// unanswered (Q199a). `JoltScene.SitAvatar`'s `Util.FireAndForget` dispatch
/// caps nothing; a query past this bound is refused and answered the way a
/// missed sit ray is, so no viewer waits on a seat that was never posted.
pub const REGION_SIT_INFLIGHT: &str = "region.sit-inflight";
pub const REGION_CROSS_POST_BYTES: &str = "region.cross-post-bytes";
/// Decoded `attach_objects` entries one crossing payload may carry
/// (`region.cross-attachments`, Q571i). The pin's receiver decodes the array
/// with no cap at all — `AgentData.Unpack`
/// (`Source/OpenSim.Framework/ChildAgentDataUpdate.cs` 893, the loop at 897 to
/// 907) runs `scene.DeserializeObject` per element and the owner filter at
/// `AttachmentsModule.cs` 371 comes after every one of them — so a peer's
/// payload sets both the decode count and the temporary-object count, and the
/// only thing bounding it today is the 1 MiB `http.post-body`, which bounds the
/// bytes and not the elements inside them. Ferroan checks the array's own
/// length before the first element is decoded, so the refusal stops the decodes
/// and the add loop together, reports here, lands no attachment and completes
/// the arrival the way an arrival with no attachments does. The value is four
/// times `Constants.MaxAgentAttachments` (38), the most the pin's own sender can
/// produce; the row and the reachability are in `docs/limits/`.
pub const REGION_CROSS_ATTACHMENTS: &str = "region.cross-attachments";
pub const REGION_CROSS_IN_BYTES: &str = "region.cross-in-bytes";
pub const REGION_INVENTORY_REZ_JOBS: &str = "region.inventory-rez-jobs";
/// Inventory operations the frame has admitted and the region has not answered
/// yet (`region.inventory-op-jobs`, Q854, extended by Q855, Q911, Q912 and
/// Q929). One job is one viewer packet of whichever of the eight kinds `OpJob`
/// carries — `MoveInventoryItem` (Q854), the three removals (Q855),
/// `CreateInventoryItem` and the four folder packets (Q911), the three edits
/// (Q912) and the two gesture toggles (Q929) — and a place is taken when the
/// frame admits it and freed when the frame applies that job's last delivery,
/// or by the worker where the job answers nothing and so has no delivery to
/// wait for: a removal, a folder operation, a gesture toggle, a create the
/// service refused, and a move whose read-backs found no row. The count
/// therefore holds jobs the worker has already taken as well as the ones still
/// sitting in the frame's channel. A
/// move packet carries up to 255 blocks, because the template gives
/// `InventoryData` a one-byte count, and the worker makes the one `MoveItems`
/// call and every `GetItem` read-back for all of them, so this bounds packets in
/// flight and not items. C# runs `Scene.MoveInventoryItem`
/// (`Scene.Inventory.cs` 1685-1700) to completion on the packet's own handler
/// thread, so the bound is a Ferroan one like `region.response-jobs` is: the
/// frame thread does no I/O (D39). A full bound refuses the packet before any
/// service call — nothing moves, nothing is stored and the viewer hears nothing.
/// The pin has no queue to fill; a move the inventory service refuses still
/// answers with its read-backs (`Scene.Inventory.cs` 1691-1692).
pub const REGION_INVENTORY_OP_JOBS: &str = "region.inventory-op-jobs";
/// Task moves and task deletes one seated circuit has deferred while an earlier
/// one of its is still out (`region.task-move-queued`, Q915 and Q938). The pin's
/// per-circuit `JobEngine` (`JobEngine.cs` 75, concurrency one) runs one
/// `MoveTaskInventory` handler to completion - including
/// `RemoveNonCopyTaskItemFromPrim`'s removal at `Scene.Inventory.cs` 2069 -
/// before the next queued packet's handler looks the row up at 2098, so a second
/// drag out of the same prim cannot build a second item from a row the first has
/// not yet taken. The engine takes the delete too: `LLClientView.cs` registers 287
/// at 8612 beside 288's 8613, so a delete queues behind a drag on one circuit and
/// a drag behind a delete, and Q938 gave the queue's entry the two arms
/// `TaskWait::{Move, Remove}` that say which is which. Ferroan's frame thread
/// admits the packet and posts the job to the region's worker, so the removal
/// lands on a later frame turn; a second operation on the same circuit while that
/// circuit's first is out is held in the circuit's own queue and re-run when its
/// completion drains it, the re-run finding the row gone and answering the silence
/// 2098-2106 gives. One entry is one deferred operation, a drag or a delete; the
/// bound is on how many a single seated circuit may stack behind one, and a full
/// queue refuses the packet - it posts no job and the viewer hears nothing -
/// because the pin's own queue is the circuit's packet buffer, bounded by the
/// transport and not here. The queue is the circuit's and not the viewer's because
/// the pin's engine is: one `JobEngine` per view (`LLClientView.cs` 555), the
/// handler queued on the receiving client's own engine (786), and a closing
/// circuit disposes its own waiting queue and no other's (637, then `JobEngine.cs`
/// 107, 123, its processing loop ended at 221). So the circuit stamps the
/// admission generation it was made with into the post, the frame refuses a packet
/// whose generation is not the seated one at that door, and a replaced or removed
/// generation's queue is dropped at the moment the seat changes rather than left
/// for the drain to discard.
pub const REGION_TASK_MOVE_QUEUED: &str = "region.task-move-queued";
/// Purges one region runs beside its ordered inventory worker
/// (`region.inventory-purges`, Q911 finding 6). `PurgeInventoryDescendents`
/// (285) is the one inventory packet the pin does not run to completion on the
/// packet's own thread: `Scene.HandlePurgeInventoryDescendents`
/// (`Scene.PacketHandlers.cs` 703-718) raises `PurgeFolderAsync` on the thread
/// pool behind a `FireAndForget` (709-712) and returns, so a purge is ordered
/// against nothing that follows it. Ferroan's region runs every admitted
/// inventory job through one worker to keep two writes of one agent to one
/// folder in order, and a purge that joined that queue held every later write of
/// every viewer in the region for the length of one `PurgeFolder` call. Four
/// places per region, hard: a purge that finds them all taken is dropped with
/// this readout and the viewer is told nothing, which is what the pin's own
/// fire-and-forget tells them. The place in `region.inventory-op-jobs` goes back
/// when the purge gets one of these, because from that line the purge is no
/// longer a job waiting on the ordered worker. The pin has no ceiling to compare
/// with — its thread pool is unbounded — so 4 is a Ferroan bound and not a
/// ported one, and it is the count of purges in flight and not of folders.
pub const REGION_INVENTORY_PURGES: &str = "region.inventory-purges";
/// UTF-16 code units one `CreateInventoryCategory` folder name may carry
/// (`region.inventory-category-folder-name`, Q911 finding 8). The cut itself is
/// the pin's and not a Ferroan one: `BunchOfCaps.CreateInventoryCategory` tests
/// `folderName.Length > 63` at 1245 and takes `Substring(0, 63)` at 1246, 63
/// being the length `InventoryFolderBase.Name` keeps. What the pin does not do is
/// say so — its one debug line (1276-1277) belongs to the six body refusals and
/// the two read failures, and a name it shortened is none of those — so an
/// operator reading a region's diagnostics cannot see that a folder was saved
/// under a different name than the viewer typed. This reports the cut, and only a
/// cut: a name of exactly 63 units takes 1245's false branch and reports nothing.
/// The observed value is the count the viewer's name carried rather than the
/// bound, because that is the number the request put here, and the action is
/// `Truncate`: the name's prefix survives and its tail is cut, which is what
/// `Substring(0, 63)` does. The count is in UTF-16 code units and not in
/// characters, because `.Length` at 1245 counts units and an astral character
/// therefore costs two of them. The bound is the pin's, so unlike most of this
/// catalog it refuses nothing: the folder is still added, under the shortened
/// name.
pub const REGION_INVENTORY_CATEGORY_FOLDER_NAME: &str = "region.inventory-category-folder-name";
/// Script-rez jobs the frame's queue holds (`region.script-rez-jobs`, Q450d).
/// One job is one `llRezObject` or `llRezAtRoot` call that passed every check
/// reading no asset and is waiting for the region's worker to read the object
/// asset the frame thread cannot fetch (D39).
pub const REGION_SCRIPT_REZ_JOBS: &str = "region.script-rez-jobs";
/// New-script jobs the frame's queue holds (`region.rez-new-script-jobs`,
/// Q897). One job is one `RezScript` (304) packet that has been decoded and is
/// waiting for the region's worker to ask the frame for the gate and the write
/// and then fetch the default script asset the frame thread cannot fetch (D39).
/// Every packet takes a slot, the viewer's "New Script" included: the fork
/// between it and `RezScriptFromAgentInventory` is on the frame thread in
/// `Scene::apply_rez_new_script`, after the worker has taken the job, so a
/// packet naming an item spends a slot of this bound here and is answered as
/// stopped without the gate running. The pin runs the whole act to completion on the packet's own
/// handler thread (`Scene.RezScript`, `Scene.Inventory.cs` 2575-2585) and caps
/// nothing, so the bound is a Ferroan one and its shape is
/// `region.inventory-rez-jobs`: sixteen jobs, the same figure the two
/// inventory queues beside it carry. A full bound refuses the packet before
/// the gate runs — nothing is put into the object's Contents and the viewer is
/// told nothing, which is what the pin answers when its `OnRezScript` is null
/// (`LLClientView.cs` 10654-10655). The item cap is not this id's: the row the
/// add lands is charged to `object.task-items` under the route `rez-script`.
/// Charged on the queue's own saturation, under the route `rez new script`.
pub const REGION_REZ_NEW_SCRIPT_JOBS: &str = "region.rez-new-script-jobs";
/// Bytes one script rez's inventory item name may carry
/// (`region.script-rez-item-bytes`, Q450d): the engine's own ceiling on one
/// LSL string, `ferroan_scripting::MAX_STRING_LEN`.
pub const REGION_SCRIPT_REZ_ITEM_BYTES: &str = "region.script-rez-item-bytes";
pub const REGION_GIVE_JOBS: &str = "region.give-jobs";
/// Folders one folder-give job creates (`region.give-folders`, Q626): the
/// copies `Scene.GiveInventoryFolder` stores, one per folder of the sender's
/// subtree. Past the ceiling the job stops and posts nothing; the copies
/// stored before it stay with the recipient, as the pin's own unbounded
/// recursion cannot reach.
pub const REGION_GIVE_FOLDERS: &str = "region.give-folders";
/// Items one folder-give job gives (`region.give-items`, Q626): every item of
/// the sender's subtree the bucket's id set names, each through the item give.
/// The same stop as the folder ceiling's.
pub const REGION_GIVE_ITEMS: &str = "region.give-items";
/// Folder collections one folder-give job's bulk walk reads
/// (`region.give-walk-folders`, Q626): the `GetFolderContent` reads
/// `SendBulkUpdateInventoryFolderRecursive` makes over the copies it walks.
/// Past the ceiling the walk refuses and the job posts nothing.
pub const REGION_GIVE_WALK_FOLDERS: &str = "region.give-walk-folders";
/// Item rows one folder-give job's bulk walk collects
/// (`region.give-walk-items`, Q626): the rows the walk's packets accumulate
/// before the frame delivers them. The same stop as the walk-folder ceiling's.
pub const REGION_GIVE_WALK_ITEMS: &str = "region.give-walk-items";
/// Group ids one region's group chat session dictionaries track (Q753). The
/// pin's two dictionaries (`GroupsMessagingModule.cs` 78-79) have no bound and
/// their keys never leave: `ResetAgentGroupChatSessions` (815-822) removes an
/// agent from every list and leaves every group key behind, so the count grows
/// with every distinct group any agent in the region ever opened a session in,
/// until the process restarts. A group over the bound is not tracked and is
/// invited nowhere, with this reported once; the events the viewer sees are
/// unaffected.
pub const REGION_GROUP_CHAT_SESSIONS: &str = "region.group-chat-sessions";
/// Agents one group's group chat session lists hold (Q753). The pin has no
/// bound. Both lists hold only agents who opened or sent in a session in this
/// region. An agent over the bound is not tracked, so a later `SessionSend`
/// to them re-invites instead of delivering; this is reported once.
pub const REGION_GROUP_CHAT_MEMBERS: &str = "region.group-chat-members";
/// Group chat session packets one region holds in flight (Q753). The pin runs
/// `GroupsMessagingModule.OnInstantMessage` (649-725) on the client's async
/// job queue, whose two connector calls are synchronous there, and bounds the
/// queue at 5000 jobs per client (`JobEngine.cs` 66, 182-216). Ferroan's two
/// calls are async, so the packet rides a spawned task and this bounds the
/// tasks. A packet past the bound is dropped with this reported: the viewer
/// gets no answer from the pin either, so nothing it can read changes.
pub const REGION_GROUP_CHAT_POSTS: &str = "region.group-chat-posts";
/// Members one group chat fan-out walks (Q754). `SendMessageToGroup`
/// (`GroupsMessagingModule.cs` 289-427) asks the groups connector for every
/// member of the group (298), asks presence for all of them (311-312) and then
/// walks the online ones (350-421), sending each a copy of the viewer's own
/// packet. The pin bounds nothing: `GETGROUPMEMBERS` carries no service cap
/// (`docs/limits/groups.reply-rows.md`, Q824), so the list is bounded only by
/// the store's `groups.store-rows` — 100,000 rows in one read — and one viewer
/// packet could put that many sends on the frame's request channel, which is
/// unbounded and refuses only when the region is stopping. Ferroan cuts that
/// answer at 1,024 before the presence ask and walks the cut list, reporting
/// the count the cut left behind; it is past the region's `MaxAgents` (100 by
/// default, `RegionInfo.cs` 698) by an order of magnitude, so no group a real
/// region holds is cut, and a group that is reports rather than amplifying.
pub const REGION_GROUP_CHAT_FANOUT: &str = "region.group-chat-fanout";
/// Groups the online-members cache holds (Q754). `m_usersOnlineCache`
/// (`GroupsMessagingModule.cs` 74-76) keeps each group's `PresenceInfo[]` for
/// `m_usersOnlineCacheExpirySeconds` — 20 — so a room full of talkers does not
/// ask presence per line; the pin's cache is unbounded in its keys and Ferroan's
/// holds 256. A group past the bound is not cached, so its next line asks
/// presence again, which is what the pin does with an empty cache; the members
/// reached and the order they are reached in are the same either way.
pub const REGION_GROUP_CHAT_PRESENCE_CACHE: &str = "region.group-chat-presence-cache";
/// Bytes one group chat message's bucket holds (Q754). 334-339 fills an empty
/// or lone-zero-byte bucket with `Util.StringToBytes256` of the group's name,
/// which is `Utils.StringToBytes(str, 255)` (`Util.cs` 2880-2883) and so holds
/// 254 bytes of text, cut on a character boundary, with one NUL appended. The
/// name comes from the groups service and is outside input; the same conversion
/// already carries `script.instant-message-bucket` for the script's own bucket
/// text, and this is the group chat's call of it, under its own id.
pub const REGION_GROUP_CHAT_BUCKET: &str = "region.group-chat-bucket";
/// Instant-message deliveries one region holds on the frame's channel (Q754).
/// `SendMessageToGroup`'s local delivery (418) hands every online member of the
/// group a copy of the sender's own packet, and `TerrainFrame::request`
/// (`crates/ferroan-scene/src/frame.rs` 12977-12979) writes to a channel that
/// never refuses while the receiver lives, so nothing bounds those sends and the
/// request carries no reply a delivery could wait on: 1024 members
/// (`region.group-chat-fanout`) under eight packets in flight
/// (`region.group-chat-posts`) is 8192 requests on an unbounded channel.
/// Ferroan gives the region one budget of four times the fan-out bound and takes
/// a place per delivery, the place riding the request as an opaque guard the
/// loop drops once the packet is on the recipient's feed. Every exit gives it
/// back: the closed channel's `Err` consumes the request, and a stop drops the
/// requests still queued. A delivery with no free place is refused without
/// waiting and reported here. The invitation a member who has not opened the
/// session gets takes no place — it rides the viewer's event queue, which holds
/// three bounds of its own: `event.bytes` at 256 KiB, the one an oversized
/// element meets first and the only hard one, then the soft `event.queue` at
/// 256 elements and `event.queue-bytes` at 4 MiB per agent.
pub const REGION_GROUP_CHAT_DELIVERIES: &str = "region.group-chat-deliveries";
/// Messages the region's group notice away queue holds (Q768, row P5.28b).
/// Ferroan's bound; the pin's is an unbounded channel.
/// `GroupNoticeSender` builds its queue as
/// `Channel.CreateUnbounded<GridInstantMessage>` with `SingleReader = false` and
/// `SingleWriter = false` (`GroupNoticeSender.cs` 53-54 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), and `Send` (73-77) writes every
/// message with `TryWrite` into it, so nothing in the pin bounds the depth and a
/// large group's away list sits whole until the four workers drain it. The list it
/// drains is 514's, filled at 528 by the members who pass 518 and hold no active
/// root in this process and handed over at 530-531 when it holds anything, which
/// bounds the input already: `region.group-notice-fanout` cuts 515's member list
/// at 1,024 before the walk. This bound is that same figure, for one reason — one
/// notice's away list is at most the cut, so a single notice always fits and the
/// bound is reached only by a second notice whose messages are still waiting when
/// the next arrives. A message that finds the queue full is refused with this
/// readout and a warning naming the recipient, the fan-out goes on to the next
/// member and the notice is not retried: the pin gives a message `TryWrite`
/// refused no answer either, because `TryWrite` on an unbounded channel cannot
/// fail, and the refusal is Ferroan's own condition and not the grid's verdict on
/// the recipient. The wave — at most four hand-overs out of the queue at once — is
/// the pin's `DefaultInFlight` (48) and carries no id here, as
/// `im.grid-send-queue`'s three workers carry none for the route, and the wait in
/// front of the hand-over is the route's own bounded queue and not a figure of
/// this one.
pub const REGION_GROUP_NOTICE_AWAY_QUEUE: &str = "region.group-notice-away-queue";
/// Members one group notice fan-out walks (Q942). The create path
/// (`GroupsModule.OnInstantMessage`'s `GroupNotice` arm, Pin10
/// `7dbaf74dd6`, `Addons/OpenSim.Addons.Groups/GroupsModule.cs` 427-533) asks the
/// groups connector for every member of the group at 515 and walks that list at
/// 515-531, sending one `CreateGroupNoticeIM` to each member who accepts notices
/// and holds `ReceiveNotices` (518) — to the agent's active root client at 524-526
/// where there is one, and to `m_noticeSender`'s away queue at 527-531 where there
/// is not. The pin bounds nothing: `GETGROUPMEMBERS` carries no cap of the
/// service's own (`docs/limits/groups.reply-rows.md`, Q824), so the only bound
/// above the list is the store's `groups.store-rows` — 100,000 rows in one read —
/// and one viewer's instant message could put that many sends on the frame's
/// request channel, which `TerrainFrame::request`
/// (`crates/ferroan-scene/src/frame.rs`) leaves unbounded and refuses
/// only when the region is stopping. Ferroan cuts 515's answer at 1,024 before the
/// walk and reports the count the cut left behind, and walks that cut list. The
/// figure is `region.group-chat-fanout`'s, which Q754 chose for the same
/// amplification under a different module, and it is this row's own id because
/// the readout names the module and the bound has its own file: a notice cut
/// reported under the group chat id would send a reader to
/// `GroupsMessagingModule.SendMessageToGroup`. It is past this region's
/// `MaxAgents` (100 by default, `RegionInfo.cs` 698) by an order of magnitude and
/// past every count the fixture records, so no group a real region holds is cut.
/// The deliveries themselves are not counted here: they take a place from the
/// budget `region.group-chat-deliveries` holds, which this row reuses unchanged
/// and does not give a second counter of its own.
pub const REGION_GROUP_NOTICE_FANOUT: &str = "region.group-notice-fanout";
/// Group notice create paths one region holds in flight (Q942). The pin runs
/// `OnInstantMessage` on the client's own async packet queue
/// (`LLClientView.cs` 9126-9149 over the engine 555 and 786 builds), bounded at
/// 5000 jobs and dropping past that (`JobEngine.cs` 66 and 182-216), and its four
/// connector calls — `GetAgentGroupMembership` (433), `AddGroupNotice` (503),
/// `GetGroupMembers` (515) and one `GetGroupNotice` per delivered member (522's
/// `CreateGroupNoticeIM`, whose read is at 1169) — are synchronous inside the
/// handler. Ferroan's are async and the
/// circuit posts the packet fire-and-forget (`post_scene` in `circuit.rs` drops
/// the answer it is handed), so the create path rides a spawned task per packet
/// and this bounds the tasks in flight per region; the ceiling is
/// `region.group-chat-posts`'s, the same eight, because both hold one viewer
/// packet against a walk of the group's members and the pin runs both handlers on
/// that one queue. Without it the amplification is not the frame's channel but
/// the connector and the store: eight packets each walking 1,024 members is 8,192
/// deliveries under `region.group-chat-deliveries`, but a thousand notice packets
/// in flight would be a thousand `AddGroupNotice` writes and a thousand member
/// lists, which no other bound in the path counts. Past the cap the packet is
/// dropped with this reported and the module never sees it; nothing the viewer can
/// read changes either way, because the pin gives a dropped packet no answer and a
/// notice that was not stored is not stored on a retry either. Only a packet that
/// reaches the create path spends a place: the post reads
/// `GroupsClient::registered` and `notices_enabled` — the pin's
/// `m_GroupsModule is null` and 429-430's `!m_groupNoticesEnabled` — before it
/// takes one, so a region with no groups connector, or one whose
/// `[Groups] NoticesEnabled` is false, which is not the shipped default but is the
/// shipped switch, spends none and starts no task. The readout's observed value is
/// the ceiling plus one, because the permit that refused the packet carries no
/// count of what was already in flight.
pub const REGION_GROUP_NOTICE_POSTS: &str = "region.group-notice-posts";
/// The age a viewer's group-service copy may reach before the frame reports it
/// (`region.group-powers-age`, Q876). The bound is `GROUP_POWERS_MAX_AGE` in
/// `crates/ferroan-scene/src/frame/scene_permission_facts.rs`, sixty seconds,
/// and it is the pin's own: `RemoteConnectorCacheWrapper` holds a
/// `GroupMembershipData` for `GROUPS_CACHE_TIMEOUT = 1 * 60` seconds
/// (`RemoteConnectorCacheWrapper.cs` 49, written at 83 through
/// `ExpiringCacheOS.AddOrUpdate`, which turns seconds into milliseconds at
/// 168–170) between reads of the group service, and an entry past it is removed
/// (`ExpiringCacheOS.cs` 130) so the next read fetches again
/// (`RemoteConnectorCacheWrapper.cs` 350). Ferroan's frame does no I/O (D39), so
/// the region's arrival fetch stands in for the read — stamped at
/// `Request::Attach`, refreshed by an `Inbound::DeleteRights` push, by the
/// (386) `AgentDataUpdateRequest`'s own read and, past this age, by a
/// revalidation the frame posts and the region's worker fetches
/// (`region.group-powers-jobs`) — and this is how long one such fetch is served
/// before it is reported. A check that finds the copy past the age reports here
/// once per entry and serves it anyway: dropping the copy would refuse every
/// group right in the region a minute after each login while the revalidation is
/// out, and that is a wrong the pin never makes, because the pin's own read
/// blocks until its fetch answers. It stops serving that copy once a revalidation
/// for it fails — the pin's own answer, not a Ferroan harshness: a purged entry
/// is a miss (378), the miss fetches (396), a thrown delegate leaves nothing
/// `Put` (397). The configured count is the bound, the observed the age in
/// seconds. [D-Q876](../../../docs/decisions/D-Q876-group-powers-copy-age.md).
pub const REGION_GROUP_POWERS_AGE: &str = "region.group-powers-age";
/// Group-powers revalidations the frame's queue holds
/// (`region.group-powers-jobs`, Q876). One job is one viewer whose copy of the
/// group service's answer has reached `GROUP_POWERS_MAX_AGE` and is waiting for
/// the region's worker to fetch it again, because the frame thread does no I/O
/// (D39) and the pin's own connector re-reads the service once its cache entry
/// expires (`RemoteConnectorCacheWrapper.cs` 350). One job per agent per cache
/// life and not one per read: the frame marks the copy before it posts, which is
/// the pin's `m_ActiveRequests` rule (52, 385, 401) that a read finding a fetch
/// already out starts none. A job past the bound is dropped and reported here —
/// the copy keeps answering, as the age bound serves it, and the mark is cleared
/// so the next read past the age posts again. Its own queue and not
/// [`REGION_ACCOUNT_LOOKUP_JOBS`]'s, because a second producer on that queue
/// would stale the arithmetic its row records.
pub const REGION_GROUP_POWERS_JOBS: &str = "region.group-powers-jobs";
/// Remote-load starts the frame's queue holds (`region.remote-load-jobs`,
/// Q452). One job is one admitted `llRemoteLoadScriptPin` start whose copied
/// item has landed; the pin rez's on the calling run itself
/// (`Scene.Inventory.cs` 2753–2856), and the frame does no I/O (D39), so the
/// asset fetch rides the region's remote-load worker and this bounds the
/// starts it holds. A full queue refuses the post: the copy stays and the
/// script hears the refusal the way the pin's `catch` hears an exception.
pub const REGION_REMOTE_LOAD_JOBS: &str = "region.remote-load-jobs";
/// Response jobs the frame's queue holds (`region.response-jobs`, Q665). One
/// job is one admitted `InventoryDeclined`, `TaskInventoryDeclined` or
/// `TaskInventoryAccepted` message whose copy the region's response worker
/// moves; an `InventoryAccepted` never queues, because its arm reads no
/// service and the frame forwards it at once.
pub const REGION_RESPONSE_JOBS: &str = "region.response-jobs";
/// Folder collections one response job's bulk walk reads
/// (`region.response-walk-folders`, Q665): the `GetFolderContent` reads
/// `SendBulkUpdateInventoryFolderRecursive` makes over the folder a decline or
/// a task accept moves. Past the ceiling the walk stops and posts no packet.
pub const REGION_RESPONSE_WALK_FOLDERS: &str = "region.response-walk-folders";
/// Item rows one response job's bulk walk collects
/// (`region.response-walk-items`, Q665): the rows the walk's packets
/// accumulate before the frame delivers them. The same stop as the
/// walk-folder ceiling's.
pub const REGION_RESPONSE_WALK_ITEMS: &str = "region.response-walk-items";
pub const REGION_UNREADABLE_PRIMS: &str = "region.unreadable-prims";
pub const REGION_BACKUP_FRAMES: &str = "region.backup-frames";
/// The configured `[Startup] UpdateTempCleaningEveryNSeconds` the temporary-object
/// sweep's frame test divides by (`region.temp-cleaning-frames`, Q849). The key's
/// name says seconds and its value counts frames (`Scene.cs` 1159 against 1857).
/// Zero would make the frame test divide by zero and a value past the bound would
/// space the sweep past reason; Ferroan refuses both at open and reports this
/// limit, as the terrain interval does (`region.terrain-frames`) and the backup
/// interval does (`region.backup-frames`). The default is 180.
pub const REGION_TEMP_CLEANING_FRAMES: &str = "region.temp-cleaning-frames";
pub const REGION_LINKSET_PRIMS: &str = "region.linkset-prims";
/// Most bytes a `prims.linksetdata` cell can carry and still load into a
/// store (Q667).
pub const REGION_LINKSET_COLUMN_BYTES: &str = "region.linkset-column-bytes";
/// The parsed notecards one region's notecard cache holds (Q375). The pin's
/// `PhloxNotecardCache` has no bound; a card over the bound is answered from
/// its fetch and not cached.
pub const REGION_NOTECARD_CACHE_ENTRIES: &str = "region.notecard-cache-entries";
/// The bytes one region's notecard cache holds: the stored cards' text plus
/// 32 bytes per line (Q375). The pin's cache has no bound; a card over the
/// bound is answered from its fetch and not cached.
pub const REGION_NOTECARD_CACHE_BYTES: &str = "region.notecard-cache-bytes";
/// The notecard fetch jobs one region's queue holds and the region's notecard
/// worker has not taken yet (Q375). The pin queues every miss on the process-wide
/// thread pool with no bound; a full queue answers the read the fetch-failure
/// shape — the query key, the fetch's pause and the miss shout — and reports here.
pub const REGION_NOTECARD_FETCH_JOBS: &str = "region.notecard-fetch-jobs";
/// One notecard pattern walk's whole-card deadline (Q376): the two pattern
/// finds walk a card's lines on the frame thread under one 250 ms, reported
/// here rather than under [`REGEX_MATCH_TIMEOUT`], which D131 gives the
/// script regex calls that keep the pin's per-match shape.
pub const REGION_NOTECARD_WALK_TIMEOUT: &str = "region.notecard-walk-timeout";
/// The landmark asset fetch jobs one region's queue holds and the region's
/// landmark worker has not taken yet (Q448). The pin queues every
/// `llRequestInventoryData` hit on the process-wide thread pool with no bound;
/// a full queue still answers the query key and still leaves the script's
/// second, and the event never comes.
pub const REGION_LANDMARK_FETCH_JOBS: &str = "region.landmark-fetch-jobs";
/// The landmark asset's bytes one fetched text may run to before the frame
/// parses it (Q448). `asset.remote-body` (16 MiB) bounds the body before the
/// region's worker reads it; this is the frame thread's own ceiling, because the
/// pin runs its walk inside the queued body and Ferroan runs the walk and the
/// lossy copy on the frame thread. A body past it is answered the empty text the
/// pin's null-asset branch posts, and reports here.
pub const REGION_LANDMARK_TEXT_BYTES: &str = "region.landmark-text-bytes";
/// The landmark asset's bytes one viewer landmark read may run to before the
/// circuit parses it (Q916). The same ceiling as [`REGION_LANDMARK_TEXT_BYTES`]
/// at a second door and for the same reason: `asset.remote-body` (16 MiB)
/// bounds the body before the read answers, and this is the ceiling on the work
/// the read's own task then does with it. The pin caps nothing on either route,
/// and its viewer route parses inside `HandleTeleportLandmarkRequest` on the
/// packet thread (`LLClientView.cs` 10739-10745 at Pin10
/// `7dbaf74dd6`), so a body past it is Ferroan's own refusal and is answered
/// with the pin's own unreadable-asset sentence. A body past it reports here and
/// the script route's reports under its own id.
pub const REGION_LANDMARK_ASSET_TEXT_BYTES: &str = "region.landmark-asset-text-bytes";
/// The account lookups one region's queue holds and the region's account worker
/// has not taken yet (Q484b). The pin blocks on its connector inside the script
/// engine's own body, so it queues nothing; Ferroan's frame thread does no I/O
/// (D39), so a lookup the requests or `llName2Key` fall back to leaves the
/// frame and a full queue answers it the way a missing account is answered —
/// the query key with no event for the requests (Q484b's two and Q485's two),
/// the zero key for `llName2Key` — and reports here.
pub const REGION_ACCOUNT_LOOKUP_JOBS: &str = "region.account-lookup-jobs";

/// The owner identities one region's queue holds and the region's owner-name
/// worker has not taken yet (Q368). The pin resolves `llTextBox`'s owner inside
/// the send, blocking on the group record or the account connector, so it queues
/// nothing; Ferroan's frame thread does no I/O (D39), so the deferred send leaves
/// the frame and a job past the queue is answered the way a lookup miss is
/// answered — no text box, and the script's one second still due, which is the
/// pin's own silent false branch at `DialogModule.cs` 172 and `LSLSystemAPI.cs`
/// 1787 — and reports here. Its own queue and not
/// [`REGION_ACCOUNT_LOOKUP_JOBS`]'s, because a second producer on that queue
/// would stale the arithmetic its row records.
pub const REGION_OWNER_NAME_JOBS: &str = "region.owner-name-jobs";

/// The places the frame holds for `llRequestUsername` and
/// `llRequestDisplayName`'s outstanding account lookups, and the depth of the
/// queue of requests waiting for one (Q484b; Q485's `llRequestAgentData` and
/// `llRequestUserKey` share both bounds). The pin counts every `RunAsync`
/// body against `MAX_ASYNC_WORKERS` and queues the rest without bound; Ferroan's
/// scene route takes a place when the frame accepts a lookup and gives it back
/// when the answer lands, and a request past both bounds is answered the way a
/// missing account is — the query key its 100 ms already owes and no event — and
/// reports here.
pub const REGION_NAME_REQUEST_PLACES: &str = "region.name-request-places";
/// Maximum root and child prims retained for one linkset (D42).
pub const MAX_LINKSET_PRIMS: u64 = 10_000;
pub const OBJECT_COALESCED_PRIMS: &str = "object.coalesced-prims";
pub const OBJECT_UPDATE_FIELD: &str = "object.update-field";
pub const OBJECT_XML_BYTES: &str = "object.xml-bytes";
pub const OBJECT_TASK_ITEMS: &str = "object.task-items";
/// The joined text one `iwMakeNotecard` body may carry
/// (`object.notecard-text-units`, Q561): the pin's own `MAX_LENGTH` cap in
/// UTF-16 units. The pin refuses past it without a word and its own memory
/// wall keeps a pin script from reaching the boundary; on Ferroan a source
/// literal carries the over-cap text inside the engine's accounting, so the
/// refusal answers the pin's five seconds and reports here.
pub const OBJECT_NOTECARD_TEXT_UNITS: &str = "object.notecard-text-units";
pub const OBJECT_MATERIAL_NOTATION_BYTES: &str = "object.material-notation-bytes";
pub const OBJECT_CREATE_UPDATE_TEXT: &str = "object.create-update-text";
/// The bulk-update packet's text fields, cut the way
/// `object.create-update-text` cuts them (Q683).
pub const OBJECT_BULK_UPDATE_TEXT: &str = "object.bulk-update-text";
/// One `InventoryDescendents` item block's text fields (`object.descendents-text`,
/// Q711): `Util.StringToBytes256` cuts the Name and Description the same way
/// the create-update reply's are cut, and the cut reports here.
pub const OBJECT_DESCENDENTS_TEXT: &str = "object.descendents-text";
pub const REGION_SCENE_INBOUND: &str = "region.scene-inbound";
pub const REGION_INBOUND_RETRY: &str = "region.inbound-retry";
/// One wait in a runtime region stop that ran past its bound
/// (`region.stop-bound`, Q805). The bound is
/// `ferroan_region::region_stop::STOP_BOUND`, five seconds, and the route names
/// the step. Six routes of the stop report this id, and the comment names all
/// six because the first cut of this file named five — `save-queue` and
/// `save-join` were bounded by a later commit on the same row, and a catalog
/// that understates what an id reports sends a reader of a readout looking for
/// a step that is not there: `staged-closes`
/// (`child_drive::close_staged_closes`), `chat-route` (`StartChat::close`'s
/// join of the delivery thread, whose task a crossing leaves owned by the stop's
/// own slot rather than detached), `save-collect` (the frame's `force_backup`
/// answer), `save-queue` (either send into the writer's bounded queue),
/// `save-finish` (either answer from the writer) and `save-join` (the writer's
/// own exit, which a crossing aborts rather than detaches). Two waits sit outside
/// every bound, and both are named here rather than left implicit because a
/// readout's reader should not have to guess which step cannot report: the
/// admission aborts (`SimulationState::abort_every_admission`), which are
/// unbounded because a crossing would drop the only handles to the admissions
/// still running and lose the closes they own, and the frame's thread join, which
/// no handle exposes.
/// [docs/limits/region.stop-bound.md](../../../docs/limits/region.stop-bound.md)
/// is the row that says so. The pin bounds nothing in this path — no timeout on
/// `Scene.Close()`, no deadline on the XML-RPC handler (`RemoteAdminPlugin.cs`
/// 974, 1027) — so this is a Ferroan bound and the wait is dropped rather than
/// refused.
pub const REGION_STOP_BOUND: &str = "region.stop-bound";

/// The longest wait the remote admin's shutdown and restart may ask the process
/// for, in milliseconds (`region.end-delay`, Q692). One hour, held by
/// `ferroan_region::region_lifecycle::MAX_DELAY`.
/// `XmlRpcShutdownMethod` (`RemoteAdminPlugin.cs` 575) hands whatever
/// `Int32.Parse` returns to `new System.Timers.Timer(timeout)` at 614, so the
/// pin arms a wait of up to `Int32.MaxValue` milliseconds, and
/// `XmlRpcRestartMethod` 305–323 sums the `alerts` entries into a second count
/// with no ceiling at all. Both are refused here, against the interval and not
/// against the request's own unit.
/// [docs/limits/region.end-delay.md](../../../docs/limits/region.end-delay.md).
pub const REGION_END_DELAY: &str = "region.end-delay";

/// The lifecycle actions the region's pending slot holds at once
/// (`region.lifecycle-pending`, Q692). One.
/// A second request while one stands is refused rather than stacked or
/// replaced: the pin's `RestartModule.ScheduleRestart` 121–125 stops the
/// countdown it holds and reschedules, and `XmlRpcShutdownMethod` 614–620
/// builds a second timer without stopping the first, so the two methods differ
/// and neither is a queue.
/// [docs/limits/region.lifecycle-pending.md](../../../docs/limits/region.lifecycle-pending.md).
pub const REGION_LIFECYCLE_PENDING: &str = "region.lifecycle-pending";
pub const REGION_ENTITY_UPDATES: &str = "region.entity-updates";
pub const REGION_AVATAR_PACKETS: &str = "region.avatar-packets";
/// Text fields of the `RegionInfo` packet, cut to the one-byte length the
/// template gives them.
pub const REGION_INFO_TEXT: &str = "region.info-text";
/// The two `ScriptTeleportRequest` name fields (195), cut to the width the
/// wire's one-byte count keeps. `llMapDestination`'s sim name arrives from a
/// script call and the object name is the asking part's, and
/// `LLClientView.SendScriptTeleportRequest` hands both to the one-argument
/// `Utils.StringToBytes` overload, which caps nothing and sizes its array from
/// the caller's whole text (`LLClientView.cs` 3875-3876 at Pin10
/// `7dbaf74dd6`, reached from `LSLSystemAPI.cs` 17526). The template declares
/// both fields `Variable 1` (`message_template.msg` 4371), so a one-byte count
/// carries at most 255 of them and the reference's own writer is what breaks
/// past that. Ferroan cuts the array to 255 before it allocates and reports the
/// truncate; the cut answers the same encoded field for every input, so no
/// recorded byte moves. The pin caps nothing here and the bound is Ferroan's,
/// as it is for [`REGION_INFO_TEXT`], the other bound on a one-byte template
/// length; the two are not the same rule, that one cutting the text on a
/// character boundary and stopping it at a U+0000 where this one narrows only
/// the array's width.
pub const REGION_DIALOG_TELEPORT_TEXT: &str = "region.dialog-teleport-text";
/// Region-info writes queued for the write worker and not taken yet
/// (`region.info-writes`, Q616). Every path that writes the stored
/// `RegionSettings` queues here: the `DispatchRegionInfo` cap, the (260)
/// `setregioninfo` method and the two (260) estate-terrain methods (Q621),
/// one job per (260) packet whatever its parameter-block count. The pin's cap
/// path writes synchronously on the HTTP thread and its (260) path runs on the
/// client's 5000-job packet queue, so the bound is Ferroan's own.
pub const REGION_INFO_WRITES: &str = "region.info-writes";
/// Script-driven environment stores the frame has admitted and the region's
/// environment worker has not taken yet (`region.environment-stores`, Q462).
/// `llSetEnvironment` and `llReplaceEnvironment` mutate the environment module's
/// row and then store it and ask for the light-share refresh
/// (`LSLSystemAPI.cs` 20949-20953, 20986-20990), neither of which can run on the
/// frame thread: the refresh's spec carries two closures the region builds and
/// the scene crate cannot, and the store is a database round trip that would
/// stall the frame loop. The frame admits a job into its own queue and the
/// region's worker runs both, a different pressure from `region.info-writes`'s
/// sixteen human-driven estate writes and the same as `region.settings-saves`'s
/// four, on a second queue because the two workers hold different handles.
pub const REGION_ENVIRONMENT_STORES: &str = "region.environment-stores";
/// Script-driven settings saves the frame has admitted and the region's write
/// worker has not taken yet (`region.settings-saves`, Q803). The pin's
/// `RegionSettings.Save()` (`RegionSettings.cs` 120-123) invokes `OnSave`
/// inline with no queue at all, so the bound is Ferroan's own: the frame thread
/// admits a save into its own queue and the region's worker runs the row's
/// read-modify-write, because a save on the frame thread would stall the frame
/// loop on a database round trip. A different pressure from the sixteen
/// `region.info-writes` covers, whose six callers are estate writes behind a
/// cap POST, a (260) packet and the console and so are human-driven; this one
/// is a *script* call, and a script in a loop can fill a queue no human would.
pub const REGION_SETTINGS_SAVES: &str = "region.settings-saves";
/// Converted blocks one (260) terrain packet may put on the write queue
/// (`region.terrain-blocks`, Q621). The pin's `foreach` over a packet's
/// parameter blocks (`LLClientView.cs` 11059, 11077) fires one event per
/// block and each handler saves and fans out (`EstateManagementModule.cs`
/// 681-683, 710-712), with no bound on the count beyond the wire. Ferroan
/// keeps the packet's prefix and cuts the rest, reporting here.
pub const REGION_TERRAIN_BLOCKS: &str = "region.terrain-blocks";
/// Converted ids one (260) `estatechangecovenantid` packet may put on the
/// write queue (`region.covenant-blocks`, Q724). The pin's `foreach` over the
/// packet's parameter blocks (`LLClientView.cs` 11140-11144) fires one event
/// per block and each handler stores the row (`EstateManagementModule.cs`
/// 793-795), with no bound on the count beyond the wire. Ferroan keeps the
/// packet's prefix and cuts the rest, reporting here (D257).
pub const REGION_COVENANT_BLOCKS: &str = "region.covenant-blocks";
/// Entries one damage batch may hold (`region.damage-batch`, Q572). The pin's
/// `ApplyDamage` takes a `List<DamageEntry>` with no cap; the only batches it
/// builds are the physics frame's, one entry per contact, which
/// `JoltScene._contactBufMax` caps.
pub const REGION_DAMAGE_BATCH: &str = "region.damage-batch";
/// Appearance save jobs the frame has made due and the region's save worker
/// has not taken yet (`region.appearance-saves`).
pub const REGION_APPEARANCE_SAVES: &str = "region.appearance-saves";
/// How long a login waits for the row writes its previous session left queued
/// (`region.appearance-save-wait`, Q917 FIX 6). The pin has no wait to bound:
/// `FlushAppearanceSaveOnClose` (`AvatarFactoryModule.cs` 148 at Pin10) calls
/// `SaveAppearance` on the close's own thread, where 921 and 923 are synchronous
/// connector calls, so the row is stored before the close returns. Ferroan's
/// frame thread does not block on HTTP (D6) and acknowledges the removal at once,
/// so the next login's `getavatar` can run while the previous session's write is
/// still in the worker; this is the bound on that wait, and a crossing reports
/// here and reads the stored row anyway.
pub const REGION_APPEARANCE_SAVE_WAIT: &str = "region.appearance-save-wait";
/// Agents whose appearance row writes the save worker has settled and this
/// process still remembers (`region.appearance-settles`, Q917 FIX 6). One entry
/// is one agent's counter, and the counter is what lets a returning login tell a
/// write that settled inside its own `getavatar` read from a row that was always
/// fresh: `region.appearance-save-wait`'s depth reads zero before a write is
/// queued and zero again after it has been written, so a write that starts and
/// finishes between the two samples is invisible to it. The counter never comes
/// down, so it is a second per-agent map beside that depth and carries its own
/// bound here; the oldest agent's counter is dropped when the map is full, and
/// this id reports the drop. The pin bounds nothing, because it has no counter to
/// bound: `FlushAppearanceSaveOnClose` (`AvatarFactoryModule.cs` 148 at Pin10)
/// writes the row on the close's own thread and a relog cannot start before it.
pub const REGION_APPEARANCE_SETTLES: &str = "region.appearance-settles";
/// Inventory item delete jobs the frame has accepted and the region's delete
/// worker has not taken yet (`region.item-delete-jobs`, Q571d). One job is one
/// agent's item list and one ground detach posts one: the worn object's
/// `FromItemID`, which `AttachmentsModule.DetachSingleAttachmentToGround`
/// deletes through `InventoryService.DeleteItems` (`AttachmentsModule.cs` 891
/// at Pin10) once the object is rezzed on the ground. The pin's call is
/// synchronous into the service connector on the module's own thread and
/// Ferroan's frame thread does not block on HTTP (D6), so the hand-off is this
/// queue and its depth is the bound. A viewer's `ObjectDrop` (packet 114) fills
/// it, one job per detach the wearer asked for, so the depth is outside input.
/// A job past the bound is dropped and reported here. The detach has already
/// rezzed the group on the ground by then, so what the dropped job leaves behind
/// is the store's inventory row, for its own sweep, and not a lost object.
pub const REGION_ITEM_DELETE_JOBS: &str = "region.item-delete-jobs";
/// Attachment copies whose inventory add the frame has not heard back about
/// (`region.attach-copy-waits`, Q512). One entry is one scripted wear's
/// take-copy job, keyed by the item id the wear named for it, and carries the
/// ground drop's pending delete while the copy is in flight. The pin's wear
/// copy is synchronous — `AttachmentsModule.AddSceneObjectAsNewAttachmentInInv`
/// 1198–1205 takes the item out of `CopyToInventory`'s own returned list and
/// only then writes `FromItemID`, so `DetachSingleAttachmentToGround`'s
/// `DeleteItems` at 891 always runs after the add — while Ferroan's copy rides
/// to the region's worker (`crates/ferroan-region/src/take_drive.rs`) and the
/// drop's delete rides to a second one
/// (`crates/ferroan-region/src/item_delete.rs`), so the two can cross. The
/// frame holds the delete until the copy's own reply says the item is in, and
/// this bound holds the number of copies it can hold one for. A wear past the
/// bound admits no copy and publishes no item id, which the pin's own 844–846
/// guard reads as a temporary attachment the drop refuses, and reports here.
pub const REGION_ATTACH_COPY_WAITS: &str = "region.attach-copy-waits";
/// The explicit attachment changes one presence may carry before its outfit stops
/// changing (`region.attachment-changes`, Q887). One entry is one wear or one
/// take-off the wearer made while the presence's stored `_ap_` rows were unknown,
/// because the region's login `getavatar` failed, and the save job carries the
/// list so the worker can merge it into the rows it read back
/// (`crates/ferroan-scene/src/frame/attachment_changes.rs`). A presence whose
/// rows were read records nothing: its own model carries the change and its save
/// writes the model. The count is decided from outside — every wear and take-off
/// a viewer asks for appends one and nothing in a session bounds them — so 128 is
/// the bound, the headroom three wear and take-off cycles over the pin's
/// `Constants.MaxAgentAttachments` (38, `Source/OpenSim.Framework/Constants.cs`
/// 33) need. A change past the bound is refused **before** the wearer's outfit
/// changes: the three doors that write an unread presence's model ask whether one
/// more fits and answer without touching anything, and the list keeps every
/// change it does hold, because a delta missing the changes before it is not one
/// the worker can merge and emptying the list would throw away what the wearer
/// did make. The changes that rode still go out on the next save, so the service
/// stores what the wearer asked for and not the rows the worker read back, and a
/// presence at the bound stops accepting attachment changes until an arrival
/// reads its rows and ends the stretch; the report names the agent whose outfit
/// stopped changing.
pub const REGION_ATTACHMENT_CHANGES: &str = "region.attachment-changes";
/// Inventory saves of worn attachments the frame has accepted and the region's
/// save worker has not taken yet (`region.attachment-save-jobs`, Q571h). One
/// job is one worn attachment leaving the scene. Three ways an avatar leaves
/// wear one and **two** of them post: `DeRezAttachments` (546 at Pin10
/// `7dbaf74dd6`, raised by `Scene.RemoveClient` 4083 on a logout or a dropped
/// circuit) and `DetachSingleAttachmentToInv` (916, raised by packets 113 and
/// 397) each post one per worn group, and `DeleteAttachmentsFromScene` (576,
/// raised by `ScenePresence.HasMovedAway` 7590 and 7626 on a teleport away)
/// deletes and clears without writing, exactly as the pin's own 586–591 loop
/// does — it reaches no `UpdateDetachedObject` between them. The pin
/// runs `UpdateKnownItem` (1028) synchronously on the module's own thread and
/// Ferroan's frame thread does not block on HTTP (D6), so the hand-off is this
/// queue and its depth is the bound. A logout fills it — one job per attachment
/// the wearer has on, up to `Constants.MaxAgentAttachments` (38) per presence —
/// so the depth is decided from outside and a job past the bound is dropped
/// with this readout. What the dropped job leaves behind is the item's stored
/// asset and permissions as they were before the attachment was worn, not a
/// lost object: the group has already left the scene and the presence's list.
/// A channel whose receiver the region took and dropped without spawning a
/// worker — the case when the inventory service URI is missing — and a scene
/// that holds no save channel at all are **not** this bound and no queue depth
/// was measured for either, so those two drop the job with their own log line
/// instead of borrowing this id and an invented observed value, as
/// `region.item-delete-jobs` and `region.take-jobs` do for the same two arms of
/// their own queues.
pub const REGION_ATTACHMENT_SAVE_JOBS: &str = "region.attachment-save-jobs";
/// The region stop's wait for the worn attachment's queued saves
/// (`region.attachment-save-drain`, Q571h). The five seconds are
/// [`REGION_STOP_BOUND`]'s own figure — `crate::region_stop::STOP_BOUND`, the
/// same wait a runtime region stop gives each of its six steps — and they get
/// their own id because `region.stop-bound`'s row enumerates those six waits and
/// one file per entry (D-Q790) means a seventh belongs in its own file rather
/// than as an edit to another item's. The wait is in the process shutdown
/// (`stage_shutdown`) and in the registration-failure cascade, not in a runtime
/// region stop, so the row's own subject differs too.
///
/// The pin bounds nothing here because it has nothing to bound: `Scene.Close()`
/// never derezes attachments, so no save is ever in flight at a shutdown, and
/// `UpdateKnownItem` runs synchronously on the module's own thread inside
/// `DeRezAttachments` (`AttachmentsModule.cs` 546–574 at Pin10 `7dbaf74dd6`).
/// Ferroan's frame thread does not block on HTTP (D6), so a save the logout
/// derez or a viewer's detach has handed over can still be queued when the
/// region stops, and this is the bound on waiting for it.
///
/// A crossing is reported with the bound as both the configured and the observed
/// value in milliseconds, under the step `attachment-save-drain`, and the worker
/// task is aborted: every other worker `stage_shutdown` meets is aborted without
/// being waited for first, and this one is waited for because a detach that
/// already handed its save over is the difference between an attachment that
/// survives the logout and one that does not. A save the drain did not reach is
/// lost the way the pin loses every one at process shutdown — the item keeps the
/// asset it had before the detach — and the readout is the worker's own last log
/// line, not a retry, because `UpdateKnownItem` has no retry and no queue to
/// retry from.
pub const REGION_ATTACHMENT_SAVE_DRAIN: &str = "region.attachment-save-drain";
/// Attachments one presence wears (`region.attachments`, Q571c). The count is
/// the pin's `Constants.MaxAgentAttachments` (38,
/// `Source/OpenSim.Framework/Constants.cs` 33 at Pin10 `7dbaf74dd6`) and the
/// test is `AttachmentsModule.AttachObjectInternal` 703, which refuses when
/// what would remain already reaches it, so 38 are held and the 39th is
/// refused. The pin reads the count before it takes `sp.AttachmentsSyncLock`
/// (677 against 714) and its frame is single-threaded, so the window cannot
/// open there; Ferroan re-reads the presence list and re-tests inside the
/// list's lock at the append, because P2.13f's crossing receiver calls the
/// same writer off the frame loop. A second attach arriving in that window is
/// refused and reported here, which the pin's pre-lock snapshot would admit.
pub const REGION_ATTACHMENTS: &str = "region.attachments";
/// The attachment point one attach may resolve to (`region.attachment-point`,
/// Q571c). The packet's byte is masked at `AttachmentsModule.cs` 632
/// (`attachmentPt &= 0x7f`, Pin10 `7dbaf74dd6`), which leaves 0 to 127; the
/// four fallback steps at 637–669 then run, and 671–675 refuse whatever they
/// left above `AttachmentPoint.LastValid` (55) with a `LogWarning` and a false.
/// The refusal is reachable from the wire alone — a packet asking 100 is masked
/// to 100 and refused — and the stored and saved points the steps fall back to
/// reach 255, so the bound is not only the packet's. Ferroan keeps the pin's
/// warning line and reports the refusal here as well, because a bound that
/// refuses outside input owes a readout whether or not the reference leaves
/// one, and the pin's `LogWarning` is neither a wire nor a log contract.
pub const REGION_ATTACHMENT_POINT: &str = "region.attachment-point";
/// Arrival walks one avatar may have in flight (`region.attachment-walks`,
/// Q571e1). One walk is one `AttachmentsModule.RezAttachments` (399–544) over
/// one arriving presence: the appearance read, one `GetMultipleItems` for every
/// worn item (495) and the loop that rezzes what the answer holds (499–542).
/// The pin's two cannot overlap, because `ScenePresence.CompleteMovement` runs
/// on the scene's thread and calls `RezAttachments` synchronously (2531–2546),
/// so a second firing for one presence waits for the first. Ferroan's walk
/// fetches over the inventory service and cannot run on the frame thread (D39),
/// so the wait has to be a bound: a relogin, or a Hypergrid arrival that
/// completes twice, while one walk still holds the avatar's appearance rows is
/// refused and reported, and the rows stay worn until the first walk lifts or
/// rezzes them. A refused walk costs the avatar nothing the pin's own wait
/// would not have cost it.
pub const REGION_ATTACHMENT_WALKS: &str = "region.attachment-walks";
/// Wear posts one region may have in flight (`region.attachment-wear-posts`,
/// Q571e1). One post is one viewer's `RezSingleAttachmentFromInv` (395) or
/// `RezMultipleAttachmentsFromInv` (396) across the thread boundary D39 draws:
/// a task of its own, because the circuit's arm posts and drops the answer,
/// asking the frame for the plan its gates leave and posting what the plan
/// answers to the region's rez worker. The pin runs both handlers to completion
/// on the packet's own thread (`LLClientView.cs` 9382–9387 and 9389–9400, over
/// `AttachmentsModule.cs` 1429–1443 and 1445–1452) and caps nothing of its own;
/// its only bound is the client stack's job queue, 5000 jobs shared by every
/// packet kind, which drops one past that (`JobEngine.cs` `QueueJob` 182–216).
/// Ferroan's frame request channel is unbounded, so nothing else bounds the
/// task set a flood of either packet leaves: the cap counts the posts in flight
/// per region, one per packet, and a post past it is refused before the frame's
/// door is asked and reported here. The viewer's packet still answers applied,
/// because 9385 and 9399 invoke and drop and there is no answer to withhold.
pub const REGION_ATTACHMENT_WEAR_POSTS: &str = "region.attachment-wear-posts";
/// Terrain save jobs the frame's tick has handed off and the region's store
/// worker has not taken yet (`region.terrain-saves`, Q382). One job is one
/// tainted heightmap on its way to the region's `terrain` row. The pin's tick
/// stores synchronously on the frame thread and cannot queue; Ferroan's store
/// runs on its own task (D6), so the hand-off is bounded and a job past the
/// bound is refused and reported while the map keeps its save flag.
pub const REGION_TERRAIN_SAVES: &str = "region.terrain-saves";
/// Decodes the frame has handed off and the region's decode worker has not
/// taken yet (`region.terrain-decode-jobs`, Q738). One job is one assembled
/// terrain upload file — at most `xfer-upload.max-bytes` of it — on its way to
/// the one loader row its name selects. The pin decodes inside the call that
/// received the last packet (`EstateManagementModule.cs` 1750-1751,
/// `TerrainModule.LoadFromStream` 450-478) on the thread that received it and
/// cannot queue; Ferroan's frame thread does no such work (D6), so the decode
/// runs on its own task and the hand-off is bounded at one job. The region
/// takes one upload at a time (1838-1855) and frees its place when the file is
/// complete (1737-1739), before the hand-off, so a second upload can be begun
/// and finished inside one decode; that is the only way this queue fills, and
/// the bound refuses and reports it rather than growing. A closed queue — no
/// worker — abandons the file with its own log line instead.
pub const REGION_TERRAIN_DECODE_JOBS: &str = "region.terrain-decode-jobs";
/// Terrain patch `LayerData` packets a viewer's terrain check has produced
/// and the viewer's circuit has not taken yet (`region.terrain-patches`,
/// Q624). The pin writes each tainted patch straight out
/// (`SendToClients`' legacy branch, `TerrainModule.cs` 1152-1161); Ferroan
/// queues them per viewer and the circuit moves them onto its land bucket
/// only while that bucket's ACK gate has room, so a viewer that stops
/// acknowledging leaves them here. A push past the
/// bound refuses the newest patch and reports this limit, as
/// `region.avatar-packets` does for the avatar queue.
pub const REGION_TERRAIN_PATCHES: &str = "region.terrain-patches";
/// The configured `[Startup] UpdateTerrainEveryNFrames` the frame's terrain
/// tick divides by (`region.terrain-frames`, Q382). Zero would divide by zero
/// and a value past the bound would space the tick past reason; Ferroan
/// refuses both at open and reports this limit, as the backup interval does
/// (`region.backup-frames`).
pub const REGION_TERRAIN_FRAMES: &str = "region.terrain-frames";
/// Flush stamps the frame keeps for the pin's per-script
/// `m_lastOsTerrainFlush` (`region.terrain-flush-stamps`, Q519). The pin's
/// field dies with its script instance and needs no bound; Ferroan's frame
/// keeps one entry per running session that flushed inside the 60-second
/// window, a collection bounded only by the region's script count, so it
/// prunes the expired first and evicts the oldest at the cap, reporting here.
pub const REGION_TERRAIN_FLUSH_STAMPS: &str = "region.terrain-flush-stamps";
pub const REGION_AGENT_ANIMATIONS: &str = "region.agent-animations";
/// Animation overrides one presence keeps (`region.animation-overrides`, Q476).
/// The pin's `MovementAnimationOverrides` dictionary is uncapped; a script may
/// set an override per call, so Ferroan refuses a set past the count.
pub const REGION_ANIMATION_OVERRIDES: &str = "region.animation-overrides";
pub const REGION_NAME_LOOKUPS: &str = "region.name-lookups";
pub const REGION_NAME_CIRCUIT_LOOKUPS: &str = "region.name-circuit-lookups";
pub const REGION_NAME_CACHE: &str = "region.name-cache";
/// The period between two purges of the name cache
/// (`region.name-cache-purge`, Q920, row P6.46). `ExpiringCacheOS` removes an
/// entry only on its `Purge` timer, which runs every `m_expire` milliseconds
/// (`ExpiringCacheOS.cs` 101-144 and 138 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), and the name cache is
/// constructed with `120000` (`UserManagementModule.cs` 65). The readout's
/// configured value is the interval in milliseconds and the observed value is
/// the number of entries one sweep dropped, which is the end of an entry's life
/// and not a refusal.
pub const REGION_NAME_CACHE_PURGE: &str = "region.name-cache-purge";
pub const REGION_NAME_REPLIES: &str = "region.name-replies";
/// The rows the region's answer to one (26) carries
/// (`region.avatar-picker-rows`, Q920, row P6.46).
/// [`CLIENT_AVATAR_PICKERS`] bounds how many searches a circuit may have in
/// flight; this bounds what one search answers with. `UserManagementModule`
/// calls `GetUserData(query, 500, 1)`
/// (`UserManagementModule.cs` 245 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), so 500 is the pin's own stated
/// page size, but `GetUserData`'s body (276-323) never reads `page_size` or
/// `page_number` and the pin has no paging in this door: it answers every match
/// it found. The unbounded pass is the cache one, and it is the one a viewer
/// trips. With an empty query — what a user gets after clearing the picker's
/// search box — the account server trims the query it is posted and searches
/// nothing, so that pass adds nothing, while `q` is `""` and the prefix test at
/// 317 is true for every name, so the scan over `m_userCacheByID.Values` (311)
/// answers every entry this region's name cache holds. Nothing in the handler,
/// the module or the reply bounds that list. The account service's own reply
/// bound, `MAX_SERVICE_REPLY` at 1 MiB, is looser than 500 rows of account
/// fields, so this is the bound that fires first and the one that is
/// load-bearing; on the reply side `client.avatar-picker-datagrams` and
/// `udp.task-outbox` are both out of a legal 500 rows' reach. The configured
/// count is the bound, and one id reports it from two places on this door and
/// the two are told apart by the action. `grid.rs`'s `account_search` stops
/// collecting at the caller's bound as the reply is read and reports `drop`,
/// its observed count the maps the whole reply held: the byte bound does not
/// stop that, because a 1 MiB reply of minimal account fields holds far more
/// than 500 rows and the collection would allocate all of them per in-flight
/// search, up to `client.avatar-picker`'s four per circuit, before the
/// assembled list is cut. `avatar_picker.rs` then cuts the assembled list and
/// reports `truncate`, its observed count the rows the two passes wanted.
/// Bounding at intake moves no row the (26) answers with: the account pass
/// runs first and the assembled list is cut from its front, so a reply past
/// the bound already answers the account pass's first 500 and the intake cut
/// takes away only the allocation behind rows the answer never showed.
pub const REGION_AVATAR_PICKER_ROWS: &str = "region.avatar-picker-rows";
/// Finished world-map reply batches one circuit may hold.
pub const REGION_MAP_BLOCK_REPLIES: &str = "region.map-block-replies";
pub const PRESENCE_AGENT_IDS: &str = "presence.agent-ids";
pub const PRESENCE_CACHE: &str = "presence.cache-entries";
pub const PRESENCE_NULL_SESSIONS: &str = "presence.null-sessions";
pub const PRESENCE_FIELDS: &str = "presence.fields";
pub const PRESENCE_ROW_BYTES: &str = "presence.row-bytes";
pub const PRESENCE_RESULTS: &str = "presence.results";
pub const GRIDUSER_CACHE_ENTRIES: &str = "griduser.cache-entries";

/// Bytes in the `NAME` field of a grid name lookup, measured before the
/// `RegionURI` parse and before the `LIKE` pattern is built from it. C# reads
/// any length the request body carries.
pub const GRID_NAME_BYTES: &str = "grid.name-bytes";

/// The `MAX` field of `get_regions_by_name`. C# reads any `Int32`; Ferroan
/// refuses past 1,024, the rows one reply is built for. Q823 raised
/// `regions.results` above this bound, so this is now the stricter of the two
/// and a name pattern matching past it answers fewer rows than the pin does;
/// `docs/limits/grid.search-max.md` records the difference and
/// `D-Q823-region-list-reads-stop-at-the-ceiling` why the figure stays.
pub const GRID_SEARCH_MAX: &str = "grid.search-max";

/// The area of the snapped `get_region_range` box, in 256 m region cells. C#
/// reads any four `Int32` world coordinates; Ferroan refuses a box spanning
/// more than 1,048,576 cells (1024 x 1024, a 256 km x 256 km area), because
/// the store answers at most `regions.results` rows from any box and no map or
/// grid client asks for a world-sized one.
pub const GRID_RANGE_AREA: &str = "grid.range-area";

/// Rows the client reads from a grid name search reply. C#'s handler builds a
/// block for every row the grid service answers, and the cap the handler asks
/// for (20) is not a filter; Ferroan bounds the rows it reads at 256, above the
/// recorded 25-row over-cap case, so a grid service that answers more than the
/// cap does not make the region do unbounded work per viewer search.
pub const GRID_NAME_SEARCH_ROWS: &str = "grid.name-search-rows";

/// Aliases one `GatekeeperURIAlias` value may name (Q37a2a;
/// `crates/ferroan-config/src/grid_info.rs`, behind `GridInfo::is_local_grid`).
/// The pin splits the value on `,` and keeps every valid host with no cap
/// (`GridInfo.cs` 411-423 at Pin10), so a long value builds one `OSHHTPHost`
/// per comma. Ferroan keeps the first 64 and drops the rest, reporting the
/// drop; the ini file's own byte bound (`config.ini-bytes`) is what caps the
/// text being split, so the count is the only bound this list needs.
pub const GRID_GATEKEEPER_ALIASES: &str = "grid.gatekeeper-aliases";

/// Rows one `Friends` read may return. C#'s plugins return every row the query
/// finds; Ferroan refuses past this, because the reply copies every row.
pub const FRIENDS_ROWS: &str = "friends.rows";

/// Total column text one `Friends` read may keep.
pub const FRIENDS_ROW_BYTES: &str = "friends.row-bytes";

/// Rows one `MuteList` read may return, which is also the number of entries one
/// mute-list reply may carry.
pub const MUTELIST_ROWS: &str = "mutelist.rows";

/// Total column text one `MuteList` read may keep, and so the bytes one mute
/// list reply may carry before it is base64-encoded.
pub const MUTELIST_ROW_BYTES: &str = "mutelist.row-bytes";

pub const CHILD_POSITION_ENDPOINTS: &str = "region.child-position-endpoints";
pub const NEIGHBOUR_DNS: &str = "region.neighbour-dns";
/// One name lookup the two outbound script doors make (Q843): the host's
/// resolver is given a bounded wait and no more, on either of the two paths
/// `ferroan-region`'s `system_resolver` is attached to — the region start, which
/// resolves the hostnames the operator's `[Network]` lists carry, and the HTTP
/// wire's worker, which resolves each request's own host. A lookup that runs
/// past the wait answers the pin's lookup failure and reports here.
pub const SCRIPT_OUTBOUND_DNS: &str = "region.script-outbound-dns";
/// How many outbound name lookups the resolver's queue holds (Q843): the wait on
/// one lookup bounds its own caller and nothing else, so while the one resolver
/// thread is stuck in a `getaddrinfo` that cannot be cancelled, the questions put
/// behind it would otherwise grow with script traffic and be answered to callers
/// that already left. Admission past the bound answers the pin's lookup failure
/// and reports here; a question whose caller's moment has passed is dropped
/// instead of run, so the thread works on a question somebody is still waiting
/// for.
pub const SCRIPT_OUTBOUND_DNS_QUEUE: &str = "region.script-outbound-dns-queue";
pub const LIVE_PORT_BASE: &str = "live.port-base";
pub const CAPTURE_WRITER_QUEUE: &str = "capture.writer-queue";
pub const CAPTURE_FILE_BYTES: &str = "capture.file-bytes";
pub const LIVE_LOG_BYTES: &str = "live.log-bytes";
/// The bytes one read of a region's text may hold in the live grid harness
/// (Q830): the pose-owner witness's read of the process capture, and the
/// readiness read the harness makes while it waits for a region to start. Each
/// read stops at the bound and refuses past it, so no file is allocated from in
/// full. The `--physics` witness's evidence text - the capture and every region
/// Serilog file it joins into - is bounded under `live.physics-log-bytes`.
pub const LIVE_EVIDENCE_LOG_BYTES: &str = "live.evidence-log-bytes";
/// The bytes one `--physics` witness reads as evidence (Q842c): the harness's
/// process capture and, for a C# region, each region Serilog file its window
/// measured, counted together because the witness concatenates them. Each read
/// is bounded before it allocates and the refusal names this id.
pub const LIVE_PHYSICS_LOG_BYTES: &str = "live.physics-log-bytes";
/// The bytes one read of the Q892 temporary-object recording may hold
/// (`xtask/src/temp_objects.rs`): the comparator reads the file the bot wrote
/// beside the region's own log, stops at the bound and refuses past it, so an
/// oversized file costs the bound plus one byte and a refusal rather than an
/// allocation. The readout names this id, the bound and the observed length.
pub const LIVE_TEMP_OBJECT_RECORDING_BYTES: &str = "live.temp-object-recording-bytes";

pub const LIVE_HG_LOG_BYTES: &str = "live.hg-log-bytes";
/// One probe reply the hypergrid pair's recording reads from a grid's Robust
/// (Q37a1b): the read stops at the bound and refuses past it.
pub const LIVE_HG_REPLY_BYTES: &str = "live.hg-reply-bytes";
/// One `regions` table dump the hypergrid pair's recording reads through the
/// schema server's `mysql` client (Q37a1b): the read stops at the bound and
/// refuses past it.
pub const LIVE_HG_DUMP_BYTES: &str = "live.hg-dump-bytes";
/// One `global.json` blob the hypergrid cross leg reads out of the pin to
/// override the NGC 1.2 revision's `sdk` stanza (Q37a1c): the read refuses
/// past the bound, so nothing oversized reaches the clone.
pub const LIVE_SDK_BYTES: &str = "live.sdk-bytes";
/// One `set.json` the live grid harness reads to install a scripted-object set
/// (Q895): the read stops at the bound and refuses past it, so an oversized
/// set costs a refusal and not an allocation. Every other `live.scripted-*`
/// bound is charged against what this file says, so one read carries the whole
/// set's shape.
pub const LIVE_SCRIPTED_SET_BYTES: &str = "live.scripted-set-bytes";
/// How many objects one `set.json` may name (Q895). The count is read before
/// any store row is built, so a set that names too many objects is refused
/// rather than installed part way.
pub const LIVE_SCRIPTED_OBJECTS: &str = "live.scripted-objects";
/// How many scripts one object in a `set.json` may name (Q895). Each script
/// costs one `primitems` row and one asset row, so the count bounds the rows one
/// set writes into the disposable region store and the asset store.
pub const LIVE_SCRIPTED_SCRIPTS: &str = "live.scripted-scripts";
/// One fixed-text field a `set.json` names - an object name, a script name or a
/// witness line (Q895): each goes into a database column and into the report the
/// harness prints, so each read stops at the bound and refuses past it. The
/// witness line is compared exactly by the bot's waiter, so a bound on it also
/// bounds what one run waits for.
pub const LIVE_SCRIPTED_NAME_BYTES: &str = "live.scripted-name-bytes";
/// One `.lsl` file a set names (Q895): the read stops at the bound and refuses
/// past it, so an oversized source is not loaded into the asset row. The
/// aggregate of every source one set installs is bounded by this bound and
/// `live.scripted-objects` times `live.scripted-scripts` together, which is the
/// most files one `set.json` can name.
pub const LIVE_SCRIPTED_SOURCE_BYTES: &str = "live.scripted-source-bytes";
pub const LIVE_MEMORY_STATUS_BYTES: &str = "live.memory-status-bytes";
pub const LIVE_MEMORY_POINTS: &str = "live.memory-points";
/// The bytes one pose-samples recording may hold while Q834's two-server motion
/// comparator reads it: the file `cargo xtask live run physics-course` writes per
/// side, read whole and then parsed row by row. Hard, and charged before the
/// read allocates more than one byte past the bound, so an oversized file costs
/// that byte and a refusal rather than an allocation of the whole file. The
/// sample count is bounded with it rather than given a limit of its own, because
/// every row the parser accepts costs at least the width of four decimal numbers
/// plus a 32-character plane column and a file inside the bound therefore cannot
/// build a list of consequence; a count that disagrees with the rows the file
/// carries is refused by name instead.
pub const LIVE_COURSE_SAMPLES_BYTES: &str = "live.course-samples-bytes";
/// The entries one `live compare first-hour` scan may visit under the run roots,
/// directories and files alike. The run roots are a directory tree this harness
/// wrote and the scan is the comparator's own, so this sits with the other
/// `live.` bounds and not with the bot's; past it the scan refuses instead of
/// stopping early, because a scan that stopped would report a missing recording
/// for one it never reached.
pub const LIVE_FIRST_HOUR_SCAN_ENTRIES: &str = "live.first-hour-scan-entries";
/// The body of one reply to a provisioning post the live grid harness makes
/// against Robust or against a Rust service on the private port (Q937):
/// `/accounts`, `/auth/plain`, `/xinventory` and `/assets` alike, through the
/// one socket writer and reader the harness keeps. Hard, and charged on the
/// read itself in 8 KiB chunks, so a service that answers a hundred megabytes
/// costs the bound plus one chunk and a refusal rather than an allocation of
/// the whole body. The bound is the same 1 MiB the probe reply and the
/// fixture readers carry: a provisioning answer is one document, and the
/// largest one measured is the inventory service's folder reply at a few
/// hundred bytes.
pub const LIVE_PROVISION_REPLY_BYTES: &str = "live.provision-reply-bytes";
/// One read of the pin's `newshirt.dat`, the clothing asset the first-hour
/// walk seeds a second shirt from (Q937): the harness reads the file out of
/// the reference checkout at run time, changes its name line and one
/// parameter value and posts the result, so the file is outside input like
/// every other read of the pin. Hard and charged on the read, so a truncated
/// or corrupted clone costs a refusal and not an allocation. 64 KiB is more
/// than a hundred times the 597-byte file at Pin10 and still below the
/// `live.sdk-bytes` bound a `global.json` blob rides under.
pub const LIVE_SHIRT_DOCUMENT_BYTES: &str = "live.shirt-document-bytes";
/// One read of the pin's `rainbow.j2c`, the JPEG 2000 codestream the first-hour
/// walk hands to the bot as `Harness.texture` and uploads (Q937): the harness
/// reads the file out of the reference checkout at run time, so it is outside
/// input like every other read of the pin. Hard, and charged on the read in
/// 8 KiB chunks rather than on the file's length after a whole one had been
/// loaded, which is the shape the harness's evidence reads already take and the
/// one `hg_pair::read_capped` was generalized for. The bound is the 2 MiB
/// `texture_bytes` already refused past; the FIX moves its position and not its
/// value. 1127 bytes at Pin10, so the bound is over a thousand times the file
/// and the codestream still goes out as one datagram under the 4096 the bot's
/// circuit charges on send.
pub const LIVE_TEXTURE_FILE_BYTES: &str = "live.texture-file-bytes";
pub const GATE_MANIFEST: &str = "gate.manifest";
pub const GATE_EVIDENCE: &str = "gate.evidence";
pub const GATE_FIXTURE: &str = "gate.fixture";
pub const BOT_OBSERVER_HISTORY: &str = "bot.observer-history";
/// One observing circuit's pose samples for the comparator's file (Q830): the
/// sampler keeps the first N samples, reports every refusal past the bound and
/// counts every one of them for the file's trailer, and warns once as the list
/// climbs past 80 percent of it.
pub const BOT_POSE_SAMPLES: &str = "bot.pose-samples";
/// Distinct prim UUIDs one drain may retain (Q830): the set is built from what
/// the region sends, so an inbox bound on one packet does not cap it, and the
/// drain refuses past this count rather than keep growing.
///
/// Two scenarios charge this one id and not two (Q922). The `edit-transform`
/// scenarios fill it through `collect_known` over an eight-second drain, and the
/// first-hour walk fills it through `fill_known`, the one place that file adds to
/// the set, called from every drain it runs and for the prim a build accepts,
/// because a build, a link or a copy that answered with a prim the region was
/// already serving earned a PASS with no new object. One quantity, one bound: a
/// second id for the same 100,000 prim UUIDs would only let the two drift apart.
pub const BOT_KNOWN_PRIMS: &str = "bot.known-prims";
pub const BOT_FERROBOT_CHAT: &str = "bot.ferrobot-chat";
pub const BOT_HOP_STILL: &str = "bot.hop-still";
pub const SLUA_ARCHIVE_BYTES: &str = "slua.archive-bytes";
pub const SLUA_EXPANDED_BYTES: &str = "slua.expanded-bytes";
pub const SLUA_ARCHIVE_ENTRIES: &str = "slua.archive-entries";
pub const SLUA_GLOBAL_HEADER_BYTES: &str = "slua.global-header-bytes";
pub const SLUA_OUTPUT_BYTES: &str = "slua.output-bytes";
pub const SLUA_LIST_ENTRIES: &str = "slua.list-entries";
pub const SLUA_SOURCE_FILE_BYTES: &str = "slua.source-file-bytes";
pub const SLUA_TREE_ENTRIES: &str = "slua.tree-entries";
pub const SLUA_TREE_BYTES: &str = "slua.tree-bytes";
pub const BOT_LOGIN_BODY: &str = "bot.login-body";
pub const BOT_LOGIN_REDIRECTS: &str = "bot.login-redirects";
pub const BOT_SEED_BODY: &str = "bot.seed-body";
pub const BOT_EVENT_BODY: &str = "bot.event-body";
/// The bytes of one HTTP reply the scenario's own readers accept: the folder
/// listing behind the first hour's four fetch steps, the texture upload's
/// completion poll, the texture walk's get, and the two-stage bake exchange.
/// One id for all four, because the bound is one bound -- `BODY_LIMIT` at
/// `tools/bot/src/scenario.rs` 66, which `bakes.rs` used to hold a second copy
/// of -- and a readout that named the call site would say which of the four
/// crossed it rather than how far past the limit the reply went.
///
/// The bound was already there and was already 8 MiB; what it did not do was
/// stop the read. `Response::bytes()` buffers the whole body and the length was
/// compared with the limit afterwards, so a region behind a proxy -- which sends
/// no `Content-Length`, and a folder listing large enough to matter arrives one
/// way or the other -- could put the reply in memory before the check ran. The
/// read now goes through `crate::body::read_limited`, which checks a declared
/// length first and then every chunk, so the limit bounds how much is held and
/// not only which reply is accepted.
pub const BOT_CAP_BODY: &str = "bot.cap-body";
pub const BOT_PENDING_ACKS: &str = "bot.pending-acks";
pub const BOT_DROPPED_NOTICES: &str = "bot.dropped-notices";
/// The bytes of one Q922 first-hour expected-gap list, read back from
/// `fixtures/first-hour/gaps.txt` before a single line of it is parsed. The
/// list holds one line per step the walk did and the server did not answer, and
/// the item that closes the server's door, so its size is a function of the step
/// count and not of anything a region sends; a file past the bound is a file
/// that is not this list, and the read stops.
///
/// There is no row id beside it, and the absence is deliberate: a list may name
/// at most one line per step of the first hour because an unknown or a repeated
/// step is refused, so the step list is the row bound and a count above it could
/// never be reached.
pub const BOT_FIRST_HOUR_GAPS_BYTES: &str = "bot.first-hour-gaps-bytes";
/// The bytes of one Q922 first-hour untried list, read back from
/// `fixtures/first-hour/untried.txt` before a single line of it is parsed. The
/// list is the second of the pair: the gaps list holds the steps the walk did
/// and the server did not answer, and this one holds the steps the walk does not
/// do yet with the item that teaches them. Same shape, same bound and the same
/// reason for having no row id beside it.
pub const BOT_FIRST_HOUR_UNTRIED_BYTES: &str = "bot.first-hour-untried-bytes";
/// The bytes of one Q922 first-hour recording, read back from a run directory
/// before a single line of it is parsed. A recording is written by the bot on
/// one leg of the harness and read by the comparator on the other, so it is
/// outside input to the process that judges it, and the read is capped while it
/// runs rather than after the whole file is in memory. As with
/// [`BOT_FIRST_HOUR_GAPS_BYTES`], the step list is the row bound and no row id
/// is needed beside it.
pub const BOT_FIRST_HOUR_RECORD_BYTES: &str = "bot.first-hour-record-bytes";
/// The bytes of one Q893 scripted-local-teleport recording, read back from a run
/// directory before a single line of it is parsed. Same shape as
/// [`BOT_FIRST_HOUR_RECORD_BYTES`] and the same reason: the bot writes one leg's
/// recording on one server and the comparator reads the pair on the other, so it
/// is outside input to the process that judges it, and the cap runs inside the
/// read rather than after the whole file is in memory.
///
/// As with the first-hour ids there is no row count beside this one: a recording
/// holds exactly two legs, one per ask, in the order they were asked, and an
/// unknown, repeated or reordered leg is refused, so the leg list is the row
/// bound and a count above it could never be reached.
pub const BOT_LOCAL_TELEPORT_RECORD_BYTES: &str = "bot.local-teleport-record-bytes";
/// How far a leg whose door sent no `TeleportLocal` may have its own observed
/// figure move and still be a leg whose avatar stood still, in millimetres, beside
/// the `u64` form in `script_local_teleport.rs` so that a refusal can report the
/// bound and the figure that crossed it as the integers this helper takes, the way
/// `scenario.rs`'s `HOP_STILL_LIMIT_MS` and its `Duration` do. A rule and not a
/// capacity: the configured value is the bound and the observed value is the
/// distance the leg's **farthest** block travelled from the figure the leg started
/// from, and the maximum is over every block the region read inside the window
/// rather than over the first of either half of it. The difference is the review's
/// fourth finding and not a rounding: the post-answer window stays open for
/// `SETTLE_AFTER_ANSWER` after the object's line, a settling block can arrive at
/// 17 ms and a moved one at 108 ms inside the same window, and a guard reading the
/// first block of each half sees eleven millimetres of settling and returns
/// success over a metre of travel. A maximum is never below either first, so the
/// guard on it is at least as strong as the pair it replaces.
///
/// What makes the leg worth judging is `ScenePresence.LocalTeleport` at Pin10
/// (`ScenePresence.cs` 1909-2000), which returns at 1940 on a refusal before it
/// writes the pose and before the send gate at 1955, so a block the region read
/// inside such a leg's window is the one witness that does not come from the
/// packet under test. The pin has no counterpart: the block is the region's own
/// measure of the avatar and the rule is the driver's reading of it.
pub const BOT_LOCAL_TELEPORT_STILL: &str = "bot.local-teleport-still";
pub const PHYSICS_STEPS_PER_FRAME: &str = "physics.steps-per-frame";
pub const PHYSICS_VEHICLE_HALCYON_STEPS: &str = "physics.vehicle-halcyon-steps";
pub const PHYSICS_VEHICLE_SOLVER_PANELS: &str = "physics.vehicle-solver-panels";
pub const PHYSICS_SCENE_BODIES: &str = "physics.scene-bodies";
pub const PHYSICS_SCENE_CHARACTERS: &str = "physics.scene-characters";
pub const PHYSICS_SCENE_HEIGHTS: &str = "physics.scene-heights";
/// The region heightmap the hover's ground span is built over, which has to be
/// a finite `(N+1)`-square field before it can supply ground heights. A rule
/// rather than a capacity, in the family of [`PHYSICS_PRIM_FINITE`]: when the
/// walk's span refuses the retained field it reads flat ground instead of the
/// terrain, and this id is the readout that refusal leaves, so a hover that
/// stops aiming at the region says why. The pin refuses nothing here —
/// `TerrainHeightAt` bilinearly samples whatever `_terrainField` holds
/// (`JoltScene.cs` 197-209 at Pin9) and carries a non-finite sample into the
/// spring — so the divergence and the fallback it takes are recorded in the
/// id's own row.
pub const PHYSICS_HOVER_GROUND: &str = "physics.hover-ground";
pub const PHYSICS_REQUEST_QUEUE: &str = "physics.request-queue";
pub const PHYSICS_CAMERA_RAY_BACKLOG: &str = "physics.camera-ray-backlog";
/// Collidables one heartbeat's dispatch may hand the frame before the post is
/// dropped (Q842b1, P4.20d2a). The pin has no such leg: `DispatchContacts`
/// invokes `part.PhysicsCollision` synchronously on the heartbeat thread
/// (`JoltScene.cs` 3392 → `PhysicsActor.cs` 358-361 at Pin9
/// `41f18f983bb2bfc82e033fed410d361ba57d5aa4`), so the frame's own tick is the
/// only queue and it cannot grow. Ferroan's frame thread and physics worker
/// are separate threads (D6) and the frame must not wait on a leg it did not
/// ask a question on, so the deliveries cross a bounded post the frame drains
/// once per tick and never waits on.
///
/// The bound is one heartbeat's worth and the rate that sets it is measured and
/// not assumed. `ShouldDeliverToPart` opens the tracker's repeat window
/// (`CollisionFrameTracker.MinRepeatSeconds`, 0.13 s, `CollisionFrameTracker.cs`
/// 45) for an object contact only and returns a ground-only set every heartbeat,
/// so a prim that rests on terrain is delivered on every one of them: the
/// P4.20d1 row of `TASKS.md` records 300 resting wood boxes asking for 72,000
/// deliveries over 240 beats, which is one per box per beat and not the 210 the
/// 0.13 s window would give at the 11 Hz frame time. One heartbeat's worth is
/// therefore one delivery per resting contacting prim, 2,048 covers a region of
/// some 2,000 of them, and `region.linkset-prims` (10,000) does not fit: every
/// prim at that cap resting on terrain asks for 10,000, and a region that fills
/// the post drops the newest delivery it cannot hold and is counted here, which
/// is the rule [`PHYSICS_CONTACTS`] states for the ring behind it. A post that
/// is closed rather than full — the region's handle was dropped while the worker
/// ran a heartbeat the region had already posted — drops its deliveries in
/// silence and is not counted here: nobody is left to read them and no overflow
/// happened.
pub const PHYSICS_COLLISION_DELIVERIES: &str = "physics.collision-deliveries";
/// The distinct collider ids one collision event's list may name
/// (`physics.collider-list`, Q928): the input
/// `SceneObjectPart.CreateColliderArgs` (`SceneObjectPart.cs` 2903-2933 at
/// Pin10 `7dbaf74dd6`) walks to build the detect array. The pin caps no list —
/// `AddCollider` (`PhysicsActor.cs` 137-155 at Pin9
/// `41f18f983bb2bfc82e033fed410d361ba57d5aa4`) reaches a dictionary through
/// `GetValueRefOrAddDefault` and removes nothing itself, `Clear()` at
/// 160-162 being the type's only removal — so this is Ferroan's own bound, and
/// it is set at the contact ring's own ceiling, `MaxContactConstraints * 2` =
/// 32,768. That ceiling is compile-time (`REGION_MAX_CONTACT_CONSTRAINTS`
/// 16,384 at `native.rs` 537, the cap at 2823, and the production dispatch
/// passes that constant as its capacity at `thread.rs` 3628), so no
/// `[Jolt] ContactBufferMax` raises it and one frame's admitted reports cannot
/// pass it ([`PHYSICS_CONTACTS`]). What is **not** proved is that a delivered
/// set stops there: `hold_all` and `hold_asleep` (`collision.rs` 568-601) clone
/// a previous frame's contacts in, so the list is that carry-over unioned with
/// this frame's reports, and no reachable case past the ceiling was constructed.
/// `TerrainFrame::collision_events` refuses a
/// longer list before the array is reserved, on the same reasoning as
/// `post_link_message`'s text bound: the only cap the path has downstream,
/// `script.object-post-detect` at 64 records, refuses at the script thread,
/// after the frame has reserved the array, walked the list and built a record
/// per survivor twice — once for the struck part and once for its root. The
/// configured value is the cap and the observed value is the list's length.
pub const PHYSICS_COLLIDER_LIST: &str = "physics.collider-list";
pub const PHYSICS_MAX_BODIES: &str = "physics.max-bodies";
/// Entries one material-setter batch may carry: the scene's box slots.
pub const PHYSICS_MATERIAL_BATCH: &str = "physics.material-batch";
/// Entries one contact-subscription batch may carry (Q932): the scene's box
/// slots, the same cap as [`PHYSICS_MATERIAL_BATCH`] and not the same reason:
/// entries count parts and slots count bodies, so a welded linkset names more
/// of the first, which `physics.contact-batch`'s own entry records. The
/// configured value is the cap and the observed value is the batch's length.
pub const PHYSICS_CONTACT_BATCH: &str = "physics.contact-batch";
pub const PARCEL_REPLY: &str = "parcel.reply";
/// Bytes one text string of a `ParcelPropertiesUpdate` cap body may carry
/// before the update is refused (Q660).
pub const PARCEL_CAP_TEXT: &str = "parcel.cap-text";
pub const PARCEL_TEXT: &str = "parcel.text";
/// Bytes one `Variable` string of an inbound `ParcelPropertiesUpdate` may
/// carry before the update is refused (Q647).
pub const PARCEL_UPDATE_TEXT: &str = "parcel.update-text";
/// Bytes one text field of the `ParcelInfoReply` may carry before the cut
/// reports it (Q701b): 63 for the name, 255 for the description and 255 for
/// the sim name. The pin's own two-argument `StringToBytes` cut reports the
/// first two; the sim name's bound is Ferroan's cut where the pin writes the
/// whole text under a truncating length byte (TB354).
pub const PARCEL_INFO_TEXT: &str = "parcel.info-text";
/// God-mark resolutions in flight for one region: each carries the account and
/// group lookups `LandManagementModule.cs` 2417 and 2422 make, which only the
/// region can answer (Q706).
pub const PARCEL_GOD_MARKS: &str = "parcel.god-marks";
/// Bytes one text string of an outbound `ParcelMediaUpdate` may carry before
/// the cut reports it (Q661): 255 for the `MediaURL`, `MediaType` and
/// `MediaDesc`, the three fields `LLClientView.SendParcelMediaUpdate`
/// (13081-13097) fills through `Util.StringToBytes256`. The pin truncates at
/// the same 255 and reports nothing; Ferroan cuts at the same 255 and reports
/// it here, as `estate.floater-text` and `region.info-text` do.
pub const PARCEL_MEDIA_TEXT: &str = "parcel.media-text";
/// Bytes one script-supplied parcel URL may carry before the write refuses
/// (Q521): `osSetParcelMusicURL` and `osSetParcelMediaURL` hand their text to
/// `LandObject.SetMusicUrl`/`SetMediaUrl`, which store whatever the pin's
/// absolute-`Uri` check accepts, and a script string has no length of its own.
pub const PARCEL_SCRIPT_URL_BYTES: &str = "parcel.script-url-bytes";
/// The rule the divide's metre walk runs under (Q649): the packet's four
/// bounds inside the region, so the walk visits at most the region's square
/// metres. The refusal reports the four bounds measured and the count that
/// broke the rule.
pub const PARCEL_DIVIDE_WALK: &str = "parcel.divide-walk";
/// The rule the join's four-metre sample walk runs under (Q650): every sampled
/// point inside the region and on a parcel, so the walk visits at most the
/// region's cells. The refusal reports the four bounds measured and the one
/// sample that broke the rule.
pub const PARCEL_JOIN_WALK: &str = "parcel.join-walk";
pub const OAR_OWNER_LOOKUPS: &str = "oar.owner-lookups";
pub const OAR_PARCELS: &str = "oar.parcels";
pub const OAR_PARCEL_XML_BYTES: &str = "oar.parcel-xml-bytes";
pub const OAR_PARCEL_ACCESS: &str = "oar.parcel-access";
pub const OAR_PARCEL_BITMAP_BYTES: &str = "oar.parcel-bitmap-bytes";
pub const OAR_PARCEL_BITMAPS: &str = "oar.parcel-bitmaps";
/// `objects/` members one OAR load parses (Q219). Pin8 has no bound.
pub const OAR_OBJECTS: &str = "oar.objects";
/// Bytes in all the `objects/` members of one OAR load (Q219). Pin8 has no
/// bound.
pub const OAR_OBJECT_XML_BYTES: &str = "oar.object-xml-bytes";
/// Events one OAR object load may leave for the frame before the walk has to
/// wait for it (Q219b). The pin places every object it has read inside the
/// calling thread's one run, so it has no queue and no bound; this is
/// Ferroan's, and it is the back-pressure between the two threads.
pub const OAR_OBJECT_QUEUE: &str = "oar.objects-queue";
/// Events one frame applies from an OAR object load (Q219b). The pin's
/// `LoadObjects` loop is not bounded per frame.
pub const OAR_OBJECTS_PER_FRAME: &str = "oar.objects-per-frame";
/// Roots one frame deletes for an OAR load's clear (Q219b), standing in for
/// the pin's synchronous `DeleteAllSceneObjects`.
pub const OAR_OBJECTS_CLEAR_PER_FRAME: &str = "oar.objects-clear-per-frame";
/// OAR object loads one region may hold at once (Q219b). The pin's console
/// command is what serialises two of them, and this row's driver answers a
/// second one itself.
pub const OAR_OBJECTS_CONCURRENT: &str = "oar.objects-concurrent";
/// An OAR object load abandoned when its queue closed under it (Q219b), which
/// the region's reader reports when the frame is gone.
pub const OAR_OBJECTS_STOPPED: &str = "oar.objects-stopped";
/// Scenes one OAR object load may name (Q219b). The pin's clear is scoped
/// because each dearchive context carries its own `Scene`; the frame owns one.
pub const OAR_OBJECTS_SCENES: &str = "oar.objects-scenes";
pub const YENGINE_SOURCE_CHARS: &str = "yengine.source-chars";
pub const YENGINE_NAME_CHARS: &str = "yengine.name-chars";
pub const YENGINE_STRING_CHARS: &str = "yengine.string-chars";
pub const YENGINE_OBJECT_BYTES: &str = "yengine.object-bytes";
pub const YENGINE_HEADER_STRING: &str = "yengine.header-string";
pub const YENGINE_MIGRATE_BYTES: &str = "yengine.migrate-bytes";
pub const YENGINE_MIGRATE_ITEMS: &str = "yengine.migrate-items";
pub const YENGINE_MIGRATE_DEPTH: &str = "yengine.migrate-depth";
pub const YENGINE_MIGRATE_STRING: &str = "yengine.migrate-string";
pub const YENGINE_STATE_DOC_BYTES: &str = "yengine.state-doc-bytes";
pub const YENGINE_STATE_QUEUE: &str = "yengine.state-queue";
pub const YENGINE_STATE_DETECTS: &str = "yengine.state-detects";
pub const YENGINE_STATE_PARAMS: &str = "yengine.state-params";
pub const YENGINE_STATE_PLUGINS: &str = "yengine.state-plugins";
pub const YENGINE_STATE_VALUES: &str = "yengine.state-values";
pub const YENGINE_STATE_LIST_DEPTH: &str = "yengine.state-list-depth";
pub const YENGINE_VALUES_FILE_BYTES: &str = "yengine.values-file-bytes";
pub const REGEX_PATTERN_CHARS: &str = "regex.pattern-chars";
pub const REGEX_CLASS_DEPTH: &str = "regex.class-depth";
pub const FORMAT_CHARS: &str = "format.chars";
pub const FORMAT_PRECISION: &str = "format.precision";
pub const FORMAT_OUTPUT_CHARS: &str = "format.output-chars";
pub const REGEX_TREE_DEPTH: &str = "regex.tree-depth";
pub const REGEX_MATCH_TIMEOUT: &str = "regex.match-timeout";
pub const REGEX_SUBJECT_CHARS: &str = "regex.subject-chars";
pub const REGEX_REPLACEMENT_CHARS: &str = "regex.replacement-chars";
pub const REGEX_CAPTURE_CHARS: &str = "regex.capture-chars";
pub const REGEX_CAPTURE_RECORDS: &str = "regex.capture-records";
pub const REGEX_OUTPUT_CHARS: &str = "regex.output-chars";
/// One linkset pattern match's deadline (section 5 item 15, Q601). The pin's
/// `LinksetData.cs` 208, 257 and 280 build a `Regex` with no match timeout;
/// this is the bound Ferroan adds, under its own id rather than
/// [`REGEX_MATCH_TIMEOUT`], which D131's 250 ms gives to the `os` calls.
pub const LINKSET_PATTERN_MATCH_TIMEOUT: &str = "linkset.pattern-match-timeout";
/// The subject a linkset pattern match measures a key against (Q601). .NET caps
/// no subject and [`REGEX_SUBJECT_CHARS`] is the script engine's default, but a
/// key a stored column or a script can put in a linkset store is longer than
/// that, so the linkset bound carries a cap above the largest of the two and
/// this id reports a refusal neither path reaches. `add_or_update_key`
/// bounds no key length, so a key written past that cap is stored and then
/// refused here.
pub const LINKSET_SUBJECT_UNITS: &str = "linkset.subject-units";
pub const ESTATE_LIST_ROWS: &str = "estate.list-rows";
pub const ESTATE_TEXT_BYTES: &str = "estate.text-bytes";
/// Text fields of the estate floater's `estateupdateinfo` packet (260), cut
/// the way `region.info-text` cuts the `RegionInfo` packet's (Q715). The
/// (260) template gives every `ParamList` parameter a one-byte length
/// (`message_template.msg` 5761-5780), so the estate name and the abuse email
/// — the two parameters `LLClientView.SendDetailedEstateData` (6710, 6720)
/// fills from text — hold 254 bytes and the NUL. `Utils.StringToBytes`'
/// one-argument overload has no limit and would write a count the field cannot
/// hold, as TB298 records for `RegionInfo.SimName`; Ferroan cuts at the same
/// 255 and reports it here.
pub const ESTATE_FLOATER_TEXT: &str = "estate.floater-text";
/// The inbound body of a `POST /estate` (Q663). The pin's
/// `EstateRequestHandler.ProcessRequest` reads the stream whole
/// (`EstateRequestHandler.cs` 73-74 at Pin10 `7dbaf74dd6`) with no cap;
/// Ferroan bounds the read at the same 16,384 bytes the sibling form surface
/// `xmlrpc.body-bytes` uses and answers 413, which the pin has no equivalent
/// of. The parse's own field cap sits above any body the bound admits, so the
/// byte bound is the reachable one.
pub const ESTATE_BODY_BYTES: &str = "estate.body-bytes";
/// The estate ban list's cap (Q618): `Constants.EstateAccessLimits.EstateBans`
/// 500 at the pin, the count the worker's ban-add branch tests before it adds
/// (`EstateManagementModule.cs` 1074-1081) and `EstateSettings.AddBan`
/// re-tests inside the fold (`EstateSettings.cs` 435-441). Ferroan refuses the
/// add at the cap exactly where the pin does - the row is not stored and the
/// viewer gets the pin's `Estate Ban list is full` alert - and reports the hit
/// under this id, the observed value being the count the list would have
/// reached. The hard kind marks the refused add, as `region.npc-cap` marks a
/// refused create; the sibling manager cap stays under docs/found/Q617.md's
/// exemption, which docs/found/Q618.md records beside this id's row.
pub const ESTATE_MAX_BANS: &str = "estate.max-bans";
/// The estate allow list's cap (Q619): `Constants.EstateAccessLimits.AllowedAccess`
/// 500 at the pin, which is `Constants.MaxEstateAccessIds`, the count the
/// worker's allow-add branch tests before it adds (`EstateManagementModule.cs`
/// 960-970) and `EstateSettings.AddEstateUser` re-tests inside the branch the
/// cap test let through (`EstateSettings.cs` 324-331). Ferroan refuses the add
/// at the cap exactly where the pin does - the entry is not stored, the ban row
/// the add takes away at 987 is not taken, and the viewer gets the pin's
/// `Estate Allowed users list is full` alert - and reports the hit under this
/// id, the observed value being the count the list would have reached. The hard
/// kind marks the refused add, as `estate.max-bans` marks a refused ban; the
/// allow-remove branch has no cap and raises nothing.
pub const ESTATE_MAX_ACCESS: &str = "estate.max-access";
/// The estate allowed-groups list's cap (Q620): `Constants.EstateAccessLimits.AllowedGroups`
/// 63 at the pin - a literal in the enum, not `MaxEstateAccessIds`, and the same
/// number `LLClientView.SendEstateList` batches at - the count the worker's
/// group-add branch tests before it adds (`EstateManagementModule.cs` 1017-1024)
/// and `EstateSettings.AddEstateGroup` re-tests inside the branch the cap test
/// let through (`EstateSettings.cs` 343-350). Ferroan refuses the add at the cap
/// exactly where the pin does - the entry is not stored and the viewer gets the
/// pin's `Estate Allowed groups list is full` alert - and reports the hit under
/// this id, the observed value being the count the list would have reached. The
/// hard kind marks the refused add, as `estate.max-access` marks a refused allow
/// entry; the group-remove branch has no cap and raises nothing. What the refusal
/// does not take away is the group reply: 1043 and 1063 write `sendGroups`
/// unconditionally, so an add or remove that is not refused answers with the
/// code-2 list even with the no-reply bit (1024) set, where the allow and ban
/// branches gate the same write on it.
pub const ESTATE_MAX_GROUPS: &str = "estate.max-groups";
/// The estate Experience lists' cap (Q720): `Constants.EstateAccessLimits.
/// AllowedExperiences` 8 at the pin, the same figure `KeyExperiences` carries -
/// `Constants.cs` 105-106 - and the one constant all three of the estate's
/// Experience lists share, because the pin's `AddBlockedExperience` re-tests
/// the allowed limit against the blocked count (`EstateSettings.cs` 526-529)
/// and the worker tests `AllowedExperiences` against the blocked count too
/// (`EstateManagementModule.cs` 1518, 1534). Ferroan refuses an add at the cap
/// exactly where the pin does - the id is not stored, the viewer gets the
/// pin's full-list alert, and no `setexperience` reply queues, 1435-1436
/// sitting inside the not-full `else` - and reports the hit under this id, the
/// observed value being the count the list would have reached. One id and not
/// three: the three lists share the one figure, so a hit on any of them reads
/// the same row. The hard kind marks the refused add, as `estate.max-access`
/// marks a refused allow entry; the three remove branches (1440-1458,
/// 1493-1511, 1549-1567) have no cap and raise nothing. The alert the three add
/// branches share is deduplicated by the pin's `sentAllowedFull` (1323, tested
/// 1411, 1464, 1520), declared outside the branch loop and never reset inside
/// it, so the pin alerts once per worker run however many lists are full; the
/// frame's idle batch carries that flag across the requests of one burst and
/// gives it back at the flush, so a burst filling two lists raises one sentence
/// here as there, which `two_full_lists_across_one_burst_alert_once` pins, and
/// what is not the pin's is the run's length. The key branch's alert names the
/// *allowed* list - `Estate Allowed Experiences
/// list is full` at 1414 - which
/// docs/tranquillity-bugs/tb459-the-key-list-full-alert-names-the-allowed-list.md
/// records. The store read's bounds stay
/// `estate.list-rows`, which is also the reply's transitive bound: the pin's
/// `SendEstateExperiences` (6580-6582) batches nothing, so a list the store
/// loaded sends all of it in one packet.
pub const ESTATE_MAX_EXPERIENCES: &str = "estate.max-experiences";
/// Estate Experience requests one region has posted to the frame and not yet had
/// consumed (`estate.experience-inflight`, Q720). The pin's second estate delta
/// worker admits deltas to an unbounded `BlockingCollection`
/// (`EstateManagementModule.cs` 1279 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and works it on the thread pool
/// (1312, 1317 onward), so a request waits behind other viewers' edits for as
/// long as the backlog takes and nothing bounds the wait. Ferroan's frame has a
/// queue of its own for the same reason the pin's worker has one — the frame
/// loop runs on its own thread and not as an async task (D6) — and its request
/// channel is unbounded, so the circuit posts a delta, the channel accepts it
/// and the circuit is immediately free to accept another packet from the same
/// viewer. Sixteen, the figure `estate.fanout-jobs` gives the queue this same
/// delta's verdict joins: one request is one viewer packet, so sixteen
/// outstanding means sixteen the frame has not answered, or a frame thread that
/// is not draining. A full bound refuses the post — nothing reaches the channel,
/// so no further request is pending — and reports here, route `estate`, the
/// observed value the count the bound would have reached; the viewer still gets
/// its `Applied`, because the (260) message has no error reply in the pin and
/// the connection lives. The kind is hard because the request is dropped, as
/// `estate.fanout-jobs` is hard for its dropped jobs. The place is given back by
/// the frame's arm on every path out, the two dequeue-time discards included,
/// and by the call site when the frame refused the post and queued nothing.
pub const ESTATE_EXPERIENCE_INFLIGHT: &str = "estate.experience-inflight";
/// Replies one estate Experience batch owes and its idle flush has not answered
/// yet (`estate.experience-replies`, Q720). One entry is one `(agent, circuit)`
/// pair owed the flush's `setexperience`, so a circuit contributes **one** and
/// not one per request: the pin's `sendExperienceLists` is keyed by the client
/// object (`EstateManagementModule.cs` 1319 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and every branch overwrites the
/// entry it finds (1436, 1457, 1489, 1510, 1545, 1566), which is what the
/// frame's `queue_reply` reproduces, the circuit being the session id beside the
/// generation the admission minted. A replayed admission that kept the session
/// id is therefore a second client here, as the new client object at 1271-1277
/// is there, and one agent holds a second entry only by replacing its circuit
/// inside one burst. The pin bounds the dictionary with nothing,
/// and neither did the batch before this id: it is cleared only at the flush,
/// the flush runs at the first frame tick past its 500 ms deadline, and every
/// admitted request pushes that deadline out (1328-1329), so a region whose
/// frame stops answering - or a burst arriving from enough distinct
/// connections - holds entries for the life of the region. Four thousand
/// ninety-six, the count `region.experience-permission-cache` keeps for the
/// region's distinct agents and the figure `estate.list-rows` gives one stored
/// id list: a region's agents are a hundred by default (`RegionInfo.cs` 698,
/// `AgentCapacity = config.GetInt("MaxAgents", 100)`), so no region reaches
/// this and a hit on it reads as a frame that is not answering. The entry past
/// the bound is refused and reported here, route `estate`, the observed value
/// the count the list would have reached; the clients already listed are still
/// answered at the flush, so the refusal costs the newest viewer its reply and
/// not the run's.
/// The kind is hard because the reply is refused, as `estate.max-experiences` is
/// hard for a refused add, and it counts **entries** and not requests: a client
/// already listed overwrites its own invoice and raises nothing.
pub const ESTATE_EXPERIENCE_REPLIES: &str = "estate.experience-replies";
/// Estate fan-out jobs the frame has admitted and the region's estate fan-out
/// worker has not taken yet (`estate.fanout-jobs`, Q719). A delta carrying bit
/// 1 or 2 (`doOtherEstates`, `EstateManagementModule.cs` 920) asks the pin's
/// worker to apply the same change to every other estate the owner holds — an
/// inline walk of `GetEstatesByOwner` and `LoadEstateSettings` (936–956) over
/// the store's rows, with no queue of its own and no bound on it. Ferroan runs
/// the walk on a worker of its own, because the store's round trips would stall
/// the frame loop — the split `region.environment-stores` records — and bounds
/// the queue at 16, the depth `region.info-writes` gives the sibling estate
/// writes: a full queue drops the fan-out job and reports here, and the delta's
/// own estate is committed and answered either way.
pub const ESTATE_FANOUT_JOBS: &str = "estate.fanout-jobs";
/// The estate write queue's depth (Q723): how many whole `StoredEstate` rows
/// the frame thread may have admitted into the region's estate writer and not
/// yet had stored. The pin has no queue and no bound - `StoreEstateSettings`
/// runs synchronously on whichever thread calls it, from three of its call
/// sites: the two flag handlers (`EstateManagementModule.cs` 2268, 2300) and
/// the access delta worker's flush (871). So the number is Ferroan's own, and
/// it exists because the frame loop cannot make a database round trip (D39).
/// Eight, against the sixteen `region.info-writes` gives the `RegionSettings`
/// row and the four `region.settings-saves` gives a script's save: an estate
/// write is a viewer or manager action on one row, and the flush stores once
/// after all four of its branches - manager, allow, group and ban - have run,
/// so a full queue means the frame thread is not answering, and the write is
/// refused with a readout rather than queued behind a viewer's packet. The
/// refused write leaves the live model carrying the change and the store
/// without it, which is the divergence this id exists to make visible;
/// nothing retries it.
pub const ESTATE_WRITE_QUEUE: &str = "estate.write-queue";
/// The one wait a region stop gives the estate writer (Q723): the bound on
/// `stage_shutdown`'s drain of the estate write queue before it aborts the
/// task. Five seconds, the same figure `region.stop-bound` gives the runtime
/// stop's waits and for the same reason - `Scene.Close()` (`Scene.cs`
/// 1559-1636 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) bounds
/// nothing - but a different path and a different wait, so a different id:
/// that entry's own sentence is that the process shutdown passes no bound, and
/// this one is the estate writer's share of the shutdown, which the queue
/// makes waitable. A crossing drops the remaining rows with a readout and
/// aborts the task, because a stop that waited forever on a store that will
/// not answer is a region that will not stop.
pub const ESTATE_STOP_BOUND: &str = "estate.stop-bound";
/// Jobs the estate connector's send queue holds (`estate.post-queue`, Q725).
/// One job is one admitted send — a covenant change, an estate-list change, an
/// estate message or a teleport home — whose targeting and posts the connector's
/// one long-lived worker runs. The pin bounds nothing here: `SendUpdateCovenant`
/// spawns per call through `Util.FireAndForget` (`EstateConnector.cs` 93-104 at
/// Pin10 `7dbaf74dd6`) and the other four post on the caller's thread
/// (144-189), so a slow estate grows the pin's thread count and no queue.
/// A full queue refuses the post: the diag readout, a warning and the
/// structured error the trigger's caller hears, and nothing is sent.
pub const ESTATE_POST_QUEUE: &str = "estate.post-queue";
/// The reply one estate-connector POST may read (`estate.post-reply-bytes`,
/// Q725). The pin's `MakeRequest` reads the whole answer under a 250 MB
/// `MaxResponseContentBufferSize` (`WebUtil.cs` 298 at Pin10
/// `7dbaf74dd6`) with no length check of its own; the estate receiver answers
/// the pin's `BoolResult` XML, about a hundred bytes, so Ferroan bounds the
/// read at 65,536 and refuses past it. The observable answer is the pin's
/// either way — an oversized read throws inside the pin's `ReadToEnd` and lands
/// in `Call`'s catch (`EstateConnector.cs` 216-219), which logs at Debug and
/// leaves the method's false at 221, and so does the refusal here — the bound
/// changes the readout and the memory, not the verdict.
pub const ESTATE_POST_REPLY_BYTES: &str = "estate.post-reply-bytes";
/// The longest viewer restart countdown the ladder is built for
/// (`estate.restart-countdown`, Q726). `RestartModule.ScheduleRestart`
/// (`RestartModule.cs` 143-153 at Pin10 `7dbaf74dd6`) walks the seconds down to
/// zero by 120, 30 and 15, so an `int` countdown near `i32::MAX` builds a ladder
/// of some eighteen million rungs and the `RegionRestartSeconds` notice each rung
/// posts to every root client. A week is the longest countdown a region restart is
/// for; past it the command is refused with this readout and nothing is
/// scheduled. The pin bounds nothing here - it builds the ladder the caller's
/// `int` asks for - so the number is Ferroan's own, and the hard kind marks the
/// refused command as `estate.post-queue` marks a refused post.
pub const ESTATE_RESTART_COUNTDOWN: &str = "estate.restart-countdown";
/// The commands the estate restart worker's queue holds (`estate.restart-commands`,
/// Q726). One command is one `ScheduleRestart`, `DelayRestart` or abort the
/// viewer's `restart` packet or the remote-admin cancel sends into the region's
/// countdown. The pin has no queue - the `RestartModule` methods run on the
/// caller's own thread (`RestartModule.cs` 119-298 at Pin10 `7dbaf74dd6`) - so the
/// depth is Ferroan's own, the same sixteen `estate.post-queue` gives the estate
/// connector's sends and for the same reason: one long-lived worker task drains it
/// and a full queue refuses the command with this readout and a warning, the
/// countdown standing as it was.
pub const ESTATE_RESTART_COMMANDS: &str = "estate.restart-commands";
pub const IM_MESSAGE_BYTES: &str = "im.message-bytes";
pub const IM_NAME_BYTES: &str = "im.name-bytes";
pub const IM_BUCKET_BYTES: &str = "im.bucket-bytes";
pub const IM_BUCKET_TEXT: &str = "im.bucket-text";
pub const IM_FIELD_BYTES: &str = "im.field-bytes";
pub const IM_GRID_ATTEMPTS: &str = "im.grid-attempts";
/// Bytes in one inbound `grid_instant_message` XML-RPC body
/// (`im.grid-inbound-body`, Q868). One mebibyte. The pin bounds nothing here:
/// `BaseHttpServer.HandleXmlRpcRequests` deserialises whatever the caller sent
/// and `MessageTransferModule.processXMLRPCGridInstantMessage` 213-434 reads it
/// with no size test of its own, so the only bounds the fields ever meet are
/// `im.message-bytes`, `im.name-bytes`, `im.bucket-bytes` and `im.field-bytes`,
/// and those run after the whole body is already in memory. The cap sits above
/// the largest body those four can let through, counted as the wire carries it:
/// the message and the sender name are plain text and so cost up to six bytes
/// per escaped character, the bucket is base64 at four thirds, and the thirteen
/// remaining scalars answer `im.field-bytes`. A body past the cap is refused
/// before it is parsed, and answered 413 with no body.
pub const IM_GRID_INBOUND_BODY: &str = "im.grid-inbound-body";
/// Grid instant messages one inbound `grid_instant_message` handler holds at the
/// frame at once, one slot each (`im.grid-inflight`, Q868). The pin has no
/// equivalent: `MessageTransferModule.processXMLRPCGridInstantMessage` 402-411
/// raises `EventManager.OnIncomingInstantMessage` on the scene's own thread and
/// the event manager holds one subscription list with no queue, so the work is
/// done where the caller stands. Ferroan's HTTP task raises the event instead and
/// posts the delivery to the frame's request channel, which is unbounded
/// (`TerrainFrame::request`), so a per-body byte limit leaves the number of
/// outstanding frame round trips unrestricted and a caller faster
/// than the frame grows that channel without bound. 256 is the depth
/// `SCENE_INBOUND` gives the frame's own bounded inbound channel and for the same
/// reason: a frame that runs at its own tick clears this in well under a second.
/// A slot is held by a `FramePermit`, and one request holds one rather than one
/// per round trip: the presence read takes it and `Request::PresenceRows` carries
/// it into the frame, which answers with the rows and the slot together, and the
/// post that follows carries the same slot to the frame, which drops it where it
/// applies the packet. So no slot outlives its work — a stopped channel, a request
/// `TerrainFrame::stop` dropped without an answer and a caller that stopped
/// waiting after the frame had queued the question all drop it with the request or
/// with the answer that holds it. A request the bound turns away before its read is
/// answered `FALSE`, and so is a message a subscription took and did not get into
/// the frame, the frame having stopped or the post having been refused. That second
/// answer is Ferroan's and not the pin's: `EventManager.cs` 2136-2140 catches what
/// a subscription does and continues and `MessageTransferModule.cs` 409's
/// `successful` comes from the presence search, so the pin answers `"TRUE"` for a
/// delivery that never happened, where Ferroan answers `"FALSE"` because the reply
/// is the sending region's only signal that the text arrived.
pub const IM_GRID_INFLIGHT: &str = "im.grid-inflight";
/// Inventory offers one grid instant message handler has admitted and its
/// inventory worker has not answered yet, one job each (`im.grid-offer-jobs`,
/// Q907). `InventoryTransferModule.OnGridInstantMessage` 429-471 and 472-506 run
/// the recipient's copy read, the bulk update and the delivery to completion on
/// the caller's own thread — `scene.InventoryService.GetFolder` at 445 or 483 and
/// `GetItem` at 457 or 491 are HTTP calls into the inventory service — so the pin
/// has no queue and bounds nothing, and a slow service holds the sending region's
/// request for as long as the read takes. Ferroan does no I/O on the frame thread
/// (D39) and the dispatch point runs on the HTTP task, which may not block, so the
/// read belongs to a region-side worker and the queue in front of it is this
/// bound. Sixteen is the depth `region.response-jobs`, `region.inventory-op-jobs`
/// and `region.notecard-fetch-jobs` give the other inventory workers and for the
/// same reason. One job is one offer and not one read: a folder offer's walk of
/// the folder's contents is one job, bounded by the same `iar.walk-folders` and
/// `iar.walk-items` ceilings the IAR push of the same walk (`LLClientView.cs`
/// 2726-2776) reports, because it is the same walk. The worker is one long-lived
/// task and takes jobs in order, so two offers to one recipient keep the order
/// the grid sent them in. A full queue refuses the offer before any service call:
/// the message is answered `FALSE` with a warning naming the dialog and the
/// sending region is told to look the recipient up again, which is the answer
/// `im.grid-inflight` gives a request its own bound turned away. The pin has no
/// queue-full condition to answer that with, and 425-429's catch gives a request
/// it could not finish the same `FALSE`.
pub const IM_GRID_OFFER_JOBS: &str = "im.grid-offer-jobs";
/// Grid instant messages one region's outbound send route holds at once
/// (`im.grid-send-queue`, Q944). Ferroan's bound; the pin bounds nothing here.
/// `MessageTransferModule.SendGridInstantMessageViaXMLRPC` 455-463 hands every
/// message to `IMXMLRPCSendWorkers`, the `ObjectJobEngine` built at 87 with a
/// 1000 ms hold time and a concurrency of 3, and that engine's
/// `BlockingCollection<object>` has no capacity, so a region that cannot reach
/// the grid grows the collection for as long as it runs. The three workers are
/// the pin's own figure and are kept — one long-lived task drains this queue
/// holding at most three sends, so three are in flight at a time and no more.
/// The depth is Ferroan's
/// and sits with the two other bounded routes in this crate, the
/// instant-message door's 64 (`script.instant-message-queue`) and the estate
/// connector's 16 (`estate.post-queue`). A full queue refuses the send with this
/// readout and a warning: the message is not sent, and the route's undeliverable
/// hook is not raised either, because a queue that is full is this region's own
/// load and not the grid's verdict on the recipient. The door's offline arm is
/// reached from that hook and not from a hand beside the send — with a route
/// installed a seat miss goes to the route alone — so a refused message is
/// dropped and no store hears it, and the region goes on either way.
pub const IM_GRID_SEND_QUEUE: &str = "im.grid-send-queue";
/// Agents one region remembers a successful send region for
/// (`im.grid-send-remembers`, Q944). Ferroan's bound; the pin's map is
/// unbounded. `MessageTransferModule` keeps `m_UserRegionMap`, declared at 53,
/// read under its lock at 495-500 and written at 567-575 on every success, with
/// no eviction and no cap, so a region that serves messages to a million
/// avatars holds a million entries for as long as it runs. One entry is one
/// recipient and two uuids. 1024 is above a region's own resident count and
/// below what a busy cross-grid region reaches in a day; past it the send still
/// happens and only the *remembering* stops, with this readout, so the next
/// message to that recipient pays a fresh presence lookup. The pin's own loop is
/// why a miss costs little: 489-602 looks the agent up, sends, and retries once
/// with the fresh region on failure, so an unremembered agent takes the path it
/// takes anyway.
pub const IM_GRID_SEND_REMEMBERS: &str = "im.grid-send-remembers";
/// `fromAgentName` in an `ImprovedInstantMessage` the region writes to a
/// viewer (`im.viewer-name-bytes`).
pub const IM_VIEWER_NAME_BYTES: &str = "im.viewer-name-bytes";
/// `message` in an `ImprovedInstantMessage` the region writes to a viewer
/// (`im.viewer-message-bytes`).
pub const IM_VIEWER_MESSAGE_BYTES: &str = "im.viewer-message-bytes";
/// Private-message packets one recipient may have under way in a region
/// (`im.viewer-under-way`, Q943). `InstantMessageModule.OnInstantMessage`
/// (`InstantMessageModule.cs` 141-190 at Pin10 `7dbaf74dd6`) hands every admitted
/// dialog to `MessageTransferModule.SendInstantMessage` on the caller's own
/// thread and bounds nothing (`MessageTransferModule.cs` 140-184 at the same pin),
/// so on the pin one sender's flood is only what `LLUDPServer`'s own read loop
/// lets through. A Ferroan region queues a post on one worker per region and the
/// frame's request channel refuses nothing while its loop lives, so this is the
/// only count between that flood and the requests it names: the slot is keyed on
/// `MessageBlock.ToAgentID`, the recipient, and not on the sender, so what it
/// counts is how much one recipient's feed can be given, and a flood aimed at one
/// recipient spends that recipient's window and no other's. Eight is the count
/// `region.group-chat-posts` gives a group chat session's lines in flight. A ninth
/// is refused with this readout, the packet is dropped and no task starts, and the
/// sender is owed no answer for it. The `BusyAutoResponse` the pin writes for a
/// message it could not deliver belongs to `deliver`'s answer for a recipient who
/// is not here, and not to a refusal.
pub const IM_VIEWER_UNDER_WAY: &str = "im.viewer-under-way";
/// Recipients a region holds a private-message place budget for at once
/// (`im.viewers-tracked`, Q943 — the id keeps the word viewers and is not renamed,
/// and the key below is the recipient). The key of that budget is
/// `MessageBlock.ToAgentID`, an id from outside, so a region that kept one entry
/// per id it had ever seen would hold an unbounded map for the lifetime of the
/// process, and the per-recipient bound above bounds the depth of each entry and
/// not the count of them. A recipient past the bound is refused the way a
/// recipient past `im.viewer-under-way` is refused: `accept` returns `None`, the
/// packet is dropped and none is queued, while the post is still answered
/// `Applied`. The map empties itself as recipients' last packets land, so the
/// bound is on concurrency and not on how many recipients a region has served.
pub const IM_VIEWERS_TRACKED: &str = "im.viewers-tracked";
/// Accepted private-message deliveries one region may hold before a post is
/// refused (`im.delivery-queue`, Q943). At the pin the handler is raised on the
/// sending client's own packet worker — `LLClientView.cs` 555 builds
/// `AsyncInUDP-{m_agentId}` and 8546 marks `ImprovedInstantMessage` async, so
/// 786 queues it — that worker runs one action at a time (`JobEngine.cs` 71,
/// 225, 246) and its queue is bounded at 5000 per client (`JobEngine.cs` 66,
/// 187), dropping the job past that behind one log line (205-215). Ferroan's
/// region has one worker for every circuit and not one per client, so this queue
/// carries the whole region's deliveries and is bounded far below the pin's
/// per-client 5000. A post past the bound is refused with this readout, the
/// packet is dropped, and the post is still answered `Applied`, for the reason
/// `im.viewer-under-way` gives. The pin drops past its own bound too, and the
/// two bounds are reached in order: a packet with no place for its recipient is
/// refused before it can reach this queue.
pub const IM_DELIVERY_QUEUE: &str = "im.delivery-queue";

/// Floats one body-create descriptor carries that must be usable.
pub const PHYSICS_BODY_FINITE: &str = "physics.body-finite";
/// A prim physics input the pin's non-finite guard refuses: a value that is
/// not a finite number, or a size or half extent that is not strictly
/// positive, refused before it is stored or cooked.
pub const PHYSICS_PRIM_FINITE: &str = "physics.prim-finite";
/// Maximum retained hits in a scene ray response.
pub const PHYSICS_SCENE_RAY_HITS: &str = "physics.scene-ray-hits";
/// Maximum hits one sensor sweep cast or collide collector retains.
pub const PHYSICS_SENSOR_SWEEP_HITS: &str = "physics.sensor-sweep-hits";
/// Maximum sensor pairs one update's sweep mark set retains.
pub const PHYSICS_SENSOR_SWEEP_PAIRS: &str = "physics.sensor-sweep-pairs";
/// Unique bodies in one `jolt sensortest` overlap query window.
pub const PHYSICS_SENSOR_QUERY_HITS: &str = "physics.sensor-query-hits";
/// Avatars one `jolt avatarstatus` report may hold.
pub const PHYSICS_AVATAR_STATUS_AVATARS: &str = "physics.avatar-status-avatars";
/// Contacts one character's update may note for `FinishCharacterContacts`.
pub const PHYSICS_AVATAR_CONTACTS: &str = "physics.avatar-contacts";
/// Contact reports one character may queue in one step.
pub const PHYSICS_AVATAR_CONTACT_REPORTS: &str = "physics.avatar-contact-reports";
/// Hits the avatar strike pass keeps from its two casts.
pub const PHYSICS_AVATAR_STRIKE_CAST_HITS: &str = "physics.avatar-strike-cast-hits";
/// Prims one `jolt vehiclestatus` report may hold.
pub const PHYSICS_VEHICLE_STATUS_PRIMS: &str = "physics.vehicle-status-prims";
/// Avatars one `jolt sitstatus` report may hold, in either table it reads.
pub const PHYSICS_SIT_STATUS_AVATARS: &str = "physics.sit-status-avatars";
pub const EMAIL_ADDRESS_CHARS: &str = "email.address-chars";
pub const EMAIL_MESSAGE_CHARS: &str = "email.message-chars";
pub const EMAIL_QUEUE: &str = "email.queue";
pub const EMAIL_THROTTLE_KEYS: &str = "email.throttle-keys";
pub const EMAIL_MAILBOXES: &str = "email.mailboxes";
/// The local-prim set one part-facts answer carries (Q370): the region's whole
/// prim population, which the pin's `IsLocal` walks per lookup and bounds
/// nothing (`EmailModule.cs` 316-327 at Pin10). Ferroan copies it across the
/// frame's request channel for the email family's lane bodies, so it carries
/// the region's own object bound as its cap and reports a hard refusal past it;
/// a region that admits no more parts than the cap answers the pin's own
/// membership for every prim it holds.
pub const EMAIL_LOCAL_PRIMS: &str = "email.local-prims";
/// Outbound mails the region's egress queue holds at once (Q370b). The pin
/// hands every message to MailKit on the thread that called `SendEmail`
/// (`EmailModule.cs` 491-506 at Pin10 `7dbaf74dd6`) and bounds nothing, so a
/// server that accepts the connection and then stalls holds a script; Ferroan
/// queues the message for one transport task and reports the refusal when the
/// queue is full, which drops the mail and logs it.
pub const EMAIL_EGRESS_QUEUE: &str = "email.egress-queue";
/// Bytes of outbound message text the egress queue holds at once (Q370b). The
/// depth bound alone does not bound the memory: one message may carry
/// `email.message-chars`' whole ceiling, so the queue carries a second bound on
/// what it buffers and reports the refusal under this id.
pub const EMAIL_EGRESS_BYTES: &str = "email.egress-bytes";
/// Seconds one outbound connect may take (Q370b). The pin gives `SmtpClient`
/// no deadline of its own, so a name that does not answer holds the script
/// thread; Ferroan bounds the connect and reports the refusal under this id,
/// the readout's observed value being the elapsed milliseconds.
pub const EMAIL_CONNECT_SECONDS: &str = "email.connect-seconds";
/// Seconds one outbound mail's whole dialogue may take (Q370b), connect
/// included. The pin bounds no dialogue, so a server that answers `220` and
/// then stalls holds the script thread for as long as its socket does;
/// Ferroan bounds the dialogue and reports the refusal under this id, the
/// readout's observed value being the elapsed milliseconds.
pub const EMAIL_SEND_SECONDS: &str = "email.send-seconds";
/// Bytes one inbound SMTP reply line may occupy (Q370b), the reply code, the
/// separator and the text together. Every line the mail host writes is outside
/// input and the pin reads them through MailKit with no line cap of its own
/// (`Source/OpenSim.Region.CoreModules/Scripting/EMailModules/EmailModule.cs`
/// 491-506 at Pin10 `7dbaf74dd6`), so Ferroan caps the read and reports the
/// refusal under this id, the readout's observed value being the bytes read
/// without a terminator.
pub const EMAIL_REPLY_LINE_BYTES: &str = "email.reply-line-bytes";
/// Bytes one whole inbound SMTP reply may occupy, its lines together (Q370b).
/// `email.reply-line-bytes` caps one line and says nothing about how many lines
/// a reply holds: a host answering `250-a` forever never ends the reply, so the
/// continuation lines Ferroan keeps would grow until the dialogue bound ran
/// out. The reply carries a bound of its own and reports the refusal under this
/// id, the readout's observed value being the bytes of every line read so far.
pub const EMAIL_REPLY_BYTES: &str = "email.reply-bytes";
/// Challenges one `AUTH LOGIN` dialogue answers (Q370b). The LOGIN mechanism
/// answers the host's first `334` with the configured login and its second with
/// the password and is then authenticated, so a third challenge is past what it
/// has to say. MailKit's own driver keeps asking the mechanism while the reply
/// stays `334` and puts an empty line on the wire for each answer past the two,
/// never a credential again; Ferroan refuses at the third instead and reports
/// the refusal under this id, the readout's observed value being the count of
/// challenges the host sent.
pub const EMAIL_LOGIN_CHALLENGES: &str = "email.login-challenges";
pub const SCRIPT_HTTP_URL_BYTES: &str = "script-http.url-bytes";
pub const SCRIPT_HTTP_REQUEST_BYTES: &str = "script-http.request-bytes";
pub const SCRIPT_HTTP_HEADER_COUNT: &str = "script-http.header-count";
pub const SCRIPT_HTTP_VALUE_BYTES: &str = "script-http.value-bytes";
pub const SCRIPT_HTTP_PARAMETERS: &str = "script-http.parameters";
pub const SCRIPT_HTTP_PENDING: &str = "script-http.pending";
pub const SCRIPT_HTTP_THROTTLE_KEYS: &str = "script-http.throttle-keys";
pub const SCRIPT_HTTP_FILTER_ENTRIES: &str = "script-http.filter-entries";
pub const SCRIPT_HTTP_HOST_BYTES: &str = "script-http.host-bytes";
/// How many bytes either `[Startup]` proxy key may carry (Q843). The pin hands
/// both texts to `WebProxy` whole (`HttpRequestModule.cs` 101, 106) and lets its
/// parser refuse what it cannot read, so the only bound the pin has is the one
/// its parser puts. Ferroan refuses a value past this at the region's start and
/// reports here, because the alternative readings are worse than the refusal:
/// carrying the text would put an unbounded operator string on every request, and
/// dropping the route would send script traffic past the proxy the operator
/// configured and straight at the internet. The refusal is the install's own
/// failure, which `startup.rs` answers with a warning and a region that starts
/// without the two doors.
pub const SCRIPT_HTTP_PROXY_BYTES: &str = "script-http.proxy-bytes";
/// How many entries the `[Startup] HttpProxyExceptions` key may carry (Q843).
/// The pin splits it on `;` and keeps every element (`HttpRequestModule.cs`
/// 108-112), then compiles each one as a .NET regex in the `WebProxy`
/// constructor, so an operator's list is bounded by neither a count nor a size
/// and a long list is a long compile at every region start. Ferroan refuses past
/// this many entries under the same install failure as
/// [`SCRIPT_HTTP_PROXY_BYTES`](Self::SCRIPT_HTTP_PROXY_BYTES), and reports here.
pub const SCRIPT_HTTP_PROXY_EXCEPTIONS: &str = "script-http.proxy-exceptions";
pub const LSL_HTTP_URLS: &str = "lsl-http.urls";
pub const LSL_HTTP_REQUESTS: &str = "lsl-http.requests";
pub const LSL_HTTP_HEADER_COUNT: &str = "lsl-http.header-count";
pub const LSL_HTTP_VALUE_BYTES: &str = "lsl-http.value-bytes";
pub const LSL_HTTP_BODY_BYTES: &str = "lsl-http.body-bytes";
pub const LSL_HTTP_HOST_BYTES: &str = "lsl-http.host-bytes";
pub const LSL_HTTP_URL_BYTES: &str = "lsl-http.url-bytes";
pub const LSL_HTTP_QUERY_BYTES: &str = "lsl-http.query-bytes";
pub const XMLRPC_BODY_BYTES: &str = "xmlrpc.body-bytes";
pub const XMLRPC_VALUE_BYTES: &str = "xmlrpc.value-bytes";
pub const XMLRPC_CHANNELS: &str = "xmlrpc.channels";
pub const XMLRPC_PENDING: &str = "xmlrpc.pending";
pub const XMLRPC_OUTBOUND: &str = "xmlrpc.outbound";
pub const SCRIPT_CHUNK_BYTES: &str = "script.chunk-bytes";
pub const SCRIPT_STAT_DIGITS: &str = "script.stat-digits";
pub const SCRIPT_THREAD_MAILBOX: &str = "script.thread-mailbox";
pub const SCRIPT_COMMAND_QUEUE: &str = "script.command-queue";
/// The script ends waiting for the frame's drain (`script.exit-pending`,
/// Q841): the groups that left the scene and the script items that left a
/// prim's contents, recorded by the store and drained by the frame loop in the
/// iteration they arrived in. The frame never waits for the script thread, and
/// nothing is retained across the frames a post is refused: a batch past the
/// figure, and any post the command queue refuses with a backlog, goes as one
/// retirement debt — a single atomic flag on the shared runtime rather than one
/// row per end and not one slot of the command queue (Q841's sixth review) —
/// which the worker reads and clears at the top of every pass of its own and
/// before it takes a command, and whose ends the thread recovers from the
/// shared runtime's record of admitted items and not from a second copy. It is
/// therefore a **soft** readout and not a bound: no end is lost for crossing
/// the figure, `observe` reports the recorded length
/// against it as a high water under `action="high-water"`, and what stops the
/// list growing without end is the store's own contents,
/// since an end is recorded only for a row that has left. A hit is not proof
/// that the thread is wedged either. `send_reserved` is a `try_send` on a
/// 64-slot channel (`crates/ferroan-scripting/src/thread.rs`), so any 64
/// commands pending refuse the next post, and a thread that is healthy and
/// takes them a frame later still reports the figure. A length past it says
/// the departure is bigger than one itemised post, and not that ends pile up
/// behind a refused one: the list is emptied every frame however long the
/// thread refuses, and `script.command-queue` is the readout that says a
/// queue is wedged. The pin bounds nothing here —
/// `m_PendingUnloads` is unbounded and `PostUnloadRequest` never drops — and
/// `docs/limits/script.exit-pending.md` carries the row.
pub const SCRIPT_EXIT_PENDING: &str = "script.exit-pending";
/// The let-go record the script thread's retirement sweep reads
/// (`script.let-go-queue`, Q841): `SharedRuntime::retired` in
/// `crates/ferroan-scripting/src/runtime.rs`, the pin's
/// `PhloxEngine.m_LetGo` (`PhloxEngine.cs` 874-906 at Pin10
/// `7dbaf74dd6`), one entry per item the region has let go and whose unload has
/// not run, holding that item's count of outstanding ends and of those the
/// count whose itemised batch the command queue refused. The pin's own value is
/// an `int` raised by `LetGo` (881) and lowered by `LetGoUnloaded` (892-893)
/// with no figure on it, and this is the same record with the same two
/// operations, so the figure here is a **soft** readout and not a bound: no end
/// is dropped for crossing it, `observe` reports the largest per-item count
/// after each raise under `action="high-water"`, and what keeps the map from
/// growing without end is the pass over the debt (Q841's sixth review). A
/// refusal raises one atomic flag beside the record rather than a command on the
/// channel, so no producer that keeps posting can take the slot the sweep needs;
/// the worker reads and clears that flag at the top of every pass and before it
/// takes a command, and every pass takes off exactly the owed number it read for
/// every item whose load is not still posted. The map's standing length is
/// therefore bounded by posted loads plus held sessions — the thread holds no
/// more sessions than `script.region-held` reports and has no more loads
/// outstanding for than `script.command-queue` and `script.thread-mailbox`
/// report — and an entry with neither behind it stands only until the next pass,
/// which a full queue still guarantees. The admission bound is the other half
/// and bounds something else: `let_go` keeps an id only where an admission
/// record or a posted load stands, so the map never holds an item the region
/// never admitted. The
/// per-item count is bounded by the carrier guarantee rather than by a figure:
/// the frame's drain records every end it takes and then answers it exactly
/// once, as one `ScriptThread::end_scripts` batch or as the number the pass over
/// the owed debt takes off, so an entry stands exactly while an end
/// of that item is outstanding and the count is the number of those ends. A
/// wedge therefore holds the count up for as long as the region keeps recording
/// ends of one item, which is the store's own contents and not a size the
/// script thread allocates; `script.command-queue` is the readout that says a
/// queue is wedged. The counter is a `u32` raised with `saturating_add`, so no
/// path panics on it. `docs/limits/script.let-go-queue.md` carries the row.
pub const SCRIPT_LET_GO_QUEUE: &str = "script.let-go-queue";
pub const SCRIPT_SLEEP_HEAP: &str = "script.sleep-heap";
pub const SCRIPT_RUN_QUEUE: &str = "script.run-queue";
pub const SCRIPT_REZZED: &str = "script.rezzed";
pub const SCRIPT_REGION_HELD: &str = "script.region-held";
pub const SCRIPT_LANE_EVENTS: &str = "script.lane-events";
pub const SCRIPT_LANE_ANSWER_BYTES: &str = "script.lane-answer-bytes";
pub const SCRIPT_LANE_EVENT_BYTES: &str = "script.lane-event-bytes";
pub const SCRIPT_LANE_JOIN: &str = "script.lane-join";
/// The region stop's bound on the script save (`script.save-bound`, Q802): the
/// stop waits this long for the script thread's command loop to answer the
/// save, the pin's master-scheduler stop waiting its 5 s join
/// (`PhloxMasterScheduler.cs:93`). A script still inside an execute call holds
/// that loop, and a wait past the bound is this readout **and a give-up**: the
/// hook returns, so the region's teardown and the frame worker's exit are held
/// on no script that may never come back to its command loop, and the command
/// stays queued with the store as its writer, so the loop still writes every
/// held session's state when the drive in flight returns. A drive that never
/// returns writes nothing. The observed value is the elapsed milliseconds.
pub const SCRIPT_SAVE_BOUND: &str = "script.save-bound";
pub const SCRIPT_REZ_REQUESTS: &str = "script.rez-requests";
pub const SCRIPT_QUANTA_RESUMES: &str = "script.quanta-resumes";
pub const SCRIPT_REFUSAL_REASON_BYTES: &str = "script.refusal-reason-bytes";
/// The frame's cast-refusal log throttle state (`script.cast-refused-logs`,
/// Q471): one entry per script session whose `llCastRay` was refused, the
/// pin's `CountRefusedCastRay` counters. The map clears at this bound rather
/// than grow with retired sessions, and every clear is reported here.
pub const SCRIPT_CAST_REFUSED_LOGS: &str = "script.cast-refused-logs";
pub const SCRIPT_CONFORMANCE_RESULT: &str = "script.conformance-result";
pub const SCRIPT_CONFORMANCE_NAME: &str = "script.conformance-name";
pub const SCRIPT_CONFORMANCE_RUN_MILLISECONDS: &str = "script.conformance-run-milliseconds";
pub const SCRIPT_CONFORMANCE_MEMORY_BYTES: &str = "script.conformance-memory-bytes";
pub const SCRIPT_CONFORMANCE_RECURSION_DEPTH: &str = "script.conformance-recursion-depth";
pub const SCRIPT_SAY_LIST: &str = "script.say-list";
pub const SCRIPT_REPLACE_CHARS: &str = "script.replace-chars";
pub const SCRIPT_RSA_KEY_BYTES: &str = "script.rsa-key-bytes";
pub const SCRIPT_RSA_KEY_BITS: &str = "script.rsa-key-bits";
pub const SCRIPT_CHAT_BYTES: &str = "script.chat-bytes";
pub const SCRIPT_CHAT_NAME: &str = "script.chat-name";
/// The characters `llRegionSay`'s message may carry (Q365): the pin's
/// `MaxRegionSayCharacters` (`LSLSystemAPI.cs` 1564 at Pin10), which
/// `CapCharacters` (1585-1591) cuts the text to before it speaks
/// `ChatTypeEnum.Region`. That cut counts UTF-16 code units and not bytes, so
/// it is a different bound from `script.chat-bytes` and a text of supplementary
/// characters reaches a different length under each. Ferroan reports the
/// truncate; the pin cuts silently.
pub const SCRIPT_REGION_SAY_CHARACTERS: &str = "script.region-say-characters";
/// The bytes `llInstantMessage`'s message may carry (Q369): the pin's
/// `MaxInstantMessageBytes` (1713), which `CapInstantMessage` (1723) cuts to
/// through `CapUtf8Bytes` (1573-1582) at Pin10, dropping a split multibyte
/// character whole. Ferroan reports the truncate; the pin cuts silently.
pub const SCRIPT_INSTANT_MESSAGE_BYTES: &str = "script.instant-message-bytes";
/// The bytes `llInstantMessage`'s binary bucket may carry (Q369):
/// `Util.StringToBytes256` of the body's `Region/x/y/z` text (`Util.cs`
/// 2880-2883 at Pin10), which is `Utils.StringToBytes(str, 255)` in OpenMetaverse
/// and so outside the pin; the crate's port of that conversion counts the
/// terminator inside the 255. Ferroan reports the truncate; the pin's conversion
/// is silent.
pub const SCRIPT_INSTANT_MESSAGE_BUCKET: &str = "script.instant-message-bucket";
/// The messages the region's instant-message door (Q847) may hold for its one
/// delivery thread. Ferroan's own bound — the pin's module bounds nothing and
/// `llInstantMessage` sends inside the script's call — so the door's frame-thread
/// sink refuses rather than make the frame wait, and a message that finds the
/// queue full is dropped with this readout.
pub const SCRIPT_INSTANT_MESSAGE_QUEUE: &str = "script.instant-message-queue";
/// The messages the door's offline worker may hold (Q869). A second bounded
/// queue beside `script.instant-message-queue`, fed by the delivery thread when
/// a recipient holds no presence here, so that a store call still waiting on the
/// grid service does not stall delivery to a recipient seated in the region: the
/// pin answers a local message at `MessageTransferModule.cs` 168 before it
/// enqueues the grid send at 463, and one worker doing both in order could not.
/// Ferroan's own bound and at the first queue's depth, since the pin's
/// `IMXMLRPCSendWorkers` is unbounded; a message that finds this many already
/// waiting is dropped with this readout.
pub const SCRIPT_INSTANT_MESSAGE_OFFLINE_QUEUE: &str = "script.instant-message-offline-queue";
/// The characters `llTextBox`'s message may carry (Q367): the pin's own cut
/// at `LSLSystemAPI.cs` 1785, which counts UTF-16 code units (.NET
/// `string.Length`) and not bytes. Ferroan reports the truncate; the pin
/// cuts silently.
pub const SCRIPT_TEXT_BOX_CHARS: &str = "script.text-box-chars";
pub const SCRIPT_EVENT_QUEUE: &str = "script.event-queue";
pub const SCRIPT_EVENT_RETAIN: &str = "script.event-retain";
pub const SCRIPT_OTHER_ANSWER: &str = "script.other-answer";
pub const SCRIPT_LISTEN_PER_SCRIPT: &str = "script.listen-per-script";
pub const SCRIPT_LISTEN_PER_REGION: &str = "script.listen-per-region";
pub const SCRIPT_LISTEN_RATE: &str = "script.listen-rate";
pub const SCRIPT_LISTEN_FILTER_BYTES: &str = "script.listen-filter-bytes";
pub const SCRIPT_LISTEN_TEXT_BYTES: &str = "script.listen-text-bytes";
/// The bytes a posted `remote_data` event's texts may carry (Q443): the
/// channel and the message id under the scene-call key cap's number, the
/// data under the module's own member-value cap. Ferroan's own bound — the
/// pin's pump passes all three uncapped — refused before the copy.
pub const SCRIPT_REMOTE_DATA_POST: &str = "script.remote-data-post-bytes";
/// The bytes a posted `dataserver` event's answer text may carry (Q375).
/// Ferroan's own bound — the pin's fan-out posts the answer's text whole
/// (`PhloxEngine.cs` 2137-2163 at Pin10) — refused before the command
/// queues: 1 MiB, above sixteen times the largest line a region's notecard
/// reader answers (`NotecardLineReadCharsMax`'s 65,535 cap) and every
/// count answer and EOF marker, so only a segment of a card whose single
/// line runs past the bound is refused where the pin would carry it whole.
pub const SCRIPT_DATASERVER_POST: &str = "script.dataserver-post-bytes";
/// The agent-data and user-key requests one script may hold open (Q485): the
/// queries `llRequestAgentData` and `llRequestUserKey` have drawn and no answer
/// has landed for, per asking script. The pin bounds none of them — every
/// lookup rides `ThreadPool.QueueUserWorkItem` (`LSLSystemAPI.cs` 16780) or
/// `Task.Run` (21022) at Pin10 and both pools are unbounded — so this is
/// Ferroan's own bound, at the depth the region's account queue carries, and a
/// call past it keeps the query key its 100 ms already owes and raises no event.
/// The bound is reachable with a stalled reach: a held script asks every 100 ms
/// its sleep allows and the answers do not land, so the seventeenth open request
/// is refused here while the pin's pool queues all of them. A reset or a state
/// change drops the script's open requests, an answer drops its own when it
/// lands, and the region's stop takes the frame with it; `script.open-agent-requests`
/// holds the row.
pub const SCRIPT_OPEN_AGENT_REQUESTS: &str = "script.open-agent-requests";
/// The bytes a posted `link_message` event's `str` may carry (Q243): the
/// script-chunk buffer bound, the same number `script.chunk-bytes` uses for
/// the script-supplied text another boundary copies. Ferroan's own bound —
/// the pin's `llMessageLinked` caps no text — refused before the copy.
pub const SCRIPT_LINK_MESSAGE_POST: &str = "script.link-message-bytes";
/// The items one `llMessageLinked` call may reach (Q275): the fan-out's own
/// count bound beside that text bound's bytes — the region's held-script
/// capacity times the events one held script queues, the same figure
/// `script.linkset-data-fanout` carries for the other event of this shape.
/// Ferroan's own bound: the pin's `ScriptItemsIn` builds its receiver list
/// uncapped (`LSLSystemAPI.cs` 326-338 at Pin10), and Ferroan's two factor
/// bounds — `region.linkset-prims` 10,000 parts and `object.task-items`
/// 10,000 items — cap neither their product nor the list it makes. Refused
/// before the first post, so one call cannot walk a linkset wider than the
/// region can serve, and the message is dropped rather than cut.
pub const SCRIPT_LINK_MESSAGE_FANOUT: &str = "script.link-message-fanout";
/// The bytes a posted `linkset_data` event's name and value may carry, each
/// (Q440): the script-chunk buffer bound, the number the other
/// script-supplied-text bounds reuse. Ferroan's own bound — the pin's
/// `PostLinksetData` caps no text (`LSLSystemAPI.cs` 17147-17154 at Pin10) —
/// refused before the post; the cap is above every text the scene-call
/// bridge can hand a handler, so the guard cannot fire on the row's own
/// fan-out.
pub const SCRIPT_LINKSET_DATA_POST: &str = "script.linkset-data-bytes";
/// The items one posted `linkset_data` event may reach (Q440): the fan-out's
/// own count bound beside those two text bounds' bytes — the region's
/// held-script capacity times the events one held script queues, the largest
/// number of posts one fan-out can leave the region holding at one instant.
/// Ferroan's own bound: the pin walks `group.Parts` and posts to every LSL
/// item of each, capping no count (`LSLSystemAPI.cs` 17147-17154 and
/// `PhloxEngine.cs` 2070-2088 at Pin10). Refused before the first post and
/// before the texts are copied, so one write cannot walk a linkset wider than
/// the region can serve, and the event is dropped rather than cut.
pub const SCRIPT_LINKSET_DATA_FANOUT: &str = "script.linkset-data-fanout";
/// The bytes one inbound `http_request` post may carry (Q844a): the request
/// id and the method under the scene-call key cap's number (64) and the body
/// under the URL module's own inbound cap (16,384, `lsl_http.rs`'s
/// `BODY_BYTE_CAP`). Ferroan's own bound — the pin's handler posts all three
/// whole (`UrlModule.cs` 807 at Pin10) — refused before the command queues,
/// and the readout's observed value is the byte length that would have been
/// copied.
pub const SCRIPT_HTTP_REQUEST_POST: &str = "script.http-request-post-bytes";
/// The bytes a posted `http_response` event may carry (Q372): the request id
/// under the scene-call key cap's number and the body under the module's own
/// default `HTTP_BODY_MAXLENGTH` cap (16,384, `HttpRequestModule.cs` 72 at
/// Pin10). Ferroan's own bound — the pin's pump posts both whole
/// (`HttpRequest.cs` 94-100) — refused before the command queues, and the
/// readout's observed value is the byte length that would have been copied.
pub const SCRIPT_HTTP_RESPONSE_POST: &str = "script.http-response-post-bytes";
/// The bytes a posted `email` event's four texts may carry together (Q273a):
/// the time, the sender, the subject and the message. Ferroan's own bound — the
/// pin's `llGetNextEmail` passes all four uncapped (`LSLSystemAPI.cs`
/// 15461-15470) — refused before any session's queue is touched, and the mail
/// is dropped rather than cut.
pub const SCRIPT_EMAIL_POST: &str = "script.email-post-bytes";
pub const SCRIPT_START_SAYS: &str = "script.start-says";
pub const SCRIPT_START_CHAT_QUEUE: &str = "script.start-chat-queue";
pub const SCRIPT_REGION_START_SLICES: &str = "script.region-start-slices";
pub const SCRIPT_JSON_DEPTH: &str = "script.json-depth";
pub const SCRIPT_JSON_BYTES: &str = "script.json-bytes";
pub const SCRIPT_FORMAT_BYTES: &str = "script.format-bytes";
pub const SCRIPT_SNAPSHOT_BYTES: &str = "script.snapshot-bytes";
pub const SCRIPT_SNAPSHOT_PARSE_BYTES: &str = "script.snapshot-parse-bytes";
pub const SCRIPT_SNAPSHOT_DEPTH: &str = "script.snapshot-depth";
/// The bytes one `<Variables>` state document may carry (Q247).
pub const SCRIPT_DOCUMENT_BYTES: &str = "script.document-bytes";
/// The element nesting depth one `<Variables>` state document may carry
/// (Q247).
pub const SCRIPT_DOCUMENT_DEPTH: &str = "script.document-depth";
pub const SCRIPT_STATE_BYTES: &str = "script.state-bytes";
pub const SCRIPT_ASSET_BYTES: &str = "script.asset-bytes";
/// The bytes one scene-call list argument carries (Q432c): sixty-four per
/// element — the wire width of one `FerroanSceneElement` — plus every text
/// element's bytes, charged before the boundary copies any of it.
pub const SCRIPT_SCENE_LIST_BYTES: &str = "script.scene-list-bytes";
/// The nesting depth one scene-call list may carry (Q432c).
pub const SCRIPT_SCENE_LIST_DEPTH: &str = "script.scene-list-depth";
/// The bytes one scene-call key argument may carry (Q432c).
pub const SCRIPT_SCENE_KEY_BYTES: &str = "script.scene-key-bytes";
/// The camera parameter pairs one granted `llSetCameraParams` may put on the
/// wire (Q480c): the template's `Variable` block spells its count in one byte
/// and the generated encoder takes `.len().min(255)`, so a walk that would
/// carry the packet past that count is refused rather than truncated.
pub const SCRIPT_SCENE_CAMERA_PARAMS: &str = "script.scene-camera-params";
/// What one key-value key may measure (Q445): the pin's
/// `MAX_EXPERIENCE_KEY_LENGTH` (`LSLSystemAPI.cs` 20401 at Pin10 — "was 255"),
/// which two tests read against the same number and not the same unit. The
/// wiki form's `BadKvKey` (20562) measures `KvBytes` (20426), the UTF-8 byte
/// count; the SL forms' key test (`SyncCreateKeyValue` 20445,
/// `SyncUpdateKeyValue` 20494) measures .NET `String.Length`, the UTF-16 code
/// units. So 1011 `é` characters are 2022 bytes and 1011 units: the wiki form
/// refuses that key `0,3` and the SL forms write it, and the readout carries
/// the unit the refusing route measured. An empty key names nothing and is not
/// a bound, so it reports nothing; `llReadKeyValueSL` tests no length (20474)
/// and never reaches this id. The pin answers its own code and logs nothing.
pub const SCRIPT_KEY_VALUE_KEY_BYTES: &str = "script.key-value-key-bytes";
/// The UTF-8 bytes one key-value value may carry (Q445): the pin's
/// `MAX_EXPERIENCE_VALUE_BYTES` (`LSLSystemAPI.cs` 20571 at Pin10), read by
/// `BadKvValue` (20572) on both the wiki and the SL forms, so one number and
/// one unit. The pin answers `-6` folded to `0,3` and logs nothing.
pub const SCRIPT_KEY_VALUE_VALUE_BYTES: &str = "script.key-value-value-bytes";
/// The bytes one experience's key-value store may hold (Q445): the pin's
/// `MAX_DATA_QUOTA` (`LSLSystemAPI.cs` 20422 at Pin10 — "was NGC's 16 MiB"),
/// 128 MiB of UTF-8 pair bytes (`KvBytes` 20426, the grid backend's
/// `SUM(LENGTH(key)+LENGTH(value))` used size). Three of Ferroan's gates read
/// it: the wiki create's own pre-check (20580), the SL create's (20459-20460)
/// and the delta-aware `ExceedsQuota` projection (20431-20438) both updates
/// run, and the readout's observed value is the size each projected. This is
/// Ferroan reading the pin's number, not a cap of its own on top: the store's
/// own quota refusal — the service's `full` status, answered `0,11` — is the
/// service's bound and reports no id here. The pin answers `-5` folded to
/// `0,11` and logs nothing.
pub const SCRIPT_KEY_VALUE_QUOTA_BYTES: &str = "script.key-value-quota-bytes";
/// The rule × prim applications one prim-params setter walk runs (Q501):
/// the pin bounds no walk's workload, and the frame thread answers the scene
/// call, so the walk counts its applications and a rule whose applications
/// would carry it past the cap does not run.
pub const SCRIPT_PRIM_PARAMS_SET_APPLIES: &str = "script.prim-params-set-applies";
/// The rule-body misses one prim-params setter walk collects into the answer
/// it carries (Q504): the pin speaks each miss inside its rule and holds none,
/// and Ferroan's answer carries every line the pin spoke so the shim speaks
/// them inside the call, so a miss past the cap is counted and not collected.
pub const SCRIPT_PRIM_PARAMS_SET_SHOUTS: &str = "script.prim-params-set-shouts";
/// The rule × prim reads one prim-params getter walk performs (Q501): a rule
/// the frame's reader does not answer contributes no entry for the answer's
/// byte charge to trip on, so the walk counts its reads and a rule whose reads
/// would carry it past the cap does not run.
pub const SCRIPT_PRIM_PARAMS_GET_READS: &str = "script.prim-params-get-reads";
/// The `llModifyLand` brushes one scene may hold for its loop's map
/// (Q458): the scene-call handler posts the brush to the scene's own
/// queue — the frame's map is immutable inside the call — and the loop's
/// drain hook applies it right after the answer, so one answered call
/// leaves one brush waiting; the cap guards a future second push path,
/// and a brush past it is dropped silently — the pin's own drop shape —
/// and reported here.
pub const SCRIPT_MODIFY_LAND_BRUSHES: &str = "script.modify-land-brushes";
/// The memory limit one restored payload may carry: the engine default,
/// 131,072 bytes (`kDefaultMemoryLimit` at the pinned slua).
pub const SCRIPT_RESTORED_MEMORY: &str = "script.restored-memory";
pub const SCRIPT_PERMS_SESSIONS: &str = "script.perms-sessions";
pub const SCRIPT_PERMS_SAYS: &str = "script.perms-says";
pub const SCRIPT_PERMS_EVENTS: &str = "script.perms-events";
pub const SCRIPT_PERMS_KEY: &str = "script.perms-key";
pub const SCRIPT_PERMS_SLICES: &str = "script.perms-slices";
pub const SCRIPT_MIN_DELAY_EVENTS: &str = "script.min-delay-events";
pub const SCRIPT_MEMORY_GROW: &str = "script.memory-grow";
pub const SCRIPT_CLOCK_FINITE: &str = "script.clock-finite";
/// `http_request` posts the URL calls queue for a region-start session
/// (P4.F3.9): the pin's per-script event depth the posts wait behind.
pub const SCRIPT_URL_EVENTS: &str = "script.url-events";
/// The engine's answer buffers for one URL call (P4.F3.9): the key, the
/// status word and the event body the module's post carries.
pub const SCRIPT_URL_ANSWER: &str = "script.url-answer";
/// The detect records one touch or collision post may carry (Q272):
/// Ferroan's own per-event count bound and the text cap on each record's
/// key, owner, group and name, refused before the copy.
pub const SCRIPT_OBJECT_POST_DETECT: &str = "script.object-post-detect";
/// The detect records one sensor sweep's post may carry (Q845): the same cap
/// and the same text caps as `script.object-post-detect`, refused before the
/// command queues and reported under this id so the readout names the sweep and
/// not a touch. The pin bounds the count at the region's own `SensorMaxResults`
/// (`SensorRepeat.cs` 53 at Pin10, 32 by default, the break out of the
/// detection loop at 232-233), which is under this cap, so the refusal is the
/// guard it reads as and not a pin divergence.
pub const SCRIPT_SENSOR_POST_DETECT: &str = "script.sensor-post-detect";
/// The entries one held session's posted-object-event log keeps (Q272):
/// the recording's readback of what its touch and collision events became.
pub const SCRIPT_POSTED_EVENTS: &str = "script.posted-events";
/// Binary operations the `script-fuzz` eval case will run in one chunk.
pub const SCRIPT_EVAL_OPS: &str = "script.eval-ops";
/// Octaves `osPerlinNoise2D` runs for one call (Q345).
pub const SCRIPT_PERLIN_OCTAVES: &str = "script.perlin-octaves";

/// UTF-16 code units in an `iwParseString2List` source.
pub const SCRIPT_PARSE_SOURCE_UNITS: &str = "script.parse-source-units";
/// Total entries in the three `iwParseString2List` list arguments.
pub const SCRIPT_PARSE_LIST_ENTRIES: &str = "script.parse-list-entries";
/// Running UTF-16 units of the delimiter texts built from those lists.
pub const SCRIPT_PARSE_DELIMITER_UNITS: &str = "script.parse-delimiter-units";
/// Entries in the `iwParseString2List` result list.
pub const SCRIPT_PARSE_RESULT_ITEMS: &str = "script.parse-result-items";
/// Code points the `iwParseString2List` delimiter searches decode or compare in one call.
pub const SCRIPT_PARSE_SEARCH_STEPS: &str = "script.parse-search-steps";
/// Code points one `iwMatchString` culture-aware comparison decodes or compares.
pub const SCRIPT_MATCH_SEARCH_STEPS: &str = "script.match-search-steps";
/// Bytes one of the four regex calls' incoming subject, pattern or replacement may hold.
pub const SCRIPT_REGEX_BYTES: &str = "script.regex-bytes";
/// Bytes a regex call's kill text may hold before the shim's fixed error buffer
/// cuts it; the cut reports with the observed length.
pub const SCRIPT_REGEX_KILL_BYTES: &str = "script.regex-kill-bytes";
/// Estimated heap bytes a list match and edit result may hold.
pub const SCRIPT_LISTEDIT_HEAP_BYTES: &str = "script.listedit-heap-bytes";
pub const SCRIPT_REGION_PUMP_PASSES: &str = "script.region-pump-passes";
pub const SCRIPT_REGION_PUMP_DRIVES: &str = "script.region-pump-drives";
/// Milliseconds the pin's `ll` teleport bucket locks a script out of all three
/// of its teleport functions once the bucket is empty (Q482d):
/// `SlTeleportLockoutMs`, `LSLSystemAPI.cs` 4383 at Pin10. The refusal reports
/// the lockout it arms as the configured value and the milliseconds of it
/// still running when the call was refused as the observed one.
pub const SCRIPT_TELEPORT_THROTTLE_LOCKOUT: &str = "script.teleport-throttle-lockout";
/// Refused clamped velocities per minute the two local-teleport doors may drop a
/// clamped velocity for holding a non-finite component, counted once per call
/// and not once per component, since the guard tests the three components and
/// refuses the vector once (Q511c). The bound is **zero** and the id is not a
/// capacity, in the family of [`SCRIPT_TARGETS_NONFINITE_POST`]:
/// `ScenePresence.LocalTeleport` clamps the caller's velocity at the region edge
/// (`ScenePresence.cs` 1914-1938 at Pin10 `7dbaf74dd6`) and that clamp does not
/// filter one — `NaN < 0` and `NaN > 0` are both false, so neither 1917 nor 1923
/// fires — and 1996 then stores it and 1999 sends it. Ferroan refuses it to
/// `[0.0; 3]` for the pose and the walking stand-in, because
/// `walk::fail_border` doubles the velocity (`crates/ferroan-scene/src/walk.rs`
/// 135-142) and an infinity left in one leaves an infinite position behind, and
/// a position does reach the wire. That is a divergence from the pin and the row
/// records it as one. The Jolt carry takes the **raw** clamped value instead and
/// its own `NonFiniteGuard` refuses and counts it, so the three bodies disagree
/// about a non-finite row on purpose. `configured` is 0, the bound, and
/// `observed` is 1, the arrival that crossed it; [`drop_bound`] logs the first in
/// full and counts the rest of the minute. The two doors are told apart by the
/// route the call names: `os-local-teleport-agent`, which a script can reach
/// through the call's own velocity vector, and `teleport-local`, the viewer's
/// door whose one production caller still hardcodes `[0.0; 3]`
/// (`crates/ferroan-region/src/scene_call.rs` 172) and so cannot reach it today.
pub const SCRIPT_TELEPORT_NONFINITE_VELOCITY: &str = "script.teleport-nonfinite-velocity";

/// Entries in the source list one `llListSort` or `llSortListStrided` call sorts.
pub const SCRIPT_SORT_ITEMS: &str = "script.sort-items";

/// UTF-16 code units in an `iwStringCodec` input string.
pub const SCRIPT_CODEC_SOURCE_UNITS: &str = "script.codec-source-units";
/// UTF-16 code units in an `iwStringCodec` codec name.
pub const SCRIPT_CODEC_NAME_UNITS: &str = "script.codec-name-units";
/// Source units one `iwStringCodec` call decodes across every `input codec` pair.
pub const SCRIPT_CODEC_DECODE_UNITS: &str = "script.codec-decode-units";
/// Entries in an `iwStringCodec` `extraParams` list.
pub const SCRIPT_CODEC_LIST_ENTRIES: &str = "script.codec-list-entries";
/// UTF-16 code units in the string an `iwStringCodec` alphabet or `ascii` encode builds.
pub const SCRIPT_CODEC_RESULT_UNITS: &str = "script.codec-result-units";
/// Bytes an `iwStringCodec` gzip decode's stream may inflate per call.
pub const SCRIPT_CODEC_INFLATE_BYTES: &str = "script.codec-inflate-bytes";
/// Bytes the shout a killed `iwStringCodec` call parks may hold before the shim's
/// fixed buffer for it cuts it; the cut reports with the observed length.
pub const SCRIPT_CODEC_PARKED_SHOUT_BYTES: &str = "script.codec-parked-shout-bytes";

/// Handles one script may hold across both of its target registries together
/// (Q466): the pin's own cap, the `handles.Count >= 8` test both
/// `RegisterRotTargetWaypoint` (6279) and `RegisterTargetWaypoint` (6331) run at
/// Pin10. The pin evicts the script's oldest handle silently and serves the new
/// registration; this is Ferroan's readout of that eviction, and a drop and not a
/// refusal — nothing the script asked for is turned away — because the pin evicts
/// without telling the script, which learns its handle died only by calling
/// `llTargetRemove` on it and getting nothing back.
pub const SCRIPT_TARGETS_PER_SCRIPT: &str = "script.targets-per-script";
/// Waypoint entries one root's two target registries may hold before the walk's
/// per-root clone stops being free (Q466): the pin's own eight-per-script cap
/// times the task-inventory rows one part admits
/// (`crates/ferroan-scene/src/objects.rs` 143), which is one prim's worth of
/// scripts at that cap. It is not a maximum the pin implies and not one Ferroan
/// enforces — the pin bounds no root's waypoints at all, `Scene.cs`
/// 2048-2058 holding roots and no figure, and a linkset root can hold up to
/// `MAX_LINKSET_PRIMS` times this figure, because every script in the linkset
/// registers on its root — so it is a soft high-water mark over the walk's own
/// count per frame and never a refusal, and it warns only at a scale no region
/// reaches in ordinary use.
pub const SCRIPT_TARGETS_PER_OBJECT: &str = "script.targets-per-object";
/// Roots the region's target walk may carry an entry for (Q466), the root count
/// bounded by `region.objects` (`crates/ferroan-scene/src/objects.rs` 137). The
/// pin's `m_groupsWithTargets` carries no count of its own (`Scene.cs`
/// 2048-2058), so this is Ferroan's bound on the walk list's cardinality and not
/// the pin's, stated as such in its row: a soft high-water mark over the walk's
/// own root count per frame, never a refusal, and unreachable in a region the
/// object cap admits.
pub const SCRIPT_TARGETS_PER_REGION: &str = "script.targets-per-region";
/// Posts the target walk may hand the script thread carrying a non-finite
/// component (Q466). The bound is **zero** and the id is not a capacity: a
/// reached waypoint whose target position or rotation holds an infinity or a NaN
/// has its post refused at [`ferroan_scripting::ScriptThread::post_target`],
/// because the head carries the pair across the C boundary into the engine's
/// vector and rotation pushes, and the walk reports the refusal here rather than
/// logging it once a frame per hit. The pin serves the event — `inf <= inf` is
/// its own answer at `SceneObjectGroup.cs` 6401 and it posts the non-finite pair
/// through — so this is a divergence and the row records it as one. `configured`
/// is 0, the bound, and `observed` is 1, the arrival that crossed it; the helper
/// logs the first in full and counts the rest of the minute.
pub const SCRIPT_TARGETS_NONFINITE_POST: &str = "script.targets-nonfinite-post";
/// Posts the target walk could not hand to the script thread because the
/// thread's command channel is gone (Q466). The bound is **zero** and the id is
/// not a capacity, in the same family as [`SCRIPT_TARGETS_NONFINITE_POST`]: the
/// post is dropped, and the walk runs every frame with no rate gate
/// (`Scene.Update` 1832), so one line per hit would be unbounded and would
/// carry no id for as long as the region's script worker stays gone while the
/// scene keeps its handle. The pin answers the same loss with nothing at all:
/// `PostScriptEvent` returns false once its scheduler is null
/// (`PhloxEngine.cs` 1779) and the four target handlers discard the answer
/// (`PhloxEngine.cs` 1560-1580), so the event is dropped in silence.
/// `configured` is 0, the bound, and `observed` is 1, the arrival that crossed
/// it; the helper logs the first in full and counts the rest of the minute.
pub const SCRIPT_TARGETS_UNDELIVERED_POST: &str = "script.targets-undelivered-post";

/// Pin9 viewer-upload hull count and points per hull.
pub const PHYSICS_ASSET_HULL_LIMIT: &str = "physics.asset-hull-limit";

/// Handle slots in the shape table: the 24-bit handle format's slot space.
pub const PHYSICS_SHAPE_SLOTS: &str = "physics.shape-slots";
/// Distinct assets with prims waiting on their mesh (`JoltScene._meshAssetWaiting`).
pub const PHYSICS_MESH_ASSET_WAITING: &str = "physics.mesh-asset-waiting";

/// Distinct failed assets the mesh-asset cache remembers (`JoltScene._meshAssetFailedAt`).
pub const PHYSICS_MESH_ASSET_FAILED: &str = "physics.mesh-asset-failed";

/// Step force providers one scene may attach: the box slots, the body cap
/// less the terrain's. C#'s provider list does not cap
/// (`JoltPhysicsBackend.StepProviders.cs` 57); Ferroan bounds it before it
/// grows, at the cap a region's body count already stops at.
pub const PHYSICS_STEP_PROVIDERS: &str = "physics.step-providers";

/// Bytes in one include-glob pattern.
pub const CONFIG_GLOB_PATTERN: &str = "config.glob-pattern";

/// Paths kept from one include glob: the matching files, and the matching
/// directories at one level.
pub const CONFIG_GLOB_MATCHES: &str = "config.glob-matches";

/// Bytes in one substituted configuration value.
pub const CONFIG_EXPAND_BYTES: &str = "config.expand-bytes";

/// Bytes of scan and substitution work one `Config::expand` pass may spend.
/// The charge is on the scan, taken before the two searches run, so a value
/// carrying no token is charged its whole length once.
pub const CONFIG_EXPAND_WORK: &str = "config.expand-work";

/// Bytes in one INI file, and in the text one substitution pass holds.
pub const CONFIG_INI_BYTES: &str = "config.ini-bytes";
/// Sections one parsed INI file holds, and the sections one merged configuration
/// holds.
pub const CONFIG_SECTIONS: &str = "config.sections";
/// Keys in one section of one parsed INI file, and in one section of one merged
/// configuration.
pub const CONFIG_KEYS: &str = "config.keys";
/// Substitution steps one value may take before the pass gives up on it.
pub const CONFIG_EXPAND_STEPS: &str = "config.expand-steps";
/// Distinct files one configuration load reads, master and includes together.
pub const CONFIG_INCLUDE_FILES: &str = "config.include-files";

/// Bytes in one `*.migrations` resource read from a directory.
pub const DB_MIGRATION_FILE_BYTES: &str = "db.migration-file-bytes";
/// Bytes one directory scan of `*.migrations` resources reads in total.
pub const DB_MIGRATION_TOTAL_BYTES: &str = "db.migration-total-bytes";

/// Bytes in one OSSL gate function name.
pub const OSSL_FUNCTION_BYTES: &str = "ossl.function-bytes";

/// Per-function entries the OSSL gate caches.
pub const OSSL_FUNCTIONS: &str = "ossl.functions";

/// Comma entries one OSSL `Allow_` or `Creators_` line may hold.
pub const OSSL_LIST_ENTRIES: &str = "ossl.list-entries";

/// Bytes in one stored offline IM `Message` column that `METHOD=GET` reads back.
pub const OFFLINEIM_MESSAGE_BYTES: &str = "offlineim.message-bytes";
/// Rows one offline IM principal holds when `METHOD=GET` reads the set.
pub const OFFLINEIM_ROWS: &str = "offlineim.rows";
/// Stored bytes one `METHOD=GET` returns for one offline IM principal.
pub const OFFLINEIM_GET_BYTES: &str = "offlineim.get-bytes";

/// Rows in one Robust Experience store read.
pub const EXPERIENCE_LIST_ROWS: &str = "experience.list-rows";
/// Regions held by the Null regions provider per process.
pub const REGIONS_NULL_REGIONS: &str = "regions.null-regions";

/// Rows one regions list read answers before it stops and reports.
pub const REGIONS_RESULTS: &str = "regions.results";

/// Additional fields on one regions row.
pub const REGIONS_FIELDS: &str = "regions.fields";

/// Bytes in one regions row: its name, ids, field keys and field values.
pub const REGIONS_ROW_BYTES: &str = "regions.row-bytes";

/// Column entries one PostgreSQL regions realm's field-type map holds.
pub const REGIONS_FIELD_TYPES: &str = "regions.field-types";

/// Bytes in one draw command's extra-parameters string.
pub const DRAW_PARAMS_BYTES: &str = "modules.draw-params-bytes";

/// Bytes in one image body a dynamic texture's `Image` command fetches.
pub const IMAGE_FETCHED_BYTES: &str = "modules.image-fetched-bytes";

/// The largest edge of one image a dynamic texture's `Image` command decodes.
pub const IMAGE_DIMENSION: &str = "modules.image-dimension";

/// Bytes in the URL one image fetch is asked for.
pub const IMAGE_URL_BYTES: &str = "modules.image-url-bytes";

/// Bytes in one body the URL image fetch buffers.
pub const URL_IMAGE_FETCHED_BYTES: &str = "modules.url-image-fetched-bytes";

/// Local dynamic-texture assets one region keeps for its viewers' texture
/// reads.
pub const DYNAMIC_LOCAL_ASSETS: &str = "region.dynamic-assets";

/// Dynamic-texture updaters one region keeps registered.
pub const DYNAMIC_UPDATERS: &str = "region.dynamic-updaters";

/// Samples in one bitmap a vector draw encodes to a JPEG 2000 codestream.
pub const VECTOR_CODESTREAM_SAMPLES: &str = "modules.vector-codestream-samples";

/// Pixels in one glyph's coverage pixmap a vector draw's text rasterises.
pub const VECTOR_GLYPH_SAMPLES: &str = "modules.vector-glyph-samples";

/// Entries the dynamic-texture reuse cache holds.
pub const DYNAMIC_TEXTURE_CACHE_ENTRIES: &str = "modules.dynamic-texture-cache-entries";

/// Wind volumes alive at one time in one region.
pub const WIND_VOLUMES_REGION: &str = "wind.volumes-region";

/// Wind volumes alive at one time that one creating object holds.
pub const WIND_VOLUMES_OBJECT: &str = "wind.volumes-object";

/// The horizontal radius of one wind volume, in metres, and for a sphere its
/// radius. A refusal reports whole metres: the cap rounds down and the refused
/// radius rounds up, so the pair always reads as the radius past the cap.
pub const WIND_VOLUME_RADIUS: &str = "wind.volume-radius";

/// The vertical extent of one cylindrical wind volume, in metres, reported in
/// whole metres under the same rule as `wind.volume-radius`.
pub const WIND_VOLUME_HEIGHT: &str = "wind.volume-height";

/// The longest velocity one wind volume may be given, in metres per second, and
/// the clamp on the sum of all volumes at a point, reported in whole metres per
/// second under the same rule as `wind.volume-radius`.
pub const WIND_VOLUME_SPEED: &str = "wind.volume-speed";

/// The longest lifetime one wind volume may be given, in seconds, reported in
/// whole seconds under the same rule as `wind.volume-radius`.
pub const WIND_VOLUME_LIFETIME: &str = "wind.volume-lifetime";

/// Wall seconds one profiles oracle call may take. The cross-read runs the
/// pinned plugin as a child and waits for it; a child that never answers is
/// killed and the wait reported under this id rather than hanging the suite.
pub const PROFILES_ORACLE_WALL: &str = "profiles.oracle-wall";

/// Rows one profiles list read keeps.
pub const PROFILES_ROWS: &str = "profiles.rows";

/// Text bytes one profiles list read keeps.
pub const PROFILES_ROW_BYTES: &str = "profiles.row-bytes";

/// Bytes one JSON-RPC profiles request body may carry.
pub const PROFILES_RPC_BYTES: &str = "profiles.rpc-bytes";

/// Nesting depth one JSON-RPC profiles request body may reach.
pub const PROFILES_RPC_DEPTH: &str = "profiles.rpc-depth";

/// Bytes one `[LoginService] MessageUrl` welcome download keeps
/// (`LLLoginService.cs` 174–193 at Pin10). A body past it is refused and the
/// configured `WelcomeMessage` answers in its place, the same way a failed
/// download does. [D249](../../../docs/DECISIONS.md).
pub const LOGIN_WELCOME_BYTES: &str = "login.welcome-bytes";

/// Bytes one of the four access-control texts may hold — `AllowedClients`,
/// `DeniedClients`, `DeniedMacs` and `DeniedID0s` (`LLLoginService.cs`
/// 142–172). Each key is bounded on its own and the four are not summed; a
/// longer value is refused at startup with a warning and this report.
/// [D249](../../../docs/DECISIONS.md).
pub const LOGIN_ACCESS_CONTROL_BYTES: &str = "login.access-control-bytes";

/// Bytes one region's `grid_instant_message` god-kill reply may hold
/// (`InstantMessageServiceConnector.cs` 48–77 at Pin10). The reply decides
/// nothing — the pin ignores the send result at `LLLoginService.cs` 1270 — so
/// a refusal stops the wait and the login proceeds. [D249](../../../docs/DECISIONS.md).
pub const LOGIN_GOD_KILL_REPLY_BYTES: &str = "login.god-kill-reply-bytes";

/// Bytes one launch reply may hold — the region's `QueryAccess` answer
/// (`SimulationServiceConnector.cs` 300–443 at Pin10) or its `CreateAgent`
/// answer (109–174). The pin parses both at any size; Ferroan bounds the body
/// read at 64 KiB and reports the refusal under this id, so a dead or hostile
/// `ServerURI` cannot make the login buffer an unbounded reply. [D249](../../../docs/DECISIONS.md).
pub const LOGIN_LAUNCH_REPLY_BYTES: &str = "login.launch-reply-bytes";

/// The relaunch attempts one login may make in total — the primary `CreateAgent`
/// launch plus up to seven fallback relaunches (`LLLoginService.cs` 990–1012 at
/// Pin10). The pin walks the grid database's fallback list uncapped and each
/// attempt can block the full 30 s timeout, so Ferroan stops the loop at eight
/// attempts and reports the stop under this id; the login then answers through
/// the launch-failure path as the pin's exhausted loop does. [D249](../../../docs/DECISIONS.md).
pub const LOGIN_LAUNCH_ATTEMPTS: &str = "login.launch-attempts";

/// Bytes the `[LoginService]` section snapshot may hold in total — every key
/// and value the section carries (`LLLoginService.cs` 1115's per-login
/// `GetKeys()` read at Pin10, taken once at startup and walked by the
/// launch's `SRV_` merge). The pin walks the section's keys at any size;
/// Ferroan bounds what it retains, measuring as it collects so the overflow
/// is never retained, and reports a refusal under this id. [D249](../../../docs/DECISIONS.md).
pub const LOGIN_SECTION_BYTES: &str = "login.section-bytes";

/// Bytes one of the login's three reply-carrying lists may hold — the
/// inventory skeleton (`LLLoginService.cs` 539 at Pin10), the friends fetch
/// (660) and the gestures read (670). Each list is bounded on its own and
/// the three are not summed, measured over the rows as Ferroan's own types
/// hold them. The pin's services answer every row the store holds at any
/// size; a list past the bound is refused into the pin's catch at 691-696
/// and answers `InternalError`. [D-Q36g1](../../../docs/decisions/D-Q36g1-the-login-list-reads-share-one-bound.md).
pub const LOGIN_LIST_BYTES: &str = "login.list-bytes";

/// Entries either of the two tables the wrong-password limit keeps — one per
/// address and account, one per address over every account
/// (`crates/ferroan-services/src/login/failure_limit.rs`). The pin has no such
/// table at all: `LLLoginServiceInConnector.cs` at Pin10 reads the four DoS
/// keys (93–99) and leaves `XmlRpcBasicDOSProtector`'s registration commented
/// out (108–110), and the protector it would have built holds two unbounded
/// dictionaries cleared by a timer (`BasicDOSProtector.cs` 42–45, 57–93).
/// Ferroan bounds both tables, expires their entries by time, and when one is
/// full evicts the weakest entry — fewest failures first — so a flood of
/// invented names does not push out the entry of a real attacker; the drop is
/// reported under this id. The entry count is not the whole bound: the two
/// names an entry names are attacker-chosen text inside a body bounded only at
/// [`HTTP_POST_BODY`]'s 1 MiB, and a week-long window would hold 4096 of them
/// long after the traffic stopped, so each is kept as the first sixteen bytes
/// of its SHA-256 and never as its text — 32 bytes of name per entry at the
/// cap — and the whole name is digested rather than a prefix of it, so two
/// names that differ only past a long shared prefix stay two accounts.
/// [D-Q832](../../../docs/decisions/D-Q832-login-failure-limit.md).
pub const LOGIN_FAILURE_KEYS: &str = "login.failure-keys";

/// The wait one host-name lookup may take — `Util.getEndPoint`'s
/// `Dns.GetHostEntry` (`Util.cs` 1857 at Pin10), which has none and which the
/// login blocks on. A name past the wait answers the pin's null and reports
/// here, the way the region's neighbour resolution does.
/// [D-Q825](../../../docs/decisions/D-Q825-one-question-per-host-name.md).
pub const LOGIN_ENDPOINT_DNS: &str = "login.endpoint-dns";

/// Entries the login's endpoint cache keeps, and the 300 seconds one of them
/// lasts — `Util.getEndPoint`'s `dnscache` (`Util.cs` 1743, 1840, 1849 and
/// 1880 at Pin10), an `ExpiringCacheOS` the pin gives no cap. A new name past
/// the cap drops the soonest entry and reports the drop.
/// [D-Q825](../../../docs/decisions/D-Q825-one-question-per-host-name.md).
pub const LOGIN_ENDPOINT_CACHE_ENTRIES: &str = "login.endpoint-cache-entries";

/// Bytes of a region's host name the login's endpoint cache keeps — the
/// grid database's `serverIP` cell (`IGridService.cs` 473–476 at Pin10), which
/// the pin remembers at any length. A longer name cannot name a host a
/// resolver answers, so it answers the pin's null and reports here.
/// [D-Q825](../../../docs/decisions/D-Q825-one-question-per-host-name.md).
pub const LOGIN_ENDPOINT_HOST_BYTES: &str = "login.endpoint-host-bytes";

/// Distinct host names the login's endpoint lookup has a question in flight
/// for at once — `Util.getEndPoint`'s `Dns.GetHostEntry` (`Util.cs` 1857 at
/// Pin10), which the pin blocks a login thread on and gives no share and no
/// cap. A login that arrives past the cap answers the pin's null and reports
/// here without asking the resolver.
/// [D-Q825](../../../docs/decisions/D-Q825-one-question-per-host-name.md).
pub const LOGIN_ENDPOINT_INFLIGHT: &str = "login.endpoint-inflight";

/// Bytes in one remote-admin XML-RPC request body.
pub const REMOTE_ADMIN_REQUEST_BODY: &str = "remote-admin.request-body";

/// How long the rest of an already-refused request body is read and discarded
/// for (`remote-admin.refused-body-drain`, Q868). Five seconds, over both mounts
/// of the region's XML-RPC listener. The pin has no refusal a body can cross
/// mid-read: `HttpRequestParser.AddToBody` completes a request only once every
/// byte it declared has arrived (54-70) and the bytes are buffered in a
/// `MemoryStream` as they come (`HttpRequest.cs` 24 and 422-439), so
/// `BaseHttpServer.HandleXmlRpcRequests` 1133-1189 always runs on a whole
/// request and the caller has finished writing before an answer goes out.
/// Ferroan refuses at the cap a body crosses, and a caller still writing then
/// reads the close as an abort and loses the answer. The pin's own figure for a
/// request not yet received in full is `TimeoutRequestReceived`, 30 000 ms of
/// silence (`HttpClientContext.cs` 43, checked at `ContextTimeoutManager.cs`
/// 279-283), and this is shorter because the refusal the drain follows is
/// Ferroan's and not the pin's. Charged on the deadline, with the elapsed
/// milliseconds as the observed value, the convention
/// `remote-admin.url-fetch-timeout` uses. The cap and a broken transport are
/// logged and not counted here: the cap is the body bound's own and is already
/// charged for the refusal that ended the read.
pub const REMOTE_ADMIN_REFUSED_BODY_DRAIN: &str = "remote-admin.refused-body-drain";

/// The name-keyed account entries the configured connector's cache holds
/// (`remote-admin.account-cache-entries`, Q694d). Four thousand and ninety-six,
/// the count `presence.cache-entries` and `griduser.cache-entries` keep.
/// `Grid.ini` 19 ships `RemoteUserAccountServicesConnector`, whose by-name
/// override (`RemoteUserAccountServiceConnector.cs` 145–158) consults the
/// `UserAccountCache` its `Initialise` built at 79 before it reaches the base,
/// and whose name half keys an entry on the account's own lowercased name and
/// gives it an hour when `LocalToGrid` and two days when it is not
/// (`UserAccountCache.cs` 37–38, 86 and 91). That cache caps nothing: it is an
/// `ExpiringCacheOS<string, UserAccount>` over a dictionary, swept every 300 s
/// (44–45), so it holds however many distinct names the region's remote admin
/// looked up and however long each reply's name cells run. Ferroan keeps 4096 and
/// drops the soonest-to-expire entry past it, reporting here on the route
/// `remote-admin`; the evicted name's next read posts again, which is the miss the
/// pin answers the same way once its own entry has expired. An entry's key is the
/// reply's `FirstName` and `LastName` joined and lowercased, and the reply body is
/// already bounded at 1 MiB by `http.response-bytes`, so the text the cache
/// retains is bounded by that figure times the entry count. The two lifetimes are
/// not bounds and carry no id of their own: they are the pin's constants, read at
/// the same lines.
/// [docs/limits/remote-admin.account-cache-entries.md](../../../docs/limits/remote-admin.account-cache-entries.md).
pub const REMOTE_ADMIN_ACCOUNT_CACHE_ENTRIES: &str = "remote-admin.account-cache-entries";

/// The entries one `admin_restart` request's `alerts` member may hold
/// (`remote-admin.alert-count`, Q692). Sixty-four.
/// `XmlRpcRestartMethod` (`RemoteAdminPlugin.cs` 299) splits the member on
/// commas and 305–313 sums every entry into the restart's second count, with no
/// limit on either, so the request body's own bound is the only thing that caps
/// the work; this caps the list. Sixty-four is above the longest ladder
/// `RestartModule.ScheduleRestart` 143–152 builds for an hour of countdown —
/// about forty entries, stepping down by 120, then 30, then 15 — and the sum is
/// bounded separately by `region.end-delay`.
/// [docs/limits/remote-admin.alert-count.md](../../../docs/limits/remote-admin.alert-count.md).
pub const REMOTE_ADMIN_ALERT_COUNT: &str = "remote-admin.alert-count";

/// Bytes one remote-admin heightmap URL fetch may hold
/// (`remote-admin.url-fetch-bytes`, Q734). The pin's
/// `WebUtil.OpenHttpStream` (`WebUtil.cs` 402-420 at Pin10) hands the loader a
/// `BufferedStream` over the response and bounds nothing: the
/// `MaxResponseContentBufferSize` of 262,144,000 (`WebUtil.cs` 344-345) is
/// `HttpClient`'s buffered-read figure and the streaming read never charges
/// against it, so the terrain loaders decode whatever length the server
/// sends. Ferroan charges the fetched bytes against this bound — the pin's own
/// declared figure — reading one chunk past it before refusing, the shape
/// `remote_asset.rs`'s `read_limited` sets. Charged on the refusal, under the
/// route `remote-admin`.
pub const REMOTE_ADMIN_URL_FETCH_BYTES: &str = "remote-admin.url-fetch-bytes";

/// Seconds one remote-admin heightmap URL fetch may take
/// (`remote-admin.url-fetch-timeout`, Q734). The pin's `Timeout` of 100,000
/// ms (`WebUtil.cs` 344, passed at 404) bounds the request up to the response
/// headers — `ResponseHeadersRead` at 409 — and the body read the terrain
/// loader makes afterwards is unbounded in time as it is in size, so a
/// slow-drip server holds the request forever at the pin. Ferroan puts the
/// same 100 seconds over the whole fetch and read. Charged on the refusal,
/// under the route `remote-admin`.
pub const REMOTE_ADMIN_URL_FETCH_TIMEOUT: &str = "remote-admin.url-fetch-timeout";

/// Bytes one remote-admin scene XML document may hold
/// (`remote-admin.scene-xml-bytes`, Q734). `admin_load_xml` reads the whole
/// file — or, for the `http:` names v1 accepts and any absolute name v2's
/// `XmlTextReader` accepts, fetches it — and `XmlDocument.Load` parses the
/// lot with no cap (`SceneXmlLoader.cs` 44-80 and 235-285 at Pin10). Ferroan
/// charges the document text against this bound before parsing a node. The
/// value is the repository's other whole-scene XML charge — `oar.object-xml-bytes`
/// over one load's kept member text and `oar.object-bytes` on one member —
/// and sits above the 50,000,000-byte `object.xml-bytes` one node parses
/// under. Charged on the refusal, under the route `remote-admin`.
pub const REMOTE_ADMIN_SCENE_XML_BYTES: &str = "remote-admin.scene-xml-bytes";

/// Registered Xfer files one region may hold (`XferModule.NewFiles`,
/// `XferModule.cs` 42). The pin's dictionary grows with whatever producers
/// register and has no cap.
pub const XFER_FILES: &str = "xfer.files";

/// Bytes one registered Xfer file may hold (`XferModule.FileData.Data`,
/// `XferModule.cs` 61).
pub const XFER_FILE_BYTES: &str = "xfer.file-bytes";

/// Bytes every registered Xfer file may hold together.
pub const XFER_FILES_BYTES: &str = "xfer.files-bytes";

/// Concurrent Xfer transfers one region may hold (`XferModule.Transfers`,
/// `XferModule.cs` 43). `RequestXfer` (258) starts one per id the table does
/// not already hold, and the pin caps neither the count nor the bytes.
pub const XFER_TRANSFERS: &str = "xfer.transfers";

/// Bytes the live Xfer transfers may hold together
/// (`xfer.transfers-bytes`, Q735). A request spends its registered file at
/// refs 1 — `RemoveOrDecrementFile` (`XferModule.cs` 213-224, called at
/// 281) — so the buffer a transfer holds leaves the total
/// `xfer.files-bytes` measures while the transfer still owns it, and the
/// count bound alone leaves `xfer.transfers` times `xfer.file-bytes` held.
pub const XFER_TRANSFERS_BYTES: &str = "xfer.transfers-bytes";

/// Bytes one Xfer file name may carry. The wire's `Filename` field is
/// `Variable 1`, so a requested name is already at most 255 bytes; this is on
/// the names producers register, which the pin does not check.
pub const XFER_NAME_BYTES: &str = "xfer.name-bytes";

/// The LSL script seeds one agent-inventory rez may start
/// (`region.rez-script-seeds`, Q450b). The pin's door starts every LSL item
/// the rezzed object's task inventory carries (`CreateScriptInstances`,
/// `InventoryAccessModule.cs` 1114) and caps nothing: `object.task-items`
/// allows 10,000 items per part and one rez can build a linkset, so one rez
/// packet can otherwise drive one asset fetch and one script session per
/// item on the region's single rez worker. Ferroan starts the seeds in the
/// object's inventory order past 256 — the count `inventory.fetch-items`
/// puts on one inventory answer's items — and refuses the rest under this
/// id; the rez itself and the consumed item's delete are not the bound's to
/// refuse. Charged before the first fetch, under the route `rez-seeds`.
pub const REGION_REZ_SCRIPT_SEEDS: &str = "region.rez-script-seeds";

/// Bytes one existing region persistence file may hold when the remote-admin
/// create merges a section into it (`RegionInfo.cs` `SaveRegionToFile`
/// 885–906 at Pin10). The pin's Nini load reads the whole file with no cap,
/// and a file past this bound refuses the create call under this id instead of
/// merging: the merge re-emits every byte it read, and the bound keeps the
/// retained bytes finite. The value is `config.ini-bytes`'s — the same Nini
/// text at the same cap. Charged on the refusal, under the route
/// `remote-admin`.
pub const REGION_FILE_BYTES: &str = "region.region-file-bytes";

/// Bytes one Xfer upload's file name may carry (`xfer-upload.name-bytes`,
/// Q736). The pin's `EstateTerrainXferHandler` takes whatever name the estate
/// tool typed and puts the whole of it in the `RequestXfer` it asks with
/// (`EstateTerrainXferHandler.cs` 62, 81 at Pin10), with no bound; the name
/// is not charged against the upload's byte ceiling, it only decides how
/// wide the ask's `Filename` field is — the field `Utils.StringToBytes`
/// fills is at most the name's byte length plus one, and its one length
/// byte cannot carry past 255.
pub const XFER_UPLOAD_NAME_BYTES: &str = "xfer-upload.name-bytes";

/// The largest file-size ceiling one Xfer upload may be begun with
/// (`xfer-upload.max-bytes`, Q736). The pin bounds the file by the maximum
/// its caller passes (`EstateTerrainXferHandler.cs` 51, 117, 122-123) and
/// that caller's own figure comes from region settings, so a mis-read one
/// would ask for an unbounded buffer with no ceiling over it. Ferroan puts
/// a ceiling over the caller's figure; the bytes an upload assembles are
/// then charged against it as the packets arrive (122-123).
pub const XFER_UPLOAD_MAX_BYTES: &str = "xfer-upload.max-bytes";

/// The largest number of bytes one UDP asset upload may assemble
/// (`asset-xfer.upload-bytes`, Q931). The pin has no ceiling at all:
/// `HandleXferPacket` grows `m_asset.Data` by a `new byte[assetLength +
/// dataLength]` on every datagram whose id matches (`AssetXferUploader.cs`
/// 151-157 at Pin10 `7dbaf74dd6`), and the only thing that stops the growth is
/// the circuit's own datagram cap (`ferroan_protocol::packet::MAX_DATAGRAM`,
/// 4096), which bounds one packet and not the upload, so a viewer that kept
/// sending would grow the region's memory without end. The figure is not
/// invented: it is the ceiling the region already puts on an uploaded asset on
/// the parity route, `viewer_bakes.rs` 58 (`bakes.upload-bytes`, 6,000,000
/// bytes), which the HTTP `NewFileAgentInventory` uploader has to live under
/// anyway, so the UDP route accepts nothing the HTTP route would refuse. A
/// wearable's texture set is orders of magnitude below it. Past the ceiling the
/// datagram's bytes are not stored, the report is made where the bytes are
/// refused and not by a caller, and the upload stays open: what retires it is
/// `asset-xfer.idle-ms` or the agent's departure, the two `asset-xfer.open`
/// names. 169's confirm still goes out — the pin's confirm sits outside every
/// length branch and has no refusal path, and a viewer that is not confirmed
/// waits for ever.
pub const ASSET_XFER_UPLOAD_BYTES: &str = "asset-xfer.upload-bytes";

/// The largest number of uploads one agent may hold open at once
/// (`asset-xfer.open`, Q931). The pin keys `XferUploaders` by transaction id
/// (`AgentAssetsTransactions.cs` 49 at Pin10 `7dbaf74dd6`), and
/// `HandleUDPUploadRequest` 274-276 takes the id the viewer's own
/// `AssetUploadRequest` carried and creates an uploader for it, counting
/// nothing, so a viewer that sent the request with distinct transaction ids and
/// never sent the packets would leave one uploader per id, each holding its own
/// buffer. An uploader leaves only when its transfer completes
/// (`RemoveXferUploader` 136-152, called from the three `Complete*ItemUpdate`
/// methods at 428, 440, 459, 467, 475 and 514) or the agent leaves the region
/// (`AssetTransactionModule.cs` 131-139, called from `Scene.cs` 4096). Ferroan
/// bounds the collection per agent; the bound is well above any number of
/// wearables an editor saves in one sitting. Past it the new upload is refused
/// and reported under this id rather than accepted, and the uploads already
/// open are left as they are.
pub const ASSET_XFER_OPEN: &str = "asset-xfer.open";

/// How long an upload with no traffic is kept, in milliseconds
/// (`asset-xfer.idle-ms`, Q931). The pin's uploader is freed by departure
/// (`AssetTransactionModule.cs` 131-139 at Pin10 `7dbaf74dd6`, called from
/// `Scene.cs` 4096) and by `RemoveXferUploader` (136-152), whose six call sites
/// are all in the completion paths, and by nothing else: the module's three
/// files read a clock only at `AssetXferUploader.cs` 282, inside
/// `if (m_dumpAssetToFile)`, and only to name a dump. A viewer that stopped
/// sending therefore holds its assembled bytes until it departs cleanly or the
/// region stops. Ferroan adds an idle lifetime so it does not: an upload whose
/// last datagram is older than this figure is stale and the caller drops it.
/// The figure is the terrain route's own — `scene_terrain_upload.rs`'s
/// `TERRAIN_UPLOAD_IDLE_MS`, also 120,000, itself the pin's
/// `EstateManagementModule.TerrainUploadIdle`, `TimeSpan.FromMinutes(2)` at
/// 1793 and applied at 1830-1837 — reused so the two routes age the same way.
pub const ASSET_XFER_IDLE_MS: &str = "asset-xfer.idle-ms";

/// The largest number of `(index, texture)` pairs one old asset's text
/// contributes (`asset-xfer.old-textures`, Q931). `ExtractTexturesFromOldData`
/// (`AssetXferUploader.cs` 660-696 at Pin10 `7dbaf74dd6`) walks every line of
/// `m_oldData` (103) — the bytes of the asset the inventory item pointed at
/// before the update, fetched at `AgentAssetsTransactions.cs` 200-202 — and
/// writes one entry per well-formed line into a `Dictionary<int, UUID>` with no
/// ceiling, so how many there are comes from the asset service and not from the
/// upload. The shortest line that yields a pair is 35 bytes — `0 `, a
/// 32-character compact uuid and the newline — so a 6 MB text, the figure
/// `asset-xfer.upload-bytes` puts on an upload and `asset-xfer.old-text-bytes`
/// now puts on the bytes this walk reads, yields 171,428 entries, which is the
/// worst case the two together allow. **This is a bound on retention and not
/// on time.** The pin consults that dictionary for every texture line of the
/// *new* asset at 596, but with `ContainsKey` and `[id]`, which are O(1) on a
/// `Dictionary<int, UUID>`: its own wearable branch is linear in the two texts
/// and its only defect here is that nothing stops the collection growing. The
/// quadratic was Ferroan's — the port held the pairs as a slice and scanned it
/// per line — and the `HashMap` this bound ships with removes it, so what the
/// bound itself buys is the size of the collection and not the cost of the
/// lookup. Ferroan retains the first 256 pairs and reports the total under this
/// id.
///
/// The figure is the pin's own wearable model and not a measurement of it. One
/// avatar wearable names one texture per worn item and
/// `AvatarWearable.MAX_WEARABLES` is 17 (`Source/OpenSim.Framework/AvatarWearable.cs`
/// 75, with `MAX_WEARABLES_PV7` 16 at 72 and `LEGACY_VERSION_MAX_WEARABLES` 15
/// at 68), so 256 is fifteen times the most a wearable's own text can name and
/// no edit an editor saves reaches it. The margin is Ferroan's and is set where
/// a false refusal is dearer than a larger bound: the pairs are consulted only
/// at the index they were read at (596), so a pair past the cap would have its
/// texture asked of the inventory service instead of allowed, and an old asset
/// the agent does not hold is a refusal that costs the resident their save.
pub const ASSET_XFER_OLD_TEXTURES: &str = "asset-xfer.old-textures";

/// Bytes of an old asset's text that the wearable's permission read walks
/// (`asset-xfer.old-text-bytes`, Q931). `asset-xfer.old-textures` bounds what
/// such a text **contributes** — how many `(index, uuid)` pairs it hands the
/// check — and this bounds what it **costs to read**, which are two figures and
/// the pin bounds neither. `ExtractTexturesFromOldData` (`AssetXferUploader.cs`
/// 660-696 at Pin10 `7dbaf74dd6`) decodes all of `m_oldData` (103), splits it on
/// newlines and walks every line, so its cost is the stored asset's length;
/// `m_oldData` is whatever the asset service answered for the item's current
/// asset (`AgentAssetsTransactions.cs` 200-202), and no cap on this route bounds
/// that length. `asset.remote-body` (16 MiB) bounds a hypergrid hop and
/// `http.asset-body` (50,000,000) a bake read, and neither is on it, so a
/// resident who saves an asset many times over could grow the text this parse
/// walks without anything on the route objecting.
///
/// The figure is `asset-xfer.upload-bytes`'s and not a new one, because it
/// answers the same question: the largest asset this route handles. An old asset
/// bigger than the largest asset the route will upload is not one this route
/// replaces, and `asset-xfer.old-textures`'s own arithmetic — 171,428 pairs from a
/// 6 MB text — is what a text at this ceiling yields, so the retention cap's
/// margin is measured against the worst case the parse can now see. The parse
/// stops at the ceiling and reports under this id with the text's true length, so
/// a longer text's `asset-xfer.old-textures` observed value is the pairs in its
/// first 6,000,000 bytes and not the whole text's.
/// `region.landmark-asset-text-bytes` is the same shape on the landmark route:
/// the pin bounds nothing there either, and Ferroan caps the work and not the
/// memory.
pub const ASSET_XFER_OLD_TEXT_BYTES: &str = "asset-xfer.old-text-bytes";

/// Bytes one `/proc/self/status` read may hold for the `osGetSimulatorMemory`
/// pair (`script.memory-status-bytes`, Q545). The pin's
/// `Util.GetPhysicalMemUse` (`Util.cs` 3669-3673 at Pin10) asks the process
/// for its own `WorkingSet64`; Ferroan's Linux reader asks the kernel for the
/// same figure through the `VmRSS` line of the process's own status file —
/// the file `xtask/src/memory.rs`'s sampler reads — and the bound keeps a
/// kernel file that stopped being one from filling memory the working set
/// itself is measuring. The read stops one byte past the bound, so a longer
/// file is refused whole under this id and the call answers no reading, as
/// a host with no reader does. Linux writes about 1.5 KiB; the bound is
/// Ferroan's guard, not the pin's.
pub const SCRIPT_MEMORY_STATUS_BYTES: &str = "script.memory-status-bytes";

/// The largest codestream `cargo xtask sculpt-j2k` reads
/// (`sculpt-j2k.codestream-bytes`, Q140). The command decodes JPEG 2000
/// codestreams from two places outside the process: the pinned checkout's
/// stock `TexturesAssetSet`, and the codestreams its own oracle step wrote
/// into a scratch directory. Neither length is trusted before the bytes are
/// read, so a file's size is checked against this ceiling first and a file
/// over it fails the run. The pin's largest stock texture is 45,583 bytes and
/// the three preset codestreams run to 4,117, so the ceiling sits far above
/// anything the command measures: it refuses a file that grew, and is not a
/// target. No C# counterpart — the pin's `Meshmerizer` hands a sculpt
/// codestream's bytes to CoreJ2K with no length bound of its own — though the
/// oracle project this command runs carries the same 64 MiB figure for its
/// own input.
pub const SCULPT_J2K_CODESTREAM_BYTES: &str = "sculpt-j2k.codestream-bytes";

/// The largest number of stock textures `cargo xtask sculpt-j2k` decodes in
/// one run (`sculpt-j2k.stock-files`, Q140). The pin ships 51 under
/// `TexturesAssetSet`. The command refuses a directory that grew past the
/// ceiling rather than decoding a prefix of it, so a pin that adds textures
/// fails the run instead of silently narrowing the record it commits. No C#
/// counterpart: the pin decodes whatever the asset set holds.
pub const SCULPT_J2K_STOCK_FILES: &str = "sculpt-j2k.stock-files";

/// The largest canvas one codestream may declare, in samples
/// (`sculpt-j2k.canvas-samples`, Q140). `cargo xtask sculpt-j2k` builds
/// `pnj2k`'s limits from the same probe that reports the declared geometry, so
/// that limit refuses nothing on its own and the declared size bounds no
/// allocation at all: a stream declaring a large canvas inside the 64 MiB
/// compressed ceiling would drive the decoder to allocate far more than the
/// ceiling suggests. This ceiling is checked against the probe before the parse
/// allocates, and the decoded plane is the canvas by three or four components,
/// so 16,777,216 samples bounds the allocation at 64 MiB. The row's largest
/// stream is 512x512 and a sculpt map is 64x64. The pin has no counterpart,
/// handing the bytes to CoreJ2K with no ceiling on what they declare, and the
/// oracle now carries the same ceiling at the same point on its side: it reads
/// the SIZ geometry out of the codestream header and refuses before
/// `J2kImage.FromBytes` can allocate, because a ceiling applied to a bitmap the
/// decoder has already produced bounds the tool's own planes and not the
/// allocation that bitmap came from.
pub const SCULPT_J2K_CANVAS_SAMPLES: &str = "sculpt-j2k.canvas-samples";

/// The cache root the live harness resolves for the deterministic Jolt library
/// a `--physics jolt` run overlays (Q153b). A rule rather than a capacity: one
/// value is measured, the root the harness resolved, and the readout reports
/// one value that broke the rule when the resolved root is not an absolute
/// UTF-8 path. `FERROAN_JOLT_NATIVE_CACHE`, then `CARGO_TARGET_DIR`'s parent,
/// then `$XDG_CACHE_HOME` or `$HOME` plus `ferroan/jolt-native`; a value
/// that is set but empty counts as unset, and one that is set and not absolute
/// is refused rather than resolved against the run's working directory, because
/// the recipe writes a 2.7 MB library and a build tree into it and a relative
/// root would put them wherever the harness was started.
pub const LIVE_JOLT_CACHE_ROOT: &str = "live.jolt-cache-root";

/// The bytes the live harness reads from any one file on the Jolt native path
/// (Q153b): the record, the two recipe files the cache key is taken over, a
/// cache entry and the file overlaid over the published region output. 8 MiB,
/// against a recorded library of 2,709,968 bytes, the stock package file's
/// 2,148,976 and an unstripped build's 3,349,616, so every file the path
/// legitimately holds is under it and a substituted or truncated one is
/// refused before its bytes are hashed or retained.
pub const LIVE_JOLT_NATIVE_BYTES: &str = "live.jolt-native-bytes";

/// The bytes the live harness retains from one run of the build recipe, its
/// stdout and stderr together (Q153b). The recipe's own output goes to a log
/// file in the cache directory rather than into a pipe, so nothing here bounds
/// what the build writes and only what the harness reads back to report a
/// failure; 1 MiB is several times the 146-object compile's own output.
pub const LIVE_JOLT_RECIPE_OUTPUT: &str = "live.jolt-recipe-output";

/// Bytes one outbound hypergrid reply may hold — the `link_region` answer a
/// remote grid's gatekeeper returns (`GatekeeperServiceConnector.cs` 73–159 at
/// Pin10) or its `get_region` answer (218–347). The pin parses both at any size
/// within its client's `MaxResponseContentBufferSize` of 250 MiB (`WebUtil.cs`
/// 298); Ferroan bounds each reply's body read at 64 KiB and reports the refusal
/// under this id, so a remote grid cannot make this server buffer an unbounded
/// reply. A refusal answers the contact failure the pin's own buffer overflow
/// answers, the throw `XmlRpcRequest.Send` makes landing in the connector's
/// catch at 101–106 and 243–248. The largest reply `fixtures/hg-baseline/
/// baselines.json` records is 807 bytes, so every captured case is far under the
/// bound. [D249](../../../docs/DECISIONS.md).
pub const HYPERGRID_REPLY_BYTES: &str = "hypergrid.reply-bytes";

/// Seconds one outbound hypergrid DNS lookup may take — the `ResolveDNS` a
/// host-bearing `RegionURI` runs before `GridService` asks the hypergrid linker
/// whether that host is this grid's (`GridService.cs` 543, 601 and 642;
/// `RegionURI.cs` 476–489). The pin gives `Dns.GetHostEntry` no deadline of its
/// own (`Util.cs` 1794), so a resolver that never answers holds the
/// grid-service request open for as long as the operating system's resolver
/// takes; Ferroan bounds the lookup at the same ten seconds the gatekeeper call
/// is bounded at and reports the refusal under this id, so a host a remote grid
/// names cannot hold a request open longer than a link that one starts. The
/// readout's observed value is the elapsed milliseconds. A refusal answers what
/// a failed resolution answers: `ResolveDNS` returns false and all three
/// callers answer null or the empty list, which is the pin's own answer when
/// `GetHostFromDNS` catches the socket exception at 1796–1799. The figure is the
/// pin's own 10 s and not a Ferroan choice, but unlike that deadline it bounds
/// work the pin leaves unbounded, so it carries an id here.
pub const HYPERGRID_DNS_SECONDS: &str = "hypergrid.dns-seconds";

/// Bytes one hypergrid link file may hold, read from a path or fetched from a
/// URI (`HypergridLinker.cs` 692–737 at Pin10). The console's `link-region`
/// takes the argument the operator typed and hands it to
/// `XmlReader.Create(cmdparams[0])` with no bound at all, so a document of any
/// size is parsed and every section of it is linked; Ferroan stops the read at
/// 64 KiB and reports the refusal under this id. A refusal answers what the pin
/// answers when its own reader throws — the exception lands in
/// `LoadXmlLinkFile`'s `catch` at 733, which logs `e.ToString()` and writes
/// nothing to the console — so the bound changes no line an operator sees. The
/// figure is the gatekeeper reply's own (`hypergrid.reply-bytes`), a link file
/// holding one `<Section>` per remote region rather than one reply per link.
/// [D249](../../../docs/DECISIONS.md).
pub const HYPERGRID_LINKFILE_BYTES: &str = "hypergrid.linkfile-bytes";

/// Seconds one hypergrid link file load may take, fetch and parse together
/// (`HypergridLinker.cs` 692–737 at Pin10). The pin's reader has no deadline and
/// its HTTP fetch is `XmlReader.Create`'s own, so a server that accepts the
/// connection and never answers holds the console's worker for as long as the
/// operating system's socket takes; Ferroan bounds the whole load at ten seconds
/// and reports the refusal under this id. Ten seconds is the pin's own figure for
/// the other half of the same path — `WebUtil.GetNewGlobalHttpClient(10000)` at
/// `GatekeeperServiceConnector.cs` 98 — so a hung link file cannot outlast the
/// links it would go on to start. A refusal writes no console line, as a reader
/// that throws does not.
pub const HYPERGRID_LINKFILE_SECONDS: &str = "hypergrid.linkfile-seconds";

/// Sections one hypergrid link file may name (`HypergridLinker.cs` 713–731 at
/// Pin10). The pin links every section it reads, however many a file holds;
/// Ferroan refuses the file whole above 64 and reports the refusal under this
/// id, rather than linking a prefix of it, because a half-applied link file
/// leaves the grid linked to some of an operator's regions with no line on the
/// console to say which — and the pin's own answer for a file it cannot read is
/// nothing linked. The figure is `library.files`, the count of library files one
/// load may read, which bounds the same shape of list from the same kind of
/// configuration. A refusal writes no console line.
pub const HYPERGRID_LINKFILE_ENTRIES: &str = "hypergrid.linkfile-entries";

/// Link-file reads one console may have outstanding at once.
///
/// The pin has one console worker and so no such slot: a read that stalls holds
/// that worker and nothing else. Ferroan's console is async, and a read through
/// `tokio::fs` runs on the runtime's blocking pool, whose `Drop` joins every
/// worker — so one operator's path on a stalled mount would hold server shutdown
/// open past `hypergrid.linkfile-seconds`, the bound that is supposed to end the
/// wait. The read therefore runs on one long-lived worker thread outside the
/// runtime, and a second read that arrives while that thread is still inside an
/// open or a read is refused here rather than queued. The server builds one
/// console, so this is one slot per process in production. A refusal writes no
/// console line, as a reader that throws does not.
pub const HYPERGRID_LINKFILE_IO: &str = "hypergrid.linkfile-io";

/// Characters a money-store id may hold, one `varchar(36)` cell
/// (`money.uuid-chars`, Q38a). Every `balances.user`, every `transactions.UUID`,
/// `sender`, `receiver`, `objectUUID`, `regionHandle`, `regionUUID` and `secure`,
/// every `userinfo.user` and `pass`, and every `totalsales.UUID`, `user` and
/// `objectUUID`. MySQL counts `varchar(n)` in characters and all four money
/// tables are `CHARSET=utf8`, so this counts characters. The pin binds whatever
/// it is given and lets `sql_mode` decide; under the default
/// `STRICT_TRANS_TABLES` an over-length value is an error the manager does not
/// catch, so the call faults either way.
pub const MONEY_UUID_CHARS: &str = "money.uuid-chars";

/// Characters in `transactions.commonName`, `varchar(128)`
/// (`money.common-name-chars`, Q38a). Added at Rev.6 by
/// `UpdateTransactionsTable5` 680–684. No pin counterpart: the pin binds the
/// string it is given.
pub const MONEY_COMMON_NAME_CHARS: &str = "money.common-name-chars";

/// Characters in a money `varchar(255)` cell (`money.text-chars`, Q38a):
/// `transactions.objectName`, added at Rev.8 by
/// `UpdateTransactionsTable7` 751–755, `transactions.description`, and
/// `userinfo.serverurl`, added at Rev.3 by `UpdateUserInfoTable2` 601–609.
pub const MONEY_TEXT_CHARS: &str = "money.text-chars";

/// Characters in `userinfo.avatar`, `varchar(50)` (`money.avatar-chars`, Q38a).
/// `MySQLMoneyManager.cs` 338.
pub const MONEY_AVATAR_CHARS: &str = "money.avatar-chars";

/// Characters in `userinfo.simip`, `varchar(64)` (`money.simip-chars`, Q38a).
/// `MySQLMoneyManager.cs` 337.
pub const MONEY_SIM_IP_CHARS: &str = "money.simip-chars";

/// Rows one `FetchTransaction(string, int, int, uint, uint)` page may return
/// (`money.trans-page-rows`, Q38a). The pin loops `for (int i = 0; i < retNum;
/// i++)` at `MySQLMoneyManager.cs` 1532 and keeps every row it reads, with no
/// cap on `retNum`; its only caller, `MoneyDBService.cs` 443, passes 1.
pub const MONEY_TRANS_PAGE_ROWS: &str = "money.trans-page-rows";

/// Rows one money version step or one `totalsales` rebuild may read into memory
/// (`money.migrate-rows`, Q38a). `UpdateBalancesTable1` 427,
/// `UpdateUserInfoTable1` 537, `UpdateTransactionsTable6` 709,
/// `UpdateTransactionsTable10` 821 and `initTotalSalesTable` 1196 each size a
/// `string[,]` from a `SELECT COUNT(*)` and then read every cell of every row,
/// so the database decides how much one open materialises. Ferroan streams the
/// same rows and refuses the row that would pass this count.
pub const MONEY_MIGRATE_ROWS: &str = "money.migrate-rows";

/// Tiles one region's map upload worker may have in flight at once
/// (`mapupload.busy`, Q675). One drawing per region and no queue is this
/// side's property and not the pin's. `MapImageServiceModule.HandleMaptileRefresh`
/// (`MapImageServiceModule.cs` 169–170 at Pin10) guards on `m_lastrefresh`,
/// but that field is stamped at 188 after the `foreach` (175) and its
/// `UploadMapTile` (179), so the guard measures the time since the last refresh
/// *finished* and never looks at whether a handler is running, and
/// `System.Timers.Timer` with `AutoReset = true` (110–114) raises `Elapsed`
/// again while one is still drawing: a tick that lands during a draw passes the
/// guard and starts a second upload of the same region. Measured, 8 to 9 of
/// 12 guarded fires overlapped. Ferroan's worker holds the one slot instead: a
/// request that arrives while it draws is refused here and reported, never
/// queued. [TB434](../../../docs/tranquillity-bugs/tb434-a-second-map-refresh-starts-while-the-first-is-drawing.md)
/// files the defect and [docs/found/Q675.md](../../../docs/found/Q675.md)
/// carries the measurement. The configured count is the one slot and the
/// observed count is the second request that found it taken.
pub const MAPUPLOAD_BUSY: &str = "mapupload.busy";

/// The largest `RefreshTime` one region's map upload timer may be given
/// (`mapupload.refresh-minutes`, Q675). `MapImageServiceModule.Initialise`
/// computes `m_refreshtime = refreshminutes * 60 * 1000`
/// (`MapImageServiceModule.cs` 108 at Pin10) in unchecked `int` arithmetic, so
/// past 35791 minutes — where the product is 2147460000, the last that fits —
/// it wraps, and the wrapped value does two different things: 35792 minutes
/// wraps to a negative interval and `System.Timers.Timer.Interval` (113) throws
/// `ArgumentException` out of `Initialise`, which the module loader does not
/// catch, while 100000 minutes wraps to a positive 1705032704 that is installed
/// silently as an interval of just under twenty days. Ferroan refuses the whole
/// range instead of reproducing either answer. The configured count is the
/// bound and the observed count is the minutes the configuration asked for.
pub const MAPUPLOAD_REFRESH_MINUTES: &str = "mapupload.refresh-minutes";

/// The entries one region's profile cache holds (`region.profile-cache`, Q860,
/// row P5.107). `UserProfileModule.m_profilesCache`
/// (`UserProfileModule.cs` 59 at Pin10) is an
/// `ExpiringCacheOS<UUID, UserProfileCacheEntry>(60000)`, and that constructor's
/// argument is the purge interval in milliseconds and not a capacity
/// (`ExpiringCacheOS.cs` 55-62): the dictionary is unbounded and keyed by the
/// avatar ids that asked, so a viewer that asks for a thousand avatars'
/// classifieds holds a thousand entries until the five-minute expiry sweeps
/// them. Ferroan caps the entries at 1024 and the text they charge at sixteen
/// mebibytes (`crates/ferroan-region/src/profiles.rs`), and a refused insert
/// caches nothing while the reply still goes out — the pin's cache never gates a
/// reply either, and `ParcelInfoCache` in `crates/ferroan-scene` set the same
/// shape. The configured count is the bound and the observed count is the entry
/// the insert would have added.
pub const REGION_PROFILE_CACHE: &str = "region.profile-cache";

/// Viewers one cached avatar may hold in `ClientsWaitingProps`
/// (`region.avatar-profile-waiters`, Q921).
/// `UserProfileModule.RequestAvatarProperties` (1685-1701) adds the asking
/// client to the entry's `HashSet<IClientAPI>` and refuses a client the set
/// already holds (1689-1690), so the set grows by one per *distinct* viewer that
/// asks about an avatar no worker has answered yet, and `ProcessRequest` (165-167)
/// empties it when the answer lands. Nothing caps it: the entry lives
/// `PROFILECACHEEXPIRE` from its last `AddOrUpdate`, the pin's cache has no entry
/// cap either, and a viewer that asks about an absent avatar and never comes back
/// leaves its id there for five minutes. Ferroan bounds the list at eight
/// (`MAX_PROFILE_WAITERS` in `crates/ferroan-region/src/profiles.rs`) and refuses
/// the ninth with a readout: that viewer's (169) sends nothing, exactly as 1690
/// sends nothing for a viewer already waiting, and its next ask re-enters the
/// path rather than finding its id in a list it can never drain. The configured
/// count is the bound and the observed count is the list length the ninth ask
/// would have made. The eight is a region's own worth of profile pages: the
/// avatars one region holds are bounded by its agent capacity, a viewer that
/// finds its id already in the list is refused as 1690 refuses it, and the cost
/// of the cap is a repeat ask and not a missing page.
pub const REGION_AVATAR_PROFILE_WAITERS: &str = "region.avatar-profile-waiters";

/// Resident profile fetches one region may have in flight
/// (`region.avatar-profile-fetches`, Q921).
/// The pin runs **one** worker per region: `RequestAvatarProperties` (1706-1745)
/// pushes an `AsyncPropsRequest` onto a `ConcurrentStack` and raises
/// `ProcessLocalRequests` or `ProcessHGRequests` only while its `Monitor.TryEnter`
/// and running flag leave it the one raiser (82-110, 1712-1726), and the worker
/// drains the whole stack before it clears the flag. So at most one
/// `avatar_properties_request` is outstanding per region at the pin, however many
/// viewers ask. Ferroan has no queue and no worker of its own: the fetch is the
/// `SceneAnswer::wait` future the circuit's own spawned task drives
/// (`circuit_avatar_properties.rs` 137-162), bounded at four per circuit by
/// `client.avatar-properties` and at nothing per region by that alone. This is
/// the region's half of the pin's one, `MAX_PROFILE_FETCHES` in
/// `crates/ferroan-region/src/avatar_properties.rs`, and a (169) that finds it
/// full is refused before its id joins a waiting list — it answers nothing, the
/// viewer hears no (171), and the next ask re-enters the path. The configured
/// count is the bound and the observed count is the in-flight number the refused
/// ask would have made. Eight is two circuits' worth of the client's own four,
/// which is the most a region's arrival burst asks for at once; the pin's figure
/// is one and a region that asks it for more is a divergence recorded in
/// `docs/found/Q921.md`.
pub const REGION_AVATAR_PROFILE_FETCHES: &str = "region.avatar-profile-fetches";

/// Distinct classified ids one region may hold in the classifieds books
/// (`region.classified-interest`, Q921).
/// `UserProfileModule` carries a pair of dictionaries for the classified ads
/// (`UserProfileModule.cs` 57-58 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`,
/// commented 54-56): `m_classifiedCache`, a classified id to the avatar it was
/// listed for, and `m_classifiedInterest`, a classified id to how many times
/// that avatar's classifieds list has been read since. The classifieds-list
/// handler writes both — `ClassifiedsRequest`, registered at 433 as the generic
/// `avatarclassifiedsrequest` handler and answering with the (42), at 533-542
/// from a cached list and 585-594 from a service answer — and the (43) drains
/// one id at 614-628: the interest comes down one and the id leaves both
/// dictionaries at zero. Nothing else removes an id and nothing caps either
/// dictionary, so an id a viewer was shown and never clicked stays for the life
/// of the region. Ferroan caps the pair at 1024, the profile cache's own entry
/// cap (`MAX_CLASSIFIED_IDS` in `crates/ferroan-region/src/profiles.rs`), and
/// the thousand-and-first id is not tracked: a (43) for it finds no book entry,
/// so 611's `target` stays the asker and the reply is the asker's own
/// classified, or none — which is the pin's own answer for an id the books never
/// saw, and not a wrong record. The configured count is the bound and the
/// observed count is the book length the note would have made. A region holding
/// more distinct classified ids than avatars is holding ids nobody asked about
/// twice, so the cache's figure is the honest one for the pair.
pub const REGION_CLASSIFIED_INTEREST: &str = "region.classified-interest";

/// The largest one profile service reply Ferroan reads
/// (`region.profile-reply-bytes`, Q860, row P5.107).
/// `WebUtil.ServiceOSDRequest` (`WebUtil.cs` 654-664 at Pin10) reads the whole
/// body through a thirty-second cancellation source and caps nothing, so a
/// service that answers a megabyte costs the region a megabyte per request. The
/// bound is the one the profiles service itself puts on a request body
/// (`ferroan_services::profiles::wire::MAX_RPC_BODY_BYTES`), which is the size a
/// well-formed answer to one of its own methods can reach; a body past it is
/// refused and the caller answers the pin's empty reply for a failed call. The
/// configured count is the bound, and the observed count is the running total at
/// the chunk that crossed it — the read stops there, so that total is the body's
/// length up to that point and not necessarily its whole length.
pub const REGION_PROFILE_REPLY_BYTES: &str = "region.profile-reply-bytes";

/// The redirects one profile service call may follow
/// (`region.profile-redirects`, Q860, row P5.107).
/// `WebUtil`'s shared handler sets `AllowAutoRedirect = true` and
/// `MaxAutomaticRedirections = 10` (`WebUtil.cs` 213-214 at Pin10), and that is
/// the handler `PostToService`'s client runs on (601 into 278-285), so a
/// configured `ProfileServiceURL` that answers a redirect to the profile route is
/// followed there with the POST and its body. Ferroan runs the same ceiling
/// (`PROFILE_REDIRECTS` in `crates/ferroan-region/src/profiles.rs`); a chain past
/// it is refused, reported here and answered with the pin's empty reply for a
/// failed call. The configured count is the ceiling and the observed count is the
/// hop the ceiling refused.
pub const REGION_PROFILE_REDIRECTS: &str = "region.profile-redirects";

/// The hop of a profile service redirect chain that leaves TLS
/// (`region.profile-redirect-scheme`, Q860, row P5.107).
/// `WebUtil`'s shared handler sets `AllowAutoRedirect = true` and
/// `MaxAutomaticRedirections = 10` (`WebUtil.cs` 213-214 at Pin10), and the
/// runtime behind it refuses a hop whose `Location` leaves HTTPS for a scheme
/// that is not HTTPS. `tools/profiles-oracle redirects` drives
/// `WebUtil.PostToService` against a secure source answering a 307 to a cleartext
/// destination at Pin10 on .NET 10.0.15 and records the cleartext destination
/// receiving nothing while the caller is handed the 307 back, whose
/// `EnsureSuccessStatusCode` (652) then throws into the `catch` at 659; the same
/// run records an ordinary hop, an upgrade and a same-scheme hop all followed, so
/// the rule is the change of scheme and not the start. Ferroan runs the rule
/// (`profile_redirects` in `crates/ferroan-region/src/profiles.rs`) and reports
/// here under the convention `docs/LIMITS.md` names for a rule rather than a
/// capacity: the hops measured and the one that broke it. A refused hop is
/// stopped, so the caller is handed the 3xx exactly as the pin hands it back and
/// the call answers the pin's empty reply for a failed call; without the rule the
/// POST — which for a (176) or a (178) read carries the requester's and the
/// target's ids — would reach the cleartext destination.
pub const REGION_PROFILE_REDIRECT_SCHEME: &str = "region.profile-redirect-scheme";

/// The distinct ids the attach comparator's token maps register in all three
/// together (Q571g): a capture read past the bound is refused rather than read
/// to the end. The capture is already bounded at `capture.file-bytes`, but that
/// bound is on bytes and the maps are keyed by the ids a datagram carries, so
/// the smallest datagram the format allows is what would otherwise size them.
/// The configured count is the bound and the observed count is the ids the
/// capture registered when the check ran.
pub const LIVE_ATTACH_TOKENS: &str = "live.attach-tokens";

/// The largest one `Zipped` element may inflate to (Q923): the cap's envelope,
/// which `MaterialsModule.ZDecompressBytesToOsd` (805-813 at Pin10
/// `7dbaf74dd6`) decompresses straight into a `MemoryStream` with no bound at
/// all, so a few hundred compressed bytes carry a gigabyte of LLSD. The bound is
/// on the **inflated** size and not on the compressed one, and it is checked
/// before a single LLSD node exists; a hit refuses the request, which the pin's
/// own decompress `catch` answers with HTTP 400 (534-539, 718-723). The
/// configured value is the byte cap and the observed value is the compressed
/// length the element carried, the two numbers that say whether the payload was
/// large or merely dense.
pub const MATERIALS_ZIPPED_BYTES: &str = "materials.zipped-bytes";

/// The most material ids one `RenderMaterials` POST may name (Q923): the pin's
/// `RenderMaterialsPostCap` (498-531 at Pin10 `7dbaf74dd6`) loops over whatever
/// the viewer sent with no count in sight, and every element is a dictionary
/// lookup and a seventeen-key encode. `[Materials] MaxMaterialsPerTransaction`
/// (58, read at 78) is published as a simulator feature and never compared
/// against anything, so the pin has no count bound to reproduce; this is the
/// bound AGENTS.md §6 asks for instead. A hit refuses the whole request rather
/// than answering the first N ids, because a short reply would tell the viewer
/// its materials were absent.
pub const MATERIALS_REQUEST_IDS: &str = "materials.request-ids";

/// The most distinct `osmaterial` assets one region start reads into the
/// materials store (Q923): `EventManager_OnObjectAddedToScene` (212-219 at Pin10
/// `7dbaf74dd6`) walks every part of every group the scene admits and
/// `GetStoredMaterialInFace` (377-435) fetches the asset each face's
/// `MaterialID` names, so the count is whatever the region's stored objects
/// reference. The pin counts nothing and blocks its scene-load thread for every
/// fetch; here the start would block too, so this pass stops fetching at this
/// many distinct ids and also runs under a wall-time ceiling, and a hit on either
/// ends the pass rather than failing the start — a region that comes up with
/// fewer legacy materials is degraded, and one that never comes up is not.
///
/// **The ids past the bound are deferred, not dropped.** An earlier reading of
/// this figure ended the walk's collection with it, so a region holding two
/// hundred and fifty six references whose assets were absent or slow lost the
/// two hundred and fifty seventh for the life of the region: the review at
/// `codex-review-auto-20261231-0056.md` put the recorded face's asset in place
/// behind two hundred and fifty six dead references and it appeared in neither
/// reply. The walk now collects to `MATERIALS_TRACKED_IDS` and this figure
/// bounds only what one pass fetches; what the pass leaves is carried on the
/// capability's outstanding list and worked on by the next read, under
/// `MATERIALS_CONTINUATION_FILL`. The configured value is this pass's bound and
/// the observed value is the number of distinct ids still outstanding when the
/// pass ended, which is the count the next read inherits and not the count the
/// walk named.
pub const MATERIALS_STARTUP_ASSETS: &str = "materials.startup-assets";

/// The most `{ID, Material}` elements one part's `OpenSim`/`Materials`
/// dictionary attribute contributes to the store (Q923): `GetLegacyStoredMaterialsInPart`
/// (269-334 at Pin10 `7dbaf74dd6`) walks `foreach (OSD elemOsd in matsArr)` with
/// no count, and the attribute is a `DynAttrs` document that came out of a
/// database column or an OAR member, so its length is outside input and nothing
/// in the pin bounds it. Every element is a dictionary lookup and a
/// `FaceMaterial` decode under the `materialslock`, and it runs before the face
/// walk at 352, so a part carrying a thousand of them would hold that lock a
/// thousand times before the first face is read. The bound is per part, and a
/// hit stops the read and not the walk: the elements past it are not adopted and
/// not written anywhere, so the next start reaches the same cut. The configured
/// value is the cap and the observed value is the length of the array the
/// attribute held, which says whether one part carried more than the cap or the
/// cap is simply too small for the region's archives.
pub const MATERIALS_LEGACY_ENTRIES: &str = "materials.legacy-entries";

/// The most material ids the parts admitted since the last drain may leave for
/// the capability to resolve (Q923): the depth of `StoredScene`'s pending queue
/// (`crates/ferroan-scene/src/stored_scene.rs`).
///
/// A Ferroan bound and not a port. The pin raises `OnObjectAddedToScene` on the
/// scene-load thread (`Scene.cs` 2843 at Pin10 `7dbaf74dd6`) and
/// `MaterialsModule` fetches every asset each new part names before the next
/// part arrives, so the pin holds no queue: it holds the work, and a resident
/// rezzing faster than the asset service answers slows their own rez down.
/// Ferroan admits on the frame thread and fetches on the region's tokio side, so
/// the ids have to wait for something and what waits is bounded here rather than
/// by however many objects arrive in a second. The queue dedups, so the figure
/// counts distinct ids and not queue entries.
///
/// A hit reports `drop_bound` and the admission stands: the alternative is
/// refusing a rez over a material the viewer can ask for again on its next read,
/// and the id is simply not resolved until one does. The configured value is the
/// depth and the observed value is how many ids the queue would have held, which
/// says whether one burst outgrew it or the capability is not draining.
pub const MATERIALS_PENDING_ADMISSIONS: &str = "materials.pending-admissions";

/// The most distinct material ids the capability carries between reads (Q923):
/// the count the region start collects before its fetch bound and the length of
/// the outstanding list it works through on each later read
/// (`crates/ferroan-region/src/materials.rs`).
///
/// The pin counts nothing: `GetStoredMaterialsInPart` (339-372 at Pin10
/// `7dbaf74dd6`) walks every part of every group the scene admits and 392
/// attempts the lookup for each id it meets, so a region whose stored objects
/// reference a hundred thousand materials reads a hundred thousand assets before
/// it answers its first request. AGENTS.md §6 asks for the figure instead, and
/// it bounds two things at once: the ids the start's walk keeps, and the ids the
/// continuation carries until an asset answers. Past the first, an id is dropped
/// and named in the readout; past the second, the admission stands and the id
/// waits behind one the capability can still reach.
///
/// The configured value is the bound and the observed value is the count that
/// crossed it, which is either the number of distinct ids the region's stored
/// objects reference or the size of a backlog the asset service is not answering.
pub const MATERIALS_TRACKED_IDS: &str = "materials.tracked-ids";

/// How many times the capability fetches one outstanding material id before it
/// gives up on it (Q923) (`crates/ferroan-region/src/materials.rs`).
///
/// AGENTS.md §6 names retries among the sizes to bound, and the continuation is
/// a retry: an id the asset service refused once is refused again on the next
/// read, and without a figure a region holding one thousand dead references
/// spends a thousand fetches on every request forever. The pin has no such
/// figure because it has no such loop — 392 attempts the lookup once, on the
/// scene-load thread, and 396 returns from that face on a miss, so a material
/// whose asset is absent is absent for the life of the region rather than
/// re-asked about.
///
/// The configured value is the attempt count and the observed value is the count
/// the id reached, so a readout says an asset was asked for as many times as the
/// figure allows and then dropped. Giving up is not a refusal: the id leaves the
/// outstanding list, the store answers the empty document for it as it did
/// before, and a later restart reads it again from the parts.
pub const MATERIALS_TRACK_ATTEMPTS: &str = "materials.track-attempts";

/// The wall time one capability read may spend resolving outstanding material
/// ids (Q923) (`crates/ferroan-region/src/materials.rs`).
///
/// The count bound beside this one is not enough on its own: every fetch carries
/// its own thirty-second timeout (`crates/ferroan-region/src/remote_asset.rs`
/// 104), so a thousand outstanding ids against an asset service that accepts and
/// never answers is a request that hangs for hours. The ceiling is checked
/// between fetches and not inside one, so the worst case is the ceiling plus that
/// one in-flight timeout, and the ids it leaves are carried to the next read
/// rather than dropped — the same way `MATERIALS_STARTUP_ASSETS` carries the ids
/// its own ceiling leaves, which is what makes that figure the end of a pass and
/// not of the region's chance.
///
/// The configured value is the ceiling in milliseconds and the observed value is
/// the elapsed time that crossed it, so a hit says either that the asset service
/// is slow or that the region is carrying a backlog. The two are told apart by
/// the length of the list the next read inherits, which is the count
/// `MATERIALS_TRACKED_IDS` bounds and reports.
pub const MATERIALS_CONTINUATION_FILL: &str = "materials.continuation-fill";
