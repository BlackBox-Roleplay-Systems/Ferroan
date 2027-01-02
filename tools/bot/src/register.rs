// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! One row per live scenario.
//!
//! `cargo xtask live` reads the row for flag parsing, help text, the Ferroan
//! allow-list, the parcel seed, the Docker policy and which comparison runs.
//! The bot reads the same row for the scenario it executes. A new scenario
//! adds a row here.

use std::sync::OnceLock;

/// Which `grid` / `--region ferroan` / `--physics basicphysics` shapes parse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flags {
    /// Any combination is a run. `--running` is usage.
    Any,
    /// `assets`: `--running` alone keeps the services up. Other shapes are runs.
    Assets,
    /// `grid --physics basicphysics`, and not `--region ferroan`.
    Pin8,
    /// The Pin8 shape, or `grid --region ferroan` with or without basicphysics.
    /// `--region ferroan` without `grid` is usage.
    Pin8OrFerroan,
    /// The Pin8 shape, or `grid --region ferroan` without basicphysics.
    /// `parcel-timing` and `parcel-properties` use this.
    ParcelTiming,
    /// `grid --physics basicphysics`, with or without `--region ferroan`.
    /// The neighbour stays C#.
    ChildView,
    /// `grid --physics basicphysics`, and not `--region ferroan`.
    /// Home stays C#. The neighbour is Ferroan.
    ChildMirror,
    /// `grid --physics basicphysics`, with or without `--region ferroan`.
    /// The neighbour stays C#. `object-cross` uses this: the Pin8 capture, or
    /// a Ferroan home that sends the linkset to the C# neighbour and takes it
    /// back when the neighbour sends it home (Q78).
    CrossOut,
}

/// Whether `grid --region ferroan` may run this scenario.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ferroan {
    /// Allowed. `ord` is the place in the refusal sentence.
    Allow(u8),
    /// Required. The string is the error when the region is C#.
    Require(u8, &'static str),
    Deny,
}

impl Ferroan {
    const fn ord(self) -> u8 {
        match self {
            Ferroan::Allow(ord) | Ferroan::Require(ord, _) => ord,
            Ferroan::Deny => 0,
        }
    }

    pub const fn require_message(self) -> Option<&'static str> {
        match self {
            Ferroan::Require(_, message) => Some(message),
            Ferroan::Allow(_) | Ferroan::Deny => None,
        }
    }
}

/// What the bot executes for this name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bot {
    Login,
    Walk,
    Chat,
    Build,
    Teleport,
    /// A server-initiated teleport the bot rides without asking: home to the
    /// neighbour, a within-region leg there, and the cross back (Q482c).
    ScriptTeleport,
    Texture,
    Inventory,
    All,
    Assets,
    Caps,
    Neighbour,
    Hop,
    Roots,
    Uploads,
    ObjectCross,
    /// The attachment module's six client packets, then a second login whose
    /// arrival walk rezzes what the first left worn (Q571g).
    Attach,
    SeatedCross,
    /// One rider sits on the seeded sit-target prim; no crossing.
    SeatedSit,
    PrimArrival,
    MaterialOverride,
    ObjectProperties,
    ObjectCulling,
    ObjectCullingEdge,
    RezPrim,
    RezRay,
    EditTransform,
    EditLinkset,
    /// A non-owner refused a move and a take-copy, then the owner allowed both.
    PermDeny,
    /// Q830: a step, a ramp, a wall and a raised landing rezzed away from the
    /// arrival, walked on a fixed input script, and deleted again - with the
    /// watching circuit's pose samples written to one file per side.
    PhysicsCourse,
    /// Two boxes rezzed, both marked temporary through `ObjectFlagUpdate` and
    /// the second's flag taken off again, with a second viewer recording its own
    /// kill of the first: Q892's live half of Q849's sweep.
    TempObjects,
    Stored(Stored),
    /// Cached probes, then one `RequestMultipleObjects` for those local ids.
    Probes,
    Avatars,
    Animations,
    /// Wearables, the cached-texture query and the two-stage bake upload.
    Bakes,
    /// One `AgentSetAppearance` post of the fixture's baked entry, with the
    /// second bot watching the rebroadcast of the stored look.
    SetAppearance,
    /// One `ActivateGroup` post for the seeded group, with the second bot
    /// watching the title change on the poster's avatar: Q758's two-bot
    /// clause on both servers.
    GroupActivate,
    ChildView,
    /// The child-view observation, then a teleport over the open child and back.
    ChildTeleport,
    ParcelTiming,
    ParcelProperties,
    ParcelOverlay,
    ParcelHide,
    Limits,
    Report,
    Ferrobot,
    /// Q922. The first hour, walked one step at a time on one server.
    FirstHour,
    /// Q893. The script door on `osLocalTeleportAgent`, on a region whose land
    /// refuses the account. Two rows share this variant and the one that
    /// distinguishes them is the scenario name, which selects the parcel seed
    /// the region installed and the geometry the script asks for: one row has a
    /// free neighbour to narrow into and the other has none.
    LocalTeleport,
}

/// Stored-prim viewer runs. The harness compares the capture afterwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stored {
    Capture,
    Handoff,
    Load,
}

