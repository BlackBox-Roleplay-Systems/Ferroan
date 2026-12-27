// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The restart case's float, measured: what OpenMetaverse's Utils.TryParseSingle
// answers, on the assembly the pin links. It is committed as the witness for
// try-parse-single.txt beside it, not as a workspace member or an oracle input:
// nothing builds this file and no gate runs it. Run it from the repository root
// with the .NET 10 SDK:
//
//     dotnet run -v:q fixtures/estate-restart/TryParseSingleProbe.cs
//
// The pin's restart case (LLClientView.cs 11126-11136 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a) converts every ParamList block
// through Utils.TryParseSingle(Utils.BytesToString(block.Parameter), out float
// timeSeconds) and fires OnEstateRestartSimRequest with (int)timeSeconds. That
// method lives in UtopiaSkye.OpenMetaverse 1.2.9, the package the pin links
// (Directory.Build.props 30-31), and its grammar is not stated anywhere in the
// pin's source, so this probe measures it on the runtime and records the rows.
// crates/ferroan-client/src/estate_owner_message.rs's try_parse_single_omv
// mirrors the OM column, and that file's test rows are this sample's rows.
//
// Each row prints the pin method's own answer (OM), the pin's (int)timeSeconds
// cast of it (INT, whose undefined rows are the NaN and infinity cast
// docs/found/Q726.md records), and five candidate BCL readings beside it
// (FloatInv, FloatThInv, FloatThEnUS, FloatEnUS, IntInv), so the measurement
// can be located among the readings the port could have called instead of
// carrying a grammar of its own. The probe reads no pin project and needs no
// server; string to float is the whole of the behaviour in question, and
// nothing here writes but stdout.

#:package UtopiaSkye.OpenMetaverse@1.2.9

using System;
using System.Globalization;
using System.Reflection;
using OpenMetaverse;

static class Probe
{
    static string Rep(string s)
    {
        if (s == null) return "<null>";
        var sb = new System.Text.StringBuilder("\"");
        foreach (var ch in s)
        {
            if (ch == '\t') sb.Append("\\t");
            else if (ch == '\n') sb.Append("\\n");
            else if (ch == '\r') sb.Append("\\r");
            else if (ch == ' ') sb.Append("·");
            else if (ch < ' ' || ch == '\u007f') sb.Append("\\u").Append(((int)ch).ToString("x4"));
            else sb.Append(ch);
        }
        sb.Append("\"");
        return sb.ToString();
    }

    static string Val(float f)
    {
        if (float.IsNaN(f)) return "NaN";
        if (float.IsInfinity(f)) return f > 0 ? "+Inf" : "-Inf";
        return f.ToString("R", CultureInfo.InvariantCulture);
    }

    static string Row(string token)
    {
        // The real pin method.
        string om;
        try
        {
            if (Utils.TryParseSingle(token, out float f)) om = "ok " + Val(f);
            else om = "refuse";
        }
        catch (Exception e) { om = "throw " + e.GetType().Name; }

        // Candidate BCL overloads for comparison.
        string fInv = Fb(token, NumberStyles.Float, CultureInfo.InvariantCulture);
        string fThInv = Fb(token, NumberStyles.Float | NumberStyles.AllowThousands, CultureInfo.InvariantCulture);
        string fThEn = Fb(token, NumberStyles.Float | NumberStyles.AllowThousands, new CultureInfo("en-US"));
        string fEn = Fb(token, NumberStyles.Float, new CultureInfo("en-US"));
        string fIntInv = Fb(token, NumberStyles.Integer, CultureInfo.InvariantCulture);

        // The pin's (int)timeSeconds cast of the OM result, for the rows OM accepts.
        string icast;
        try
        {
            if (Utils.TryParseSingle(token, out float fv))
            {
                if (float.IsNaN(fv)) icast = "(int)NaN=undefined";
                else if (float.IsInfinity(fv)) icast = "(int)Inf=undefined";
                else icast = ((int)fv).ToString(CultureInfo.InvariantCulture);
            }
            else icast = "-";
        }
        catch { icast = "throw"; }

        return $"{Rep(token),-14} OM={om,-12} INT={(icast),-18} FloatInv={fInv,-12} FloatThInv={fThInv,-12} FloatThEnUS={fThEn,-12} FloatEnUS={fEn,-12} IntInv={fIntInv,-12}";
    }

    static string Fb(string token, NumberStyles style, CultureInfo culture)
    {
        try
        {
            if (float.TryParse(token, style, culture, out float f)) return "ok " + Val(f);
            return "refuse";
        }
        catch (Exception e) { return "throw " + e.GetType().Name; }
    }

    static void Main()
    {
        Console.WriteLine("runtime " + Environment.Version);
        Console.WriteLine("inv decimal [" + CultureInfo.InvariantCulture.NumberFormat.NumberDecimalSeparator
            + "] group [" + CultureInfo.InvariantCulture.NumberFormat.NumberGroupSeparator + "]");
        // Confirm the method exists and its signature, by reflection.
        var mi = typeof(Utils).GetMethod("TryParseSingle", new[] { typeof(string), typeof(float).MakeByRefType() });
        Console.WriteLine("Utils.TryParseSingle(string,out float) => " + (mi == null ? "NOT FOUND" : mi.ToString()));
        Console.WriteLine();

        string[] tokens = {
            "0", "-1", "120", "3600", "120.5", "-1.0", "0.0",
            "1,500", "12,345,678.5", "1,5",
            "1e3", "1E3", "1e+3", "1e-3", "1e", "1e+", "1e++5",
            "NaN", "nan", "Infinity", "-Infinity", "inf", "INF",
            "", " ", "  ", " 120 ", "120 ", " 120", "+120", "+0",
            "12.34.56", ".", "1.2.3", "0x10", "1_000", "120abc", "abc120",
            "\t120", "120\t", "120\n",
            "1200000000000000000000", "-1200000000000000000000",
            "1e400", "-1e400", "3.4028235e38", "3.4028236e38",
            "١٢٠", "１２０", "१२०",
            // symbol-word and sign refinements
            "NAN", "Nan", "nAn", "+NaN", "-NaN",
            "+Infinity", "-infinity", "INFINITY", " Infinity ", "Infinity\t",
            "1e-400", "-1e-400", "1E400", "-0", "-0.0", "0.0001", "00120",
            "120.000", "-120", "5", "  -1  ", "1e+05", "1E-5",
            "∞", "-∞", "+∞", "∞ ", "1∞",
        };
        foreach (var t in tokens) Console.WriteLine(Row(t));
    }
}