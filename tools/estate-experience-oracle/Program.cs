// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The pinned estate and experience Robust handlers over HTTP. Each mode runs a
// fixed request sequence against a fresh store and writes, or checks, the
// replies. Connection strings stay in the environment.

if (args.Length == 5 && ushort.TryParse(args[3], out var port) && port != 0
    && args[1] is ("generate" or "verify"))
{
    try
    {
        return args[0] switch
        {
            "estate" or "estate-mysql" or "estate-postgres" => EstateCases.Run(args[1], args[2], port, args[4], args[0]),
            "experience-mysql" => ExperienceCases.Run(args[1], args[2], port, args[4]),
            "experience-connector" => ConnectorCases.Run(args[1], args[2], port, args[4]),
            "experience-reply" => ReplyCases.Run(args[1], args[2], port, args[4]),
            // Q642's two key-value captures, beside Q641's rather than inside
            // them: that pair's case counts and byte sizes are quoted in five
            // documents, and regenerating them would make those quotes stale.
            "experience-connector-kv" => ConnectorKvCases.Run(args[1], args[2], port, args[4]),
            "experience-reply-kv" => ReplyKvCases.Run(args[1], args[2], port, args[4]),
            // Records the character sets `bool.Parse`'s trim rests on. It starts
            // no server, so the port is parsed by the guard above and unused.
            "experience-whitespace" => WhitespaceCases.Run(args[1], args[2], port, args[4]),
            _ => Usage(),
        };
    }
    catch (Exception error)
    {
        Console.Error.WriteLine(Steps.Scrub(error.GetType().Name + ": " + error.Message));
        return 1;
    }
}
return Usage();

static int Usage()
{
    Console.Error.WriteLine("usage: EstateExperienceOracle estate|estate-mysql|estate-postgres|experience-mysql|experience-connector|experience-reply|experience-connector-kv|experience-reply-kv|experience-whitespace generate|verify <pin> <port> <fixture>");
    return 2;
}
