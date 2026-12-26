default
{
    state_entry()
    {
        llSay(0, "prim-count " + (string)osGetPrimCount());
        osForceCreateLink("00000000-0000-0000-0000-000005411010", LINK_SET);
        llSay(0, "force " + (string)llGetNumberOfPrims());
    }
}
