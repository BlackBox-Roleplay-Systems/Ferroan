default
{
    state_entry()
    {
        llSay(0, "hit " + iwGetLinkInventoryCreator(0, "Q432dNote2"));
        llSay(0, "miss " + iwGetLinkInventoryCreator(0, "Q432dAbsent"));
        llSay(0, "oob " + iwGetLinkInventoryCreator(5, "Q432dAbsent"));
    }
}
