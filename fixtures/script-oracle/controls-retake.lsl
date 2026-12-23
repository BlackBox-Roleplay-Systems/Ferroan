// Q475 (P4.G9.1): the controls recording script, the re-take: a plain
// take over a live registration with (pass_on 1, accept 0), the
// removal leg — the registration goes and its bits come out of the
// ignore word, so the fires post nothing.
default
{
    state_entry()
    {
        llSay(0, "key0 " + (string)llGetPermissionsKey());
        llTakeControls(0x00000001, TRUE, FALSE);
        llTakeControls(0x00000001, FALSE, TRUE);
        llSay(0, "after-take");
    }
    control(key id, integer held, integer chg)
    {
        llSay(0, "control " + (string)id + " " + (string)held + " " + (string)chg);
    }
}
