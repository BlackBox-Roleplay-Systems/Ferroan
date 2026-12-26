// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// environment.txt: Q462's oracle seam — the pin's three EEP environment
// functions, `llGetEnvironment` (Pin10 `7dbaf74dd6`,
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 20807-20895),
// `llSetEnvironment` (20897-20955) and `llReplaceEnvironment` (20957-21001),
// run as LSL on the pin's own engine over a scene that carries the pin's own
// `EnvironmentModule`, a land channel of two parcels with different owners and
// the pin's own `DefaultPermissionsModule`. Every answer below is the pinned
// engine's own, said on channel 0 and hex-encoded; nothing here is computed by
// this file.
//
// The lines read:
//
// - `pin <revision>` — the checkout the run built, as every set writes it.
// - `section <name>` — one script's run, except `rig`, which is this file's
//   reading of the scene before any script runs.
// - `module-name`, `region-day-length`, `region-day-offset`,
//   `parcel-day-length`, `parcel-day-offset` — the module the registration
//   resolved and the two day cycles the rig put on the scene and beside it.
//   Neither pair is the pin's field initialiser (`ViewerEnvironment.cs` 79-80:
//   14400 and 57600), so a module answering from a default instead of the rig's
//   row reads numbers no other line in the file carries.
// - `band-a`/`band-b` — one line per parcel the recorded land channel serves:
//   its two bounds in integer metres, its `GlobalID`, its `OwnerID`, its
//   `GroupID`, whether it is group-owned, its `ParcelFlags` word and whether
//   its `LandData.Environment` is a `ViewerEnvironment` of its own (`parcel`)
//   or null (`none`). Band A is the parcel the caller owns and band B the one
//   it does not; band A carries an environment and band B carries none, which
//   is the split `GetEnvironment(Vector3)` (EnvironmentModule.cs 987-994)
//   answers two ways and the two sections below read.
// - `region-environment-is-the-scene-object`, `band-a-land-object-is-stable`,
//   `module-land-channel-is-the-scene-object` — the three references the rig
//   depends on, each required before a line is written.
// - `part-owner`, `part-position`, `stranger-owner`, `stranger-position` — the
//   two parts the scripts run in. The gate at 20903-20904 and 20963-20964
//   reads `m_host.OwnerID` and `m_host.AbsolutePosition`, the **host's**, and
//   not the `pos` argument, so these four are what decides admitted and refused.
// - `gate-owner-admitted` and `gate-stranger-refused` — `Scene.Permissions`
//   `CanEditParcelProperties` (Scene.Permissions.cs 942-954) probed directly
//   over band A for the two owners, before anything is recorded. The handler
//   is `DefaultPermissionsModule.CanEditParcelProperties` (PermissionsModule.cs
//   1405-1411), subscribed at 273, which reaches `GenericParcelOwnerPermission`
//   (1138-1153) with the pin's `0` powers and `false` for `allowEstateManager`.
//   The stranger is refused all the way down: 1140 reads
//   `parcel.LandData.OwnerID.Equals(user)` and misses, 1143 needs a group the
//   parcel does not have, 1146 is off because `allowManager` is `false`, and
//   1149's `IsAdministrator` (617-632) answers false through 659 because
//   `m_allowGridAdmins` is false at 157 and `m_forceGridAdminsOnly` is false at
//   161, so neither 622 nor 625 nor 628 can fire. `m_bypassPermissions` is
//   false at 1408 because 158 defaults `serverside_object_permissions` to true.
//   With nothing subscribed the fan-out answers `true` at 953 for everybody and
//   the refusal could not be recorded, which is why the module is registered.
// - `engine <name>`, `script <sha256>`, `case <name> <sha256>` — the engine the
//   row's reference bodies belong to (D124), the source each section ran and
//   the statements each case holds, so an answer cannot be read without the
//   text that produced it.
// - `said <channel> <hex>` — one line per chat the run spoke, in order. Channel
//   0 is the script's own `llSay`; 2147483647 is `DEBUG_CHANNEL`
//   (`Source/Phlox.ScriptEngine/SlConst.cs` 77), which `ShoutError`
//   (LSLSystemAPI.cs 658-663) speaks through `HostSimChat` (670-683) — so every
//   shout below reads with the pin's own `"Script error: "` prefix (662) in
//   front of its text. The getter's unknown parameter (20890), the setter's
//   unsupported parameter (20944) and both refusals (20906, 20966) therefore
//   read here as their own lines beside the case that raised them. `ShoutError`'s
//   `ShoutErrorFilter` (645) is declared and never assigned anywhere in the pin,
//   so 660-661 never suppresses one.
// - `stored-version <n>` — the region environment's `version` after the
//   section. `StoreOnRegion` increments `m_regionEnvVersion`, declared at 71 as
//   `-1`, and writes it into `VEnv.version` at 234-235, **before** the store at
//   238, so the number counts store attempts and not stored rows: it reads one
//   less than the number of `changed == true` stores the section reached, and
//   reads `0` both before the first store and after it. Which of the two arms
//   the store at 238 takes on this rig was not read — the scene's data service
//   is the test one (`SceneHelpers.cs` 102 loads `ISimulationDataService` from
//   `OpenSim.Tests.Common.dll`), whose `StoreRegionEnvironmentSettings`
//   (`Tests/OpenSim.Tests.Common/Mock/MockRegionDataPlugin.cs` 193-196) is a
//   no-op under the pin's own comment "This connector doesn't support the
//   Environment module yet"; if that plugin load answers null instead,
//   `Scene.SimulationDataService` throws at `Scene.cs` 570 and the catch at
//   244-247 swallows it. Either way the stored bytes are not observable here,
//   which is why `version` is the witness and not the row. `replace-nothing` is
//   the one section the run guards: it requires this number not to move across
//   it, and that is the only observable the `changed` guard at 20986 has on a
//   rig where neither `StoreOnRegion` nor `WindlightRefresh` reaches a viewer —
//   `WindlightRefresh` (259-288) walks `ForEachRootScenePresence` at 262 and
//   `UpdateClientsSunTime` answers at 943-944 when the scene has no clients, so
//   with none seated neither sends a
//   viewer anything the recording could read.
// - `module-region-day-length`, `module-region-day-offset`,
//   `module-parcel-day-length`, `module-parcel-day-offset` — the module's own
//   view after the section, read through `IEnvironmentModule` the way the LSL
//   bodies read it (`GetRegionDayLength`/`GetRegionDayOffset` 1063-1072 and
//   `GetDayLength(Vector3)`/`GetDayOffset(Vector3)` 1099-1108), so a script's
//   read-back and the module's answer are two lines of one fact.
// - `queue <count>` — the events the tap left.
//
// **The asset clause the row names has no arm in any of the three functions,
// and this set says so rather than inventing one.** TASKS.md's P4.G7.10 asks
// for "an asset that is not a setting" among the cases. `llReplaceEnvironment`
// takes its `environment` string and does one thing with it:
// `m_log.LogInformation` at 20997, under the pin's own comment at
// 20992-20994 that "Full asset loading is not implemented yet — only
// day_length and day_offset changes are applied". There is no
// `AssetService.Get` and no `AssetType.Settings` test anywhere on this path,
// and `llGetEnvironment` and `llSetEnvironment` take no asset id at all. The
// clause describes `llReplaceAgentEnvironment`'s 21085-21088 — the id
// resolution at 21085-21086, the fetch at 21087 and
// `asset.Type != (sbyte)AssetType.Settings` at 21088 — which is the next row's
// (Q463). Recording an asset case here would have meant a fetch the pin does
// not make, so the two cases that pass a non-empty `environment`
// (`replace-environment-named` and `replace-nothing`'s `skip-both-named`)
// record what the pin actually answers for one: the day fields apply, the
// return is `ENV_OK`, and the string reaches nothing observable. docs/found/
// Q462.md bullet 1 carries the same reading.
//
// **`llGetEnvironment` has no permission arm, so ownership does not split its
// reads.** Nothing in 20807-20895 asks the gate; the split a read shows is
// parcel-carries-an-environment (990-991) against parcel-carries-none or no
// parcel at all (993). `set-refused` therefore reads the parcel and the region
// from the **stranger's** part as well as refusing its two writes, and those
// two reads answer the same pair the owner's part answers. The owner-versus-
// stranger split is the gate's, and `set-owner` and `set-refused` carry it.
//
// **The setter writes the region and drops its `pos`.** `llSetEnvironment`
// takes `envModule.GetRegionEnvironment()` at 20910 and `llReplaceEnvironment`
// the same at 20970, so both write the region environment and never a parcel's;
// and the gate at 20903-20904 and 20963-20964 hands
// `World.LandChannel.GetLandObject` the **host's** `m_host.AbsolutePosition`,
// not the argument. `replace-pos-far` is that second fact measured: a call
// whose `pos` is outside every band is still admitted, because the parcel the
// gate reads is the one the part rezzes in. `set-parcel-untouched` is the
// first: after the whole write battery the parcel still carries its own pair.
// docs/found/Q462.md bullet 2 carries both.
//
// **The one-short walk, and the empty list it underflows on.**
// `for (int i = 0; i < paramList.Length - 1; i += 2)` (20914) means
// `set-one-element` writes nothing and `set-three-elements` writes only its
// first pair, the odd trailing element never read as a key. `set-empty` is the
// list whose CLR length is 0, where `0 - 1` is `-1` and the loop simply never
// runs; docs/found/Q462.md bullet 6 records why a Rust transcription of the
// bound has to be written `index + 1 < entries.len()` rather than
// `entries.len() - 1`. The getter's loop has no such shape —
// `i < paramList.Length` at 20818, one parameter per element — and the two are
// not conflated anywhere in this file.
//
// **One shout per unknown parameter on the pin's side, and the bridge is the
// reason a port cannot carry them all.** Both loops reach `ShoutError` once per
// unknown parameter in the order the walk meets them — 20890 in the getter's
// `default` and 20944 in the setter's — so `get-unknown-two` produces two
// debug-channel lines and `conv-mixed` produces one beside two answers.
// `SceneAnswer::ValueDelayed` carries one `shout` and no more, so a port
// answers the first and drops the rest; closing that is a widening of the D39
// bridge and not a change in this row. A refusal drops its shout too, for the
// reason Q491's does: the pin spoke each shout as the walk met it and then
// threw, and `SceneAnswer::Failed` carries no shout. docs/found/Q462.md
// bullet 4.
//
// **`Convert.ToInt32` over an `LSLList` element, not the engine's own
// conversion.** The bodies at 20821 and 20917 call `Convert.ToInt32`, which
// rounds half to **even** and throws on overflow, and the `catch { continue; }`
// at 20822 and 20918 turns that throw into a skipped element. The engine's list
// getter is `LSLList.GetLSLIntegerItem` (`Source/InWorldz.Phlox/Types/LSLList.cs`
// 414-435), which truncates toward zero and answers `i32::MIN` for an
// out-of-range float, and the two part company on exactly the shapes
// `convert-shapes` carries: `14400.5` and `14401.5` (`conv-half-even-low`,
// `conv-half-even-high`, and the two value rows that write them), `200.9`
// rounding **onto** a parameter the switch answers, a float the checked
// conversion cannot hold, a string parsed as `Convert.ToInt32` parses one — so
// `"0x1F"` is refused here while the engine's own list getter takes a different
// route over a string entirely (`LSLList.cs` 429-431 hands it to
// `Util.Encoding.CastToInt`, whose body is not in the pin's `Source/` and whose
// answer is therefore not claimed) — a string that overflows, and a vector and
// a rotation, each of which throws `InvalidCastException`.
// **The whitespace set that conversion trims is measured, not assumed.**
// `NumberStyles.Integer` trims U+0009 through U+000D and U+0020, and U+000B is
// one of the six — the one Rust's `char::is_ascii_whitespace` does not carry,
// so a port that trims with that predicate refuses a string the pin parses.
// `char::is_whitespace` is the other wrong answer: it is the whole Unicode
// White_Space set, twenty-five code points, and so takes the nineteen
// `Convert.ToInt32` throws `FormatException` on. All twenty-five were
// measured on the toolchain's own runtime (SDK 10.0.114, runtime 10.0.15,
// en-US), and three cases record the pin's answers through
// `llBase64ToString` (`LSLSystemAPI.cs` 15819): a leading vertical tab, a
// trailing one, and U+0085, which is the guard against over-widening. That
// function is the route because `LSL.g4`'s `ESC_SEQ` (267-270) offers no
// escape for a vertical tab inside a string literal, and `Sets/Base64.cs`
// 61-77 is the recorded precedent for it. `conv-value-vertical-tab` is the same fact on the
// setter's value conversion, and its value moves the read-back, so the
// recording witnesses the pin *taking* a padded number and not merely
// surviving one. docs/found/Q462.md bullet 17 carries the sweep;
// `frame.rs`'s `parse_detail_int` (Q496) is the in-repo precedent for the
// six-point trim, and `xmlrpc.rs`'s `trim_pin_whitespace` (Q568) explains why
// *its* five-point set is right for the XML-RPC deserializer's own route and
// this one is not.
// **The nested-list element has no line and cannot have one:** the pin's own
// compiler refuses the literal before any script runs.
// `TypesVisitor.VisitListLiteralExpr` (`Source/InWorldz.Phlox/Compiler/
// TypesVisitor.cs` 841-858) types every element expression and raises "A list
// can not contain another list" at 852-853 when that type is `LIST`, so a
// variable holding a list is refused exactly as a nested literal is and no LSL
// on this pin builds a list of lists at all. The arm is unreachable from a
// script, and is kept as code parity on the Rust side, where the frame is handed
// a `ListValue::List` directly; Q483 met the same wall for the same reason
// (`Sets/AgentInfo.cs` 102-105).
// **The `null` element has no line and cannot have one:** `Convert.ToInt32`
// answers `0` for a null argument, but nothing a script can write puts a null in
// an `LSLList`, so the arm is unreachable from LSL and is recorded as
// unreachable rather than as a number. docs/found/Q462.md bullet 5.
//
// **The rig, and the one field it assigns by reflection.** The harness is
// Q491's: `SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule(),
// new DefaultPermissionsModule())` and a land channel of two bands with
// different owners installed over the harness's own, because `TestLandChannel`
// answers a fresh land object per lookup and a band cannot hold a state between
// two reads (`ParcelMediaMusic.cs` 1006-1034). The environment module is
// registered the way Q803 registers it — a private `IniConfigSource` carrying
// the one key `Initialise` gates on (76-92, `Cap_EnvironmentSettings` compared
// against `localhost` at 83), then `Initialise`, then `AddRegion` (108-116) —
// and **not** through `SetupSceneModules`, because that fires `RegionLoaded` on
// every module it is given (`SceneHelpers.cs` 416-419) and
// `EnvironmentModule.RegionLoaded` (118-210) would disable the module outright:
// it needs an `IEstateModule` (123-128), an `IEventQueue` (130-135), an asset
// service (137-141) and a land channel (144-149), and Q461 measured that no
// test common file registers the first two. Were it to survive those four, its
// tail at 199-203 would answer `scene.RegionEnvironment = null` and
// `m_regionEnvVersion = -1` for a region with no stored settings — wiping the
// rig's region environment before a line was written. `RegionLoaded` is also
// the only place `m_landChannel` (58) is assigned, so the rig assigns that one
// field to `h.Scene.LandChannel` by reflection after installing the channel and
// requires the assignment took. That is the field's own value from 144 and
// nothing else; it is the difference between the six position forms answering a
// null dereference at 989 and answering a parcel.
//
// **No clock line, and why.** `GetDayFractionTime` (1013-1018) reads
// `Util.UnixTimeSinceEpochSecs()` at 1016, inside the method, and there is no
// injection seam, so Q461's set and Q803's both carry
// `clock t <before> <after> answer <value>` lines and answer `ClockRecorded`.
// This set carries none and answers `ClockRecorded` false, because no line it
// records depends on that clock's *answer* — the clock is read and its answer
// thrown away, which is a measurement and not an assumption. `SKY_SUN` and
// `SKY_MOON` (20832-20851) are the only arms that reach it: each calls
// `GetSunRot(pos)`/`GetSunDir(pos)`/`GetMoonRot(pos)`/`GetMoonDir(pos)`
// (1111-1131), which hand `GetEnvironment(pos.X, pos.Y)` and `pos.Z` to the
// environment overloads at 1038-1058, and each of those evaluates
// `GetDayFractionTime(env)` as an argument at 1040, 1046, 1052 and 1058 — so
// the clock **is** read four times per sun-and-moon case. Its answer is then
// discarded, because `getPositions_sundir`/`sunrot`/`moondir`/`moonrot`
// (`ViewerEnvironment.cs` 700-784) each assign `Vector3.Zero` or
// `Quaternion.Identity` at 702, 724, 745 and 767 and return false at 705-706,
// 727-728, 748-749 and 770-771 — **before `dayfrac` is read at 708, 730, 751
// and 773** — because `FindTrack` (573-593) walks `Cycle.skyTrack0` and
// `Cycle.skyTracks`, `Cycle` is a **private** field (`ViewerEnvironment.cs` 78)
// so the rig cannot install a track, `skyTrack0` is an empty list and
// `skyTracks` is an array of three nulls (`ViewerDaycycle.cs` 57-58).
// `split-parcel-sky` and `split-region-sky` are the measurement of that over
// both environments: the sky answers the same at either position, and the split
// this file shows is in the day pair alone. Three times of day still cannot be
// in a recording of this seam, for the reason
// `tools/script-oracle/naming/118-sun-moon-day.md` and docs/found/Q462.md
// record; they are not needed here, and the recording is therefore reproducible
// byte for byte.
//
// **The three refusals are Q461's three, word for word.** The null host at
// 20903, the null land channel at 20904 and 20964 and the null environment
// inside `GetEnvironment(pos)` at 993 are the same three states
// `scene_sun_moon_day.rs` already carries as `gone_host`, `gone_land_channel`
// and `gone_environment`, and this rig reaches none of them: the host and the
// channel are both installed, and `GetRegionEnvironment` (1007-1010) answers
// the rig's object. So no refusal line is recorded and none can be; the
// `-1` at 20901, 20907, 20911, 20961, 20967 and 20971 is a literal that equals
// `ENV_NOT_EXPERIENCE`'s value by coincidence (`SlConst.cs` 80-85) and the only
// success code any of the three reaches is `ENV_OK = 1` (SlConst.cs 80). The
// two `-1`s this file does record are the gate's, at 20907 and 20967.
//
// The Rust compare is the row's own module under
// `crates/ferroan-scripting/tests/` or `crates/ferroan-scene/src/frame/tests/`;
// it is not this file's, and this file writes no `call` line of the shape
// Q491's does, because none of the three bodies sleeps and a region start
// therefore does not park at a first case.

