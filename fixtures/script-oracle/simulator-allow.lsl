default
{
    state_entry()
    {
        llSay(0, "before");
        llSay(0, "version-ok=[" + (string)(osGetSimulatorVersion() != "") + "]");
        llSay(0, "stats=[" + (string)llGetListLength(osGetRegionStats()) + "]");
    }
}
