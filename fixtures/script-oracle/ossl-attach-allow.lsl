// Q512 (P4.G14.2): the os attachment recording script, the force attach, allowed battery.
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
    attach(key id)
    {
        // The event the pin posts from TriggerOnAttach through the
        // engine's OnAttach, carrying the wearer's key text.
        llSay(0, "ev " + (string)id);
    }
    state_entry()
    {
        llSay(0, "s0 " + (string)llGetAttached());
        // Point 0: the module's fallback reads the shape's stored point, finds none, and the
        // left hand is where 664-669 lands a group with neither.
        osForceAttachToAvatar(0);
        llSay(0, "s1 " + (string)llGetAttached());
        // Already worn: 12961 refuses the second attach silently, as llAttachToAvatar does.
        osForceAttachToAvatar(CHEST);
        llSay(0, "s2 " + (string)llGetAttached());
        // One past the bound, and already worn besides: 12961 answers before the
        // module's own 671-675 refusal is reached.
        osForceAttachToAvatar(BAD);
        llSay(0, "s3 " + (string)llGetAttached());
        llSay(0, "done");
    }
}
