// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The console, its loop thread and the four forms, driven as the pin drives them
// (Q804). See `Program.cs` for what the pin does and where.

using System.Collections;
using System.Globalization;
using System.Text.RegularExpressions;
using System.Xml;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;

namespace Ferroan.ConsolePromptOracle;

/// One HTTP form the case drove, with the reply the pin's console made: the three
/// fields Robust's `BaseHttpServer` writes to the wire.
sealed record Observed(string Path, int Status, string ContentType, string Body);

/// A console session: the id `HandleHttpStartSession` assigned and the poll url
/// its `ReadResponses` handler was registered under.
sealed record Session(string Id, UUID Uuid, string PollUrl);

sealed class Driver : IDisposable
{
    public const string User = "console-prompt-user";
    public const string Pass = "console-prompt-pass";

    /// `LandManagementModule.cs` 2723-2724's question, with the region name the
    /// pin's `RefreshPrompt` (`OpenSim.cs` 826-847) puts where the template's
    /// `\R` was. The text is the caller's and not the channel's; it is recorded so
    /// the comparison is against the string the pin really prompts with.
    public const string Question =
        "Are you sure that you want to clear all land parcels from Ferroan Test (y or n)";

    /// `LandManagementModule.cs` 2724's default.
    public const string Default = "n";

    /// How long a wait for the console to reach an observable state runs before it
    /// is an oracle bug. The waits are on flags and line numbers, never on a
    /// duration that changes what is recorded.
    static readonly TimeSpan WaitBudget = TimeSpan.FromSeconds(20);

    public readonly RecordingConsole Console;
    public readonly CaptureHttpServer Server = new();

    /// Every HTTP form the case drove, in order, with the reply. `Dispose` does
    /// not add to it.
    public readonly List<Observed> Posts = new();

    readonly Thread loop;
    readonly CancellationTokenSource stopping = new();
    string answer;
    long windowFrom = -1;
    long windowTo = -1;
    Session current;

    /// The session `Dispose` releases a still-open question through. It is
    /// `current` unless the case closed that session: a closed session's own post
    /// is refused 404 (`RemoteConsole.cs` 543–546) and feeds nothing, so the
    /// release has to go through a session the console still knows.
    Session releaser;

    public Driver()
    {
        // `OpenSim.cs` 168 builds the region server's console with
        // `new RemoteConsole("Region")` and `RefreshPrompt` (826-847) then sets
        // `DefaultPrompt` to the expanded `ConsolePrompt`; the command loop reads
        // `DefaultPrompt + "# "` (`CommandConsole.cs` 763), which is the string
        // Ferroan's `expand_console_prompt` produces.
        Console = new RecordingConsole("Region (Ferroan Test) ");
        Console.SetCredentials(User, Pass);
        Console.SetServer(Server);
        MainConsole.Instance = Console;
        Console.Commands.AddCommand(
            "General",
            false,
            "ask fixture",
            "ask fixture",
            "Put a question to the session and wait for its answer.",
            Ask);
        Console.Commands.AddCommand(
            "General",
            false,
            "show fixture",
            "show fixture",
            "A command an ordinary post resolves while no question is open.",
            Show);
        loop = new Thread(RunLoop) { IsBackground = true, Name = "console-prompt-loop" };
        loop.Start();
        // The loop's first command prompt is line 1 (`RemoteConsole.cs` 229
        // pre-increments from 0). A session that starts before it exists drains
        // nothing and keeps `newConnection`, so its next poll answers the last
        // line with the live flags (698-703) instead of the entry's own.
        Wait(() => Console.LineNumber >= 1);
    }

    /// `RegionConsoleRunnerService.cs` 74-88: the blocking prompt loop on a
    /// thread-pool thread, so a nested `Prompt` inside a handler blocks that
    /// thread and not the one serving HTTP.
    void RunLoop()
    {
        while (!stopping.IsCancellationRequested)
        {
            try
            {
                Console.Prompt();
            }
            catch (Exception)
            {
                break;
            }
        }
    }

