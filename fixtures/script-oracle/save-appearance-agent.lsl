default
{
    state_entry()
    {
        llSay(0, "start");
        llSay(0, "absent=" + (string)osAgentSaveAppearance("00000000-0000-0000-0000-000005150a03", "outfit"));
        llSay(0, "zero=" + (string)osAgentSaveAppearance(NULL_KEY, "outfit"));
        llSay(0, "saved=" + (string)osAgentSaveAppearance("00000000-0000-0000-0000-000005150a01", "outfit"));
        llSay(0, "saved-huds0=" + (string)osAgentSaveAppearance("00000000-0000-0000-0000-000005150a01", "outfit", 0));
        llSay(0, "saved-huds1=" + (string)osAgentSaveAppearance("00000000-0000-0000-0000-000005150a01", "outfit", 1));
        llSay(0, "upper=" + (string)osAgentSaveAppearance("00000000-0000-0000-0000-000005150a01", "OUTFIT"));
        llSay(0, "other=" + (string)osAgentSaveAppearance("00000000-0000-0000-0000-000005150a02", "outfit"));
        llSay(0, "again=" + (string)osAgentSaveAppearance("00000000-0000-0000-0000-000005150a01", "outfit"));
        llSay(0, "done");
    }
}
