default
{
    state_entry()
    {
        llSay(0, "before-count " + (string)osGetPrimCount());
        osForceCreateLink("00000000-0000-0000-0000-00000541100c", LINK_SET);
        llSay(0, "force " + (string)llGetNumberOfPrims());
    }
}
