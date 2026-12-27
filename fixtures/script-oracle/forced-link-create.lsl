default
{
    state_entry()
    {
        llSay(0, "before " + (string)llGetNumberOfPrims());
        llSay(0, "before-count " + (string)osGetPrimCount());
        osForceCreateLink("00000000-0000-0000-0000-000005411002", LINK_SET);
        llSay(0, "force-set " + (string)llGetNumberOfPrims());
        llSay(0, "force-count " + (string)osGetPrimCount());
        llSay(0, "force-target-count " + (string)osGetPrimCount("00000000-0000-0000-0000-000005411002"));
        llSay(0, "force-root-name " + (string)osGetLinkNumber("Q541Root"));
        llSay(0, "force-child-name " + (string)osGetLinkNumber("Q541Target"));
        llSay(0, "absent-name " + (string)osGetLinkNumber("Q541Absent"));
        osForceBreakLink(2);
        llSay(0, "undo " + (string)llGetNumberOfPrims());
        osForceCreateLink("00000000-0000-0000-0000-000005411002", 0);
        llSay(0, "force-parent-zero " + (string)llGetNumberOfPrims());
        llSay(0, "zero-parent-target-name " + (string)osGetLinkNumber("Q541Target"));
        llSay(0, "zero-parent-host-name " + (string)osGetLinkNumber("Q541Root"));
        llSay(0, "nil-key " + (string)osGetPrimCount("00000000-0000-0000-0000-000000000000"));
        llSay(0, "bad-key " + (string)osGetPrimCount("not-a-key"));
        llSay(0, "absent-key " + (string)osGetPrimCount("00000000-0000-0000-0000-000005411063"));
    }
}
