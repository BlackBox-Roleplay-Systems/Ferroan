default
{
    state_entry()
    {
        llSay(0, "full " + iwGetLinkInventoryKey(0, "Q432dNote"));
        llSay(0, "copy " + iwGetLinkInventoryKey(0, "Q432dCopy"));
        llSay(0, "nil " + iwGetLinkInventoryKey(0, "Q432dNilAsset"));
        llSay(0, "own " + iwGetLinkInventoryKey(0, "Q432dOwn"));
        llSay(0, "absent " + iwGetLinkInventoryKey(0, "Q432dAbsent"));
        llSay(0, "oob " + iwGetLinkInventoryKey(5, "Q432dNote"));
    }
}
