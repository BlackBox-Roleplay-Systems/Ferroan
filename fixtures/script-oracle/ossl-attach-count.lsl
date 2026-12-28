// Q512 (P4.G14.2): the os attachment recording script, the count battery.
string WEARER = "00000000-0000-0000-0000-000051200002";
string OTHER = "00000000-0000-0000-0000-000051200003";
string MISSING = "00000000-0000-0000-0000-000051200004";
integer CHEST = 1;
integer LHAND = 5;
integer BAD = 56;

integer dump(list l, string tag)
{
    integer n = llGetListLength(l);
    integer i;
    llSay(0, tag + " n " + (string)n);
    for (i = 0; i < n; i++)
        llSay(0, tag + " e" + (string)i + " t" + (string)llGetListEntryType(l, i) + " " + (string)llList2String(l, i));
    return n;
}

default
{
    state_entry()
    {
        // The strided pair list: the point asked for, then its count. A point named twice is
        // answered twice, and a point at or below zero is appended and answered 0. An agent
        // who is here and holds nothing answers the point and 0; an agent no one holds, and
        // an empty point list, each answer the empty list, which is a different answer.
        dump(osGetNumberOfAttachments(WEARER, [CHEST, CHEST, LHAND, 0, -1]), "c1");
        dump(osGetNumberOfAttachments(OTHER, [CHEST]), "c2");
        dump(osGetNumberOfAttachments(MISSING, [CHEST]), "c3");
        dump(osGetNumberOfAttachments(WEARER, []), "c4");
        // The entry reader, `LSLList.GetLSLIntegerItem` (LSLList.cs 414-435), which the
        // engine's own port calls and not the OpenSim module's `listObjToInt`: a float
        // truncates toward zero, a text goes through `Util.Encoding.CastToInt` — a hex
        // prefix and a number with trailing junk both read — and an unparseable text
        // answers 0. Every entry carries its pair: the module a port might read instead
        // skips a float and an unparseable text alike, and for c6 answers two lines where
        // the pin answers six, and for c5 none where the pin answers four.
        dump(osGetNumberOfAttachments(WEARER, [1.7, -2.5]), "c5");
        dump(osGetNumberOfAttachments(WEARER, ["42", "abc", "0x10"]), "c6");
        llSay(0, "done");
    }
}
