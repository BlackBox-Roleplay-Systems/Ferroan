// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// NPC oracle for Q627 (P5.40): which `[NPC]` section enables the module, the
// four option flags and the creation cap.
//
// Compiles the pinned NPCModule.cs and INPCModule.cs (NpcOracle.csproj) against
// the world doubles in Stubs.cs and runs the real `Initialise` over every
// variant, then reads `Enabled` and `NPCOptionFlags` off the module and the
// private `m_MaxNumberNPCperScene` field by reflection — the field the cap test
// at NPCModule.cs 162-166 reads. It records what the module resolved, or the
// exception `Initialise` threw, for each variant. The cap-gate variants then run
// the pinned `CreateNPC` and record whether the cap test at 162-166 refused it,
// which is what makes the row's "a configured 0 is unlimited, and so is a
// negative value" evidence rather than a reading of five lines.
//
// Q628 (P5.41) adds the second fixture, create.txt: the pinned
// `CreateNPC` (151-244), `SetNPCAppearance` (121-149) and `DeleteNPC`
// (417-449) run whole over the Q628 doubles in Stubs.cs, and each scenario
// records what the module decided and what the doubled world was left with —
// the seat and its identity, owner, group title and appearance, the circuit,
// the arrival's two `CompleteMovement` facts, the attachments and factory calls
// in order, the collision refusal and the delete's cleanup. Every recorded
// value is deterministic or relational: the drawn agent ids, circuit codes and
// born instants are inputs the scenarios do not control, so the fixture
// records that they are nonzero, distinct or matching, never their values.
//
// Q629 (P5.42) adds the third fixture, move-sit-stand.txt: the pinned
// `MoveToTarget` (246-266), `Sit` (329-340) and `Stand` (364-375) run over
// the same doubles, and each scenario records the module's answer, the move's
// refusal on a seated or ground-sitting presence, and the arguments handed
// the presence — the position and the three flags each on its own line, the
// sit's own-record avatar, agent id, part id and zero offset. `ScenePresence.cs`
// is not compiled here (D193, D13): the sit the presence would perform, the
// packets it would send and the pose it would compute are the scene tests'
// and the cited lines', not this fixture's.
//
// Q630 (P5.43) adds the fifth fixture, say.txt: the pinned `Say` (294-312),
// `Shout` (314-327) and `Whisper` (348-362) run over the same doubles, and each
// scenario records the module's answer and the call it handed the avatar — the
// channel, the text and its byte length, and the type the avatar's method names
// (`NPCAvatar.cs` 143-156). The three methods read `m_avatars` alone and never
// the scene, so `say-record-without-presence` answers true where Q629's
// `move-record-without-presence` answers false. `NPCAvatar.cs` is not compiled
// here either: the trim (260), the empty channel-0 drop (261-262) and the
// null-handler return (257-258) are cited lines, and the reflection scenario
// records that neither compiled pin type has a broadcast route.
//
// It writes fixtures/npc/. Ordinary `cargo xtask check` does not run it.
// See README.md.

using System.Globalization;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using Nini.Config;
using Nini.Ini;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.OptionalModules.World.NPC;
using OpenSim.Region.PhysicsModules.SharedBase;
using OpenSim.Services.Interfaces;

static class NpcOracle
{
    const string ConfigFile = "config.txt";
    const string DigestFile = "digest.txt";
    const string CreateFile = "create.txt";
    const string CreateDigestFile = "create-digest.txt";
    const string MoveSitStandFile = "move-sit-stand.txt";
    const string MoveSitStandDigestFile = "move-sit-stand-digest.txt";
    const string SessionFile = "session.txt";
    const string SessionDigestFile = "session-digest.txt";
    const string SayFile = "say.txt";
    const string SayDigestFile = "say-digest.txt";
    const string NavigationFile = "navigation.txt";
    const string NavigationDigestFile = "navigation-digest.txt";
    const string MovementFile = "movement.txt";
    const string MovementDigestFile = "movement-digest.txt";
    const string BotActionsFile = "bot-actions.txt";
    const string BotActionsDigestFile = "bot-actions-digest.txt";
    const string BotAnimProfileFile = "bot-anim-profile.txt";
    const string BotAnimProfileDigestFile = "bot-anim-profile-digest.txt";
    const string BotOutfitsTagsFile = "bot-outfits-tags.txt";
    const string BotOutfitsTagsDigestFile = "bot-outfits-tags-digest.txt";
    const string BotCollisionFile = "bot-collision.txt";
    const string BotCollisionDigestFile = "bot-collision-digest.txt";

    static int Main(string[] args)
    {
        if (args.Length != 4 || (args[0] != "generate" && args[0] != "verify")
            || args[2] != "--revision")
        {
            Console.Error.WriteLine("usage: NpcOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string directory = Path.GetFullPath(args[1]);
        string revision = args[3];
        if (revision.Length != 40 || revision.Any(ch => !Uri.IsHexDigit(ch)))
        {
            Console.Error.WriteLine("revision must be 40 hex characters");
            return 1;
        }
        try
        {
            if (args[0] == "generate")
                Generate(directory, revision);
            else
                Verify(directory, revision);
        }
        catch (Exception exception)
        {
            Console.Error.WriteLine(exception.Message);
            return 1;
        }
        return 0;
    }

    static void Generate(string directory, string revision)
    {
        string config = Render(revision);
        string create = RenderCreate(revision);
        string moveSitStand = RenderMoveSitStand(revision);
        string session = RenderSession(revision);
        string say = RenderSay(revision);
        string navigation = RenderNavigation(revision);
        string movement = RenderMovement(revision);
        string botActions = RenderBotActions(revision);
        string botAnimProfile = RenderBotAnimProfile(revision);
        string botOutfitsTags = RenderBotOutfitsTags(revision);
        string botCollision = RenderBotCollision(revision);
        string scratch = directory + ".partial";
        if (Directory.Exists(scratch))
            Directory.Delete(scratch, true);
        Directory.CreateDirectory(scratch);
        WriteAll(
            scratch,
            config,
            create,
            moveSitStand,
            session,
            say,
            navigation,
            movement,
            botActions,
            botAnimProfile,
            botOutfitsTags,
            botCollision);
        Publish(scratch, directory);
        Directory.Delete(scratch, true);
        Console.WriteLine(
            "generate: " + Variants().Count + " NPC configuration variants, "
            + CreateScenarios().Count + " create and delete scenarios, "
            + MoveSitStandScenarios().Count + " move, sit and stand scenarios, "
            + SessionScenarios().Count + " bot session scenarios, "
            + SayScenarios().Count + " say, shout and whisper scenarios, "
            + NavigationScenarios().Count + " navigation and follow scenarios, "
            + MovementScenarios().Count + " wander, pause, speed and teleport scenarios, "
            + BotActionsScenarios().Count + " chat, instant message, sit, stand and touch scenarios, "
            + BotAnimProfileScenarios().Count + " bot animation and profile scenarios, "
            + BotOutfitsTagsScenarios().Count + " bot outfit save, remove, change, list and tag scenarios and "
            + BotCollisionScenarios().Count + " bot collision registration scenarios");
    }

    static void Verify(string directory, string revision)
    {
        Compare(directory, ConfigFile, DigestFile, ReadAll(directory), Render(revision));
        Compare(directory, CreateFile, CreateDigestFile, ReadCreate(directory), RenderCreate(revision));
        Compare(
            directory,
            MoveSitStandFile,
            MoveSitStandDigestFile,
            ReadMoveSitStand(directory),
            RenderMoveSitStand(revision));
        Compare(directory, SessionFile, SessionDigestFile, ReadSession(directory), RenderSession(revision));
        Compare(directory, SayFile, SayDigestFile, ReadSay(directory), RenderSay(revision));
        Compare(
            directory,
            NavigationFile,
            NavigationDigestFile,
            ReadNavigation(directory),
            RenderNavigation(revision));
        Compare(
            directory,
            MovementFile,
            MovementDigestFile,
            ReadMovement(directory),
            RenderMovement(revision));
        Compare(
            directory,
            BotActionsFile,
            BotActionsDigestFile,
            ReadBotActions(directory),
            RenderBotActions(revision));
        Compare(
            directory,
            BotAnimProfileFile,
            BotAnimProfileDigestFile,
            ReadBotAnimProfile(directory),
            RenderBotAnimProfile(revision));
        Compare(
            directory,
            BotOutfitsTagsFile,
            BotOutfitsTagsDigestFile,
            ReadBotOutfitsTags(directory),
            RenderBotOutfitsTags(revision));
        Compare(
            directory,
            BotCollisionFile,
            BotCollisionDigestFile,
            ReadBotCollision(directory),
            RenderBotCollision(revision));
        Console.WriteLine(
            "verify: " + Variants().Count + " NPC configuration variants, "
            + CreateScenarios().Count + " create and delete scenarios, "
            + MoveSitStandScenarios().Count + " move, sit and stand scenarios, "
            + SessionScenarios().Count + " bot session scenarios, "
            + SayScenarios().Count + " say, shout and whisper scenarios, "
            + NavigationScenarios().Count + " navigation and follow scenarios, "
            + MovementScenarios().Count
            + " wander, pause, speed and teleport scenarios, "
            + BotActionsScenarios().Count
            + " chat, instant message, sit, stand and touch scenarios, "
            + BotAnimProfileScenarios().Count
            + " bot animation and profile scenarios, "
            + BotOutfitsTagsScenarios().Count
            + " bot outfit save, remove, change, list and tag scenarios and "
            + BotCollisionScenarios().Count
            + " bot collision registration scenarios match the pin");
    }

    /// <summary>
    /// One fixture file against what this run recorded: the committed bytes,
    /// then the digest, naming the first differing line so a drift is findable.
    /// </summary>
    static void Compare(string directory, string file, string digestFile, string expected, string actual)
    {
        if (expected != actual)
        {
            string[] left = expected.Split('\n');
            string[] right = actual.Split('\n');
            for (int index = 0; index < Math.Min(left.Length, right.Length); index++)
            {
                if (left[index] != right[index])
                {
                    throw new InvalidOperationException(
                        $"{file} line {index + 1} differs\ncommitted: {left[index]}\nrecorded:  {right[index]}");
                }
            }
            throw new InvalidOperationException($"{file} length differs");
        }
        string digest = File.ReadAllText(Path.Combine(directory, digestFile));
        if (digest != Sha256Line(actual))
            throw new InvalidOperationException($"{digestFile} does not match {file}");
    }

    static void WriteAll(
        string directory,
        string config,
        string create,
        string moveSitStand,
        string session,
        string say,
        string navigation,
        string movement,
        string botActions,
        string botAnimProfile,
        string botOutfitsTags,
        string botCollision)
    {
        File.WriteAllText(Path.Combine(directory, ConfigFile), config);
        File.WriteAllText(Path.Combine(directory, DigestFile), Sha256Line(config));
        File.WriteAllText(Path.Combine(directory, CreateFile), create);
        File.WriteAllText(Path.Combine(directory, CreateDigestFile), Sha256Line(create));
        File.WriteAllText(Path.Combine(directory, MoveSitStandFile), moveSitStand);
        File.WriteAllText(Path.Combine(directory, MoveSitStandDigestFile), Sha256Line(moveSitStand));
        File.WriteAllText(Path.Combine(directory, SessionFile), session);
        File.WriteAllText(Path.Combine(directory, SessionDigestFile), Sha256Line(session));
        File.WriteAllText(Path.Combine(directory, SayFile), say);
        File.WriteAllText(Path.Combine(directory, SayDigestFile), Sha256Line(say));
        File.WriteAllText(Path.Combine(directory, NavigationFile), navigation);
        File.WriteAllText(Path.Combine(directory, NavigationDigestFile), Sha256Line(navigation));
        File.WriteAllText(Path.Combine(directory, MovementFile), movement);
        File.WriteAllText(Path.Combine(directory, MovementDigestFile), Sha256Line(movement));
        File.WriteAllText(Path.Combine(directory, BotActionsFile), botActions);
        File.WriteAllText(Path.Combine(directory, BotActionsDigestFile), Sha256Line(botActions));
        File.WriteAllText(Path.Combine(directory, BotAnimProfileFile), botAnimProfile);
        File.WriteAllText(
            Path.Combine(directory, BotAnimProfileDigestFile), Sha256Line(botAnimProfile));
        File.WriteAllText(Path.Combine(directory, BotOutfitsTagsFile), botOutfitsTags);
        File.WriteAllText(
            Path.Combine(directory, BotOutfitsTagsDigestFile), Sha256Line(botOutfitsTags));
        File.WriteAllText(Path.Combine(directory, BotCollisionFile), botCollision);
        File.WriteAllText(
            Path.Combine(directory, BotCollisionDigestFile), Sha256Line(botCollision));
    }

    static string Sha256Line(string text)
    {
        byte[] hash = SHA256.HashData(Encoding.UTF8.GetBytes(text));
        return Convert.ToHexString(hash).ToLowerInvariant() + "\n";
    }

    static string ReadAll(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, ConfigFile));
    }

    static string ReadCreate(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, CreateFile));
    }

    static string ReadMoveSitStand(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, MoveSitStandFile));
    }

    static string ReadSession(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, SessionFile));
    }

    static string ReadSay(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, SayFile));
    }

    static string ReadNavigation(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, NavigationFile));
    }

    static string ReadMovement(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, MovementFile));
    }

    static string ReadBotActions(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, BotActionsFile));
    }

    static string ReadBotAnimProfile(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, BotAnimProfileFile));
    }

    static string ReadBotOutfitsTags(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, BotOutfitsTagsFile));
    }

    static string ReadBotCollision(string directory)
    {
        return File.ReadAllText(Path.Combine(directory, BotCollisionFile));
    }

    static void Publish(string scratch, string directory)
    {
        Directory.CreateDirectory(directory);
        foreach (
            string name in new[]
            {
                ConfigFile,
                DigestFile,
                CreateFile,
                CreateDigestFile,
                MoveSitStandFile,
                MoveSitStandDigestFile,
                SessionFile,
                SessionDigestFile,
                SayFile,
                SayDigestFile,
                NavigationFile,
                NavigationDigestFile,
                MovementFile,
                MovementDigestFile,
                BotActionsFile,
                BotActionsDigestFile,
                BotAnimProfileFile,
                BotAnimProfileDigestFile,
                BotOutfitsTagsFile,
                BotOutfitsTagsDigestFile,
                BotCollisionFile,
                BotCollisionDigestFile,
            }
        )
        {
            string from = Path.Combine(scratch, name);
            string to = Path.Combine(directory, name);
            if (File.Exists(to))
                File.Delete(to);
            File.Copy(from, to);
        }
    }

    /// <summary>
    /// The fixture text: the stack, the sender path, the shipped master run,
    /// and one block per variant.
    /// </summary>
    static string Render(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        // No runtime line: the verdicts are Nini's and the module's, neither of
        // which reads a runtime table, so the fixture stays byte-identical
        // across .NET 10 patches as the ossl-gate fixture does. The README
        // names the runtime this run recorded.
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/INPCModule.cs\n");
        text.Append("sender NPCModule.Initialise NPCModule.NPCOptionFlags NPCModule.Enabled\n");
        text.Append("shipped-section RegionServerDefaults.ini [NPC], every key commented (2829-2850)\n");

        foreach (Variant variant in Variants())
        {
            text.Append("variant ").Append(variant.Id).Append('\n');
            text.Append("section ").Append(Escape(variant.Section)).Append('\n');
            if (variant.CreateCount is int count)
                text.Append("create_count ").Append(count).Append('\n');
            AppendOutcome(text, Run(variant.Section, variant.CreateCount));
        }

        // The stock region: the real shipped master ini, parsed as the region
        // loader merges it, run through the same Initialise; and the `[NPC]`
        // section extracted from that same file, so the Rust resolver runs on
        // the pin's own bytes and not on a transcription.
        string shipped = ShippedMaster();
        if (shipped == null)
            throw new InvalidOperationException("the pin's RegionServerDefaults.ini is not embedded");
        text.Append("variant shipped-section\n");
        text.Append("section ").Append(Escape(ExtractSection(shipped, "NPC"))).Append('\n');
        AppendOutcome(text, Run(ExtractSection(shipped, "NPC"), null));
        text.Append("variant shipped-master\n");
        text.Append("section <the pin's RegionServerDefaults.ini, embedded>\n");
        AppendOutcome(text, Run(shipped, null));
        return text.ToString();
    }

    /// <summary>
    /// The Q628 fixture text: the stack, the doubled world, the sender, and one
    /// block per scenario. Every block records what the pinned module decided
    /// and what the doubled world was left with; the drawn ids, circuit codes
    /// and born instants are recorded as relations (nonzero, distinct,
    /// matching, below the bound), never as values, so the bytes are stable.
    /// </summary>
    static string RenderCreate(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        // The scenarios initialise the module through Nini like config.txt's,
        // so the stack line names it too.
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/INPCModule.cs\n");
        text.Append("doubles Scene ScenePresence NPCAvatar AuthenticateHandler AvatarAppearance IAttachmentsModule IAvatarFactoryModule KillObserver CallLog\n");
        text.Append("sender NPCModule.CreateNPC NPCModule.SetNPCAppearance NPCModule.DeleteNPC\n");
        text.Append("module-section [NPC]\n");
        foreach ((string id, Action<CreateRun> run) in CreateScenarios())
        {
            var verdicts = new CreateRun();
            run(verdicts);
            text.Append("scenario ").Append(id).Append('\n');
            foreach (string line in verdicts.Lines)
                text.Append(line).Append('\n');
        }
        return text.ToString();
    }

    /// <summary>
    /// The Q629 fixture text: the stack, the doubled world, the sender, and one
    /// block per scenario. Each block records what the pinned module decided
    /// and the arguments it handed the doubled presence — the move's position
    /// and its three flags each on its own line, so a swapped pair cannot
    /// match, and the sit's avatar, agent id, part id and zero offset. The
    /// drawn ids are recorded as relations, never as values, so the bytes are
    /// stable. `ScenePresence.cs` is not compiled here (D193, D13): the sit
    /// the presence would perform, the packets it would send and the pose it
    /// would compute are the scene tests' and the cited lines', not this
    /// fixture's.
    /// </summary>
    static string RenderMoveSitStand(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        // The scenarios initialise the module through Nini like the other two
        // fixtures, so the stack line names it too.
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/INPCModule.cs\n");
        text.Append("doubles Scene ScenePresence NPCAvatar AuthenticateHandler AvatarAppearance\n");
        text.Append("sender NPCModule.MoveToTarget NPCModule.Sit NPCModule.Stand\n");
        text.Append("module-section [NPC]\n");
        foreach ((string id, Action<CreateRun> run) in MoveSitStandScenarios())
        {
            var verdicts = new CreateRun();
            run(verdicts);
            text.Append("scenario ").Append(id).Append('\n');
            foreach (string line in verdicts.Lines)
                text.Append(line).Append('\n');
        }
        return text.ToString();
    }

    /// <summary>
    /// The Q630 fixture's text: the stack, the sender path, and one block per
    /// scenario. The sender line names the three module methods that run, and
    /// `NPCAvatar.cs` is not among the compiled sources — the double stands in
    /// for it — so what each block records is the pinned `NPCModule.cs`
    /// 294-362 deciding and the call it handed the avatar. The avatar's own
    /// trim (260), its empty channel-0 drop (261-262) and its null-handler
    /// return (257-258) are cited lines, not recordings, and
    /// docs/found/Q630.md names them as such.
    /// </summary>
    static string RenderSay(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        // The scenarios initialise the module through Nini like the other three
        // fixtures, so the stack line names it too.
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/INPCModule.cs\n");
        text.Append("doubles Scene ScenePresence NPCAvatar AuthenticateHandler AvatarAppearance\n");
        text.Append("sender NPCModule.Say NPCModule.Shout NPCModule.Whisper\n");
        text.Append("module-section [NPC]\n");
        foreach ((string id, Action<CreateRun> run) in SayScenarios())
        {
            var verdicts = new CreateRun();
            run(verdicts);
            text.Append("scenario ").Append(id).Append('\n');
            foreach (string line in verdicts.Lines)
                text.Append(line).Append('\n');
        }
        return text.ToString();
    }

    /// <summary>Whether the compiled pin type declares a method of that name.
    /// Q630 reads it to record that neither `NPCModule` nor `INPCModule` has a
    /// `Broadcast` route, so the row's broadcast is the avatar's own method
    /// (`NPCAvatar.cs` 158-161) and not a module call.</summary>
    static bool DeclaresBroadcast(Type type) =>
        type.GetMethods(BindingFlags.Public | BindingFlags.Instance).Any(method => method.Name == "Broadcast");

    /// <summary>A doubled scene with the shipped module and one created NPC:
    /// the world the say, shout and whisper scenarios drive. The same create
    /// `MoveSitScene` runs, under the names the chat scenarios read back, and
    /// the avatar is the module's own record for the id (`GetNPC`, 406-415),
    /// which is what the three chat methods look up.</summary>
    static (NPCModule Module, Scene Scene, UUID AgentId, NPCAvatar Avatar) SayScene()
    {
        var scene = new Scene();
        var module = ShippedModule();
        var agentId = UUID.Random();
        module.CreateNPC(
            "Speaker",
            "Npc",
            ScenarioPosition,
            agentId,
            UUID.Random(),
            "- NPC -",
            UUID.Random(),
            true,
            scene,
            new AvatarAppearance());
        return (module, scene, agentId, SayAvatar(module, scene, agentId, "SayScene"));
    }

    /// <summary>The module's record for one id, or a named failure. The check
    /// names the scenario the way `Compare` names a differing line, so a pin
    /// change that stops the create storing a record fails as a named line
    /// rather than a null dereference carrying no fixture line and no digest.</summary>
    static NPCAvatar SayAvatar(NPCModule module, Scene scene, UUID agentId, string scenario)
    {
        if (module.GetNPC(agentId, scene) is not NPCAvatar avatar)
        {
            throw new InvalidOperationException(
                $"{scenario}: the module holds no NPC record for {agentId}; "
                + "the pinned create did not store one");
        }
        return avatar;
    }

    /// <summary>
    /// The Q630 scenarios. Each runs the pinned module's real `Say`, `Shout`
    /// and `Whisper` over the doubled world and records the answer and the call
    /// the module handed the avatar: the channel and the text it passed, and
    /// the type the avatar's method names (`NPCAvatar.cs` 143-156).
    ///
    /// The three methods read `m_avatars` alone (303, 318, 353) and never the
    /// scene — there is no `TryGetScenePresence` at 294-362, unlike the move
    /// (251, 254), the sit (333-336) and the stand (366-371) — so
    /// `say-record-without-presence` answers true where Q629's
    /// `move-record-without-presence` answers false. That asymmetry is the
    /// strongest single verdict this fixture carries: a port that copied the
    /// presence test into the chat fails it, and a port that dropped the
    /// dictionary test fails `say-unknown`.
    /// </summary>
    static List<(string Id, Action<CreateRun> Run)> SayScenarios() => new()
    {
        // The three-argument overload (294-297) delegates to the four-argument
        // one with channel 0 (296), so the recorded channel is the proof the
        // delegation ran.
        ("say-default-channel", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Say(agentId, scene, "hello");
            AppendSayVerdicts(run, returned, avatar);
        }),

        ("say-chosen-channel", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Say(agentId, scene, "hello", 5);
            AppendSayVerdicts(run, returned, avatar);
        }),

        // The channel is passed through whatever it is: the pin does not test
        // it before the call (305), and only `SendOnChatFromClient`'s drop at
        // 261-262 reads it.
        ("say-negative-channel", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Say(agentId, scene, "hello", -3);
            AppendSayVerdicts(run, returned, avatar);
        }),

        ("say-max-channel", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Say(agentId, scene, "hello", int.MaxValue);
            AppendSayVerdicts(run, returned, avatar);
        }),

        // The module trims nothing: the text reaches the avatar exactly as the
        // caller passed it (305), and the trim is `NPCAvatar.cs` 260. The byte
        // length beside the text is what proves the two padding spaces
        // survived, the fixture's framing keeping a value's leading and
        // trailing spaces but a reader trusting its own parser less.
        ("say-text-verbatim", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Say(agentId, scene, "  padded  ");
            AppendSayVerdicts(run, returned, avatar);
        }),

        // An empty text still reaches the avatar and still answers true: the
        // drop at 261-262 is the avatar's, and it tests the channel first, so
        // this channel-0 case is the one the pin drops.
        ("say-empty-text", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Say(agentId, scene, "");
            AppendSayVerdicts(run, returned, avatar);
        }),

        ("say-empty-text-nonzero-channel", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Say(agentId, scene, "", 4);
            AppendSayVerdicts(run, returned, avatar);
        }),

        // The dictionary test alone (303): an id nothing holds answers false
        // and calls nothing.
        ("say-unknown", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            bool returned = module.Say(UUID.Random(), scene, "hello");
            AppendSayVerdicts(run, returned, null);
        }),

        // A viewer's presence is not an NPC record: `StandinViewer` seats one
        // through `AddNewAgent`, and `m_avatars` holds nothing for it (303).
        ("say-viewer", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            var viewerId = UUID.Random();
            NPCAvatar viewer = StandinViewer(scene, viewerId, out _);
            bool returned = module.Say(viewerId, scene, "hello");
            AppendSayVerdicts(run, returned, viewer);
        }),

        // The asymmetry: the record survives, the presence is gone. The module
        // answers true (307) and calls the avatar (305), which at the pin then
        // throws on `Position`'s entity read (NPCAvatar.cs 242-246) — a fact
        // this fixture cannot record, because NPCAvatar.cs is not compiled.
        ("say-record-without-presence", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            scene.Presences.Remove(agentId);
            bool returned = module.Say(agentId, scene, "hello");
            AppendSayVerdicts(run, returned, avatar);
        }),

        // `DeleteNPC` (417-449) drops the record, so the dictionary test
        // refuses afterwards. The delete logs the removal (440-441), so it runs
        // under a probe like the create fixture's does.
        ("say-after-delete", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool deleted = false;
            Probe(() => deleted = module.DeleteNPC(agentId, scene));
            bool returned = module.Say(agentId, scene, "hello");
            run.Flag("deleted", deleted);
            AppendSayVerdicts(run, returned, avatar);
        }),

        // Two records, two calls, each to its own avatar: a port that spoke to
        // the wrong record, or to both, fails the per-avatar counts.
        ("say-two-npcs", run =>
        {
            var (module, scene, first, firstAvatar) = SayScene();
            var second = UUID.Random();
            module.CreateNPC(
                "Second", "Npc", ScenarioPosition, second, UUID.Random(),
                "- NPC -", UUID.Random(), true, scene, new AvatarAppearance());
            bool firstReturned = module.Say(first, scene, "one");
            bool secondReturned = module.Say(second, scene, "two");
            run.Flag("ids_differ", first != second);
            AppendSayCalls(run, "first", firstReturned, firstAvatar);
            AppendSayCalls(run, "second", secondReturned, SayAvatar(module, scene, second, "say-two-npcs"));
        }),

        ("shout-chosen-channel", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Shout(agentId, scene, "hello", 7);
            AppendSayVerdicts(run, returned, avatar);
        }),

        ("shout-unknown", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            bool returned = module.Shout(UUID.Random(), scene, "hello", 7);
            AppendSayVerdicts(run, returned, null);
        }),

        ("whisper-chosen-channel", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool returned = module.Whisper(agentId, scene, "hello", 3);
            AppendSayVerdicts(run, returned, avatar);
        }),

        ("whisper-unknown", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            bool returned = module.Whisper(UUID.Random(), scene, "hello", 3);
            AppendSayVerdicts(run, returned, null);
        }),

        // The three types are distinct on one record and one channel, in one
        // order: a port that swapped `Shout` and `Whisper`, or that routed all
        // three through `Say`, records a different kind here.
        ("shout-whisper-say-distinct", run =>
        {
            var (module, scene, agentId, avatar) = SayScene();
            bool shouted = module.Shout(agentId, scene, "loud", 7);
            bool whispered = module.Whisper(agentId, scene, "quiet", 7);
            bool said = module.Say(agentId, scene, "plain", 7);
            run.Flag("shouted", shouted);
            run.Flag("whispered", whispered);
            run.Flag("said", said);
            AppendSayCalls(run, "call", null, avatar);
        }),

        // Neither compiled pin type has a broadcast route: `INPCModule`
        // declares the two `Say` overloads, `Shout`, `Whisper`, `Touch` and the
        // rest, and `NPCModule` implements only those. The row's broadcast is
        // `NPCAvatar.Broadcast` (158-161), reachable only through the avatar.
        ("broadcast-no-module-route", run =>
        {
            run.Flag("module_has_broadcast", DeclaresBroadcast(typeof(NPCModule)));
            run.Flag("interface_has_broadcast", DeclaresBroadcast(typeof(INPCModule)));
        }),
    };

    /// <summary>
    /// The verdicts one chat scenario records: the module's answer, then the
    /// calls under <c>call</c>.
    /// </summary>
    static void AppendSayVerdicts(CreateRun run, bool returned, NPCAvatar avatar)
        => AppendSayCalls(run, "call", returned, avatar);

    /// <summary>
    /// The module's answer and every call it handed one avatar, each on its own
    /// line: the channel, the type the avatar's method names, the text and the
    /// text's UTF-8 byte length. The type is the double's, mirroring the one
    /// line each `NPCAvatar` method forwards with (143-156); what the pin
    /// decided is which of the three methods ran. A null <paramref name="returned"/>
    /// records no answer line, for a scenario that already flagged each call's.
    /// </summary>
    static void AppendSayCalls(
        CreateRun run,
        string prefix,
        bool? returned,
        NPCAvatar avatar)
    {
        if (returned.HasValue)
            run.Flag($"{prefix}_returned", returned.Value);
        List<NpcChatCall> chats = avatar?.Chats ?? new List<NpcChatCall>();
        run.Num($"{prefix}_calls", chats.Count);
        for (int index = 0; index < chats.Count; index++)
        {
            NpcChatCall call = chats[index];
            run.Num($"{prefix}{index}_channel", call.Channel);
            run.Set($"{prefix}{index}_kind", call.Kind.ToString());
            run.Set($"{prefix}{index}_text", Escape(call.Text));
            run.Num($"{prefix}{index}_text_bytes", Encoding.UTF8.GetByteCount(call.Text));
        }
    }

    /// <summary>One scenario's recorded verdicts, one `key value` line each.</summary>
    sealed class CreateRun
    {
        public List<string> Lines { get; } = new();

        public void Set(string key, string value) => Lines.Add(key + " " + value);

        public void Flag(string key, bool value) => Lines.Add(key + (value ? " true" : " false"));

        public void Num(string key, int value) => Lines.Add(key + " " + value);

        /// <summary>A long recorded whole — the option cast's past-int32
        /// answers included, which the (int) truncation hid.</summary>
        public void Long(string key, long value) => Lines.Add(key + " " + value);
    }

    static readonly Vector3 ScenarioPosition = new(128, 128, 25);

    /// <summary>The module as the shipped region registers it: the bare
    /// `[NPC]` section, enabled at the field-initial cap of 40 (Q627's
    /// `bare` variant).</summary>
    static NPCModule ShippedModule()
    {
        var module = new NPCModule();
        module.Initialise(new IniConfigSource(new StringReader("[NPC]\n")));
        return module;
    }

    /// <summary>A doubled scene with the avatar factory registered — which
    /// `SetNPCAppearance` (145-146) dereferences without a null check — and,
    /// when asked, a recording attachments module (`scene.AttachmentsModule`,
    /// read directly at 132 and 142).</summary>
    static Scene ScenarioScene(CallLog log, bool attachments)
    {
        var scene = new Scene();
        if (attachments)
            scene.AttachmentsModule = new RecordingAttachmentsModule(log);
        scene.RegisterModuleInterface<IAvatarFactoryModule>(new RecordingAvatarFactoryModule(log));
        return scene;
    }

    /// <summary>Runs one probe with the logger capturing, and returns a
    /// snapshot of the module's lines: the next probe clears the shared list,
    /// and a scenario that probes twice reads the first probe's lines after
    /// the second ran.</summary>
    static IReadOnlyList<string> Probe(Action action)
    {
        LoggerProvider.Clear();
        LoggerProvider.Capture = true;
        try
        {
            action();
        }
        finally
        {
            LoggerProvider.Capture = false;
        }
        return LoggerProvider.Messages().ToArray();
    }

    static NPCAvatar StandinViewer(Scene scene, UUID agentId, out AvatarAppearance appearance)
    {
        // A viewer stand-in: the circuit a login registers and the User-type
        // presence `AddNewAgent` (3382-3479) seats from it.
        var client = new NPCAvatar("Viewer", "Standin", agentId, ScenarioPosition, UUID.Random(), false, scene);
        client.CircuitCode = (uint)Random.Shared.Next(0, int.MaxValue);
        appearance = new AvatarAppearance();
        scene.AuthenticateHandler.AddNewCircuit(new AgentCircuitData
        {
            circuitcode = client.CircuitCode,
            AgentID = agentId,
            firstname = "Viewer",
            lastname = "Standin",
            ServiceURLs = new Dictionary<string, object>(),
            Appearance = appearance,
        });
        scene.AddNewAgent(client, PresenceType.User);
        return client;
    }

    /// <summary>
    /// The Q628 scenarios. Each runs the pinned module's real create,
    /// appearance-change and delete over the doubled world and records what it
    /// decided; the ids, circuit codes and born instants are drawn per run, so
    /// every recorded value is deterministic or relational.
    /// </summary>
    static List<(string Id, Action<CreateRun> Run)> CreateScenarios() => new()
    {
        // The chosen-id create (158-244): the id comes back, the seat holds
        // the owner, the sense flag, the born instant and the active group,
        // the group title is stored after the arrival, the appearance is the
        // copy `AddNewAgent`'s circuit data carries (204-212, Scene.cs 3436),
        // and the arrival ran with `ground` false (234).
        ("create-chosen", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var agentId = UUID.Random();
            var owner = UUID.Random();
            var groupId = UUID.Random();
            var input = new AvatarAppearance();
            UUID returned = UUID.Zero;
            Probe(() => returned = module.CreateNPC(
                "Probe", "Npc", ScenarioPosition, agentId, owner, "- NPC -", groupId, true,
                scene, input));
            AppendCreateVerdicts(run, scene, log, agentId, returned, owner, groupId, input, chosen: true);
        }),

        // The zero-id overload (151-156): the module draws the id (NPCAvatar.cs
        // 80) and the delegation's empty title and zero group are what the seat
        // stores.
        ("create-random", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var owner = UUID.Random();
            var input = new AvatarAppearance();
            UUID returned = UUID.Zero;
            Probe(() => returned = module.CreateNPC(
                "Probe", "Npc", ScenarioPosition, owner, true, scene, input));
            AppendCreateVerdicts(run, scene, log, returned, returned, owner, UUID.Zero, input, chosen: false);
        }),

        // Two chosen creates: both ids come back, both seat, two circuits.
        ("create-two-chosen", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: false);
            var module = ShippedModule();
            var first = UUID.Random();
            var second = UUID.Random();
            UUID returnedFirst = UUID.Zero;
            UUID returnedSecond = UUID.Zero;
            Probe(() =>
            {
                returnedFirst = module.CreateNPC(
                    "First", "Npc", ScenarioPosition, first, UUID.Random(), "- NPC -", UUID.Random(),
                    true, scene, new AvatarAppearance());
                returnedSecond = module.CreateNPC(
                    "Second", "Npc", ScenarioPosition, second, UUID.Random(), "- NPC -", UUID.Random(),
                    true, scene, new AvatarAppearance());
            });
            run.Flag("first_returned", returnedFirst == first);
            run.Flag("second_returned", returnedSecond == second);
            run.Num("circuits", scene.AuthenticateHandler.Circuits);
            run.Flag("both_seated",
                scene.GetScenePresence(first) != null && scene.GetScenePresence(second) != null);
            run.Flag("both_npc_roots",
                scene.GetScenePresence(first)?.IsNPC == true
                && !scene.GetScenePresence(first).IsChildAgent
                && scene.GetScenePresence(second)?.IsNPC == true
                && !scene.GetScenePresence(second).IsChildAgent);
        }),

        // Two zero-id creates: the drawn ids differ (the pin's comment at
        // 168-170 says a drawn id never collides).
        ("create-two-random", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: false);
            var module = ShippedModule();
            UUID first = UUID.Zero;
            UUID second = UUID.Zero;
            Probe(() =>
            {
                first = module.CreateNPC(
                    "First", "Npc", ScenarioPosition, UUID.Random(), true, scene, new AvatarAppearance());
                second = module.CreateNPC(
                    "Second", "Npc", ScenarioPosition, UUID.Random(), true, scene, new AvatarAppearance());
            });
            run.Flag("ids_differ", first != second);
            run.Flag("both_nonzero", first != UUID.Zero && second != UUID.Zero);
            run.Num("circuits", scene.AuthenticateHandler.Circuits);
            run.Flag("both_seated",
                scene.GetScenePresence(first) != null && scene.GetScenePresence(second) != null);
        }),

        // The collision refusal (171-176): a presence holds the chosen id, so
        // the second create logs the refusal and returns zero, the first seat
        // is untouched, no second circuit registers, and the first record is
        // still the module's to delete.
        ("create-collision", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var agentId = UUID.Random();
            var firstOwner = UUID.Random();
            UUID returnedFirst = UUID.Zero;
            UUID returnedSecond = UUID.Zero;
            IReadOnlyList<string> messages = Probe(() =>
            {
                returnedFirst = module.CreateNPC(
                    "First", "Npc", ScenarioPosition, agentId, firstOwner, "- NPC -", UUID.Random(),
                    true, scene, new AvatarAppearance());
                returnedSecond = module.CreateNPC(
                    "Second", "Npc", ScenarioPosition, agentId, UUID.Random(), "- OTHER -", UUID.Random(),
                    true, scene, new AvatarAppearance());
            });
            var sp = scene.GetScenePresence(agentId);
            // The circuit count is read before the delete below runs: the
            // delete's cleanup removes the one circuit the first create
            // registered, and the verdict is about what the refusal left.
            int circuitsAfterCreates = scene.AuthenticateHandler.Circuits;
            run.Flag("first_returned", returnedFirst == agentId);
            run.Flag("second_returned_zero", returnedSecond == UUID.Zero);
            run.Flag("refusal_logged", messages.Any(m => m.Contains("refusing to create NPC")));
            run.Flag("refusal_names_first", messages.Any(m => m.Contains("First Npc")));
            run.Num("circuits", circuitsAfterCreates);
            run.Flag("seated_untouched",
                sp != null && sp.Grouptitle == "- NPC -" && sp.ControllingClient.OwnerID == firstOwner);
            bool deleted = false;
            Probe(() => deleted = module.DeleteNPC(agentId, scene));
            run.Flag("first_still_deletable", deleted);
        }),

        // The collision check reads every presence (171), so a plain seated
        // presence — a viewer stand-in, not the module's — refuses the create
        // too, and the refusal names it.
        ("create-collision-viewer", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var viewerId = UUID.Random();
            StandinViewer(scene, viewerId, out _);
            int circuitsBefore = scene.AuthenticateHandler.Circuits;
            UUID returned = UUID.Zero;
            IReadOnlyList<string> messages = Probe(() => returned = module.CreateNPC(
                "Cloner", "Npc", ScenarioPosition, viewerId, UUID.Random(), "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance()));
            var sp = scene.GetScenePresence(viewerId);
            run.Flag("returned_zero", returned == UUID.Zero);
            run.Flag("refusal_logged", messages.Any(m => m.Contains("refusing to create NPC")));
            run.Flag("refusal_names_viewer", messages.Any(m => m.Contains("Viewer Standin")));
            run.Num("circuits_before", circuitsBefore);
            run.Num("circuits_after", scene.AuthenticateHandler.Circuits);
            run.Flag("viewer_survives", sp != null);
            run.Flag("viewer_not_npc", sp != null && !sp.IsNPC);
        }),

        // `SetNPCAppearance` (121-149) with both modules present: the delete
        // runs with `silent` false (132-133), the look is replaced by the copy
        // (137-139), the rez follows (142-143), `SendAppearance` carries the
        // NPC's id (145-146), and the name, title and owner beside the
        // appearance stay.
        ("set-appearance-full", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var agentId = UUID.Random();
            var owner = UUID.Random();
            Probe(() => module.CreateNPC(
                "Looks", "Npc", ScenarioPosition, agentId, owner, "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance()));
            var sp = scene.GetScenePresence(agentId);
            AvatarAppearance before = sp.Appearance;
            var next = new AvatarAppearance();
            log.Reset();
            var factory = (RecordingAvatarFactoryModule)scene.RequestModuleInterface<IAvatarFactoryModule>();
            bool changed = false;
            Probe(() => changed = module.SetNPCAppearance(agentId, next, scene));
            run.Flag("changed", changed);
            run.Set("call_order", log.Order);
            run.Flag("appearance_replaced", !ReferenceEquals(sp.Appearance, before));
            run.Flag("copy_flag", sp.Appearance.CopiedVisualParams);
            run.Flag("copy_source_is_input", ReferenceEquals(sp.Appearance.Source, next));
            run.Flag("name_kept", sp.Name == "Looks Npc");
            run.Flag("grouptitle_kept", sp.Grouptitle == "- NPC -");
            run.Flag("owner_kept", sp.ControllingClient.OwnerID == owner);
            run.Num("send_appearance_calls", factory.Sent.Count);
            run.Flag("send_appearance_id_matches", factory.Sent.Count == 1 && factory.Sent[0] == agentId);
        }),

        // With no attachments module the change still completes: the two gated
        // calls (132-133, 142-143) do not run and only the send remains.
        ("set-appearance-no-attachments", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: false);
            var module = ShippedModule();
            var agentId = UUID.Random();
            Probe(() => module.CreateNPC(
                "Looks", "Npc", ScenarioPosition, agentId, UUID.Random(), "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance()));
            var sp = scene.GetScenePresence(agentId);
            AvatarAppearance before = sp.Appearance;
            log.Reset();
            bool changed = false;
            Probe(() => changed = module.SetNPCAppearance(agentId, new AvatarAppearance(), scene));
            run.Flag("changed", changed);
            run.Set("call_order", log.Order);
            run.Num("delete_calls", log.CountOf("delete-silent-false"));
            run.Num("rez_calls", log.CountOf("rez"));
            run.Num("send_appearance_calls", log.CountOf("send-appearance"));
            run.Flag("appearance_replaced", !ReferenceEquals(sp.Appearance, before));
        }),

        // The three refusals (123-129): a presence the module does not know, a
        // child presence, and a missing one. None runs a module-interface call.
        ("set-appearance-not-npc", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var viewerId = UUID.Random();
            var client = StandinViewer(scene, viewerId, out AvatarAppearance standin);
            // Promoted to root, so the child test (124) passes and the module's
            // dictionary (127-129) is what refuses.
            scene.GetScenePresence(viewerId).CompleteMovement(client, false);
            bool changed = true;
            Probe(() => changed = module.SetNPCAppearance(viewerId, new AvatarAppearance(), scene));
            run.Flag("changed", changed);
            run.Num("call_count", log.Calls.Count);
            run.Flag("appearance_untouched",
                ReferenceEquals(scene.GetScenePresence(viewerId).Appearance, standin));
        }),

        ("set-appearance-child", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var viewerId = UUID.Random();
            StandinViewer(scene, viewerId, out _);
            bool changed = true;
            Probe(() => changed = module.SetNPCAppearance(viewerId, new AvatarAppearance(), scene));
            run.Flag("changed", changed);
            run.Num("call_count", log.Calls.Count);
        }),

        ("set-appearance-missing", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            bool changed = true;
            Probe(() => changed = module.SetNPCAppearance(UUID.Random(), new AvatarAppearance(), scene));
            run.Flag("changed", changed);
            run.Num("call_count", log.Calls.Count);
        }),

        // `DeleteNPC` (417-449): the close runs `CloseAgent(agentID, false)`
        // (435) — `RemoveClient` (Scene.cs 4009-4129): the root's attachments
        // derez (4083) and the kill of the local id on every client
        // (4085-4091) — and the record goes after (436-439), the removal
        // logged (440-441).
        ("delete-full", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var agentId = UUID.Random();
            var observer = new KillObserver();
            scene.KillObservers.Add(observer);
            Probe(() => module.CreateNPC(
                "Gone", "Npc", ScenarioPosition, agentId, UUID.Random(), "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance()));
            uint localId = scene.GetScenePresence(agentId).LocalId;
            log.Reset();
            bool deleted = false;
            IReadOnlyList<string> messages = Probe(() => deleted = module.DeleteNPC(agentId, scene));
            run.Flag("deleted", deleted);
            run.Flag("presence_gone", scene.GetScenePresence(agentId) == null);
            run.Flag("circuit_gone", scene.AuthenticateHandler.GetAgentCircuitData(agentId) == null);
            run.Num("circuits", scene.AuthenticateHandler.Circuits);
            run.Flag("client_gone", !scene.Clients.ContainsKey(agentId));
            run.Num("kill_calls", observer.Killed.Count);
            run.Flag("kill_id_matches_seat",
                observer.Killed.Count == 1 && observer.Killed[0].Count == 1 && observer.Killed[0][0] == localId);
            run.Flag("kill_id_nonzero",
                observer.Killed.Count == 1 && observer.Killed[0][0] != 0);
            run.Set("call_order", log.Order);
            run.Flag("removed_logged", messages.Any(m => m.Contains("Removed NPC")));
        }),

        // An id the module does not know (421-431): false, nothing closed,
        // nothing logged.
        ("delete-unknown", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            bool deleted = true;
            IReadOnlyList<string> messages = Probe(() => deleted = module.DeleteNPC(UUID.Random(), scene));
            run.Flag("deleted", deleted);
            run.Flag("removed_logged", messages.Any(m => m.Contains("Removed NPC")));
            run.Num("circuits", scene.AuthenticateHandler.Circuits);
            run.Num("presence_count", scene.Presences.Count);
        }),

        // The second delete finds the record gone (421-431) and answers false.
        ("delete-twice", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: false);
            var module = ShippedModule();
            var agentId = UUID.Random();
            Probe(() => module.CreateNPC(
                "Twice", "Npc", ScenarioPosition, agentId, UUID.Random(), "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance()));
            bool first = false;
            bool second = true;
            Probe(() =>
            {
                first = module.DeleteNPC(agentId, scene);
                second = module.DeleteNPC(agentId, scene);
            });
            run.Flag("first_deleted", first);
            run.Flag("second_deleted", second);
            run.Num("circuits", scene.AuthenticateHandler.Circuits);
            run.Flag("presence_gone", scene.GetScenePresence(agentId) == null);
        }),

        // The collision check reads the presences, so after the delete freed
        // the id a create with the same id is admitted again.
        ("delete-recreate", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: false);
            var module = ShippedModule();
            var agentId = UUID.Random();
            Probe(() => module.CreateNPC(
                "Again", "Npc", ScenarioPosition, agentId, UUID.Random(), "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance()));
            bool deleted = false;
            UUID recreated = UUID.Zero;
            Probe(() =>
            {
                deleted = module.DeleteNPC(agentId, scene);
                recreated = module.CreateNPC(
                    "Again", "Npc", ScenarioPosition, agentId, UUID.Random(), "- NPC -", UUID.Random(),
                    true, scene, new AvatarAppearance());
            });
            var sp = scene.GetScenePresence(agentId);
            run.Flag("first_deleted", deleted);
            run.Flag("recreated_returned", recreated == agentId);
            run.Flag("recreated_seated", sp != null);
            run.Flag("recreated_npc_root", sp != null && sp.IsNPC && !sp.IsChildAgent);
            run.Num("circuits", scene.AuthenticateHandler.Circuits);
        }),

        // A presence the module does not know is not the module's to close:
        // the record check comes first, so the viewer stand-in survives with
        // its circuit and no kill runs.
        ("delete-non-npc-presence", run =>
        {
            var log = new CallLog();
            var scene = ScenarioScene(log, attachments: true);
            var module = ShippedModule();
            var viewerId = UUID.Random();
            var client = StandinViewer(scene, viewerId, out _);
            scene.GetScenePresence(viewerId).CompleteMovement(client, false);
            var observer = new KillObserver();
            scene.KillObservers.Add(observer);
            bool deleted = true;
            Probe(() => deleted = module.DeleteNPC(viewerId, scene));
            run.Flag("deleted", deleted);
            run.Flag("presence_survives", scene.GetScenePresence(viewerId) != null);
            run.Flag("circuit_survives", scene.AuthenticateHandler.GetAgentCircuitData(viewerId) != null);
            run.Num("kill_calls", observer.Killed.Count);
        }),
    };

    /// <summary>The position the move scenarios pass: every component is
    /// exactly representable as an f32, so the recorded bytes are stable and
    /// the Rust comparison reads the same value back.</summary>
    static readonly Vector3 MoveTargetPosition = new(150.25f, 120.5f, 30.75f);

    /// <summary>The presence the pinned create seated, or a named failure.
    /// `CreateNPC` refuses without seating at the cap (162-166), on an id that
    /// already has a presence (170-176) or when the avatar constructor throws
    /// (188-192), and a scenario that reads the seat back dereferences it. The
    /// check names the scenario the way `Compare` names a differing line, so a
    /// pin change that stops the seating fails as a named line rather than a
    /// null dereference carrying no fixture line and no digest.</summary>
    static ScenePresence SeatedPresence(Scene scene, UUID agentId, string scenario)
    {
        ScenePresence sp = scene.GetScenePresence(agentId);
        if (sp == null)
        {
            throw new InvalidOperationException(
                $"{scenario}: the scene holds no presence for {agentId}; "
                + "the pinned create did not seat it");
        }
        return sp;
    }

    /// <summary>A doubled scene with the shipped module and one created NPC:
    /// the world the move, sit and stand scenarios drive. The module is the
    /// Q627 `bare` section; the create is the chosen-id overload, so the
    /// scenario knows the agent id, and the presence is the seat
    /// `AddNewAgent` gave it.</summary>
    static (NPCModule Module, Scene Scene, UUID AgentId, ScenePresence Presence) MoveSitScene()
    {
        var scene = new Scene();
        var module = ShippedModule();
        var agentId = UUID.Random();
        module.CreateNPC(
            "Walker",
            "Npc",
            ScenarioPosition,
            agentId,
            UUID.Random(),
            "- NPC -",
            UUID.Random(),
            true,
            scene,
            new AvatarAppearance());
        return (module, scene, agentId, SeatedPresence(scene, agentId, "MoveSitScene"));
    }

    /// <summary>
    /// The Q629 scenarios. Each runs the pinned module's real move, sit or
    /// stand over the doubled world and records what it decided and the
    /// arguments it handed the presence: the module's two checks and its
    /// seated/ground-sitting refusal (`NPCModule.cs` 251, 254, 256-257), the zero
    /// offset the sit passes (338), and the answers (266, 340, 375). The
    /// flags are recorded each on its own line and the two mixed cases give
    /// every flag a value different from its neighbours, so a swapped pair,
    /// a dropped call or a wrong record cannot match.
    /// </summary>
    static List<(string Id, Action<CreateRun> Run)> MoveSitStandScenarios() => new()
    {
        // MoveToTarget (246-266) on a standing NPC: both checks pass and the
        // refusal does not fire, so the presence move runs with all four
        // arguments passed through (264).
        ("move-flags-true", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, true, true, true);
            AppendMoveVerdicts(run, returned, sp);
        }),

        ("move-flags-false", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, false, false, false);
            AppendMoveVerdicts(run, returned, sp);
        }),

        // The two mixed cases: with all-true and all-false alone every flag
        // carries the same value, so a swapped pair would still match; here
        // noFly differs from landAtTarget and running, in both directions.
        ("move-flags-mixed", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, true, false, true);
            AppendMoveVerdicts(run, returned, sp);
        }),

        ("move-flags-mixed-2", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, false, true, false);
            AppendMoveVerdicts(run, returned, sp);
        }),

        // The refusal (256-257): a seated NPC and a ground-sitting NPC each
        // answer false before the move call, and so does one holding both
        // flags. The test is `IsSatOnObject || SitGround`; each single-flag
        // case tells the two flags apart, and the both-flag case tells the
        // disjunction from a conjunction.
        ("move-seated", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            sp.IsSatOnObject = true;
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, true, true, true);
            run.Flag("returned", returned);
            run.Num("move_calls", sp.MoveToTargetCalls);
        }),

        ("move-ground", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            sp.SitGround = true;
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, true, true, true);
            run.Flag("returned", returned);
            run.Num("move_calls", sp.MoveToTargetCalls);
        }),

        ("move-seated-ground", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            sp.IsSatOnObject = true;
            sp.SitGround = true;
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, true, true, true);
            run.Flag("returned", returned);
            run.Num("move_calls", sp.MoveToTargetCalls);
        }),

        // The record test (251) comes first: a viewer presence the module does
        // not know answers false, and the viewer's presence is never moved.
        ("move-viewer", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            var viewerId = UUID.Random();
            StandinViewer(scene, viewerId, out _);
            var sp = SeatedPresence(scene, viewerId, "move-viewer");
            bool returned = module.MoveToTarget(viewerId, scene, MoveTargetPosition, true, true, true);
            run.Flag("returned", returned);
            run.Num("move_calls", sp.MoveToTargetCalls);
            run.Flag("viewer_not_npc", !sp.IsNPC);
        }),

        // The presence test (254): a record whose presence is gone answers
        // false and nothing is moved — the module reads the presence through
        // `TryGetScenePresence`, not through its own dictionary.
        ("move-record-without-presence", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            scene.Presences.Remove(agentId);
            bool returned = module.MoveToTarget(agentId, scene, MoveTargetPosition, true, true, true);
            run.Flag("returned", returned);
            run.Num("move_calls", sp.MoveToTargetCalls);
        }),

        // Neither test (251, 254): an unknown id answers false. A port that
        // skipped the presence test would dereference nothing and answer the
        // same here — the case above is the one that tells the tests apart.
        ("move-unknown", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            bool returned = module.MoveToTarget(UUID.Random(), scene, MoveTargetPosition, true, true, true);
            run.Flag("returned", returned);
        }),

        // Sit (329-340): both checks pass, and the module hands the presence
        // its own record's avatar (338 — the second NPC's, not the first's),
        // the agent id, the part id and `Vector3.Zero`, the zero offset the
        // row names. The module answers true whatever the presence does with
        // the request (340).
        ("sit-npc", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            var firstId = UUID.Random();
            var secondId = UUID.Random();
            var partId = UUID.Random();
            module.CreateNPC(
                "First", "Npc", ScenarioPosition, firstId, UUID.Random(), "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance());
            module.CreateNPC(
                "Second", "Npc", ScenarioPosition, secondId, UUID.Random(), "- NPC -", UUID.Random(),
                true, scene, new AvatarAppearance());
            var sp = SeatedPresence(scene, secondId, "sit-npc");
            var firstClient = SeatedPresence(scene, firstId, "sit-npc").ControllingClient;
            bool returned = module.Sit(secondId, partId, scene);
            run.Flag("returned", returned);
            run.Num("sit_calls", sp.SitCalls);
            run.Flag("avatar_is_record", ReferenceEquals(sp.LastSitAvatar, sp.ControllingClient));
            run.Flag("avatar_not_first", !ReferenceEquals(sp.LastSitAvatar, firstClient));
            run.Flag("agent_matches", sp.LastSitAgentId == secondId);
            run.Flag("part_matches", sp.LastSitPartId == partId);
            run.Flag("offset_zero", sp.LastSitOffset == Vector3.Zero);
            run.Set("offset_x", sp.LastSitOffset.X.ToString(CultureInfo.InvariantCulture));
            run.Set("offset_y", sp.LastSitOffset.Y.ToString(CultureInfo.InvariantCulture));
            run.Set("offset_z", sp.LastSitOffset.Z.ToString(CultureInfo.InvariantCulture));
        }),

        // The record test (333): a viewer presence the module does not know
        // answers false and the sit never runs.
        ("sit-viewer", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            var viewerId = UUID.Random();
            StandinViewer(scene, viewerId, out _);
            var sp = SeatedPresence(scene, viewerId, "sit-viewer");
            bool returned = module.Sit(viewerId, UUID.Random(), scene);
            run.Flag("returned", returned);
            run.Num("sit_calls", sp.SitCalls);
        }),

        // Neither test: an unknown id answers false.
        ("sit-unknown", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            bool returned = module.Sit(UUID.Random(), UUID.Random(), scene);
            run.Flag("returned", returned);
        }),

        // Stand (364-375): both checks pass and the presence stands (373);
        // the module answers true. The sit state the pinned
        // `ScenePresence.StandUp` (3334-3436) clears is the scene test's —
        // `ScenePresence.cs` is not compiled here.
        ("stand-npc", run =>
        {
            var (module, scene, agentId, sp) = MoveSitScene();
            bool returned = module.Stand(agentId, scene);
            run.Flag("returned", returned);
            run.Num("stand_calls", sp.StandUpCalls);
        }),

        ("stand-viewer", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            var viewerId = UUID.Random();
            StandinViewer(scene, viewerId, out _);
            var sp = SeatedPresence(scene, viewerId, "stand-viewer");
            bool returned = module.Stand(viewerId, scene);
            run.Flag("returned", returned);
            run.Num("stand_calls", sp.StandUpCalls);
        }),

        ("stand-unknown", run =>
        {
            var scene = new Scene();
            var module = ShippedModule();
            bool returned = module.Stand(UUID.Random(), scene);
            run.Flag("returned", returned);
        }),
    };

    /// <summary>The verdicts an admitted move records: the answer, the call
    /// count, the position and each flag on its own line.</summary>
    static void AppendMoveVerdicts(CreateRun run, bool returned, ScenePresence sp)
    {
        run.Flag("returned", returned);
        run.Num("move_calls", sp.MoveToTargetCalls);
        run.Flag("move_pos_matches", sp.LastMoveTarget == MoveTargetPosition);
        run.Set("move_pos_x", sp.LastMoveTarget.X.ToString(CultureInfo.InvariantCulture));
        run.Set("move_pos_y", sp.LastMoveTarget.Y.ToString(CultureInfo.InvariantCulture));
        run.Set("move_pos_z", sp.LastMoveTarget.Z.ToString(CultureInfo.InvariantCulture));
        run.Flag("no_fly", sp.LastMoveNoFly);
        run.Flag("land_at_target", sp.LastMoveLandAtTarget);
        run.Flag("running", sp.LastMoveRunning);
    }

    /// <summary>
    /// The verdicts every admitted create records, chosen id or drawn: the
    /// seat and its identity, the stored owner, group and appearance, the
    /// circuit's shape, and the arrival's two facts.
    /// </summary>
    static void AppendCreateVerdicts(
        CreateRun run,
        Scene scene,
        CallLog log,
        UUID checkedId,
        UUID returned,
        UUID owner,
        UUID groupId,
        AvatarAppearance input,
        bool chosen)
    {
        var sp = scene.GetScenePresence(checkedId);
        if (chosen)
            run.Flag("returned_matches_chosen", returned == checkedId);
        else
            run.Flag("returned_nonzero", returned != UUID.Zero);
        run.Num("circuits", scene.AuthenticateHandler.Circuits);
        run.Flag("seated", sp != null);
        run.Flag("presence_type_npc", sp != null && sp.IsNPC);
        run.Flag("root_after_create", sp != null && !sp.IsChildAgent);
        run.Flag("owner_stored", sp != null && sp.ControllingClient.OwnerID == owner);
        run.Flag("sense_as_agent", sp != null && sp.ControllingClient.SenseAsAgent);
        run.Flag("born_nonempty", sp != null && !string.IsNullOrEmpty(sp.ControllingClient.Born));
        if (chosen)
            run.Flag("active_group_matches", sp != null && sp.ControllingClient.ActiveGroupId == groupId);
        else
            run.Flag("active_group_zero", sp != null && sp.ControllingClient.ActiveGroupId == UUID.Zero);
        if (chosen)
            run.Set("grouptitle", sp?.Grouptitle ?? "<null>");
        else
            run.Flag("grouptitle_empty", sp != null && sp.Grouptitle == "");
        run.Flag("name_matches", sp != null && sp.Name == "Probe Npc");
        run.Flag("appearance_copy", sp != null && sp.Appearance != null && !ReferenceEquals(sp.Appearance, input));
        run.Flag("appearance_copy_flag", sp != null && sp.Appearance != null && sp.Appearance.CopiedVisualParams);
        run.Flag("appearance_source_is_input", sp != null && sp.Appearance != null && ReferenceEquals(sp.Appearance.Source, input));
        run.Num("movement_calls", sp?.MovementCalls ?? 0);
        run.Flag("movement_ground_false", sp != null && !sp.LastMovementGround);
        run.Num("attachments_rez_calls", log.CountOf("rez"));
        run.Flag("local_id_nonzero", sp != null && sp.LocalId != 0);
        AgentCircuitData acd = scene.AuthenticateHandler.GetAgentCircuitData(checkedId);
        run.Flag("circuit_matches_acd",
            acd != null && sp != null && sp.ControllingClient.CircuitCode == acd.circuitcode);
        run.Flag("circuit_below_int_max", acd != null && acd.circuitcode < int.MaxValue);
        run.Num("send_appearance_calls", log.CountOf("send-appearance"));
    }

    /// <summary>
    /// One variant's recorded outcome: the resolved fields, or the exception
    /// `Initialise` threw with its message.
    /// </summary>
    static void AppendOutcome(StringBuilder text, Outcome outcome)
    {
        if (outcome.Error != null)
        {
            text.Append("threw ").Append(outcome.Error).Append('\n');
            if (outcome.Message != null)
                text.Append("message ").Append(Escape(outcome.Message)).Append('\n');
            return;
        }
        text.Append("enabled ").Append(outcome.Enabled ? "true" : "false").Append('\n');
        text.Append("flags ").Append(outcome.Flags).Append('\n');
        text.Append("allow_not_owned ").Append(Bool(outcome.AllowNotOwned)).Append('\n');
        text.Append("allow_sense_as_avatar ").Append(Bool(outcome.AllowSenseAsAvatar)).Append('\n');
        text.Append("allow_clone_other_avatars ").Append(Bool(outcome.AllowCloneOtherAvatars)).Append('\n');
        text.Append("no_npc_group ").Append(Bool(outcome.NoNpcGroup)).Append('\n');
        text.Append("max ").Append(outcome.Max).Append('\n');
        if (outcome.Probed)
        {
            text.Append("circuits ").Append(outcome.Circuits).Append('\n');
            text.Append("avatar_exception ").Append(Bool(outcome.AvatarException)).Append('\n');
        }
    }

    /// <summary>
    /// The verbatim text of one section of an ini: the header line through the
    /// line before the next header. A text slice, not a parser; Nini parses
    /// the whole file in <see cref="Run"/>.
    /// </summary>
    static string ExtractSection(string ini, string name)
    {
        string[] lines = ini.Replace("\r\n", "\n").Split('\n');
        var section = new StringBuilder();
        bool inside = false;
        foreach (string line in lines)
        {
            string trimmed = line.TrimStart();
            if (!inside)
            {
                if (trimmed.StartsWith("[" + name + "]", StringComparison.Ordinal))
                    inside = true;
                else
                    continue;
            }
            else if (trimmed.StartsWith("[", StringComparison.Ordinal))
            {
                break;
            }
            section.Append(line).Append('\n');
        }
        if (!inside)
            throw new InvalidOperationException("the shipped ini has no [" + name + "] section");
        return section.ToString();
    }

    static string Bool(bool value) => value ? "true" : "false";

    /// <summary>
    /// One recorded run. <see cref="CreateCount"/> is the root-presence count the
    /// cap test at NPCModule.cs 164 is given, and `null` means the variant records
    /// `Initialise` alone. At the pin that count is `Scene.GetRootNPCCount`, which
    /// delegates to the root-agent count (Scene.cs 5708-5711, TB308); the oracle
    /// supplies the number, so no verdict here depends on which counter the pin
    /// meant and the count's source is P5.41's decision.
    /// </summary>
    sealed record Variant(string Id, string Section, int? CreateCount = null);

    static List<Variant> Variants() => new()
    {
        // The shipped section itself is the `shipped-section` variant below,
        // extracted from the embedded pin file. No [NPC] section at all:
        // Configs["NPC"] is null and both modules stay off (NPCModule.cs
        // 56-58, BotManager.cs 188-189).
        new("missing", """
[Terrain]
    InitialTerrain = "pinhead-island"
"""),
        // The section with no keys at all: it exists, so Enabled defaults true.
        new("bare", """
[NPC]

[Terrain]
    InitialTerrain = "pinhead-island"
"""),
        new("enabled-false", "[NPC]\n    Enabled = false\n"),
        new("enabled-true", "[NPC]\n    Enabled = true\n"),
        // Nini's GetBoolean throws ArgumentException on anything else.
        new("enabled-garbage", "[NPC]\n    Enabled = maybe\n"),
        new("enabled-empty", "[NPC]\n    Enabled =\n"),
        // Case and padding: the parser trims the value and the key match is
        // exact, so a wrongly cased key misses the read (NPCModule.cs 58).
        new("enabled-padded-case", "[NPC]\n    Enabled =  TRUE \n"),
        new("lower-key-miss", "[NPC]\n    enabled = false\n"),
        // The section name is exact-case too, and this is the spelling that tells
        // the two apart: `[npc]` with no keys. If `Configs["NPC"]` missed it the
        // module is off (`enabled false`); if Nini folded the case it would find
        // the section and answer `Enabled`'s default true. A lowercase section
        // *with* `Enabled = false` answers false either way and proves nothing.
        new("section-lower-miss", "[npc]\n"),
        // The cap field: the shipped default, the two unlimited spellings, a
        // configured value, and the two throws.
        new("cap-default", "[NPC]\n    Enabled = true\n"),
        new("cap-zero", "[NPC]\n    MaxNumberNPCsPerScene = 0\n"),
        new("cap-negative", "[NPC]\n    MaxNumberNPCsPerScene = -1\n"),
        new("cap-seven", "[NPC]\n    MaxNumberNPCsPerScene = 7\n"),
        new("cap-plus-sign", "[NPC]\n    MaxNumberNPCsPerScene = +12\n"),
        new("cap-leading-zero", "[NPC]\n    MaxNumberNPCsPerScene = 007\n"),
        new("cap-garbage", "[NPC]\n    MaxNumberNPCsPerScene = seven\n"),
        new("cap-overflow", "[NPC]\n    MaxNumberNPCsPerScene = 2147483648\n"),
        // The four flags, every one false.
        new("flags-false", """
[NPC]
    AllowNotOwned = false
    AllowSenseAsAvatar = false
    AllowCloneOtherAvatars = false
    NoNPCGroup = false
"""),
        // One flag false at a time. `flags-false` clears all four and every other
        // variant sets them, so with those alone the recorded int is 15 or 0 and
        // a wrong bit position in the comparison would still match: each of these
        // pins one of `NPCOptionsFlags`' four bits (INPCModule.cs 38-41) on its
        // own, which is what makes the recorded int worth comparing.
        new("flags-not-owned-false", """
[NPC]
    AllowNotOwned = false
"""),
        new("flags-sense-false", """
[NPC]
    AllowSenseAsAvatar = false
"""),
        new("flags-clone-false", """
[NPC]
    AllowCloneOtherAvatars = false
"""),
        new("flags-group-false", """
[NPC]
    NoNPCGroup = false
"""),
        // A disabled module reads none of them: the flags stay at None (59)
        // and the cap field keeps its initial 40 (48), because 62-74 are
        // inside `if (Enabled)`.
        new("disabled-keeps-initial-cap", """
[NPC]
    Enabled = false
    MaxNumberNPCsPerScene = 7
    AllowNotOwned = false
    AllowSenseAsAvatar = false
    AllowCloneOtherAvatars = false
    NoNPCGroup = false
"""),
        // The key spellings are exact: these three miss their reads.
        new("lower-flag-miss", """
[NPC]
    allownotowned = false
    allowsenseasavatar = false
    allowcloneotheravatars = false
    nonpcgroup = false
"""),
        // The cap gate itself: the pinned `CreateNPC` run with the root-presence
        // count the test at 162-166 is given. A refusal returns before the
        // circuit at 227, so `circuits 0` is the gate refusing and `circuits 1`
        // is a create it admitted. The `> 0` test is what makes 0 and a negative
        // value unlimited, and a field-only recording cannot tell that apart from
        // a cap of 0 refusing everything.
        new("gate-cap40-at-40", "[NPC]\n", 40),
        new("gate-cap40-below-40", "[NPC]\n", 39),
        new("gate-cap7-at-7", "[NPC]\n    MaxNumberNPCsPerScene = 7\n", 7),
        new("gate-cap7-below-7", "[NPC]\n    MaxNumberNPCsPerScene = 7\n", 6),
        new("gate-cap0-unlimited", "[NPC]\n    MaxNumberNPCsPerScene = 0\n", 1000),
        new("gate-cap-negative-unlimited", "[NPC]\n    MaxNumberNPCsPerScene = -1\n", 1000),
    };

    sealed class Outcome
    {
        public string Error;
        public string Message;
        public bool Enabled;
        public int Flags;
        public bool AllowNotOwned;
        public bool AllowSenseAsAvatar;
        public bool AllowCloneOtherAvatars;
        public bool NoNpcGroup;
        public int Max;
        public bool Probed;
        public int Circuits;
        public bool AvatarException;
    }

    /// <summary>
    /// Runs the pinned module's real Initialise over one configuration and
    /// reads the three resolved fields, the cap field by reflection.
    /// </summary>
    static Outcome Run(string section, int? createCount)
    {
        var outcome = new Outcome();
        try
        {
            IConfigSource source = new IniConfigSource(new StringReader(section));
            NPCModule module = new();
            module.Initialise(source);
            outcome.Enabled = module.Enabled;
            var flags = module.NPCOptionFlags;
            outcome.Flags = (int)flags;
            outcome.AllowNotOwned = (flags & NPCOptionsFlags.AllowNotOwned) != 0;
            outcome.AllowSenseAsAvatar = (flags & NPCOptionsFlags.AllowSenseAsAvatar) != 0;
            outcome.AllowCloneOtherAvatars = (flags & NPCOptionsFlags.AllowCloneOtherAvatars) != 0;
            outcome.NoNpcGroup = (flags & NPCOptionsFlags.NoNPCGroup) != 0;
            FieldInfo field = typeof(NPCModule).GetField(
                "m_MaxNumberNPCperScene", BindingFlags.Instance | BindingFlags.NonPublic);
            if (field == null)
                throw new InvalidOperationException("the pin's cap field moved or was renamed");
            outcome.Max = (int)field.GetValue(module);

            if (createCount is int count)
            {
                // The cap test is CreateNPC's first statement (162-166), so a
                // refusal returns before the circuit is registered (227). The
                // registered-circuit count is the discriminator: the returned id
                // cannot be one, because the zero-id constructor draws a random
                // id the pin never repeats (NPCAvatar.cs 80).
                var scene = new Scene { RootNPCCount = count };
                LoggerProvider.Clear();
                LoggerProvider.Capture = true;
                try
                {
                    module.CreateNPC(
                        "Probe", "Npc", new Vector3(128, 128, 25),
                        UUID.Zero, true, scene, new AvatarAppearance());
                }
                finally
                {
                    LoggerProvider.Capture = false;
                }
                outcome.Probed = true;
                outcome.Circuits = scene.AuthenticateHandler.Circuits;
                outcome.AvatarException = LoggerProvider.Messages().Any(message =>
                    message.Contains("exception creating NPC avatar", StringComparison.Ordinal));
            }
        }
        catch (Exception exception)
        {
            outcome.Error = exception.GetType().Name;
            outcome.Message = exception.Message;
        }
        return outcome;
    }

    /// <summary>
    /// The pin's shipped RegionServerDefaults.ini, embedded at build time
    /// (NpcOracle.csproj), so the shipped-master variant runs the real file.
    /// </summary>
    static string ShippedMaster()
    {
        Assembly assembly = Assembly.GetExecutingAssembly();
        string name = Array.Find(
            assembly.GetManifestResourceNames(),
            candidate => candidate.EndsWith("RegionServerDefaults.ini", StringComparison.Ordinal));
        if (name == null)
            return null;
        using Stream stream = assembly.GetManifestResourceStream(name);
        using var reader = new StreamReader(stream, Encoding.UTF8);
        return reader.ReadToEnd();
    }

    // --- Q631 (P5.45): the bot session --------------------------------------

    /// <summary>
    /// One scenario's world: the doubled region, the pinned NPC module the bot
    /// manager drives, the pinned bot manager itself and the persistence stub
    /// its `RegionLoaded` built. `Close` stops the navigation poll timer the
    /// pinned `Initialise` starts (191-195) and clears the console static, so
    /// one scenario leaves nothing behind for the next.
    /// </summary>
    sealed class BotWorld
    {
        public CallLog Log;
        public Scene Scene;
        public NPCModule Npc;
        public BotManager Bots;
        public BotPersistenceManager Persistence;
        public StubConsole Console;

        public void Close()
        {
            Bots?.Close();
            MainConsole.Instance = null;
        }
    }

    /// <summary>
    /// The bot manager as the shipped region registers it: the bare `[NPC]`
    /// section, the same test `NPCModule.Initialise` takes (184-189), then
    /// `AddRegion` and `RegionLoaded`, which is what sets `m_npcModule` and
    /// builds the persistence manager. `registerModule: false` leaves the scene
    /// with no `INPCModule`, the state `RegionLoaded` turns the manager off in
    /// (209-215). The console static is set because `RegisterConsoleCommands`
    /// (1821-1834) dereferences it, as the pin's startup has.
    /// </summary>
    static BotWorld NewBotWorld(bool registerModule = true, bool attachments = true)
    {
        var world = new BotWorld();
        world.Log = new CallLog();
        world.Console = new StubConsole();
        MainConsole.Instance = world.Console;
        world.Scene = ScenarioScene(world.Log, attachments);
        world.Npc = ShippedModule();
        if (registerModule)
            world.Scene.RegisterModuleInterface<INPCModule>(world.Npc);
        world.Bots = new BotManager();
        Probe(() =>
        {
            world.Bots.Initialise(new IniConfigSource(new StringReader("[NPC]\n")));
            world.Bots.AddRegion(world.Scene);
            world.Bots.RegionLoaded(world.Scene);
        });
        world.Persistence = (BotPersistenceManager)PrivateField(world.Bots, "m_persistence");
        return world;
    }

    /// <summary>
    /// A non-public instance field of the pinned module, read the way the Q627
    /// recording reads the private cap field: the name is the pin's, and a field
    /// that moved or was renamed stops the run rather than answering null.
    /// </summary>
    static object PrivateField(object target, string name)
    {
        FieldInfo field = target.GetType().GetField(
            name, BindingFlags.Instance | BindingFlags.NonPublic);
        if (field is null)
            throw new InvalidOperationException(
                $"the pin's {name} field moved or was renamed");
        return field.GetValue(target);
    }

    /// <summary>
    /// The `BotData` the pinned session holds for one bot, or null. `BotData` is
    /// internal to the pin's assembly, so the map is read through the
    /// non-generic interface.
    /// </summary>
    static object BotDataOf(BotManager manager, UUID botId)
    {
        if (PrivateField(manager, "m_bots") is not System.Collections.IDictionary map)
            throw new InvalidOperationException("the pin's bot map moved or was renamed");
        return map.Contains(botId) ? map[botId] : null;
    }

    /// <summary>One public field of a `BotData`, read by name.</summary>
    static object BotDataField(object data, string name)
    {
        if (data is null)
            throw new InvalidOperationException("the session holds no record for the bot");
        FieldInfo field = data.GetType().GetField(name);
        if (field is null)
            throw new InvalidOperationException(
                $"the pin's BotData.{name} field moved or was renamed");
        return field.GetValue(data);
    }

    /// <summary>A `BotData` UUID field.</summary>
    static UUID BotDataUuid(object data, string name) => (UUID)BotDataField(data, name);

    /// <summary>How many records the pinned session holds.</summary>
    static int BotDataCount(BotManager manager)
        => PrivateField(manager, "m_bots") is System.Collections.IDictionary map
            ? map.Count
            : -1;

    /// <summary>
    /// A presence seated the way a viewer login seats one: the circuit
    /// `AddNewAgent` looks up and, when `root` is set, the arrival's
    /// `CompleteMovement` (2375) that promotes it. The appearance carries the
    /// scenario's tag, so a recording can read which appearance a create took.
    /// </summary>
    static ScenePresence SeatOwner(Scene scene, UUID agentId, string tag, bool root = true)
    {
        var look = new AvatarAppearance { Tag = tag };
        var client = new NPCAvatar("Owner", "Resident", agentId, ScenarioPosition,
            UUID.Random(), false, scene);
        client.CircuitCode = (uint)Random.Shared.Next(0, int.MaxValue);
        scene.AuthenticateHandler.AddNewCircuit(new AgentCircuitData
        {
            circuitcode = client.CircuitCode,
            AgentID = agentId,
            firstname = "Owner",
            lastname = "Resident",
            ServiceURLs = new Dictionary<string, object>(),
            Appearance = look,
        });
        scene.AddNewAgent(client, PresenceType.User);
        ScenePresence sp = scene.GetScenePresence(agentId);
        if (root)
            sp.CompleteMovement(client, false);
        return sp;
    }

    /// <summary>
    /// The tag of the appearance the seat carries: `CreateNPC` copies the input
    /// onto the circuit data (204-212) and `AddNewAgent` seats that copy
    /// (`Scene.cs` 3436), so the seat's appearance's source is the appearance
    /// `CreateBotIn` handed over, and the marker rides the copy (Stubs.cs).
    /// `<untagged>` is an appearance the scenario never tagged — the empty one
    /// 525-526 builds — and `<none>` a seat with no appearance at all.
    /// </summary>
    static string SeatAppearanceTag(Scene scene, UUID botId)
    {
        ScenePresence sp = scene.GetScenePresence(botId);
        if (sp?.Appearance?.Source is null)
            return "<none>";
        return sp.Appearance.Source.Tag ?? "<untagged>";
    }

    /// <summary>How many kills the doubled scene's observers recorded.</summary>
    static int KillCalls(Scene scene)
    {
        int total = 0;
        foreach (KillObserver observer in scene.KillObservers)
            total += observer.Killed.Count;
        return total;
    }

    /// <summary>One admitted create through the `bot*` door, for the remove
    /// scenarios that are not about the create.</summary>
    static UUID CreateOne(BotWorld world, UUID owner)
    {
        UUID bot = UUID.Zero;
        Probe(() => bot = world.Bots.CreateBot(
            "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner, true, true, out _));
        return bot;
    }

    /// <summary>
    /// The standard verdicts one admitted create leaves: the id came back, the
    /// NPC is seated as a root NPC with the sense flag the door chose, the
    /// session holds the record, and the record and the NPC carry the owner and
    /// the scene the create stored.
    /// </summary>
    static void AppendBotCreateVerdicts(
        CreateRun run, BotWorld world, UUID bot, UUID owner, bool senseAsAgent)
    {
        object data = BotDataOf(world.Bots, bot);
        run.Flag("returned_nonzero", bot != UUID.Zero);
        run.Flag("npc_seated", world.Scene.GetScenePresence(bot) != null);
        run.Flag("npc_root", world.Scene.GetScenePresence(bot) is { IsChildAgent: false });
        run.Flag("npc_is_npc", world.Scene.GetScenePresence(bot)?.IsNPC == true);
        run.Flag("is_bot", world.Bots.IsBot(bot));
        run.Flag("record_present", data != null);
        run.Flag("record_bot_id_matches", data != null && BotDataUuid(data, "BotID") == bot);
        run.Flag("record_owner_matches", data != null && BotDataUuid(data, "OwnerID") == owner);
        run.Flag("record_scene_is_the_region",
            data != null && ReferenceEquals(BotDataField(data, "BotScene"), world.Scene));
        run.Flag("sense_as_agent",
            world.Scene.GetScenePresence(bot)?.ControllingClient?.SenseAsAgent == senseAsAgent);
        run.Flag("npc_owner_matches", world.Npc.GetOwner(bot) == owner);
        run.Flag("name_matches", world.Bots.GetBotName(bot) == "Probe Bot");
    }

    /// <summary>
    /// The Q631 scenarios. Each runs the pinned bot manager's real create and
    /// remove over the doubled region — and, through it, the pinned
    /// `NPCModule.CreateNPC` and `DeleteNPC` Q628 already records — and what it
    /// decided. The agent ids, circuit codes and born instants are drawn per
    /// run, so every recorded value is a literal the pin derives deterministically
    /// (the outfit keys) or a relation.
    /// </summary>
    static List<(string Id, Action<CreateRun> Run)> SessionScenarios() => new()
    {
        // `OutfitKey` (323-327): MD5 over the UTF-8 bytes of the owner's id, a
        // colon and the lower-cased name, read as the UUID's bytes in order. The
        // four literals are the pinned `Utils.MD5String` and `UUID.Parse`
        // answering those inputs. The relations tell the key apart from a
        // derivation that drops the owner, drops the name or skips the fold, and
        // the accented case from one that hashes ASCII or the system default.
        ("outfit-key", run =>
        {
            UUID owner = UUID.Parse("11111111-2222-3333-4444-555555555555");
            UUID other = UUID.Parse("22222222-3333-4444-5555-666666666666");
            UUID accented = UUID.Parse("abcdefab-cdef-abcd-efef-0123456789ab");
            UUID summer = BotManager.OutfitKey(owner, "summer");
            run.Set("key_summer", summer.ToString());
            run.Set("key_upper", BotManager.OutfitKey(owner, "SUMMER").ToString());
            run.Set("key_nil_owner", BotManager.OutfitKey(UUID.Zero, "").ToString());
            run.Set("key_accent", BotManager.OutfitKey(accented, "café").ToString());
            // The fold is `ToLowerInvariant` (326), a per-code-unit simple
            // mapping, and two characters part it from Rust's `str::to_lowercase`
            // and its full special casing: U+0130, whose lowercase is two code
            // points and which the invariant fold leaves alone, and a
            // final-position U+03A3, which no context reaches. Both are written
            // as escapes so the recording cannot drift with the file's encoding.
            // The two literals are the pin's answers for those names, and the two
            // relations tell the key apart from a fold that expands U+0130 to `i`
            // or applies the final sigma.
            run.Set("key_dotted_i", BotManager.OutfitKey(owner, "\u0130").ToString());
            run.Set("key_final_sigma", BotManager.OutfitKey(owner, "\u0391\u03A3").ToString());
            run.Flag("fold_is_case_insensitive",
                summer == BotManager.OutfitKey(owner, "SUMMER"));
            run.Flag("owner_is_in_the_key", summer != BotManager.OutfitKey(other, "summer"));
            run.Flag("name_is_in_the_key", summer != BotManager.OutfitKey(owner, "winter"));
            run.Flag("stable", summer == BotManager.OutfitKey(owner, "summer"));
            run.Flag("accent_is_not_ascii",
                BotManager.OutfitKey(accented, "café")
                != BotManager.OutfitKey(accented, "cafe"));
            run.Flag("dotted_i_is_not_folded_to_i",
                BotManager.OutfitKey(owner, "\u0130") != BotManager.OutfitKey(owner, "i"));
            run.Flag("sigma_is_not_contextual",
                BotManager.OutfitKey(owner, "\u0391\u03A3")
                == BotManager.OutfitKey(owner, "\u03b1\u03c3")
                && BotManager.OutfitKey(owner, "\u0391\u03A3")
                != BotManager.OutfitKey(owner, "\u03b1\u03c2"));
        }),

        // The `bot*` door (423-431) onto the nine-argument door (434-446) and
        // `CreateBotIn` (486-556): the id comes back, the NPC is seated as a
        // root NPC, the record holds the bot id, the owner, the script item and
        // the scene, the sense flag is true as 426 passes it, and the creating
        // script is registered for `bot_update` (427-429, 1782-1791). The
        // appearance is the owner's, cloned (507-514).
        ("create-bot-door", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                UUID script = UUID.Random();
                ScenePresence ownerSp = SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, null, script, owner, out reason));
                run.Flag("reason_null", reason is null);
                AppendBotCreateVerdicts(run, world, bot, owner, senseAsAgent: true);
                object data = BotDataOf(world.Bots, bot);
                run.Flag("record_script_item_matches",
                    data != null && BotDataUuid(data, "ScriptItemID") == script);
                var scripts = data is null ? null : BotDataField(data, "PathEventScripts") as List<UUID>;
                run.Num("path_scripts", scripts?.Count ?? -1);
                run.Flag("creating_script_registered",
                    scripts != null && scripts.Contains(script));
                run.Set("appearance_tag", SeatAppearanceTag(world.Scene, bot));
                run.Flag("appearance_is_a_copy_of_the_owner_look",
                    world.Scene.GetScenePresence(bot)?.Appearance?.Source?.Source
                    == ownerSp.Appearance);
                run.Flag("owner_still_seated", world.Scene.GetScenePresence(owner) != null);
            }
            finally
            {
                world.Close();
            }
        }),

        // The `osNpcCreate` door with the sense flag false (434-446): the same
        // bot and the same record, the flag the door chose stored, and — unlike
        // the `bot*` door — no path-event registration even though a script item
        // was passed, because 427-429 is the `bot*` door's own statement.
        ("create-osnpc-door-flags", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Random(), owner,
                    true, false, out reason));
                run.Flag("reason_null", reason is null);
                AppendBotCreateVerdicts(run, world, bot, owner, senseAsAgent: false);
                object data = BotDataOf(world.Bots, bot);
                var scripts = data is null ? null : BotDataField(data, "PathEventScripts") as List<UUID>;
                run.Num("path_scripts", scripts?.Count ?? -1);
            }
            finally
            {
                world.Close();
            }
        }),

        // `OS_NPC_NOT_OWNED` (435, 538): `npcOwner` is the zero id, so the
        // record's owner and the NPC's owner are both zero, and the remove
        // door's permission predicate (NPCModule.cs 482-486) then admits any
        // caller.
        ("create-osnpc-door-unowned", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                    false, true, out reason));
                run.Flag("reason_null", reason is null);
                run.Flag("returned_nonzero", bot != UUID.Zero);
                run.Flag("record_owner_zero", world.Bots.GetBotOwner(bot) == UUID.Zero);
                run.Flag("npc_owner_zero", world.Npc.GetOwner(bot) == UUID.Zero);
                run.Flag("is_bot", world.Bots.IsBot(bot));
                Probe(() => world.Bots.RemoveBot(bot, UUID.Random()));
                run.Flag("stranger_may_remove",
                    world.Scene.GetScenePresence(bot) is null && !world.Bots.IsBot(bot));
            }
            finally
            {
                world.Close();
            }
        }),

        // The saved-outfit branch (494-505): an outfit the owner holds is the
        // appearance the create used, and the owner's current look is not. The
        // save runs through the pin's own `SaveOutfitToDatabase` (1594-1625),
        // which stores a copy of the owner's look under the derived key; the
        // owner's look is then retagged, so a create that cloned the owner
        // instead would record the other tag.
        ("create-outfit-used", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                ScenePresence ownerSp = SeatOwner(world.Scene, owner, "winter-look");
                string saveReason = "not run";
                Probe(() => world.Bots.SaveOutfitToDatabase(owner, "Winter", out saveReason));
                run.Flag("save_reason_null", saveReason is null);
                ownerSp.Appearance = new AvatarAppearance { Tag = "spring-look" };
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "winter", UUID.Zero, owner,
                    true, true, out reason));
                run.Flag("reason_null", reason is null);
                run.Set("appearance_tag", SeatAppearanceTag(world.Scene, bot));
                run.Flag("appearance_is_not_the_owner_current_look",
                    SeatAppearanceTag(world.Scene, bot) != "spring-look");
                // The name's case does not matter: 326 folds it, and the save
                // stored it under the folded key.
                UUID second = UUID.Zero;
                Probe(() => second = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "WINTER", UUID.Zero, owner,
                    true, true, out _));
                run.Flag("second_uses_the_same_outfit",
                    SeatAppearanceTag(world.Scene, second) == "winter-look");
                run.Flag("ids_differ", bot != second);
            }
            finally
            {
                world.Close();
            }
        }),

        // An empty or null outfit name never reaches the maps (492): the create
        // takes the owner's look. A name the owner does not hold answers nothing
        // either (497-504), so the same fall-through covers it.
        ("create-outfit-empty-and-missing", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                Probe(() => world.Bots.SaveOutfitToDatabase(owner, "Winter", out _));
                UUID nullName = UUID.Zero;
                UUID emptyName = UUID.Zero;
                UUID missingName = UUID.Zero;
                Probe(() =>
                {
                    nullName = world.Bots.CreateBot(
                        "Probe", "Bot", ScenarioPosition, null, UUID.Zero, owner,
                        true, true, out _);
                    emptyName = world.Bots.CreateBot(
                        "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                        true, true, out _);
                    missingName = world.Bots.CreateBot(
                        "Probe", "Bot", ScenarioPosition, "Summer", UUID.Zero, owner,
                        true, true, out _);
                });
                run.Set("null_name_tag", SeatAppearanceTag(world.Scene, nullName));
                run.Set("empty_name_tag", SeatAppearanceTag(world.Scene, emptyName));
                run.Set("missing_name_tag", SeatAppearanceTag(world.Scene, missingName));
                run.Flag("all_three_took_the_owner_look",
                    SeatAppearanceTag(world.Scene, nullName) == "owner-look"
                    && SeatAppearanceTag(world.Scene, emptyName) == "owner-look"
                    && SeatAppearanceTag(world.Scene, missingName) == "owner-look");
                run.Flag("ids_differ", nullName != emptyName && emptyName != missingName);
            }
            finally
            {
                world.Close();
            }
        }),

        // The outer key is the owner (496-504): a name saved under one owner is
        // not found for another, so the second owner's create falls through to
        // its own look, and the first owner asking for the name it saved does
        // get it.
        ("create-outfit-other-owner", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID first = UUID.Random();
                UUID second = UUID.Random();
                SeatOwner(world.Scene, first, "first-look");
                SeatOwner(world.Scene, second, "second-look");
                Probe(() => world.Bots.SaveOutfitToDatabase(first, "Winter", out _));
                UUID bot = UUID.Zero;
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "winter", UUID.Zero, second,
                    true, true, out _));
                run.Set("appearance_tag", SeatAppearanceTag(world.Scene, bot));
                run.Flag("second_owner_took_its_own_look",
                    SeatAppearanceTag(world.Scene, bot) == "second-look");
                UUID saved = UUID.Zero;
                Probe(() => saved = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "Winter", UUID.Zero, first,
                    true, true, out _));
                run.Flag("first_owner_took_the_saved_look",
                    SeatAppearanceTag(world.Scene, saved) == "first-look");
            }
            finally
            {
                world.Close();
            }
        }),

        // The owner is a child agent (510-511): the pin leaves the clone and
        // asks the avatar service (515-527). With a service registered the
        // create takes the stored appearance and the service is asked once, for
        // the owner.
        ("create-child-owner-service", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "child-look", root: false);
                var service = new StubAvatarService(world.Log);
                service.Answers[owner] =
                    new AvatarData(new AvatarAppearance { Tag = "service-look" });
                world.Scene.RegisterModuleInterface<IAvatarService>(service);
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                    true, true, out reason));
                run.Flag("reason_null", reason is null);
                run.Flag("returned_nonzero", bot != UUID.Zero);
                run.Num("service_asks", service.Asked.Count);
                run.Flag("service_asked_for_the_owner",
                    service.Asked.Count == 1 && service.Asked[0] == owner);
                run.Set("appearance_tag", SeatAppearanceTag(world.Scene, bot));
                run.Flag("is_bot", world.Bots.IsBot(bot));
            }
            finally
            {
                world.Close();
            }
        }),

        // No avatar service in the region (515-527 answering null): the pin
        // builds the empty appearance (525-526) and the create still completes.
        ("create-child-owner-no-service", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "child-look", root: false);
                UUID bot = UUID.Zero;
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                    true, true, out _));
                run.Flag("returned_nonzero", bot != UUID.Zero);
                run.Set("appearance_tag", SeatAppearanceTag(world.Scene, bot));
                run.Flag("is_bot", world.Bots.IsBot(bot));
            }
            finally
            {
                world.Close();
            }
        }),

        // The owner is not in the region at all: `FindSceneForRootAgent`
        // (298-314) falls back to the first scene it holds, so the create still
        // finds a region, finds no presence, finds no service and builds the
        // empty appearance. This is the case that tells 442's "Owner not found
        // in any region" from an owner the region simply does not hold.
        ("create-owner-absent", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                    true, true, out reason));
                run.Flag("reason_null", reason is null);
                run.Flag("returned_nonzero", bot != UUID.Zero);
                run.Flag("owner_never_seated", world.Scene.GetScenePresence(owner) is null);
                run.Set("appearance_tag", SeatAppearanceTag(world.Scene, bot));
                run.Flag("record_owner_is_the_absent_owner",
                    world.Bots.GetBotOwner(bot) == owner);
            }
            finally
            {
                world.Close();
            }
        }),

        // The manager holds no scene (298-314 answering null): 442's refusal,
        // and nothing is created. The region is removed after the world is
        // built, which is the state the lookup answers null in.
        ("create-no-scene", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                Probe(() => world.Bots.RemoveRegion(world.Scene));
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                    true, true, out reason));
                run.Flag("returned_zero", bot == UUID.Zero);
                run.Set("reason", reason ?? "<null>");
                run.Flag("is_bot", world.Bots.IsBot(bot));
                run.Num("records", BotDataCount(world.Bots));
            }
            finally
            {
                world.Close();
            }
        }),

        // No `INPCModule` in the region (438): `RegionLoaded` turned the manager
        // off (209-215) and left the module null, so the create refuses before
        // it looks for a scene and nothing is seated beside the owner.
        ("create-no-npc-module", run =>
        {
            var world = NewBotWorld(registerModule: false);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                    true, true, out reason));
                run.Flag("returned_zero", bot == UUID.Zero);
                run.Set("reason", reason ?? "<null>");
                run.Flag("is_bot", world.Bots.IsBot(bot));
                run.Num("presences_seated", world.Scene.Presences.Count);
                run.Num("records", BotDataCount(world.Bots));
            }
            finally
            {
                world.Close();
            }
        }),

        // The cap (NPCModule.cs 162-166, reached through 532-533): the NPC
        // module refuses, `CreateBotIn` answers zero with its one failure reason
        // (535-539), no seat is made and no record is kept.
        ("create-at-cap", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                world.Scene.RootNPCCount = 40;
                UUID bot = UUID.Zero;
                string reason = "not run";
                Probe(() => bot = world.Bots.CreateBot(
                    "Probe", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                    true, true, out reason));
                run.Flag("returned_zero", bot == UUID.Zero);
                run.Set("reason", reason ?? "<null>");
                run.Flag("is_bot", world.Bots.IsBot(bot));
                run.Num("records", BotDataCount(world.Bots));
                run.Num("circuits", world.Scene.AuthenticateHandler.Circuits);
            }
            finally
            {
                world.Close();
            }
        }),

        // Two creates are two bots: the ids differ, both seats are made, both
        // records are held, and the session's two reads answer each id.
        ("create-two-bots", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID first = UUID.Zero;
                UUID second = UUID.Zero;
                Probe(() =>
                {
                    first = world.Bots.CreateBot(
                        "First", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                        true, true, out _);
                    second = world.Bots.CreateBot(
                        "Second", "Bot", ScenarioPosition, "", UUID.Zero, owner,
                        true, true, out _);
                });
                run.Flag("ids_differ", first != second && first != UUID.Zero
                    && second != UUID.Zero);
                run.Flag("both_seated",
                    world.Scene.GetScenePresence(first) != null
                    && world.Scene.GetScenePresence(second) != null);
                run.Flag("both_bots", world.Bots.IsBot(first) && world.Bots.IsBot(second));
                run.Flag("both_owned_by_the_owner",
                    world.Bots.GetBotOwner(first) == owner
                    && world.Bots.GetBotOwner(second) == owner);
                run.Num("records", BotDataCount(world.Bots));
            }
            finally
            {
                world.Close();
            }
        }),

        // `RemoveBot` by the owner (558-574), in the pin's order: the move
        // stops (329-343, reaching `StopMoveToTarget`, NPCModule.cs 274-292),
        // the NPC is deleted (565-567), the record goes after it (569-570) and
        // the persistence manager is told (573). The bot's velocity is set
        // before the remove so the stop is observable rather than a no-op on a
        // resting bot.
        ("remove-owner", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                world.Scene.KillObservers.Add(new KillObserver());
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                botSp.Velocity = new Vector3(3, 0, 0);
                botSp.AbsolutePosition = new Vector3(100, 100, 25);
                Probe(() => world.Bots.RemoveBot(bot, owner));
                run.Flag("npc_gone", world.Scene.GetScenePresence(bot) is null);
                run.Flag("is_bot_after", world.Bots.IsBot(bot));
                run.Flag("owner_zero_after", world.Bots.GetBotOwner(bot) == UUID.Zero);
                run.Flag("record_absent", BotDataOf(world.Bots, bot) is null);
                run.Num("records", BotDataCount(world.Bots));
                run.Num("persistence_notified", world.Persistence.Removed.Count);
                run.Flag("persistence_notified_this_bot",
                    world.Persistence.Removed.Count == 1 && world.Persistence.Removed[0] == bot);
                run.Flag("velocity_zeroed", botSp.Velocity == Vector3.Zero);
                run.Num("reset_move_calls", botSp.ResetMoveCalls);
                run.Num("kill_calls", KillCalls(world.Scene));
                run.Flag("owner_still_seated", world.Scene.GetScenePresence(owner) != null);
            }
            finally
            {
                world.Close();
            }
        }),

        // A caller with no permission (276-282, NPCModule.cs 482-486): nothing
        // runs. The NPC is still there, the record is still there, the move was
        // not stopped and persistence was not told.
        ("remove-other-caller", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                UUID stranger = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                botSp.Velocity = new Vector3(3, 0, 0);
                Probe(() => world.Bots.RemoveBot(bot, stranger));
                run.Flag("npc_present", world.Scene.GetScenePresence(bot) != null);
                run.Flag("is_bot_after", world.Bots.IsBot(bot));
                run.Flag("owner_matches_after", world.Bots.GetBotOwner(bot) == owner);
                run.Flag("record_present", BotDataOf(world.Bots, bot) != null);
                run.Num("persistence_notified", world.Persistence.Removed.Count);
                run.Flag("velocity_untouched", botSp.Velocity != Vector3.Zero);
                run.Num("reset_move_calls", botSp.ResetMoveCalls);
                run.Num("kill_calls", KillCalls(world.Scene));
            }
            finally
            {
                world.Close();
            }
        }),

        // The caller id equal to the bot's own id (NPCModule.cs 458-459): a bot
        // may remove itself, and the record goes with it.
        ("remove-self", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                Probe(() => world.Bots.RemoveBot(bot, bot));
                run.Flag("npc_gone", world.Scene.GetScenePresence(bot) is null);
                run.Flag("is_bot_after", world.Bots.IsBot(bot));
                run.Num("persistence_notified", world.Persistence.Removed.Count);
            }
            finally
            {
                world.Close();
            }
        }),

        // A zero caller (NPCModule.cs 484): admitted, as it is for every NPC.
        ("remove-zero-caller", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                Probe(() => world.Bots.RemoveBot(bot, UUID.Zero));
                run.Flag("npc_gone", world.Scene.GetScenePresence(bot) is null);
                run.Flag("is_bot_after", world.Bots.IsBot(bot));
            }
            finally
            {
                world.Close();
            }
        }),

        // An id the session does not hold (267-282): nothing runs, and the
        // scene's own presences are untouched — the gate is the session's, not
        // the scene's.
        ("remove-unknown", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                int before = world.Scene.Presences.Count;
                Probe(() => world.Bots.RemoveBot(UUID.Random(), owner));
                run.Num("presences_added", world.Scene.Presences.Count - before);
                run.Num("persistence_notified", world.Persistence.Removed.Count);
                run.Flag("owner_still_seated", world.Scene.GetScenePresence(owner) != null);
            }
            finally
            {
                world.Close();
            }
        }),

        // An NPC the session does not hold but the NPC module does: the bot
        // session's gate reads `m_bots` (267-282), not the module's `m_avatars`,
        // so a plain NPC is not removable through this door.
        ("remove-npc-not-a-bot", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID npc = UUID.Zero;
                Probe(() => npc = world.Npc.CreateNPC(
                    "Plain", "Npc", ScenarioPosition, owner, true, world.Scene,
                    new AvatarAppearance()));
                run.Flag("npc_seated", world.Scene.GetScenePresence(npc) != null);
                Probe(() => world.Bots.RemoveBot(npc, owner));
                run.Flag("npc_survives", world.Scene.GetScenePresence(npc) != null);
                run.Flag("is_bot", world.Bots.IsBot(npc));
                run.Num("persistence_notified", world.Persistence.Removed.Count);
            }
            finally
            {
                world.Close();
            }
        }),

        // A bot whose NPC the module already closed. `DeleteNPC` removes from
        // `m_avatars` (NPCModule.cs 436-439) and leaves `m_bots`, so
        // `CheckPermissions`'s lookup at 456 misses and answers false at
        // 462-465; the `npcID == callerID` clause at 458 sits inside the found
        // branch, so even a zero caller is refused. `GetBotWithPermission`
        // (276-282) therefore answers null and `RemoveBot` returns at 561: the
        // record survives the remove aimed at it, and its owner still answers.
        ("remove-after-npc-door", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                run.Flag("npc_seated_before", world.Scene.GetScenePresence(bot) != null);
                bool deleted = false;
                Probe(() => deleted = world.Npc.DeleteNPC(bot, world.Scene));
                run.Flag("npc_door_deleted", deleted);
                run.Flag("npc_gone", world.Scene.GetScenePresence(bot) is null);
                run.Flag("record_survives_the_npc_door", world.Bots.IsBot(bot));
                Probe(() => world.Bots.RemoveBot(bot, owner));
                run.Flag("is_bot_after_owner_remove", world.Bots.IsBot(bot));
                run.Flag("owner_still_answers", world.Bots.GetBotOwner(bot) == owner);
                run.Num("records", BotDataCount(world.Bots));
                run.Num("persistence_notified", world.Persistence.Removed.Count);
                // The same remove with a zero caller, which the found branch's
                // own clause would admit (458) and the private overload's
                // `callerID.IsZero()` would admit (484): both sit behind the
                // lookup that missed, so the answer is the same refusal.
                Probe(() => world.Bots.RemoveBot(bot, UUID.Zero));
                run.Flag("is_bot_after_zero_caller_remove", world.Bots.IsBot(bot));
                run.Flag("owner_still_answers_after_zero", world.Bots.GetBotOwner(bot) == owner);
                run.Num("records_after_zero_caller_remove", BotDataCount(world.Bots));
                run.Num("persistence_notified_after_zero_caller_remove",
                    world.Persistence.Removed.Count);
            }
            finally
            {
                world.Close();
            }
        }),
    };

    /// <summary>The session fixture: the stack, the sources, the doubles and
    /// the senders, then one block per scenario.</summary>
    static string RenderSession(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/IBotManager.cs\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/INPCModule.cs\n");
        text.Append("source Source/OpenSim.Framework/ColliderData.cs\n");
        text.Append("source Source/OpenSim.Framework/ChatTypeEnum.cs\n");
        text.Append("doubles Scene ScenePresence NPCAvatar AuthenticateHandler AvatarAppearance IAttachmentsModule IAvatarFactoryModule KillObserver CallLog PhysicsActor CollisionEventUpdate SceneObjectPart SceneObjectGroup scriptEvents EventManager MainConsole ICommandConsole BotPersistenceManager IScriptModule IAvatarService AvatarData StubAvatarService StubConsole\n");
        text.Append("sender BotManager.CreateBot BotManager.RemoveBot BotManager.OutfitKey BotManager.IsBot BotManager.GetBotOwner BotManager.GetBotName BotManager.SaveOutfitToDatabase BotManager.RemoveRegion NPCModule.CreateNPC NPCModule.DeleteNPC\n");
        text.Append("module-section [NPC]\n");
        foreach ((string id, Action<CreateRun> run) in SessionScenarios())
        {
            var verdicts = new CreateRun();
            run(verdicts);
            text.Append("scenario ").Append(id).Append('\n');
            foreach (string line in verdicts.Lines)
                text.Append(line).Append('\n');
        }
        return text.ToString();
    }

    // --- Q634 (P5.46): navigation points and follow ---------------------------

    /// <summary>
    /// One tick of the pinned navigation loop: the timer's own handler
    /// (`NavPollTick`, BotManager.cs 749-837) driven by hand. `Initialise`
    /// (190-195) starts a real 500 ms `System.Timers.Timer`, so a navigation
    /// scenario stops it with `StopNavPoll` first and then calls this on the
    /// scenario's own thread: the recording sees exactly the ticks it counts,
    /// and no background fire races one.
    /// </summary>
    static void NavPoll(BotWorld world)
    {
        MethodInfo tick = typeof(BotManager).GetMethod(
            "NavPollTick", BindingFlags.Instance | BindingFlags.NonPublic);
        if (tick is null)
            throw new InvalidOperationException("the pin's NavPollTick moved or was renamed");
        tick.Invoke(world.Bots, new object[]
        {
            null, new System.Timers.ElapsedEventArgs(DateTime.UtcNow),
        });
    }

    /// <summary>
    /// Stops the navigation poll timer the pinned `Initialise` (190-195)
    /// started, so only the hand-driven `NavPoll` runs. The manager's `Close`
    /// (255-257) stops it again; a double stop is the timer's own no-op. A
    /// field that moved or changed type throws — the way `NavPoll` throws
    /// when `NavPollTick` moves — rather than leaving the real 500 ms timer
    /// racing the hand-driven polls, which would make every recorded count
    /// and stage order nondeterministic.
    /// </summary>
    static void StopNavPoll(BotWorld world)
    {
        if (PrivateField(world.Bots, "m_navPollTimer") is System.Timers.Timer timer)
        {
            timer.Stop();
            return;
        }
        throw new InvalidOperationException("the pin's m_navPollTimer field moved or was renamed");
    }

    /// <summary>A waypoint list from literals.</summary>
    static List<Vector3> Points(params (float X, float Y, float Z)[] entries)
    {
        var points = new List<Vector3>();
        foreach ((float x, float y, float z) in entries)
            points.Add(new Vector3(x, y, z));
        return points;
    }

    /// <summary>
    /// A travel-mode list. The pin reads modes positionally and answers `Walk`
    /// past the list's end (706-708); an empty list walks every node. A null
    /// list is not an input here: the pin's 706 would dereference it, and
    /// Ferroan's door carries the list in a typed struct that cannot be null.
    /// </summary>
    static List<TravelMode> Modes(params TravelMode[] entries) => new(entries);

    /// <summary>An options dictionary from key/value pairs.</summary>
    static Dictionary<int, object> Opts(params (int Key, object Value)[] entries)
    {
        var options = new Dictionary<int, object>();
        foreach ((int key, object value) in entries)
            options[key] = value;
        return options;
    }

    /// <summary>
    /// A `Vector3` as three invariant component lines — the Q628 move fixture's
    /// own shape (1056-1058), so a swapped pair of components cannot match.
    /// </summary>
    static void Vec3(CreateRun run, string key, Vector3 value)
    {
        run.Set(key + "_x", value.X.ToString(CultureInfo.InvariantCulture));
        run.Set(key + "_y", value.Y.ToString(CultureInfo.InvariantCulture));
        run.Set(key + "_z", value.Z.ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>A metre count or an impulse, invariant, as one line.</summary>
    static void Metres(CreateRun run, string key, float value)
        => run.Set(key, value.ToString(CultureInfo.InvariantCulture));

    /// <summary>
    /// The pinned record's navigation state under a prefix, so one scenario
    /// records it per stage. A `-1` count is the pin's null list (628-629).
    /// The wall-clock fields (`NavWaitUntil`, `NavElapsedMs`, `NavLastPoll`,
    /// P5.46a's) are never recorded as values: the fixture carries their
    /// behaviour as flags and relations, which is what a port can compare.
    /// </summary>
    static void NavState(CreateRun run, BotWorld world, UUID bot, string prefix)
    {
        object data = BotDataOf(world.Bots, bot);
        run.Flag(prefix + "record_present", data != null);
        if (data is null)
            return;
        var points = BotDataField(data, "NavPoints") as List<Vector3>;
        var modes = BotDataField(data, "NavModes") as List<TravelMode>;
        run.Flag(prefix + "points_null", points is null);
        run.Num(prefix + "points", points?.Count ?? -1);
        run.Num(prefix + "modes", modes?.Count ?? -1);
        run.Num(prefix + "index", (int)BotDataField(data, "NavIndex"));
        run.Flag(prefix + "in_flight", (bool)BotDataField(data, "NavInFlight"));
        run.Flag(prefix + "waiting", (bool)BotDataField(data, "NavWaiting"));
        run.Flag(prefix + "follow_indefinitely", (bool)BotDataField(data, "NavFollowIndefinitely"));
        run.Long(prefix + "teleport_after_ms", (long)BotDataField(data, "NavTeleportAfterMs"));
        Vec3(run, prefix + "current_target", (Vector3)BotDataField(data, "CurrentNavTarget"));
        run.Flag(prefix + "nav_no_fly", (bool)BotDataField(data, "NavNoFly"));
        run.Flag(prefix + "nav_running", (bool)BotDataField(data, "NavRunning"));
    }

    /// <summary>
    /// What the doubled module's move recorder saw, under a prefix: the call
    /// count, the stop count and the last call's four arguments, each read on
    /// its own so a swapped pair cannot match (NPCModule.cs 246-266 passes all
    /// three flags through; the Q628 fixture's shape, 1054-1061).
    /// </summary>
    static void MoveState(CreateRun run, ScenePresence botSp, string prefix)
    {
        run.Num(prefix + "move_calls", botSp.MoveToTargetCalls);
        run.Num(prefix + "reset_move_calls", botSp.ResetMoveCalls);
        Vec3(run, prefix + "move_pos", botSp.LastMoveTarget);
        run.Flag(prefix + "move_no_fly", botSp.LastMoveNoFly);
        run.Flag(prefix + "move_land_at_target", botSp.LastMoveLandAtTarget);
        run.Flag(prefix + "move_running", botSp.LastMoveRunning);
    }

    /// <summary>
    /// The pinned record's follow state under a prefix: the door's flags and
    /// the option read (1096-1101, 1116-1141) and the step's three mutated
    /// fields (1165-1207). The target id is drawn per run, so the recording
    /// carries a relation to it, never the value.
    /// </summary>
    static void FollowState(
        CreateRun run, BotWorld world, UUID bot, string prefix, UUID expectedTarget)
    {
        object data = BotDataOf(world.Bots, bot);
        run.Flag(prefix + "is_following", (bool)BotDataField(data, "IsFollowing"));
        run.Flag(prefix + "target_zero", BotDataUuid(data, "FollowTarget") == UUID.Zero);
        run.Flag(prefix + "target_matches", BotDataUuid(data, "FollowTarget") == expectedTarget);
        run.Flag(prefix + "lost", (bool)BotDataField(data, "FollowLost"));
        run.Flag(prefix + "at_avatar", (bool)BotDataField(data, "FollowAtAvatar"));
        run.Num(prefix + "jump_attempts", (int)BotDataField(data, "FollowJumpAttempts"));
        run.Flag(prefix + "allow_running", (bool)BotDataField(data, "FollowAllowRunning"));
        run.Flag(prefix + "allow_flying", (bool)BotDataField(data, "FollowAllowFlying"));
        run.Flag(prefix + "allow_jumping", (bool)BotDataField(data, "FollowAllowJumping"));
        run.Flag(prefix + "needs_sight", (bool)BotDataField(data, "FollowNeedsSight"));
        Vec3(run, prefix + "offset", (Vector3)BotDataField(data, "FollowOffset"));
        Metres(run, prefix + "start_distance", (float)BotDataField(data, "FollowStartDistance"));
        Metres(run, prefix + "stop_distance", (float)BotDataField(data, "FollowStopDistance"));
        Metres(run, prefix + "lost_distance", (float)BotDataField(data, "FollowLostDistance"));
    }

    /// <summary>The jump the doubled physics actor was given (1240-1241).</summary>
    static void JumpState(CreateRun run, ScenePresence botSp, string prefix)
    {
        var actor = botSp.PhysicsActor as StubPhysicsActor;
        run.Num(prefix + "jump_impulses", actor?.JumpImpulses ?? -1);
        if (actor is not null)
            Metres(run, prefix + "jump_impulse", actor.LastJumpImpulse);
    }

    /// <summary>
    /// A seated target at a position, the follow scenarios' avatar. The seat is
    /// the login-shaped one `SeatOwner` builds; the position is set after.
    /// </summary>
    static ScenePresence SeatTarget(BotWorld world, UUID targetId, Vector3 position)
    {
        ScenePresence target = SeatOwner(world.Scene, targetId, "target-look");
        target.AbsolutePosition = position;
        return target;
    }

    /// <summary>
    /// The Q634 scenarios. Each runs the pinned manager's real navigation and
    /// follow over the doubled region — `SetBotNavigationPoints` (620-647),
    /// `StartFollowingAvatar` (1082-1105), the 500 ms poll's two passes
    /// (749-837) hand-driven through `NavPoll`, and the module's move and stop
    /// doors (NPCModule.cs 246-292) under them — and records what they decided.
    /// The agent ids are drawn per run, so every recorded value is a literal
    /// the pin derives or a relation; the wall clock's fields are recorded as
    /// behaviour, never as values.
    /// </summary>
    static List<(string Id, Action<CreateRun> Run)> NavigationScenarios() => new()
    {
        // The set over a plain walk path: the stop ran (626), the two lists and
        // the options stored (628-630), the index at zero (631), the teleport
        // default restored (636), and the first node started at the door
        // (645-646) with Walk's flags (710-711) and `landAtTarget` true (732).
        // An empty mode list answers Walk for every node (706-708).
        ("nav-set-walk", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25), (150, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(bot, points, Modes(), null, owner));
                MoveState(run, botSp, "start_");
                NavState(run, world, bot, "start_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The empty list (645): nothing starts, but the stop still ran (626)
        // and the options still reset (636-637) — the record holds an empty
        // path at index zero, out of flight, at the default teleport-after.
        ("nav-set-empty", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                Probe(() => world.Bots.SetBotNavigationPoints(bot, new List<Vector3>(), Modes(), null, owner));
                MoveState(run, botSp, "empty_");
                NavState(run, world, bot, "empty_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The mode list is parallel and shorter than the points (628-629): node
        // 0 walks, node 1 runs (710-711), node 2 falls back to Walk (706-708).
        // Arrival advances one node per poll (778-780, 788-791), and the
        // exhausted list ends the path without another move (675-697; 695's
        // completion is P5.47b's event, and the bot has no registered script,
        // 369-371).
        ("nav-modes", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25), (150, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(TravelMode.Walk, TravelMode.Run), null, owner));
                MoveState(run, botSp, "walk_");
                botSp.AbsolutePosition = points[0];
                NavPoll(world);
                MoveState(run, botSp, "run_");
                botSp.AbsolutePosition = points[1];
                NavPoll(world);
                MoveState(run, botSp, "fallback_");
                botSp.AbsolutePosition = points[2];
                NavPoll(world);
                MoveState(run, botSp, "done_");
                NavState(run, world, bot, "done_");
            }
            finally
            {
                world.Close();
            }
        }),

        // A Teleport node (713-720): `TeleportBot` (650-659) puts the bot at
        // the point at once — stop, velocity zero, pose written — the index
        // moves on (716) and the next node starts in the same call (719's
        // recursion). The scenario's velocity is set before the set so the
        // zeroing is observable rather than a zero that proves nothing.
        ("nav-teleport", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                botSp.Velocity = new Vector3(3, 0, 0);
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(TravelMode.Teleport, TravelMode.Walk), null, owner));
                run.Flag("velocity_zeroed", botSp.Velocity == Vector3.Zero);
                run.Flag("pose_is_the_teleport_point", botSp.AbsolutePosition == points[0]);
                MoveState(run, botSp, "tele_");
                NavState(run, world, bot, "tele_");
            }
            finally
            {
                world.Close();
            }
        }),

        // Two teleports and a walk (713-720's recursion): one call puts the bot
        // at the second point and starts the third, the index past both.
        ("nav-teleport-chain", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points =
                    Points((130, 128, 25), (140, 128, 25), (150, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(TravelMode.Teleport, TravelMode.Teleport, TravelMode.Walk),
                    null, owner));
                run.Flag("pose_is_the_second_point", botSp.AbsolutePosition == points[1]);
                MoveState(run, botSp, "chain_");
                NavState(run, world, bot, "chain_");
            }
            finally
            {
                world.Close();
            }
        }),

        // A Wait node (721-729): the move in flight stops (726), the record
        // holds for the point's X seconds — `(long)(Math.Max(0f, X) * 1000f)`
        // (727) — and the index moves on with no move call. The poll leaves a
        // running hold alone (763-765); the wait's deadline is the wall clock's
        // and is recorded as the relation below, never as a value.
        ("nav-set-wait", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((30, 0, 0), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(TravelMode.Wait, TravelMode.Walk), null, owner));
                MoveState(run, botSp, "hold_");
                NavState(run, world, bot, "hold_");
                run.Flag("hold_wait_in_future", Environment.TickCount64
                    < (long)BotDataField(BotDataOf(world.Bots, bot), "NavWaitUntil"));
                NavPoll(world);
                MoveState(run, botSp, "poll_");
                NavState(run, world, bot, "poll_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The zero hold (727: `Math.Max(0f, 0f)`): the wait is already due at
        // the next poll, which ends it (765-767) and starts the node after it.
        ("nav-wait-zero", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((0, 0, 0), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(TravelMode.Wait, TravelMode.Walk), null, owner));
                NavState(run, world, bot, "hold_");
                NavPoll(world);
                MoveState(run, botSp, "next_");
                NavState(run, world, bot, "next_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The negative hold (727's `Math.Max(0f, X)`): a point below zero holds
        // for zero, as the zero point does — the clamp keeps the deadline from
        // running into the past.
        ("nav-wait-negative", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((-5, 0, 0), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(TravelMode.Wait, TravelMode.Walk), null, owner));
                NavPoll(world);
                MoveState(run, botSp, "next_");
                NavState(run, world, bot, "next_");
            }
            finally
            {
                world.Close();
            }
        }),

        // An extreme hold (727's cast): X of 1e18 seconds pushes the product
        // past the range of long, and the conversion is what C#'s out-of-range
        // float-to-long answers. The deadline is the door's TickCount64 plus
        // that count (664, unchecked), so the hold is not in the future and
        // the next poll ends it (765-767) as the zero hold does. The two flag
        // relations record the deadline's side of the door's own tick; the
        // value itself stays a relation, never a number. Ferroan's port
        // reproduces the conversion's answer and sums with wrapping_add
        // (frame.rs's Wait arm); docs/found/Q634.md records this observation
        // with the platform and date.
        ("nav-wait-extreme", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((1e18f, 0, 0), (140, 128, 25));
                long before = Environment.TickCount64;
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(TravelMode.Wait, TravelMode.Walk), null, owner));
                long deadline = (long)BotDataField(BotDataOf(world.Bots, bot), "NavWaitUntil");
                MoveState(run, botSp, "hold_");
                NavState(run, world, bot, "hold_");
                run.Flag("hold_wait_in_future", Environment.TickCount64 < deadline);
                // The deadline sits more than a second below the door's own
                // reading: the conversion's far-past answer, not a saturated
                // maximum, which a zero clock would read as a future hold.
                run.Flag("hold_deadline_past", deadline < before - 1000);
                NavPoll(world);
                MoveState(run, botSp, "poll_");
                NavState(run, world, bot, "poll_");
            }
            finally
            {
                world.Close();
            }
        }),

        // A NaN hold (727's `Math.Max(0f, X)` and the `(long)` cast of a NaN
        // product): the two relations record, as a pair, which way the pin's
        // NaN went — a deadline at the door's own tick (a zero millisecond
        // count) or one far in the past (the conversion's far-past answer).
        // Either way the hold is not in the future and the next poll ends it
        // (765-767); docs/found/Q634.md records the observed answer beside
        // Ferroan's guard, which maps a NaN X to zero seconds.
        ("nav-wait-nan", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((float.NaN, 0, 0), (140, 128, 25));
                long before = Environment.TickCount64;
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(TravelMode.Wait, TravelMode.Walk), null, owner));
                long deadline = (long)BotDataField(BotDataOf(world.Bots, bot), "NavWaitUntil");
                long after = Environment.TickCount64;
                NavState(run, world, bot, "hold_");
                run.Flag("hold_wait_in_future", Environment.TickCount64 < deadline);
                run.Flag("hold_deadline_at_the_door", deadline >= before && deadline <= after);
                run.Flag("hold_deadline_past", deadline < before - 1000);
                NavPoll(world);
                MoveState(run, botSp, "next_");
                NavState(run, world, bot, "next_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The options dictionary (633-643): key 0 is the follow-indefinitely
        // flag and only an `int` 1 sets it (639-640); key 1 is the
        // teleport-after seconds and only an `int` or `float` reads, through
        // `Convert.ToSingle(...) * 1000f` (641-642). Every set restarts the
        // record — 626's stop clears the flag and 636 restores the default —
        // so seven sets on one bot record seven parses: the admitted pair, an
        // int 2 and int 10, a float 1 against a string (both type tests fail,
        // 639 and 641), an out-of-range float, a negative out-of-range float
        // and a NaN float at the cast (642), and the null dictionary (637's
        // guard).
        ("nav-options", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(), Opts((0, 1), (1, 5.5f)), owner));
                NavState(run, world, bot, "int_flag_float_seconds_");
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(), Opts((0, 2), (1, 10)), owner));
                NavState(run, world, bot, "two_and_int_seconds_");
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(), Opts((0, 1.0f), (1, "text")), owner));
                NavState(run, world, bot, "float_flag_string_seconds_");
                // The cast's edges (642's `(long)`): the three floats pass
                // the type test, and the conversion's answer lands in the
                // stored field — recorded whole, because the past-int32
                // answers are the point (docs/found/Q634.md holds the
                // observation's platform and date).
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(), Opts((1, 1e18f)), owner));
                NavState(run, world, bot, "extreme_seconds_");
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(), Opts((1, -1e18f)), owner));
                NavState(run, world, bot, "negative_seconds_");
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(), Opts((1, float.NaN)), owner));
                NavState(run, world, bot, "nan_seconds_");
                Probe(() => world.Bots.SetBotNavigationPoints(bot, points, Modes(), null, owner));
                NavState(run, world, bot, "null_options_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The follow-indefinitely loop (685-694): at the list's end with the
        // flag set, the index goes back to zero and the first point holds to
        // the next poll (690-692) — the loop does not start inside this tick.
        // The next poll's expired hold starts node 0 (765-767).
        ("nav-follow-indefinitely", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(), Opts((0, 1)), owner));
                MoveState(run, botSp, "first_");
                botSp.AbsolutePosition = points[0];
                NavPoll(world);
                MoveState(run, botSp, "second_");
                botSp.AbsolutePosition = points[1];
                NavPoll(world);
                // The poll that found the list ended: the loop reset the index
                // and held, and no move ran in that tick.
                MoveState(run, botSp, "loop_");
                NavState(run, world, bot, "loop_");
                NavPoll(world);
                MoveState(run, botSp, "relaunched_");
                NavState(run, world, bot, "relaunched_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The arrival test (778-780): horizontal distance squared against the
        // tolerance squared, inclusive. Three bots at the three relations to
        // node 0 — exactly 1.5 m across, 1.51 m across, and 50 m up with no
        // horizontal span — and one poll each: the first and the third advance,
        // the second holds.
        ("nav-arrive-advance", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25));
                UUID onTheBound = CreateOne(world, owner);
                UUID pastTheBound = CreateOne(world, owner);
                UUID above = CreateOne(world, owner);
                Probe(() => world.Bots.SetBotNavigationPoints(onTheBound, points, Modes(), null, owner));
                Probe(() => world.Bots.SetBotNavigationPoints(pastTheBound, points, Modes(), null, owner));
                Probe(() => world.Bots.SetBotNavigationPoints(above, points, Modes(), null, owner));
                ScenePresence onSp = world.Scene.GetScenePresence(onTheBound);
                ScenePresence pastSp = world.Scene.GetScenePresence(pastTheBound);
                ScenePresence aboveSp = world.Scene.GetScenePresence(above);
                // The sets leave the bots at the create position, 2 m west of
                // node 0; place them and poll once.
                onSp.AbsolutePosition = new Vector3(131.5f, 128, 25);
                pastSp.AbsolutePosition = new Vector3(131.51f, 128, 25);
                aboveSp.AbsolutePosition = new Vector3(130, 128, 75);
                NavPoll(world);
                MoveState(run, onSp, "on_the_bound_");
                NavState(run, world, onTheBound, "on_the_bound_");
                MoveState(run, pastSp, "past_the_bound_");
                NavState(run, world, pastTheBound, "past_the_bound_");
                MoveState(run, aboveSp, "above_");
                NavState(run, world, above, "above_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The last node's arrival (788-791 into 675-697): the path ends, the
        // record leaves flight and no further move runs. A second poll finds
        // the bot out of both passes (756, 813) and does nothing at all.
        ("nav-arrive-last", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((130, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(bot, points, Modes(), null, owner));
                botSp.AbsolutePosition = points[0];
                NavPoll(world);
                MoveState(run, botSp, "arrived_");
                NavState(run, world, bot, "arrived_");
                NavPoll(world);
                MoveState(run, botSp, "again_");
                NavState(run, world, bot, "again_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The poll's missing seat (775-776): a bot whose presence is gone while
        // the record still holds — the state Q628's delete door leaves — drops
        // out of flight without a move. The delete closes the presence and
        // leaves `m_bots` (NPCModule.cs 417-449), so the record's in-flight
        // flag is all the poll reads.
        ("nav-missing-seat", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(bot, points, Modes(), null, owner));
                MoveState(run, botSp, "before_");
                Probe(() => world.Npc.DeleteNPC(bot, world.Scene));
                NavPoll(world);
                NavState(run, world, bot, "after_");
                run.Num("after_move_calls", botSp.MoveToTargetCalls);
            }
            finally
            {
                world.Close();
            }
        }),

        // The permission gate (623-624): a caller the pin's predicate refuses
        // (276-282) answers null and nothing runs — no stop, no lists, no
        // move. The owner's own set then runs the whole path.
        ("nav-permission", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                UUID stranger = UUID.Random();
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(bot, points, Modes(), null, stranger));
                MoveState(run, botSp, "refused_");
                NavState(run, world, bot, "refused_");
                Probe(() => world.Bots.SetBotNavigationPoints(bot, points, Modes(), null, owner));
                MoveState(run, botSp, "admitted_");
                NavState(run, world, bot, "admitted_");
            }
            finally
            {
                world.Close();
            }
        }),

        // Both doors stop everything that ran before (626, 1094): a set on a
        // following bot clears the follow state and the move in flight, and a
        // follow start on a navigating bot clears the waypoint state. The two
        // bots below record each direction.
        ("nav-stops-prior", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID targetId = UUID.Random();
                SeatTarget(world, targetId, new Vector3(140, 128, 25));
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25));

                // Follow first, then the set.
                UUID follower = CreateOne(world, owner);
                ScenePresence followerSp = world.Scene.GetScenePresence(follower);
                Probe(() => world.Bots.StartFollowingAvatar(follower, targetId, null, owner));
                FollowState(run, world, follower, "follow_then_set_", targetId);
                MoveState(run, followerSp, "follow_then_set_");
                Probe(() => world.Bots.SetBotNavigationPoints(follower, points, Modes(), null, owner));
                MoveState(run, followerSp, "set_over_follow_");
                FollowState(run, world, follower, "set_over_follow_", targetId);
                NavState(run, world, follower, "set_over_follow_");

                // The path first, then the follow start. Two stages, two
                // prefixes: the set's own record and the follow's.
                UUID walker = CreateOne(world, owner);
                ScenePresence walkerSp = world.Scene.GetScenePresence(walker);
                Probe(() => world.Bots.SetBotNavigationPoints(walker, points, Modes(), null, owner));
                NavState(run, world, walker, "set_only_");
                MoveState(run, walkerSp, "set_only_");
                Probe(() => world.Bots.StartFollowingAvatar(walker, targetId, null, owner));
                NavState(run, world, walker, "follow_over_");
                MoveState(run, walkerSp, "follow_over_");
                FollowState(run, world, walker, "follow_over_", targetId);
            }
            finally
            {
                world.Close();
            }
        }),

        // `StartFollowingAvatar` (1082-1105) admitted: the result is the pin's
        // enum's zero, the stop ran (1094), the follow state and the default
        // option read stand (1096-1101, 1118-1123), and the first step (1103)
        // already sent the bot toward the avatar — 12 m away, past the 2 m stop
        // distance (1179-1180) — with the target's own flags (1209: not flying;
        // 1238: not running). The flat step also drops the attempts counter
        // once (1232-1235's else).
        ("follow-start", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                UUID targetId = UUID.Random();
                SeatTarget(world, targetId, new Vector3(140, 128, 25));
                BotMovementResult result = BotMovementResult.Error;
                Probe(() => result = world.Bots.StartFollowingAvatar(bot, targetId, null, owner));
                run.Num("result", (int)result);
                FollowState(run, world, bot, "start_", targetId);
                MoveState(run, botSp, "start_");
                NavState(run, world, bot, "start_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The gate's answers (1085-1092): an id the session does not hold is
        // `BotNotFound`, a target the region does not seat is `UserNotFound`,
        // and a refused caller is `BotNotFound` too (623-624's null) — with the
        // record untouched in all three.
        ("follow-gate", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                UUID targetId = UUID.Random();
                SeatTarget(world, targetId, new Vector3(140, 128, 25));
                UUID stranger = UUID.Random();
                BotMovementResult result = BotMovementResult.Error;
                Probe(() => result = world.Bots.StartFollowingAvatar(UUID.Random(), targetId, null, owner));
                run.Num("unknown_bot", (int)result);
                Probe(() => result = world.Bots.StartFollowingAvatar(bot, UUID.Random(), null, owner));
                run.Num("unknown_target", (int)result);
                Probe(() => result = world.Bots.StartFollowingAvatar(bot, targetId, null, stranger));
                run.Num("stranger", (int)result);
                FollowState(run, world, bot, "untouched_", targetId);
                MoveState(run, botSp, "untouched_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The stop/start hysteresis (1179-1192): the bot stops beside the
        // avatar strictly inside the stop distance, and once stopped it keeps
        // following strictly outside the start distance. Four polls walk the
        // bot through the band: exactly at 2 m (not inside the strict test),
        // at 1.5 m (inside: the stop branch), at 2.5 m (still inside the start
        // distance) and at 3.5 m (outside both: following again).
        ("follow-stop-hysteresis", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                UUID targetId = UUID.Random();
                SeatTarget(world, targetId, new Vector3(140, 128, 25));
                Probe(() => world.Bots.StartFollowingAvatar(bot, targetId, null, owner));
                MoveState(run, botSp, "start_");
                botSp.AbsolutePosition = new Vector3(138, 128, 25);
                NavPoll(world);
                MoveState(run, botSp, "at_stop_");
                FollowState(run, world, bot, "at_stop_", targetId);
                botSp.AbsolutePosition = new Vector3(138.5f, 128, 25);
                NavPoll(world);
                MoveState(run, botSp, "inside_stop_");
                FollowState(run, world, bot, "inside_stop_", targetId);
                botSp.AbsolutePosition = new Vector3(137.5f, 128, 25);
                NavPoll(world);
                MoveState(run, botSp, "in_band_");
                FollowState(run, world, bot, "in_band_", targetId);
                botSp.AbsolutePosition = new Vector3(136.5f, 128, 25);
                NavPoll(world);
                MoveState(run, botSp, "outside_");
                FollowState(run, world, bot, "outside_", targetId);
            }
            finally
            {
                world.Close();
            }
        }),

        // The offset and its clamp (1174-1176): the offset is added to the
        // avatar's position and X and Y clamp into the region while Z passes
        // through. Three bots: an offset past the east edge, one past the west
        // edge, and a lift of 0.2 m — too flat to reach the climb logic
        // (1212), so the Z the move carries is the offset's, not the bot's own
        // height plus a step (1222).
        ("follow-offset-clamp", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID east = CreateOne(world, owner);
                UUID west = CreateOne(world, owner);
                UUID lift = CreateOne(world, owner);
                // Three targets, three positions; the ids are drawn, so the
                // recording carries relations to them, never the values.
                UUID eastTarget = UUID.Random();
                UUID westTarget = UUID.Random();
                UUID liftTarget = UUID.Random();
                SeatTarget(world, eastTarget, new Vector3(250, 128, 25));
                SeatTarget(world, westTarget, new Vector3(5, 128, 25));
                SeatTarget(world, liftTarget, new Vector3(140, 128, 25));
                Probe(() => world.Bots.StartFollowingAvatar(
                    east, eastTarget, Opts((4, new Vector3(10, 0, 0))), owner));
                MoveState(run, world.Scene.GetScenePresence(east), "east_");
                FollowState(run, world, east, "east_", eastTarget);
                Probe(() => world.Bots.StartFollowingAvatar(
                    west, westTarget, Opts((4, new Vector3(-10, 0, 0))), owner));
                MoveState(run, world.Scene.GetScenePresence(west), "west_");
                Probe(() => world.Bots.StartFollowingAvatar(
                    lift, liftTarget, Opts((4, new Vector3(5, 0, 0.2f))), owner));
                MoveState(run, world.Scene.GetScenePresence(lift), "lift_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The lost avatar (1162-1171): a target gone from the region, or a
        // child agent standing in another, raises the lost flag once and sends
        // no move; the avatar found again re-arms the step (1193's clear sits
        // in the followed path). Three stages on one bot: gone, re-seated,
        // child.
        ("follow-lost", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                UUID targetId = UUID.Random();
                SeatTarget(world, targetId, new Vector3(140, 128, 25));
                Probe(() => world.Bots.StartFollowingAvatar(bot, targetId, null, owner));
                MoveState(run, botSp, "start_");
                // Gone: the presence leaves the seated map while the record
                // keeps the target id.
                world.Scene.Presences.Remove(targetId);
                NavPoll(world);
                FollowState(run, world, bot, "gone_", targetId);
                MoveState(run, botSp, "gone_");
                // Re-seated: the step runs again and the lost flag clears.
                SeatTarget(world, targetId, new Vector3(140, 128, 25));
                NavPoll(world);
                FollowState(run, world, bot, "back_", targetId);
                MoveState(run, botSp, "back_");
                // A child agent: the pin's test (1163) reads it as lost.
                world.Scene.GetScenePresence(targetId).IsChildAgent = true;
                NavPoll(world);
                FollowState(run, world, bot, "child_", targetId);
                MoveState(run, botSp, "child_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The lost distance (1196, 1202): farther than the option's lost
        // distance raises the flag once, and — unlike the blocked sight — the
        // bot keeps following (1204 answers only for `outOfSight`). The second
        // bot's default 1000 m leaves the same 12 m well inside.
        ("follow-lost-distance", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID nearBot = CreateOne(world, owner);
                ScenePresence nearSp = world.Scene.GetScenePresence(nearBot);
                UUID targetId = UUID.Random();
                SeatTarget(world, targetId, new Vector3(140, 128, 25));
                Probe(() => world.Bots.StartFollowingAvatar(nearBot, targetId, Opts((8, 5f)), owner));
                FollowState(run, world, nearBot, "five_metres_", targetId);
                MoveState(run, nearSp, "five_metres_");
                NavPoll(world);
                FollowState(run, world, nearBot, "poll_", targetId);
                MoveState(run, nearSp, "poll_");
                UUID defaultBot = CreateOne(world, owner);
                Probe(() => world.Bots.StartFollowingAvatar(defaultBot, targetId, null, owner));
                FollowState(run, world, defaultBot, "default_", targetId);
            }
            finally
            {
                world.Close();
            }
        }),

        // Line of sight (1195, 1247-1261): with the option set, an object the
        // line crosses and taller than the minimum answers lost and no move at
        // all (1204's return); the same geometry with a zero-height object is
        // not in the way (1257's strict `Scale.Z > minHeight` against the 0 m
        // minimum 1195 passes); and clearing the crossing re-arms the step.
        // The doubled group answers the preset intersection whatever the ray
        // (BotStubs.cs), so the scenario sets the hit, the distance and the
        // scale the pin's test reads.
        ("follow-sight", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID targetId = UUID.Random();
                SeatTarget(world, targetId, new Vector3(140, 128, 25));
                var blocked = new SceneObjectGroup
                {
                    Intersection = new EntityIntersection
                    {
                        HitTF = true,
                        distance = 5,
                        obj = new SceneObjectPart { Scale = new Vector3(1, 1, 3) },
                    },
                };
                world.Scene.ObjectGroups.Add(blocked);
                UUID sightBot = CreateOne(world, owner);
                ScenePresence sightSp = world.Scene.GetScenePresence(sightBot);
                Probe(() => world.Bots.StartFollowingAvatar(
                    sightBot, targetId, Opts((5, 1)), owner));
                FollowState(run, world, sightBot, "blocked_", targetId);
                MoveState(run, sightSp, "blocked_");
                NavPoll(world);
                MoveState(run, sightSp, "blocked_poll_");
                FollowState(run, world, sightBot, "blocked_poll_", targetId);
                // Cleared: the empty intersection the doubled group answers
                // when the scenario set none.
                blocked.Intersection = null;
                NavPoll(world);
                FollowState(run, world, sightBot, "clear_", targetId);
                MoveState(run, sightSp, "clear_");
                // The too-short object still stands on the line.
                world.Scene.ObjectGroups.Add(new SceneObjectGroup
                {
                    Intersection = new EntityIntersection
                    {
                        HitTF = true,
                        distance = 5,
                        obj = new SceneObjectPart { Scale = Vector3.Zero },
                    },
                });
                UUID shortBot = CreateOne(world, owner);
                ScenePresence shortSp = world.Scene.GetScenePresence(shortBot);
                Probe(() => world.Bots.StartFollowingAvatar(
                    shortBot, targetId, Opts((5, 1)), owner));
                FollowState(run, world, shortBot, "too_short_", targetId);
                MoveState(run, shortSp, "too_short_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The jump branch (1219-1230): with jumping allowed and something
        // taller than the bot in the way, the attempts counter climbs (1226-
        // 1227), the jump gate (1229) reads the horizontal span and the rise,
        // and the impulse (1240-1241) reaches the physics actor only while the
        // bot is colliding. The move still goes to the avatar's own position —
        // lowering it to the bot's height plus a step is the unblocked
        // branch's (1221-1222).
        ("follow-jump", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                botSp.Appearance.AvatarHeight = 1.9f;
                botSp.IsColliding = true;
                botSp.PhysicsActor = new StubPhysicsActor();
                UUID targetId = UUID.Random();
                SeatTarget(world, targetId, new Vector3(129, 128, 27.5f));
                world.Scene.ObjectGroups.Add(new SceneObjectGroup
                {
                    Intersection = new EntityIntersection
                    {
                        HitTF = true,
                        distance = 1,
                        obj = new SceneObjectPart { Scale = new Vector3(1, 1, 3) },
                    },
                });
                Probe(() => world.Bots.StartFollowingAvatar(bot, targetId, null, owner));
                FollowState(run, world, bot, "rising_", targetId);
                MoveState(run, botSp, "rising_");
                JumpState(run, botSp, "rising_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The unblocked branch (1219-1223): with nothing taller in the way the
        // bot does not jump — the counter drops (1221) and the target point
        // comes down to the bot's own height plus a step (1222), which is what
        // "at its own height" means in the method's note (1152-1154).
        ("follow-jump-unblocked", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                botSp.Appearance.AvatarHeight = 1.9f;
                botSp.IsColliding = true;
                botSp.PhysicsActor = new StubPhysicsActor();
                UUID targetId = UUID.Random();
                SeatTarget(world, targetId, new Vector3(129, 128, 27.5f));
                Probe(() => world.Bots.StartFollowingAvatar(bot, targetId, null, owner));
                FollowState(run, world, bot, "flat_", targetId);
                MoveState(run, botSp, "flat_");
                JumpState(run, botSp, "flat_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The jump gate's three refusals (1229, 1240): a rise of 1.4 m is not
        // over 1.5, a horizontal span of 2.5 m is not under 2, and a bot that
        // is not colliding gets no impulse however the gate answers. The
        // counter still climbs on all three (1226-1227).
        ("follow-jump-gate", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                world.Scene.ObjectGroups.Add(new SceneObjectGroup
                {
                    Intersection = new EntityIntersection
                    {
                        HitTF = true,
                        distance = 1,
                        obj = new SceneObjectPart { Scale = new Vector3(1, 1, 3) },
                    },
                });
                UUID lowRise = CreateOne(world, owner);
                UUID wideSpan = CreateOne(world, owner);
                UUID notColliding = CreateOne(world, owner);
                ScenePresence lowSp = world.Scene.GetScenePresence(lowRise);
                ScenePresence wideSp = world.Scene.GetScenePresence(wideSpan);
                ScenePresence stillSp = world.Scene.GetScenePresence(notColliding);
                lowSp.Appearance.AvatarHeight = 1.9f;
                wideSp.Appearance.AvatarHeight = 1.9f;
                stillSp.Appearance.AvatarHeight = 1.9f;
                stillSp.IsColliding = false;
                lowSp.PhysicsActor = new StubPhysicsActor();
                wideSp.PhysicsActor = new StubPhysicsActor();
                stillSp.PhysicsActor = new StubPhysicsActor();
                UUID lowTarget = UUID.Random();
                UUID wideTarget = UUID.Random();
                UUID stillTarget = UUID.Random();
                // 1.8 m across so the 2.28 m distance stays outside the stop
                // branch (1180) and the gate below is the only refusal.
                SeatTarget(world, lowTarget, new Vector3(129.8f, 128, 26.4f));
                SeatTarget(world, wideTarget, new Vector3(130.5f, 128, 27.5f));
                SeatTarget(world, stillTarget, new Vector3(129, 128, 27.5f));
                Probe(() => world.Bots.StartFollowingAvatar(lowRise, lowTarget, null, owner));
                Probe(() => world.Bots.StartFollowingAvatar(wideSpan, wideTarget, null, owner));
                Probe(() => world.Bots.StartFollowingAvatar(notColliding, stillTarget, null, owner));
                FollowState(run, world, lowRise, "low_rise_", lowTarget);
                JumpState(run, lowSp, "low_rise_");
                FollowState(run, world, wideSpan, "wide_span_", wideTarget);
                JumpState(run, wideSp, "wide_span_");
                FollowState(run, world, notColliding, "not_colliding_", stillTarget);
                JumpState(run, stillSp, "not_colliding_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The counter's climb to the cap (1212-1217): an obstructed bot a
        // little above the avatar climbs one attempt per step (1226-1227 — the
        // gate below 1.5 m answers no jump, so the impulses stay at zero)
        // until the attempts pass 5, and the step past the cap flies instead
        // (1214-1217): the move goes out not-no-fly and the counter stands at
        // 6. The target sits 1.8 m across so the 2.16 m distance stays outside
        // the stop branch (1180).
        ("follow-attempts-cap", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                botSp.Appearance.AvatarHeight = 1.9f;
                botSp.IsColliding = true;
                botSp.PhysicsActor = new StubPhysicsActor();
                UUID targetId = UUID.Random();
                SeatTarget(world, targetId, new Vector3(129.8f, 128, 26.2f));
                world.Scene.ObjectGroups.Add(new SceneObjectGroup
                {
                    Intersection = new EntityIntersection
                    {
                        HitTF = true,
                        distance = 1,
                        obj = new SceneObjectPart { Scale = new Vector3(1, 1, 3) },
                    },
                });
                Probe(() => world.Bots.StartFollowingAvatar(bot, targetId, null, owner));
                for (int poll = 0; poll < 5; poll++)
                    NavPoll(world);
                FollowState(run, world, bot, "after_five_polls_", targetId);
                JumpState(run, botSp, "after_five_polls_");
                // The sixth poll: the cap is past, and the step flies.
                NavPoll(world);
                MoveState(run, botSp, "cap_");
                FollowState(run, world, bot, "cap_", targetId);
                JumpState(run, botSp, "cap_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The fly sources (1209, 1232-1236): the avatar flying sends the bot
        // out not-no-fly and leaves the counter alone (both dz branches sit
        // behind `!fly`); a descent steeper than 3 m does the same when flying
        // is allowed (1234), after the counter drops (1235); and the option's
        // refusal keeps a flying avatar's follower on the ground, counter and
        // all (1235's else runs, 1209's guard refuses).
        ("follow-fly", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID avatarFlyer = CreateOne(world, owner);
                UUID diver = CreateOne(world, owner);
                UUID grounded = CreateOne(world, owner);
                UUID avatarTarget = UUID.Random();
                UUID diveTarget = UUID.Random();
                UUID groundTarget = UUID.Random();
                ScenePresence avatarSp = world.Scene.GetScenePresence(avatarFlyer);
                ScenePresence avatarTargetSp = SeatTarget(
                    world, avatarTarget, new Vector3(140, 128, 25));
                avatarTargetSp.Flying = true;
                SeatTarget(world, diveTarget, new Vector3(140, 128, 25));
                ScenePresence groundTargetSp = SeatTarget(
                    world, groundTarget, new Vector3(140, 128, 25));
                groundTargetSp.Flying = true;
                Probe(() => world.Bots.StartFollowingAvatar(avatarFlyer, avatarTarget, null, owner));
                MoveState(run, avatarSp, "avatar_flying_");
                FollowState(run, world, avatarFlyer, "avatar_flying_", avatarTarget);
                // The diver starts 5 m above its target.
                ScenePresence diverSp = world.Scene.GetScenePresence(diver);
                diverSp.AbsolutePosition = new Vector3(128, 128, 30);
                Probe(() => world.Bots.StartFollowingAvatar(diver, diveTarget, null, owner));
                MoveState(run, diverSp, "diving_");
                FollowState(run, world, diver, "diving_", diveTarget);
                Probe(() => world.Bots.StartFollowingAvatar(grounded, groundTarget, Opts((2, 0)), owner));
                MoveState(run, world.Scene.GetScenePresence(grounded), "grounded_");
                FollowState(run, world, grounded, "grounded_", groundTarget);
            }
            finally
            {
                world.Close();
            }
        }),

        // The steep rise (1214-1217): more than 3 m above the bot, the step
        // does not climb one jump at a time — the counter jumps to 6 and, with
        // flying allowed, the bot flies at once. Without the allowance the
        // counter still stands at 6 and the move stays on the ground. The
        // targets stand one metre off the bot's axis on purpose: directly
        // overhead, the real ScenePresence.MoveToTarget's first update ends the
        // move on its XY tolerance test (3090-3100) and snaps the pose onto the
        // target, and the doubled presence — a pure recorder of the module's
        // argument — has no update to end it, so the off-axis target is the
        // state both sides keep the move in.
        ("follow-great-height", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID climber = CreateOne(world, owner);
                UUID grounded = CreateOne(world, owner);
                UUID climbTarget = UUID.Random();
                UUID groundTarget = UUID.Random();
                SeatTarget(world, climbTarget, new Vector3(129, 128, 30));
                SeatTarget(world, groundTarget, new Vector3(129, 128, 30));
                Probe(() => world.Bots.StartFollowingAvatar(climber, climbTarget, null, owner));
                MoveState(run, world.Scene.GetScenePresence(climber), "flying_");
                FollowState(run, world, climber, "flying_", climbTarget);
                Probe(() => world.Bots.StartFollowingAvatar(grounded, groundTarget, Opts((2, 0)), owner));
                MoveState(run, world.Scene.GetScenePresence(grounded), "grounded_");
                FollowState(run, world, grounded, "grounded_", groundTarget);
            }
            finally
            {
                world.Close();
            }
        }),

        // The landing (1185-1188): a bot whose counter climbed past zero lands
        // — its flying flag clears — when it reaches the avatar and the avatar
        // is not flying any more; the counter goes to zero with it. The bot
        // whose counter never climbed keeps its flag: the guard reads the
        // counter, not the altitude.
        ("follow-land", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                // The climber: obstructed, a little above, six polls to the cap
                // (the follow-attempts-cap shape), then the avatar within
                // reach and no longer the reason to be up.
                UUID climber = CreateOne(world, owner);
                ScenePresence climberSp = world.Scene.GetScenePresence(climber);
                climberSp.Appearance.AvatarHeight = 1.9f;
                climberSp.IsColliding = true;
                climberSp.PhysicsActor = new StubPhysicsActor();
                UUID climbTarget = UUID.Random();
                ScenePresence climbTargetSp = SeatTarget(
                    world, climbTarget, new Vector3(129.8f, 128, 26.2f));
                world.Scene.ObjectGroups.Add(new SceneObjectGroup
                {
                    Intersection = new EntityIntersection
                    {
                        HitTF = true,
                        distance = 1,
                        obj = new SceneObjectPart { Scale = new Vector3(1, 1, 3) },
                    },
                });
                Probe(() => world.Bots.StartFollowingAvatar(climber, climbTarget, null, owner));
                for (int poll = 0; poll < 6; poll++)
                    NavPoll(world);
                // The bot is up (the cap step flew it) and the target is now
                // within the stop distance.
                climberSp.Flying = true;
                climberSp.AbsolutePosition = new Vector3(129, 128, 26.2f);
                NavPoll(world);
                run.Flag("flying_cleared", !climberSp.Flying);
                FollowState(run, world, climber, "landed_", climbTarget);
                MoveState(run, climberSp, "landed_");
                // The never-climbed bot: same stop branch, counter at minus
                // one, flag kept.
                UUID stander = CreateOne(world, owner);
                ScenePresence standerSp = world.Scene.GetScenePresence(stander);
                standerSp.Flying = true;
                UUID standTarget = UUID.Random();
                SeatTarget(world, standTarget, new Vector3(140, 128, 25));
                Probe(() => world.Bots.StartFollowingAvatar(stander, standTarget, null, owner));
                standerSp.AbsolutePosition = new Vector3(138.5f, 128, 25);
                NavPoll(world);
                run.Flag("flying_kept", standerSp.Flying);
                FollowState(run, world, stander, "kept_", standTarget);
            }
            finally
            {
                world.Close();
            }
        }),

        // The run flag (1238): the avatar running sends the bot running when
        // the allowance holds, and the option's refusal (1132) keeps the walk.
        ("follow-run", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID runner = CreateOne(world, owner);
                UUID walker = CreateOne(world, owner);
                UUID runTarget = UUID.Random();
                UUID walkTarget = UUID.Random();
                ScenePresence runTargetSp = SeatTarget(world, runTarget, new Vector3(140, 128, 25));
                SeatTarget(world, walkTarget, new Vector3(140, 128, 25));
                runTargetSp.SetAlwaysRun = true;
                world.Scene.GetScenePresence(walkTarget).SetAlwaysRun = true;
                Probe(() => world.Bots.StartFollowingAvatar(runner, runTarget, null, owner));
                MoveState(run, world.Scene.GetScenePresence(runner), "running_");
                FollowState(run, world, runner, "running_", runTarget);
                Probe(() => world.Bots.StartFollowingAvatar(
                    walker, walkTarget, Opts((1, 0)), owner));
                MoveState(run, world.Scene.GetScenePresence(walker), "refused_");
                FollowState(run, world, walker, "refused_", walkTarget);
            }
            finally
            {
                world.Close();
            }
        }),
    };

    /// <summary>
    /// The Q634 fixture text: the stack, the doubled world, the senders, and
    /// one block per scenario. The waits and the elapsed clocks are the wall
    /// clock's, so the recording carries their behaviour — flags, counts and
    /// relations — and never a timestamp.
    /// </summary>
    static string RenderNavigation(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/IBotManager.cs\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/INPCModule.cs\n");
        text.Append("doubles Scene ScenePresence NPCAvatar AuthenticateHandler AvatarAppearance IAttachmentsModule IAvatarFactoryModule KillObserver CallLog PhysicsActor StubPhysicsActor SceneObjectPart SceneObjectGroup EntityIntersection scriptEvents EventManager MainConsole ICommandConsole BotPersistenceManager IScriptModule IAvatarService AvatarData StubAvatarService StubConsole\n");
        text.Append("sender BotManager.SetBotNavigationPoints BotManager.StartFollowingAvatar BotManager.NavPollTick NPCModule.MoveToTarget NPCModule.StopMoveToTarget NPCModule.DeleteNPC\n");
        text.Append("module-section [NPC]\n");
        foreach ((string id, Action<CreateRun> run) in NavigationScenarios())
        {
            var verdicts = new CreateRun();
            run(verdicts);
            text.Append("scenario ").Append(id).Append('\n');
            foreach (string line in verdicts.Lines)
                text.Append(line).Append('\n');
        }
        return text.ToString();
    }

    // --- Q635 (P5.46a): wander, pause, speed and the teleport fallback --------

    /// <summary>
    /// One public field of a `BotData`, written by name. The teleport scenarios
    /// push the wall-clock stamp `NavLastPoll` into the past, which is the only
    /// way to reach the timeout without waiting a minute for it; a field that
    /// moved or was renamed stops the run rather than answering null, as the
    /// readers do.
    /// </summary>
    static void BotDataSetField(object data, string name, object value)
    {
        if (data is null)
            throw new InvalidOperationException("the session holds no record for the bot");
        FieldInfo field = data.GetType().GetField(name);
        if (field is null)
            throw new InvalidOperationException(
                $"the pin's BotData.{name} field moved or was renamed");
        field.SetValue(data, value);
    }

    /// <summary>
    /// The Q635 fields of the pinned record under a prefix: the pause flag, the
    /// speed the door stored, the wander state and the box the door was given
    /// (its inputs, so literals). The speed is recorded through the invariant
    /// format, so the NaN stage carries the word `NaN` and the comparison reads
    /// it as one. The elapsed stamps (113-114) are the wall clock's and are
    /// never recorded as values; the scenarios carry their behaviour as the
    /// relations beside them.
    /// </summary>
    static void Q635State(CreateRun run, BotWorld world, UUID bot, string prefix, ScenePresence botSp)
    {
        object data = BotDataOf(world.Bots, bot);
        run.Flag(prefix + "record_present", data != null);
        if (data is null)
            return;
        run.Flag(prefix + "movement_paused", (bool)BotDataField(data, "MovementPaused"));
        Metres(run, prefix + "speed_multiplier", (float)BotDataField(data, "SpeedMultiplier"));
        Metres(run, prefix + "presence_speed", botSp.SpeedModifier);
        run.Flag(prefix + "is_wandering", (bool)BotDataField(data, "IsWandering"));
        run.Num(prefix + "wander_mode", (int)(TravelMode)BotDataField(data, "WanderMode"));
        Metres(run, prefix + "wander_wait", (float)BotDataField(data, "WanderWait"));
        Vec3(run, prefix + "wander_origin", (Vector3)BotDataField(data, "WanderOrigin"));
        Vec3(run, prefix + "wander_distances", (Vector3)BotDataField(data, "WanderDistances"));
    }

    /// <summary>
    /// The pinned record's navigation state under a prefix for the movement
    /// fixture: the shape, the flags and the teleport-after, whose values are
    /// deterministic, and not the current target — a wander stage's target is
    /// the drawn point, which the fixture carries as the relations
    /// [`WanderPoint`] records, never as a value. The fixed-point stages
    /// (pause, resume, speed, rotation, the teleport fallback) read the
    /// navigation fixture's [`NavState`], target included.
    /// </summary>
    static void MovementNavState(CreateRun run, BotWorld world, UUID bot, string prefix)
    {
        object data = BotDataOf(world.Bots, bot);
        run.Flag(prefix + "record_present", data != null);
        if (data is null)
            return;
        var points = BotDataField(data, "NavPoints") as List<Vector3>;
        var modes = BotDataField(data, "NavModes") as List<TravelMode>;
        run.Flag(prefix + "points_null", points is null);
        run.Num(prefix + "points", points?.Count ?? -1);
        run.Num(prefix + "modes", modes?.Count ?? -1);
        run.Num(prefix + "index", (int)BotDataField(data, "NavIndex"));
        run.Flag(prefix + "in_flight", (bool)BotDataField(data, "NavInFlight"));
        run.Flag(prefix + "waiting", (bool)BotDataField(data, "NavWaiting"));
        run.Flag(prefix + "follow_indefinitely", (bool)BotDataField(data, "NavFollowIndefinitely"));
        run.Long(prefix + "teleport_after_ms", (long)BotDataField(data, "NavTeleportAfterMs"));
        run.Flag(prefix + "nav_no_fly", (bool)BotDataField(data, "NavNoFly"));
        run.Flag(prefix + "nav_running", (bool)BotDataField(data, "NavRunning"));
    }

    /// <summary>
    /// The wander point the door drew, under a prefix. `exact` records the
    /// point's three components — the zero-distance scenarios, where the draw
    /// is the origin itself and the clamp and the terrain decide the answer
    /// deterministically. Otherwise the point is relations: inside the box the
    /// distances allow on each axis, inside the pin's clamp, and at the higher
    /// of the origin's height and the terrain under it. The module's move
    /// argument is not compared here — the doubled presence keeps the last
    /// argument across a stop, where Ferroan's stored move ends with it — so a
    /// stage that stopped the move reads through [`MoveCounts`]' zero instead.
    /// </summary>
    static void WanderPoint(
        CreateRun run,
        BotWorld world,
        UUID bot,
        string prefix,
        Vector3 origin,
        Vector3 distances,
        bool exact)
    {
        object data = BotDataOf(world.Bots, bot);
        var points = BotDataField(data, "NavPoints") as List<Vector3>;
        if (points is null || points.Count == 0)
        {
            run.Flag(prefix + "point_present", false);
            return;
        }
        run.Flag(prefix + "point_present", true);
        Vector3 point = points[0];
        if (exact)
        {
            Vec3(run, prefix + "point", point);
        }
        else
        {
            run.Flag(
                prefix + "point_x_within",
                Math.Abs(point.X - origin.X) <= distances.X + 1e-3f);
            run.Flag(
                prefix + "point_y_within",
                Math.Abs(point.Y - origin.Y) <= distances.Y + 1e-3f);
        }
        // 1350-1351's clamp, as a relation the draw cannot leave.
        run.Flag(
            prefix + "point_clamped",
            point.X >= 0.5f && point.X <= 255.5f && point.Y >= 0.5f && point.Y <= 255.5f);
        // 1354-1359: the origin's height, raised onto the terrain under the
        // drawn point when below it. The comparison is exact — the pin stores
        // one of the two without arithmetic.
        float terrain = world.Scene.Heightmap[(int)point.X, (int)point.Y];
        run.Flag(
            prefix + "point_z_lifted",
            point.Z == Math.Max(origin.Z, terrain));
    }

    /// <summary>
    /// What the doubled module's move recorder saw, counts and flags only — for
    /// a stage whose drawn point is random, where the position is a relation on
    /// the Ferroan side and not a literal here.
    /// </summary>
    static void MoveCounts(CreateRun run, ScenePresence botSp, string prefix)
    {
        run.Num(prefix + "move_calls", botSp.MoveToTargetCalls);
        run.Num(prefix + "reset_move_calls", botSp.ResetMoveCalls);
        run.Flag(prefix + "move_no_fly", botSp.LastMoveNoFly);
        run.Flag(prefix + "move_running", botSp.LastMoveRunning);
    }

    /// <summary>
    /// The Q635 scenarios. Each runs the pinned manager's real wander, pause,
    /// resume, speed, rotation and teleport fallback over the doubled region —
    /// `WanderWithin` (1311-1337), `NewWanderPath` (1341-1373),
    /// `PauseBotMovement` (1270-1278), `ResumeBotMovement` (1280-1298),
    /// `SetBotSpeed` (1300-1309), `SetBotRotation` (1397-1405) and the poll's
    /// pause skip, elapsed stamps and teleport fallback (761, 781-802) driven
    /// by hand through `NavPoll` — and records what each stage decided. The
    /// wander point is drawn per run, so a random-point stage records its
    /// relations and a zero-distance stage records the origin's own answer as
    /// literals; the wall-clock stamps are pushed into the past by reflection
    /// and never recorded as values.
    /// </summary>
    static List<(string Id, Action<CreateRun> Run)> MovementScenarios() => new()
    {
        // The wander door over a real box (1311-1337): the stop ran (1317),
        // the flag and the box are stored (1319-1321), the options default
        // (1327-1328: Walk, 0), the first point is drawn inside the box and
        // clamped (1345-1351), and the bot is sent at it at the door (1335-
        // 1336) with Walk's flags (710-711).
        ("wander-basic", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                // The origin stands well off the bot's axis: the draw is
                // random, and a point inside the move's close-enough window
                // (0.5 m across, 3090-3100) would end the stored move on the
                // real presence's first update, which the double has no update
                // to do (Q634's great-height finding).
                Vector3 origin = new(200, 200, 25);
                Vector3 distances = new(10, 10, 0);
                Probe(() => world.Bots.WanderWithin(bot, origin, distances, Opts(), owner));
                MoveCounts(run, botSp, "start_");
                MovementNavState(run, world, bot, "start_");
                Q635State(run, world, bot, "start_", botSp);
                WanderPoint(run, world, bot, "start_", origin, distances, exact: false);
            }
            finally
            {
                world.Close();
            }
        }),

        // The zero-distance draw (1345-1347): the offsets are zero whatever
        // the uniforms answer, so the point is the origin itself and every
        // stage's literal is exact. The terrain is the doubled scene's default
        // zero, so nothing lifts (1354-1359) and the move carries the point
        // unchanged (the double records the argument; no lift runs on either
        // side at these heights).
        ("wander-zero-distance", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                Vector3 origin = new(200, 200, 25);
                Vector3 zero = new(0, 0, 0);
                Probe(() => world.Bots.WanderWithin(bot, origin, zero, Opts(), owner));
                MoveState(run, botSp, "start_");
                MovementNavState(run, world, bot, "start_");
                Q635State(run, world, bot, "start_", botSp);
                WanderPoint(run, world, bot, "start_", origin, zero, exact: true);
            }
            finally
            {
                world.Close();
            }
        }),

        // The clamp's two sides (1350-1351): an origin outside the region on
        // both axes draws to the clamp's bounds exactly, with zero distances so
        // the draw adds nothing. The move's own extent clamp (3244-3251) bounds
        // at the same 0.5 and 255.5 over a 256 m region, so the stored move
        // carries the clamped point unchanged.
        ("wander-clamp", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                Vector3 origin = new(300, -5, 25);
                Vector3 zero = new(0, 0, 0);
                Probe(() => world.Bots.WanderWithin(bot, origin, zero, Opts(), owner));
                MoveState(run, botSp, "start_");
                MovementNavState(run, world, bot, "start_");
                WanderPoint(run, world, bot, "start_", origin, zero, exact: true);
            }
            finally
            {
                world.Close();
            }
        }),

        // The terrain lift (1354-1359): the doubled terrain is set to 30 m, an
        // origin at 5 m draws a point lifted onto it, and a second wander from
        // an origin at 40 m keeps its own height — the lift only raises. The
        // move's position is not recorded for the lifted stage: the double
        // records the module's raw argument while Ferroan's move door applies
        // the presence's own lift (3253-3260) on top of the point, the same
        // recorder limitation Q634's great-height finding names. The origins
        // stand two metres off the bot's axis for the same finding's reason:
        // the real presence's first update ends a move whose target sits
        // directly overhead on the XY tolerance (3090-3100, 3303-3305), and
        // the double has no update to end it.
        ("wander-terrain", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                world.Scene.Heightmap = new StubTerrain(30f);
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                Vector3 zero = new(0, 0, 0);
                Vector3 low = new(130, 128, 5);
                Vector3 high = new(130, 128, 40);
                Probe(() => world.Bots.WanderWithin(bot, low, zero, Opts(), owner));
                MoveCounts(run, botSp, "lifted_");
                WanderPoint(run, world, bot, "lifted_", low, zero, exact: true);
                Probe(() => world.Bots.WanderWithin(bot, high, zero, Opts(), owner));
                MoveCounts(run, botSp, "kept_");
                WanderPoint(run, world, bot, "kept_", high, zero, exact: true);
            }
            finally
            {
                world.Close();
            }
        }),

        // The wait option (1332-1333, 1363-1367): a 5-second wait appends the
        // Wait node after the point, so the path is two nodes and the door's
        // first move is still the point. Arriving at the drawn point (read back
        // from the record, the draw being random) ends the walk into the wait:
        // the move stops, the hold runs for the node's seconds and the index
        // moves on with no move call (721-729).
        ("wander-wait", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                Vector3 origin = new(200, 200, 25);
                Vector3 distances = new(10, 10, 0);
                Probe(() => world.Bots.WanderWithin(
                    bot, origin, distances, Opts((2, 5)), owner));
                MoveCounts(run, botSp, "start_");
                MovementNavState(run, world, bot, "start_");
                Q635State(run, world, bot, "start_", botSp);
                WanderPoint(run, world, bot, "start_", origin, distances, exact: false);
                // The drawn point, read back: the scenario places the bot on it
                // so the arrival is the poll's, not the placement's.
                var points = BotDataField(BotDataOf(world.Bots, bot), "NavPoints") as List<Vector3>;
                botSp.AbsolutePosition = points[0];
                NavPoll(world);
                MoveCounts(run, botSp, "arrived_");
                MovementNavState(run, world, bot, "arrived_");
                run.Flag("hold_wait_in_future", Environment.TickCount64
                    < (long)BotDataField(BotDataOf(world.Bots, bot), "NavWaitUntil"));
                // The bot stands back at the seat the create gave it before the
                // re-wander, as the Rust stage does. The re-wander draws into
                // the same box the point the bot is standing on came from, and
                // inside the real move door's 0.5 m window the synchronous
                // first update (`ScenePresence.cs` 3303-3305 at 0.5) ends the
                // stored move on the spot; this double is a pure recorder and
                // keeps the argument, so the recording answers the count and
                // not the ending (docs/found/Q635.md). Left in place the two
                // sides would disagree on an unrelated draw about one run in
                // 500. The seat is 88 m off the box's nearest corner, and
                // neither the draw (1345-1347 reads the origin and the
                // distances, never the bot) nor anything recorded below reads
                // the position, so the recording is unchanged.
                botSp.AbsolutePosition = ScenarioPosition;
                // The wait's float form. The script binding boxes the LSL
                // variant's own data (`LSLSystemAPI.cs` 19094) and
                // `BotOptionTypesOk` (19070-19075) admits an Integer or a
                // Float, so 1332-1333's `Convert.ToSingle` reads both; the
                // stage above stages the integer this scenario records from.
                // Re-wandering with a boxed float records the same five seconds
                // from its own input, so each form of the read has a recording
                // produced from that form.
                Probe(() => world.Bots.WanderWithin(
                    bot, origin, distances, Opts((2, 5.0f)), owner));
                MoveCounts(run, botSp, "float_");
                Q635State(run, world, bot, "float_", botSp);
            }
            finally
            {
                world.Close();
            }
        }),

        // The mode option's type test and range (1329-1331): an integer 5 (the
        // Wait mode, outside the Walk-through-Teleport range), an integer 0 and
        // a float 3 all fail the test and keep the Walk default; an integer 3 is
        // Fly and sends the bot without the walk's no-fly. The Fly stage runs
        // last: the move door's fly rule keeps a bot already flying flying
        // (3266-3272), so a stage after it would enter flying and the raw
        // no-fly argument would no longer read as the flight state's inverse —
        // the comparison Q634's navigation fixture documents.
        ("wander-mode", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                Vector3 origin = new(200, 200, 25);
                Vector3 zero = new(0, 0, 0);
                Probe(() => world.Bots.WanderWithin(bot, origin, zero, Opts((1, 5)), owner));
                MoveState(run, botSp, "wait_mode_");
                Q635State(run, world, bot, "wait_mode_", botSp);
                Probe(() => world.Bots.WanderWithin(bot, origin, zero, Opts((1, 0)), owner));
                MoveState(run, botSp, "zero_");
                Q635State(run, world, bot, "zero_", botSp);
                Probe(() => world.Bots.WanderWithin(bot, origin, zero, Opts((1, 3.0f)), owner));
                MoveState(run, botSp, "float_");
                Q635State(run, world, bot, "float_", botSp);
                // The two in-range integers no stage above boxes: 1, which the
                // range test (1330) admits and the cast (1331) takes as Walk —
                // the mode the three stages above answer only as the default
                // (1327) — and 2, Run. Run is the one mode that reaches the
                // door with `running` true (710-711: `noFly` is Walk or Run,
                // `running` is Run alone), so before these two every
                // `move_running` line the fixture carried was false and
                // neither arm of Ferroan's match was ever read from its own
                // input. Both go before `fly_`, which stays last: the fly rule
                // keeps an already-flying bot flying (3266-3272).
                Probe(() => world.Bots.WanderWithin(bot, origin, zero, Opts((1, 1)), owner));
                MoveState(run, botSp, "walk_");
                Q635State(run, world, bot, "walk_", botSp);
                Probe(() => world.Bots.WanderWithin(bot, origin, zero, Opts((1, 2)), owner));
                MoveState(run, botSp, "run_");
                Q635State(run, world, bot, "run_", botSp);
                Probe(() => world.Bots.WanderWithin(bot, origin, zero, Opts((1, 3)), owner));
                MoveState(run, botSp, "fly_");
                Q635State(run, world, bot, "fly_", botSp);
            }
            finally
            {
                world.Close();
            }
        }),

        // The new point at the path's end (677-684): arriving at the drawn
        // point does not report the move complete — a new path is picked and
        // held for one poll, so the hold is due at the next one, which ends it
        // and starts the new path's first node. With zero distances the new
        // point is the same origin, so every stage is literal.
        ("wander-new-path", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                Vector3 origin = new(200, 200, 25);
                Vector3 zero = new(0, 0, 0);
                Probe(() => world.Bots.WanderWithin(bot, origin, zero, Opts(), owner));
                MoveCounts(run, botSp, "start_");
                MovementNavState(run, world, bot, "start_");
                // The bot stands one metre off the drawn point: inside the
                // arrival window (1.5 m, 778-780) so the poll's arrival is the
                // scenario's, and outside the move's close-enough window
                // (0.5 m, 3090-3100) so the relaunched move — the new point is
                // the same origin at zero distances — stays stored on the real
                // presence's first update instead of ending on it (Q634's
                // great-height finding; the doubled presence has no update).
                botSp.AbsolutePosition = origin + new Vector3(1, 0, 0);
                NavPoll(world);
                // The arrival poll: the list ended, the wander branch picked a
                // new path and held it to this poll's end.
                MoveCounts(run, botSp, "ended_");
                MovementNavState(run, world, bot, "ended_");
                run.Flag("hold_due_now", Environment.TickCount64
                    >= (long)BotDataField(BotDataOf(world.Bots, bot), "NavWaitUntil"));
                NavPoll(world);
                // The next poll ends the due hold and starts the new point.
                MoveCounts(run, botSp, "relaunched_");
                MovementNavState(run, world, bot, "relaunched_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The teleport mode (1329-1331's 4, 713-720): the drawn point is
        // written onto the bot at once — the stop, the velocity at zero, the
        // pose — and the recursion at the list's end picks the next point and
        // holds it, so a wander by teleport goes one point at a time. The
        // velocity is set before the door so the zeroing is observable.
        ("wander-teleport", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                botSp.Velocity = new Vector3(3, 0, 0);
                Vector3 origin = new(200, 200, 25);
                Vector3 zero = new(0, 0, 0);
                Probe(() => world.Bots.WanderWithin(bot, origin, zero, Opts((1, 4)), owner));
                run.Flag("velocity_zeroed", botSp.Velocity == Vector3.Zero);
                run.Flag("pose_is_the_point", botSp.AbsolutePosition == origin);
                MoveCounts(run, botSp, "tele_");
                MovementNavState(run, world, bot, "tele_");
                Q635State(run, world, bot, "tele_", botSp);
                WanderPoint(run, world, bot, "tele_", origin, zero, exact: true);
            }
            finally
            {
                world.Close();
            }
        }),

        // The stop's `IsWandering` clear (339): a wander followed by a
        // navigation set leaves the record no longer wandering, and the set's
        // path ends at its last node instead of drawing a new wander point —
        // the arrival poll reports the end (695-696, P5.47b's event) by leaving
        // the bot out of flight with no hold.
        ("wander-stops-prior", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                Vector3 origin = new(200, 200, 25);
                Vector3 zero = new(0, 0, 0);
                Probe(() => world.Bots.WanderWithin(bot, origin, zero, Opts(), owner));
                List<Vector3> points = Points((130, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(bot, points, Modes(), null, owner));
                MoveCounts(run, botSp, "set_");
                MovementNavState(run, world, bot, "set_");
                Q635State(run, world, bot, "set_", botSp);
                botSp.AbsolutePosition = points[0];
                NavPoll(world);
                MoveCounts(run, botSp, "done_");
                MovementNavState(run, world, bot, "done_");
                Q635State(run, world, bot, "done_", botSp);
            }
            finally
            {
                world.Close();
            }
        }),

        // The wander path's reset of the bound (1368-1372): a navigation set
        // carrying the option's two-second bound (636, 641-642), then a wander
        // over it. The pair tells a reset apart from a bound the wander never
        // saw — the set records 2000 and the wander records the default — so a
        // wander cannot inherit a teleport-after a previous set configured.
        ("wander-teleport-after", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(), Opts((1, 2)), owner));
                MoveState(run, botSp, "bounded_");
                MovementNavState(run, world, bot, "bounded_");
                Vector3 origin = new(200, 200, 25);
                Vector3 zero = new(0, 0, 0);
                Probe(() => world.Bots.WanderWithin(bot, origin, zero, Opts(), owner));
                MoveState(run, botSp, "wandered_");
                MovementNavState(run, world, bot, "wandered_");
                Q635State(run, world, bot, "wandered_", botSp);
                WanderPoint(run, world, bot, "wandered_", origin, zero, exact: true);
            }
            finally
            {
                world.Close();
            }
        }),

        // The gate (1314-1315): a caller the permission predicate refuses runs
        // no wander — the flag stays down and no path is stored — and a bot the
        // session does not hold answers the same way, with no record to read.
        ("wander-gate", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                UUID stranger = UUID.Random();
                Vector3 origin = new(128, 128, 25);
                Vector3 zero = new(0, 0, 0);
                Probe(() => world.Bots.WanderWithin(bot, origin, zero, Opts(), stranger));
                MoveCounts(run, botSp, "refused_");
                MovementNavState(run, world, bot, "refused_");
                Q635State(run, world, bot, "refused_", botSp);
                UUID missing = UUID.Random();
                Probe(() => world.Bots.WanderWithin(missing, origin, zero, Opts(), owner));
                run.Flag("missing_record_absent", BotDataOf(world.Bots, missing) is null);
            }
            finally
            {
                world.Close();
            }
        }),

        // The pause (1270-1278): the flag goes up, the move in flight stops,
        // and the waypoints stay — the record still holds the list, the index
        // and the in-flight flag. The poll skips the bot whole (761): with the
        // step clock pushed 61 s into the past, a paused bot neither advances
        // nor teleports, and its elapsed count stays at the zero the node's
        // start stamped (737).
        ("pause-basic", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(bot, points, Modes(), null, owner));
                NavState(run, world, bot, "set_");
                MoveState(run, botSp, "set_");
                Probe(() => world.Bots.PauseBotMovement(bot, owner));
                NavState(run, world, bot, "paused_");
                MoveState(run, botSp, "paused_");
                Q635State(run, world, bot, "paused_", botSp);
                BotDataSetField(BotDataOf(world.Bots, bot), "NavLastPoll",
                    Environment.TickCount64 - 61_000);
                NavPoll(world);
                NavState(run, world, bot, "polled_");
                MoveState(run, botSp, "polled_");
                run.Flag("pose_unchanged", botSp.AbsolutePosition == new Vector3(128, 128, 25));
                run.Flag("elapsed_zero",
                    (long)BotDataField(BotDataOf(world.Bots, bot), "NavElapsedMs") == 0);
            }
            finally
            {
                world.Close();
            }
        }),

        // The pause survives a new navigation set: `StopAllMovement` (329-343)
        // clears no pause flag, so the set's door still sends the move (645-
        // 646) while the record stays paused and the poll keeps skipping it.
        ("pause-survives-set", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                Probe(() => world.Bots.PauseBotMovement(bot, owner));
                Q635State(run, world, bot, "paused_", botSp);
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(bot, points, Modes(), null, owner));
                MoveState(run, botSp, "set_");
                Q635State(run, world, bot, "set_", botSp);
                NavPoll(world);
                MoveState(run, botSp, "polled_");
                run.Flag("pose_unchanged", botSp.AbsolutePosition == new Vector3(128, 128, 25));
            }
            finally
            {
                world.Close();
            }
        }),

        // The resume's clock restart (1288-1295): a move in flight is re-sent
        // toward its stored target with the stored flags, and `NavLastPoll` is
        // stamped at the door's reading — which is what keeps the 90 s pushed
        // into the past (and any paused interval) out of the teleport count.
        // The poll after the resume finds the elapsed near zero and neither
        // advances nor teleports; without the restart the same poll would
        // accumulate the pushed span and teleport (793-802).
        ("resume-restart", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(bot, points, Modes(), null, owner));
                Probe(() => world.Bots.PauseBotMovement(bot, owner));
                BotDataSetField(BotDataOf(world.Bots, bot), "NavLastPoll",
                    Environment.TickCount64 - 90_000);
                // The paused poll: the skip (761) keeps the pushed span out of
                // the elapsed count.
                NavPoll(world);
                run.Flag("paused_elapsed_zero",
                    (long)BotDataField(BotDataOf(world.Bots, bot), "NavElapsedMs") == 0);
                long before = Environment.TickCount64;
                Probe(() => world.Bots.ResumeBotMovement(bot, owner));
                NavState(run, world, bot, "resumed_");
                MoveState(run, botSp, "resumed_");
                Q635State(run, world, bot, "resumed_", botSp);
                run.Flag("last_poll_reset",
                    (long)BotDataField(BotDataOf(world.Bots, bot), "NavLastPoll") >= before);
                run.Flag("resume_elapsed_zero",
                    (long)BotDataField(BotDataOf(world.Bots, bot), "NavElapsedMs") == 0);
                NavPoll(world);
                NavState(run, world, bot, "polled_");
                MoveState(run, botSp, "polled_");
                run.Flag("pose_unchanged", botSp.AbsolutePosition == new Vector3(128, 128, 25));
            }
            finally
            {
                world.Close();
            }
        }),

        // The resume's wait branch (1296): a bot holding at a wait is not
        // re-sent and does not take the next-node branch — the `!NavWaiting`
        // test excludes it — and the poll's wait pass (763-772) ends the due
        // hold and starts the node after it. The zero-duration hold is due at
        // the first poll, so one poll after the resume carries the whole
        // sequence.
        ("resume-waiting", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((0, 0, 0), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(
                    bot, points, Modes(TravelMode.Wait, TravelMode.Walk), null, owner));
                NavState(run, world, bot, "hold_");
                MoveState(run, botSp, "hold_");
                Probe(() => world.Bots.PauseBotMovement(bot, owner));
                NavState(run, world, bot, "paused_");
                MoveState(run, botSp, "paused_");
                Probe(() => world.Bots.ResumeBotMovement(bot, owner));
                NavState(run, world, bot, "resumed_");
                MoveState(run, botSp, "resumed_");
                NavPoll(world);
                NavState(run, world, bot, "polled_");
                MoveState(run, botSp, "polled_");
            }
            finally
            {
                world.Close();
            }
        }),

        // The pause's follow filter (813): a following bot that is paused does
        // not step — the follow pass collects `IsFollowing && !MovementPaused`
        // — and the resume does not re-send it either (a follow sets no
        // in-flight move and stores no waypoints, so both resume branches
        // answer), leaving the next poll's follow pass to step it.
        ("pause-follow-filter", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                UUID target = UUID.Random();
                SeatTarget(world, target, new Vector3(140, 128, 25));
                Probe(() => world.Bots.StartFollowingAvatar(bot, target, null, owner));
                MoveCounts(run, botSp, "following_");
                FollowState(run, world, bot, "following_", target);
                Probe(() => world.Bots.PauseBotMovement(bot, owner));
                NavPoll(world);
                MoveCounts(run, botSp, "polled_");
                Probe(() => world.Bots.ResumeBotMovement(bot, owner));
                NavPoll(world);
                MoveCounts(run, botSp, "resumed_polled_");
                FollowState(run, world, bot, "resumed_polled_", target);
            }
            finally
            {
                world.Close();
            }
        }),

        // The speed door (1300-1309): the record's multiplier and the
        // presence's `SpeedModifier` take every value as it is — 2.5, zero,
        // negative one and a NaN — the pin's property carrying no guard
        // (1149-1153). A refused caller runs no write, so both fields stay at
        // what the stage before it left: the NaN.
        ("speed-basic", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                Probe(() => world.Bots.SetBotSpeed(bot, 2.5f, owner));
                Q635State(run, world, bot, "two_and_half_", botSp);
                Probe(() => world.Bots.SetBotSpeed(bot, 0f, owner));
                Q635State(run, world, bot, "zero_", botSp);
                Probe(() => world.Bots.SetBotSpeed(bot, -1f, owner));
                Q635State(run, world, bot, "minus_one_", botSp);
                Probe(() => world.Bots.SetBotSpeed(bot, float.NaN, owner));
                Q635State(run, world, bot, "nan_", botSp);
                UUID stranger = UUID.Random();
                Probe(() => world.Bots.SetBotSpeed(bot, 7.5f, stranger));
                Q635State(run, world, bot, "refused_", botSp);
            }
            finally
            {
                world.Close();
            }
        }),

        // The rotation door (1397-1405): the presence's `Rotation` takes the
        // quaternion as it is — a unit quaternion with exactly representable
        // components (0.5, 0.5, 0.5, 0.5), recorded component by component so
        // a swapped pair cannot match and the invariant format is the same
        // word on both sides — and the identity again after it. The setter's
        // usability guard (ScenePresence.cs 958-968) is not the doubled
        // presence's: the double is a plain property, so the guard's
        // kept-previous answer is Ferroan's unit test's against the cited
        // lines, not this fixture's (docs/found/Q635.md).
        ("rotation-basic", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                Quaternion turn = new(0.5f, 0.5f, 0.5f, 0.5f);
                Probe(() => world.Bots.SetBotRotation(bot, turn, owner));
                run.Flag("written_is_the_quaternion", botSp.Rotation == turn);
                Metres(run, "rot_x", botSp.Rotation.X);
                Metres(run, "rot_y", botSp.Rotation.Y);
                Metres(run, "rot_z", botSp.Rotation.Z);
                Metres(run, "rot_w", botSp.Rotation.W);
                Probe(() => world.Bots.SetBotRotation(bot, Quaternion.Identity, owner));
                run.Flag("back_to_identity", botSp.Rotation == Quaternion.Identity);
                UUID stranger = UUID.Random();
                Probe(() => world.Bots.SetBotRotation(bot, turn, stranger));
                run.Flag("refused_keeps_identity", botSp.Rotation == Quaternion.Identity);
            }
            finally
            {
                world.Close();
            }
        }),

        // The teleport fallback at the 60 s default (781-802): with the step
        // clock pushed 61 s into the past and the bot 2 m from its node, the
        // poll finds the elapsed past the default, teleports the bot onto the
        // unreached node — the stop, the velocity at zero, the pose — and moves
        // on from the node after it (801), the index already past the one not
        // reached (739). The two events the fallback raises (799-800) are
        // P5.47b's and the bot has no registered script.
        ("teleport-fallback", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(bot, points, Modes(), null, owner));
                botSp.Velocity = new Vector3(3, 0, 0);
                BotDataSetField(BotDataOf(world.Bots, bot), "NavLastPoll",
                    Environment.TickCount64 - 61_000);
                NavPoll(world);
                NavState(run, world, bot, "teleported_");
                MoveState(run, botSp, "teleported_");
                run.Flag("pose_is_the_target", botSp.AbsolutePosition == points[0]);
                run.Flag("velocity_zeroed", botSp.Velocity == Vector3.Zero);
                // A second poll with no new push. The node the fallback started
                // (801 into 730-740) reset the elapsed and last-poll stamps
                // (737-738), so this pass accumulates one poll's cadence and
                // neither arrives nor times out: the pose stays on the first
                // point, the bot is still in flight toward the second, and no
                // further move is sent. Without that reset the elapsed is still
                // past the bound and the fallback runs a second time here, onto
                // the node after the one it just teleported onto.
                NavPoll(world);
                NavState(run, world, bot, "polled_again_");
                MoveState(run, botSp, "polled_again_");
                run.Flag("second_poll_did_not_teleport",
                    botSp.AbsolutePosition == points[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        // The fallback's option (636, 641-642, 784): `BOT_MOVEMENT_TELEPORT_AFTER`
        // at 2 seconds is stored as 2000 ms, and the boundary pair tells the
        // option's read apart from the default — a bot pushed 3 s past its node
        // teleports, one pushed 1 s past does not, the elapsed near the 2000 ms
        // bound on one side and under it on the other.
        ("teleport-fallback-option", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID late = CreateOne(world, owner);
                UUID early = CreateOne(world, owner);
                ScenePresence lateSp = world.Scene.GetScenePresence(late);
                ScenePresence earlySp = world.Scene.GetScenePresence(early);
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(
                    late, points, Modes(), Opts((1, 2)), owner));
                Probe(() => world.Bots.SetBotNavigationPoints(
                    early, points, Modes(), Opts((1, 2)), owner));
                NavState(run, world, late, "option_");
                BotDataSetField(BotDataOf(world.Bots, late), "NavLastPoll",
                    Environment.TickCount64 - 3_000);
                BotDataSetField(BotDataOf(world.Bots, early), "NavLastPoll",
                    Environment.TickCount64 - 1_000);
                NavPoll(world);
                NavState(run, world, late, "teleported_");
                run.Flag("late_pose_is_the_target", lateSp.AbsolutePosition == points[0]);
                NavState(run, world, early, "not_yet_");
                run.Flag("early_pose_unchanged",
                    earlySp.AbsolutePosition == new Vector3(128, 128, 25));
            }
            finally
            {
                world.Close();
            }
        }),

        // The arrival test runs before the timeout (778-794): a bot inside the
        // 1.5 m window with the elapsed past the bound arrives — the node is
        // done, the next one starts and the pose is untouched — and does not
        // teleport. A fallback that tested the timeout first would write the
        // node onto the pose here.
        ("teleport-fallback-arrives-first", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((130, 128, 25), (140, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(bot, points, Modes(), null, owner));
                // Exactly 1.5 m across: the arrival test's inclusive bound
                // (780), inside the window.
                botSp.AbsolutePosition = new Vector3(131.5f, 128, 25);
                BotDataSetField(BotDataOf(world.Bots, bot), "NavLastPoll",
                    Environment.TickCount64 - 61_000);
                NavPoll(world);
                NavState(run, world, bot, "arrived_");
                MoveState(run, botSp, "arrived_");
                run.Flag("pose_unchanged",
                    botSp.AbsolutePosition == new Vector3(131.5f, 128, 25));
            }
            finally
            {
                world.Close();
            }
        }),

        // The fallback at the last node (793-802 into 675-697): the single
        // node is teleported onto, the path ends — the completion event is
        // P5.47b's — and the bot leaves flight with no further move.
        ("teleport-fallback-last", run =>
        {
            var world = NewBotWorld();
            StopNavPoll(world);
            try
            {
                UUID owner = UUID.Random();
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                ScenePresence botSp = world.Scene.GetScenePresence(bot);
                List<Vector3> points = Points((130, 128, 25));
                Probe(() => world.Bots.SetBotNavigationPoints(bot, points, Modes(), null, owner));
                BotDataSetField(BotDataOf(world.Bots, bot), "NavLastPoll",
                    Environment.TickCount64 - 61_000);
                NavPoll(world);
                NavState(run, world, bot, "teleported_");
                MoveState(run, botSp, "teleported_");
                run.Flag("pose_is_the_target", botSp.AbsolutePosition == points[0]);
            }
            finally
            {
                world.Close();
            }
        }),
    };

    /// <summary>
    /// The Q635 fixture text: the stack, the doubled world, the senders, and
    /// one block per scenario. The wander point is drawn per run and the
    /// elapsed stamps are the wall clock's, so the recording carries the
    /// point's relations and the stamps' behaviour — flags, counts and pushed
    /// readings — and never a drawn value or a timestamp.
    /// </summary>
    static string RenderMovement(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/IBotManager.cs\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/INPCModule.cs\n");
        text.Append("doubles Scene ScenePresence NPCAvatar AuthenticateHandler AvatarAppearance IAttachmentsModule IAvatarFactoryModule KillObserver CallLog PhysicsActor StubPhysicsActor SceneObjectPart SceneObjectGroup EntityIntersection scriptEvents EventManager MainConsole ICommandConsole BotPersistenceManager IScriptModule IAvatarService AvatarData StubAvatarService StubConsole ITerrainChannel StubTerrain\n");
        text.Append("sender BotManager.WanderWithin BotManager.PauseBotMovement BotManager.ResumeBotMovement BotManager.SetBotSpeed BotManager.SetBotRotation BotManager.SetBotNavigationPoints BotManager.StartFollowingAvatar BotManager.NavPollTick NPCModule.MoveToTarget NPCModule.StopMoveToTarget\n");
        text.Append("module-section [NPC]\n");
        foreach ((string id, Action<CreateRun> run) in MovementScenarios())
        {
            var verdicts = new CreateRun();
            run(verdicts);
            text.Append("scenario ").Append(id).Append('\n');
            foreach (string line in verdicts.Lines)
                text.Append(line).Append('\n');
        }
        return text.ToString();
    }

    // --- Q636 (P5.47): bot chat, instant message, sit, stand and touch -------

    /// <summary>
    /// The module's record for one bot, as the pinned `GetNPC` (406-415) hands
    /// it back, or null. The five doors reach the avatar through that same
    /// dictionary, so a scenario reads the calls they leave through the handle
    /// the pin used — and holds that handle before a remove, because
    /// `RemoveBot` (567) deletes the record while the list it filled stays
    /// readable.
    /// </summary>
    static NPCAvatar BotAvatar(BotWorld world, UUID botId)
        => world.Npc.GetNPC(botId, world.Scene) as NPCAvatar;

    /// <summary>
    /// The four state lines every bot-door scenario records: the session's
    /// record (`GetBot`, 267-274, which `GetBotWithPermission`, 276-282, reads
    /// first), the session's own `IsBot` (576-580), the module's dictionary
    /// (`NPCModule.GetNPC`, 406-415) and the scene's presence list. Q636's five
    /// doors and Q637's four read the same state, so the four lines are one
    /// helper and not two copies that could drift apart; the order they are
    /// written in is the order Q636's fixture already carries.
    /// </summary>
    static void AppendBotGateVerdicts(CreateRun run, BotWorld world, UUID botId)
    {
        run.Flag("record_present", BotDataOf(world.Bots, botId) != null);
        run.Flag("is_bot", world.Bots.IsBot(botId));
        run.Flag("module_record_present", world.Npc.GetNPC(botId, world.Scene) is not null);
        run.Flag("presence_present", world.Scene.GetScenePresence(botId) != null);
    }

    /// <summary>
    /// The verdict lines every Q636 scenario records: the three gates read — the
    /// session's record (`GetBot`, 267-274, through `GetBotWithPermission`,
    /// 276-282), the module's dictionary (`NPCModule.cs` 303, 318, 333, 353,
    /// 368, 387) and the scene's presence list (`TryGetScenePresence`, 336, 371)
    /// — and the five counters the doubled world carries. All five doors are
    /// void (1411, 1449, 1470, 1479, 1488), so these counters and the per-door
    /// lines are the whole of what a recording can say about one order.
    /// <paramref name="held"/> is the presence and the avatar the scenario held
    /// before it changed anything, so a count survives a remove.
    /// </summary>
    static void AppendBotActionVerdicts(
        CreateRun run, BotWorld world, UUID botId, NPCAvatar held, ScenePresence presence)
    {
        AppendBotGateVerdicts(run, world, botId);
        run.Num("chat_calls", held?.Chats.Count ?? 0);
        run.Num("broadcast_calls", world.Scene.Events.ChatBroadcast.Count);
        run.Num("im_calls", world.Scene.Events.InstantMessages.Count);
        run.Num("sit_calls", presence?.SitCalls ?? 0);
        run.Num("stand_calls", presence?.StandUpCalls ?? 0);
        run.Num("touch_calls", held?.Touches.Count ?? 0);
    }

    /// <summary>
    /// The chat calls one order left, under <c>chat</c>: the channel, the type
    /// and the text the module handed the avatar (`NPCModule.cs` 305, 320, 355),
    /// read through the same list the Q630 fixture reads. `BotChat` passes the
    /// four-argument overload (1422, 1425, 1428), so the channel is always the
    /// one the order carried and never the three-argument default.
    /// </summary>
    static void AppendBotChatVerdicts(CreateRun run, NPCAvatar avatar)
    {
        List<NpcChatCall> chats = avatar?.Chats ?? new List<NpcChatCall>();
        for (int index = 0; index < chats.Count; index++)
        {
            NpcChatCall call = chats[index];
            run.Num($"chat{index}_channel", call.Channel);
            run.Set($"chat{index}_kind", call.Kind.ToString());
            run.Set($"chat{index}_text", Escape(call.Text));
            run.Num($"chat{index}_text_bytes", Encoding.UTF8.GetByteCount(call.Text));
        }
    }

    /// <summary>
    /// The broadcasts one order raised on the doubled scene's event manager
    /// (1444), under <c>broadcast</c>: the type, the channel, the text, the
    /// sender the pin left null, the name `GetBotName` (582-588) supplied and
    /// the position `GetBotSP` (317-321) supplied. The two position lines are
    /// the pair that tells the branch apart: with a presence the message carries
    /// the presence's pose (1443), without one it carries none and the name is
    /// empty (587).
    /// </summary>
    static void AppendBotBroadcastVerdicts(CreateRun run, BotWorld world, UUID botId)
    {
        List<OSChatMessage> broadcasts = world.Scene.Events.ChatBroadcast;
        ScenePresence presence = world.Scene.GetScenePresence(botId);
        for (int index = 0; index < broadcasts.Count; index++)
        {
            OSChatMessage message = broadcasts[index];
            run.Num($"broadcast{index}_type", (int)message.Type);
            run.Set($"broadcast{index}_kind", message.Type.ToString());
            run.Num($"broadcast{index}_channel", message.Channel);
            run.Set($"broadcast{index}_message", Escape(message.Message));
            run.Flag($"broadcast{index}_sender_null", message.Sender is null);
            run.Flag($"broadcast{index}_sender_uuid_matches_bot", message.SenderUUID == botId);
            run.Set($"broadcast{index}_from", Escape(message.From));
            run.Flag($"broadcast{index}_from_matches_presence_name",
                presence != null && message.From == presence.Name);
            run.Flag($"broadcast{index}_from_is_empty", message.From.Length == 0);
            run.Flag($"broadcast{index}_position_zero", message.Position == Vector3.Zero);
            run.Flag($"broadcast{index}_position_is_the_presence_pose",
                presence != null && message.Position == presence.AbsolutePosition);
        }
    }

    /// <summary>
    /// The instant message one order raised (1463), under <c>im</c>. The
    /// constructor's twelve arguments (1457-1461) are recorded as the doubled
    /// message keeps them; the three writes the doubled scene cannot answer —
    /// `ParentEstateID` and `RegionID` off `scene.RegionInfo` (96-100) and the
    /// timestamp off `Util.UnixTimeSinceEpoch()` (102-103) — are not, and
    /// `BotStubs.cs` names them. The session id is drawn per call (1460), so
    /// `im_session_ids_distinct` is a relation and never a value.
    /// </summary>
    static void AppendBotInstantMessageVerdicts(CreateRun run, BotWorld world, UUID botId, UUID target)
    {
        List<GridInstantMessage> messages = world.Scene.Events.InstantMessages;
        ScenePresence presence = world.Scene.GetScenePresence(botId);
        for (int index = 0; index < messages.Count; index++)
        {
            GridInstantMessage im = messages[index];
            run.Flag($"im{index}_from_agent_matches_bot", im.FromAgentID == botId);
            run.Set($"im{index}_from_agent_name", Escape(im.FromAgentName));
            run.Flag($"im{index}_name_is_the_presence_name",
                presence != null && im.FromAgentName == presence.Name);
            run.Flag($"im{index}_name_is_empty", im.FromAgentName.Length == 0);
            run.Flag($"im{index}_to_agent_matches_target", im.ToAgentID == target);
            run.Flag($"im{index}_to_agent_is_zero", im.ToAgentID == UUID.Zero);
            run.Num($"im{index}_dialog", im.Dialog);
            run.Flag($"im{index}_dialog_is_message_from_agent",
                im.Dialog == (byte)InstantMessageDialog.MessageFromAgent);
            run.Flag($"im{index}_from_group", im.FromGroup);
            run.Set($"im{index}_message", Escape(im.Message));
            run.Flag($"im{index}_offline", im.Offline);
            run.Flag($"im{index}_position_zero", im.Position == Vector3.Zero);
            run.Num($"im{index}_bucket_bytes", im.BinaryBucket?.Length ?? -1);
            run.Flag($"im{index}_add_timestamp", im.AddTimestamp);
            run.Flag($"im{index}_session_id_nonzero", im.ImSessionID != UUID.Zero);
        }
        if (messages.Count >= 2)
        {
            run.Flag("im_session_ids_distinct", messages[0].ImSessionID != messages[1].ImSessionID);
            run.Flag("im_names_agree",
                messages[0].FromAgentName == messages[1].FromAgentName);
        }
    }

    /// <summary>
    /// The sit one order took, under <c>sit</c>: the four arguments the pinned
    /// module handed the presence (338) — the module's own record as the avatar,
    /// the bot's id, the part the order named and a zero offset — and the
    /// presence's own counters, which is what the two-stage gate (333 then 336)
    /// decides.
    /// </summary>
    static void AppendBotSitVerdicts(CreateRun run, ScenePresence presence, NPCAvatar avatar, UUID botId, UUID part)
    {
        if (presence is null || presence.LastSitAvatar is null)
            return;
        run.Flag("sit_avatar_is_the_module_record", ReferenceEquals(presence.LastSitAvatar, avatar));
        run.Flag("sit_agent_matches_bot", presence.LastSitAgentId == botId);
        run.Flag("sit_part_matches_order", presence.LastSitPartId == part);
        run.Flag("sit_offset_zero", presence.LastSitOffset == Vector3.Zero);
        run.Num("sit_offset_x", (int)presence.LastSitOffset.X);
        run.Num("sit_offset_y", (int)presence.LastSitOffset.Y);
        run.Num("sit_offset_z", (int)presence.LastSitOffset.Z);
    }

    /// <summary>
    /// The touch one order recorded, under <c>touch</c>: the part the module
    /// passed the avatar (388) and the answer the avatar's own method gave,
    /// which is what `Touch` returns (388) and what the door then drops. The
    /// part's script mask, the root fallback and the grab events are
    /// `NPCAvatar.cs` 170-194, which is not compiled here, so they are cited and
    /// not recorded.
    /// </summary>
    static void AppendBotTouchVerdicts(CreateRun run, NPCAvatar avatar, UUID part)
    {
        List<NpcTouchCall> touches = avatar?.Touches ?? new List<NpcTouchCall>();
        for (int index = 0; index < touches.Count; index++)
        {
            run.Flag($"touch{index}_part_matches_order", touches[index].ObjectID == part);
            run.Flag($"touch{index}_answer", touches[index].Answer);
        }
    }

    /// <summary>
    /// A bot and its owner in a fresh doubled region: the owner seated the way a
    /// viewer login seats one, because `CreateBot` clones the owner's appearance
    /// (507-514), and one admitted bot through the `bot*` door.
    /// </summary>
    static (BotWorld World, UUID Bot, UUID Owner, NPCAvatar Avatar, ScenePresence Presence)
        BotActionsScene(string first = "Probe", string last = "Bot")
    {
        var world = NewBotWorld();
        UUID owner = UUID.Random();
        SeatOwner(world.Scene, owner, "owner-look");
        UUID bot = CreateOne(world, owner);
        return (world, bot, owner, BotAvatar(world, bot), world.Scene.GetScenePresence(bot));
    }

    /// <summary>
    /// The Q636 scenarios. Each runs one of the five pinned `BotManager` doors
    /// over the doubled region and records what it decided. The five doors share
    /// one gate (`GetBotWithPermission`, 276-282, over `CheckPermissions`,
    /// 451-467 and its private half 482-486), so the gate scenarios are repeated
    /// per door on purpose: a port that lifted the gate into one helper and
    /// dropped it from the touch would pass a shared gate test and fail its own.
    ///
    /// The touch is the one door with no scene read (1488-1493), which is why
    /// `touch-without-presence` answers where `sit-without-presence` and
    /// `stand-without-presence` do not: the module's own two-stage gate
    /// (333-336, 368-371) is the scene's, and the avatar's dictionary is not.
    /// </summary>
    static List<(string Id, Action<CreateRun> Run)> BotActionsScenarios() => new()
    {
        // --- chat: BotManager.BotChat 1411-1447 -------------------------------

        // The Say case (1424-1426) over the four-argument `NPCModule.Say`
        // (299-312). The five counters say the chat door left the instant
        // messages, the sit, the stand and the touch alone.
        ("chat-say-owner", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.BotChat(bot, 0, "hello", ChatTypeEnum.Say, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
            }
            finally
            {
                world.Close();
            }
        }),

        // The Whisper (1421-1423) and Shout (1427-1429) cases, each with a
        // channel the pin passes through whatever it is (305, 320, 355).
        ("chat-whisper-owner", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.BotChat(bot, 3, "quiet", ChatTypeEnum.Whisper, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
            }
            finally
            {
                world.Close();
            }
        }),

        ("chat-shout-owner", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.BotChat(bot, 7, "loud", ChatTypeEnum.Shout, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
            }
            finally
            {
                world.Close();
            }
        }),

        // A negative channel reaches the avatar unchanged: the switch does not
        // test it (1419-1429) and neither does the module (305).
        ("chat-negative-channel", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.BotChat(bot, -3, "hello", ChatTypeEnum.Say, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
            }
            finally
            {
                world.Close();
            }
        }),

        // The text is passed whole. Both halves of the line are recorded: the
        // text as escaped and its UTF-8 byte length, so a port that trimmed,
        // folded or re-encoded it fails on the length even where the escapes
        // look alike.
        ("chat-text-verbatim", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.BotChat(
                    bot, 0, "  hello   world  ", ChatTypeEnum.Say, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
            }
            finally
            {
                world.Close();
            }
        }),

        ("chat-text-non-ascii", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.BotChat(bot, 0, "café ✓ — ü", ChatTypeEnum.Say, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
            }
            finally
            {
                world.Close();
            }
        }),

        // An empty text still runs the module (303-307); the drop at
        // `NPCAvatar.cs` 261-262 is the avatar's own and is not compiled here.
        ("chat-empty-text", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.BotChat(bot, 0, "", ChatTypeEnum.Say, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
            }
            finally
            {
                world.Close();
            }
        }),

        // The gate's three refusals, one per door's caller. A stranger
        // (`CheckPermissions`, 482-486) is refused with the record and the avatar
        // both present, which is what makes the zero chat count evidence.
        ("chat-stranger", run =>
        {
            var (world, bot, _, avatar, presence) = BotActionsScene();
            try
            {
                UUID stranger = UUID.Random();
                Probe(() => world.Bots.BotChat(bot, 0, "hello", ChatTypeEnum.Say, stranger));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
                run.Flag("caller_is_not_the_owner", stranger != world.Npc.GetOwner(bot));
            }
            finally
            {
                world.Close();
            }
        }),

        // A nil caller passes (484): the pin treats UUID.Zero as "anyone".
        ("chat-nil-caller", run =>
        {
            var (world, bot, _, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.BotChat(bot, 0, "hello", ChatTypeEnum.Say, UUID.Zero));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
            }
            finally
            {
                world.Close();
            }
        }),

        // The bot ordering itself passes (458-459), before the owner test.
        ("chat-self-caller", run =>
        {
            var (world, bot, _, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.BotChat(bot, 0, "hello", ChatTypeEnum.Say, bot));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
            }
            finally
            {
                world.Close();
            }
        }),

        // An id the session never held: `GetBot` (267-274) answers null and the
        // gate stops at 279, before the module's dictionary is read.
        ("chat-unknown-bot", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID ghost = UUID.Random();
                Probe(() => world.Bots.BotChat(ghost, 0, "hello", ChatTypeEnum.Say, owner));
                AppendBotActionVerdicts(run, world, ghost, BotAvatar(world, ghost), null);
            }
            finally
            {
                world.Close();
            }
        }),

        // The bot removed between the order and the frame: `RemoveBot` (558-574)
        // drops the session record and deletes the module's, so the gate stops at
        // 279 and the chat never reaches the avatar.
        ("chat-after-remove", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.RemoveBot(bot, owner));
                Probe(() => world.Bots.BotChat(bot, 0, "hello", ChatTypeEnum.Say, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
            }
            finally
            {
                world.Close();
            }
        }),

        // `ChatTypeEnum.Broadcast` (255) has no case in the switch (1419-1446),
        // which has no `default` either: the order runs, the gate passes and
        // nothing is said. The broadcast route the avatar owns
        // (`NPCAvatar.cs` 158-161) is not reached from this door.
        ("chat-broadcast-has-no-case", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.BotChat(bot, 0, "hello", ChatTypeEnum.Broadcast, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
            }
            finally
            {
                world.Close();
            }
        }),

        // The other unlisted members take the same road: `DebugChannel` (6) and
        // `Direct` (9) are neither of the four cases.
        ("chat-other-types-have-no-case", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.BotChat(bot, 0, "hello", ChatTypeEnum.DebugChannel, owner));
                Probe(() => world.Bots.BotChat(bot, 0, "hello", ChatTypeEnum.Direct, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
            }
            finally
            {
                world.Close();
            }
        }),

        // The typing branch (1430-1445) raises a broadcast and says nothing to
        // the module: the chat counter stays at zero while the broadcast counter
        // leaves one, and the sender is null because 1444 passes null.
        ("chat-typing-start", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.BotChat(bot, 2, "typing", ChatTypeEnum.StartTyping, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
                AppendBotBroadcastVerdicts(run, world, bot);
            }
            finally
            {
                world.Close();
            }
        }),

        ("chat-typing-stop", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.BotChat(bot, 2, "done", ChatTypeEnum.StopTyping, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
                AppendBotBroadcastVerdicts(run, world, bot);
            }
            finally
            {
                world.Close();
            }
        }),

        // The same branch with the presence gone: `GetBotSP` (319) answers null,
        // so 1442-1443 leaves the pose at its default and `GetBotName` (587)
        // answers empty. The broadcast still runs, because the gate reads the
        // session record and the scene, not the presence.
        ("chat-typing-without-presence", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                world.Scene.RemoveClient(bot, false);
                Probe(() => world.Bots.BotChat(bot, 2, "typing", ChatTypeEnum.StartTyping, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
                AppendBotBroadcastVerdicts(run, world, bot);
            }
            finally
            {
                world.Close();
            }
        }),

        // Two bots, two owners: each order is refused for the other's bot, which
        // is what separates the per-bot gate from a session-wide one.
        ("chat-owner-per-bot", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID otherOwner = UUID.Random();
                SeatOwner(world.Scene, otherOwner, "other-look");
                UUID second = CreateOne(world, otherOwner);
                NPCAvatar firstAvatar = BotAvatar(world, bot);
                NPCAvatar secondAvatar = BotAvatar(world, second);
                Probe(() => world.Bots.BotChat(bot, 0, "mine", ChatTypeEnum.Say, owner));
                Probe(() => world.Bots.BotChat(second, 0, "theirs", ChatTypeEnum.Say, otherOwner));
                Probe(() => world.Bots.BotChat(bot, 0, "crossed", ChatTypeEnum.Say, otherOwner));
                Probe(() => world.Bots.BotChat(second, 0, "crossed", ChatTypeEnum.Say, owner));
                run.Num("first_chats", firstAvatar?.Chats.Count ?? 0);
                run.Num("second_chats", secondAvatar?.Chats.Count ?? 0);
                run.Set("first_text", Escape(firstAvatar?.Chats.Count > 0 ? firstAvatar.Chats[0].Text : ""));
                run.Set("second_text", Escape(secondAvatar?.Chats.Count > 0 ? secondAvatar.Chats[0].Text : ""));
                run.Flag("first_owner_is_the_first", world.Npc.GetOwner(bot) == owner);
                run.Flag("second_owner_is_the_second", world.Npc.GetOwner(second) == otherOwner);
                run.Num("bots_recorded", BotDataCount(world.Bots));
            }
            finally
            {
                world.Close();
            }
        }),

        // --- instant message: BotManager.SendInstantMessageForBot 1449-1467 ---

        // The twelve arguments 1457-1461 passes, and the trigger at 1463. The
        // name is `GetBotName`'s (582-588), which reads the presence, so it is
        // the presence's own name and not the record's.
        ("im-owner", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                UUID target = UUID.Random();
                Probe(() => world.Bots.SendInstantMessageForBot(bot, target, "hello", owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotInstantMessageVerdicts(run, world, bot, target);
            }
            finally
            {
                world.Close();
            }
        }),

        // The target is never looked up: an id nobody in the region holds is
        // still sent to (1457-1463), and so is a nil one. Whether the receiver
        // can route it is `InstantMessageModule.OnInstantMessage`'s question
        // (141-190), which is not this door's.
        ("im-target-absent", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                UUID absent = UUID.Random();
                Probe(() => world.Bots.SendInstantMessageForBot(bot, absent, "hello", owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotInstantMessageVerdicts(run, world, bot, absent);
                run.Flag("target_has_no_presence", world.Scene.GetScenePresence(absent) is null);
            }
            finally
            {
                world.Close();
            }
        }),

        ("im-target-nil", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.SendInstantMessageForBot(bot, UUID.Zero, "hello", owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotInstantMessageVerdicts(run, world, bot, UUID.Zero);
            }
            finally
            {
                world.Close();
            }
        }),

        // Two orders, two drawn session ids (1460): the ids differ and the
        // messages do, while the bot, the name and the dialog do not.
        ("im-two-orders", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                UUID target = UUID.Random();
                Probe(() => world.Bots.SendInstantMessageForBot(bot, target, "first", owner));
                Probe(() => world.Bots.SendInstantMessageForBot(bot, target, "second", owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotInstantMessageVerdicts(run, world, bot, target);
                run.Flag("im0_message_differs",
                    world.Scene.Events.InstantMessages[0].Message
                    != world.Scene.Events.InstantMessages[1].Message);
            }
            finally
            {
                world.Close();
            }
        }),

        // The text reaches the message whole, escapes and all.
        ("im-text-non-ascii", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                UUID target = UUID.Random();
                Probe(() => world.Bots.SendInstantMessageForBot(
                    bot, target, "café ✓ — ü", owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotInstantMessageVerdicts(run, world, bot, target);
            }
            finally
            {
                world.Close();
            }
        }),

        ("im-stranger", run =>
        {
            var (world, bot, _, avatar, presence) = BotActionsScene();
            try
            {
                UUID stranger = UUID.Random();
                UUID target = UUID.Random();
                Probe(() => world.Bots.SendInstantMessageForBot(bot, target, "hello", stranger));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotInstantMessageVerdicts(run, world, bot, target);
            }
            finally
            {
                world.Close();
            }
        }),

        ("im-nil-caller", run =>
        {
            var (world, bot, _, avatar, presence) = BotActionsScene();
            try
            {
                UUID target = UUID.Random();
                Probe(() => world.Bots.SendInstantMessageForBot(bot, target, "hello", UUID.Zero));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotInstantMessageVerdicts(run, world, bot, target);
            }
            finally
            {
                world.Close();
            }
        }),

        ("im-unknown-bot", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID ghost = UUID.Random();
                Probe(() => world.Bots.SendInstantMessageForBot(ghost, UUID.Random(), "hello", owner));
                AppendBotActionVerdicts(run, world, ghost, BotAvatar(world, ghost), null);
                AppendBotInstantMessageVerdicts(run, world, ghost, UUID.Zero);
            }
            finally
            {
                world.Close();
            }
        }),

        ("im-after-remove", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                UUID target = UUID.Random();
                Probe(() => world.Bots.RemoveBot(bot, owner));
                Probe(() => world.Bots.SendInstantMessageForBot(bot, target, "hello", owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotInstantMessageVerdicts(run, world, bot, target);
            }
            finally
            {
                world.Close();
            }
        }),

        // The name the message carries is the presence's, and when the presence
        // is gone it is empty (587) — the one field of the message a port can get
        // wrong without changing any id. The message is still raised.
        ("im-name-empty-without-presence", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                string withName = world.Bots.GetBotName(bot);
                world.Scene.RemoveClient(bot, false);
                UUID target = UUID.Random();
                Probe(() => world.Bots.SendInstantMessageForBot(bot, target, "hello", owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotInstantMessageVerdicts(run, world, bot, target);
                run.Flag("name_was_the_presence_before", withName.Length > 0);
            }
            finally
            {
                world.Close();
            }
        }),

        // --- sit: BotManager.SitBotOnObject 1470-1477 -------------------------

        // The module's `Sit` (329-346) over the seated bot: both of its tests
        // pass (333, 336) and the presence takes the four arguments 338 hands it.
        ("sit-owner", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                UUID part = UUID.Random();
                Probe(() => world.Bots.SitBotOnObject(bot, part, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotSitVerdicts(run, presence, avatar, bot, part);
            }
            finally
            {
                world.Close();
            }
        }),

        // The part is passed through whatever it is: the door does not look it up
        // (1476) and neither does the module (329-346). The doubled scene holds no
        // part at all here, which is the point — the sit still runs, and what the
        // pin's scene then does with an unscripted part, a full one or a part in
        // another parcel is `ScenePresence.HandleAgentRequestSit`'s, which is not
        // compiled into this oracle.
        ("sit-part-is-not-looked-up", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                UUID part = UUID.Random();
                run.Num("scene_object_parts", world.Scene.ObjectParts.Count);
                Probe(() => world.Bots.SitBotOnObject(bot, part, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotSitVerdicts(run, presence, avatar, bot, part);
            }
            finally
            {
                world.Close();
            }
        }),

        // The module's second test failing while its first passes: the record is
        // there, the presence is not, and the sit does not run (336).
        ("sit-without-presence", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                UUID part = UUID.Random();
                world.Scene.RemoveClient(bot, false);
                Probe(() => world.Bots.SitBotOnObject(bot, part, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotSitVerdicts(run, presence, avatar, bot, part);
            }
            finally
            {
                world.Close();
            }
        }),

        ("sit-stranger", run =>
        {
            var (world, bot, _, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.SitBotOnObject(bot, UUID.Random(), UUID.Random()));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotSitVerdicts(run, presence, avatar, bot, UUID.Zero);
            }
            finally
            {
                world.Close();
            }
        }),

        ("sit-unknown-bot", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID ghost = UUID.Random();
                Probe(() => world.Bots.SitBotOnObject(ghost, UUID.Random(), owner));
                AppendBotActionVerdicts(run, world, ghost, BotAvatar(world, ghost), null);
            }
            finally
            {
                world.Close();
            }
        }),

        ("sit-after-remove", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.RemoveBot(bot, owner));
                Probe(() => world.Bots.SitBotOnObject(bot, UUID.Random(), owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotSitVerdicts(run, presence, avatar, bot, UUID.Zero);
            }
            finally
            {
                world.Close();
            }
        }),

        // --- stand: BotManager.StandBotUp 1479-1486 ---------------------------

        // The module's `Stand` (364-381) over the seated bot: the same two tests
        // (368, 371) and the presence's own `StandUp` (373).
        ("stand-owner", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.StandBotUp(bot, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
            }
            finally
            {
                world.Close();
            }
        }),

        // Seated, then stood: the two counters are each other's evidence, and
        // neither the door nor the module tests the pose (1479-1486, 364-381), so
        // the stand runs on a bot that was seated a moment before and on one that
        // never was alike. What `ScenePresence.StandUp` does to an unseated
        // presence is not compiled here.
        ("stand-after-sit", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                UUID part = UUID.Random();
                Probe(() => world.Bots.SitBotOnObject(bot, part, owner));
                Probe(() => world.Bots.StandBotUp(bot, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotSitVerdicts(run, presence, avatar, bot, part);
            }
            finally
            {
                world.Close();
            }
        }),

        ("stand-without-presence", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                world.Scene.RemoveClient(bot, false);
                Probe(() => world.Bots.StandBotUp(bot, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
            }
            finally
            {
                world.Close();
            }
        }),

        ("stand-stranger", run =>
        {
            var (world, bot, _, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.StandBotUp(bot, UUID.Random()));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
            }
            finally
            {
                world.Close();
            }
        }),

        ("stand-unknown-bot", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID ghost = UUID.Random();
                Probe(() => world.Bots.StandBotUp(ghost, owner));
                AppendBotActionVerdicts(run, world, ghost, BotAvatar(world, ghost), null);
            }
            finally
            {
                world.Close();
            }
        }),

        ("stand-after-remove", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.RemoveBot(bot, owner));
                Probe(() => world.Bots.StandBotUp(bot, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
            }
            finally
            {
                world.Close();
            }
        }),

        // --- touch: BotManager.BotTouchObject 1488-1493 -----------------------

        // The one door with no scene read: the gate is the session record and
        // the permission (1490-1491) and nothing else, so the touch reaches the
        // module (383-392) and the avatar (168-194, cited) with the part the
        // order named.
        ("touch-owner", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                UUID part = UUID.Random();
                Probe(() => world.Bots.BotTouchObject(bot, part, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotTouchVerdicts(run, avatar, part);
            }
            finally
            {
                world.Close();
            }
        }),

        // The answer the avatar's method gives is the module's answer (388) and
        // the door drops it (1492), so the recording reads the module directly
        // here: a stub that answers true makes the module answer true, and one
        // that ignores the dictionary never reaches the avatar at all.
        ("touch-answer-is-the-avatar-answer", run =>
        {
            var (world, bot, owner, avatar, _) = BotActionsScene();
            try
            {
                UUID part = UUID.Random();
                avatar.TouchAnswer = true;
                bool answer = false;
                Probe(() => answer = world.Npc.Touch(bot, part));
                run.Flag("module_answer_is_the_avatar_answer", answer == avatar.TouchAnswer);
                run.Num("touch_calls", avatar?.Touches.Count ?? 0);
                AppendBotTouchVerdicts(run, avatar, part);
            }
            finally
            {
                world.Close();
            }
        }),

        // The same door with the presence gone. The sit and the stand both stop
        // at the module's presence test; the touch does not, because it never
        // reads the scene.
        ("touch-without-presence", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                UUID part = UUID.Random();
                world.Scene.RemoveClient(bot, false);
                Probe(() => world.Bots.BotTouchObject(bot, part, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotTouchVerdicts(run, avatar, part);
            }
            finally
            {
                world.Close();
            }
        }),

        ("touch-stranger", run =>
        {
            var (world, bot, _, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.BotTouchObject(bot, UUID.Random(), UUID.Random()));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotTouchVerdicts(run, avatar, UUID.Zero);
            }
            finally
            {
                world.Close();
            }
        }),

        ("touch-nil-caller", run =>
        {
            var (world, bot, _, avatar, presence) = BotActionsScene();
            try
            {
                UUID part = UUID.Random();
                Probe(() => world.Bots.BotTouchObject(bot, part, UUID.Zero));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotTouchVerdicts(run, avatar, part);
            }
            finally
            {
                world.Close();
            }
        }),

        ("touch-unknown-bot", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID ghost = UUID.Random();
                Probe(() => world.Bots.BotTouchObject(ghost, UUID.Random(), owner));
                AppendBotActionVerdicts(run, world, ghost, BotAvatar(world, ghost), null);
            }
            finally
            {
                world.Close();
            }
        }),

        ("touch-after-remove", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.RemoveBot(bot, owner));
                Probe(() => world.Bots.BotTouchObject(bot, UUID.Random(), owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotTouchVerdicts(run, avatar, UUID.Zero);
            }
            finally
            {
                world.Close();
            }
        }),

        // The module's own dictionary test failing: an id the module never held
        // answers false (390) without reaching any avatar, which is the gate
        // `touchable` in `npc.rs` coarsens and the grab delivery then answers.
        ("touch-module-unknown-agent", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                UUID ghost = UUID.Random();
                bool answer = true;
                Probe(() => answer = world.Npc.Touch(ghost, UUID.Random()));
                run.Flag("module_answer_is_false", !answer);
                run.Num("avatar_touch_calls", avatar?.Touches.Count ?? 0);
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
            }
            finally
            {
                world.Close();
            }
        }),

        // The five doors over one bot in one world: the counters are each other's
        // evidence, because a port that wired the chat door to the touch or the
        // sit to the stand would show here and nowhere else.
        ("all-five-over-one-bot", run =>
        {
            var (world, bot, owner, avatar, presence) = BotActionsScene();
            try
            {
                UUID part = UUID.Random();
                UUID target = UUID.Random();
                Probe(() => world.Bots.BotChat(bot, 0, "hello", ChatTypeEnum.Say, owner));
                Probe(() => world.Bots.SendInstantMessageForBot(bot, target, "hello", owner));
                Probe(() => world.Bots.SitBotOnObject(bot, part, owner));
                Probe(() => world.Bots.StandBotUp(bot, owner));
                Probe(() => world.Bots.BotTouchObject(bot, part, owner));
                AppendBotActionVerdicts(run, world, bot, avatar, presence);
                AppendBotChatVerdicts(run, avatar);
                AppendBotInstantMessageVerdicts(run, world, bot, target);
                AppendBotSitVerdicts(run, presence, avatar, bot, part);
                AppendBotTouchVerdicts(run, avatar, part);
            }
            finally
            {
                world.Close();
            }
        }),
    };

    /// <summary>
    /// The Q636 fixture's text: the stack, the doubled world, the senders, and
    /// one block per scenario. The sender line names the five `BotManager` doors
    /// and the six `NPCModule` methods they run; `BotManager.cs` and
    /// `NPCModule.cs` are both compiled from the pin, and `NPCAvatar.cs`,
    /// `ScenePresence.cs` and `Scene.cs` are not, so the block records what the
    /// two compiled files decided and what they handed the doubles, and cites the
    /// rest. docs/found/Q636.md names which is which.
    /// </summary>
    static string RenderBotActions(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/IBotManager.cs\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/INPCModule.cs\n");
        text.Append("source Source/OpenSim.Framework/ChatTypeEnum.cs\n");
        text.Append("doubles Scene ScenePresence NPCAvatar AuthenticateHandler AvatarAppearance IAttachmentsModule IAvatarFactoryModule KillObserver CallLog PhysicsActor StubPhysicsActor SceneObjectPart SceneObjectGroup EntityIntersection scriptEvents EventManager MainConsole ICommandConsole BotPersistenceManager IScriptModule IAvatarService AvatarData StubAvatarService StubConsole ITerrainChannel StubTerrain GridInstantMessage OSChatMessage IScene\n");
        text.Append("sender BotManager.BotChat BotManager.SendInstantMessageForBot BotManager.SitBotOnObject BotManager.StandBotUp BotManager.BotTouchObject NPCModule.Say NPCModule.Whisper NPCModule.Shout NPCModule.Sit NPCModule.Stand NPCModule.Touch\n");
        text.Append("module-section [NPC]\n");
        foreach ((string id, Action<CreateRun> run) in BotActionsScenarios())
        {
            var verdicts = new CreateRun();
            run(verdicts);
            text.Append("scenario ").Append(id).Append('\n');
            foreach (string line in verdicts.Lines)
                text.Append(line).Append('\n');
        }
        return text.ToString();
    }

    // --- Q637 (P5.47a): the bot animation and profile doors -------------------

    /// <summary>
    /// The four values `BotManager.GetBotProfile` (1565-1588) answers through its
    /// `out` parameters. The pin writes the three empty strings and the zero id
    /// into them at 1568-1569, before its first return, so they are never null
    /// and a read that answers false still leaves the initials.
    /// </summary>
    struct BotProfileOuts
    {
        public string About;
        public string Email;
        public UUID Image;
        public string Url;
    }

    /// <summary>
    /// One read through the pinned `GetBotProfile`. The outs are filled with
    /// sentinels before the call, so the initials 1568-1569 writes are a
    /// measurement and not the C# default: a door that returned before writing
    /// them would leave `untouched` and a random id where the pin leaves the
    /// empty string and the zero id.
    /// </summary>
    static BotProfileOuts ReadBotProfile(BotManager bots, UUID botId, out bool answered)
    {
        var outs = new BotProfileOuts
        {
            About = "untouched",
            Email = "untouched",
            Image = UUID.Random(),
            Url = "untouched",
        };
        answered = bots.GetBotProfile(botId, out outs.About, out outs.Email, out outs.Image, out outs.Url);
        return outs;
    }

    /// <summary>
    /// What the two animation doors left on the presence's animator, under
    /// `anim`: the two counts, and for every call the id it carried against the
    /// id the order named and — for an add — the host the order named, which is
    /// the second argument the pin passes at 1523 under the name `objectID`
    /// (`ScenePresenceAnimator.cs` 81). For a remove the flag is recorded too:
    /// the pin passes the literal `false` at 1534 and its own doc (117-121) says
    /// `false` resets the default animation to `STAND` where `true` would remove
    /// it entirely, so a port passing `true` changes what a viewer is sent.
    ///
    /// The three arrays are what the scenario **expects the animator to hold**
    /// afterwards and not what the order asked for, so a scenario whose door is
    /// refused at the gate (1518, 1529), whose presence is gone (1520, 1532) or
    /// whose presence is a child (82-83, 123-124) passes empty arrays and
    /// `anim_added_all_in_order` then reads true beside `anim_added_calls 0`. The
    /// four state lines say why the count is zero, and a port that added anyway
    /// fails the count.
    ///
    /// The real animator's child guard (82-83, 123-124) is in the double
    /// (`BotStubs.cs`), and the presence is read after the door ran rather than
    /// held from before it: `GetBotSP` (317-321) resolves through the scene's own
    /// presence list, and a scenario that removed the presence must record what
    /// the scene then answers.
    /// </summary>
    static void AppendBotAnimationVerdicts(
        CreateRun run, BotWorld world, UUID botId,
        UUID[] expected, UUID[] expectedHosts, UUID[] expectedRemoved)
    {
        ScenePresence presence = world.Scene.GetScenePresence(botId);
        run.Flag("presence_is_child", presence?.IsChildAgent == true);
        ScenePresenceAnimator animator = presence?.Animator;
        List<UUID> added = animator?.Added ?? new List<UUID>();
        List<UUID> removed = animator?.Removed ?? new List<UUID>();
        run.Num("anim_added_calls", added.Count);
        run.Num("anim_removed_calls", removed.Count);
        bool addedAll = added.Count == expected.Length;
        bool removedAll = removed.Count == expectedRemoved.Length;
        for (int index = 0; index < added.Count; index++)
        {
            if (index >= expected.Length)
            {
                addedAll = false;
                continue;
            }
            run.Flag($"anim_added{index}_is_the_order_id", added[index] == expected[index]);
            run.Flag(
                $"anim_added{index}_host_is_the_order_host",
                animator.AddHosts[index] == expectedHosts[index]);
            addedAll &= added[index] == expected[index]
                && animator.AddHosts[index] == expectedHosts[index];
        }
        for (int index = 0; index < removed.Count; index++)
        {
            if (index >= expectedRemoved.Length)
            {
                removedAll = false;
                continue;
            }
            run.Flag($"anim_removed{index}_is_the_order_id", removed[index] == expectedRemoved[index]);
            run.Flag($"anim_removed{index}_reset_is_false", !animator.RemoveResetFlags[index]);
            removedAll &= removed[index] == expectedRemoved[index]
                && !animator.RemoveResetFlags[index];
        }
        run.Flag("anim_added_all_in_order", addedAll);
        run.Flag("anim_removed_all_in_order", removedAll);
        if (added.Count > 0)
            run.Flag("anim_host_differs_from_the_anim_id", animator.AddHosts[0] != added[0]);
    }

    /// <summary>
    /// What one profile door left and what a read then answered, under `profile`
    /// and `data` and `npc`. The read's four outs are compared against what the
    /// scenario asked the write for, and each of the two stores the pin reads is
    /// read beside it: the session's `BotData` fields (69-72) under `data`, and
    /// the module's `INPC` pair under `npc`. `record_and_npc_agree_on_about` and
    /// `..._on_image` are the pair that tells the two apart, because
    /// `GetBotProfile` lets the NPC's two win over the record's at 1585-1586
    /// without testing them, so a record holding a text and an NPC holding an
    /// empty one answers empty and the two disagree.
    ///
    /// `npc_about_length` is the door's pass-through and not the cap. The cut to
    /// the first 255 code units is `NPCAvatar.profileAbout`'s setter
    /// (`NPCAvatar.cs` 101-111), `NPCAvatar.cs` is not compiled here, and the
    /// double's property has no setter body, so `profile-about-past-255-is-passed-
    /// whole` records the whole text the door handed over and the cut is cited in
    /// the fixture README and pinned by Ferroan's own test.
    /// </summary>
    static void AppendBotProfileVerdicts(
        CreateRun run, BotWorld world, UUID botId, bool answered, BotProfileOuts outs,
        string about, string email, UUID image, string url)
    {
        run.Flag("profile_returns", answered);
        run.Flag("profile_about_matches_order", outs.About == about);
        run.Flag("profile_email_matches_order", outs.Email == email);
        run.Flag("profile_image_matches_order", outs.Image == image);
        run.Flag("profile_url_matches_order", outs.Url == url);
        run.Flag("profile_about_is_empty", outs.About.Length == 0);
        run.Flag("profile_email_is_empty", outs.Email.Length == 0);
        run.Flag("profile_url_is_empty", outs.Url.Length == 0);
        run.Flag("profile_image_is_zero", outs.Image == UUID.Zero);
        run.Num("profile_about_length", outs.About.Length);

        object data = BotDataOf(world.Bots, botId);
        bool hasData = data is not null;
        run.Flag("data_about_matches_order", hasData && (string)BotDataField(data, "AboutText") == about);
        run.Flag("data_email_matches_order", hasData && (string)BotDataField(data, "Email") == email);
        run.Flag("data_image_matches_order", hasData && BotDataUuid(data, "ImageID") == image);
        run.Flag("data_url_matches_order", hasData && (string)BotDataField(data, "ProfileURL") == url);
        run.Num("data_about_length", hasData ? ((string)BotDataField(data, "AboutText")).Length : -1);

        NPCAvatar avatar = BotAvatar(world, botId);
        bool hasNpc = avatar is not null;
        run.Flag("npc_about_matches_order", hasNpc && avatar.profileAbout == about);
        run.Flag("npc_image_matches_order", hasNpc && avatar.profileImage == image);
        run.Flag("npc_about_is_empty", hasNpc && avatar.profileAbout.Length == 0);
        run.Flag("npc_image_is_zero", hasNpc && avatar.profileImage == UUID.Zero);
        run.Num("npc_about_length", hasNpc ? avatar.profileAbout.Length : -1);
        run.Flag("record_and_npc_agree_on_about",
            hasData && hasNpc && (string)BotDataField(data, "AboutText") == avatar.profileAbout);
        run.Flag("record_and_npc_agree_on_image",
            hasData && hasNpc && BotDataUuid(data, "ImageID") == avatar.profileImage);
    }

    /// <summary>
    /// The Q637 scenarios: the pinned `BotManager`'s two animation doors
    /// (1515-1524, 1526-1537) and its two profile doors (1541-1563,
    /// 1565-1588) over the doubled region.
    ///
    /// The give is not here. `IBotManager.cs` declares no give door, nothing in
    /// the pin calls `NPCAvatar.GiveMoney` (163-166), and `NPCAvatar.cs` is not
    /// compiled into this oracle, so no recording can witness it; Ferroan's door
    /// and its five arguments are cited in
    /// `crates/ferroan-scene/src/frame/scene_bot_give_anim_profile.rs` and pinned
    /// by `the_bot_give_raises_the_transfer_the_avatar_would_raise` there.
    ///
    /// The two profile families are asymmetric on purpose and the fixture says
    /// so: `SetBotProfile` gates at 1543-1544 through `GetBotWithPermission`
    /// while `GetBotProfile` reads `GetBot` (1570) and takes no caller at all,
    /// so `profile-read-stranger-caller` reads a profile `profile-write-stranger`
    /// could not write. That is the pin's own asymmetry and is reproduced.
    /// </summary>
    static List<(string Id, Action<CreateRun> Run)> BotAnimProfileScenarios() => new()
    {
        // --- animation: BotManager.StartBotAnimation 1515-1524 -----------------

        // The owner's start over a seated bot: the gate admits (1518), `GetBotSP`
        // (317-321) resolves the presence and 1523 hands the animator the two
        // ids the order named. The animation name (1515) is declared and never
        // read, so no line records it.
        ("anim-start-owner", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID anim = UUID.Random();
                UUID host = UUID.Random();
                Probe(() => world.Bots.StartBotAnimation(bot, anim, "walk", host, owner));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new[] { anim }, new[] { host }, new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        // Two animations in call order: the list keeps the order the door made
        // them in, so a port that added only the last, or swapped the two, fails
        // `anim_added0_is_the_order_id` and `anim_added1_is_the_order_id`.
        ("anim-start-two-animations", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID first = UUID.Random();
                UUID second = UUID.Random();
                UUID host = UUID.Random();
                Probe(() => world.Bots.StartBotAnimation(bot, first, "walk", host, owner));
                Probe(() => world.Bots.StartBotAnimation(bot, second, "sit", host, owner));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(
                    run, world, bot, new[] { first, second }, new[] { host, host }, new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        // A nil host reaches the animator: 1523 passes `hostID` through whatever
        // it is and the door tests neither it nor the animation id.
        ("anim-start-host-is-zero", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID anim = UUID.Random();
                Probe(() => world.Bots.StartBotAnimation(bot, anim, "walk", UUID.Zero, owner));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new[] { anim }, new[] { UUID.Zero }, new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        ("anim-start-anim-id-is-zero", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID host = UUID.Random();
                Probe(() => world.Bots.StartBotAnimation(bot, UUID.Zero, "walk", host, owner));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new[] { UUID.Zero }, new[] { host }, new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        // `GetBotSP` answering null (1520-1522): the door returns without adding
        // anything, and the presence list is what says so. Ferroan's door answers
        // `true` here — the door ran — and the animator stays empty, which is the
        // same outcome read two ways.
        ("anim-start-without-presence", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                world.Scene.RemoveClient(bot, false);
                Probe(() => world.Bots.StartBotAnimation(bot, UUID.Random(), "walk", UUID.Random(), owner));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new UUID[0], new UUID[0], new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        // The animator's own guard: a child presence adds nothing
        // (ScenePresenceAnimator.cs 82-83), and the door above it does not test
        // the child flag. The double carries the guard, so this block records the
        // drop and Ferroan's `Body::add_bot_animation` is measured against it.
        ("anim-start-child-presence", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                world.Scene.GetScenePresence(bot).IsChildAgent = true;
                Probe(() => world.Bots.StartBotAnimation(bot, UUID.Random(), "walk", UUID.Random(), owner));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new UUID[0], new UUID[0], new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        // The gate's refusal, the two admissions and the two unknowns, each
        // repeated per door because each door runs its own gate (1518, 1529).
        ("anim-start-stranger", run =>
        {
            var (world, bot, _, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.StartBotAnimation(bot, UUID.Random(), "walk", UUID.Random(), UUID.Random()));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new UUID[0], new UUID[0], new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        ("anim-start-nil-caller", run =>
        {
            var (world, bot, _, _, _) = BotActionsScene();
            try
            {
                UUID anim = UUID.Random();
                UUID host = UUID.Random();
                Probe(() => world.Bots.StartBotAnimation(bot, anim, "walk", host, UUID.Zero));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new[] { anim }, new[] { host }, new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        ("anim-start-unknown-bot", run =>
        {
            var (world, _, owner, _, _) = BotActionsScene();
            try
            {
                UUID ghost = UUID.Random();
                Probe(() => world.Bots.StartBotAnimation(ghost, UUID.Random(), "walk", UUID.Random(), owner));
                AppendBotGateVerdicts(run, world, ghost);
                AppendBotAnimationVerdicts(run, world, ghost, new UUID[0], new UUID[0], new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        // The gate refuses before any scene read (1518-1519), so a removed bot
        // adds nothing whatever its presence still is.
        ("anim-start-after-remove", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.RemoveBot(bot, owner));
                Probe(() => world.Bots.StartBotAnimation(bot, UUID.Random(), "walk", UUID.Random(), owner));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new UUID[0], new UUID[0], new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        // --- animation: BotManager.StopBotAnimation 1526-1537 ------------------

        // Started, then stopped: the two counts are each other's evidence, and
        // the flag is the pin's literal `false` (1534).
        ("anim-stop-owner", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID anim = UUID.Random();
                UUID host = UUID.Random();
                Probe(() => world.Bots.StartBotAnimation(bot, anim, "walk", host, owner));
                Probe(() => world.Bots.StopBotAnimation(bot, anim, "walk", owner));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new[] { anim }, new[] { host }, new[] { anim });
            }
            finally
            {
                world.Close();
            }
        }),

        // The stop does not test the animator's set: stopping an animation never
        // started still reaches `RemoveAnimation` (1534), and the pin's own set
        // then answers false at 137 so nothing is sent. What is recorded here is
        // the door's half.
        ("anim-stop-without-start", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID anim = UUID.Random();
                Probe(() => world.Bots.StopBotAnimation(bot, anim, "walk", owner));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new UUID[0], new UUID[0], new[] { anim });
            }
            finally
            {
                world.Close();
            }
        }),

        ("anim-stop-without-presence", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                world.Scene.RemoveClient(bot, false);
                Probe(() => world.Bots.StopBotAnimation(bot, UUID.Random(), "walk", owner));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new UUID[0], new UUID[0], new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        // Started while a root, then made a child: the add landed and the remove
        // is the animator's guard's (123-124), so the set keeps the animation and
        // the two counts read one and zero.
        ("anim-stop-child-presence", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID anim = UUID.Random();
                UUID host = UUID.Random();
                Probe(() => world.Bots.StartBotAnimation(bot, anim, "walk", host, owner));
                world.Scene.GetScenePresence(bot).IsChildAgent = true;
                Probe(() => world.Bots.StopBotAnimation(bot, anim, "walk", owner));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new[] { anim }, new[] { host }, new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        ("anim-stop-stranger", run =>
        {
            var (world, bot, _, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.StopBotAnimation(bot, UUID.Random(), "walk", UUID.Random()));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new UUID[0], new UUID[0], new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        ("anim-stop-unknown-bot", run =>
        {
            var (world, _, owner, _, _) = BotActionsScene();
            try
            {
                UUID ghost = UUID.Random();
                Probe(() => world.Bots.StopBotAnimation(ghost, UUID.Random(), "walk", owner));
                AppendBotGateVerdicts(run, world, ghost);
                AppendBotAnimationVerdicts(run, world, ghost, new UUID[0], new UUID[0], new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        ("anim-stop-after-remove", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.RemoveBot(bot, owner));
                Probe(() => world.Bots.StopBotAnimation(bot, UUID.Random(), "walk", owner));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new UUID[0], new UUID[0], new UUID[0]);
            }
            finally
            {
                world.Close();
            }
        }),

        // --- profile: BotManager.SetBotProfile 1541-1563 -----------------------

        // All four given: the record takes all four (1547-1550) and the module's
        // record takes its two (1561-1562).
        ("profile-set-all-owner", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                string about = "about the bot";
                string email = "probe@example.test";
                UUID image = UUID.Random();
                string url = "https://example.test/probe";
                Probe(() => world.Bots.SetBotProfile(bot, about, email, image, url, owner));
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, bot, out answered);
                AppendBotGateVerdicts(run, world, bot);
                AppendBotProfileVerdicts(run, world, bot, answered, outs, about, email, image, url);
            }
            finally
            {
                world.Close();
            }
        }),

        // A null argument leaves its field as it was (1547, 1549): the email and
        // the url stay empty on the record and the image stays zero on the NPC,
        // while the about text is written to both.
        ("profile-set-about-only", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                string about = "about only";
                Probe(() => world.Bots.SetBotProfile(bot, about, null, null, null, owner));
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, bot, out answered);
                AppendBotGateVerdicts(run, world, bot);
                AppendBotProfileVerdicts(run, world, bot, answered, outs, about, "", UUID.Zero, "");
            }
            finally
            {
                world.Close();
            }
        }),

        ("profile-set-image-only", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID image = UUID.Random();
                Probe(() => world.Bots.SetBotProfile(bot, null, null, image, null, owner));
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, bot, out answered);
                AppendBotGateVerdicts(run, world, bot);
                AppendBotProfileVerdicts(run, world, bot, answered, outs, "", "", image, "");
            }
            finally
            {
                world.Close();
            }
        }),

        // The gate's refusal, its two admissions and the two unknowns, each
        // repeated per door. A refused write leaves every field as it was, so the
        // read below answers the initials.
        ("profile-write-stranger", run =>
        {
            var (world, bot, _, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.SetBotProfile(bot, "stranger", "s@example.test", UUID.Random(), "u", UUID.Random()));
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, bot, out answered);
                AppendBotGateVerdicts(run, world, bot);
                AppendBotProfileVerdicts(run, world, bot, answered, outs, "", "", UUID.Zero, "");
            }
            finally
            {
                world.Close();
            }
        }),

        ("profile-write-nil-caller", run =>
        {
            var (world, bot, _, _, _) = BotActionsScene();
            try
            {
                string about = "nil caller";
                UUID image = UUID.Random();
                Probe(() => world.Bots.SetBotProfile(bot, about, null, image, null, UUID.Zero));
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, bot, out answered);
                AppendBotGateVerdicts(run, world, bot);
                AppendBotProfileVerdicts(run, world, bot, answered, outs, about, "", image, "");
            }
            finally
            {
                world.Close();
            }
        }),

        ("profile-write-unknown-bot", run =>
        {
            var (world, _, owner, _, _) = BotActionsScene();
            try
            {
                UUID ghost = UUID.Random();
                Probe(() => world.Bots.SetBotProfile(ghost, "ghost", null, UUID.Zero, null, owner));
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, ghost, out answered);
                AppendBotGateVerdicts(run, world, ghost);
                AppendBotProfileVerdicts(run, world, ghost, answered, outs, "", "", UUID.Zero, "");
            }
            finally
            {
                world.Close();
            }
        }),

        ("profile-write-after-remove", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.RemoveBot(bot, owner));
                Probe(() => world.Bots.SetBotProfile(bot, "after", null, UUID.Zero, null, owner));
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, bot, out answered);
                AppendBotGateVerdicts(run, world, bot);
                AppendBotProfileVerdicts(run, world, bot, answered, outs, "", "", UUID.Zero, "");
            }
            finally
            {
                world.Close();
            }
        }),

        // --- profile: BotManager.GetBotProfile 1565-1588 -----------------------

        // Nothing was ever set: the four initials (1568-1569) and the record's own
        // initials (69-72), which agree, and the module's record too.
        ("profile-read-never-set", run =>
        {
            var (world, bot, _, _, _) = BotActionsScene();
            try
            {
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, bot, out answered);
                AppendBotGateVerdicts(run, world, bot);
                AppendBotProfileVerdicts(run, world, bot, answered, outs, "", "", UUID.Zero, "");
            }
            finally
            {
                world.Close();
            }
        }),

        // **No gate runs on the read.** 1570 calls `GetBot` (267-274) and not
        // `GetBotWithPermission`, and the method takes no caller at all, so any
        // caller in the region reads any bot's profile while the write beside it
        // (1543) gates. `profile-write-stranger` above is the refusal this one
        // reads past, and the pair is the whole of the asymmetry.
        ("profile-read-stranger-caller", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                string about = "the owner wrote this";
                string email = "owner@example.test";
                UUID image = UUID.Random();
                string url = "https://example.test/owner";
                Probe(() => world.Bots.SetBotProfile(bot, about, email, image, url, owner));
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, bot, out answered);
                AppendBotGateVerdicts(run, world, bot);
                AppendBotProfileVerdicts(run, world, bot, answered, outs, about, email, image, url);
            }
            finally
            {
                world.Close();
            }
        }),

        ("profile-read-unknown-bot", run =>
        {
            var (world, _, _, _, _) = BotActionsScene();
            try
            {
                UUID ghost = UUID.Random();
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, ghost, out answered);
                AppendBotGateVerdicts(run, world, ghost);
                AppendBotProfileVerdicts(run, world, ghost, answered, outs, "", "", UUID.Zero, "");
            }
            finally
            {
                world.Close();
            }
        }),

        ("profile-read-after-remove", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.SetBotProfile(bot, "gone", null, UUID.Zero, null, owner));
                Probe(() => world.Bots.RemoveBot(bot, owner));
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, bot, out answered);
                AppendBotGateVerdicts(run, world, bot);
                AppendBotProfileVerdicts(run, world, bot, answered, outs, "", "", UUID.Zero, "");
            }
            finally
            {
                world.Close();
            }
        }),

        // The cap the door does not apply. `NPCAvatar.profileAbout`'s setter cuts
        // to the first 255 code units (101-111) and `NPCAvatar.cs` is not
        // compiled here, so this records the door's pass-through whole and the
        // cut is cited: Ferroan's `cap_profile_about` is measured against 101-111
        // and not against this block.
        ("profile-about-past-255-is-passed-whole", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                string about = new string('a', 300);
                Probe(() => world.Bots.SetBotProfile(bot, about, null, null, null, owner));
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, bot, out answered);
                AppendBotGateVerdicts(run, world, bot);
                AppendBotProfileVerdicts(run, world, bot, answered, outs, about, "", UUID.Zero, "");
                run.Num("about_characters", about.Length);
            }
            finally
            {
                world.Close();
            }
        }),

        // A text drawn with a non-ASCII run, so the cut's unit is the code unit
        // and not the byte: the record holds the whole text and the NPC would
        // hold its first 255 code units, which for this string is fewer than its
        // UTF-8 bytes.
        ("profile-about-non-ascii-past-255", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                string about = string.Concat(Enumerable.Repeat("café ✓ — ü", 60));
                Probe(() => world.Bots.SetBotProfile(bot, about, null, null, null, owner));
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, bot, out answered);
                AppendBotGateVerdicts(run, world, bot);
                AppendBotProfileVerdicts(run, world, bot, answered, outs, about, "", UUID.Zero, "");
                run.Num("about_characters", about.Length);
                run.Num("about_utf8_bytes", Encoding.UTF8.GetByteCount(about));
            }
            finally
            {
                world.Close();
            }
        }),

        // --- the two stores against each other ---------------------------------

        // The LSL profile setters write only the NPC's fields, so the NPC's about
        // text wins over the record's at 1585 while the record still holds what
        // `SetBotProfile` wrote (1547). The two disagree and the read answers the
        // NPC's.
        ("profile-read-lets-the-npc-about-win", run =>
        {
            var (world, bot, owner, avatar, _) = BotActionsScene();
            try
            {
                string recordAbout = "from the record";
                string npcAbout = "from the npc";
                Probe(() => world.Bots.SetBotProfile(bot, recordAbout, null, null, null, owner));
                Probe(() => avatar.profileAbout = npcAbout);
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, bot, out answered);
                AppendBotGateVerdicts(run, world, bot);
                AppendBotProfileVerdicts(run, world, bot, answered, outs, recordAbout, "", UUID.Zero, "");
                run.Flag("npc_about_is_the_script_value", avatar.profileAbout == npcAbout);
                run.Flag("profile_about_is_the_npc_value", outs.About == npcAbout);
            }
            finally
            {
                world.Close();
            }
        }),

        // The overwrite is unconditional (1585-1586): an NPC holding an empty
        // about text answers empty even where the record holds a text, and the
        // same pair for the image id.
        ("profile-read-lets-an-empty-npc-win", run =>
        {
            var (world, bot, owner, avatar, _) = BotActionsScene();
            try
            {
                string recordAbout = "from the record";
                UUID recordImage = UUID.Random();
                Probe(() => world.Bots.SetBotProfile(bot, recordAbout, null, recordImage, null, owner));
                Probe(() =>
                {
                    avatar.profileAbout = "";
                    avatar.profileImage = UUID.Zero;
                });
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, bot, out answered);
                AppendBotGateVerdicts(run, world, bot);
                AppendBotProfileVerdicts(run, world, bot, answered, outs, recordAbout, "", recordImage, "");
                run.Flag("profile_about_is_empty_over_a_record", outs.About.Length == 0);
                run.Flag("profile_image_is_zero_over_a_record", outs.Image == UUID.Zero);
            }
            finally
            {
                world.Close();
            }
        }),

        // All four doors over one bot, in one world: the animation's two counts
        // and the profile's two stores are each other's evidence, because a port
        // that wired the start door to the stop or let the record win over the
        // NPC would show here and nowhere else.
        ("all-four-over-one-bot", run =>
        {
            var (world, bot, owner, avatar, _) = BotActionsScene();
            try
            {
                UUID anim = UUID.Random();
                UUID host = UUID.Random();
                string about = "all four";
                UUID image = UUID.Random();
                Probe(() => world.Bots.StartBotAnimation(bot, anim, "walk", host, owner));
                Probe(() => world.Bots.StopBotAnimation(bot, anim, "walk", owner));
                Probe(() => world.Bots.SetBotProfile(bot, about, "all@example.test", image, "https://example.test/all", owner));
                bool answered;
                BotProfileOuts outs = ReadBotProfile(world.Bots, bot, out answered);
                AppendBotGateVerdicts(run, world, bot);
                AppendBotAnimationVerdicts(run, world, bot, new[] { anim }, new[] { host }, new[] { anim });
                AppendBotProfileVerdicts(run, world, bot, answered, outs, about, "all@example.test", image, "https://example.test/all");
            }
            finally
            {
                world.Close();
            }
        }),
    };

    /// <summary>
    /// The Q637 fixture's text: the stack, the doubled world, the senders, and
    /// one block per scenario. The four `BotManager` doors and the four
    /// `NPCModule`-backed stores are compiled or read from the pin, while
    /// `NPCAvatar.cs`, `ScenePresence.cs`, `Scene.cs` and
    /// `Animation/ScenePresenceAnimator.cs` are not, so the block records what the
    /// doors decided and what they handed the doubles. The give has no block:
    /// `IBotManager.cs` declares no give door and nothing in the pin calls
    /// `NPCAvatar.GiveMoney` (163-166), so there is no compiled path for a
    /// recording to run. docs/found/Q637.md names which is which.
    /// </summary>
    static string RenderBotAnimProfile(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/IBotManager.cs\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/INPCModule.cs\n");
        text.Append("doubles Scene ScenePresence ScenePresenceAnimator NPCAvatar AuthenticateHandler AvatarAppearance IAttachmentsModule IAvatarFactoryModule KillObserver CallLog PhysicsActor StubPhysicsActor SceneObjectPart SceneObjectGroup EntityIntersection scriptEvents EventManager MainConsole ICommandConsole BotPersistenceManager IScriptModule IAvatarService AvatarData StubAvatarService StubConsole ITerrainChannel StubTerrain IScene\n");
        text.Append("sender BotManager.StartBotAnimation BotManager.StopBotAnimation BotManager.SetBotProfile BotManager.GetBotProfile NPCModule.GetNPC\n");
        text.Append("module-section [NPC]\n");
        foreach ((string id, Action<CreateRun> run) in BotAnimProfileScenarios())
        {
            var verdicts = new CreateRun();
            run(verdicts);
            text.Append("scenario ").Append(id).Append('\n');
            foreach (string line in verdicts.Lines)
                text.Append(line).Append('\n');
        }
        return text.ToString();
    }

    /// <summary>
    /// The pin's private outfit maps by name: `m_savedOutfits` (145-146), the
    /// copied looks under the derived key, and `m_outfitNames` (150-151), the
    /// names beside them, both keyed by the owner's id as a string. Read
    /// through reflection the way `m_bots` is (1906-1913), because no door
    /// shows both: the list door reads the names map alone (1698-1699) and
    /// the change door the saved map alone (1676-1680), so a remove that
    /// emptied one map and not the other — 1657-1663 removes from both —
    /// would pass a single read door's scenario.
    /// </summary>
    static System.Collections.IDictionary OutfitMap(BotManager bots, string fieldName)
    {
        if (PrivateField(bots, fieldName) is not System.Collections.IDictionary map)
            throw new InvalidOperationException($"the pin's {fieldName} field moved or was renamed");
        return map;
    }

    static bool OutfitMapHasOwner(BotManager bots, string fieldName, UUID owner)
        => OutfitMap(bots, fieldName).Contains(owner.ToString());

    /// <summary>The entries under one owner — 0 when the owner holds no inner
    /// map, which is what every refusal leaves, because 1641-1646 creates the
    /// inner maps only on the success path.</summary>
    static int OutfitMapEntries(BotManager bots, string fieldName, UUID owner)
    {
        System.Collections.IDictionary map = OutfitMap(bots, fieldName);
        string ownerKey = owner.ToString();
        return map.Contains(ownerKey) ? ((System.Collections.IDictionary)map[ownerKey]).Count : 0;
    }

    static bool OutfitMapHas(BotManager bots, string fieldName, UUID owner, UUID key)
    {
        System.Collections.IDictionary map = OutfitMap(bots, fieldName);
        string ownerKey = owner.ToString();
        return map.Contains(ownerKey) && ((System.Collections.IDictionary)map[ownerKey]).Contains(key);
    }

    /// <summary>The look one saved entry holds — the copy 1638 made (1610's
    /// sibling makes it for the owner door): its `Source` is the appearance
    /// the seat wore at the save and its `Tag` the marker the copy
    /// constructor carried (Stubs.cs 242-252).</summary>
    static AvatarAppearance StoredAppearance(BotManager bots, UUID owner, UUID key)
    {
        System.Collections.IDictionary map = OutfitMap(bots, "m_savedOutfits");
        string ownerKey = owner.ToString();
        if (!map.Contains(ownerKey))
            return null;
        System.Collections.IDictionary inner = (System.Collections.IDictionary)map[ownerKey];
        return inner.Contains(key) ? inner[key] as AvatarAppearance : null;
    }

    /// <summary>
    /// What one `SaveBotOutfit` (1628-1651) call decided and what the pin's
    /// two maps hold after it: the reason verbatim (`<null>` when 1630
    /// cleared it and no branch set it), the returned key against the one
    /// 323-327 derives from the caller and the name, and under the caller —
    /// the store key 1636-1637 takes from the caller argument and not from
    /// the record — the entry counts of both maps, their membership of the
    /// returned key, and the stored look's tag and copy flag.
    /// `stored_look_is_the_seat` ties the stored copy's source to the seat
    /// the door read (1634-1638), so a port that stored the owner's look —
    /// what `SaveOutfitToDatabase` 1610 does for the owner — fails it.
    /// </summary>
    static void AppendBotSaveOutfitVerdicts(
        CreateRun run, BotWorld world, UUID botId, UUID owner,
        UUID returned, string reason, string name)
    {
        run.Set("reason", reason ?? "<null>");
        run.Flag("returned_zero", returned == UUID.Zero);
        run.Flag(
            "key_matches_outfit_key",
            returned != UUID.Zero && returned == BotManager.OutfitKey(owner, name));
        run.Flag("owner_has_store", OutfitMapHasOwner(world.Bots, "m_savedOutfits", owner));
        run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
        run.Num("name_entries", OutfitMapEntries(world.Bots, "m_outfitNames", owner));
        if (returned == UUID.Zero)
            return;
        bool savedHas = OutfitMapHas(world.Bots, "m_savedOutfits", owner, returned);
        run.Flag("saved_has_the_key", savedHas);
        run.Flag("names_has_the_key", OutfitMapHas(world.Bots, "m_outfitNames", owner, returned));
        AvatarAppearance stored = savedHas ? StoredAppearance(world.Bots, owner, returned) : null;
        run.Set("stored_look_tag", stored?.Source?.Tag ?? "<none>");
        run.Flag("stored_copied_with_true", stored is { CopiedVisualParams: true });
        run.Flag("stored_look_is_the_seat", stored?.Source?.Tag == SeatAppearanceTag(world.Scene, botId));
    }

    /// <summary>
    /// What `GetBotOutfitsByOwner` (1693-1702) answered: the count and the
    /// names, in the order the pin's own dictionary gave them and **not**
    /// sorted. The pin answers `names.Values.ToList()` (1699) over a
    /// `Dictionary&lt;UUID, string&gt;` (150-151). No contract fixes the
    /// enumeration order, but the order is not free either: measured on the
    /// pinned runtime over a `Dictionary&lt;string, string&gt;` and a
    /// `HashSet&lt;string&gt;` whose string keys carry per-process-randomised
    /// hash codes, both walk a slot array from index zero skipping the holes,
    /// an add appends, a removal frees its slot onto a last-in-first-out stack
    /// the next add pops, a re-set of a held key replaces in place, and a
    /// growth reorders nothing — and it held at every size from 2 to 2048 for
    /// both. Q638 records the raw sequence for that reason and
    /// `docs/found/Q638.md` carries the measurement. A script pages a search
    /// result by position (`LSLSystemAPI.cs` 18841), so position zero is the
    /// answer the viewer sees, and an ordinal sort of the recording answered a
    /// question nobody asked while hiding the one that was asked.
    /// `outfits-list-remove-then-add` is the scenario that separates the
    /// reuse-from-the-free-slot from the append-at-the-end readings.
    /// </summary>
    static void AppendOutfitListVerdicts(CreateRun run, List<string> names)
    {
        run.Num("outfit_count", names.Count);
        for (int index = 0; index < names.Count; index++)
            run.Set($"outfit{index}", Escape(names[index]));
    }

    /// <summary>
    /// What one tag door left on the record's tag set (67), read through
    /// `GetBotTags` (1729-1734) and **not** sorted: the pin answers
    /// `data.Tags.ToList()` (1733) over a `HashSet&lt;string&gt;`, which
    /// enumerates by the same slot order the outfit list's dictionary does —
    /// insertion order while nothing has been removed, and a freed slot reused
    /// by the next add once one has. The count and the raw `tag{i}` values are
    /// the whole of the state; the gate's four state lines come from
    /// `AppendBotGateVerdicts` where the scenario records them.
    /// `LSLSystemAPI.cs` 19454 hands the list to a script as it came and the
    /// script reads index zero, so the order is the observable, and
    /// `tag-remove-then-add` is the scenario that separates the two readings.
    /// </summary>
    static void AppendBotTagVerdicts(CreateRun run, BotWorld world, UUID botId)
    {
        List<string> tags = world.Bots.GetBotTags(botId);
        run.Num("tag_count", tags.Count);
        for (int index = 0; index < tags.Count; index++)
            run.Set($"tag{index}", Escape(tags[index]));
    }

    /// <summary>
    /// What `GetBotsWithTag` (1736-1754) answered, per held id: the count, the
    /// id's **position** in the answer or -1 when the answer does not carry it,
    /// and the membership flag beside it. The pin appends matches walking
    /// `m_bots` (1742-1752) and the empty tag returns `GetAllBots()` (601-605),
    /// which is `m_bots.Keys.ToList()` and so the dictionary's own order — the
    /// slot order `AppendOutfitListVerdicts`'s doc measures, which over these
    /// collections is the order they were created in, and a freed slot reused
    /// by the next add once a `RemoveBot` (570) has run.
    ///
    /// The ids are `UUID.Random()` per run, so a position is the only form of
    /// the order this fixture can record, and it is the form that matters:
    /// `LSLSystemAPI.cs` 19466 hands the list to a script element by element
    /// and the script's own list keeps it, so a script paging the answer reads
    /// position zero. `answer_has_id{i}` is kept beside `answer_position{i}`
    /// because membership is the older reading and the two must agree — a port
    /// that answered the right ids in the wrong order fails the positions and
    /// passes the flags, which is the defect this pair exists to catch.
    /// `count_equals_all_bots` separates the empty-tag branch from the
    /// filtered walk.
    /// </summary>
    static void AppendBotsWithTagVerdicts(
        CreateRun run, BotWorld world, UUID[] ids, List<UUID> answer)
    {
        run.Num("answer_count", answer.Count);
        for (int index = 0; index < ids.Length; index++)
        {
            run.Num($"answer_position{index}", answer.IndexOf(ids[index]));
            run.Flag($"answer_has_id{index}", answer.Contains(ids[index]));
        }
        run.Flag("count_equals_all_bots", answer.Count == BotDataCount(world.Bots));
    }

    /// <summary>
    /// What one id of a `RemoveBotsWithTag` (1756-1776) answer looks like:
    /// the three state lines `AppendBotGateVerdicts` reads, under the held
    /// id's position. The removal itself runs `RemoveBot` (1775 → 558-574),
    /// so the gone lines are the record, the module's dictionary and the
    /// presence, and the persistence notice the scenario counts beside
    /// them (572).
    /// </summary>
    static void AppendIdGoneVerdicts(CreateRun run, BotWorld world, int index, UUID botId)
    {
        run.Flag($"id{index}_record_gone", BotDataOf(world.Bots, botId) is null);
        run.Flag($"id{index}_npc_gone", world.Npc.GetNPC(botId, world.Scene) is null);
        run.Flag($"id{index}_presence_gone", world.Scene.GetScenePresence(botId) is null);
    }

    /// <summary>
    /// Re-tags the bot's seat the way `ChangeBotOutfit`'s module call
    /// (`NPCModule.cs` 137-139) does, so a scenario can put a look on the
    /// seat distinguishable from the owner's, which `CreateBotIn` (507-514)
    /// cloned into it. The call lands in the world's log; scenarios that
    /// record the module chain reset it first.
    /// </summary>
    static void RetagBot(BotWorld world, UUID bot, string tag)
        => Probe(() => world.Npc.SetNPCAppearance(bot, new AvatarAppearance { Tag = tag }, world.Scene));

    /// <summary>
    /// The Q638 scenarios: the pinned `BotManager`'s outfit doors —
    /// `SaveBotOutfit` (1628-1651), `RemoveOutfitFromDatabase` (1652-1664),
    /// `ChangeBotOutfit` (1666-1691) and `GetBotOutfitsByOwner`
    /// (1693-1702) — and its six tagging doors (`AddTagToBot` 1708-1713,
    /// `RemoveTagFromBot` 1715-1720, `BotHasTag` 1722-1727, `GetBotTags`
    /// 1729-1734, `GetBotsWithTag` 1736-1754, `RemoveBotsWithTag`
    /// 1756-1776) over the doubled region, each recording what the door
    /// decided and what the pin's state holds after it.
    ///
    /// Three of the pin's own asymmetries are recorded rather than smoothed
    /// over. The store key is the caller (1636-1637, 1672-1673), not the
    /// record's owner, so the nil caller saves and changes under the nil
    /// key and finds nothing of the owner's (`save-outfit-nil-caller`,
    /// `change-outfit-nil-caller`). `SaveBotOutfit` has no child test where
    /// `SaveOutfitToDatabase` refuses a child owner (1634-1635 against
    /// 1601-1606), and `ChangeBotOutfit` drops what the module answers
    /// (1688-1690), so a child seat or a missing presence still answers a
    /// null reason (`save-outfit-child-presence`,
    /// `change-outfit-without-presence`, `change-outfit-child-presence`).
    /// `RemoveOutfitFromDatabase` takes no caller and runs no gate
    /// (1652-1657): the owner id is an argument, and any caller naming an
    /// owner empties that owner's store — every remove scenario below runs
    /// it with no permission context at all.
    ///
    /// The LSL doors are not here: `LSLSystemAPI.cs`'s `NpcSaveOutfit` and
    /// the two `osNpc*Appearance` forms (14347-14353, 14390-14411), the
    /// five `bot*Outfit` functions (18747-18860) and the six `bot*Tag`
    /// functions (19416-19485) are script-engine code this oracle does not
    /// compile; `docs/found/Q638.md` names which is which.
    /// </summary>
    static List<(string Id, Action<CreateRun> Run)> BotOutfitsTagsScenarios() => new()
    {
        // --- SaveBotOutfit: BotManager.cs 1628-1651 ---------------------------

        // The owner's save over a bot whose seat was re-tagged: 1631 admits
        // the name, 1632 the gate, 1634-1635 the presence, 1638-1639 the
        // copy of the seat's look, and 1641-1646 the two maps under the
        // caller's key. The stored look is the bot's and not the owner's —
        // 1610's sibling door stores the owner's — which `stored_look_tag`
        // and `owner_seat_tag` say as a pair.
        ("save-outfit-owner", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                RetagBot(world, bot, "bot-look");
                UUID key = UUID.Zero;
                string reason = "not run";
                Probe(() => key = world.Bots.SaveBotOutfit(bot, "summer", owner, out reason));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotSaveOutfitVerdicts(run, world, bot, owner, key, reason, "summer");
                run.Set(
                    "owner_seat_tag",
                    world.Scene.GetScenePresence(owner)?.Appearance?.Tag ?? "<none>");
            }
            finally
            {
                world.Close();
            }
        }),

        // The key the door returns is the one 323-327 derives for the caller
        // and the name. With a fixed owner — the one `session.txt`'s
        // outfit-key scenario hashes — the recording carries the literal,
        // read through this door rather than called directly.
        ("save-outfit-fixed-owner-key", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID owner = UUID.Parse("11111111-2222-3333-4444-555555555555");
                SeatOwner(world.Scene, owner, "owner-look");
                UUID bot = CreateOne(world, owner);
                RetagBot(world, bot, "bot-look");
                UUID key = UUID.Zero;
                string reason = "not run";
                Probe(() => key = world.Bots.SaveBotOutfit(bot, "summer", owner, out reason));
                run.Set("key", key.ToString());
                run.Set("reason", reason ?? "<null>");
                run.Flag("key_matches_outfit_key", key == BotManager.OutfitKey(owner, "summer"));
                run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
            }
            finally
            {
                world.Close();
            }
        }),

        // The fold (326) again: "Red" and "RED" hash to one key, so the
        // second save replaces the first (1643) and the name map keeps the
        // last name written, raw (1646) — the list carries "RED", not the
        // folded "red" and not two entries.
        ("save-outfit-case-fold", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID first = UUID.Zero;
                UUID second = UUID.Zero;
                Probe(() => first = world.Bots.SaveBotOutfit(bot, "Red", owner, out _));
                Probe(() => second = world.Bots.SaveBotOutfit(bot, "RED", owner, out _));
                run.Flag("fold_same_key", first == second && first != UUID.Zero);
                run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
                run.Num("name_entries", OutfitMapEntries(world.Bots, "m_outfitNames", owner));
                AppendOutfitListVerdicts(run, world.Bots.GetBotOutfitsByOwner(owner));
            }
            finally
            {
                world.Close();
            }
        }),

        // Two names, two keys: the entries count both (1641-1646 adds under
        // the derived key) and the keys differ, the name being in the hash
        // (326).
        ("save-outfit-two-names", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID summer = UUID.Zero;
                UUID winter = UUID.Zero;
                Probe(() => summer = world.Bots.SaveBotOutfit(bot, "summer", owner, out _));
                Probe(() => winter = world.Bots.SaveBotOutfit(bot, "winter", owner, out _));
                run.Flag("keys_differ", summer != winter && summer != UUID.Zero && winter != UUID.Zero);
                run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
                run.Num("name_entries", OutfitMapEntries(world.Bots, "m_outfitNames", owner));
                run.Num("listed_count", world.Bots.GetBotOutfitsByOwner(owner).Count);
            }
            finally
            {
                world.Close();
            }
        }),

        // The name gate (1631) is `IsNullOrWhiteSpace`, not `IsNullOrEmpty`:
        // the empty name is refused before the gate (1632) and before any
        // map write, with 1631's literal reason and no inner map created
        // (1641-1646 never ran).
        ("save-outfit-empty-name", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID key = UUID.Zero;
                string reason = "not run";
                Probe(() => key = world.Bots.SaveBotOutfit(bot, "", owner, out reason));
                AppendBotSaveOutfitVerdicts(run, world, bot, owner, key, reason, "");
            }
            finally
            {
                world.Close();
            }
        }),

        // Whitespace is whitespace to `IsNullOrWhiteSpace` (1631): a
        // tab-padded name is refused the same way, and a port that tested
        // `IsNullOrEmpty` alone would store it.
        ("save-outfit-whitespace-name", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID key = UUID.Zero;
                string reason = "not run";
                Probe(() => key = world.Bots.SaveBotOutfit(bot, " \t ", owner, out reason));
                AppendBotSaveOutfitVerdicts(run, world, bot, owner, key, reason, " \t ");
            }
            finally
            {
                world.Close();
            }
        }),

        // The gate (1632) over `GetBotWithPermission` (276-282): a stranger
        // caller is refused with 1633's literal, and nothing is stored —
        // under the stranger's key or the owner's, whose store stays empty.
        ("save-outfit-stranger", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID stranger = UUID.Random();
                UUID key = UUID.Zero;
                string reason = "not run";
                Probe(() => key = world.Bots.SaveBotOutfit(bot, "summer", stranger, out reason));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotSaveOutfitVerdicts(run, world, bot, stranger, key, reason, "summer");
                run.Num("owner_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
            }
            finally
            {
                world.Close();
            }
        }),

        // The nil caller passes the gate's permission half (`NPCModule.cs`
        // 482-490: `callerID.IsZero()`), so the save runs — under the nil
        // caller's key, because 1636-1637 takes the store key from the
        // caller argument and not from the record's owner. The owner's own
        // store is untouched and the nil owner's list door answers the
        // save.
        ("save-outfit-nil-caller", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID key = UUID.Zero;
                string reason = "not run";
                Probe(() => key = world.Bots.SaveBotOutfit(bot, "summer", UUID.Zero, out reason));
                AppendBotSaveOutfitVerdicts(run, world, bot, UUID.Zero, key, reason, "summer");
                run.Num("owner_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
                run.Num("nil_owner_listed", world.Bots.GetBotOutfitsByOwner(UUID.Zero).Count);
            }
            finally
            {
                world.Close();
            }
        }),

        // An unknown bot fails the gate's record half (267-274 via 278):
        // 1633's literal, the key zero, and no store created — not even
        // under the caller, whose key 1636 would have used.
        ("save-outfit-unknown-bot", run =>
        {
            var (world, _, owner, _, _) = BotActionsScene();
            try
            {
                UUID unknown = UUID.Random();
                UUID key = UUID.Zero;
                string reason = "not run";
                Probe(() => key = world.Bots.SaveBotOutfit(unknown, "summer", owner, out reason));
                AppendBotSaveOutfitVerdicts(run, world, unknown, owner, key, reason, "summer");
                run.Num("owner_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
            }
            finally
            {
                world.Close();
            }
        }),

        // After `RemoveBot` (558-574) the record is gone — the module's
        // dictionary with it — and the gate refuses again with 1633's
        // literal. The store survives the remove, because 558-574 removes no
        // outfit, so the earlier save's entry is still there under the
        // owner.
        ("save-outfit-after-remove", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.SaveBotOutfit(bot, "summer", owner, out _));
                Probe(() => world.Bots.RemoveBot(bot, owner));
                AppendBotGateVerdicts(run, world, bot);
                UUID key = UUID.Zero;
                string reason = "not run";
                Probe(() => key = world.Bots.SaveBotOutfit(bot, "summer", owner, out reason));
                AppendBotSaveOutfitVerdicts(run, world, bot, owner, key, reason, "summer");
            }
            finally
            {
                world.Close();
            }
        }),

        // The presence the seat holds (317-321 via 1634): with the presence
        // removed the door refuses with 1635's literal — while the session
        // record and the module's dictionary stay, because `RemoveClient`
        // (4009-4129) removes neither.
        ("save-outfit-without-presence", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                world.Scene.RemoveClient(bot, false);
                AppendBotGateVerdicts(run, world, bot);
                UUID key = UUID.Zero;
                string reason = "not run";
                Probe(() => key = world.Bots.SaveBotOutfit(bot, "summer", owner, out reason));
                AppendBotSaveOutfitVerdicts(run, world, bot, owner, key, reason, "summer");
            }
            finally
            {
                world.Close();
            }
        }),

        // The two doors' child asymmetry: `SaveOutfitToDatabase` refuses a
        // child owner (1601-1606) and `SaveBotOutfit` has no child test —
        // 1634 asks only that the presence exists — so a child-seated bot
        // saves, and the child owner beside it does not. The owner's refusal
        // is recorded in the same scenario so one fixture carries the pair.
        ("save-outfit-child-presence", run =>
        {
            var (world, bot, owner, _, presence) = BotActionsScene();
            try
            {
                presence.IsChildAgent = true;
                UUID key = UUID.Zero;
                string reason = "not run";
                Probe(() => key = world.Bots.SaveBotOutfit(bot, "summer", owner, out reason));
                run.Flag("bot_child_saved", reason is null && key != UUID.Zero);
                run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
                ScenePresence ownerSp = world.Scene.GetScenePresence(owner);
                ownerSp.IsChildAgent = true;
                string ownerReason = "not run";
                Probe(() => world.Bots.SaveOutfitToDatabase(owner, "winter", out ownerReason));
                run.Set("owner_child_reason", ownerReason ?? "<null>");
                run.Flag("owner_winter_not_stored",
                    !OutfitMapHas(world.Bots, "m_savedOutfits", owner, BotManager.OutfitKey(owner, "winter")));
                run.Num("saved_entries_after", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
            }
            finally
            {
                world.Close();
            }
        }),

        // --- RemoveOutfitFromDatabase: BotManager.cs 1652-1664 ----------------

        // The remove empties both maps' entry (1657-1663 removes the key
        // from the saved map and from the names map), and the two read doors
        // then answer as if it had never been saved: the change door
        // (1676-1684) does not find it and the list door (1698-1699) answers
        // empty. Both counts and both memberships are recorded, because the
        // two read doors each show only one map.
        ("remove-outfit-both-maps", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID key = UUID.Zero;
                Probe(() => key = world.Bots.SaveBotOutfit(bot, "summer", owner, out _));
                Probe(() => world.Bots.RemoveOutfitFromDatabase(owner, "summer"));
                run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
                run.Num("name_entries", OutfitMapEntries(world.Bots, "m_outfitNames", owner));
                run.Flag("saved_lost_the_key", !OutfitMapHas(world.Bots, "m_savedOutfits", owner, key));
                run.Flag("names_lost_the_key", !OutfitMapHas(world.Bots, "m_outfitNames", owner, key));
                run.Num("listed_count", world.Bots.GetBotOutfitsByOwner(owner).Count);
                string reason = "not run";
                Probe(() => world.Bots.ChangeBotOutfit(bot, "summer", owner, out reason));
                run.Set("change_reason", reason ?? "<null>");
            }
            finally
            {
                world.Close();
            }
        }),

        // The name is the key (1654-1655): removing a name the owner never
        // saved takes nothing, and the entry beside it survives.
        ("remove-outfit-unknown-name", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                UUID key = UUID.Zero;
                Probe(() => key = world.Bots.SaveBotOutfit(bot, "summer", owner, out _));
                Probe(() => world.Bots.RemoveOutfitFromDatabase(owner, "winter"));
                run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
                run.Num("name_entries", OutfitMapEntries(world.Bots, "m_outfitNames", owner));
                run.Flag("summer_survives", OutfitMapHas(world.Bots, "m_savedOutfits", owner, key));
                run.Num("listed_count", world.Bots.GetBotOutfitsByOwner(owner).Count);
            }
            finally
            {
                world.Close();
            }
        }),

        // The fold again (326 via 1654-1655): "red" removes the entry "Red"
        // saved, because both names hash to one key.
        ("remove-outfit-case-fold", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.SaveBotOutfit(bot, "Red", owner, out _));
                Probe(() => world.Bots.RemoveOutfitFromDatabase(owner, "red"));
                run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
                run.Num("name_entries", OutfitMapEntries(world.Bots, "m_outfitNames", owner));
                run.Num("listed_count", world.Bots.GetBotOutfitsByOwner(owner).Count);
            }
            finally
            {
                world.Close();
            }
        }),

        // The second remove finds nothing to take (1658-1662: `TryGetValue`
        // on a key that is not there) and changes nothing a second time.
        ("remove-outfit-twice", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.SaveBotOutfit(bot, "summer", owner, out _));
                Probe(() => world.Bots.RemoveOutfitFromDatabase(owner, "summer"));
                Probe(() => world.Bots.RemoveOutfitFromDatabase(owner, "summer"));
                run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
                run.Num("name_entries", OutfitMapEntries(world.Bots, "m_outfitNames", owner));
            }
            finally
            {
                world.Close();
            }
        }),

        // The owner key is the argument's (1654): one owner's remove leaves
        // the other's store whole, and the two saves under the same name
        // took two keys because the owner is in the hash (326).
        ("remove-outfit-other-owner", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID first = UUID.Random();
                UUID second = UUID.Random();
                SeatOwner(world.Scene, first, "first-look");
                SeatOwner(world.Scene, second, "second-look");
                UUID bot1 = CreateOne(world, first);
                UUID bot2 = CreateOne(world, second);
                Probe(() => world.Bots.SaveBotOutfit(bot1, "summer", first, out _));
                Probe(() => world.Bots.SaveBotOutfit(bot2, "summer", second, out _));
                run.Num("first_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", first));
                run.Num("second_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", second));
                Probe(() => world.Bots.RemoveOutfitFromDatabase(first, "summer"));
                run.Num("first_entries_after", OutfitMapEntries(world.Bots, "m_savedOutfits", first));
                run.Num("second_entries_after", OutfitMapEntries(world.Bots, "m_savedOutfits", second));
                run.Flag("keys_differ",
                    BotManager.OutfitKey(first, "summer") != BotManager.OutfitKey(second, "summer"));
            }
            finally
            {
                world.Close();
            }
        }),

        // --- ChangeBotOutfit: BotManager.cs 1666-1691 -------------------------

        // The owner's change over a saved look: 1669's gate admits,
        // 1676-1680 finds the copy, 1688-1690 hands it to the module, which
        // deletes the attachments (132-133), replaces the seat's look with a
        // copy (137-139), rezzes (142-143) and sends (145-146) — the
        // four-line order the doubled scene's log carries — and the seat
        // then wears the saved look.
        ("change-outfit-owner", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                RetagBot(world, bot, "bot-look");
                Probe(() => world.Bots.SaveBotOutfit(bot, "summer", owner, out _));
                RetagBot(world, bot, "other-look");
                world.Log.Reset();
                string reason = "not run";
                Probe(() => world.Bots.ChangeBotOutfit(bot, "summer", owner, out reason));
                AppendBotGateVerdicts(run, world, bot);
                run.Set("reason", reason ?? "<null>");
                run.Set("seat_tag", SeatAppearanceTag(world.Scene, bot));
                run.Flag("seat_wears_the_saved_look", SeatAppearanceTag(world.Scene, bot) == "bot-look");
                run.Set("call_order", world.Log.Order);
                run.Num("send_appearance_calls", world.Log.CountOf("send-appearance"));
                run.Num("delete_calls", world.Log.CountOf("delete-silent-false"));
                run.Num("rez_calls", world.Log.CountOf("rez"));
            }
            finally
            {
                world.Close();
            }
        }),

        // 1682-1686's refusal: the name the store does not hold answers
        // with the door's literal — the name verbatim, as 1684
        // concatenates it — and runs no module call: the log stays empty
        // and the seat keeps the look it wore.
        ("change-outfit-not-found", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.SaveBotOutfit(bot, "summer", owner, out _));
                world.Log.Reset();
                string reason = "not run";
                Probe(() => world.Bots.ChangeBotOutfit(bot, "winter", owner, out reason));
                run.Set("reason", reason ?? "<null>");
                run.Num("call_count", world.Log.Calls.Count);
                run.Set("seat_tag", SeatAppearanceTag(world.Scene, bot));
            }
            finally
            {
                world.Close();
            }
        }),

        // The gate (1669) refuses a stranger with 1670's literal and runs
        // no lookup: the saved look stays in the store and on no seat.
        ("change-outfit-stranger", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.SaveBotOutfit(bot, "summer", owner, out _));
                string reason = "not run";
                Probe(() => world.Bots.ChangeBotOutfit(bot, "summer", UUID.Random(), out reason));
                run.Set("reason", reason ?? "<null>");
                run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
                run.Set("seat_tag", SeatAppearanceTag(world.Scene, bot));
            }
            finally
            {
                world.Close();
            }
        }),

        // The nil caller passes the gate (`NPCModule.cs` 482-490) — and the
        // lookup key is the caller's too (1672-1673), so the outfit the
        // owner saved is not found under the nil caller, while an outfit the
        // nil caller saves itself is found and applied.
        ("change-outfit-nil-caller", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.SaveBotOutfit(bot, "summer", owner, out _));
                string reason = "not run";
                Probe(() => world.Bots.ChangeBotOutfit(bot, "summer", UUID.Zero, out reason));
                run.Set("nil_caller_reason", reason ?? "<null>");
                Probe(() => world.Bots.SaveBotOutfit(bot, "nilout", UUID.Zero, out _));
                Probe(() => world.Bots.ChangeBotOutfit(bot, "nilout", UUID.Zero, out reason));
                run.Set("nil_save_reason", reason ?? "<null>");
                run.Set("seat_tag", SeatAppearanceTag(world.Scene, bot));
                run.Num("saved_entries_nil_owner", OutfitMapEntries(world.Bots, "m_savedOutfits", UUID.Zero));
            }
            finally
            {
                world.Close();
            }
        }),

        // The unknown bot (1669 → 276-282 → 267-274): 1670's literal, and
        // no store touched — the owner's is still empty.
        ("change-outfit-unknown-bot", run =>
        {
            var (world, _, owner, _, _) = BotActionsScene();
            try
            {
                UUID unknown = UUID.Random();
                string reason = "not run";
                Probe(() => world.Bots.ChangeBotOutfit(unknown, "summer", owner, out reason));
                run.Set("reason", reason ?? "<null>");
                run.Num("owner_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
            }
            finally
            {
                world.Close();
            }
        }),

        // After `RemoveBot` the record is gone and 1669 refuses again —
        // while the store, which the remove does not touch (558-574), still
        // holds the save.
        ("change-outfit-after-remove", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.SaveBotOutfit(bot, "summer", owner, out _));
                Probe(() => world.Bots.RemoveBot(bot, owner));
                AppendBotGateVerdicts(run, world, bot);
                string reason = "not run";
                Probe(() => world.Bots.ChangeBotOutfit(bot, "summer", owner, out reason));
                run.Set("reason", reason ?? "<null>");
                run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
            }
            finally
            {
                world.Close();
            }
        }),

        // The door does not test the presence (1688 asks the record's scene,
        // not the scene's presence list) and ignores what the module
        // answers (1690 discards the `false`): with the presence removed
        // the door still returns a null reason, the module's own refusal
        // (`NPCModule.cs` 123-125) never reaches a log line, and the seat
        // stays gone.
        ("change-outfit-without-presence", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                RetagBot(world, bot, "bot-look");
                Probe(() => world.Bots.SaveBotOutfit(bot, "summer", owner, out _));
                world.Scene.RemoveClient(bot, false);
                world.Log.Reset();
                string reason = "not run";
                Probe(() => world.Bots.ChangeBotOutfit(bot, "summer", owner, out reason));
                AppendBotGateVerdicts(run, world, bot);
                run.Set("reason", reason ?? "<null>");
                run.Num("call_count", world.Log.Calls.Count);
                run.Flag("presence_gone", world.Scene.GetScenePresence(bot) is null);
            }
            finally
            {
                world.Close();
            }
        }),

        // The fold again (1673 via 326): "red" finds the entry "Red" saved,
        // and the seat wears it.
        ("change-outfit-case-fold", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                RetagBot(world, bot, "bot-look");
                Probe(() => world.Bots.SaveBotOutfit(bot, "Red", owner, out _));
                world.Log.Reset();
                string reason = "not run";
                Probe(() => world.Bots.ChangeBotOutfit(bot, "red", owner, out reason));
                run.Set("reason", reason ?? "<null>");
                run.Set("seat_tag", SeatAppearanceTag(world.Scene, bot));
                run.Num("send_appearance_calls", world.Log.CountOf("send-appearance"));
            }
            finally
            {
                world.Close();
            }
        }),

        // Two saves, two looks, two changes: the store holds both copies
        // (1638 per save) and each change hands its own to the module
        // (1690), so the seat ends on the first save's look with two module
        // runs — the witness that the copy stored is the look the seat wore
        // at the save and not a live reference to it.
        ("change-outfit-two-looks", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                RetagBot(world, bot, "first-look");
                Probe(() => world.Bots.SaveBotOutfit(bot, "summer", owner, out _));
                RetagBot(world, bot, "second-look");
                Probe(() => world.Bots.SaveBotOutfit(bot, "winter", owner, out _));
                run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
                world.Log.Reset();
                string reason = "not run";
                Probe(() => world.Bots.ChangeBotOutfit(bot, "winter", owner, out reason));
                run.Flag("winter_applied", reason is null);
                run.Set("seat_after_winter", SeatAppearanceTag(world.Scene, bot));
                Probe(() => world.Bots.ChangeBotOutfit(bot, "summer", owner, out reason));
                run.Flag("summer_applied", reason is null);
                run.Set("seat_after_summer", SeatAppearanceTag(world.Scene, bot));
                run.Num("send_appearance_calls", world.Log.CountOf("send-appearance"));
                run.Num("delete_calls", world.Log.CountOf("delete-silent-false"));
                run.Num("rez_calls", world.Log.CountOf("rez"));
            }
            finally
            {
                world.Close();
            }
        }),

        // The child seat: the door runs the module (1690) and the module
        // refuses the child (`NPCModule.cs` 123-125) — the `false` is
        // dropped, the reason stays null, no call runs and the seat keeps
        // the appearance it wore, so the fixture records the drop and not
        // the refusal.
        ("change-outfit-child-presence", run =>
        {
            var (world, bot, owner, _, presence) = BotActionsScene();
            try
            {
                RetagBot(world, bot, "bot-look");
                Probe(() => world.Bots.SaveBotOutfit(bot, "summer", owner, out _));
                presence.IsChildAgent = true;
                world.Log.Reset();
                AvatarAppearance before = world.Scene.GetScenePresence(bot).Appearance;
                string reason = "not run";
                Probe(() => world.Bots.ChangeBotOutfit(bot, "summer", owner, out reason));
                run.Set("reason", reason ?? "<null>");
                run.Num("call_count", world.Log.Calls.Count);
                run.Flag(
                    "appearance_untouched",
                    ReferenceEquals(world.Scene.GetScenePresence(bot).Appearance, before));
            }
            finally
            {
                world.Close();
            }
        }),

        // --- GetBotOutfitsByOwner: BotManager.cs 1693-1702 --------------------

        // The list door reads the names map alone (1698-1699) and answers
        // the empty list 1701 builds when the owner holds no entry.
        ("outfits-list-empty", run =>
        {
            var (world, _, owner, _, _) = BotActionsScene();
            try
            {
                AppendOutfitListVerdicts(run, world.Bots.GetBotOutfitsByOwner(owner));
                run.Num("name_entries", OutfitMapEntries(world.Bots, "m_outfitNames", owner));
            }
            finally
            {
                world.Close();
            }
        }),

        // Two names in the order the pin's dictionary gave them, saved beta
        // first and alpha second, so the recorded pair is the insertion order
        // and not an alphabetical one. The pin answers `names.Values.ToList()`
        // (1699), whose order no contract fixes and which the pinned runtime
        // gives as the slot order `AppendOutfitListVerdicts`'s doc measures;
        // over these two entries that is the order they were saved in, and
        // Q638 records it raw rather than sorting it, because a script pages a
        // search by position
        // (`LSLSystemAPI.cs` 18841-18848) and position zero is the answer.
        ("outfits-list-two-raw", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.SaveBotOutfit(bot, "beta", owner, out _));
                Probe(() => world.Bots.SaveBotOutfit(bot, "alpha", owner, out _));
                AppendOutfitListVerdicts(run, world.Bots.GetBotOutfitsByOwner(owner));
            }
            finally
            {
                world.Close();
            }
        }),

        // A removal and then an insertion, which is the scenario that separates
        // the three readings of `names.Values.ToList()` (1699). "alpha" frees
        // the first slot of the owner's name dictionary and the next save takes
        // that slot rather than the end, so the answer is delta, beta, gamma
        // where a port that removes and appends answers beta, gamma, delta and
        // an ordinal sort of either answers beta, delta, gamma. The three
        // readings differ in all three positions, which is the point of taking
        // the freed slot out of the front rather than the middle.
        ("outfits-list-remove-then-add", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.SaveBotOutfit(bot, "alpha", owner, out _));
                Probe(() => world.Bots.SaveBotOutfit(bot, "beta", owner, out _));
                Probe(() => world.Bots.SaveBotOutfit(bot, "gamma", owner, out _));
                Probe(() => world.Bots.RemoveOutfitFromDatabase(owner, "alpha"));
                Probe(() => world.Bots.SaveBotOutfit(bot, "delta", owner, out _));
                AppendOutfitListVerdicts(run, world.Bots.GetBotOutfitsByOwner(owner));
                run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
                run.Num("name_entries", OutfitMapEntries(world.Bots, "m_outfitNames", owner));
            }
            finally
            {
                world.Close();
            }
        }),

        // The fold and the last-written name (1646 overwrites, 326 folds):
        // "Red", "red" and "Blue" hold two entries, and the list carries the
        // last name written for the folded key — raw, "red" — in the slot the
        // fold took, with "Blue" added after it. The pin's dictionary replaces
        // an existing key's value in place (1646), so the surviving key keeps
        // the slot the first add gave it and enumerates before the entry added
        // later; an ordinal sort of the recording would have put "Blue" first
        // and read as though the dictionary had sorted anything.
        ("outfits-list-fold-replace", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.SaveBotOutfit(bot, "Red", owner, out _));
                Probe(() => world.Bots.SaveBotOutfit(bot, "red", owner, out _));
                Probe(() => world.Bots.SaveBotOutfit(bot, "Blue", owner, out _));
                AppendOutfitListVerdicts(run, world.Bots.GetBotOutfitsByOwner(owner));
                run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
            }
            finally
            {
                world.Close();
            }
        }),

        // The owner key is the argument (1694-1697): one owner's remove
        // leaves the other's list whole.
        ("outfits-list-other-owner", run =>
        {
            var world = NewBotWorld();
            try
            {
                UUID first = UUID.Random();
                UUID second = UUID.Random();
                SeatOwner(world.Scene, first, "first-look");
                SeatOwner(world.Scene, second, "second-look");
                UUID bot1 = CreateOne(world, first);
                UUID bot2 = CreateOne(world, second);
                Probe(() => world.Bots.SaveBotOutfit(bot1, "summer", first, out _));
                Probe(() => world.Bots.SaveBotOutfit(bot2, "winter", second, out _));
                Probe(() => world.Bots.RemoveOutfitFromDatabase(first, "summer"));
                run.Num("first_count", world.Bots.GetBotOutfitsByOwner(first).Count);
                run.Num("second_count", world.Bots.GetBotOutfitsByOwner(second).Count);
                run.Flag("second_keeps_winter",
                    world.Bots.GetBotOutfitsByOwner(second).Contains("winter"));
            }
            finally
            {
                world.Close();
            }
        }),

        // --- AddTagToBot / RemoveTagFromBot / BotHasTag / GetBotTags ----------

        // The owner's add (1708-1713): the gate admits, the tag rides the
        // record's set (67) under the lock, and the three read doors answer
        // it.
        ("tag-add-owner", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.AddTagToBot(bot, "fast", owner));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotTagVerdicts(run, world, bot);
                run.Flag("has_fast", world.Bots.BotHasTag(bot, "fast"));
            }
            finally
            {
                world.Close();
            }
        }),

        // The set is a set (67): the second add finds the tag held and adds
        // nothing, and the count stays one.
        ("tag-add-duplicate", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.AddTagToBot(bot, "fast", owner));
                Probe(() => world.Bots.AddTagToBot(bot, "fast", owner));
                AppendBotTagVerdicts(run, world, bot);
            }
            finally
            {
                world.Close();
            }
        }),

        // The gate (1710) refuses a stranger silently — the door is void
        // with no reason out — and the tag set stays empty.
        ("tag-add-stranger", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.AddTagToBot(bot, "fast", UUID.Random()));
                AppendBotGateVerdicts(run, world, bot);
                AppendBotTagVerdicts(run, world, bot);
                run.Flag("has_fast", world.Bots.BotHasTag(bot, "fast"));
            }
            finally
            {
                world.Close();
            }
        }),

        // The nil caller passes (`NPCModule.cs` 482-490) and the tag rides.
        ("tag-add-nil-caller", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.AddTagToBot(bot, "fast", UUID.Zero));
                AppendBotTagVerdicts(run, world, bot);
                run.Flag("has_fast", world.Bots.BotHasTag(bot, "fast"));
            }
            finally
            {
                world.Close();
            }
        }),

        // The unknown bot fails the record half (267-274 via 278), and the
        // read doors answer for it as they do for any bot they do not hold:
        // false and empty (1724-1725, 1730-1731).
        ("tag-add-unknown-bot", run =>
        {
            var (world, _, _, _, _) = BotActionsScene();
            try
            {
                UUID unknown = UUID.Random();
                Probe(() => world.Bots.AddTagToBot(unknown, "fast", UUID.Random()));
                run.Flag("has_fast", world.Bots.BotHasTag(unknown, "fast"));
                AppendBotTagVerdicts(run, world, unknown);
            }
            finally
            {
                world.Close();
            }
        }),

        // After `RemoveBot` the record and its set are gone (558-574
        // removes the record; nothing carries the tags over) and the add
        // refuses again.
        ("tag-add-after-remove", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.AddTagToBot(bot, "fast", owner));
                Probe(() => world.Bots.RemoveBot(bot, owner));
                AppendBotGateVerdicts(run, world, bot);
                Probe(() => world.Bots.AddTagToBot(bot, "fast", owner));
                AppendBotTagVerdicts(run, world, bot);
                run.Flag("has_fast", world.Bots.BotHasTag(bot, "fast"));
            }
            finally
            {
                world.Close();
            }
        }),

        // The remove (1715-1720) takes the tag out under the same gate: the
        // owner's remove empties the set.
        ("tag-remove-owner", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.AddTagToBot(bot, "fast", owner));
                Probe(() => world.Bots.RemoveTagFromBot(bot, "fast", owner));
                AppendBotTagVerdicts(run, world, bot);
                run.Flag("has_fast", world.Bots.BotHasTag(bot, "fast"));
            }
            finally
            {
                world.Close();
            }
        }),

        // A tag the record does not hold removes nothing (1719: `Remove` on
        // a miss) and the tag beside it stays.
        ("tag-remove-missing", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.AddTagToBot(bot, "fast", owner));
                Probe(() => world.Bots.RemoveTagFromBot(bot, "quick", owner));
                AppendBotTagVerdicts(run, world, bot);
                run.Flag("has_quick", world.Bots.BotHasTag(bot, "quick"));
            }
            finally
            {
                world.Close();
            }
        }),

        // The gate guards the remove too (1717): a stranger's remove leaves
        // the owner's tag — and the reads, which take no caller at all
        // (1722-1727, 1729-1734), still answer it. The asymmetry is the
        // signature's: the writes gate, the reads do not.
        ("tag-read-takes-no-caller", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.AddTagToBot(bot, "fast", owner));
                Probe(() => world.Bots.RemoveTagFromBot(bot, "fast", UUID.Random()));
                run.Flag("has_fast", world.Bots.BotHasTag(bot, "fast"));
                AppendBotTagVerdicts(run, world, bot);
            }
            finally
            {
                world.Close();
            }
        }),

        // The nil caller's remove passes and takes the tag.
        ("tag-remove-nil-caller", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.AddTagToBot(bot, "fast", owner));
                Probe(() => world.Bots.RemoveTagFromBot(bot, "fast", UUID.Zero));
                AppendBotTagVerdicts(run, world, bot);
                run.Flag("has_fast", world.Bots.BotHasTag(bot, "fast"));
            }
            finally
            {
                world.Close();
            }
        }),

        // After `RemoveBot` the reads answer as for an unknown bot: false
        // and empty (1724-1725, 1730-1731).
        ("tag-read-after-remove", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.AddTagToBot(bot, "fast", owner));
                Probe(() => world.Bots.RemoveBot(bot, owner));
                run.Flag("has_fast", world.Bots.BotHasTag(bot, "fast"));
                AppendBotTagVerdicts(run, world, bot);
            }
            finally
            {
                world.Close();
            }
        }),

        // Three tags in the order the pin's hash set gave them, added quick,
        // alpha and mid: `Tags.ToList()` (1733) over a `HashSet<string>` (67)
        // enumerates the live slots in index order, and over the small sets
        // this holds that is the insertion order. The recording now keeps it
        // raw, because `LSLSystemAPI.cs` 19454 hands the list to a script and
        // the script's own list keeps the order it came in.
        ("tag-get-raw", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.AddTagToBot(bot, "quick", owner));
                Probe(() => world.Bots.AddTagToBot(bot, "alpha", owner));
                Probe(() => world.Bots.AddTagToBot(bot, "mid", owner));
                AppendBotTagVerdicts(run, world, bot);
            }
            finally
            {
                world.Close();
            }
        }),

        // The same removal-then-insertion over the record's tag set (67), and
        // the same three readings: `RemoveTagFromBot` (1715-1720) frees the
        // first slot of the `HashSet<string>`, `AddTagToBot` (1708-1713) takes
        // it again rather than appending, so the answer is delta, beta, gamma.
        // A `Vec` that removes and pushes answers beta, gamma, delta, and an
        // ordinal sort answers beta, delta, gamma.
        ("tag-remove-then-add", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                Probe(() => world.Bots.AddTagToBot(bot, "alpha", owner));
                Probe(() => world.Bots.AddTagToBot(bot, "beta", owner));
                Probe(() => world.Bots.AddTagToBot(bot, "gamma", owner));
                Probe(() => world.Bots.RemoveTagFromBot(bot, "alpha", owner));
                Probe(() => world.Bots.AddTagToBot(bot, "delta", owner));
                AppendBotTagVerdicts(run, world, bot);
            }
            finally
            {
                world.Close();
            }
        }),

        // --- GetBotsWithTag: BotManager.cs 1736-1754 ---------------------------

        // Two of three bots carry the tag: the walk (1742-1752) answers both
        // and not the third, and the count is not every bot's — the answer
        // a tag no bot carries gets the way the empty tag gets all of them.
        ("tag-bots-with-two-of-three", run =>
        {
            var (world, bot1, owner, _, _) = BotActionsScene();
            try
            {
                UUID bot2 = CreateOne(world, owner);
                UUID bot3 = CreateOne(world, owner);
                Probe(() => world.Bots.AddTagToBot(bot1, "fast", owner));
                Probe(() => world.Bots.AddTagToBot(bot2, "fast", owner));
                Probe(() => world.Bots.AddTagToBot(bot3, "slow", owner));
                List<UUID> answer = world.Bots.GetBotsWithTag("fast");
                AppendBotsWithTagVerdicts(run, world, new[] { bot1, bot2, bot3 }, answer);
            }
            finally
            {
                world.Close();
            }
        }),

        // The empty tag is every bot (1740 → `GetAllBots` 601-605): the
        // comment at 1738-1739 says no bot carries "" as a tag, and the
        // door can put one there — this scenario puts it there and records
        // that the empty query still answers every record, tagged or not.
        ("tag-bots-with-empty-tag", run =>
        {
            var (world, bot1, owner, _, _) = BotActionsScene();
            try
            {
                UUID bot2 = CreateOne(world, owner);
                Probe(() => world.Bots.AddTagToBot(bot1, "", owner));
                Probe(() => world.Bots.AddTagToBot(bot2, "fast", owner));
                List<UUID> answer = world.Bots.GetBotsWithTag("");
                AppendBotsWithTagVerdicts(run, world, new[] { bot1, bot2 }, answer);
            }
            finally
            {
                world.Close();
            }
        }),

        // A tag no bot carries answers the empty list (1742-1752 finds no
        // match), and zero is not every bot's answer while the session
        // holds bots.
        ("tag-bots-with-unknown-tag", run =>
        {
            var (world, bot1, owner, _, _) = BotActionsScene();
            try
            {
                UUID bot2 = CreateOne(world, owner);
                Probe(() => world.Bots.AddTagToBot(bot1, "fast", owner));
                List<UUID> answer = world.Bots.GetBotsWithTag("quick");
                AppendBotsWithTagVerdicts(run, world, new[] { bot1, bot2 }, answer);
            }
            finally
            {
                world.Close();
            }
        }),

        // The bot dictionary's own order after a removal and a create, which is
        // the order `GetAllBots()` (601-605) hands out and so the order the
        // empty tag's answer carries. `RemoveBot` (558-574) drops the record at
        // 174's index and the next `CreateBot` takes that index rather than the
        // end, so the fourth bot answers at position one between the first and
        // the third and not at position three. The ids are random per run, so
        // the positions are the only form this can be recorded in, and
        // `LSLSystemAPI.cs` 19466 is where a script reads them.
        ("bots-list-position-after-removal", run =>
        {
            var (world, bot1, owner, _, _) = BotActionsScene();
            try
            {
                UUID bot2 = CreateOne(world, owner);
                UUID bot3 = CreateOne(world, owner);
                Probe(() => world.Bots.RemoveBot(bot2, owner));
                UUID bot4 = CreateOne(world, owner);
                List<UUID> answer = world.Bots.GetBotsWithTag("");
                AppendBotsWithTagVerdicts(run, world, new[] { bot1, bot2, bot3, bot4 }, answer);
            }
            finally
            {
                world.Close();
            }
        }),

        // --- RemoveBotsWithTag: BotManager.cs 1756-1776 ------------------------

        // The owner filter (1763) and the tag match (1767-1768) together
        // take the two bots the caller owns with the tag, through `RemoveBot`
        // (1774-1775 → 558-574): record, module entry, presence and the
        // persistence notice (572) all go, and the other owner's same-tagged
        // bot and this owner's untagged bot stay.
        ("tag-remove-bots-with-owner", run =>
        {
            var (world, bot1, owner, _, _) = BotActionsScene();
            try
            {
                UUID bot2 = CreateOne(world, owner);
                UUID stranger = UUID.Random();
                SeatOwner(world.Scene, stranger, "stranger-look");
                UUID bot3 = CreateOne(world, stranger);
                UUID bot4 = CreateOne(world, owner);
                Probe(() => world.Bots.AddTagToBot(bot1, "fast", owner));
                Probe(() => world.Bots.AddTagToBot(bot2, "fast", owner));
                Probe(() => world.Bots.AddTagToBot(bot3, "fast", stranger));
                Probe(() => world.Bots.RemoveBotsWithTag("fast", owner));
                AppendIdGoneVerdicts(run, world, 0, bot1);
                AppendIdGoneVerdicts(run, world, 1, bot2);
                AppendIdGoneVerdicts(run, world, 2, bot3);
                AppendIdGoneVerdicts(run, world, 3, bot4);
                run.Num("persistence_notified", world.Persistence.Removed.Count);
                run.Num("records_left", BotDataCount(world.Bots));
            }
            finally
            {
                world.Close();
            }
        }),

        // The literal match (1767-1768) is `Contains`, not the empty query's
        // every-bot reading: removing the "" tag takes the bot that carries
        // it and leaves the one that does not, for the same owner. A port
        // that routed the empty tag to `GetBotsWithTag`'s branch would take
        // both.
        ("tag-remove-bots-with-empty-tag", run =>
        {
            var (world, bot1, owner, _, _) = BotActionsScene();
            try
            {
                UUID bot2 = CreateOne(world, owner);
                Probe(() => world.Bots.AddTagToBot(bot1, "", owner));
                Probe(() => world.Bots.AddTagToBot(bot2, "fast", owner));
                Probe(() => world.Bots.RemoveBotsWithTag("", owner));
                AppendIdGoneVerdicts(run, world, 0, bot1);
                AppendIdGoneVerdicts(run, world, 1, bot2);
                run.Num("persistence_notified", world.Persistence.Removed.Count);
            }
            finally
            {
                world.Close();
            }
        }),

        // No match, nothing removed (1759-1771 fills no id and 1774-1775
        // removes none): both bots stay and no notice runs.
        ("tag-remove-bots-with-none", run =>
        {
            var (world, bot1, owner, _, _) = BotActionsScene();
            try
            {
                UUID bot2 = CreateOne(world, owner);
                Probe(() => world.Bots.AddTagToBot(bot1, "fast", owner));
                Probe(() => world.Bots.RemoveBotsWithTag("slow", owner));
                AppendIdGoneVerdicts(run, world, 0, bot1);
                AppendIdGoneVerdicts(run, world, 1, bot2);
                run.Num("persistence_notified", world.Persistence.Removed.Count);
                run.Num("records_left", BotDataCount(world.Bots));
            }
            finally
            {
                world.Close();
            }
        }),

        // --- all doors over one bot ---------------------------------------------

        // One bot through every door in one order: two saves under two
        // looks, the list and the change doors moving between them, the tag
        // set built and cut, and the remove — with the store's fate at each
        // step, so a port that conflates two of the doors fails a line here
        // that passes in every family above.
        ("all-outfits-tags-over-one-bot", run =>
        {
            var (world, bot, owner, _, _) = BotActionsScene();
            try
            {
                RetagBot(world, bot, "first-look");
                Probe(() => world.Bots.SaveBotOutfit(bot, "summer", owner, out _));
                RetagBot(world, bot, "second-look");
                Probe(() => world.Bots.SaveBotOutfit(bot, "winter", owner, out _));
                Probe(() => world.Bots.AddTagToBot(bot, "quick", owner));
                Probe(() => world.Bots.AddTagToBot(bot, "alpha", owner));
                AppendOutfitListVerdicts(run, world.Bots.GetBotOutfitsByOwner(owner));
                AppendBotTagVerdicts(run, world, bot);
                world.Log.Reset();
                string reason = "not run";
                Probe(() => world.Bots.ChangeBotOutfit(bot, "summer", owner, out reason));
                run.Flag("summer_applied", reason is null);
                run.Set("seat_after_summer", SeatAppearanceTag(world.Scene, bot));
                Probe(() => world.Bots.ChangeBotOutfit(bot, "winter", owner, out reason));
                run.Flag("winter_applied", reason is null);
                run.Set("seat_after_winter", SeatAppearanceTag(world.Scene, bot));
                run.Num("send_appearance_calls", world.Log.CountOf("send-appearance"));
                Probe(() => world.Bots.RemoveTagFromBot(bot, "alpha", owner));
                run.Flag("has_alpha", world.Bots.BotHasTag(bot, "alpha"));
                run.Flag("has_quick", world.Bots.BotHasTag(bot, "quick"));
                Probe(() => world.Bots.RemoveOutfitFromDatabase(owner, "winter"));
                run.Num("saved_entries", OutfitMapEntries(world.Bots, "m_savedOutfits", owner));
                Probe(() => world.Bots.ChangeBotOutfit(bot, "winter", owner, out reason));
                run.Set("winter_removed_reason", reason ?? "<null>");
                Probe(() => world.Bots.ChangeBotOutfit(bot, "summer", owner, out reason));
                run.Flag("summer_still_applied", reason is null);
                run.Num("persistence_before_remove", world.Persistence.Removed.Count);
                Probe(() => world.Bots.RemoveBot(bot, owner));
                run.Num("persistence_notified", world.Persistence.Removed.Count);
                run.Flag("has_quick_after_remove", world.Bots.BotHasTag(bot, "quick"));
                run.Num("tag_count_after_remove", world.Bots.GetBotTags(bot).Count);
                run.Num("outfit_count_after_remove", world.Bots.GetBotOutfitsByOwner(owner).Count);
            }
            finally
            {
                world.Close();
            }
        }),
    };

    static string RenderBotOutfitsTags(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/IBotManager.cs\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/INPCModule.cs\n");
        text.Append("doubles Scene ScenePresence NPCAvatar AuthenticateHandler AvatarAppearance IAttachmentsModule IAvatarFactoryModule CallLog BotPersistenceManager MainConsole ICommandConsole StubConsole\n");
        text.Append("sender BotManager.SaveOutfitToDatabase BotManager.RemoveBot BotManager.SaveBotOutfit BotManager.RemoveOutfitFromDatabase BotManager.ChangeBotOutfit BotManager.GetBotOutfitsByOwner BotManager.AddTagToBot BotManager.RemoveTagFromBot BotManager.BotHasTag BotManager.GetBotTags BotManager.GetBotsWithTag BotManager.RemoveBotsWithTag NPCModule.SetNPCAppearance NPCModule.GetNPC\n");
        text.Append("module-section [NPC]\n");
        foreach ((string id, Action<CreateRun> run) in BotOutfitsTagsScenarios())
        {
            var verdicts = new CreateRun();
            run(verdicts);
            text.Append("scenario ").Append(id).Append('\n');
            foreach (string line in verdicts.Lines)
                text.Append(line).Append('\n');
        }
        return text.ToString();
    }

    // --- Q639 (P5.47b): bot collision registration ----------------------------

    /// <summary>
    /// A bot and its owner in a fresh doubled region with the navigation poll
    /// stopped — the arrangement Q634's scenarios take, `StopNavPoll` before
    /// every probe, and here a necessity rather than a precaution: `Initialise`
    /// (184-197, timer at 191-195) starts a real 500 ms timer whose handler ends
    /// in the lazy attach (823-836), so a live timer could bridge a bot between
    /// two verdicts of one scenario and make the recording nondeterministic. The
    /// owner is seated because `CreateBot` finds the owner's scene (440-442), and
    /// the bot comes back through `CreateOne`.
    ///
    /// The returned presence has no physics actor: the doubled
    /// `ScenePresence.PhysicsActor` (BotStubs.cs 787-788) is an unset auto
    /// property, so a bot straight out of a create is not physical and the
    /// not-physical case is the default one. A scenario gives the presence an
    /// actor to make the physical case, as Q634's follow scenarios do for the
    /// jump branch (`follow-jump`, `follow-jump-unblocked`).
    /// </summary>
    static (BotWorld World, UUID Bot, UUID Owner, ScenePresence Presence) CollisionScene()
    {
        var world = NewBotWorld();
        StopNavPoll(world);
        UUID owner = UUID.Random();
        SeatOwner(world.Scene, owner, "owner-look");
        UUID bot = CreateOne(world, owner);
        return (world, bot, owner, world.Scene.GetScenePresence(bot));
    }

    /// <summary>
    /// A collision host the scenarios can tell apart. `BotRegisterForCollisionEvents`
    /// (1801-1807) stores the reference and never looks the group up in the
    /// scene, so nothing else is needed to register one; the root part the
    /// delivery reads (880) belongs to the row after this one.
    /// </summary>
    static SceneObjectGroup CollisionHost() => new() { UUID = UUID.Random() };

    /// <summary>
    /// A physics actor for a presence to carry, the way Q634's jump scenarios
    /// seat one. Every actor a scenario builds is a distinct object, so
    /// the reference comparisons below tell two actors apart and not merely
    /// "some actor".
    /// </summary>
    static StubPhysicsActor CollisionActor() => new();

    /// <summary>
    /// The registration state one record carries, under a prefix. `data` must be
    /// the record itself, held before a remove: `RemoveBot` (569-570) and
    /// `RemoveRegion` (244) drop the map's reference while the object stays
    /// readable, and the two removal scenarios read the bridge fields off the
    /// object they held. `host` is the group the scenario means the record to
    /// hold, so a null expectation asks for no host and `host_is_the_group`
    /// then reads the same true as `host_null`.
    ///
    /// The subscriber lines are the only ones that witness the `+=` and the `-=`
    /// themselves. A non-null `CollisionHandler` says the pin built a delegate
    /// (860), not that it attached it (861), and a null one after
    /// `UnsubscribeBotCollision` (864-870) says the field was cleared, not that
    /// the actor was left carrying it; the counts and the identity check read the
    /// doubled actors' own event (BotStubs.cs 94-95) for both.
    /// `actor_subscribers` counts the subscribers of the actor the record names
    /// and `presence_actor_subscribers` those of the one the presence still
    /// carries. The two are the same object while a bridge is up and diverge
    /// after an unsubscribe, because 869 nulls the record's field: only the
    /// second line can say the actor the bot walks on around lost its subscriber.
    /// `-1` is the presence carrying no actor at all, the convention `NavState`
    /// uses for the pin's null list.
    /// </summary>
    static void CollisionState(
        CreateRun run, string prefix, object data, SceneObjectGroup host, ScenePresence presence)
    {
        SceneObjectGroup stored = BotDataField(data, "CollisionEventHost") as SceneObjectGroup;
        PhysicsActor actor = BotDataField(data, "CollisionPhysActor") as PhysicsActor;
        object handler = BotDataField(data, "CollisionHandler");
        run.Flag(prefix + "host_null", stored is null);
        run.Flag(prefix + "host_is_the_group", ReferenceEquals(stored, host));
        run.Flag(prefix + "bridge_actor_null", actor is null);
        run.Flag(prefix + "bridge_actor_is_presence_actor",
            actor is not null && presence is not null && ReferenceEquals(actor, presence.PhysicsActor));
        run.Flag(prefix + "handler_null", handler is null);
        Delegate[] subscribed = actor?.CollisionSubscribers ?? Array.Empty<Delegate>();
        run.Num(prefix + "actor_subscribers", subscribed.Length);
        bool attached = false;
        foreach (Delegate entry in subscribed)
            attached |= ReferenceEquals(entry, handler);
        run.Flag(prefix + "handler_attached", handler is not null && attached);
        PhysicsActor held = presence?.PhysicsActor;
        run.Num(prefix + "presence_actor_subscribers",
            held is null ? -1 : held.CollisionSubscribers.Length);
    }

    /// <summary>
    /// The Q639 scenarios: the pinned `BotManager`'s two collision-registration
    /// doors (`BotRegisterForCollisionEvents` 1801-1807,
    /// `BotDeregisterFromCollisionEvents` 1809-1815), the lazy attach the
    /// navigation poll makes for a bot that registered before it was physical
    /// (823-836 over `SubscribeBotCollision` 852-862), and the two removal paths
    /// that unsubscribe (`RemoveBot` 564, `RemoveRegion` 242, both through
    /// `UnsubscribeBotCollision` 864-870).
    ///
    /// Both doors are void (1801, 1809), so the record's three fields and the
    /// actor's own subscription are the whole of what one order can be recorded
    /// as, and each scenario states the record before and after the door rather
    /// than a return value. Every value is a relation or a flag: the host groups,
    /// the actors and the bot ids are drawn per run.
    ///
    /// The gate is `GetBotWithPermission` (276-282) over `CheckPermissions`
    /// (451-467 and its private half 482-486), the same gate Q636's five doors
    /// and Q637's four read, so it is recorded per door here too: a port that
    /// lifted the gate into one helper and dropped it from the deregister would
    /// pass a shared gate test and fail its own.
    ///
    /// Three of the pin's own shapes are recorded rather than smoothed over.
    /// Deregister ignores its `hostGroup` argument and clears whatever host the
    /// record holds (`collision-deregister-ignores-host-argument`). `RemoveBot`
    /// unsubscribes without clearing `CollisionEventHost`, where the deregister
    /// door clears both (`collision-remove-after-register`). And a nil caller
    /// passes the gate (484) rather than failing it, so it registers where a
    /// stranger does not (`collision-register-nil-caller`,
    /// `collision-deregister-nil-caller`).
    ///
    /// Not recorded here: the path-event list `PathEventScripts` (102), which
    /// `CreateBot` (427-429) and `RespawnBot` (468-469) fill through
    /// `BotRegisterForPathUpdateEvents` (1782-1791) and Q631's `session.txt`
    /// already reads; the two delivery fields `CollisionLast` and
    /// `LandCollideLast` (133-134) and the mask `COLLISION_EVENT_MASK` (170-172),
    /// which belong to Q842b's collision delivery; and
    /// `OnBotCollision` (876 onward), which no scenario raises.
    /// </summary>
    static List<(string Id, Action<CreateRun> Run)> BotCollisionScenarios() => new()
    {
        // --- the create itself: BotManager.cs 423-431, 434-446 ---------------

        // What a bot is in the instant the door returns it. `CreateBot` fills the
        // *path* list (427-429) and never touches `CollisionEventHost`, so the
        // record holds no host and no bridge, and the presence holds no actor.
        // Every other scenario here starts from this state, and it is recorded so
        // the two register scenarios below have something to be read against.
        ("collision-create-registers-no-host", run =>
        {
            var (world, bot, _, presence) = CollisionScene();
            try
            {
                AppendBotGateVerdicts(run, world, bot);
                run.Flag("presence_actor_null", presence.PhysicsActor is null);
                CollisionState(run, "created_", BotDataOf(world.Bots, bot), null, presence);
            }
            finally
            {
                world.Close();
            }
        }),

        // --- the register door: BotManager.cs 1801-1807 ----------------------

        // The door over a physical bot. The host is stored as the group the
        // caller passed (1805) and `SubscribeBotCollision` attaches at once: the
        // record's actor is the presence's own actor by reference (855-859) and
        // the record's handler is the one delegate the actor now carries (860-
        // 861). One subscriber, because the bridge is attached once.
        ("collision-register-physical", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                AppendBotGateVerdicts(run, world, bot);
                CollisionState(run, "registered_", BotDataOf(world.Bots, bot), host, presence);
            }
            finally
            {
                world.Close();
            }
        }),

        // The door over a bot with no physics actor — the state a create leaves
        // every bot in. The host is still stored, because 1805 runs before the
        // subscribe, and `SubscribeBotCollision` returns at 857 without touching
        // either bridge field. This is the case the lazy attach below exists for.
        ("collision-register-without-physics", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                CollisionState(run, "registered_", BotDataOf(world.Bots, bot), host, presence);
                run.Flag("presence_actor_null", presence.PhysicsActor is null);
            }
            finally
            {
                world.Close();
            }
        }),

        // The other half of 856's null-conditional: `GetBotSP` (317-321), which
        // 855 calls, reads the presence through the record's stored scene, so a
        // record whose presence is gone answers no actor and bridges nothing,
        // reaching the same two fields as the not-physical case by the other
        // route. The doubled scene's presence list is emptied here the way Q628's
        // `move-record-without-presence` empties it: no pin door removes a
        // presence and leaves the record behind. The poll runs too, so the retry
        // cannot bridge a bot the scene no longer holds.
        ("collision-register-without-presence", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                world.Scene.Presences.Remove(bot);
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                CollisionState(run, "registered_", BotDataOf(world.Bots, bot), host, presence);
                NavPoll(world);
                CollisionState(run, "after_poll_", BotDataOf(world.Bots, bot), host, presence);
                run.Flag("presence_absent", world.Scene.GetScenePresence(bot) is null);
            }
            finally
            {
                world.Close();
            }
        }),

        // The door called twice over a physical bot. The second call stores the
        // host again (1805) and `SubscribeBotCollision` returns at 854 because
        // the handler is already there, so the delegate instance the record holds
        // is the one it held before and the actor still carries exactly one
        // subscriber: a port that attached unconditionally would leave two, and a
        // port that rebuilt the handler would leave a different instance.
        ("collision-register-twice-attached", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                object handler = BotDataField(BotDataOf(world.Bots, bot), "CollisionHandler");
                CollisionState(run, "first_", BotDataOf(world.Bots, bot), host, presence);
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                CollisionState(run, "second_", BotDataOf(world.Bots, bot), host, presence);
                run.Flag("handler_instance_unchanged",
                    ReferenceEquals(handler, BotDataField(BotDataOf(world.Bots, bot), "CollisionHandler")));
            }
            finally
            {
                world.Close();
            }
        }),

        // The door with a second, different group. 1805 overwrites
        // unconditionally, so the stored host is the second group, and the bridge
        // is left alone: the handler and the actor it sits on are the first
        // registration's and the actor still carries one subscriber. The pin does
        // not compare the group it is given against the one the record holds, and
        // does not bridge onto a second actor.
        ("collision-register-second-host-wins", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                SceneObjectGroup first = CollisionHost();
                SceneObjectGroup second = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, first, owner));
                object handler = BotDataField(BotDataOf(world.Bots, bot), "CollisionHandler");
                object actor = BotDataField(BotDataOf(world.Bots, bot), "CollisionPhysActor");
                CollisionState(run, "first_", BotDataOf(world.Bots, bot), first, presence);
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, second, owner));
                CollisionState(run, "second_", BotDataOf(world.Bots, bot), second, presence);
                run.Flag("host_is_not_the_first_group",
                    !ReferenceEquals(BotDataField(BotDataOf(world.Bots, bot), "CollisionEventHost"), first));
                run.Flag("handler_instance_unchanged",
                    ReferenceEquals(handler, BotDataField(BotDataOf(world.Bots, bot), "CollisionHandler")));
                run.Flag("bridge_actor_unchanged",
                    ReferenceEquals(actor, BotDataField(BotDataOf(world.Bots, bot), "CollisionPhysActor")));
            }
            finally
            {
                world.Close();
            }
        }),

        // --- the lazy attach: BotManager.cs 823-836, 852-862 -----------------

        // The poll's own work for this row. The bot registered while it had no
        // actor, then the actor appeared and one hand-driven poll ran: the
        // collect test is `CollisionEventHost != null && CollisionHandler == null`
        // (830), so this record is collected and attached. The host the door
        // stored is still the host — the poll never writes it — and the record's
        // actor is now the presence's own. Before the poll the same record
        // answers no bridge, which is what makes the two halves evidence.
        ("collision-lazy-attach", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                CollisionState(run, "before_actor_", BotDataOf(world.Bots, bot), host, presence);
                presence.PhysicsActor = CollisionActor();
                NavPoll(world);
                CollisionState(run, "after_poll_", BotDataOf(world.Bots, bot), host, presence);
            }
            finally
            {
                world.Close();
            }
        }),

        // The poll's filter (830), read on both sides at once. The first bot is
        // registered and physical, so the door bridged it before the poll ran;
        // the second is created, given an actor and never registered, so it has
        // no host and the poll must collect nothing for it. One poll then leaves
        // the first bot's handler instance and its single subscriber untouched and
        // attaches nothing to the second: a port that bridged every physical bot
        // fails the second half, and one that re-subscribed on every poll fails
        // the first.
        ("collision-lazy-attach-skips-hostless", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                object handler = BotDataField(BotDataOf(world.Bots, bot), "CollisionHandler");
                UUID second = CreateOne(world, owner);
                ScenePresence secondSp = world.Scene.GetScenePresence(second);
                secondSp.PhysicsActor = CollisionActor();
                NavPoll(world);
                CollisionState(run, "registered_", BotDataOf(world.Bots, bot), host, presence);
                CollisionState(run, "hostless_", BotDataOf(world.Bots, second), null, secondSp);
                run.Flag("handler_instance_unchanged",
                    ReferenceEquals(handler, BotDataField(BotDataOf(world.Bots, bot), "CollisionHandler")));
                run.Num("records", BotDataCount(world.Bots));
            }
            finally
            {
                world.Close();
            }
        }),

        // --- the deregister door: BotManager.cs 1809-1815 --------------------

        // The door over a bridged bot. The host is nulled (1813) and
        // `UnsubscribeBotCollision` takes the record's own handler off the actor
        // it subscribed (866-867) and clears both fields (868-869), so the actor
        // the presence still carries has no subscriber left and the record names
        // no actor. The presence keeps its actor: the door detaches a
        // subscription, it does not take the physics away.
        ("collision-deregister", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                CollisionState(run, "registered_", BotDataOf(world.Bots, bot), host, presence);
                Probe(() => world.Bots.BotDeregisterFromCollisionEvents(bot, host, owner));
                CollisionState(run, "deregistered_", BotDataOf(world.Bots, bot), null, presence);
                run.Flag("presence_actor_still_set", presence.PhysicsActor is not null);
            }
            finally
            {
                world.Close();
            }
        }),

        // The pin's quirk, in both of its forms. `BotDeregisterFromCollisionEvents`
        // (1809-1815) takes a `hostGroup` and never reads it: 1813 nulls whatever
        // host the record holds and 1814 unsubscribes whatever it holds, so a
        // group the bot was never registered to clears the same registration as
        // the group it was. The second stage registers again and deregisters with
        // a null group, which the door treats identically.
        ("collision-deregister-ignores-host-argument", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                SceneObjectGroup first = CollisionHost();
                SceneObjectGroup other = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, first, owner));
                CollisionState(run, "registered_", BotDataOf(world.Bots, bot), first, presence);
                Probe(() => world.Bots.BotDeregisterFromCollisionEvents(bot, other, owner));
                CollisionState(run, "other_group_", BotDataOf(world.Bots, bot), null, presence);
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, first, owner));
                Probe(() => world.Bots.BotDeregisterFromCollisionEvents(bot, null, owner));
                CollisionState(run, "null_group_", BotDataOf(world.Bots, bot), null, presence);
            }
            finally
            {
                world.Close();
            }
        }),

        // The door over a bot that never registered. The gate admits the owner
        // (276-282, 451-467), 1813 nulls a host that is already null and
        // `UnsubscribeBotCollision` (864-870) finds no handler and clears nothing,
        // so the record survives — the door does not remove the bot — and the bot
        // is still registrable afterwards, which is the second half of "no-op".
        ("collision-deregister-never-registered", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                AppendBotGateVerdicts(run, world, bot);
                CollisionState(run, "before_", BotDataOf(world.Bots, bot), null, presence);
                Probe(() => world.Bots.BotDeregisterFromCollisionEvents(bot, CollisionHost(), owner));
                CollisionState(run, "after_", BotDataOf(world.Bots, bot), null, presence);
                presence.PhysicsActor = CollisionActor();
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                CollisionState(run, "then_registered_", BotDataOf(world.Bots, bot), host, presence);
            }
            finally
            {
                world.Close();
            }
        }),

        // --- the gate, per door: BotManager.cs 276-282, 1803, 1811 -----------

        // A stranger is refused with the record and the bridge both present,
        // which is what makes the untouched host evidence rather than a null that
        // was always null: the owner's registration stands, the intruder's group
        // is not stored and the handler instance is the owner's.
        ("collision-register-stranger", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                object handler = BotDataField(BotDataOf(world.Bots, bot), "CollisionHandler");
                CollisionState(run, "owner_", BotDataOf(world.Bots, bot), host, presence);
                UUID stranger = UUID.Random();
                SceneObjectGroup intruder = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, intruder, stranger));
                CollisionState(run, "stranger_", BotDataOf(world.Bots, bot), host, presence);
                run.Flag("caller_is_not_the_owner", stranger != world.Npc.GetOwner(bot));
                run.Flag("handler_instance_unchanged",
                    ReferenceEquals(handler, BotDataField(BotDataOf(world.Bots, bot), "CollisionHandler")));
            }
            finally
            {
                world.Close();
            }
        }),

        // A nil caller passes the gate (484: `callerID.IsZero()`), so unlike the
        // stranger above it is admitted and stores its host, and bridges because
        // the bot is physical. Recorded as what the pin does and not as a
        // refusal: the two doors share `GetBotWithPermission`, and its module
        // half treats the zero id as "anyone", the reading Q630's and Q636's own
        // nil-caller scenarios already carry.
        ("collision-register-nil-caller", run =>
        {
            var (world, bot, _, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, UUID.Zero));
                CollisionState(run, "nil_caller_", BotDataOf(world.Bots, bot), host, presence);
            }
            finally
            {
                world.Close();
            }
        }),

        // An id the session never held: `GetBot` (267-274) answers null and the
        // gate stops at 279, before the module's dictionary is read, so no record
        // is made for the ghost. The real bot is registered first and physical, so
        // the state read after the ghost's order is one a port that invented a
        // record, or that stored the ghost's group on the real bot, would change.
        ("collision-register-unknown-bot", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                UUID ghost = UUID.Random();
                SceneObjectGroup intruder = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(ghost, intruder, owner));
                run.Flag("ghost_record_absent", BotDataOf(world.Bots, ghost) is null);
                run.Flag("ghost_is_bot", world.Bots.IsBot(ghost));
                run.Flag("ghost_presence_absent", world.Scene.GetScenePresence(ghost) is null);
                CollisionState(run, "untouched_", BotDataOf(world.Bots, bot), host, presence);
            }
            finally
            {
                world.Close();
            }
        }),

        // The same three refusals on the other door, which calls the same gate at
        // 1811 of its own. A stranger leaves the owner's registration standing;
        // the nil caller is admitted and clears it; an unknown id leaves the real
        // bot alone.
        ("collision-deregister-stranger", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                object handler = BotDataField(BotDataOf(world.Bots, bot), "CollisionHandler");
                UUID stranger = UUID.Random();
                Probe(() => world.Bots.BotDeregisterFromCollisionEvents(bot, CollisionHost(), stranger));
                CollisionState(run, "stranger_", BotDataOf(world.Bots, bot), host, presence);
                run.Flag("caller_is_not_the_owner", stranger != world.Npc.GetOwner(bot));
                run.Flag("handler_instance_unchanged",
                    ReferenceEquals(handler, BotDataField(BotDataOf(world.Bots, bot), "CollisionHandler")));
            }
            finally
            {
                world.Close();
            }
        }),

        // The nil caller on this door is admitted too (484), so it clears the
        // owner's registration rather than leaving it standing.
        ("collision-deregister-nil-caller", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                CollisionState(run, "owner_", BotDataOf(world.Bots, bot), host, presence);
                Probe(() => world.Bots.BotDeregisterFromCollisionEvents(bot, host, UUID.Zero));
                CollisionState(run, "nil_caller_", BotDataOf(world.Bots, bot), null, presence);
            }
            finally
            {
                world.Close();
            }
        }),

        ("collision-deregister-unknown-bot", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                UUID ghost = UUID.Random();
                Probe(() => world.Bots.BotDeregisterFromCollisionEvents(ghost, host, owner));
                run.Flag("ghost_record_absent", BotDataOf(world.Bots, ghost) is null);
                CollisionState(run, "untouched_", BotDataOf(world.Bots, bot), host, presence);
            }
            finally
            {
                world.Close();
            }
        }),

        // --- the two removals: BotManager.cs 558-574, 229-250 ----------------

        // `RemoveBot` unsubscribes the bridge at 564 — without clearing
        // `CollisionEventHost`, which only the deregister door nulls at 1813 —
        // and drops the record at 569-570. The record object is held before the
        // call because the map lets it go: the two bridge fields read off the
        // held object are what witnesses the unsubscribe, and they read host
        // still set and the actor carrying nothing.
        ("collision-remove-after-register", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                object data = BotDataOf(world.Bots, bot);
                CollisionState(run, "registered_", data, host, presence);
                Probe(() => world.Bots.RemoveBot(bot, owner));
                AppendBotGateVerdicts(run, world, bot);
                CollisionState(run, "removed_", data, host, presence);
                run.Flag("record_absent", BotDataOf(world.Bots, bot) is null);
                run.Num("records", BotDataCount(world.Bots));
                run.Num("persistence_notified", world.Persistence.Removed.Count);
            }
            finally
            {
                world.Close();
            }
        }),

        // `RemoveRegion` unsubscribes every bot of the scene it is given (242)
        // and then drops the records (244), so both `BotData` objects are held
        // before the call. A registered bot and one that never registered are
        // here together: the first is unsubscribed and the second had nothing to
        // unsubscribe, and the scene's own `IBotManager` interface goes with
        // them (249). `DeleteNPC` (NPCModule.cs 417-449) closes each agent, so
        // both presences leave the doubled scene as well.
        ("collision-remove-region", run =>
        {
            var (world, bot, owner, presence) = CollisionScene();
            try
            {
                presence.PhysicsActor = CollisionActor();
                UUID second = CreateOne(world, owner);
                ScenePresence secondSp = world.Scene.GetScenePresence(second);
                secondSp.PhysicsActor = CollisionActor();
                SceneObjectGroup host = CollisionHost();
                Probe(() => world.Bots.BotRegisterForCollisionEvents(bot, host, owner));
                Probe(() => world.Bots.BotRegisterForCollisionEvents(second, host, owner));
                object firstData = BotDataOf(world.Bots, bot);
                object secondData = BotDataOf(world.Bots, second);
                CollisionState(run, "registered_", firstData, host, presence);
                CollisionState(run, "registered_second_", secondData, host, secondSp);
                Probe(() => world.Bots.RemoveRegion(world.Scene));
                CollisionState(run, "removed_region_", firstData, host, presence);
                CollisionState(run, "removed_region_second_", secondData, host, secondSp);
                run.Flag("first_record_absent", BotDataOf(world.Bots, bot) is null);
                run.Flag("second_record_absent", BotDataOf(world.Bots, second) is null);
                run.Num("records", BotDataCount(world.Bots));
                run.Flag("module_interface_gone",
                    world.Scene.RequestModuleInterface<IBotManager>() is null);
            }
            finally
            {
                world.Close();
            }
        }),
    };

    /// <summary>
    /// The Q639 fixture text: the stack, the doubled world, the senders, and one
    /// block per scenario. The host groups, the physics actors and the bot ids
    /// are drawn per run, so the recording carries relations — which group the
    /// record holds, whether the record's own handler is the one its actor
    /// carries — and never a drawn identity.
    /// </summary>
    static string RenderBotCollision(string revision)
    {
        var text = new StringBuilder();
        text.Append("pin ").Append(revision).Append('\n');
        text.Append("nini 0.9.2.16\n");
        text.Append("openmetaverse 1.2.9\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/IBotManager.cs\n");
        text.Append("source Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs\n");
        text.Append("source Source/OpenSim.Region.Framework/Interfaces/INPCModule.cs\n");
        text.Append("doubles Scene ScenePresence NPCAvatar AuthenticateHandler AvatarAppearance IAttachmentsModule IAvatarFactoryModule CallLog PhysicsActor StubPhysicsActor SceneObjectGroup MainConsole ICommandConsole BotPersistenceManager StubConsole\n");
        text.Append("sender BotManager.BotRegisterForCollisionEvents BotManager.BotDeregisterFromCollisionEvents BotManager.NavPollTick BotManager.CreateBot BotManager.RemoveBot BotManager.RemoveRegion BotManager.IsBot NPCModule.CreateNPC NPCModule.DeleteNPC NPCModule.GetNPC NPCModule.GetOwner NPCModule.CheckPermissions\n");
        text.Append("module-section [NPC]\n");
        foreach ((string id, Action<CreateRun> run) in BotCollisionScenarios())
        {
            var verdicts = new CreateRun();
            run(verdicts);
            text.Append("scenario ").Append(id).Append('\n');
            foreach (string line in verdicts.Lines)
                text.Append(line).Append('\n');
        }
        return text.ToString();
    }

    public static string Escape(string text)
    {
        if (text == null)
            return "";
        var builder = new StringBuilder(text.Length);
        foreach (char ch in text)
        {
            switch (ch)
            {
                case '\\': builder.Append("\\\\"); break;
                case '\n': builder.Append("\\n"); break;
                case '\r': builder.Append("\\r"); break;
                case '\t': builder.Append("\\t"); break;
                default: builder.Append(ch); break;
            }
        }
        return builder.ToString();
    }
}