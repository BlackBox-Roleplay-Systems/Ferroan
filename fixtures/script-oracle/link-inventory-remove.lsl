// Q536's remove section: osRemoveLinkInventory, then the lists after it.
default
{
    state_entry()
    {
        list before = osGetLinkInventoryNames(LINK_THIS, -1);
        llSay(0, "before " + (string)llGetListLength(before) + " " + llDumpList2String(before, ","));
        osRemoveLinkInventory(LINK_THIS, "secret");
        list after = osGetLinkInventoryNames(LINK_THIS, -1);
        llSay(0, "after " + (string)llGetListLength(after) + " " + llDumpList2String(after, ","));
        llSay(0, "locked-key " + (string)osGetLinkInventoryKey(LINK_THIS, "secret", -1));
        llSay(0, "cfg-key " + (string)osGetLinkInventoryKey(LINK_THIS, "cfg", -1));
        list keysAfter = osGetLinkInventoryKeys(LINK_THIS, -1);
        llSay(0, "keys-any " + (string)llGetListLength(keysAfter) + " " + llDumpList2String(keysAfter, ","));
        osRemoveLinkInventory(LINK_THIS, "nope");
        list afterMissing = osGetLinkInventoryNames(LINK_THIS, -1);
        llSay(0, "missing-name " + (string)llGetListLength(afterMissing) + " " + llDumpList2String(afterMissing, ","));
        osRemoveLinkInventory(LINK_ROOT, "rootnote");
        list rootAfter = osGetLinkInventoryNames(LINK_ROOT, -1);
        llSay(0, "root-after " + (string)llGetListLength(rootAfter) + " " + llDumpList2String(rootAfter, ","));
        llSay(0, "root-key-after " + (string)osGetLinkInventoryKey(LINK_ROOT, "rootnote", -1));
        list childAfter = osGetLinkInventoryNames(LINK_THIS, -1);
        llSay(0, "child-after " + (string)llGetListLength(childAfter) + " " + llDumpList2String(childAfter, ","));
        osRemoveLinkInventory(LINK_SET, "cfg");
        osRemoveLinkInventory(3, "cfg");
        list afterSelectors = osGetLinkInventoryNames(LINK_THIS, -1);
        llSay(0, "after-selectors " + (string)llGetListLength(afterSelectors) + " " + llDumpList2String(afterSelectors, ","));
        list rootAfterSelectors = osGetLinkInventoryNames(LINK_ROOT, -1);
        llSay(0, "root-after-selectors " + (string)llGetListLength(rootAfterSelectors) + " " + llDumpList2String(rootAfterSelectors, ","));
        llSay(0, "remove-done");
    }
}
