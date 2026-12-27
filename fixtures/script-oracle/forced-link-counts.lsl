default
{
    state_entry()
    {
        llSay(0, "prim-count " + (string)osGetPrimCount());
        llSay(0, "prim-count-root " + (string)osGetPrimCount("00000000-0000-0000-0000-000005411009"));
        llSay(0, "prim-count-child " + (string)osGetPrimCount("00000000-0000-0000-0000-00000541100a"));
        llSay(0, "prim-count-nil " + (string)osGetPrimCount("00000000-0000-0000-0000-000000000000"));
        llSay(0, "prim-count-bad " + (string)osGetPrimCount("not-a-key"));
        llSay(0, "prim-count-absent " + (string)osGetPrimCount("00000000-0000-0000-0000-000005411063"));
        llSay(0, "sit-count " + (string)osGetSittingAvatarsCount());
        llSay(0, "sit-count-root " + (string)osGetSittingAvatarsCount("00000000-0000-0000-0000-000005411009"));
        llSay(0, "sit-count-child " + (string)osGetSittingAvatarsCount("00000000-0000-0000-0000-00000541100a"));
        llSay(0, "sit-count-nil " + (string)osGetSittingAvatarsCount("00000000-0000-0000-0000-000000000000"));
        llSay(0, "sit-count-absent " + (string)osGetSittingAvatarsCount("00000000-0000-0000-0000-000005411063"));
        llSay(0, "link-root " + (string)osGetLinkNumber("Q541Root"));
        llSay(0, "link-child " + (string)osGetLinkNumber("Q541Child"));
        llSay(0, "link-sitter " + (string)osGetLinkNumber("Q541 Sitter"));
        llSay(0, "link-object " + (string)osGetLinkNumber("Object"));
        llSay(0, "link-primitive " + (string)osGetLinkNumber("Primitive"));
        llSay(0, "link-empty " + (string)osGetLinkNumber(""));
        llSay(0, "link-absent " + (string)osGetLinkNumber("Q541Absent"));
    }
}
