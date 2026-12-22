default
{
    state_entry()
    {
        llSay(0, "before");
        llSay(0, "saved=" + (string)osAgentSaveAppearance("00000000-0000-0000-0000-000005150a03", "outfit"));
        llSay(0, "done");
    }
}
