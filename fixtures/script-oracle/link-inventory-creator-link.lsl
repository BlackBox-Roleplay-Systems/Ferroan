default
{
    state_entry()
    {
        llSay(0, "child-hit " + iwGetLinkInventoryCreator(2, "Q432dChildNote"));
        llSay(0, "child-miss " + iwGetLinkInventoryCreator(2, "Q432dAbsent"));
        llSay(0, "root-miss " + iwGetLinkInventoryCreator(0, "Q432dAbsent"));
        llSay(0, "set-miss " + iwGetLinkInventoryCreator(LINK_SET, "Q432dAbsent"));
    }
}
