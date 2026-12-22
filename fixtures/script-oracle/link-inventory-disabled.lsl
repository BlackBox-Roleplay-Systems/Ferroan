// Q536's disabled section: with the master switch off, the getters still
// answer and osRemoveLinkInventory stops the script.
default
{
    state_entry()
    {
        llSay(0, "before");
        llSay(0, "name " + osGetLinkInventoryName(LINK_THIS, (key)"00000000-0000-0000-0000-000000053610"));
        llSay(0, "key " + (string)osGetLinkInventoryKey(LINK_THIS, "cfg", -1));
        osRemoveLinkInventory(LINK_THIS, "secret");
        llSay(0, "after " + "-");
    }
}
