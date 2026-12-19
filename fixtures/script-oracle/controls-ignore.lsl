// Q475 (P4.G9.1): the controls recording script, the (pass_on 0,
// accept 0) leg: the word registers as ignore alone and the event
// word stays zero, so neither fire posts.
default
{
    state_entry()
    {
        llSay(0, "key0 " + (string)llGetPermissionsKey());
        llTakeControls(0x00000001, FALSE, FALSE);
        llSay(0, "after-take");
    }
    control(key id, integer held, integer chg)
    {
        llSay(0, "control " + (string)id + " " + (string)held + " " + (string)chg);
    }
}
