default
{
    state_entry()
    {
        llSay(0, "before " + (string)llGetNumberOfPrims());
        llSay(0, "before-count " + (string)osGetPrimCount());
        osForceBreakLink(0);
        llSay(0, "zero " + (string)llGetNumberOfPrims());
        osForceBreakLink(LINK_SET);
        llSay(0, "set " + (string)llGetNumberOfPrims());
        osForceBreakLink(LINK_ALL_CHILDREN);
        llSay(0, "children " + (string)llGetNumberOfPrims());
        osForceBreakLink(LINK_ALL_OTHERS);
        llSay(0, "others " + (string)llGetNumberOfPrims());
        osForceBreakLink(LINK_THIS);
        llSay(0, "this " + (string)llGetNumberOfPrims());
        osForceBreakLink(2);
        llSay(0, "link2 " + (string)llGetNumberOfPrims());
        llSay(0, "link2-count " + (string)osGetPrimCount());
        llSay(0, "link2-child-name " + (string)osGetLinkNumber("Q541Child"));
        osForceBreakLink(LINK_ROOT);
        llSay(0, "root " + (string)llGetNumberOfPrims());
        llSay(0, "root-count " + (string)osGetPrimCount());
        osForceBreakAllLinks();
        llSay(0, "all " + (string)llGetNumberOfPrims());
        llSay(0, "child-gone " + (string)osGetLinkNumber("Q541Child"));
    }
}
