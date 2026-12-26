// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Calls the pinned SitStatus (JoltScene.cs 921-954) through
// HandleJoltConsole (665-687, the shared dispatch, and 762-766, the
// sitstatus arm) and records the console text and the two tables the
// handler reads: `_avatars`, keyed by the handle the character backend
// answered as JoltScene.cs 1097-1098 does, and the scene's presence map.
//
// SitStatus makes no backend call. It reads the two tables and the
// characters' stored state and nothing else, so the scene's recording
// backend carries no recording flag and throws on any call, and a
// completed run is the proof the handler touched neither the backend nor
// Jolt.
//
// The handler's two counts are the pin's raw ones and they are not the
// same number. The header carries `byId.Count`, the count of DISTINCT
// LocalIDs over `_avatars.Values` (925-927, 930), and the closer keys off
// `roots`, the presences the walk counted (934, 950). A character whose
// LocalID matches no presence raises the header and raises nothing else; a
// child agent is skipped and counted by neither; two characters sharing a
// LocalID raise the header once. One case pins each of those.
//
// `seated` is `IsSatOnObject`, which is `ParentID != 0`
// (ScenePresence.cs 1019), and `pos=` is `AbsolutePosition`, which answers
// `m_pos` here because the presence has no PhysicsActor (ScenePresence.cs
// 563-585, 784-822) and no ParentPart (1027). The presence is one the
// constructor does not build, the Q152 precedent: those fields plus Name
// and LocalId are the ones set (1001, 1006; EntityBase.cs 43-101).
//
// Every reported character is a real JoltCharacter the pin's own
// nine-argument constructor built (JoltCharacter.cs 93-110), with the
// velocity and the two drained ground flags written by reflection as the
// per-step drain writes them (180-194), so `Position.Z`, `IsSupported`,
// `IsSliding` and `Velocity.Z` are the pin's own members' answers. The
// recording reads all four back and fails the capture when one is not the
// value the run scripted.
//
// The name is interpolated raw (945 escapes nothing) and the single
// argument Output is `Console.WriteLine(format)` and not `string.Format`
// (ConsoleBase.cs 82-85), so a brace or an apostrophe in a name stays
// literal. The pin filters no control character either, but the capturing
// console folds CR and CRLF to LF, so a name carrying one would be
// recorded folded rather than as the pin spoke it: this file refuses such
// a name instead, and the odd-name case carries the printable odd
// characters.
//
// No wall-clock field is in the text, so none is masked. The capture
// forces the invariant culture, as the sensor, avatar-status and
// vehicle-status captures do: the pin formats through CurrentCulture, so a
// locale whose decimal separator is a comma would print commas, and the
// fixture records one spelling. Every float below is an exact binary
// fraction except in the `rounding` case, which carries the ties on
// purpose.
using System.Collections;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Jolt.Backend;

namespace Ferroan.JoltConfigOracle;

static class SitStatusOracle
{
    const string Region = "North";

    /// <summary>
    /// The step the header prints (930). Non-zero on purpose: a port that
    /// hardcoded 0 would record a different header.
    /// </summary>
    const long Step = 91;

    /// <summary>
    /// The size every character case uses, so the capsule half-height is
    /// exactly 1.0 (0.5 x 0.5 x 2.0 gives radius 0.25, total half 1.0,
    /// half-height 0.75) and the positions and velocities are binary
    /// fractions the three-decimal spellings decide without a tie.
    /// </summary>
    static readonly Vector3 UnitStandSize = new(0.5f, 0.5f, 2.0f);

    /// <summary>The standing avatar and its character: one LocalID, one seat-free parent.</summary>
    const string WalkName = "WalkRoot";
    static readonly Vector3 WalkPos = new(128.5f, 256.25f, 30.0f);
    static readonly Vector3 WalkCharPos = new(128.5f, 256.25f, 29.0f);
    static readonly Vector3 WalkVelocity = new(1.5f, -2.0f, -0.25f);

    /// <summary>
    /// The seated avatar's parent, a prim LocalID the scene holds nothing
    /// for: `IsSatOnObject` is the comparison and nothing else, so the seat
    /// needs no part behind it.
    /// </summary>
    const uint SeatParent = 42;

    /// <summary>
    /// The `m_scenePresenceMap` keys, in the order the runs add their
    /// presences. `GetScenePresences` builds the walked list from
    /// `m_scenePresenceMap.Values` (SceneGraph.cs 963-985), so the key order
    /// is the order the walk at 931 answers; `Walked` reads that order back
    /// and stops if the scene walked it differently.
    /// </summary>
    static readonly string[] PresenceKeys =
    {
        "00000000-0000-0000-0000-000000000e01",
        "00000000-0000-0000-0000-000000000e02",
        "00000000-0000-0000-0000-000000000e03",
        "00000000-0000-0000-0000-000000000e04",
        "00000000-0000-0000-0000-000000000e05",
        "00000000-0000-0000-0000-000000000e06",
    };

    internal readonly record struct Texts(string Calls, string Result);

    internal static Texts Capture()
    {
        CultureInfo culture = CultureInfo.CurrentCulture;
        CultureInfo ui = CultureInfo.CurrentUICulture;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;
        ICommandConsole previous = MainConsole.Instance;
        try
        {
            Texts first = Build();
            Texts second = Build();
            if (first != second)
                throw new InvalidOperationException("sit status text differed between two reads");
            return first;
        }
        finally
        {
            CultureInfo.CurrentCulture = culture;
            CultureInfo.CurrentUICulture = ui;
            MainConsole.Instance = previous;
        }
    }