    /// The test caller, in the shape `HandleClearCommand` 2718-2735 gives: prompt,
    /// decide on the answer, output. It clears no land — that is Q703's.
    ///
    /// One output line, carrying the answer verbatim and the decision 2726 makes on
    /// it, because that is what both sides can produce: a Ferroan console handler
    /// returns one string and `run_command` writes it as one scrollback line
    /// (`crates/ferroan-log/src/console.rs`), where a pin handler may call `Output`
    /// as many times as it likes. Two lines here would leave the second with no
    /// Ferroan counterpart to compare, so the decision rides in the one line and the
    /// fixture holds three lines on both sides: the question, the echo of the
    /// answer and this one.
    void Ask(string module, string[] args)
    {
        windowFrom = Console.LineNumber;
        string answered = MainConsole.Instance.Prompt(Question, Default);
        answer = answered;
        string decision = answered.Equals("y", StringComparison.InvariantCultureIgnoreCase)
            ? "confirmed"
            : "aborted";
        MainConsole.Instance.Output("ask fixture answered [{0}] = {1}", answered, decision);
        windowTo = Console.LineNumber;
    }

    void Show(string module, string[] args) => MainConsole.Instance.Output("show fixture ran");

    public string Answer => answer;

    public long WindowFrom => windowFrom;

    public long WindowTo => windowTo;

    /// The session the next post names: the one `StartSession` opened, or the
    /// one `Use` named.
    public Session Current => current;

    public Session Use(Session session) => current = session;

    /// Names the session `Dispose` releases a still-open question through. A case
    /// that closes the session it asked with calls this with one that is still
    /// live, because only a live session's post is accepted.
    public void ReleaseThrough(Session session) => releaser = session;

    /// Whether the scrollback holds `text` anywhere. A case asserts with it that a
    /// line the pin would have written was not written.
    public bool Contains(string text) => Console.Holds(text);

    /// The lines the question channel produced, read back through the poll handler
    /// Robust's request manager would call and kept to the window: every line
    /// above the one the handler read before it prompted, up to the one it read
    /// after it finished. With the window still open — the asking session closed
    /// and nobody answered — the upper bound is the console's current line, so the
    /// question line is recorded and the absent echo is the observation.
    public List<LineRecord> Capture(Session reader)
    {
        long from = windowFrom;
        long to = windowTo >= 0 ? windowTo : Console.LineNumber;
        return Read(reader).FindAll(line => line.Number > from && line.Number <= to);
    }

    public Observed StartSession()
    {
        Observed observed = Post("/StartSession/", $"USER={User}&PASS={Pass}");
        Match match = Regex.Match(observed.Body, "<SessionID>([^<]*)</SessionID>");
        if (!match.Success)
            throw new InvalidOperationException(
                $"StartSession assigned no session: {observed.Body}");
        string id = match.Groups[1].Value;
        CapturedPoll poll = Server.Polls.Find(p => p.Url.EndsWith(id, StringComparison.Ordinal));
        if (poll is null)
            throw new InvalidOperationException($"no poll handler was registered for {id}");
        current = new Session(id, UUID.Parse(id), poll.Url);
        // `UUID.Random()` (`RemoteConsole.cs` 417) assigns a different id on every
        // run and a fixture's session ids are replaced (AGENTS.md section 4), so
        // the recorded reply carries the token and `verify` compares the same
        // bytes twice. `Post` recorded the raw entry and `Posts` is the list the
        // case is recorded from, so the entry in the list is the one rewritten
        // and not only the copy returned.
        Observed recorded = observed with { Body = observed.Body.Replace(id, "<session>") };
        if (Posts.Count == 0 || !ReferenceEquals(Posts[Posts.Count - 1], observed))
            throw new InvalidOperationException(
                "the StartSession reply is not the last form recorded");
        Posts[Posts.Count - 1] = recorded;
        return recorded;
    }

    public Observed Post(string path, string body)
    {
        Observed observed = Reply(Server.Post(path, body), path);
        Posts.Add(observed);
        return observed;
    }

