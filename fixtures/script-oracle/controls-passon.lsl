// Q475 (P4.G9.1): the controls recording script, the (pass_on 1,
// accept 1) leg: the whole ignore word clears and the event word
// carries the take, so the fires post as they do under a plain
// take and the ignore word is what tells the sections apart.
default
{
    state_entry()
    {
        llSay(0, "key0 " + (string)llGetPermissionsKey());
        llTakeControls(0x00000001, TRUE, TRUE);
        llSay(0, "after-take");
    }
    control(key id, integer held, integer chg)
    {
        llSay(0, "control " + (string)id + " " + (string)held + " " + (string)chg);
    }
}