    static Texts Build()
    {
        var calls = new StringBuilder();
        Header(calls);
        var cases = new List<Case>();

        // The dispatch reads _backend once (674-675) and answers before the
        // stamp (686-687), so a null backend speaks the one line even with a
        // standing avatar and its character in the scene: a port that dropped
        // the check, or moved it after the stamp, would record a header here.
        {
            var run = new Run("no-backend", backendNull: true);
            run.AddPresence(new Presence(WalkName, 7, WalkPos, 0, false));
            run.AddCharacter(new Character(WalkName, 7, WalkCharPos, WalkVelocity, true, false));
            run.Record(
                new Present("[JOLT SCENE] no backend."),
                new Absent("sit status (step"));
            AppendRun(cases, calls, run);
        }

        // 923: a JoltScene with no OpenSim scene attached answers the one line
        // after the stamp and before the header, and reads neither table. The
        // dispatch's own null-backend line is not reached, so this case has a
        // backend and no scene.
        {
            var run = new Run("no-scene", sceneNull: true);
            run.Record(
                new Present("[JOLT SCENE] no scene."),
                new Absent("sit status (step"),
                new Absent("no root avatars"));
            AppendRun(cases, calls, run);
        }

        // 930 and 951: the empty region prints the header with both raw counts
        // at zero and the no-root line, and not the legend. A port that
        // returned early after the header, or that printed the legend here,
        // records differently.
        {
            var run = new Run("empty-region");
            run.Record(
                new Present("(step 91, 0 physics character(s) live):"),
                new Present("  no root avatars in the region - log in first."),
                new Absent("SEATED avatars have no physics body"));
            AppendRun(cases, calls, run);
        }

        // The standing arm (942): a root whose LocalID is in `byId`. The
        // character line prints (947) and the walk's own verdict closes it (948).
        {
            var run = new Run("standing");
            run.AddPresence(new Presence(WalkName, 7, WalkPos, 0, false));
            run.AddCharacter(new Character(WalkName, 7, WalkCharPos, WalkVelocity, true, false));
            run.Record(
                new Present("(step 91, 1 physics character(s) live):"),
                new Present("seated=N parentId=0"),
                new Present("hasCharacter=Y"),
                new Present("PASS: WALKING -> character present (walking model live)"),
                new Present("pos=(128.50,256.25,30.000)"),
                new Present("character: Z=29.000 supported=Y sliding=N vZ=-0.250"),
                new Lines("        character:", 1),
                new Lines("  id=", 1),
                new Absent("no root avatars"));
            AppendRun(cases, calls, run);
        }

        // The seated arm with the character gone (941): `seated=Y` is
        // `parentId=42` and nothing else, the character line is absent, and the
        // verdict is the PASS. A port that printed the character line for a
        // missing character, or that keyed `byId` off the handle rather than
        // the LocalID, records differently.
        {
            var run = new Run("seated");
            run.AddPresence(new Presence("SitRoot", 8, new Vector3(10.5f, 20.25f, 3.0f), SeatParent, false));
            run.Record(
                new Present("(step 91, 0 physics character(s) live):"),
                new Present("seated=Y parentId=42"),
                new Present("hasCharacter=N"),
                new Present("PASS: SEATED -> character removed (no gravity / ground-detection / movement)"),
                new Present("pos=(10.50,20.25,3.000)"),
                new Absent("        character:"),
                new Absent("no root avatars"));
            AppendRun(cases, calls, run);
        }

        // The FAIL arm (940): seated AND a character alive. This is the state
        // the handler exists to catch, so it is recorded rather than argued.
        {
            var run = new Run("seated-fail");
            run.AddPresence(new Presence("SitRoot", 8, new Vector3(10.5f, 20.25f, 3.0f), SeatParent, false));
            run.AddCharacter(new Character("SitRoot", 8, new Vector3(10.5f, 20.25f, 2.75f), new Vector3(0f, 0f, -0.5f), false, true));
            run.Record(
                new Present("seated=Y parentId=42"),
                new Present("FAIL: SEATED but a physics character is still alive (suspend did not take)"),
                new Present("character: Z=2.750 supported=N sliding=Y vZ=-0.500"),
                new Lines("        character:", 1),
                new Absent("PASS:"));
            AppendRun(cases, calls, run);
        }

        // The fourth arm (943): not seated and no character, the note. Distinct
        // from the seated PASS by `seated=N`, and from the WALKING PASS by the
        // missing character.
        {
            var run = new Run("no-character");
            run.AddPresence(new Presence("AloneRoot", 9, new Vector3(64.25f, 32.5f, 12.0f), 0, false));
            run.Record(
                new Present("seated=N parentId=0"),
                new Present("note: not seated and no character (not yet physical / mid-transition)"),
                new Present("pos=(64.25,32.50,12.000)"),
                new Absent("PASS:"),
                new Absent("        character:"));
            AppendRun(cases, calls, run);
        }

        // The mixed region: four roots reaching all four verdicts, plus a fifth
        // character whose LocalID matches no presence. The header counts three
        // characters and the walk prints two, so the two raw counts and the
        // unreported character are all in one body.
        {
            var run = new Run("mixed");
            run.AddPresence(new Presence(WalkName, 7, WalkPos, 0, false));
            run.AddPresence(new Presence("SitRoot", 8, new Vector3(10.5f, 20.25f, 3.0f), SeatParent, false));
            run.AddPresence(new Presence("BadRoot", 11, new Vector3(70.125f, 80.5f, 4.0f), SeatParent, false));
            run.AddPresence(new Presence("AloneRoot", 9, new Vector3(64.25f, 32.5f, 12.0f), 0, false));
            run.AddCharacter(new Character(WalkName, 7, WalkCharPos, WalkVelocity, true, false));
            run.AddCharacter(new Character("BadRoot", 11, new Vector3(70.125f, 80.5f, 3.5f), new Vector3(0f, 0f, -1.25f), false, false));
            run.AddCharacter(new Character("GhostChar", 99, new Vector3(1.0f, 2.0f, 3.0f), Vector3.Zero, false, false));
            run.Record(
                new Present("(step 91, 3 physics character(s) live):"),
                new Present("pos=(70.13,80.50,4.000)"),
                new Present("character: Z=3.500 supported=N sliding=N vZ=-1.250"),
                new Lines("PASS: WALKING -> character present", 1),
                new Lines("PASS: SEATED -> character removed", 1),
                new Lines("FAIL: SEATED but a physics character is still alive", 1),
                new Lines("note: not seated and no character", 1),
                new Lines("  id=", 4),
                new Lines("        character:", 2),
                new Absent("'GhostChar'"),
                new Absent("no root avatars"));
            AppendRun(cases, calls, run);
        }

        // 933 and 951: a region holding only a child agent counts no root, so
        // the closer is the no-root line while the header still counts the
        // child's character. The two counts disagree on purpose, and a port
        // that used one for both records differently.
        {
            var run = new Run("child-only");
            run.AddPresence(new Presence("ChildLead", 12, new Vector3(30.0f, 40.0f, 5.0f), 0, true));
            run.AddCharacter(new Character("ChildLead", 12, new Vector3(30.0f, 40.0f, 4.5f), Vector3.Zero, true, false));
            run.Record(
                new Present("sit status (step 91, 1 physics character(s) live):"),
                new Present("  no root avatars in the region - log in first."),
                new Absent("  id="),
                new Absent("SEATED avatars have no physics body"));
            AppendRun(cases, calls, run);
        }

        // The walk order: the child is added first, so the scene walks it
        // first and the skip at 933 is decided before any root is reached. One
        // id line, and it is the root's and not the child's.
        {
            var run = new Run("child-first");
            run.AddPresence(new Presence("ChildLead", 12, new Vector3(30.0f, 40.0f, 5.0f), 0, true));
            run.AddPresence(new Presence(WalkName, 7, WalkPos, 0, false));
            run.AddCharacter(new Character(WalkName, 7, WalkCharPos, WalkVelocity, true, false));
            run.Record(
                new Lines("  id=", 1),
                new Present($"'{WalkName}'"),
                new Absent("'ChildLead'"),
                new Absent("no root avatars"));
            AppendRun(cases, calls, run);
        }

        // 925-927: `byId[a.LocalID] = a` overwrites, so two characters sharing
        // a LocalID count once and the one that wins is the last the
        // dictionary enumerated. The two carry different Z, so a port that
        // counted the slice, or that took the first, records a different body.
        {
            var run = new Run("duplicate-id");
            run.AddPresence(new Presence(WalkName, 7, WalkPos, 0, false));
            run.AddCharacter(new Character("DupFirst", 7, new Vector3(128.5f, 256.25f, 29.0f), WalkVelocity, true, false));
            run.AddCharacter(new Character("DupSecond", 7, new Vector3(128.5f, 256.25f, 11.5f), WalkVelocity, false, true));
            run.Record(
                new Present("(step 91, 1 physics character(s) live):"),
                new Lines("        character:", 1),
                new Present("character: Z=11.500 supported=N sliding=Y"),
                new Absent("Z=29.000"),
                new Absent("'DupFirst'"),
                new Absent("'DupSecond'"));
            AppendRun(cases, calls, run);
        }

        // 945's `,-6`: five LocalID widths, the shortest padded to six and the
        // longest left alone. No character, so the header counts zero and the
        // walk still prints all five.
        {
            var run = new Run("id-widths");
            run.AddPresence(new Presence("W1", 1, WalkPos, 0, false));
            run.AddPresence(new Presence("W12", 12, WalkPos, 0, false));
            run.AddPresence(new Presence("W345", 345, WalkPos, 0, false));
            run.AddPresence(new Presence("W67890", 67890, WalkPos, 0, false));
            run.AddPresence(new Presence("W1234567", 1234567, WalkPos, 0, false));
            run.Record(
                new Lines("  id=", 5),
                new Present("  id=1      'W1'"),
                new Present("  id=12     'W12'"),
                new Present("  id=345    'W345'"),
                new Present("  id=67890  'W67890'"),
                new Present("  id=1234567 'W1234567'"),
                new Present("(step 91, 0 physics character(s) live):"),
                new Present("SEATED avatars have no physics body"),
                new Absent("no root avatars"));
            AppendRun(cases, calls, run);
        }

        // 945's raw interpolation: an apostrophe, a brace pair, a space and two
        // non-ASCII letters in one name. The single argument Output is
        // Console.WriteLine and not string.Format, so all of it stays literal;
        // a port that escaped, stripped or quoted the name records differently.
        {
            var run = new Run("odd-name");
            string odd = "O'Brien {root} ÜnicDé";
            run.AddPresence(new Presence(odd, 13, WalkPos, 0, false));
            run.AddCharacter(new Character(odd, 13, WalkCharPos, WalkVelocity, true, false));
            run.Record(
                new Present($"'{odd}'"),
                new Present("hasCharacter=Y"),
                new Present("PASS: WALKING -> character present"),
                new Lines("  id=", 1));
            AppendRun(cases, calls, run);
        }

        // The stamp belongs to the root prompt (686-687). A console scoped to
        // this region gets the same handler text without it.
        {
            var run = new Run("region-scoped", regionScoped: true);
            run.AddPresence(new Presence(WalkName, 7, WalkPos, 0, false));
            run.AddCharacter(new Character(WalkName, 7, WalkCharPos, WalkVelocity, true, false));
            run.Record(
                new Absent("[JOLT SCENE] --- region"),
                new Present("(step 91, 1 physics character(s) live):"),
                new Present("pos=(128.50,256.25,30.000)"),
                new Present("PASS: WALKING -> character present"));
            AppendRun(cases, calls, run);
        }

        // Every printed number on one line, and every one of them a tie the
        // two-stage spelling has to break: 1.005 and 2.675 at two decimals,
        // 29.0005 and 100.0005 at three, and a velocity of -0.0005 whose sign
        // the rounding keeps while the magnitude moves. None of the four is
        // what its exact binary value alone would give: 1.005f sits below
        // 1.005, so a single-stage round answers 1.00 and the pin answers
        // 1.01. The recorded text is the pin's; the port reproduces it through
        // the formatter the terrain probes measured against the same runtime.
        {
            var run = new Run("rounding");
            run.AddPresence(new Presence("RoundRoot", 5, new Vector3(1.005f, 2.675f, 29.0005f), 0, false));
            run.AddCharacter(new Character("RoundRoot", 5, new Vector3(0.0005f, 0f, 100.0005f), new Vector3(0f, 0f, -0.0005f), false, true));
            run.Record(
                new Present("'RoundRoot'"),
                new Present("seated=N"),
                new Present("hasCharacter=Y"),
                new Present("pos=(1.01,2.68,29.001)"),
                new Present("character: Z=100.001 supported=N sliding=Y vZ=-0.001"),
                new Lines("  id=", 1),
                new Lines("        character:", 1));
            AppendRun(cases, calls, run);
        }

        return new Texts(calls.ToString(), Format(cases));
    }

