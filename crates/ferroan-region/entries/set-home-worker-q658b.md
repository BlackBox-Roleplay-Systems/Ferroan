### Set-home worker

The set-home worker (`set_home_drive.rs`, Q658b) drains the channel the frame's
`TerrainFrame::set_home` fills: one job is one admitted
`SetStartLocationRequest` (packet 324), carrying the agent, the parcel the frame
found (owner, group and the region's own id), the telehub answer, and the
position and look-at the packet carried. The pin runs
`LandManagementModule.ClientOnSetHome` (`LandManagementModule.cs` 2646–2696 at
Pin10 `7dbaf74dd6`) to completion on the packet's own handler thread; Ferroan's
frame thread does no I/O (D6), so the frame freezes what it can read locally and
hands the rest over. What the worker makes is the three reads the pin makes
inside the handler and the frame cannot: the group powers at 2657, over
`GroupsModule.GetMembershipData` (`Addons/OpenSim.Addons.Groups/GroupsModule.cs`
926–931, the rows `LLClientView.RefreshGroupMembership` 13198–13239 filled the
client's powers dictionary from at login), the locality read at 2664
(`IsLocalGridUser`, `UserManagementModule.cs` 1312–1335) and the universal user
identifier at 2675 (`GetUserUUI` 968–987); then the write at 2684 through
`GridUserClient::set_home` (`GridUserServicesConnector.cs` 128–137), and the
alert the outcome owes back through `TerrainFrame::set_home_alert` to the one
viewer who asked. The decision is **not** here: `set_home_step` and
`set_home_written` in ferroan-scene are the pin's handler, and this worker only
answers the facts they are handed, so the two halves cannot drift.

Two of the pin's reads are collapsed the way its caches made them. The account
is read **once** and answers both `IsLocalGridUser` (1326) and `GetUser` (1024),
because the pin's second call is free — `AddUser` (1331) caches the row under
`account.PrincipalID` — and Ferroan has no such cache; the group powers are read
from the group service the dictionary came from, because Ferroan has no
`RefreshGroupMembership` cache either. Both are made in the pin's line order,
2657 before 2664, so the account read is made for every admitted request,
including one the chain refuses. The identifier is the one read that is *not*
made unconditionally: the pin asks `GetUserUUI` inside the allow branch (2675),
and there the answer costs a service call the pin's cache made free, so
`set_home_chain` runs first and the identifier is read only where the pin reads
it. A failed service call is logged and read as the pin's own empty answer —
zero powers, no account row, an unknown user — so the chain then speaks the
string the pin speaks for that answer, and no refusal Ferroan invented comes out
of a call that failed.

The queue's depth is a bound and reports as one:
[`region.set-home-jobs`](../../../docs/limits/region.set-home-jobs.md), 16 jobs,
`SET_HOME_JOBS` in `crates/ferroan-scene/src/frame.rs`. A viewer's packet 324
fills it, one job per admitted request, so its depth is decided from outside.
The frame reserves the slot after the two parcel reads that can refuse, so a
request the pin turns away spends none, and the seventeenth is answered
`"Set Home request failed."` — 2691's string, the one refusal in this handler
the pin never has to decide because it has no queue — and reported through
`ferroan-diag` with the count the queue would hold had the request been
admitted. The inbox frees the slot as it takes the job, so the bound counts
requests accepted and untaken and not jobs buffered. A closed queue — no worker
holds the receiver, or the inbox was already taken at startup — is **not** that
bound and no queue depth was measured for it, so the admitted request is dropped
with its own `tracing::error!` instead of borrowing the id and an invented
observed value, as `region.item-delete-jobs` and `region.take-jobs` record for
the same arm of their queues. `startup.rs` spawns one task per region from
`TerrainFrame::set_home_inbox` and aborts it in both shutdown cascades beside
the buy worker; a home write in flight is abandoned the way the pin's
synchronous call would die with the process, and the viewer it was answering is
told nothing.