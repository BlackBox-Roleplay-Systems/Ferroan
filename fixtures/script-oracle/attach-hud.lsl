// Q478 (P4.G9.4): the attach recording script, the private point battery.
// The constants are the recording's fixed ids and the OpenMetaverse
// attachment points the pin's run reads; BAD is one past AttachmentPoint.LastValid.
string WEARER = "00000000-0000-0000-0000-000047800002";
string OTHER = "00000000-0000-0000-0000-000047800003";
string MISSING = "00000000-0000-0000-0000-000047800009";
integer CHEST = 1;
integer LHAND = 5;
integer HUD = 31;
integer BAD = 56;
integer LASTVALID = 55;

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
        llSay(0, "ev " + (string)id);
    }
    state_entry()
    {
        llSay(0, "h0 " + (string)llGetAttached());
        dump(llGetAttachedList(WEARER), "h0l");
        llAttachToAvatar(HUD);
        llSay(0, "h1 " + (string)llGetAttached());
        dump(llGetAttachedList(WEARER), "h1l");
        dump(llGetAttachedListFiltered(WEARER, 0), "h2");
        dump(llGetAttachedListFiltered(WEARER, HUD), "h3");
        dump(llGetAttachedListFiltered(WEARER, [1, 31, 1, 1]), "h4");
        llSay(0, "done");
    }
}