    static void Header(StringBuilder calls)
    {
        foreach (string line in FormatHeader())
            calls.Append(line).Append('\n');
    }

    static string[] FormatHeader() =>
    [
        "format 1",
        "source JoltScene.cs 921-954",
        "dispatch JoltScene.cs 665-687",
        "dispatch JoltScene.cs 762-766",
        "source ScenePresence.cs 563-585 784-822 1001 1006 1019 1027",
        "source JoltCharacter.cs 93-110 180-194",
        "step " + Step.ToString(CultureInfo.InvariantCulture),
        "region " + Region,
    ];

    /// <summary>
    /// One claim about a recorded body. The oracle states what each case is
    /// there to pin and stops when the pinned handler's own text does not
    /// carry it, so a case cannot quietly stop discriminating.
    /// </summary>
    internal abstract record Claim
    {
        internal abstract void Check(string body, string caseName);
    }

    sealed record Present(string Needle) : Claim
    {
        internal override void Check(string body, string caseName)
        {
            if (!body.Contains(Needle, StringComparison.Ordinal))
                throw new InvalidOperationException(
                    $"case {caseName} does not carry {Needle}: {body}");
        }
    }

    sealed record Absent(string Needle) : Claim
    {
        internal override void Check(string body, string caseName)
        {
            if (body.Contains(Needle, StringComparison.Ordinal))
                throw new InvalidOperationException(
                    $"case {caseName} carries {Needle}, which its claim forbids: {body}");
        }
    }