/// What the grid harness compares after the bot returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compare {
    Login,
    ParcelTiming,
    ParcelProperties,
    ObjectCross,
    /// A C# run writes `attach/attach.json` under the run directory. A Ferroan
    /// run builds the same document from its own capture and requires the two
    /// to compare equal under `attach_capture`'s own reading: every `12` taken
    /// apart into its object blocks and compared per object, so the division
    /// over the messages and their lengths are not compared; the exact repeats
    /// of the `12` and the `16` left out of both sides, and the `counts`
    /// readout not part of what it compares.
    Attach,
    SeatedCross,
    /// A C# run finishes the seeded sit-target capture in
    /// `fixtures/seeded-sit/`. The Ferroan-against-capture comparison is the
    /// `ferroan-scene` test that reads that capture.
    SeatedSit,
    PrimCapture,
    PrimCompressed,
    PrimProbes,
    PrimArrival,
    MaterialOverride,
    ObjectProperties,
    ObjectCulling,
    ObjectCullingEdge,
    RezPrim,
    RezRay,
    EditTransform,
    EditLinkset,
    /// Both runs check the refusals and the owner's control. A Ferroan run
    /// compares both circuits with the C# capture in `fixtures/perm-deny/`.
    PermDeny,
    Report,
    Ferrobot,
    /// Ferroan prints the proxy report. C# finishes the capture.
    Proxy,
    TwoRoots,
    Avatars,
    /// A Ferroan run compares the walker's `AvatarAnimation` bytes with the
    /// C# capture in `fixtures/animations/`. A C# run finishes the capture.
    Animations,
    /// A Ferroan run compares the two avatars' full updates, appearances,
    /// kills and `AvatarAnimation` with the C# capture in
    /// `fixtures/parcel-hide/`. A C# run finishes the capture.
    ParcelHide,
    /// A Ferroan run compares the wearables and cached-texture replies and
    /// the bake upload exchanges with the C# capture in `fixtures/bakes/`.
    /// A C# run writes that capture.
    Bakes,
    /// A Ferroan run compares the walker's `AgentSetAppearance` post and the
    /// rebroadcast `AvatarAppearance` with the `set_appearance` section of
    /// `fixtures/viewer-bakes/cases.json`. A C# run finishes the capture.
    SetAppearance,
    /// Both runs check the poster's (387), the membership rows on the poster's
    /// own event queue and the watcher's title line in the bot itself, against
    /// the seeded group. A Ferroan run also compares the login capture; a C# run
    /// finishes the capture, as [`Compare::Region`] does.
    GroupActivate,
    Chat,
    Teleport,
    Neighbour,
    /// A Ferroan run compares the three server-initiated legs with the C#
    /// capture in `fixtures/script-teleport/`. A C# run writes that capture.
    ScriptTeleport,
    /// A Ferroan run compares the login replies. A C# run finishes the capture.
    /// Walk, texture, inventory, assets and caps use this.
    Region,
    /// A C# run finishes the capture, as [`Compare::Region`] does on C#.
    /// Build and `all` accept a Ferroan target. A Ferroan finish with no
    /// child observation does not inherit the login compare. Store-handoff,
    /// prim-load and the parcel overlays still deny it. Child-view uses it too.
    Finish,
    /// Q892. A C# run judges its own recording and writes the judgement into
    /// the run directory, from where it is copied to
    /// `fixtures/temp-objects-live/`. A Ferroan run judges its own and requires
    /// the two judgements to agree, so the elapsed milliseconds, the local ids
    /// and the object uuids are in neither file: a window is a window, not a
    /// timestamp.
    TempObjects,
    /// Q922. The run leg reads its own recording back, checks the side it claims
    /// and reports the verdict counts. It writes no table: a run has no second
    /// side to put beside the first, and one column of a two-column table is not
    /// the brief's table. `live compare first-hour` runs both sides, judges the
    /// two recordings together against `fixtures/first-hour/gaps.txt` and
    /// `fixtures/first-hour/untried.txt`, and only then writes
    /// `first-hour-table.txt` into the run directory.
    FirstHour,
    /// Q893. Each side records what its own region did to the one avatar a
    /// script tried to move: the position before, the position after, the position
    /// the region's own update blocks observed, the first of those blocks read
    /// again at or after the script's answer line, whether a `TeleportLocal`
    /// packet went out, and what the script said. A run judges nothing on its own,
    /// because one column of a two-column comparison is not a comparison: the two
    /// recordings meet in `live compare script-teleport-narrow`, and that verdict
    /// is a function of the pair and not of the order the pair is given in.
    /// `script-teleport-refuse` keeps its recording and has no pair to meet it,
    /// the pinned region refusing that login, so its `live compare` names the side
    /// that cannot exist and the reason and offers no verdict.
    LocalTeleport,
}

/// Parcel overlay installed on the home region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seed {
    Empty,
    Multi,
    Lone,
    Legacy,
    /// West half visible, east half `SeeAVs` off. `fixtures/regionstore/hide.sql`.
    Hide,
    /// A west parcel whose `LandFlags` carry `ParcelFlags.UseBanList` and whose
    /// `landaccesslist` bans the chat account, beside an east parcel that refuses
    /// nobody. `fixtures/regionstore/ban-neighbour.sql`.
    BanNeighbour,
    /// One parcel over all 4096 cells, carrying the same ban, so no cell of the
    /// region is left to narrow into. `fixtures/regionstore/ban-all.sql`.
    BanAll,
}

/// Region-store fixture the home or neighbour region opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Store {
    Standard,
    EmptyPrim,
    Prim,
    EditPrim,
    Load,
}

/// Who drives the scenario once both regions are up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runner {
    Bot,
    Ferrobot,
    Limits,
    /// `store-handoff` and `prim-load` share the home SQLite file and refuse Docker.
    Handoff,
}