    public Observed Command(string command)
        => Post("/SessionCommand/", $"ID={current.Id}&COMMAND={Uri.EscapeDataString(command)}");

    public Observed Close() => Post("/CloseSession/", $"ID={current.Id}");

    /// Reads the session's pending lines through the poll handler and drops them.
    public void Drain() => Read(current);

    /// Reads the session's pending lines as the pin's own `<Line>` records.
    public List<LineRecord> Read(Session session)
    {
        Hashtable reply = Server.PollResponses(session.PollUrl, session.Uuid);
        return reply is null ? new List<LineRecord>() : Lines(reply);
    }

    /// The question is open: the handler has read its start line and the prompt
    /// line `RemoteConsole.cs` 276 pushed is above it. `m_expectingInput` is not
    /// the observation — the command loop sets it too (268), so it is true before
    /// any question exists.
    public void WaitForQuestion()
    {
        Wait(() => windowFrom >= 0 && Console.LineNumber > windowFrom);
        if (!Console.ExpectingInput)
            throw new InvalidOperationException("the console did not set m_expectingInput");
    }

    /// The handler is back: `RemoteConsole.cs` 304-305 cleared the flag and the
    /// test caller read its end line.
    public void WaitForAnswer() => Wait(() => windowTo >= 0);

    static void Wait(Func<bool> reached)
    {
        DateTime deadline = DateTime.UtcNow + WaitBudget;
        while (!reached())
        {
            if (DateTime.UtcNow > deadline)
                throw new TimeoutException("the console never reached the observed state");
            Thread.Sleep(1);
        }
    }

    static Observed Reply(Hashtable reply, string path) => new(
        path,
        Convert.ToInt32(reply["int_response_code"], CultureInfo.InvariantCulture),
        (string)reply["content_type"],
        (string)reply["str_response_string"]);

    static List<LineRecord> Lines(Hashtable reply)
    {
        List<LineRecord> lines = new();
        XmlDocument document = new();
        document.LoadXml((string)reply["str_response_string"]);
        foreach (XmlNode node in document.DocumentElement.ChildNodes)
        {
            if (node is not XmlElement element || element.Name != "Line")
                continue;
            lines.Add(
                new LineRecord(
                    long.Parse(element.GetAttribute("Number"), CultureInfo.InvariantCulture),
                    element.GetAttribute("Level"),
                    bool.Parse(element.GetAttribute("Prompt")),
                    bool.Parse(element.GetAttribute("Command")),
                    bool.Parse(element.GetAttribute("Input")),
                    // `InnerText`, the text the session's parser reads: `GetEvents`
                    // writes it through `CreateTextNode` and `InnerXml` (709), so an
                    // escapable character goes on the wire as an entity. The caller's
                    // text carries none, so what is recorded is what is sent.
                    element.InnerText));
        }
        return lines;
    }

    /// Releases a question still open so the loop thread can finish, then stops
    /// it. The thread is a background thread, so a release the console refuses
    /// would not hang the process — it would leave the loop thread blocked in
    /// `m_DataEvent.WaitOne()` (`RemoteConsole.cs` 281) for the life of it, which
    /// is why a refusal is a failure and not a swallow. The release goes through
    /// `releaser` when the case named one, because the session it asked with may
    /// be the one it closed. The release is not recorded: `Posts` belongs to the
    /// case that ended.
    public void Dispose()
    {
        stopping.Cancel();
        Session through = releaser ?? current;
        if (windowFrom >= 0 && windowTo < 0 && through is not null)
        {
            Hashtable reply = Server.Post("/SessionCommand/", $"ID={through.Id}&COMMAND=");
            int status = Convert.ToInt32(reply["int_response_code"], CultureInfo.InvariantCulture);
            if (status != 200)
            {
                throw new InvalidOperationException(
                    $"the release post was refused {status}, so the question is still " +
                    "open and the loop thread is still blocked");
            }
        }
    }
}
