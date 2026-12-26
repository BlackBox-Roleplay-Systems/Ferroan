default
{
    state_entry()
    {
        llSay(0, "prim-count " + (string)osGetPrimCount());
        llSay(0, "prim-count-key " + (string)osGetPrimCount("00000000-0000-0000-0000-00000541100d"));
        llSay(0, "sit-count " + (string)osGetSittingAvatarsCount());
        llSay(0, "sit-count-key " + (string)osGetSittingAvatarsCount("00000000-0000-0000-0000-00000541100d"));
        osForceCreateLink("00000000-0000-0000-0000-00000541100e", LINK_SET);
        llSay(0, "force " + (string)llGetNumberOfPrims());
    }
}