/// Names the grid harness logs in, when that differs from one bot call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sequence {
    Default,
    Append(&'static [&'static str]),
    Replace(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scenario {
    pub name: &'static str,
    pub flags: Flags,
    pub ferroan: Ferroan,
    pub bot: Bot,
    pub compare: Compare,
    pub runner: Runner,
    pub seed: Option<Seed>,
    pub home_store: Store,
    pub neighbour_store: Store,
    pub sequence: Sequence,
    pub help_at: u16,
    pub help: &'static str,
    pub in_all: bool,
    pub in_assets: bool,
    /// Standalone `live run` accepts this name.
    pub standalone: bool,
    pub login_only: bool,
    pub metrics_always: bool,
    pub patch_materials: bool,
    pub relay: bool,
    pub login_probe: bool,
    pub inventory_probe: bool,
    pub smoke_logs: bool,
    pub pass_metrics: bool,
    pub neighbour_terrain: bool,
    pub settle_second: bool,
    pub observe_login: bool,
    pub groups_always: bool,
    /// Write `SupportViewerObjectsCache = true` and wait for compressed blocks.
    pub viewer_cache: bool,
    /// `RegionHandshakeReply` bit 1 (value 2). Set on every row except the
    /// probe capture, which clears it. This is not a captured Firestorm mask.
    pub cache_empty: bool,
}

const fn row(
    name: &'static str,
    flags: Flags,
    ferroan: Ferroan,
    bot: Bot,
    compare: Compare,
) -> Scenario {
    Scenario {
        name,
        flags,
        ferroan,
        bot,
        compare,
        runner: Runner::Bot,
        seed: None,
        home_store: Store::Standard,
        neighbour_store: Store::Standard,
        sequence: Sequence::Default,
        help_at: 0,
        help: "",
        in_all: false,
        in_assets: false,
        standalone: false,
        login_only: false,
        metrics_always: false,
        patch_materials: false,
        relay: false,
        login_probe: false,
        inventory_probe: false,
        smoke_logs: false,
        pass_metrics: false,
        neighbour_terrain: false,
        settle_second: false,
        observe_login: false,
        groups_always: false,
        viewer_cache: false,
        cache_empty: true,
    }
}

impl Scenario {
    const fn in_all(mut self) -> Self {
        self.in_all = true;
        self
    }
    const fn in_assets(mut self) -> Self {
        self.in_assets = true;
        self
    }
    const fn standalone(mut self) -> Self {
        self.standalone = true;
        self
    }
    const fn login_only(mut self) -> Self {
        self.login_only = true;
        self
    }
    const fn metrics_always(mut self) -> Self {
        self.metrics_always = true;
        self
    }
    const fn patch_materials(mut self) -> Self {
        self.patch_materials = true;
        self
    }
    const fn relay(mut self) -> Self {
        self.relay = true;
        self
    }
    const fn login_probe(mut self) -> Self {
        self.login_probe = true;
        self
    }
    const fn inventory_probe(mut self) -> Self {
        self.inventory_probe = true;
        self
    }
    const fn smoke_logs(mut self) -> Self {
        self.smoke_logs = true;
        self
    }
    const fn pass_metrics(mut self) -> Self {
        self.pass_metrics = true;
        self
    }
    const fn neighbour_terrain(mut self) -> Self {
        self.neighbour_terrain = true;
        self
    }
    const fn settle_second(mut self) -> Self {
        self.settle_second = true;
        self
    }
    const fn observe_login(mut self) -> Self {
        self.observe_login = true;
        self
    }
    const fn groups_always(mut self) -> Self {
        self.groups_always = true;
        self
    }
    const fn viewer_cache(mut self) -> Self {
        self.viewer_cache = true;
        self
    }
    const fn cache_filled(mut self) -> Self {
        self.cache_empty = false;
        self
    }
    const fn seed(mut self, seed: Seed) -> Self {
        self.seed = Some(seed);
        self
    }
    const fn runner(mut self, runner: Runner) -> Self {
        self.runner = runner;
        self
    }
    const fn home(mut self, store: Store) -> Self {
        self.home_store = store;
        self
    }
    const fn neighbour(mut self, store: Store) -> Self {
        self.neighbour_store = store;
        self
    }
    const fn sequence(mut self, sequence: Sequence) -> Self {
        self.sequence = sequence;
        self
    }
    const fn help(mut self, at: u16, text: &'static str) -> Self {
        self.help_at = at;
        self.help = text;
        self
    }
}

const HELP_OBJECT_CROSS: &str = concat!(
    "       cargo xtask live run object-cross grid --physics basicphysics\n",
    "       cargo xtask live run object-cross grid --region ferroan --physics basicphysics\n",
    "       cargo xtask live object-cross-fixtures <capture-dir>\n",
);

const HELP_ATTACH: &str = concat!(
    "       cargo xtask live run attach grid --physics basicphysics\n",
    "       cargo xtask live run attach grid --region ferroan --physics basicphysics\n",
);

const HELP_SEATED_CROSS: &str = concat!(
    "       cargo xtask live run seated-cross grid --physics basicphysics\n",
    "       cargo xtask live seated-cross-fixtures <capture-dir>\n",
);

const HELP_SEATED_SIT: &str = concat!(
    "       cargo xtask live run seeded-sit grid --physics basicphysics\n",
    "       cargo xtask live seeded-sit-fixtures <capture-dir>\n",
);

const HELP_SCRIPT_TELEPORT: &str = concat!(
    "       cargo xtask live run script-teleport grid --physics basicphysics\n",
    "       cargo xtask live run script-teleport grid --region ferroan\n",
    "       cargo xtask live script-teleport-fixtures <capture-dir>\n",
);

const HELP_PARCEL_TIMING: &str = concat!(
    "       cargo xtask live run parcel-timing grid --physics basicphysics\n",
    "       cargo xtask live run parcel-timing grid --region ferroan\n",
    "       cargo xtask live parcel-timing-fixtures <capture-dir>\n",
);

const HELP_PARCEL_PROPERTIES: &str = concat!(
    "       cargo xtask live run parcel-properties grid --physics basicphysics\n",
    "       cargo xtask live run parcel-properties grid --region ferroan\n",
    "       cargo xtask live parcel-properties-fixtures <capture-dir>\n",
);

const HELP_PARCELS: &str = "       cargo xtask live run parcel-empty|parcel-multi|parcel-lone|parcel-legacy grid --physics basicphysics\n";

const HELP_PARCEL_HIDE: &str = concat!(
    "       cargo xtask live run parcel-hide grid --physics basicphysics\n",
    "       cargo xtask live run parcel-hide grid --region ferroan\n",
);

const HELP_PRIM_LOAD: &str = "       cargo xtask live run prim-load grid --physics basicphysics\n";

const HELP_STORE_HANDOFF: &str =
    "       cargo xtask live run store-handoff grid --physics basicphysics\n";

const HELP_PRIM_CAPTURE: &str =
    "       cargo xtask live run prim-capture grid --physics basicphysics\n";

const HELP_PRIM_COMPRESSED: &str = concat!(
    "       cargo xtask live run prim-compressed grid --physics basicphysics\n",
    "       cargo xtask live run prim-compressed grid --region ferroan\n",
);

const HELP_PRIM_PROBES: &str = concat!(
    "       cargo xtask live run prim-probes grid --physics basicphysics\n",
    "       cargo xtask live run prim-probes grid --region ferroan\n",
);

const HELP_CHILD_VIEW: &str = concat!(
    "       cargo xtask live run child-view grid --physics basicphysics\n",
    "       cargo xtask live run child-view grid --region ferroan --physics basicphysics\n",
);

const HELP_PERM_DENY: &str = concat!(
    "       cargo xtask live run perm-deny grid --region ferroan\n",
    "       cargo xtask live run perm-deny grid --physics basicphysics\n",
);

const HELP_CHILD_TELEPORT: &str = concat!(
    "       cargo xtask live run child-teleport grid --physics basicphysics\n",
    "       cargo xtask live run child-teleport grid --region ferroan --physics basicphysics\n",
);

const HELP_CHILD_MIRROR: &str =
    "       cargo xtask live run child-mirror grid --physics basicphysics\n";

const HELP_PRIM_ARRIVAL: &str = concat!(
    "       cargo xtask live run prim-arrival grid --region ferroan\n",
    "       cargo xtask live run prim-arrival grid --physics basicphysics\n",
);

const HELP_MATERIAL: &str = concat!(
    "       cargo xtask live run material-override grid --physics basicphysics\n",
    "       cargo xtask live run material-override grid --region ferroan\n",
);

const HELP_OBJECT_PROPERTIES: &str = concat!(
    "       cargo xtask live run object-properties grid --region ferroan\n",
    "       cargo xtask live run object-properties grid --physics basicphysics\n",
);

const HELP_OBJECT_CULLING: &str = concat!(
    "       cargo xtask live run object-culling grid --region ferroan\n",
    "       cargo xtask live run object-culling grid --physics basicphysics\n",
);

const HELP_OBJECT_CULLING_EDGE: &str = concat!(
    "       cargo xtask live run object-culling-edge grid --region ferroan\n",
    "       cargo xtask live run object-culling-edge grid --physics basicphysics\n",
);

const HELP_REZ_PRIM: &str = concat!(
    "       cargo xtask live run rez-prim grid --region ferroan\n",
    "       cargo xtask live run rez-prim grid --physics basicphysics\n",
);

const HELP_REZ_RAY: &str = concat!(
    "       cargo xtask live run rez-ray grid --region ferroan\n",
    "       cargo xtask live run rez-ray grid --physics basicphysics\n",
);

const HELP_EDIT_TRANSFORM: &str = concat!(
    "       cargo xtask live run edit-transform grid --region ferroan\n",
    "       cargo xtask live run edit-transform grid --physics basicphysics\n",
);

const HELP_EDIT_LINKSET: &str = concat!(
    "       cargo xtask live run edit-linkset grid --region ferroan\n",
    "       cargo xtask live run edit-linkset grid --physics basicphysics\n",
);

const HELP_BAKES: &str = concat!(
    "       cargo xtask live run bakes grid --region ferroan\n",
    "       cargo xtask live run bakes grid --physics basicphysics\n",
);

const HELP_SET_APPEARANCE: &str = concat!(
    "       cargo xtask live run set-appearance grid --region ferroan\n",
    "       cargo xtask live run set-appearance grid --physics basicphysics\n",
);

const HELP_GROUP_ACTIVATE: &str = concat!(
    "       cargo xtask live run group-activate grid --region ferroan\n",
    "       cargo xtask live run group-activate grid --physics basicphysics\n",
);

/// Q922: the first hour, one step at a time, on one server.
const HELP_FIRST_HOUR: &str = concat!(
    "       cargo xtask live run first-hour grid\n",
    "       cargo xtask live run first-hour grid --region ferroan\n",
    "       cargo xtask live compare first-hour\n",
);

/// Q893: the script door on a region whose land refuses the account, in the two
/// shapes the rule has -- one with a free neighbour to narrow into and one
/// without. Each run writes a recording of what its own region did; the two
/// recordings meet in the compare, and a run judges nothing on its own.
const HELP_SCRIPT_TELEPORT_NARROW: &str = concat!(
    "       cargo xtask live run script-teleport-narrow grid --region ferroan --scripted local-teleport\n",
    "       cargo xtask live run script-teleport-narrow grid --scripted local-teleport\n",
    "       cargo xtask live compare script-teleport-narrow\n",
);

/// Q893's second shape: every cell of the region refuses the account, so the
/// door has nowhere to narrow to and the pin's `LocalTeleport` returns having
/// written nothing and sent no packet.
///
/// Ferroan only, and the help shows one invocation as [`HELP_LIMITS`] shows one:
/// [`SCRIPT_TELEPORT_REFUSE_CSHARP`] gives the reason the row prints when the
/// region is C#.
const HELP_SCRIPT_TELEPORT_REFUSE: &str = "       cargo xtask live run script-teleport-refuse grid --region ferroan --scripted local-teleport\n";

const HELP_TEMP_OBJECTS: &str = concat!(
    "       cargo xtask live run temp-objects grid\n",
    "       cargo xtask live run temp-objects grid --region ferroan\n",
);

const HELP_ALL: &str = "       cargo xtask live run <scenario>|all [grid] [--region ferroan] [--physics basicphysics|jolt] [--rust <service>,…] [--db sqlite|mysql|pgsql]\n";

const HELP_LOGIN: &str = "       cargo xtask live run login grid --region ferroan\n";

const HELP_LIMITS: &str = "       cargo xtask live run limits grid --region ferroan\n";

const HELP_CAPS: &str = "       cargo xtask live run caps grid [--region ferroan]\n";

const HELP_FERROBOT: &str = "       cargo xtask live run ferrobot [grid [--region ferroan]]\n";

const HELP_ASSETS: &str = concat!(
    "       cargo xtask live run assets grid --region ferroan\n",
    "       cargo xtask live run <scenario>|all grid --rust assets [--db sqlite]\n",
    "       cargo xtask live run login grid --rust accounts\n",
    "       cargo xtask live run login grid --rust auth\n",
    "       cargo xtask live run login grid --rust assets,accounts\n",
    "       cargo xtask live caps-fixtures <capture-dir>\n",
    "       cargo xtask live login-fixtures <capture-dir>\n",
    "       cargo xtask live region-parity-fixtures <capture-dir>\n",
    "       cargo xtask live root-arrival-fixtures <jolt-run-dir> <basic-run-dir>\n",
    "       cargo xtask live circuit-fixtures <udp-capture>\n",
    "       cargo xtask live arrival-fixtures <udp-capture>\n",
    "       cargo xtask live trailing-fixtures <udp-capture>\n",
    "       cargo xtask live run assets --running\n",
);

const LIMITS_REGION: &str = "the limits scenario runs on the Ferroan region";

/// Q893's second shape's C# refusal, and a difference between the two regions
/// rather than a limitation of the harness.
///
/// The pinned region puts `Scene.TestLandRestrictions` over the spawn position
/// before the avatar is in the region at all -- `Scene.CheckLandPositionAccess`
/// at `Scene.cs` 6655-6660 -- and with no parcel free
/// `Scene.GetNearestAllowedParcel` (`Scene.cs` 6211-6248) scans every parcel
/// without bound and returns null, so the login is refused and the script door
/// never fires. The branch this case was for is unreachable on the pin for any
/// account and not only for the two the harness carries: it needs one that
/// `CheckLandPositionAccess` lets past and `TestLandRestrictions` then turns away,
/// and every route past admission is a route through the door. A god is admitted at
/// `Scene.cs` 6564-6565 and passes the door's own god test at 4606-4607, the same
/// predicate at both. An estate manager is admitted at 6572-6575 by
/// `Permissions.IsEstateManager`, which `PermissionsModule` 674-680 resolves to
/// `RegionInfo.EstateSettings.IsEstateManagerOrOwner` -- the call
/// `LandObject.IsBannedFromLand` 881-882 and `IsRestrictedFromLand` 912-913 exempt
/// on before either walks a ban list, `LandObject.cs` 331 taking the region's own
/// estate settings as its. Ferroan admits the login the pin refuses, which is a
/// divergence at the login and not at the door.
const SCRIPT_TELEPORT_REFUSE_CSHARP: &str = "the script-teleport-refuse scenario runs on the \
 Ferroan region: the pinned region refuses the login of an account banned on every parcel, \
 before its script door can fire, so it records nothing to compare";

/// `in_all` rows stay in the order `all` runs them. `texture` and `inventory`
/// are the asset pair, so they stay last among those seven.
pub const SCENARIOS: &[Scenario] = &[
    row(
        "login",
        Flags::Any,
        Ferroan::Allow(1),
        Bot::Login,
        Compare::Login,
    )
    .in_all()
    .standalone()
    .login_only()
    .login_probe()
    .smoke_logs()
    .observe_login()
    .help(120, HELP_LOGIN),
    row(
        "walk",
        Flags::Any,
        Ferroan::Allow(15),
        Bot::Walk,
        Compare::Region,
    )
    .in_all()
    .standalone(),
    row(
        "chat",
        Flags::Any,
        Ferroan::Allow(9),
        Bot::Chat,
        Compare::Chat,
    )
    .in_all()
    .standalone()
    .settle_second(),
    row(
        "build",
        Flags::Any,
        Ferroan::Allow(28),
        Bot::Build,
        Compare::Finish,
    )
    .in_all()
    .standalone(),
    row(
        "teleport",
        Flags::Any,
        Ferroan::Allow(10),
        Bot::Teleport,
        Compare::Teleport,
    )
    .in_all()
    .standalone(),
    row(
        "script-teleport",
        Flags::Any,
        Ferroan::Allow(36),
        Bot::ScriptTeleport,
        Compare::ScriptTeleport,
    )
    .help(13, HELP_SCRIPT_TELEPORT),
    row(
        "texture",
        Flags::Any,
        Ferroan::Allow(4),
        Bot::Texture,
        Compare::Region,
    )
    .in_all()
    .in_assets()
    .standalone()
    .inventory_probe(),
    row(
        "inventory",
        Flags::Any,
        Ferroan::Allow(5),
        Bot::Inventory,
        Compare::Region,
    )
    .in_all()
    .in_assets()
    .standalone()
    .inventory_probe(),
    row(
        "assets",
        Flags::Assets,
        Ferroan::Allow(6),
        Bot::Assets,
        Compare::Region,
    )
    .inventory_probe()
    .standalone()
    .help(160, HELP_ASSETS),
    row(
        "all",
        Flags::Any,
        Ferroan::Allow(29),
        Bot::All,
        Compare::Finish,
    )
    .sequence(Sequence::Append(&["neighbour"]))
    .standalone()
    .help(114, HELP_ALL),
    row(
        "caps",
        Flags::Any,
        Ferroan::Allow(2),
        Bot::Caps,
        Compare::Region,
    )
    .login_only()
    .help(140, HELP_CAPS),
    row(
        "ferrobot",
        Flags::Any,
        Ferroan::Allow(3),
        Bot::Ferrobot,
        Compare::Ferrobot,
    )
    .runner(Runner::Ferrobot)
    .login_only()
    .relay()
    .help(150, HELP_FERROBOT),
    row(
        "limits",
        Flags::Any,
        Ferroan::Require(7, LIMITS_REGION),
        Bot::Limits,
        Compare::Proxy,
    )
    .runner(Runner::Limits)
    .help(130, HELP_LIMITS),
    row(
        "roots",
        Flags::Any,
        Ferroan::Allow(8),
        Bot::Roots,
        Compare::TwoRoots,
    )
    .pass_metrics()
    .settle_second(),
    row(
        "hop",
        Flags::Any,
        Ferroan::Allow(11),
        Bot::Hop,
        Compare::Proxy,
    ),
    row(
        "uploads",
        Flags::Any,
        Ferroan::Allow(12),
        Bot::Uploads,
        Compare::TwoRoots,
    )
    .settle_second()
    .standalone(),
    row(
        "avatars",
        Flags::Any,
        Ferroan::Allow(13),
        Bot::Avatars,
        Compare::Avatars,
    )
    .settle_second(),
    row(
        "animations",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(22),
        Bot::Animations,
        Compare::Animations,
    )
    .settle_second(),
    row(
        "parcel-hide",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(24),
        Bot::ParcelHide,
        Compare::ParcelHide,
    )
    .seed(Seed::Hide)
    .settle_second()
    .help(35, HELP_PARCEL_HIDE),
    row(
        "neighbour",
        Flags::Any,
        Ferroan::Allow(14),
        Bot::Neighbour,
        Compare::Neighbour,
    )
    .neighbour_terrain(),
    row(
        "report",
        Flags::Any,
        Ferroan::Allow(19),
        Bot::Report,
        Compare::Report,
    )
    .sequence(Sequence::Replace(&[
        "login",
        "chat",
        "teleport",
        "neighbour",
    ])),
    row(
        "prim-capture",
        Flags::Pin8,
        Ferroan::Deny,
        Bot::Stored(Stored::Capture),
        Compare::PrimCapture,
    )
    .home(Store::Prim)
    .help(70, HELP_PRIM_CAPTURE),
    row(
        "prim-compressed",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(28),
        Bot::Stored(Stored::Capture),
        Compare::PrimCompressed,
    )
    .home(Store::Prim)
    .viewer_cache()
    .help(75, HELP_PRIM_COMPRESSED),
    row(
        "prim-probes",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(29),
        Bot::Probes,
        Compare::PrimProbes,
    )
    .home(Store::Prim)
    .viewer_cache()
    .cache_filled()
    .help(76, HELP_PRIM_PROBES),
    row(
        "prim-arrival",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(17),
        Bot::PrimArrival,
        Compare::PrimArrival,
    )
    .home(Store::Prim)
    .help(90, HELP_PRIM_ARRIVAL),
    row(
        "material-override",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(18),
        Bot::MaterialOverride,
        Compare::MaterialOverride,
    )
    .home(Store::Prim)
    .patch_materials()
    .help(100, HELP_MATERIAL),
    row(
        "object-properties",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(23),
        Bot::ObjectProperties,
        Compare::ObjectProperties,
    )
    .home(Store::Prim)
    .help(105, HELP_OBJECT_PROPERTIES),
    row(
        "object-culling",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(24),
        Bot::ObjectCulling,
        Compare::ObjectCulling,
    )
    .home(Store::Prim)
    .help(106, HELP_OBJECT_CULLING),
    row(
        "object-culling-edge",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(25),
        Bot::ObjectCullingEdge,
        Compare::ObjectCullingEdge,
    )
    .home(Store::Prim)
    .help(107, HELP_OBJECT_CULLING_EDGE),
    row(
        "rez-prim",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(26),
        Bot::RezPrim,
        Compare::RezPrim,
    )
    .help(108, HELP_REZ_PRIM),
    row(
        "edit-transform",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(30),
        Bot::EditTransform,
        Compare::EditTransform,
    )
    .help(111, HELP_EDIT_TRANSFORM),
    row(
        "perm-deny",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(34),
        Bot::PermDeny,
        Compare::PermDeny,
    )
    .help(110, HELP_PERM_DENY),
    row(
        "edit-linkset",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(31),
        Bot::EditLinkset,
        Compare::EditLinkset,
    )
    .home(Store::Prim)
    .help(112, HELP_EDIT_LINKSET),
    row(
        "bakes",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(32),
        Bot::Bakes,
        Compare::Bakes,
    )
    .help(113, HELP_BAKES),
    row(
        "set-appearance",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(35),
        Bot::SetAppearance,
        Compare::SetAppearance,
    )
    .settle_second()
    .help(115, HELP_SET_APPEARANCE),
    row(
        "rez-ray",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(27),
        Bot::RezRay,
        Compare::RezRay,
    )
    .help(109, HELP_REZ_RAY),
    row(
        "object-cross",
        Flags::CrossOut,
        Ferroan::Allow(33),
        Bot::ObjectCross,
        Compare::ObjectCross,
    )
    .home(Store::Prim)
    .neighbour(Store::EmptyPrim)
    .settle_second()
    .help(10, HELP_OBJECT_CROSS),
    row(
        "attach",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(37),
        Bot::Attach,
        Compare::Attach,
    )
    .help(118, HELP_ATTACH),
    row(
        "seated-cross",
        Flags::Pin8,
        Ferroan::Deny,
        Bot::SeatedCross,
        Compare::SeatedCross,
    )
    .home(Store::Prim)
    .neighbour(Store::EmptyPrim)
    .settle_second()
    .help(11, HELP_SEATED_CROSS),
    row(
        "seeded-sit",
        Flags::Pin8,
        Ferroan::Deny,
        Bot::SeatedSit,
        Compare::SeatedSit,
    )
    .home(Store::Prim)
    .neighbour(Store::EmptyPrim)
    .help(12, HELP_SEATED_SIT),
    row(
        "child-view",
        Flags::ChildView,
        Ferroan::Allow(16),
        Bot::ChildView,
        Compare::Finish,
    )
    .neighbour(Store::Prim)
    .help(80, HELP_CHILD_VIEW),
    row(
        "child-mirror",
        Flags::ChildMirror,
        Ferroan::Deny,
        Bot::ChildView,
        Compare::Finish,
    )
    .neighbour(Store::Prim)
    .help(85, HELP_CHILD_MIRROR),
    row(
        "child-teleport",
        Flags::ChildView,
        Ferroan::Allow(33),
        Bot::ChildTeleport,
        Compare::Finish,
    )
    .neighbour(Store::Prim)
    .help(86, HELP_CHILD_TELEPORT),
    row(
        "store-handoff",
        Flags::Pin8,
        Ferroan::Deny,
        Bot::Stored(Stored::Handoff),
        Compare::Finish,
    )
    .runner(Runner::Handoff)
    .home(Store::EditPrim)
    .help(60, HELP_STORE_HANDOFF),
    row(
        "prim-load",
        Flags::Pin8,
        Ferroan::Deny,
        Bot::Stored(Stored::Load),
        Compare::Finish,
    )
    .runner(Runner::Handoff)
    .home(Store::Load)
    .metrics_always()
    .help(50, HELP_PRIM_LOAD),
    row(
        "parcel-timing",
        Flags::ParcelTiming,
        Ferroan::Allow(20),
        Bot::ParcelTiming,
        Compare::ParcelTiming,
    )
    .seed(Seed::Multi)
    .groups_always()
    .help(20, HELP_PARCEL_TIMING),
    row(
        "parcel-properties",
        Flags::ParcelTiming,
        Ferroan::Allow(21),
        Bot::ParcelProperties,
        Compare::ParcelProperties,
    )
    .seed(Seed::Multi)
    .help(30, HELP_PARCEL_PROPERTIES),
    row(
        "parcel-empty",
        Flags::Any,
        Ferroan::Deny,
        Bot::ParcelOverlay,
        Compare::Finish,
    )
    .seed(Seed::Empty)
    .help(40, HELP_PARCELS),
    row(
        "parcel-multi",
        Flags::Any,
        Ferroan::Deny,
        Bot::ParcelOverlay,
        Compare::Finish,
    )
    .seed(Seed::Multi),
    row(
        "parcel-lone",
        Flags::Any,
        Ferroan::Deny,
        Bot::ParcelOverlay,
        Compare::Finish,
    )
    .seed(Seed::Lone),
    row(
        "parcel-legacy",
        Flags::Any,
        Ferroan::Deny,
        Bot::ParcelOverlay,
        Compare::Finish,
    )
    .seed(Seed::Legacy),
    row(
        "group-activate",
        Flags::Pin8OrFerroan,
        Ferroan::Allow(37),
        Bot::GroupActivate,
        Compare::GroupActivate,
    )
    .seed(Seed::Empty)
    .settle_second()
    .help(116, HELP_GROUP_ACTIVATE),
    row(
        "physics-course",
        Flags::Any,
        Ferroan::Allow(37),
        Bot::PhysicsCourse,
        // Not `Compare::Finish`: a Ferroan finish with no child observation is
        // refused by the gate, and this row records its own evidence file
        // instead of comparing wire bytes. `Compare::Report` finishes the
        // capture on both sides and compares the scenario's own lines, which
        // is what the two sides' pose-sample files are for.
        Compare::Report,
    )
    .standalone(),
    row(
        "temp-objects",
        // `Flags::Any`, not the `Pin8OrFerroan` the two-viewer object rows use:
        // this one judges a sweep window rather than a Pin8 wire capture, so it
        // selects no physics engine and both legs run the same shape.
        Flags::Any,
        Ferroan::Allow(38),
        Bot::TempObjects,
        Compare::TempObjects,
    )
    .help(117, HELP_TEMP_OBJECTS),
    row(
        "first-hour",
        // `Flags::Any`, like `temp-objects`: this row judges a recording of
        // what a viewer got, not a Pin8 wire capture, so it selects no physics
        // engine and both legs run the same shape.
        Flags::Any,
        Ferroan::Allow(39),
        Bot::FirstHour,
        Compare::FirstHour,
    )
    .standalone()
    .help(121, HELP_FIRST_HOUR),
    row(
        "script-teleport-narrow",
        // `Flags::Any`, like the two rows above: this one judges what a script
        // door did to an avatar's position, not a Pin8 wire capture, so it
        // selects no physics engine and both legs run the same shape. It is not
        // `standalone`, because `--scripted` installs the set into the home
        // region's store and `enforce_flags` refuses that flag off grid mode.
        Flags::Any,
        Ferroan::Allow(40),
        Bot::LocalTeleport,
        Compare::LocalTeleport,
    )
    .seed(Seed::BanNeighbour)
    .help(122, HELP_SCRIPT_TELEPORT_NARROW),
    row(
        "script-teleport-refuse",
        // `Require` and not `Allow`: the pinned region refuses this login before
        // the script door can fire, so a C# run records nothing and the compare
        // has no pair. [`SCRIPT_TELEPORT_REFUSE_CSHARP`] gives the reason the run
        // prints, and `Compare::LocalTeleport` is kept because the row still keeps
        // its recording, as `limits` keeps `Compare::Proxy`.
        Flags::Any,
        Ferroan::Require(41, SCRIPT_TELEPORT_REFUSE_CSHARP),
        Bot::LocalTeleport,
        Compare::LocalTeleport,
    )
    .seed(Seed::BanAll)
    .help(123, HELP_SCRIPT_TELEPORT_REFUSE),
];

pub fn get(name: &str) -> Option<&'static Scenario> {
    SCENARIOS.iter().find(|row| row.name == name)
}

