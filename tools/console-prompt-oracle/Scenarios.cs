// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The five cases the recording holds (Q804). Each one drives the pin's console
// through the four HTTP forms and records what the session reads.

using System.Text.Json.Serialization;

namespace Ferroan.ConsolePromptOracle;

/// The whole fixture: the pin, and the cases in the order they run.
sealed class Fixture
{
    public string Revision { get; set; }
    public List<FixtureCase> Cases { get; set; } = new();
}

/// One case: what it drives, the replies the console made, and the lines the
/// question channel produced.
sealed class FixtureCase
{
    public string Name { get; set; }

    /// What the case is for, in the recording's own words.
    public string What { get; set; }

    /// The question the test caller puts, `LandManagementModule.cs` 2723-2724's.
    public string Question { get; set; }

    /// The default an empty answer takes, `LandManagementModule.cs` 2724's.
    public string Default { get; set; }

    /// Every HTTP form the case drove, in order, with the reply.
    public List<Observed> Posts { get; set; } = new();

    /// The scrollback lines the question channel produced, read back through the
    /// poll handler as `<Line Number Level Prompt Command Input>` elements.
    public List<LineRecord> Lines { get; set; } = new();

    /// What the handler received: the typed answer, or the default when the
    /// answer was empty (`ConsoleBase.cs` 147-148).
    public string Answer { get; set; }

    /// `m_expectingInput` (`RemoteConsole.cs` 105) at the case's observation
    /// point. It is evidence and not the witness: the command loop sets the same
    /// flag for its own prompt (268–271), so by the time an answered case is read
    /// back the loop has returned to its `ReadLine` and the flag is `true` with no
    /// question open — it is `true` in all five cases, and in the fifth for the
    /// reason the case is about. That a question *is* open is witnessed by
    /// `Driver.WaitForQuestion`, and that the close leaves it open by this case's
    /// own assertion.
    public bool ExpectingInput { get; set; }

    [JsonIgnore]
    public Action<Driver, FixtureCase> Drive { get; set; }
}

static class Scenarios
{
    /// Opens a session, drains its first poll and posts `ask fixture`, then waits
    /// for the question line. Two sessions are opened this way in
    /// `a-second-session-answers` and `the-asking-session-closes-while-a-question-is-open`,
    /// each drained before the question is asked, so neither takes the
    /// new-connection path (692-707) when its lines are read back.
    static void Ask(Driver driver)
    {
        driver.StartSession();
        driver.Drain();
        driver.Command("ask fixture");
        driver.WaitForQuestion();
    }

    public static List<FixtureCase> Build() =>
    [
        new()
        {
            Name = "the-question-line-and-the-y-answer",
            What = "The question line as the session reads it, the answer that reaches the handler, and the decision the pin's land clear makes on it.",
            Question = Driver.Question,
            Default = Driver.Default,
            Drive = (driver, recorded) =>
            {
                Ask(driver);
                Session session = driver.Current;
                driver.Command("y");
                driver.WaitForAnswer();
                recorded.Lines = driver.Capture(session);
                recorded.Answer = driver.Answer;
                recorded.ExpectingInput = driver.Console.ExpectingInput;
            },
        },
        new()
        {
            Name = "the-default-on-an-empty-answer",
            What = "An empty answer echoes an empty input line and takes the default, ConsoleBase.cs 147-148.",
            Question = Driver.Question,
            Default = Driver.Default,
            Drive = (driver, recorded) =>
            {
                Ask(driver);
                Session session = driver.Current;
                driver.Command(string.Empty);
                driver.WaitForAnswer();
                recorded.Lines = driver.Capture(session);
                recorded.Answer = driver.Answer;
                recorded.ExpectingInput = driver.Console.ExpectingInput;
            },
        },
        new()
        {
            Name = "an-ordinary-command-while-a-question-is-open",
            What = "A command posted while a question is open is the answer to it and is not resolved: RemoteConsole.cs 312 tests isCommand, which ConsoleBase.cs 146 passes false for a question, so the branch a question reaches is 274-277 and 312 is not taken.",
            Question = Driver.Question,
            Default = Driver.Default,
            Drive = (driver, recorded) =>
            {
                Ask(driver);
                Session session = driver.Current;
                driver.Command("show fixture");
                driver.WaitForAnswer();
                recorded.Lines = driver.Capture(session);
                recorded.Answer = driver.Answer;
                recorded.ExpectingInput = driver.Console.ExpectingInput;
                // The command was never resolved, so its handler never ran and the
                // line it writes is nowhere in the scrollback. An implementation
                // that resolved the post instead would answer the question with
                // something else and leave `show fixture ran` behind.
                if (driver.Contains("show fixture ran"))
                    throw new InvalidOperationException(
                        "the posted command was resolved while a question was open");
            },
        },
        new()
        {
            Name = "a-second-session-answers",
            What = "m_InputData and m_DataEvent are fields of the console, not of a ConsoleConnection (RemoteConsole.cs 116-125), so any session's post answers whichever question is open; 109-115 names the race and leaves it.",
            Question = Driver.Question,
            Default = Driver.Default,
            Drive = (driver, recorded) =>
            {
                driver.StartSession();
                driver.Drain();
                Session asker = driver.Current;
                driver.StartSession();
                driver.Drain();
                driver.Command("ask fixture");
                driver.WaitForQuestion();
                // The answer comes from the second session, which never asked.
                driver.Command("Y");
                driver.WaitForAnswer();
                recorded.Lines = driver.Capture(asker);
                recorded.Answer = driver.Answer;
                recorded.ExpectingInput = driver.Console.ExpectingInput;
            },
        },
        new()
        {
            Name = "the-asking-session-closes-while-a-question-is-open",
            What = "HandleHttpCloseSession (464-509) removes the connection and nothing else, so the question stays open and the closed session's own post is refused 404 as SessionCommand refuses an unknown id (543-546). DoExpire (362-385) ends at the same two statements, so an expired session leaves the question open the same way.",
            Question = Driver.Question,
            Default = Driver.Default,
            Drive = (driver, recorded) =>
            {
                driver.StartSession();
                driver.Drain();
                Session asker = driver.Current;
                driver.StartSession();
                driver.Drain();
                Session other = driver.Current;
                // The release `Dispose` posts goes through `other`, not through the
                // asker this case closes: a closed session's own post is refused 404
                // (543-546) and feeds nothing, so a release posted under it would
                // leave the loop thread blocked in `WaitOne` (281) for the life of
                // the process. `Dispose` fails the oracle when the release is
                // refused rather than swallowing it.
                driver.ReleaseThrough(other);
                driver.Use(asker);
                driver.Command("ask fixture");
                driver.WaitForQuestion();
                driver.Close();
                // The closed session's own post is refused: `HandleHttpSessionCommand`
                // 543-546 looks the id up in `m_Connections` and answers 404.
                driver.Command("y");
                // Read through the session that is still live. The window is open:
                // the question line is there and no echo is, because nothing has
                // answered it.
                recorded.Lines = driver.Capture(other);
                recorded.Answer = driver.Answer;
                recorded.ExpectingInput = driver.Console.ExpectingInput;
                if (recorded.Lines.Count != 1 || driver.Console.ExpectingInput is false)
                    throw new InvalidOperationException(
                        "the question was not left open by the close");
                // `Driver.Dispose` releases the question through the live session so
                // the loop thread can finish. Those lines fall outside the window
                // and are not recorded, and the release is not a posted form.
            },
        },
    ];
}
