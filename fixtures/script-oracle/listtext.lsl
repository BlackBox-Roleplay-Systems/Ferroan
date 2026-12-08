// Q359 (P4.F2.5): llList2CSV, llCSV2List, llDumpList2String,
// llParseString2List and llParseStringKeepNulls, recorded on the
// pin. Every result is one say on channel 0 as "label value"
// lines; the list results are shown as the length and then each
// element as its entry type and its text.

string showList(list l)
{
    string s = (string)llGetListLength(l);
    integer i = 0;
    for (; i < llGetListLength(l); i = i + 1)
    {
        s = s + " " + (string)llGetListEntryType(l, i) + ":" + llList2String(l, i);
    }
    return s;
}

default
{
    state_entry()
    {
        string verdicts = "";

        // A list of an int, a float and a vector, through
        // llList2CSV and llDumpList2String. The float and the
        // vector are six digits (GetLSLStringItem).
        list mixed = [7, 1.5, <2.5, -3.25, 0>];
        verdicts = verdicts + "csv.mixed " + llList2CSV(mixed) + "\n";
        verdicts = verdicts + "dump.mixed " + llDumpList2String(mixed, "|") + "\n";
        // A null or empty list is "".
        verdicts = verdicts + "csv.empty " + llList2CSV([]) + "\n";
        verdicts = verdicts + "dump.empty " + llDumpList2String([], "|") + "\n";

        // llCSV2List splits on "," and trims each piece; the
        // pieces are strings. An empty source is an empty list.
        verdicts = verdicts + "csv2.empty " + showList(llCSV2List("")) + "\n";
        verdicts = verdicts + "csv2.ab " + showList(llCSV2List("a, b")) + "\n";
        verdicts = verdicts + "csv2.trail " + showList(llCSV2List("a,")) + "\n";

        // "a,,b" with separator ",": the empty token is dropped
        // by llParseString2List and kept by
        // llParseStringKeepNulls.
        verdicts = verdicts + "parse.drop " + showList(llParseString2List("a,,b", [","], [])) + "\n";
        verdicts = verdicts + "parse.keep " + showList(llParseStringKeepNulls("a,,b", [","], [])) + "\n";
        // A spacer that sits between two separators: kept by
        // both, the empty tokens dropped or kept with the rest.
        verdicts = verdicts + "spacer.drop " + showList(llParseString2List("a,-,b", [","], ["-"])) + "\n";
        verdicts = verdicts + "spacer.keep " + showList(llParseStringKeepNulls("a,-,b", [","], ["-"]));

        llSay(0, verdicts);
    }
}