/// The scenarios `all` runs, in order.
pub fn names() -> &'static [&'static str] {
    static CACHE: OnceLock<Vec<&'static str>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            SCENARIOS
                .iter()
                .filter(|row| row.in_all)
                .map(|row| row.name)
                .collect()
        })
        .as_slice()
}

fn asset_names() -> &'static [&'static str] {
    static CACHE: OnceLock<Vec<&'static str>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            SCENARIOS
                .iter()
                .filter(|row| row.in_assets)
                .map(|row| row.name)
                .collect()
        })
        .as_slice()
}

pub fn selection(name: &str) -> Option<&'static [&'static str]> {
    let row = get(name)?;
    if row.bot == Bot::All {
        return Some(names());
    }
    if row.bot == Bot::Assets {
        return Some(asset_names());
    }
    if row.in_all {
        let names = names();
        let index = names.iter().position(|item| *item == name)?;
        return Some(&names[index..index + 1]);
    }
    None
}

/// Standalone `live run` accepts the rows marked [`Scenario::standalone`].
pub fn runs_standalone(name: &str) -> bool {
    get(name).is_some_and(|row| row.standalone)
}

/// Logins the grid harness performs for one `live run` name.
pub fn grid_names(scenario: &str) -> Option<Vec<&'static str>> {
    let row = get(scenario)?;
    let names = match row.sequence {
        Sequence::Replace(names) => names.to_vec(),
        Sequence::Append(extra) => {
            let mut names = one_run(row);
            names.extend_from_slice(extra);
            names
        }
        Sequence::Default => one_run(row),
    };
    Some(names)
}

