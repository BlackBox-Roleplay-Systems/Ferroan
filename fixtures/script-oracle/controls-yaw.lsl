// Q475 (P4.G9.1): the controls recording script, the yaw word. The
// take is AGENT_CONTROL_YAW_POS (1 << 8), which the fan-out's yaw leg
// maps onto CONTROL_ROT_LEFT; the bit is outside both masks the
// mapping rides, so a port without the yaw leg maps the fire to zero
// and posts nothing.
default
{
    state_entry()
    {
        llSay(0, "key0 " + (string)llGetPermissionsKey());
        llTakeControls(0x00000100, TRUE, FALSE);
        llSay(0, "after-take");
    }
    control(key id, integer held, integer chg)
    {
        llSay(0, "control " + (string)id + " " + (string)held + " " + (string)chg);
    }
}