    /// <summary>
    /// The recorded text carries the needle exactly this many times, so a case
    /// can say how many roots the walk printed and not only that it printed
    /// one.
    /// </summary>
    sealed record Lines(string Needle, int Count) : Claim
    {
        internal override void Check(string body, string caseName)
        {
            int found = 0;
            int at = 0;
            while (at < body.Length)
            {
                int next = body.IndexOf(Needle, at, StringComparison.Ordinal);
                if (next < 0)
                    break;
                found++;
                at = next + Needle.Length;
            }
            if (found != Count)
                throw new InvalidOperationException(
                    $"case {caseName} carries {Needle} {found} time(s), not {Count}: {body}");
        }
    }

    internal readonly record struct Case(string Name, string Body);

    /// <summary>
    /// One recorded run: a scene, the presences and the characters it holds,
    /// and the console text the pinned handler spoke.
    /// </summary>
    sealed class Run
    {
        internal string Name;
        internal bool SceneNull;
        internal bool BackendNull;
        internal bool RegionScoped;
        internal string Body = string.Empty;
        internal JoltScene Jolt;
        internal Scene OpenSim;
        internal CapturingConsole Console = new();

        /// <summary>
        /// The one backend the run's character constructors use. It answers a
        /// distinct handle per character, which is what `_avatars` is keyed by
        /// (JoltScene.cs 1097-1098); a backend per character would answer the
        /// same handle 1 every time and collapse them into one entry. It is not
        /// the scene's backend, so the handler's own backend stays unexpected.
        /// </summary>
        internal RecordingBackend Characters = new() { RecordManyCharacters = true };
        internal RecordingBackend Backend;
        internal readonly List<Character> Inserted = new();
        internal readonly List<(uint Key, object Character)> Entries = new();
        internal readonly List<Presence> Presences = new();