fn one_run(row: &Scenario) -> Vec<&'static str> {
    if row.bot == Bot::All {
        return names().to_vec();
    }
    if row.bot == Bot::Assets {
        return asset_names().to_vec();
    }
    vec![row.name]
}

/// Memberships come from Robust for parcel timing, and for a Ferroan parcel seed.
pub fn remote_groups(row: &Scenario, ferroan: bool) -> bool {
    row.groups_always || (ferroan && row.seed.is_some())
}

pub fn live_run_help() -> String {
    let mut rows: Vec<&Scenario> = SCENARIOS.iter().filter(|row| row.help_at > 0).collect();
    rows.sort_by_key(|row| row.help_at);
    let mut text = String::new();
    for row in rows {
        text.push_str(row.help);
    }
    text
}

pub fn ferroan_denied() -> String {
    let mut rows: Vec<&Scenario> = SCENARIOS
        .iter()
        .filter(|row| row.ferroan.ord() > 0)
        .collect();
    rows.sort_by_key(|row| row.ferroan.ord());
    let names: Vec<&str> = rows.iter().map(|row| row.name).collect();
    let list = match names.as_slice() {
        [only] => (*only).to_string(),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
        [] => String::new(),
    };
    format!("the Ferroan grid region currently supports {list} scenarios")
}

