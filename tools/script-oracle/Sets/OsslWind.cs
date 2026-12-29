// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// ossl-wind.txt: Q534's (P4.G18.5) recording over the three `os*` wind calls —
// `osWindActiveModelPluginName`, `osSetWindParam` and `osGetWindParam` — on the
// pin's default wind model with its one parameter, on the region ini's weather
// door open and shut, and at each of the three calls' own gate stances.
//
// Nine sections, each its own harness so no section's region setting, gate
// line, estate stance or script can reach the next one:
//
//   params           the whole surface on one script, over the pin's default
//                    model: the name the discovery answers, the one parameter
//                    `strength` at its default 1.0, a 3.5 write that lands
//                    through the estate-command door (`Estate(manager: true)`),
//                    an unknown parameter's silent write and folded zero read,
//                    a case variant of the same parameter, an unknown model
//                    name — a name PluginDiscoveryFactory cannot return, the
//                    one Q463's recording forced and this row reuses — and the
//                    two empty-string arguments. Every answer the module can
//                    refuse is refused here, and the module answers all of them
//                    without a stop: the body's catch and the plugin's
//                    no-default switch are both part of the recorded behaviour.
//   weather-off      `[Weather] enabled = false`: the door at 13618 is skipped
//                    and the 7.5 write lands from a script the estate stance
//                    refuses everywhere else. The section exists to tell the
//                    door apart from the gate — the same call the refused
//                    section's gate admits lands here with no grant at all.
//   refused          the door shut and the stance refusing nothing:
//                    `Estate(manager: false, god: false)` with the weather on,
//                    so `MayChangeWind` answers false and the 9.0 write is
//                    silently dropped — the script says its next line and the
//                    store still holds the default.
//   god              the door's other half: `Estate(manager: false, god: true)`
//                    subscribes the pin's `OnIsAdministrator` handler and the
//                    5.25 write lands through `IsGod` alone, the estate command
//                    answer being false beside it.
//   estate-line      the shipped config's own stance on the write —
//                    `Allow_osSetWindParam = ESTATE_MANAGER,ESTATE_OWNER`
//                    (`osslDefaultEnable.ini` 111) with `Allow_osGetWindParam =
//                    true` (100) beside it, and the harness's estate owner a
//                    random UUID (`SceneHelpers.cs` 157-158) the caller is not.
//                    The read and the name say; the write is killed with
//                    `osSetWindParam permission denied` (OsslGate.cs 240-241),
//                    and the section's own `param` witness proves the killed
//                    write stored nothing.
//   master-off       `AllowOSFunctions = false` (OsslGate.cs 123-124, tested
//                    before every per-function rule): the name call — the one
//                    of the three whose threat level the default ceiling always
//                    admits — is killed with the master switch's text, upstream's
//                    "funtions" spelling and all.
//   threat-none      `OSFunctionThreatLevel = None`: the name (TlNone, 13605)
//                    still says, the write (TlVeryLow, 13613) is killed with
//                    the threat text — the ceiling, the function's level and
//                    the two spaces after "denied." all recorded.
//   get-threat       the same ceiling against the read: `osGetWindParam`
//                    (TlVeryLow, 13625) is killed with the threat text over
//                    its own function name — the one kill of the set that
//                    names the read, so the read's own VeryLow level is
//                    recorded and not inferred from the write's.
//   no-wind-module   no `[Wind]` key at all: the module is constructed, reads
//                    no gate and never takes the region (WindModule.cs
//                    106-109), so `RequestModuleInterface<IWindModule>` finds
//                    nothing and the section requires that lookup to be null
//                    before it runs. All three null arms ride one script — the
//                    empty name, the zero read, the write that returns — which
//                    is the state the frame's disabled module converges on
//                    through its empty plugin map.
//
// The estate stance is the pin's own test helper (`WindVolumeFunctionTests.cs`
// 55-60): both handlers key on the harness prim's owner, `manager` answering
// the estate command and `god` the administrator loop, so each door section
// answers from a subscribed rule on both sides and the handler-less
// `Scene.Permissions` answer — no subscriber, true for everyone — is witnessed
// by no section here. That deferral is Q386's, recorded, and the replay
// installs the frame's two rules for the same callers the pin's handlers name.
//
// Every script read is cast to an integer before it is said,
// `(string)((integer)…)`, for the reason Q532's recording gives: no line of
// this recording depends on either engine's float-to-text formatting, and the
// exact value has its own witness beside the cast — the section's `name` and
// `param` lines, read from C# after the run and written with the pin's `F`
// round-trip form. The unknown-model name is a name the pin's own discovery
// cannot return: the two models it discovers beside `SimpleRandomWind` are
// `ConfigurableWind` and `ZephyrWind`, both real plugins with real parameters,
// so a name from that list would answer a value at the pin and nothing at the
// frame — Q463's `FerroanRecordingHasNoWindModel` is the unknown to both.
//
// The asset keys are the 534 block, one per section, and the one-per-section
// rule is Q532's bytecode-cache lesson verbatim: the pin's script cache is
// keyed by asset id and nothing else and its scope is one process, so every
// harness in one `generate` run shares it and two sections rezzing under one
// key replay the first section's script. The kill sections' shouts name those
// keys (`Script error: Script {asset} encountered a problem and was stopped:
// {terminated}`, PhloxExecutionScheduler.cs 3475), which is also what lets the
// replay hand the same key to its region start and compare the two shouts byte
// for byte.
//
// The Rust compare is
// crates/ferroan-scene/src/frame/tests/ossl_wind_replay.rs.