using Nini.Config;
using OpenSim.Region.CoreModules.World.LightShare;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class EnvironmentSet : RecordingSet
    {
        public override string Name => "environment";

        public override string Record(string revision, bool yengine) =>
            RunEnvironment(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("environment-get.lsl", EnvironmentScript(EnvironmentGetCases)),
                ("environment-split.lsl", EnvironmentScript(EnvironmentSplitCases)),
                ("environment-set.lsl", EnvironmentScript(EnvironmentSetCases)),
                ("environment-refused.lsl", EnvironmentScript(EnvironmentRefusedCases)),
                ("environment-replace.lsl", EnvironmentScript(EnvironmentReplaceCases)),
                ("environment-nothing.lsl", EnvironmentScript(EnvironmentNothingCases)),
                ("environment-convert.lsl", EnvironmentScript(EnvironmentConvertCases)),
                ("environment-cases.txt", EnvironmentCaseText()),
            };
    }

    // ── The identifiers and the rig's numbers ────────────────────────────────
    //
    // These come before the case arrays and not after them because a C# static
    // field initialiser reads the fields the text it builds names in
    // *declaration* order: a case array whose statements interpolate a
    // `static readonly` field declared below it would encode the nil UUID or
    // the zero vector, and the recording would then carry positions no part of
    // the scene answers. Every id here is a value no other set uses.

    /// <summary>The part's owner: the agent the admitted gate asks about.</summary>
    private static readonly UUID EnvironmentOwner = new("00000000-0000-0000-0000-000000004621");

    /// <summary>An owner that is not the parcel's, which is what the gate refuses.</summary>
    private static readonly UUID EnvironmentStranger = new("00000000-0000-0000-0000-000000004622");

    /// <summary>The two parcels' ids, band A the one the caller owns.</summary>
    private static readonly UUID EnvironmentParcelA = new("00000000-0000-0000-0000-000000004623");
    private static readonly UUID EnvironmentParcelB = new("00000000-0000-0000-0000-000000004624");

    /// <summary>The two script parts' inventory keys.</summary>
    private static readonly UUID EnvironmentPartKey = new("00000000-0000-0000-0000-000000004625");
    private static readonly UUID EnvironmentStrangerKey = new("00000000-0000-0000-0000-000000004626");

    private const string EnvironmentPrimName = "Q462 environment prim";
    private const string EnvironmentStrangerPrimName = "Q462 stranger prim";

    /// <summary>
    /// `ParcelFlags.AllowOtherScripts`, the bit
    /// `PhloxEngine.ParcelAllowsScripts`
    /// (`Source/Phlox.ScriptEngine/PhloxEngine.cs` 1487-1494) reads at 1491: a
    /// band the part rezzes in must be owned by the part (1490) or carry the
    /// bit, or the script never starts and the stranger's refusals could not be
    /// recorded. Both bands carry it, as Q491's do. The `0x2` is Q491's reading
    /// of the bit (`Sets/ParcelMediaMusic.cs` 160-165) and is taken as given
    /// here: the enum is not declared anywhere under the pin's `Source/`, so it
    /// comes from a referenced assembly and the value cannot be read at this
    /// revision. The literal is passed and the enum is never named, which is
    /// also why `GroupPowers` at 20904 is passed as `0`.
    /// </summary>
    private const uint EnvironmentScripts = 0x2;

    /// <summary>
    /// The two day cycles the rig sets, and neither is `ViewerEnvironment.cs`
    /// 79-80's initialiser, so no section can be answered by a default.
    /// </summary>
    private const int EnvironmentRigRegionLength = 7200;
    private const int EnvironmentRigRegionOffset = 1800;
    private const int EnvironmentRigParcelLength = 86400;
    private const int EnvironmentRigParcelOffset = 43200;

    /// <summary>
    /// The four read positions. Band A is `[0, 128)` in integer metres and
    /// carries a `ViewerEnvironment` of its own; band B is `[128, 256)` and
    /// carries none, so a read there falls through at 993 to
    /// `m_scene.RegionEnvironment ?? m_DefaultEnv`; and the last is past both,
    /// where `ParcelLandChannel.At` answers null and the same fall-through runs
    /// through the `lo != null` test at 990 instead. The stranger's part
    /// rezzes inside band A at a different point, so the position the gate
    /// truncates and the position the read battery uses are not the same number.
    /// </summary>
    private static readonly Vector3 EnvironmentAtParcel = new(12.5f, 12.5f, 23f);
    private static readonly Vector3 EnvironmentAtStranger = new(40f, 60f, 23f);
    private static readonly Vector3 EnvironmentAtRegion = new(200.5f, 12.5f, 23f);
    private static readonly Vector3 EnvironmentAtOutside = new(300f, 12.5f, 23f);

    private static readonly string EnvironmentAtParcelText = EnvironmentVec(EnvironmentAtParcel);
    private static readonly string EnvironmentAtStrangerText = EnvironmentVec(EnvironmentAtStranger);
    private static readonly string EnvironmentAtRegionText = EnvironmentVec(EnvironmentAtRegion);
    private static readonly string EnvironmentAtOutsideText = EnvironmentVec(EnvironmentAtOutside);

    // ── The cases ────────────────────────────────────────────────────────────

    /// <summary>
    /// One case: its name and the statements it runs, indented into the
    /// `state_entry`. Every case says exactly one line on channel 0, which is
    /// what the run counts; the debug-channel shouts a case raises are recorded
    /// beside it and are not counted.
    /// </summary>
    private readonly record struct EnvironmentCase(string Name, string Statements);

    /// <summary>One indented statement.</summary>
    private static string EnvironmentStep(string statement) => "        " + statement + ";";

    /// <summary>A read case: one `llGetEnvironment`, its length and its elements.</summary>
    private static EnvironmentCase EnvironmentGet(string name, string at, string list) =>
        new(name,
            EnvironmentStep($"envValues = llGetEnvironment({at}, {list})") + "\n"
            + EnvironmentStep(
                $"llSay(0, \"{name} \" + (string)llGetListLength(envValues)"
                + " + \" \" + llDumpList2String(envValues, \"|\"))"));

    /// <summary>
    /// A write case: one `llSetEnvironment` over <paramref name="at"/>, its
    /// return code, and the region's day pair read back after it. The read-back
    /// is at the region position and not at <paramref name="at"/>, because
    /// 20910 takes `GetRegionEnvironment()` and writes that object whatever
    /// `pos` said.
    /// </summary>
    private static EnvironmentCase EnvironmentWrite(string name, string at, string list) =>
        new(name,
            EnvironmentStep($"envCode = llSetEnvironment({at}, {list})") + "\n"
            + EnvironmentStep(
                $"llSay(0, \"{name} \" + (string)envCode"
                + $" + \" \" + llDumpList2String(llGetEnvironment({EnvironmentAtRegionText}, [200, 201]), \"|\"))"));

    /// <summary>
    /// A replace case: one `llReplaceEnvironment` with its five arguments as
    /// written, its return code, and the region's day pair read back after it.
    /// </summary>
    private static EnvironmentCase EnvironmentReplace(
        string name, string at, string environment, string track,
        string dayLength, string dayOffset) =>
        new(name,
            EnvironmentStep(
                $"envCode = llReplaceEnvironment({at}, {environment}, {track}, {dayLength}, {dayOffset})")
            + "\n"
            + EnvironmentStep(
                $"llSay(0, \"{name} \" + (string)envCode"
                + $" + \" \" + llDumpList2String(llGetEnvironment({EnvironmentAtRegionText}, [200, 201]), \"|\"))"));

    /// <summary>
    /// `llGetEnvironment` over every parameter the switch answers, in the order
    /// the switch's own cases are written (20824-20887): `ENV_DAY_LENGTH` 200
    /// (20826), `ENV_DAY_OFFSET` 201 (20829), `SKY_SUN` 14 (20832), `SKY_MOON`
    /// 9 (20841), `SKY_TRACKS` 15 (20852), `SKY_AMBIENT` 0 (20860),
    /// `SKY_GAMMA` 5 (20863), `SKY_GLOW` 6 (20866), `SKY_STAR_BRIGHTNESS` 13
    /// (20870), `SKY_DOME` 4 (20873) and `SKY_CLOUDS` 2 (20878) — the nine
    /// `SKY_*` values at `SlConst.cs` 385-393 — then the eleven in one list, so
    /// the walk's own order is readable, then the two unknown-parameter cases
    /// and the empty list. Every read is at band A, which carries the rig's
    /// parcel environment, so the two day answers are 86400 and 43200.
    /// </summary>
    private static readonly EnvironmentCase[] EnvironmentGetCases =
    {
        EnvironmentGet("get-200", EnvironmentAtParcelText, "[200]"),
        EnvironmentGet("get-201", EnvironmentAtParcelText, "[201]"),
        EnvironmentGet("get-14-sun", EnvironmentAtParcelText, "[14]"),
        EnvironmentGet("get-9-moon", EnvironmentAtParcelText, "[9]"),
        EnvironmentGet("get-15-tracks", EnvironmentAtParcelText, "[15]"),
        EnvironmentGet("get-0-ambient", EnvironmentAtParcelText, "[0]"),
        EnvironmentGet("get-5-gamma", EnvironmentAtParcelText, "[5]"),
        EnvironmentGet("get-6-glow", EnvironmentAtParcelText, "[6]"),
        EnvironmentGet("get-13-stars", EnvironmentAtParcelText, "[13]"),
        EnvironmentGet("get-4-dome", EnvironmentAtParcelText, "[4]"),
        EnvironmentGet("get-2-clouds", EnvironmentAtParcelText, "[2]"),
        EnvironmentGet("get-switch-order", EnvironmentAtParcelText,
            "[200, 201, 14, 9, 15, 0, 5, 6, 13, 4, 2]"),
        // One unknown parameter: the `default` at 20888-20891 shouts its own
        // number and adds nothing, so the list stays empty.
        EnvironmentGet("get-unknown-one", EnvironmentAtParcelText, "[999]"),
        // Two, in the order the walk meets them: two shouts, which is what the
        // bridge's one-shout `shout` field cannot carry.
        EnvironmentGet("get-unknown-two", EnvironmentAtParcelText, "[999, 998]"),
        EnvironmentGet("get-empty", EnvironmentAtParcelText, "[]"),
    };

    /// <summary>
    /// The parcel-versus-region split, over the two day parameters and over the
    /// two sky parameters that reach `GetDayFractionTime`. The first three read
    /// the same pair through three different routes to 993: a parcel that
    /// carries an environment (990-991), a parcel that carries none, and no
    /// parcel at all. The last two are the sky over both environments, and they
    /// answer alike because the track is absent at every altitude.
    /// </summary>
    private static readonly EnvironmentCase[] EnvironmentSplitCases =
    {
        EnvironmentGet("split-parcel-day", EnvironmentAtParcelText, "[200, 201]"),
        EnvironmentGet("split-region-day", EnvironmentAtRegionText, "[200, 201]"),
        EnvironmentGet("split-outside-day", EnvironmentAtOutsideText, "[200, 201]"),
        EnvironmentGet("split-parcel-sky", EnvironmentAtParcelText, "[14, 9]"),
        EnvironmentGet("split-region-sky", EnvironmentAtRegionText, "[14, 9]"),
    };

    /// <summary>
    /// `llSetEnvironment` from the part whose owner is the parcel's. The window
    /// at 20926 is `[14400, 604800]` inclusive at both ends, the offset at
    /// 20934-20941 is written unconditionally, and the last case reads the
    /// parcel afterwards to show the battery wrote the region and not it.
    /// </summary>
    private static readonly EnvironmentCase[] EnvironmentSetCases =
    {
        EnvironmentWrite("set-length-inside", EnvironmentAtParcelText, "[200, 28800]"),
        // Below the window: the test at 20926 is a range test and not a clamp,
        // so the value is dropped and `changed` stays false for this case.
        EnvironmentWrite("set-length-below", EnvironmentAtParcelText, "[200, 14399]"),
        EnvironmentWrite("set-length-above", EnvironmentAtParcelText, "[200, 604801]"),
        EnvironmentWrite("set-length-low-edge", EnvironmentAtParcelText, "[200, 14400]"),
        EnvironmentWrite("set-length-high-edge", EnvironmentAtParcelText, "[200, 604800]"),
        EnvironmentWrite("set-offset-negative", EnvironmentAtParcelText, "[201, -7200]"),
        EnvironmentWrite("set-offset-zero", EnvironmentAtParcelText, "[201, 0]"),
        EnvironmentWrite("set-both", EnvironmentAtParcelText, "[200, 40000, 201, 1234]"),
        // The one-short walk at 20914: `0 < 1 - 1` is false, so nothing runs.
        EnvironmentWrite("set-one-element", EnvironmentAtParcelText, "[200]"),
        // `0 < 3 - 1` runs once at i = 0 and writes the first pair; the third
        // element is never read as a key.
        EnvironmentWrite("set-three-elements", EnvironmentAtParcelText, "[200, 50000, 201]"),
        // `0 < 0 - 1` is false in the CLR, where the loop never runs; a Rust
        // transcription of the bound underflows here.
        EnvironmentWrite("set-empty", EnvironmentAtParcelText, "[]"),
        // The `default` at 20943-20945 shouts and adds nothing, and the call
        // still answers `ENV_OK`.
        EnvironmentWrite("set-unknown", EnvironmentAtParcelText, "[999, 1]"),
        EnvironmentGet("set-parcel-untouched", EnvironmentAtParcelText, "[200, 201]"),
    };

    /// <summary>
    /// `llSetEnvironment` and `llReplaceEnvironment` from a part whose owner is
    /// **not** the parcel's, rezzed inside the same band. The gate at
    /// 20903-20904 and 20963-20964 refuses, each shout is its own debug-channel
    /// line, and the region's day pair read before and after is the same pair:
    /// a refusal writes nothing. The two reads at the end are the getter from
    /// the same stranger's part, which answers because 20807-20895 has no
    /// permission arm at all.
    /// </summary>
    private static readonly EnvironmentCase[] EnvironmentRefusedCases =
    {
        EnvironmentGet("refuse-region-before", EnvironmentAtRegionText, "[200, 201]"),
        EnvironmentWrite("refuse-set", EnvironmentAtStrangerText, "[200, 55555]"),
        EnvironmentReplace("refuse-replace", EnvironmentAtStrangerText, "\"\"", "0", "55555", "0"),
        EnvironmentReplace("refuse-replace-negative", EnvironmentAtStrangerText, "\"\"", "0", "-5", "-5"),
        EnvironmentGet("refuse-region-after", EnvironmentAtRegionText, "[200, 201]"),
        EnvironmentGet("read-parcel", EnvironmentAtParcelText, "[200, 201]"),
        EnvironmentGet("read-region", EnvironmentAtRegionText, "[200, 201]"),
    };

    /// <summary>
    /// `llReplaceEnvironment` from the part whose owner is the parcel's.
    /// `Math.Clamp(day_length, 14400, 604800)` at 20977 runs only under
    /// `day_length > 0` at 20975, and `day_offset != -1` at 20980 is the only
    /// test the offset has, so `-1` skips and `0` writes. `track` appears in no
    /// statement of the body (20957), which `replace-track-huge` carries: a
    /// track value the pin would never use and the day fields still apply.
    /// `replace-pos-far` carries the dropped `pos`.
    /// </summary>
    private static readonly EnvironmentCase[] EnvironmentReplaceCases =
    {
        EnvironmentReplace("replace-length-low", EnvironmentAtParcelText, "\"\"", "0", "100", "0"),
        EnvironmentReplace("replace-length-high", EnvironmentAtParcelText, "\"\"", "0", "700000", "0"),
        EnvironmentReplace("replace-length-inside", EnvironmentAtParcelText, "\"\"", "0", "30000", "-1"),
        EnvironmentReplace("replace-length-zero", EnvironmentAtParcelText, "\"\"", "0", "0", "-1"),
        EnvironmentReplace("replace-length-negative", EnvironmentAtParcelText, "\"\"", "0", "-1", "-1"),
        EnvironmentReplace("replace-offset-zero", EnvironmentAtParcelText, "\"\"", "0", "-1", "0"),
        EnvironmentReplace("replace-offset-negative", EnvironmentAtParcelText, "\"\"", "0", "-1", "-43200"),
        EnvironmentReplace("replace-track-huge", EnvironmentAtParcelText, "\"\"", "2147483647", "34000", "-1"),
        // The row's asset clause, recorded as what the pin answers for a name:
        // the day fields apply, the return is `ENV_OK`, and 20995-20998 logs
        // the string and nothing else. There is no fetch to observe.
        EnvironmentReplace("replace-environment-named", EnvironmentAtParcelText,
            "\"q462-eep-asset\"", "0", "37000", "-1"),
        // The `pos` outside every band, admitted anyway: the gate reads the
        // host's position at 20963-20964 and not the argument.
        EnvironmentReplace("replace-pos-far", EnvironmentAtOutsideText, "\"\"", "0", "39000", "-1"),
    };

    /// <summary>
    /// The two cases that write nothing, in a section of their own so the run
    /// can require the region environment's `version` not to move across them.
    /// Both fields skipped leaves `changed` false at 20986, so neither
    /// `StoreOnRegion` nor `WindlightRefresh` runs; on a rig where neither
    /// reaches a viewer that guard has no other observable, and this is it.
    /// `replace-owner` carries two cases that also skip both fields
    /// (`replace-length-zero` and `replace-length-negative`) and its version is
    /// recorded but not asserted; the point of this section is that the run
    /// *requires* the number still, so a guard that came out would redden it.
    /// </summary>
    private static readonly EnvironmentCase[] EnvironmentNothingCases =
    {
        EnvironmentReplace("skip-both", EnvironmentAtParcelText, "\"\"", "0", "0", "-1"),
        EnvironmentReplace("skip-both-named", EnvironmentAtParcelText, "\"q462-eep-asset\"", "0", "-1", "-1"),
    };

    /// <summary>
    /// The `Convert.ToInt32` conversion at 20821 and 20917 over the element
    /// shapes an LSL list can carry. The first sixteen read: the getter's
    /// `default` at 20890 shouts the converted number, so the shout is the
    /// witness of the conversion and the returned list is its other half. The
    /// fourteenth shape a list can carry, a list, is not among them: the pin's
    /// compiler refuses the literal at `TypesVisitor.cs` 852-853, so no script
    /// can put one in and the file's prose carries the reason. The
    /// last seven write: the value conversion at 20925 and 20937 sits under
    /// `catch { }` at 20932 and 20941, so a shape that throws leaves the field
    /// as it was and `changed` false.
    /// </summary>
    private static readonly EnvironmentCase[] EnvironmentConvertCases =
    {
        // Half to even: 14400.5 answers 14400 and 14401.5 answers 14402, where
        // a truncating cast answers 14400 and 14401.
        EnvironmentGet("conv-half-even-low", EnvironmentAtParcelText, "[14400.5]"),
        EnvironmentGet("conv-half-even-high", EnvironmentAtParcelText, "[14401.5]"),
        // A float that rounds *onto* a parameter the switch answers: 200.9 reads
        // 201, so this returns the day offset and shouts nothing.
        EnvironmentGet("conv-float-is-param", EnvironmentAtParcelText, "[200.9]"),
        // A float the checked conversion cannot hold throws OverflowException,
        // which 20822's catch turns into a skipped element: no shout, no answer.
        EnvironmentGet("conv-float-overflow", EnvironmentAtParcelText, "[1.0e30]"),
        EnvironmentGet("conv-string-number", EnvironmentAtParcelText, "[\"200\"]"),
        // A string the engine's own list getter would take a different route
        // over: `LSLList.GetLSLIntegerItem` hands a string to
        // `Util.Encoding.CastToInt` (LSLList.cs 429-431), which is not
        // `Convert.ToInt32` and whose body is not in the pin's `Source/`, so
        // what it answers for `0x1F` was not read and is not claimed. What this
        // case witnesses is the pin's side: `Convert.ToInt32` refuses it, 20822
        // skips the element, and the shout the switch would have made never
        // happens.
        EnvironmentGet("conv-string-hex", EnvironmentAtParcelText, "[\"0x1F\"]"),
        EnvironmentGet("conv-string-text", EnvironmentAtParcelText, "[\"abc\"]"),
        EnvironmentGet("conv-string-empty", EnvironmentAtParcelText, "[\"\"]"),
        EnvironmentGet("conv-string-overflow", EnvironmentAtParcelText, "[\"2147483648\"]"),
        EnvironmentGet("conv-string-negative", EnvironmentAtParcelText, "[\"-2147483648\"]"),
        // The whitespace set `NumberStyles.Integer` trims, which is six code
        // points — U+0009 through U+000D and U+0020 — and Rust's
        // `char::is_ascii_whitespace` carries five of them, dropping U+000B,
        // while `char::is_whitespace` is far wider, taking the nineteen Unicode
        // spaces `Convert.ToInt32` refuses. The grammar offers no escape for a
        // vertical tab inside a string literal (`LSL.g4`'s `STRING_LITERAL`
        // 263-265 and `ESC_SEQ` 267-270 allow `\t`, `\n`, `\"` and `\\` and
        // nothing else), so `llBase64ToString`
        // (`LSLSystemAPI.cs` 15819) is the route, and the base64 is what makes
        // the case reproducible: the pin decodes it, UTF-8-decodes the bytes
        // and hands `Convert.ToInt32` the result, so the recorded answer is the
        // pin's own over a vertical tab. Leading and trailing are separate
        // facts, and the last case is the guard against over-widening: U+0085
        // is a Unicode space, `Convert.ToInt32` throws `FormatException` on it,
        // 20822 skips the element and the shout never happens.
        EnvironmentGet("conv-string-vertical-tab", EnvironmentAtParcelText, "[llBase64ToString(\"CzIwMA==\")]"),
        EnvironmentGet("conv-string-vertical-tab-trail", EnvironmentAtParcelText, "[llBase64ToString(\"MjAwCw==\")]"),
        EnvironmentGet("conv-string-nel", EnvironmentAtParcelText, "[llBase64ToString(\"woUyMDA=\")]"),
        // A vector and a rotation each throw InvalidCastException and are
        // refused. A nested list would be the third, but the pin's compiler
        // refuses the literal itself — "A list can not contain another list",
        // `TypesVisitor.cs` 852-853, which types every element expression and so
        // refuses a list-typed variable as readily as a nested literal — and a
        // `null` element would answer 0 and is unreachable from LSL. Neither has
        // a case; both arms stay code parity on the Rust side, where the frame
        // is handed the element directly.
        EnvironmentGet("conv-vector", EnvironmentAtParcelText, "[<1,2,3>]"),
        EnvironmentGet("conv-rotation", EnvironmentAtParcelText, "[<1,2,3,0>]"),
        // The walk's own order over four shapes: 14400 shouts, 200 answers, the
        // string is skipped, 201 answers.
        EnvironmentGet("conv-mixed", EnvironmentAtParcelText, "[14400.5, 200, \"0x1F\", 201]"),
        EnvironmentWrite("conv-value-half-low", EnvironmentAtParcelText, "[200, 14400.5]"),
        EnvironmentWrite("conv-value-half-high", EnvironmentAtParcelText, "[200, 14401.5]"),
        EnvironmentWrite("conv-value-string", EnvironmentAtParcelText, "[200, \"28800\"]"),
        EnvironmentWrite("conv-value-hex", EnvironmentAtParcelText, "[200, \"0x1F\"]"),
        EnvironmentWrite("conv-value-overflow", EnvironmentAtParcelText, "[200, 1.0e30]"),
        EnvironmentWrite("conv-value-vector", EnvironmentAtParcelText, "[200, <1,2,3>]"),
        // The value side of the same conversion, at 20925 and 20937 under
        // `catch { }`. The value is 14400 and not the 28800 the three cases
        // above it left, so the read-back moves and the recording witnesses the
        // pin *taking* a vertical-tab-padded value rather than merely surviving
        // one: 28800 would have read back a fourth time, which is also what a
        // refused write reads.
        EnvironmentWrite("conv-value-vertical-tab", EnvironmentAtParcelText, "[200, llBase64ToString(\"CzE0NDAw\")]"),
    };

    /// <summary>One section's run: the cases, and the part whose owner the gate asks about.</summary>
    private readonly record struct EnvironmentRun(string Section, EnvironmentCase[] Cases, bool Stranger);

    private static readonly EnvironmentRun[] EnvironmentRuns =
    {
        new("get-parameters", EnvironmentGetCases, false),
        new("get-day-split", EnvironmentSplitCases, false),
        new("set-owner", EnvironmentSetCases, false),
        new("set-refused", EnvironmentRefusedCases, true),
        new("replace-owner", EnvironmentReplaceCases, false),
        new("replace-nothing", EnvironmentNothingCases, false),
        new("convert-shapes", EnvironmentConvertCases, false),
    };

    // ── The run ──────────────────────────────────────────────────────────────

    private static string RunEnvironment(string revision, bool yengine)
    {
        Require(!yengine, "the environment recording runs Phlox only, and YEngine is up on the scene");
        using var h = EnvironmentHarness(yengine);
        EnvironmentRig rig = EnvironmentSetup(h);

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        sb.Append(EnvironmentRigLines(rig));

        foreach (EnvironmentRun run in EnvironmentRuns)
        {
            // The version the section starts at, which `replace-nothing`
            // requires it not to move.
            int before = rig.Region.version;
            sb.Append(EnvironmentRunSection(h, rig, run));
            Line(sb, "stored-version " + rig.Region.version.ToString(CultureInfo.InvariantCulture));
            if (run.Section == "replace-nothing")
            {
                Require(
                    rig.Region.version == before,
                    $"the {run.Section} section moved the region environment's version from {before} to "
                        + rig.Region.version.ToString(CultureInfo.InvariantCulture)
                        + ", so a store ran where both of its cases skip both fields");
            }
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness with the pin's chat module and the pin's own
    /// `DefaultPermissionsModule`, the shape Q491's set uses
    /// (`ParcelMediaMusic.cs` 1006-1015). The module is what makes the gate a
    /// real answer: `Scene.Permissions.CanEditParcelProperties`
    /// (Scene.Permissions.cs 942-954) walks `OnEditParcelProperties` and
    /// returns `true` at 953 when no handler subscribed, so without it the
    /// refusal at 20906 could not be recorded. Its `Initialise` reads
    /// `permissionmodules` and `serverside_object_permissions` from
    /// `[Startup]`/`[Permissions]` (PermissionsModule.cs 143-158) and an empty
    /// config leaves both at their shipped defaults, so enforcement is on and
    /// `m_bypassPermissions` is false at 1408.
    /// </summary>
    private static SchedulerHarness EnvironmentHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(
            h.Scene, h.Config, new ChatModule(), new DefaultPermissionsModule());
        Require(
            h.Scene.RequestModuleInterface<IPermissionsModule>() != null,
            "the permissions module did not register");
        return h;
    }

    /// <summary>
    /// The scene this row reads: the two bands, the two day cycles, the module
    /// and the two parts. Everything it depends on is required here, before a
    /// line is written, so a pin that grows the module a land channel of its own
    /// or a scene that stops resolving the permissions module fails the run
    /// rather than recording a line the rig can no longer produce.
    /// </summary>
    private readonly record struct EnvironmentRig(
        EnvironmentModule Module,
        IEnvironmentModule Api,
        ViewerEnvironment Region,
        ViewerEnvironment Parcel,
        ParcelLandChannel Channel,
        ILandObject BandA,
        ILandObject BandB,
        SceneObjectPart Part,
        SceneObjectPart StrangerPart);

    private static EnvironmentRig EnvironmentSetup(SchedulerHarness h)
    {
        Require(
            h.Scene.RegionInfo != null,
            "the harness scene carries no RegionInfo, so AddRegion cannot read the region id");

        // The land channel, over the harness's own. `SceneHelpers.SetupScene`
        // installs a `TestLandChannel` whose `GetLandObject` answers a fresh
        // default `LandData` for every position, so neither a parcel's
        // environment nor its owner could be read back.
        var channel = new ParcelLandChannel(h.Scene);
        channel.Add(0, 128, EnvironmentParcelA, EnvironmentOwner, UUID.Zero, false,
            EnvironmentScripts, "q462-parcel");
        channel.Add(128, 256, EnvironmentParcelB, EnvironmentStranger, UUID.Zero, false,
            EnvironmentScripts, "q462-other");
        h.Scene.LandChannel = channel;
        Require(
            ReferenceEquals(h.Scene.LandChannel, channel),
            "the scene did not take the recorded land channel");

        var region = new ViewerEnvironment
        {
            DayLength = EnvironmentRigRegionLength,
            DayOffset = EnvironmentRigRegionOffset,
        };
        var parcel = new ViewerEnvironment
        {
            DayLength = EnvironmentRigParcelLength,
            DayOffset = EnvironmentRigParcelOffset,
        };
        h.Scene.RegionEnvironment = region;

        // The module, registered the way Q803 registers it and not through
        // `SetupSceneModules`, whose `RegionLoaded` pass (SceneHelpers.cs
        // 416-419) would disable it at 124-128 for want of an `IEstateModule`,
        // and whose tail at 199-203 would null the region environment set above.
        var config = new IniConfigSource();
        config.AddConfig("ClientStack.LindenCaps").Set("Cap_EnvironmentSettings", "localhost");
        var module = new EnvironmentModule();
        module.Initialise(config);
        module.AddRegion(h.Scene);
        IEnvironmentModule api = h.Scene.RequestModuleInterface<IEnvironmentModule>();
        Require(api != null, "the scene does not resolve the IEnvironmentModule the module registered");
        Require(
            ReferenceEquals(api, module),
            "the scene resolved a different IEnvironmentModule than the one it registered");

        // The one field `RegionLoaded` would have assigned at 144, assigned
        // here. It is `private ILandChannel m_landChannel` (58) and 144 is the
        // only statement in the file that writes it.
        var field = typeof(EnvironmentModule).GetField(
            "m_landChannel", BindingFlags.NonPublic | BindingFlags.Instance);
        Require(
            field != null,
            "EnvironmentModule carries no m_landChannel field, so the rig cannot install the land "
                + "channel the way RegionLoaded (144) would and the six position forms answer a null dereference");
        field.SetValue(module, h.Scene.LandChannel);
        Require(
            ReferenceEquals(field.GetValue(module), h.Scene.LandChannel),
            "the module did not take the recorded land channel");

        ILandObject bandA = channel.GetLandObject(EnvironmentAtParcel.X, EnvironmentAtParcel.Y);
        ILandObject bandB = channel.GetLandObject(EnvironmentAtRegion.X, EnvironmentAtRegion.Y);
        Require(bandA != null && bandA.LandData != null,
            "the channel answers no parcel at the band-a read position");
        Require(bandB != null && bandB.LandData != null,
            "the channel answers no parcel at the band-b read position");
        bandA.LandData.Environment = parcel;
        Require(
            bandB.LandData.Environment == null,
            "band b carries an environment of its own, so the fall-through at 993 has no case");
        Require(
            ReferenceEquals(channel.GetLandObject(EnvironmentAtParcel.X, EnvironmentAtParcel.Y), bandA),
            "the channel answers a fresh land object per lookup, so a band cannot hold a state between two reads");
        Require(
            channel.GetLandObject(EnvironmentAtOutside.X, EnvironmentAtOutside.Y) == null,
            "the channel answers a parcel past both bands, so the no-parcel arm at 990 has no case");

        // The gate, probed before anything is recorded.
        Require(
            h.Scene.Permissions.CanEditParcelProperties(EnvironmentOwner, bandA, 0, false),
            "the permissions module does not admit the parcel's owner, so the admitted case cannot be recorded");
        Require(
            !h.Scene.Permissions.CanEditParcelProperties(EnvironmentStranger, bandA, 0, false),
            "the permissions module admits a stranger on the parcel, so the refusal case cannot be recorded");

        Require(
            ReferenceEquals(api.GetRegionEnvironment(), region),
            "GetRegionEnvironment answered an environment other than the one the scene carries");

        SceneObjectPart part = EnvironmentAddPart(
            h, EnvironmentOwner, EnvironmentPartKey, EnvironmentPrimName, EnvironmentAtParcel);
        SceneObjectPart stranger = EnvironmentAddPart(
            h, EnvironmentStranger, EnvironmentStrangerKey, EnvironmentStrangerPrimName, EnvironmentAtStranger);

        return new EnvironmentRig(module, api, region, parcel, channel, bandA, bandB, part, stranger);
    }

    /// <summary>
    /// The part the scripts run in, owned by <paramref name="owner"/> and
    /// rezzed at <paramref name="at"/> inside band A, built the way every
    /// recording set's is so the answers carry the owner the pin's
    /// `m_host.OwnerID` reads at 20903 and the position its gate truncates.
    /// </summary>
    private static SceneObjectPart EnvironmentAddPart(
        SchedulerHarness h, UUID owner, UUID key, string name, Vector3 at)
    {
        var part = new SceneObjectPart(owner, PrimitiveBaseShape.Default, Vector3.Zero,
            Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = key,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the script's part");
        Require(part.AbsolutePosition == at,
            "the part did not take the position the gate and the band lookup read");
        return part;
    }

    /// <summary>
    /// One `llSay` line per case, plus the two declarations the cases assign to.
    /// The declarations are here and not per case because a C# block cannot
    /// declare one name twice, and every case needs a list and a return code.
    /// </summary>
    private static string EnvironmentScript(EnvironmentCase[] cases)
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        sb.Append("        list envValues;\n");
        sb.Append("        integer envCode;\n");
        foreach (EnvironmentCase case_ in cases) sb.Append(case_.Statements).Append('\n');
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>Every section's cases, tab separated: section, name, statements.</summary>
    private static string EnvironmentCaseText()
    {
        var sb = new StringBuilder();
        foreach (EnvironmentRun run in EnvironmentRuns)
        {
            foreach (EnvironmentCase case_ in run.Cases)
            {
                sb.Append(run.Section).Append('\t')
                    .Append(case_.Name).Append('\t')
                    .Append(case_.Statements.Replace("\n        ", " | ")).Append('\n');
            }
        }

        return sb.ToString();
    }

    // ── The recorded lines ───────────────────────────────────────────────────

    /// <summary>
    /// The rig's own lines: the module, the two day cycles, the two bands, the
    /// three references the rig depends on, the two parts and the two gate
    /// answers. No `engine` line, as Q803's rig section has none: no script has
    /// run yet, so the engine has no bearing on any value below it.
    /// </summary>
    private static StringBuilder EnvironmentRigLines(EnvironmentRig rig)
    {
        var sb = new StringBuilder();
        Line(sb, "section rig");
        Line(sb, "module-name " + rig.Module.Name);
        Require(rig.Module.Name == "EnvironmentModule",
            $"the module's name is {rig.Module.Name}, not the pin's");
        Line(sb, "region-day-length " + EnvironmentRigRegionLength.ToString(CultureInfo.InvariantCulture));
        Line(sb, "region-day-offset " + EnvironmentRigRegionOffset.ToString(CultureInfo.InvariantCulture));
        Line(sb, "parcel-day-length " + EnvironmentRigParcelLength.ToString(CultureInfo.InvariantCulture));
        Line(sb, "parcel-day-offset " + EnvironmentRigParcelOffset.ToString(CultureInfo.InvariantCulture));
        Line(sb, "region-environment-is-the-scene-object true");

        var bands = rig.Channel.Bands();
        Require(bands.Count == 2, $"the recorded channel serves {bands.Count} bands, not two");
        Line(sb, EnvironmentBandLine("band-a", bands[0], "parcel"));
        Line(sb, EnvironmentBandLine("band-b", bands[1], "none"));
        Line(sb, "band-a-land-object-is-stable true");
        Line(sb, "module-land-channel-is-the-scene-object true");

        Line(sb, "part-owner " + rig.Part.OwnerID.ToString());
        Line(sb, "part-position " + F(rig.Part.AbsolutePosition.X) + " "
            + F(rig.Part.AbsolutePosition.Y) + " " + F(rig.Part.AbsolutePosition.Z));
        Line(sb, "stranger-owner " + rig.StrangerPart.OwnerID.ToString());
        Line(sb, "stranger-position " + F(rig.StrangerPart.AbsolutePosition.X) + " "
            + F(rig.StrangerPart.AbsolutePosition.Y) + " " + F(rig.StrangerPart.AbsolutePosition.Z));
        Line(sb, "gate-owner-admitted true");
        Line(sb, "gate-stranger-refused false");
        Line(sb, "stored-version " + rig.Region.version.ToString(CultureInfo.InvariantCulture));
        return sb;
    }

    /// <summary>
    /// One `band-<name>` line: the band's two bounds, the land object's
    /// identity and its `ParcelFlags` word, and whether its `LandData` carries
    /// a `ViewerEnvironment` of its own.
    /// </summary>
    private static string EnvironmentBandLine(
        string name, (int MinX, int MaxX, LandData Data) band, string environment)
    {
        var data = band.Data;
        return name + " "
            + band.MinX.ToString(CultureInfo.InvariantCulture) + " "
            + band.MaxX.ToString(CultureInfo.InvariantCulture) + " "
            + data.GlobalID.ToString() + " "
            + data.OwnerID.ToString() + " "
            + data.GroupID.ToString() + " "
            + EnvironmentBoolText(data.IsGroupOwned) + " "
            + data.Flags.ToString(CultureInfo.InvariantCulture) + " "
            + environment;
    }

    private static string EnvironmentBoolText(bool value) => value ? "true" : "false";

    /// <summary>
    /// One script's run: rez it into the section's part, pump until every case
    /// has said and the script is waiting, and write the section's head, its
    /// says in order — channel 0 and the debug-channel shouts alike — the two
    /// parts' identity, the module's own view of the four day words, and the
    /// queue it left.
    /// </summary>
    private static string EnvironmentRunSection(
        SchedulerHarness h, EnvironmentRig rig, EnvironmentRun run)
    {
        SceneObjectPart part = run.Stranger ? rig.StrangerPart : rig.Part;
        int sayFrom = h.SaidOn.Count;
        int zeroBefore = h.SaidOn.Count(pair => pair.Channel == 0);
        string source = EnvironmentScript(run.Cases);
        // The compiler's own verdict, before the rez. A script that does not
        // compile never reaches an interpreter and the loader drops the load to
        // the engine's log, which the run cannot see, so without this the
        // section fails as "did not settle" with `interpreter=none` and no line
        // of the reason (`Sets/Inventory.cs` 409-413). Measured on this row's
        // first generate: one case's `[[1]]` cost the whole recording, and the
        // diagnosis was only reachable by reading the pin's `TypesVisitor`.
        var compiler = PhloxCompiler.Compile(source);
        Require(!compiler.HasErrors(), $"the {run.Section} script does not compile: {compiler.Report}");

        UUID item = h.RezScriptInto(part, source);
        var tap = new EventTap(h, item);

        Require(
            tap.PumpUntil(
                () => h.SaidOn.Count(pair => pair.Channel == 0) >= zeroBefore + run.Cases.Length
                    && h.RunStateOf(item) == "Waiting",
                Cap),
            "the " + run.Section + " script did not settle: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(200));
        Require(h.RunStateOf(item) == "Waiting",
            "the " + run.Section + " script is " + h.RunStateOf(item));

        var said = h.SaidOn.Skip(sayFrom).ToArray();
        Require(
            said.Count(pair => pair.Channel == 0) == run.Cases.Length,
            $"the {run.Section} script said {said.Count(pair => pair.Channel == 0)} channel-0 lines, "
                + $"not {run.Cases.Length}");

        var sb = new StringBuilder();
        Line(sb, "section " + run.Section);
        Line(sb, "engine " + h.Engine.Name);
        Require(h.Engine.Name == "InWorldz.Phlox", "the recording ran on " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        foreach (EnvironmentCase case_ in run.Cases)
        {
            Line(sb, "case " + case_.Name + " "
                + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(case_.Statements))));
        }

        foreach (var (onChannel, message) in said)
        {
            Line(sb, "said " + onChannel.ToString(CultureInfo.InvariantCulture) + " "
                + Hex(Encoding.UTF8.GetBytes(message)));
        }

        Line(sb, "part-owner " + part.OwnerID.ToString());
        Line(sb, "part-position " + F(part.AbsolutePosition.X) + " "
            + F(part.AbsolutePosition.Y) + " " + F(part.AbsolutePosition.Z));
        Line(sb, "module-region-day-length "
            + rig.Api.GetRegionDayLength().ToString(CultureInfo.InvariantCulture));
        Line(sb, "module-region-day-offset "
            + rig.Api.GetRegionDayOffset().ToString(CultureInfo.InvariantCulture));
        Line(sb, "module-parcel-day-length "
            + rig.Api.GetDayLength(EnvironmentAtParcel).ToString(CultureInfo.InvariantCulture));
        Line(sb, "module-parcel-day-offset "
            + rig.Api.GetDayOffset(EnvironmentAtParcel).ToString(CultureInfo.InvariantCulture));
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }

    /// <summary>One LSL vector literal, as the pin's own float text writes it.</summary>
    private static string EnvironmentVec(Vector3 v)
        => "<" + v.X.ToString(CultureInfo.InvariantCulture) + ","
            + v.Y.ToString(CultureInfo.InvariantCulture) + ","
            + v.Z.ToString(CultureInfo.InvariantCulture) + ">";
}