/// Frozen wording. The three sentences below keep the grouped parcel form and
/// the prim-capture parenthetical. A new scenario row leaves them as they are.
pub fn grid_unknown(scenario: &str) -> String {
    format!(
        "unknown scenario {scenario}; expected all, neighbour, object-cross, child-view, prim-load, store-handoff, parcel-{{empty,multi,lone,legacy,timing,properties}}, prim-arrival, material-override, prim-capture (live run prim-capture grid --physics basicphysics) or {}",
        names().join(", ")
    )
}

pub fn bot_unknown(name: &str) -> String {
    format!(
        "unknown scenario {name}; expected all, object-cross, prim-load, store-handoff, prim-arrival, material-override, prim-capture (live run prim-capture grid --physics basicphysics) or {}",
        names().join(", ")
    )
}

pub fn standalone_unknown(scenario: &str) -> String {
    format!(
        "unknown scenario {scenario}; expected all, uploads or {}",
        names().join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_in_all_order_and_assets_are_the_last_pair() {
        assert_eq!(
            names(),
            &[
                "login",
                "walk",
                "chat",
                "build",
                "teleport",
                "texture",
                "inventory"
            ]
        );
        assert_eq!(asset_names(), &["texture", "inventory"]);
        assert_eq!(selection("all").unwrap(), names());
        assert_eq!(selection("login").unwrap(), &["login"]);
        assert_eq!(selection("assets").unwrap(), &["texture", "inventory"]);
        assert!(selection("neighbour").is_none());
        assert!(selection("capture").is_none());
    }

    #[test]
    fn each_name_is_registered_once() {
        let mut seen = Vec::new();
        for row in SCENARIOS {
            assert!(!seen.contains(&row.name), "{}", row.name);
            seen.push(row.name);
            if row.help_at > 0 {
                assert!(row.help.ends_with('\n'), "{}", row.name);
                assert_eq!(
                    SCENARIOS
                        .iter()
                        .filter(|other| other.help_at == row.help_at)
                        .count(),
                    1,
                    "{}",
                    row.name
                );
            }
        }
    }

    #[test]
    fn grid_sequences_keep_all_and_report() {
        let mut all = names().to_vec();
        all.push("neighbour");
        assert_eq!(grid_names("all").unwrap(), all);
        assert_eq!(
            grid_names("report").unwrap(),
            vec!["login", "chat", "teleport", "neighbour"]
        );
        assert_eq!(grid_names("assets").unwrap(), vec!["texture", "inventory"]);
        assert_eq!(grid_names("caps").unwrap(), vec!["caps"]);
        assert!(grid_names("not-a-scenario").is_none());
    }

    #[test]
    fn every_row_keeps_its_registered_fields() {
        let actual = SCENARIOS
            .iter()
            .map(|row| format!("{row:?}"))
            .collect::<Vec<_>>()
            .join("\n");
        let expected = include_str!("register_rows.snap");
        assert_eq!(
            actual,
            expected.trim_end_matches('\n'),
            "a scenario row field changed"
        );
    }

    #[test]
    fn ferroan_refusal_lists_the_allowed_rows_in_order() {
        assert_eq!(
            ferroan_denied(),
            "the Ferroan grid region currently supports login, caps, ferrobot, texture, inventory, assets, limits, roots, chat, teleport, hop, uploads, avatars, neighbour, walk, child-view, prim-arrival, material-override, report, parcel-timing, parcel-properties, animations, object-properties, parcel-hide, object-culling, object-culling-edge, rez-prim, rez-ray, build, prim-compressed, all, prim-probes, edit-transform, edit-linkset, bakes, object-cross, child-teleport, perm-deny, set-appearance, script-teleport, attach, group-activate, physics-course, temp-objects, first-hour, script-teleport-narrow and script-teleport-refuse scenarios"
        );
    }
}
