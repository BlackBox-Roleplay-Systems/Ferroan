default
{
    state_entry()
    {
        llSay(0, "start");
        llSay(0, "owner=" + (string)osOwnerSaveAppearance("outfit"));
        llSay(0, "owner-huds0=" + (string)osOwnerSaveAppearance("outfit", 0));
        llSay(0, "upper=" + (string)osOwnerSaveAppearance("OUTFIT"));
        llSay(0, "done");
    }
}
