// Q475 (P4.G9.1): the controls recording script, take shape. The
// section's grant state moves the answers: the key read answers the
// granter the rig wrote or the zero key, and the take registers,
// refuses or returns silently. The rig fires SendControlsToScripts
// between the take and the read-out, and the handler says every
// control event the fan-out posts.
default
{
    state_entry()
    {
        llSay(0, "key0 " + (string)llGetPermissionsKey());
        llTakeControls(0x00000001, TRUE, FALSE);
        llSay(0, "after-take");
    }
    control(key id, integer held, integer chg)
    {
        llSay(0, "control " + (string)id + " " + (string)held + " " + (string)chg);
    }
}