        internal Run(string name, bool sceneNull = false, bool backendNull = false, bool regionScoped = false)
        {
            Name = name;
            SceneNull = sceneNull;
            BackendNull = backendNull;
            RegionScoped = regionScoped;
            Jolt = NewScene();
            OpenSim = OpenQuiet(SceneName(name));
            if (!sceneNull)
                SetScene(Jolt, OpenSim);
            SetLong(Jolt, "_stepCount", Step);
            // No recording flag: SitStatus reads no backend, so any call throws.
            Backend = new RecordingBackend();
            if (!backendNull)
                SetBackend(Jolt, Backend);
        }

        /// <summary>
        /// Builds one real JoltCharacter through the pin's constructor and puts
        /// it in `_avatars` under the handle the run's character backend
        /// answered, as JoltScene.cs 1097-1098 does.
        /// </summary>
        internal void AddCharacter(Character entry)
        {
            object character = CharacterConstructor().Invoke(
                [
                    Jolt, Characters, entry.LocalId, NameOf(entry.Name), entry.Position,
                    UnitStandSize, 0f, false, false,
                ]);
            SetField(character, "_velocity", entry.Velocity);
            SetField(character, "_isSupported", entry.Supported);
            SetField(character, "_isSliding", entry.Sliding);

            CharacterId handle = (CharacterId)ReadField(character, "_character")!;
            if (!handle.IsValid)
                throw new InvalidOperationException(
                    $"the backend answered an invalid character handle for {entry.Name}");
            IDictionary avatars = Avatars();
            if (avatars.Contains(handle.Value))
                throw new InvalidOperationException(
                    $"two characters answered the character handle {handle.Value}; the recording keys `_avatars` by it");
            avatars[handle.Value] = character;
            Inserted.Add(entry);
            Entries.Add((handle.Value, character));
        }

        /// <summary>
        /// Adds one presence to the scene, in the order given. The scene walks
        /// them in that order (<see cref="PresenceKeys"/>), so a run that adds
        /// a child agent first records a scene whose first walked presence is
        /// not a root.
        /// </summary>
        internal void AddPresence(Presence presence)
        {
            int index = Presences.Count;
            if (index >= PresenceKeys.Length)
                throw new InvalidOperationException(
                    "this run adds more presences than PresenceKeys names");
            AddPresenceTo(
                OpenSim,
                NewPresence(
                    OpenSim,
                    NameOf(presence.Name),
                    presence.LocalId,
                    presence.Position,
                    presence.ParentId,
                    presence.Child),
                new UUID(PresenceKeys[index]));
            Presences.Add(presence);
        }

        /// <summary>
        /// The presences the scene actually holds, in the order the pin walks
        /// them: `Scene.GetScenePresences` (Scene.cs 5659) answers the list
        /// `SceneGraph` builds from `m_scenePresenceMap.Values`
        /// (SceneGraph.cs 963-985). These are the objects the handler at 931
        /// reads, not the records this file scripted, so the caller zips them
        /// with <see cref="Presences"/> position by position and records what
        /// the pin's own members answer. A scene that walked them differently
        /// would record a case that proves nothing about the walk, so the
        /// order and the count are checked here and it stops.
        /// </summary>
        internal List<ScenePresence> Walked()
        {
            var byId = new Dictionary<uint, Presence>();
            foreach (Presence presence in Presences)
                byId[presence.LocalId] = presence;
            var walked = new List<ScenePresence>();
            foreach (ScenePresence presence in OpenSim.GetScenePresences())
            {
                if (!byId.ContainsKey(presence.LocalId))
                    throw new InvalidOperationException(
                        $"the scene walked presence {presence.LocalId}, which this run did not add");
                walked.Add(presence);
            }
            if (walked.Count != Presences.Count)
                throw new InvalidOperationException(
                    $"the scene walked {walked.Count} presence(s); this run added {Presences.Count}");
            for (int index = 0; index < walked.Count; index++)
            {
                if (walked[index].LocalId != Presences[index].LocalId)
                    throw new InvalidOperationException(
                        $"the scene walked {walked[index].Name} before {Presences[index].Name}; "
                        + "the recording names the order the pin walks, so the run adds them in that order");
            }
            return walked;
        }

