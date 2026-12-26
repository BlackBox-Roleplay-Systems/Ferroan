// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The user-account suite the pinned UserAccountService answers when it creates
// one account. `generate` writes the fixture, `verify` runs the pin again and
// requires the same file; both take the pin revision and the fixture path, and
// there is no port because nothing is served.
//
// FERROAN_USERACCOUNT_SQLITE_DIR names the directory holding the three
// committed schema fixtures the run copies. The pin's SQLite stores are started
// from that schema, so an empty file would leave the first read without its
// tables and this refuses rather than starting one.

if (args.Length == 3 && args[0] is ("generate" or "verify"))
{
    try
    {
        return UserAccountCases.Run(args[0], args[1], args[2]);
    }
    catch (Exception error)
    {
        Console.Error.WriteLine(Scrub(error.GetType().Name + ": " + error.Message));
        return 1;
    }
}

Console.Error.WriteLine("usage: UserAccountOracle generate|verify <pin> <fixture>");
return 2;

static string Scrub(string text) =>
    System.Text.RegularExpressions.Regex.Replace(text, "(?i)(password\\s*=\\s*)([^;\\s'\"]+)", "$1***");