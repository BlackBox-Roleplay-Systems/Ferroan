// Q512 (P4.G14.2): the os attachment recording script, the both drops, nothing worn battery.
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
        llSay(0, "s0 " + (string)llGetAttached());
        osDropAttachment();
        llSay(0, "s1 " + (string)llGetAttached());
        osDropAttachmentAt(<31.25, 12.5, 24.75>, <1, 0, 0, 0>);
        llSay(0, "s2 " + (string)llGetAttached());
        llSay(0, "done");
    }
}
