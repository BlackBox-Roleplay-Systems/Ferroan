// Q536's read section: the seven getters of a two-prim linkset, run in the
// child prim (link 2). One line per case, named after it.
default
{
    state_entry()
    {
        // the link resolver, by one getter
        llSay(0, "this-id " + osGetLinkInventoryName(LINK_THIS, (key)"00000000-0000-0000-0000-000000053610"));
        llSay(0, "root-id " + osGetLinkInventoryName(LINK_ROOT, (key)"00000000-0000-0000-0000-000000053610"));
        llSay(0, "zero-id " + osGetLinkInventoryName(0, (key)"00000000-0000-0000-0000-000000053610"));
        llSay(0, "one-id " + osGetLinkInventoryName(1, (key)"00000000-0000-0000-0000-000000053610"));
        llSay(0, "two-id " + osGetLinkInventoryName(2, (key)"00000000-0000-0000-0000-000000053610"));
        llSay(0, "three-id " + osGetLinkInventoryName(3, (key)"00000000-0000-0000-0000-000000053610"));
        llSay(0, "set-id " + osGetLinkInventoryName(LINK_SET, (key)"00000000-0000-0000-0000-000000053610"));
        llSay(0, "others-id " + osGetLinkInventoryName(LINK_ALL_OTHERS, (key)"00000000-0000-0000-0000-000000053610"));
        llSay(0, "children-id " + osGetLinkInventoryName(LINK_ALL_CHILDREN, (key)"00000000-0000-0000-0000-000000053610"));
        llSay(0, "negative-id " + osGetLinkInventoryName(-5, (key)"00000000-0000-0000-0000-000000053610"));
        llSay(0, "root-this " + osGetLinkInventoryName(LINK_ROOT, (key)"00000000-0000-0000-0000-000000053614"));
        llSay(0, "this-locked " + osGetLinkInventoryName(LINK_THIS, (key)"00000000-0000-0000-0000-000000053612"));
        llSay(0, "this-name " + osGetLinkInventoryName(LINK_THIS, "cfg"));
        llSay(0, "this-garbage " + osGetLinkInventoryName(LINK_THIS, "not-a-uuid"));
        // osGetLinkInventoryDesc, by name and by id
        llSay(0, "desc-name " + osGetLinkInventoryDesc(LINK_THIS, "cfg"));
        llSay(0, "desc-id " + osGetLinkInventoryDesc(LINK_THIS, (key)"00000000-0000-0000-0000-000000053610"));
        llSay(0, "desc-locked " + osGetLinkInventoryDesc(LINK_THIS, "secret"));
        llSay(0, "desc-missing " + osGetLinkInventoryDesc(LINK_THIS, "nope"));
        llSay(0, "desc-empty " + osGetLinkInventoryDesc(LINK_THIS, ""));
        llSay(0, "desc-garbage " + osGetLinkInventoryDesc(LINK_THIS, "not-a-uuid"));
        llSay(0, "desc-root " + osGetLinkInventoryDesc(LINK_ROOT, "rootnote"));
        llSay(0, "desc-set " + osGetLinkInventoryDesc(LINK_SET, "cfg"));
        llSay(0, "desc-three " + osGetLinkInventoryDesc(3, "cfg"));
        // osGetLinkInventoryKey: the asset id, the type filter, the perm filter
        llSay(0, "key-nc " + (string)osGetLinkInventoryKey(LINK_THIS, "cfg", INVENTORY_NOTECARD));
        llSay(0, "key-any " + (string)osGetLinkInventoryKey(LINK_THIS, "cfg", -1));
        llSay(0, "key-textype " + (string)osGetLinkInventoryKey(LINK_THIS, "cfg", INVENTORY_TEXTURE));
        llSay(0, "key-gesture " + (string)osGetLinkInventoryKey(LINK_THIS, "gesture1", INVENTORY_GESTURE));
        llSay(0, "key-animation " + (string)osGetLinkInventoryKey(LINK_THIS, "gesture1", INVENTORY_ANIMATION));
        llSay(0, "key-locked " + (string)osGetLinkInventoryKey(LINK_THIS, "secret", -1));
        llSay(0, "key-missing " + (string)osGetLinkInventoryKey(LINK_THIS, "nope", -1));
        llSay(0, "key-root " + (string)osGetLinkInventoryKey(LINK_ROOT, "rootnote", -1));
        llSay(0, "key-set " + (string)osGetLinkInventoryKey(LINK_SET, "cfg", -1));
        llSay(0, "key-three " + (string)osGetLinkInventoryKey(3, "cfg", -1));
        llSay(0, "key-name " + (string)osGetLinkInventoryKey(LINK_THIS, (key)"00000000-0000-0000-0000-000000053610", -1));
        llSay(0, "key-isnull " + (string)(osGetLinkInventoryKey(LINK_THIS, "nope", -1) == NULL_KEY));
        llSay(0, "key-hitsnull " + (string)(osGetLinkInventoryKey(LINK_THIS, "cfg", -1) == NULL_KEY));
        // osGetLinkInventoryItemKey: the item's own id, no type argument
        llSay(0, "itemkey-nc " + (string)osGetLinkInventoryItemKey(LINK_THIS, "cfg"));
        llSay(0, "itemkey-locked " + (string)osGetLinkInventoryItemKey(LINK_THIS, "secret"));
        llSay(0, "itemkey-missing " + (string)osGetLinkInventoryItemKey(LINK_THIS, "nope"));
        llSay(0, "itemkey-root " + (string)osGetLinkInventoryItemKey(LINK_ROOT, "rootnote"));
        llSay(0, "itemkey-script " + (string)osGetLinkInventoryItemKey(LINK_THIS, "script1"));
        llSay(0, "itemkey-gesture " + (string)osGetLinkInventoryItemKey(LINK_THIS, "gesture1"));
        // osGetLinkInventoryNames: no permission filter
        list namesAny = osGetLinkInventoryNames(LINK_THIS, -1);
        llSay(0, "names-any " + (string)llGetListLength(namesAny) + " " + llDumpList2String(namesAny, ","));
        list namesNc = osGetLinkInventoryNames(LINK_THIS, INVENTORY_NOTECARD);
        llSay(0, "names-nc " + (string)llGetListLength(namesNc) + " " + llDumpList2String(namesNc, ","));
        list namesTexture = osGetLinkInventoryNames(LINK_THIS, INVENTORY_TEXTURE);
        llSay(0, "names-textype " + (string)llGetListLength(namesTexture) + " " + llDumpList2String(namesTexture, ","));
        list namesGesture = osGetLinkInventoryNames(LINK_THIS, INVENTORY_GESTURE);
        llSay(0, "names-gesture " + (string)llGetListLength(namesGesture) + " " + llDumpList2String(namesGesture, ","));
        list namesAnimation = osGetLinkInventoryNames(LINK_THIS, INVENTORY_ANIMATION);
        llSay(0, "names-animation " + (string)llGetListLength(namesAnimation) + " " + llDumpList2String(namesAnimation, ","));
        list namesRoot = osGetLinkInventoryNames(LINK_ROOT, -1);
        llSay(0, "names-root " + (string)llGetListLength(namesRoot) + " " + llDumpList2String(namesRoot, ","));
        list namesThree = osGetLinkInventoryNames(3, -1);
        llSay(0, "names-three " + (string)llGetListLength(namesThree) + " " + llDumpList2String(namesThree, ","));
        list namesSet = osGetLinkInventoryNames(LINK_SET, -1);
        llSay(0, "names-set " + (string)llGetListLength(namesSet) + " " + llDumpList2String(namesSet, ","));
        list namesNegative = osGetLinkInventoryNames(-5, -1);
        llSay(0, "names-negative " + (string)llGetListLength(namesNegative) + " " + llDumpList2String(namesNegative, ","));
        // osGetLinkInventoryKeys and osGetLinkInventoryItemKeys
        list keysAny = osGetLinkInventoryKeys(LINK_THIS, -1);
        llSay(0, "keys-any " + (string)llGetListLength(keysAny) + " " + llDumpList2String(keysAny, ","));
        list keysNc = osGetLinkInventoryKeys(LINK_THIS, INVENTORY_NOTECARD);
        llSay(0, "keys-nc " + (string)llGetListLength(keysNc) + " " + llDumpList2String(keysNc, ","));
        list keysTexture = osGetLinkInventoryKeys(LINK_THIS, INVENTORY_TEXTURE);
        llSay(0, "keys-textype " + (string)llGetListLength(keysTexture) + " " + llDumpList2String(keysTexture, ","));
        list keysGesture = osGetLinkInventoryKeys(LINK_THIS, INVENTORY_GESTURE);
        llSay(0, "keys-gesture " + (string)llGetListLength(keysGesture) + " " + llDumpList2String(keysGesture, ","));
        list keysAnimation = osGetLinkInventoryKeys(LINK_THIS, INVENTORY_ANIMATION);
        llSay(0, "keys-animation " + (string)llGetListLength(keysAnimation) + " " + llDumpList2String(keysAnimation, ","));
        list keysRoot = osGetLinkInventoryKeys(LINK_ROOT, -1);
        llSay(0, "keys-root " + (string)llGetListLength(keysRoot) + " " + llDumpList2String(keysRoot, ","));
        list keysSet = osGetLinkInventoryKeys(LINK_SET, -1);
        llSay(0, "keys-set " + (string)llGetListLength(keysSet) + " " + llDumpList2String(keysSet, ","));
        list itemKeysAny = osGetLinkInventoryItemKeys(LINK_THIS, -1);
        llSay(0, "itemkeys-any " + (string)llGetListLength(itemKeysAny) + " " + llDumpList2String(itemKeysAny, ","));
        list itemKeysNc = osGetLinkInventoryItemKeys(LINK_THIS, INVENTORY_NOTECARD);
        llSay(0, "itemkeys-nc " + (string)llGetListLength(itemKeysNc) + " " + llDumpList2String(itemKeysNc, ","));
        list itemKeysGesture = osGetLinkInventoryItemKeys(LINK_THIS, INVENTORY_GESTURE);
        llSay(0, "itemkeys-gesture " + (string)llGetListLength(itemKeysGesture) + " " + llDumpList2String(itemKeysGesture, ","));
        list itemKeysAnimation = osGetLinkInventoryItemKeys(LINK_THIS, INVENTORY_ANIMATION);
        llSay(0, "itemkeys-animation " + (string)llGetListLength(itemKeysAnimation) + " " + llDumpList2String(itemKeysAnimation, ","));
        list itemKeysRoot = osGetLinkInventoryItemKeys(LINK_ROOT, -1);
        llSay(0, "itemkeys-root " + (string)llGetListLength(itemKeysRoot) + " " + llDumpList2String(itemKeysRoot, ","));
        llSay(0, "keytype " + (string)llGetListEntryType(keysAny, 0));
        llSay(0, "keytype-empty " + (string)llGetListEntryType(keysTexture, 0));
        llSay(0, "read-done");
    }
}