using OpenSim.Region.CoreModules.World.Wind;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class OsslWindSet : RecordingSet
    {
        /// Ids this set names, chosen so no other set uses them: the 534 block,
        /// one per section in <see cref="Record"/>'s order. The keys are named
        /// rather than indexed for the reason Q532's comment gives — an array
        /// invites the off-by-one that shipped there once.
        private static readonly UUID OsslWindAssetParams = new("00000000-0000-0000-0000-000000005341");
        private static readonly UUID OsslWindAssetWeatherOff = new("00000000-0000-0000-0000-000000005342");
        private static readonly UUID OsslWindAssetRefused = new("00000000-0000-0000-0000-000000005343");
        private static readonly UUID OsslWindAssetGod = new("00000000-0000-0000-0000-000000005344");
        private static readonly UUID OsslWindAssetEstateLine = new("00000000-0000-0000-0000-000000005345");
        private static readonly UUID OsslWindAssetMasterOff = new("00000000-0000-0000-0000-000000005346");
        private static readonly UUID OsslWindAssetThreatNone = new("00000000-0000-0000-0000-000000005347");
        private static readonly UUID OsslWindAssetGetThreat = new("00000000-0000-0000-0000-000000005348");
        private static readonly UUID OsslWindAssetNoWindModule = new("00000000-0000-0000-0000-000000005349");

        public override string Name => "ossl-wind";

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("ossl-wind-params.lsl", OsslWindParamsScript),
                ("ossl-wind-weather-off.lsl", OsslWindWeatherOffScript),
                ("ossl-wind-refused.lsl", OsslWindRefusedScript),
                ("ossl-wind-god.lsl", OsslWindGodScript),
                ("ossl-wind-estate-line.lsl", OsslWindEstateLineScript),
                ("ossl-wind-master-off.lsl", OsslWindMasterOffScript),
                ("ossl-wind-threat-none.lsl", OsslWindThreatNoneScript),
                ("ossl-wind-get-threat.lsl", OsslWindGetThreatScript),
                ("ossl-wind-no-wind-module.lsl", OsslWindNoWindModuleScript),
            };

        public override string Record(string revision, bool yengine)
        {
            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine InWorldz.Phlox");
            OsslWindSection(
                sb, yengine, "params",
                windSection: true, weatherSection: true, manager: true, god: false,
                ossl: null, OsslWindAssetParams, OsslWindParamsScript, 13, expectKill: false);
            OsslWindSection(
                sb, yengine, "weather-off",
                windSection: true, weatherSection: false, manager: false, god: false,
                ossl: null, OsslWindAssetWeatherOff, OsslWindWeatherOffScript, 2, expectKill: false);
            OsslWindSection(
                sb, yengine, "refused",
                windSection: true, weatherSection: true, manager: false, god: false,
                ossl: null, OsslWindAssetRefused, OsslWindRefusedScript, 2, expectKill: false);
            OsslWindSection(
                sb, yengine, "god",
                windSection: true, weatherSection: true, manager: false, god: true,
                ossl: null, OsslWindAssetGod, OsslWindGodScript, 2, expectKill: false);
            OsslWindSection(
                sb, yengine, "estate-line",
                windSection: true, weatherSection: true, manager: false, god: false,
                ossl: new[]
                {
                    ("Allow_osGetWindParam", "true"),
                    ("Allow_osSetWindParam", "ESTATE_MANAGER,ESTATE_OWNER"),
                },
                OsslWindAssetEstateLine, OsslWindEstateLineScript, 3, expectKill: true);
            OsslWindSection(
                sb, yengine, "master-off",
                windSection: true, weatherSection: true, manager: false, god: false,
                ossl: new[] { ("AllowOSFunctions", "false") },
                OsslWindAssetMasterOff, OsslWindMasterOffScript, 1, expectKill: true);
            OsslWindSection(
                sb, yengine, "threat-none",
                windSection: true, weatherSection: true, manager: false, god: false,
                ossl: new[] { ("OSFunctionThreatLevel", "None") },
                OsslWindAssetThreatNone, OsslWindThreatNoneScript, 2, expectKill: true);
            OsslWindSection(
                sb, yengine, "get-threat",
                windSection: true, weatherSection: true, manager: false, god: false,
                ossl: new[] { ("OSFunctionThreatLevel", "None") },
                OsslWindAssetGetThreat, OsslWindGetThreatScript, 1, expectKill: true);
            OsslWindSection(
                sb, yengine, "no-wind-module",
                windSection: false, weatherSection: true, manager: false, god: false,
                ossl: null, OsslWindAssetNoWindModule, OsslWindNoWindModuleScript, 3, expectKill: false);
            return sb.ToString();
        }

        // ── the one section driver ────────────────────────────────────────────

        /// <summary>
        /// One section, end to end: the harness the section's knobs build, the
        /// estate handlers subscribed the way the pin's own wind tests
        /// subscribe them, the script rezzed on the section's own asset key,
        /// the pump the section's ending calls for — every said line and
        /// `Waiting`, or `Killed` — and the lines the recording carries: the
        /// section's knobs, the script hash, the says, the state, the kill's
        /// status where there is one, and the module's own answers read from C#
        /// after the run.
        /// </summary>
        private static void OsslWindSection(
            StringBuilder sb, bool yengine, string section,
            bool windSection, bool weatherSection, bool manager, bool god,
            (string Key, string Value)[] ossl, UUID asset, string script, int saidLines,
            bool expectKill)
        {
            using SchedulerHarness h = OsslWindHarness(yengine, windSection, weatherSection, ossl);
            IWindModule wind = h.Scene.RequestModuleInterface<IWindModule>();
            if (windSection)
            {
                Require(wind != null, "the scene carries no wind module");
                OsslWindEstate(h, manager, god);
            }
            else
            {
                // The section's whole point is the pin's null module, so the
                // lookup is required to be null before anything rezzes: a
                // recording that silently became a `params` run would say so
                // here rather than in a mismatch.
                Require(wind == null, "a region ini with no [Wind] section registered the wind module");
            }

            Line(sb, "section " + section);
            Line(sb, "engine " + h.Engine.Name);
            if (windSection)
            {
                Line(sb, "wind enabled true");
            }
            Line(sb, "weather enabled " + OsslWindBool(weatherSection));
            Line(sb, "estate manager " + OsslWindBool(manager));
            Line(sb, "estate god " + OsslWindBool(god));
            if (ossl != null)
            {
                foreach (var (key, value) in ossl)
                {
                    Line(sb, "ossl " + key + " " + value);
                }
            }
            Line(sb, "script " + OsslWindScriptHash(script));
            UUID item = h.RezScript(script, asset);
            Require(
                h.Prim.Inventory.GetInventoryItem(item)?.AssetID == asset,
                "the item rezzed on another asset key");

            if (expectKill)
            {
                Require(
                    h.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap),
                    "the gate did not stop the script: " + h.Diagnose(item));
                h.PumpFor(TimeSpan.FromMilliseconds(500));
                WriteSaid(sb, h);
                Line(sb, "state " + h.RunStateOf(item));
                Line(sb, "status " + h.StatusOf(item));
            }
            else
            {
                Require(
                    h.PumpUntil(() => h.SaidOn.Count >= saidLines && h.RunStateOf(item) == "Waiting", Cap),
                    "the script did not say every line: " + h.Diagnose(item));
                h.PumpFor(TimeSpan.FromMilliseconds(500));
                Require(h.RunStateOf(item) == "Waiting", "the script is " + h.RunStateOf(item));
                Require(
                    h.SaidOn.Count == saidLines,
                    $"the run said {h.SaidOn.Count} lines, not {saidLines}");
                WriteSaid(sb, h);
                Line(sb, "state " + h.RunStateOf(item));
            }

            if (wind != null)
            {
                // The module's own answers, read from C# after the run: the
                // name the discovery answered and the store's strength, the
                // exact value the script's integer casts stand beside.
                Line(sb, "name " + wind.WindActiveModelPluginName);
                Line(sb, "param strength " + F(wind.WindParamGet("SimpleRandomWind", "strength")));
            }
            else
            {
                Line(sb, "wind-module absent true");
            }
        }

        /// <summary>
        /// A harness for one section: the chat throttle's config the said runs
        /// use, the ChatModule that records every llSay, the pin's own
        /// WindModule through the same SetupSceneModules pass every other
        /// module rides, the section's `[Wind]` and `[Weather]` keys, and the
        /// section's `[OSSL]` keys.
        /// </summary>
        private static SchedulerHarness OsslWindHarness(
            bool yengine, bool windSection, bool weatherSection, (string Key, string Value)[] ossl)
        {
            var h = new SchedulerHarness(
                cfg =>
                {
                    cfg.AddConfig("Chat");
                    if (windSection)
                    {
                        // No `wind_plugin` key: the module's own default is the
                        // name the discovery answers for the pin's default model
                        // (WindModule.cs 57), which is what the sections record.
                        cfg.AddConfig("Wind").Set("enabled", "true");
                    }
                    cfg.AddConfig("Weather").Set("enabled", weatherSection ? "true" : "false");
                    if (ossl != null)
                    {
                        var section = cfg.AddConfig("OSSL");
                        foreach (var (key, value) in ossl)
                        {
                            section.Set(key, value);
                        }
                    }
                },
                withYEngine: yengine);
            RequireEngines(h, yengine);
            SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule(), new WindModule());
            return h;
        }

        /// <summary>
        /// The pin's own wind-test estate stance (WindVolumeFunctionTests.cs
        /// 55-60): both of the scene's permission handlers key on the harness
        /// prim's owner, `manager` answering the estate command the weather's
        /// door reads and `god` the administrator loop beside it.
        /// </summary>
        private static void OsslWindEstate(SchedulerHarness h, bool manager, bool god)
        {
            UUID owner = h.Prim.OwnerID;
            h.Scene.Permissions.OnIsAdministrator += id => god && id == owner;
            h.Scene.Permissions.OnIssueEstateCommand += (user, ownerCommand) => manager && user == owner;
        }

        /// <summary>Every said line, with its channel, as hex — the kill shout
        /// on the debug channel among them, in the order they were spoken.</summary>
        private static void WriteSaid(StringBuilder sb, SchedulerHarness h)
        {
            foreach (var (channel, message) in h.SaidOn)
            {
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            }
        }

        private static string OsslWindScriptHash(string source)
            => Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source)));

        private static string OsslWindBool(bool value) => value ? "true" : "false";

        // ── the scripts ───────────────────────────────────────────────────────

        /// The whole surface on one script: the name, the default read, the
        /// landing write, the unknown parameter's silent write and folded
        /// read, the case variant, the unknown model's folded read and silent
        /// write, the two empty strings, and the name and the strength one last
        /// time to show none of the refusals moved them.
        private const string OsslWindParamsScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        llSay(0, \"name \" + osWindActiveModelPluginName());\n" +
            "        llSay(0, \"get strength \" + (string)((integer)osGetWindParam(\"SimpleRandomWind\", \"strength\")));\n" +
            "        osSetWindParam(\"SimpleRandomWind\", \"strength\", 3.5);\n" +
            "        llSay(0, \"get strength \" + (string)((integer)osGetWindParam(\"SimpleRandomWind\", \"strength\")));\n" +
            "        osSetWindParam(\"SimpleRandomWind\", \"no-such-param\", 9.0);\n" +
            "        llSay(0, \"get strength \" + (string)((integer)osGetWindParam(\"SimpleRandomWind\", \"strength\")));\n" +
            "        llSay(0, \"get unknown-param \" + (string)((integer)osGetWindParam(\"SimpleRandomWind\", \"no-such-param\")));\n" +
            "        llSay(0, \"get case \" + (string)((integer)osGetWindParam(\"SimpleRandomWind\", \"STRENGTH\")));\n" +
            "        llSay(0, \"get unknown-model \" + (string)((integer)osGetWindParam(\"FerroanRecordingHasNoWindModel\", \"strength\")));\n" +
            "        osSetWindParam(\"FerroanRecordingHasNoWindModel\", \"strength\", 1.0);\n" +
            "        llSay(0, \"get strength \" + (string)((integer)osGetWindParam(\"SimpleRandomWind\", \"strength\")));\n" +
            "        llSay(0, \"get empty-plugin \" + (string)((integer)osGetWindParam(\"\", \"strength\")));\n" +
            "        llSay(0, \"get empty-param \" + (string)((integer)osGetWindParam(\"SimpleRandomWind\", \"\")));\n" +
            "        osSetWindParam(\"\", \"\", 2.0);\n" +
            "        llSay(0, \"name \" + osWindActiveModelPluginName());\n" +
            "        llSay(0, \"get strength \" + (string)((integer)osGetWindParam(\"SimpleRandomWind\", \"strength\")));\n" +
            "        llSay(0, \"params-done\");\n" +
            "    }\n" +
            "}\n";

        /// The weather's door skipped: the write lands from a stance the door
        /// refuses everywhere else.
        private const string OsslWindWeatherOffScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        osSetWindParam(\"SimpleRandomWind\", \"strength\", 7.5);\n" +
            "        llSay(0, \"weather-off-set\");\n" +
            "        llSay(0, \"get strength \" + (string)((integer)osGetWindParam(\"SimpleRandomWind\", \"strength\")));\n" +
            "    }\n" +
            "}\n";

        /// The door shut: the write is silently dropped, the script says its
        /// next line and the store keeps the default.
        private const string OsslWindRefusedScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        osSetWindParam(\"SimpleRandomWind\", \"strength\", 9.0);\n" +
            "        llSay(0, \"set-refused\");\n" +
            "        llSay(0, \"get strength \" + (string)((integer)osGetWindParam(\"SimpleRandomWind\", \"strength\")));\n" +
            "    }\n" +
            "}\n";

        /// The door's other half: `IsGod` alone admits the write.
        private const string OsslWindGodScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        osSetWindParam(\"SimpleRandomWind\", \"strength\", 5.25);\n" +
            "        llSay(0, \"god-set\");\n" +
            "        llSay(0, \"get strength \" + (string)((integer)osGetWindParam(\"SimpleRandomWind\", \"strength\")));\n" +
            "    }\n" +
            "}\n";

        /// The shipped stance: the read and the name say, the write is killed
        /// and the line after it is never spoken.
        private const string OsslWindEstateLineScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        llSay(0, \"estate-line-before\");\n" +
            "        llSay(0, \"name \" + osWindActiveModelPluginName());\n" +
            "        llSay(0, \"get strength \" + (string)((integer)osGetWindParam(\"SimpleRandomWind\", \"strength\")));\n" +
            "        osSetWindParam(\"SimpleRandomWind\", \"strength\", 11.0);\n" +
            "        llSay(0, \"estate-line-never\");\n" +
            "    }\n" +
            "}\n";

        /// The master switch off: the name — the call whose threat level the
        /// default ceiling always admits — is killed, so the refusal is the
        /// switch's and not the level's.
        private const string OsslWindMasterOffScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        llSay(0, \"master-off-before\");\n" +
            "        osWindActiveModelPluginName();\n" +
            "        llSay(0, \"master-off-never\");\n" +
            "    }\n" +
            "}\n";

        /// The ceiling at None: the name says, the write is killed with the
        /// threat text.
        private const string OsslWindThreatNoneScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        llSay(0, \"threat-none-before\");\n" +
            "        llSay(0, \"name \" + osWindActiveModelPluginName());\n" +
            "        osSetWindParam(\"SimpleRandomWind\", \"strength\", 13.0);\n" +
            "        llSay(0, \"threat-none-never\");\n" +
            "    }\n" +
            "}\n";

        /// The same ceiling against the read: the get is killed with the
        /// threat text over its own function name, before the module sees the
        /// request.
        private const string OsslWindGetThreatScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        llSay(0, \"get-threat-before\");\n" +
            "        llSay(0, \"get strength \" + (string)((integer)osGetWindParam(\"SimpleRandomWind\", \"strength\")));\n" +
            "        llSay(0, \"get-threat-never\");\n" +
            "    }\n" +
            "}\n";

        /// All three null arms on one script, over the region the module never
        /// took: the empty name, the zero read, the write that returns.
        private const string OsslWindNoWindModuleScript =
            "default\n{\n" +
            "    state_entry()\n" +
            "    {\n" +
            "        llSay(0, \"name \" + osWindActiveModelPluginName());\n" +
            "        llSay(0, \"get strength \" + (string)((integer)osGetWindParam(\"SimpleRandomWind\", \"strength\")));\n" +
            "        osSetWindParam(\"SimpleRandomWind\", \"strength\", 4.0);\n" +
            "        llSay(0, \"no-wind-module-done\");\n" +
            "    }\n" +
            "}\n";
    }
}