        /// <summary>
        /// The character objects in the order the pin's dictionary enumerated
        /// them, and a stop if that is not the order this run added them: the
        /// recording names the order the pin builds `byId` in, and a dictionary
        /// that reordered the insertion would record a case that proves nothing
        /// about which character a duplicated LocalID keeps. The caller pairs
        /// them position by position with <see cref="Inserted"/>.
        /// </summary>
        internal List<object> Enumerated()
        {
            var added = new HashSet<uint>();
            foreach ((uint key, object character) in Entries)
                added.Add(key);
            var walked = new List<object>();
            foreach (DictionaryEntry entry in Avatars())
            {
                uint key = (uint)entry.Key;
                if (!added.Contains(key))
                    throw new InvalidOperationException(
                        $"the scene enumerated character {key}, which this run did not add");
                walked.Add(entry.Value);
            }
            if (walked.Count != Entries.Count)
                throw new InvalidOperationException(
                    $"the dictionary enumerated {walked.Count} character(s); this run added {Entries.Count}");
            for (int index = 0; index < walked.Count; index++)
            {
                if (!ReferenceEquals(walked[index], Entries[index].Character))
                    throw new InvalidOperationException(
                        $"the dictionary enumerated a character this run did not add first; "
                        + "the recording names the order the pin enumerates, so the run adds them in that order");
            }
            return walked;
        }

        /// <summary>
        /// Speaks `jolt sitstatus` and returns the console text, after every
        /// claim holds. The presences, the characters and the scope must be set
        /// before this runs.
        /// </summary>
        internal string Record(params Claim[] claims)
        {
            if (RegionScoped)
                Console.Scene = OpenSim;
            MainConsole.Instance = Console;
            Console.Clear();
            MethodInfo method = typeof(JoltScene).GetMethod(
                "HandleJoltConsole", BindingFlags.Instance | BindingFlags.NonPublic)
                ?? throw new InvalidOperationException("HandleJoltConsole was not found");
            method.Invoke(Jolt, new object[] { "Physics", new[] { "jolt", "sitstatus" } });
            Body = string.Join("\n", Console.Lines);

            foreach (Claim claim in claims)
            {
                switch (claim)
                {
                    case Present present:
                        present.Check(Body, Name);
                        break;
                    case Absent absent:
                        absent.Check(Body, Name);
                        break;
                    case Lines lines:
                        lines.Check(Body, Name);
                        break;
                    default:
                        throw new InvalidOperationException($"case {Name}: claim {claim} does not hold");
                }
            }
            return Body;
        }

        IDictionary Avatars()
            => (IDictionary)typeof(JoltScene)
                .GetField("_avatars", BindingFlags.Instance | BindingFlags.NonPublic)!
                .GetValue(Jolt)!;
    }

    /// <summary>
    /// One scripted presence: the fields the walk at 931-937 selects on and the
    /// line at 945 speaks (ScenePresence.cs 1001, 1006, 1019; 784-822).
    /// </summary>
    internal sealed record Presence(
        string Name,
        uint LocalId,
        Vector3 Position,
        uint ParentId,
        bool Child);

    /// <summary>
    /// One scripted character: the constructor arguments the handler reads
    /// (JoltCharacter.cs 93-110) and the two drained flags (180-194).
    /// </summary>
    internal sealed record Character(
        string Name,
        uint LocalId,
        Vector3 Position,
        Vector3 Velocity,
        bool Supported,
        bool Sliding);

    static void AppendRun(List<Case> cases, StringBuilder calls, Run run)
    {
        // The recorded body, after every claim held: the case list is built
        // here so a run whose claims failed never reaches it.
        cases.Add(new Case(run.Name, run.Body));
        calls.Append("case ").Append(run.Name).Append('\n');
        calls.Append("console ").Append(run.RegionScoped ? "region" : "root").Append('\n');
        calls.Append("scene ")
            .Append(run.SceneNull ? "null" : run.Presences.Count == 0 ? "empty" : "present")
            .Append('\n');

        // One line per character, in the order the pin's dictionary
        // enumerated them, so the replay rebuilds `byId` the same way and the
        // header carries the count the pin counted. The objects are the ones
        // the handler reads, paired position by position with the records this
        // file scripted.
        List<object> characters = run.Enumerated();
        if (characters.Count == 0)
            calls.Append("character none\n");
        else
            for (int index = 0; index < characters.Count; index++)
                calls.Append(CharacterLine(characters[index], run.Inserted[index]));

        // One line per presence, in the order the pin walked them, for the
        // same reason.
        List<ScenePresence> presences = run.Walked();
        if (presences.Count == 0)
            calls.Append("avatar none\n");
        else
            for (int index = 0; index < presences.Count; index++)
                calls.Append(AvatarLine(presences[index], run.Presences[index]));

        // The characters and the presences are still listed under a null
        // backend: the dispatch answers before the handler, so the recording
        // says what the scene held when the null backend was read.
        calls.Append("backend ").Append(run.BackendNull ? "none" : "present").Append('\n');
    }

