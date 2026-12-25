// Q478 (P4.G9.4): the attach recording script, the plain form battery.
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
        // The event the pin posts from TriggerOnAttach (AttachmentsModule 743)
        // through PhloxEngine.OnAttach (1315-1319), carrying the wearer's key text.
        llSay(0, "ev " + (string)id);
    }
    state_entry()
    {
        llSay(0, "a0 " + (string)llGetAttached());
        dump(llGetAttachedList(WEARER), "l0");
        dump(llGetAttachedListFiltered(WEARER, 0), "lf0");
        dump(llGetAttachedListFiltered(WEARER, [1, 1, 1, 5]), "lfo");
        dump(llGetAttachedList(OTHER), "lo");
        dump(llGetAttachedList(MISSING), "nf0");
        dump(llGetAttachedListFiltered(MISSING, 0), "nf1");
        dump(llGetAttachedListFiltered(MISSING, [1, 1]), "nf2");
        // The point above the pin's LastValid: 671-675 refuses it with the
        // module's own warning and no say, so a1 still answers 0 where a3 answers the
        // chest below.
        llAttachToAvatar(BAD);
        llSay(0, "a1 " + (string)llGetAttached());
        // The detach while nothing is worn: 4015's IsAttachment gate runs
        // before 4018's mask gate, so this is silent under every grant here.
        llDetachFromAvatar();
        llSay(0, "a2 " + (string)llGetAttached());
        llAttachToAvatar(CHEST);
        llSay(0, "a3 " + (string)llGetAttached());
        dump(llGetAttachedList(WEARER), "l1");
        dump(llGetAttachedListFiltered(WEARER, CHEST), "lf1");
        dump(llGetAttachedListFiltered(WEARER, LHAND), "lf2");
        // Already worn: 3925 refuses the second attach silently, and the
        // list below the point that holds nothing stays empty.
        llAttachToAvatar(CHEST);
        llSay(0, "a4 " + (string)llGetAttached());
        dump(llGetAttachedListFiltered(WEARER, [1, 5]), "lf3");
        llSay(0, "done");
    }
}
