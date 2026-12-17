default
{
    state_entry()
    {
        llSay(0, "before");
        llSay(0, "owner=" + (string)osOwnerSaveAppearance("outfit"));
        llSay(0, "done");
    }
}