    /// <summary>
    /// One `character NAME …` line, in the order the run added it: the name as
    /// hex bytes, the LocalID, the position and the velocity as float bits,
    /// the two drained flags, then the four values the line at 947 prints
    /// read back off the pin's own members. The read-backs are asserted
    /// against the script here, so a character the constructor moved or a flag
    /// the drain did not leave set fails the capture instead of recording a
    /// text the replay cannot rebuild.
    /// </summary>
    static string CharacterLine(object character, Character entry)
    {
        uint localId = (uint)ReadProperty(character, "LocalID")!;
        Vector3 position = (Vector3)ReadProperty(character, "Position")!;
        Vector3 velocity = (Vector3)ReadProperty(character, "Velocity")!;
        bool supported = Convert.ToBoolean(ReadProperty(character, "IsSupported")!, CultureInfo.InvariantCulture);
        bool sliding = Convert.ToBoolean(ReadProperty(character, "IsSliding")!, CultureInfo.InvariantCulture);
        Require(localId == entry.LocalId, entry.Name, $"LocalID {localId} is not the scripted {entry.LocalId}");
        Require(Hex(position.X) == Hex(entry.Position.X)
                && Hex(position.Y) == Hex(entry.Position.Y)
                && Hex(position.Z) == Hex(entry.Position.Z),
            entry.Name, $"Position {position} is not the scripted {entry.Position}");
        Require(Hex(velocity.Z) == Hex(entry.Velocity.Z), entry.Name,
            $"Velocity.Z {velocity.Z} is not the scripted {entry.Velocity.Z}");
        Require(supported == entry.Supported, entry.Name, "IsSupported is not the scripted flag");
        Require(sliding == entry.Sliding, entry.Name, "IsSliding is not the scripted flag");
        // Prefixed as the avatar-status fixture's character lines are, so a
        // bare line cannot be mistaken for one of the presence lines'.
        return "character " + string.Join(
            " ",
            Hex(entry.Name),
            entry.LocalId.ToString(CultureInfo.InvariantCulture),
            Hex(entry.Position.X), Hex(entry.Position.Y), Hex(entry.Position.Z),
            Hex(entry.Velocity.X), Hex(entry.Velocity.Y), Hex(entry.Velocity.Z),
            Bit(entry.Supported), Bit(entry.Sliding),
            localId.ToString(CultureInfo.InvariantCulture),
            Hex(position.Z), Hex(velocity.Z), Bit(supported), Bit(sliding)) + "\n";
    }

    /// <summary>
    /// One `avatar NAME …` line, in the order the pin walked it. The first half
    /// is what this run scripted: the name as hex bytes, the LocalId, the
    /// position as float bits, the child flag and the parent. The second half is
    /// the same six fields read back off the presence the scene actually holds,
    /// including `AbsolutePosition` - whose getter answers `m_pos` only while
    /// the presence has no PhysicsActor (ScenePresence.cs 563-585, 784-822) and
    /// no ParentPart (1027), neither of which this constructor path sets - and
    /// `IsSatOnObject`, which is the parent comparison the handler prints as
    /// `seated=` (1019). The read-backs are asserted against the script here, so
    /// a presence the scene replaced or a getter that answered something else
    /// fails the capture instead of recording a text the replay cannot rebuild.
    /// </summary>
    static string AvatarLine(ScenePresence actual, Presence scripted)
    {
        string name = NameOf(scripted.Name);
        Vector3 position = scripted.Position;
        uint localId = Convert.ToUInt32(ReadProperty(actual, "LocalId"), CultureInfo.InvariantCulture);
        string readName = (string)ReadProperty(actual, "Name")!;
        bool child = Convert.ToBoolean(ReadProperty(actual, "IsChildAgent"), CultureInfo.InvariantCulture);
        uint parentId = Convert.ToUInt32(ReadProperty(actual, "ParentID"), CultureInfo.InvariantCulture);
        Vector3 readPosition = (Vector3)ReadProperty(actual, "AbsolutePosition")!;
        bool seated = Convert.ToBoolean(ReadProperty(actual, "IsSatOnObject"), CultureInfo.InvariantCulture);
        Require(localId == scripted.LocalId, name, $"LocalId {localId} is not the scripted {scripted.LocalId}");
        Require(readName == name, name, $"Name {readName} is not the scripted name");
        Require(child == scripted.Child, name, "IsChildAgent is not the scripted flag");
        Require(parentId == scripted.ParentId, name, $"ParentID {parentId} is not the scripted {scripted.ParentId}");
        Require(Hex(readPosition.X) == Hex(position.X)
                && Hex(readPosition.Y) == Hex(position.Y)
                && Hex(readPosition.Z) == Hex(position.Z),
            name, $"AbsolutePosition {readPosition} is not the scripted {position}");
        Require(seated == (scripted.ParentId != 0), name,
            $"IsSatOnObject {seated} is not the parent comparison");
        return "avatar " + string.Join(
            " ",
            Hex(name),
            scripted.LocalId.ToString(CultureInfo.InvariantCulture),
            Hex(position.X), Hex(position.Y), Hex(position.Z),
            Bit(scripted.Child),
            scripted.ParentId.ToString(CultureInfo.InvariantCulture),
            localId.ToString(CultureInfo.InvariantCulture),
            Hex(readName),
            Hex(readPosition.X), Hex(readPosition.Y), Hex(readPosition.Z),
            Bit(child),
            parentId.ToString(CultureInfo.InvariantCulture),
            Bit(seated)) + "\n";
    }

    static void Require(bool held, string subject, string because)
    {
        if (!held)
            throw new InvalidOperationException($"case subject {subject}: the pin's own member disagrees: {because}");
    }

