# Physics-sit oracle

The companion to Q199a (P3.79a) that records the physics sit host from the pin's
own C#, so `PhysicsSit`'s two refusals and `PhysicsSitResponse`'s composition
have a consumer checked against figures the port never computed. The frame's
tests compare a Ferroan constant against that same constant, which proves the
host is self-consistent and nothing else; the pin's `[Jolt] PhysicsSit` gate,
its off-thread dispatch and its completion pass are what the row is about, and
only a recording of the pin's own run can say Ferroan's answer is the right one.

What it does, and where each piece comes from:

- **The real path.** A `SceneHelpers` test scene on BasicPhysics — the
  composition runs no native, as the row says, and the Jolt module's own `Sit`
  is pinned elsewhere — with a real presence, a real `TestClient` and a real
  part. `PhysicsSitResponse` is called directly with the status the sit ray
  answers, which is the seam the row names: `JoltScene.SitAvatar` (2481–2490 at
  Pin10) gates on `_joltConfig.PhysicsSit`, hands `new JoltSitAvatar(this).Sit(…)`
  to `Util.FireAndForget` and returns 1 at once, so core's half of the exchange
  is what this records. `PhysicsSit` and `HandleAgentRequestSit` are driven for
  the two refusals.
- **The alerts are captured, not typed.** `TestClient` overrides both senders
  and raises `OnReceivedAlertMessage` / `OnReceivedAgentAlertMessage` with the
  caller's text (`Mock/TestClient.cs` 70–71, 916–924), so the event that fired
  names the packet the real sender writes — the `AlertMessagePacket` of 3188 or
  the `AgentAlertMessagePacket` of 3239 — and the bytes are the pin's own
  serializer over the captured text, `Util.StringToBytes256` (`Util.cs`
  2880–2883). The agent-alert sender prepends its `/` before that same builder
  (3236–3237), which the override never reaches, so that row's byte column is
  one byte short of the wire field and the fixture's header says so; the rule
  that adds it is pinned by `fixtures/alert-bytes` and is not restated here.
- **The no-actor branch needs a child.** `PhysicsShapeType`'s setter replaces a
  `none` value with the default on a root (1943–1944), so the refusal case takes
  a linkset child, sets it to `PhysShapeType.none`
  (`ExtraPhysicsData.cs` 30–37) and clears its `PhysActor`, which is the state
  3681–3685 reads.
- **Every case gets its own object UUIDs.** `CreateSceneObject` builds the
  group UUID from the tail it is handed (`SceneHelpers.cs` 720) and
  `SceneGraph.AddSceneObject` refuses a group whose UUID the scene already holds
  (458–463) without attaching it, so a tail shared between cases leaves every
  later linkset's parts with no LocalId at all and `PhysicsSitResponse` takes
  its null-part return (3727–3729). That fault is invisible in the rows it
  writes — they look like refusals — so the UUID tails step by four per case and
  the program's own comment carries the citation.
- **Read-back inputs.** Every figure is read off the pin's objects after the
  call, never echoed from the case: the seat offset is `sp.OffsetPosition`, the
  rotation `sp.Rotation`, the world position `sp.AbsolutePosition` (the seated
  getter), the occupancy `part.GetSittingAvatarsCount()`, and the two actors
  `sp.PhysicsActor` (3738) and `part.PhysActor` (3681). The one figure the
  recording cannot carry absolutely is the seat's LocalId, which `Scene`
  allocates from a random start (`Scene.cs` 870); 3750's assignment is recorded
  as a relation instead.
- **The grid.** Twelve cases: the four statuses `JoltSitAvatar` answers
  (`JoltSitAvatar.cs` 39–44) over a root and over a linkset child, whose rows pin
  the child's composition (3757–3759) — the child carries a 90° pitch on its
  `RotationOffset` and `0.5 0 0` on its `OffsetPosition`, so the callback's
  `0 0 0.5` is turned onto −y and gains the part's own `0.5` back on x, and
  `m_bodyRot` (3775) is the pitch and not the callback's identity. An identity
  child would answer the callback's own figures for every one of those, so a host
  that skipped the child's half would still match the row; the pitch is what stops
  that. The part the callback names is gone (3727–3729); both halves of
  3681–3692, a `none` shape with no actor and every other shape with no actor;
  and the manual sit a scripted-sit-only part refuses (3579–3583), the other
  refusal, with the same words and no leading space.

Run it with `cargo xtask physics-sit generate` (writes
`fixtures/physics-sit/responses.txt`) or `cargo xtask physics-sit verify`
(compares against the committed file; the header names the pin revision, so a
pin move fails the gate until someone re-runs and confirms the figures). CI
runs `verify` in the `scenarios_parcel` job beside the other scene oracles. The
build needs `FERROAN_REF` at the reference checkouts root and compiles the pin's
`OpenSim.Tests.Common` — no source is copied into the repository.

The compare is Rust against C# (D150). Nothing here runs Ferroan and no Ferroan
round trip is a fixture.