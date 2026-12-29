default
{
    state_entry()
    {
        llSay(0, "before " + (string)llGetNumberOfPrims());
        llSay(0, "before-count " + (string)osGetPrimCount());
        llSay(0, "before-child-name " + (string)osGetLinkNumber("Q541Child"));
        osForceBreakAllLinks();
        llSay(0, "force " + (string)llGetNumberOfPrims());
        llSay(0, "force-count " + (string)osGetPrimCount());
        llSay(0, "child-gone " + (string)osGetLinkNumber("Q541Child"));
        llSay(0, "grand-gone " + (string)osGetLinkNumber("Q541Grand"));
        llSay(0, "root-name " + (string)osGetLinkNumber("Q541Root"));
        llSay(0, "sit-zero " + (string)osGetSittingAvatarsCount());
        llSay(0, "sit-zero-key " + (string)osGetSittingAvatarsCount("00000000-0000-0000-0000-000005411008"));
    }
}