    static string Format(List<Case> cases)
    {
        var body = new StringBuilder();
        foreach (string line in FormatHeader())
            body.Append(line).Append('\n');
        body.Append("native not_called\n");
        body.Append("clock none\n");
        foreach (Case item in cases)
        {
            byte[] raw = Encoding.UTF8.GetBytes(item.Body);
            body.Append("case ").Append(item.Name).Append(' ')
                .Append(raw.Length.ToString(CultureInfo.InvariantCulture)).Append('\n');
            body.Append(item.Body);
            body.Append('\n');
        }
        string payload = body.ToString();
        string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(payload)));
        return payload + "digest " + digest + "\n";
    }

    /// <summary>
    /// A recorded name. The pin prints it raw and filters nothing, but the
    /// capturing console folds CR and CRLF to LF, so a name carrying a control
    /// character would be recorded folded rather than as the pin spoke it. The
    /// printable odd characters are the ones the odd-name case carries; a
    /// control character is refused here instead.
    /// </summary>
    static string NameOf(string value)
    {
        foreach (char ch in value)
        {
            if (ch < ' ' || ch == '\u007f')
                throw new InvalidOperationException(
                    $"a recorded name carries control character U+{(int)ch:X4}; "
                    + "the capturing console would fold it and the fixture would not name what the pin spoke");
        }
        return value;
    }

    static JoltScene NewScene()
    {
        var scene = new JoltScene();
        typeof(JoltScene).GetProperty("RegionName")!.GetSetMethod(true)!
            .Invoke(scene, new object[] { Region });
        return scene;
    }

    /// <summary>
    /// The scene name one run opens: the case name with every character that
    /// is not a letter or a digit removed, so the name the pin's Scene builds
    /// from it stays an identifier whatever the case is called.
    /// </summary>
    static string SceneName(string name)
    {
        var kept = new StringBuilder("Sit");
        foreach (char ch in name)
        {
            if (char.IsLetterOrDigit(ch))
                kept.Append(ch);
        }
        return kept.ToString();
    }

    static Scene OpenQuiet(string name)
    {
        Scene scene = PhysicsEnabledOracle.OpenScene(name, false);
        PhysicsEnabledOracle.Quiet(scene);
        return scene;
    }

    static void SetScene(JoltScene jolt, Scene scene)
    {
        typeof(JoltScene).GetField("_scene", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(jolt, scene);
    }

    static void SetBackend(JoltScene jolt, IPhysicsBackend backend)
    {
        typeof(JoltScene).GetField("_backend", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(jolt, backend);
    }

    static void SetLong(JoltScene jolt, string field, long value)
    {
        typeof(JoltScene).GetField(field, BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(jolt, value);
    }

    static ConstructorInfo CharacterConstructor()
    {
        Type type = typeof(JoltScene).Assembly.GetType("OpenSim.Region.PhysicsModules.Jolt.JoltCharacter", true);
        return type.GetConstructors(BindingFlags.Instance | BindingFlags.NonPublic)
            .Single(ctor => ctor.GetParameters().Length == 9);
    }

    /// <summary>
    /// A presence the constructor does not build: the fields
    /// `AbsolutePosition`, `Name`, `LocalId`, `IsChildAgent` and `ParentID`
    /// read are the ones set here (ScenePresence.cs 784-822, 1001, 1006, 1019;
    /// EntityBase.cs 43-101). `PhysicsActor` (563-585) and `ParentPart` (1027)
    /// stay null, so the getter answers `m_pos`.
    /// </summary>
    static ScenePresence NewPresence(Scene scene, string name, uint localId, Vector3 pos, uint parentId, bool child)
    {
        var presence = (ScenePresence)RuntimeHelpers.GetUninitializedObject(typeof(ScenePresence));
        GC.SuppressFinalize(presence);
        typeof(EntityBase).GetField("m_scene", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(presence, scene);
        typeof(EntityBase).GetField("m_localId", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(presence, localId);
        typeof(EntityBase).GetField("m_pos", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(presence, pos);
        presence.IsChildAgent = child;
        presence.ParentID = parentId;
        presence.Name = name;
        return presence;
    }

    static void AddPresenceTo(Scene scene, ScenePresence presence, UUID key)
    {
        Dictionary<UUID, ScenePresence> map =
            (Dictionary<UUID, ScenePresence>)typeof(SceneGraph)
                .GetField("m_scenePresenceMap", BindingFlags.Instance | BindingFlags.NonPublic)!
                .GetValue(scene.SceneGraph)!;
        map[key] = presence;
        // GetScenePresences builds the list lazily from the map (SceneGraph.cs
        // 963-975); a list built before this injection would stay stale.
        typeof(SceneGraph).GetField("m_scenePresenceList", BindingFlags.Instance | BindingFlags.NonPublic)!
            .SetValue(scene.SceneGraph, null);
    }

    static void SetField(object host, string name, object value)
        => Field(host, name).SetValue(host, value);

    static object ReadField(object host, string name) => Field(host, name).GetValue(host);

    static FieldInfo Field(object host, string name)
        => host.GetType().GetField(name, BindingFlags.Instance | BindingFlags.NonPublic)
           ?? throw new InvalidOperationException($"{host.GetType().Name}.{name} was not found");

    static object ReadProperty(object host, string name)
        => host.GetType().GetProperty(name, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public)
               ?.GetValue(host)
           ?? throw new InvalidOperationException($"{host.GetType().Name}.{name} was not found");

    static string Bit(bool value) => value ? "1" : "0";

    static string Bit(object value) => Convert.ToBoolean(value, CultureInfo.InvariantCulture) ? "1" : "0";

    static string Hex(float value) =>
        BitConverter.ToInt32(BitConverter.GetBytes(value), 0).ToString("X8", CultureInfo.InvariantCulture);

    static string Hex(string value) => Convert.ToHexString(Encoding.UTF8.GetBytes(value));
}