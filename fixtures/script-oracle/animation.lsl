// Q476 (P4.G9.2): the animation recording script. One source for every
// section; the section's grant state is what moves the answers. The
// constants are the recording's fixed ids and the pin table's own texts.
string AVATAR = "00000000-0000-0000-0000-000047600002";
string DANCE1 = "b68a3d7c-de9e-fc87-eec8-543d787e5b0d";
string DANCE2 = "928cae18-e31d-76fd-9cc9-2f55160ff818";
string MISSING = "00000000-0000-0000-0000-000047600009";
string WAVE = "Q476Wave";

// Every animation the list holds, as its index, entry type and text:
// the pin's list holds the UUIDs' strings, and Phlox reports a string
// that parses as a UUID as type 4, a key, not as 3 (LSLSystemAPI.cs
// 16127-16129) — the type line carries that sniff, and a port
// answering 3 for a text entry diverges here. The loop variable is
// declared ahead of the loop: the pin's grammar takes an expression
// statement, not a declaration, as a for-initializer (LSL.g4's
// forStmt; Q505's pin fact).
integer dump(list l, string tag)
{
    integer n = llGetListLength(l);
    integer i;
    llSay(0, tag + " n " + (string)n);
    for (i = 0; i < n; i++)
        llSay(0, tag + " e" + (string)i + " t" + (string)llGetListEntryType(l, i) + " " + (string)llList2String(l, i));
    return n;
}

// The parameter is not named state: the grammar's lexer takes 'state'
// as a keyword (stateDef, stateChangeStmt), and an identifier spelled
// like it is a compile refusal — the loader's own errors, read through
// the harness's WaitForCompileErrors, proved exactly that on this
// set's second run.
integer ovrSay(string tag, string stateName)
{
    llSay(0, tag + " [" + llGetAnimationOverride(stateName) + "]");
    return 0;
}

default
{
    state_entry()
    {
        // The two reads first: they check no grant, and every section answers them.
        llSay(0, "anim0 " + llGetAnimation(AVATAR));
        dump(llGetAnimationList(AVATAR), "list0");
        // The same two under the engine's declared key form: the cast
        // compresses and the constant does not, and both answers are one text.
        llSay(0, "anim0k " + llGetAnimation((key)"00000000-0000-0000-0000-000047600002"));
        dump(llGetAnimationList((key)"00000000-0000-0000-0000-000047600002"), "list0k");

        // The entry-type acceptance table: the ten fixed texts below run
        // through the same dump, so the pin's UUID.TryParse acceptance
        // is recorded entry by entry - leading spaces skipped, at least
        // 32 characters, the dashed form at 36 with its dashes at 8,
        // 13, 18 and 23 and spaces tolerated only past 35, the undashed
        // form of 32 hex digits, every digit a hex nibble in either
        // case (UUID.cs 865-885 and 1006-1012). The animation lists
        // exercise the accepted baseline alone; a sniff accepting too
        // much or too little diverges on these ten.
        dump(["b68a3d7c-de9e-fc87-eec8-543d787e5b0d", "B68A3D7C-DE9E-FC87-EEC8-543D787E5B0D", "b68a3d7cde9efc87eec8543d787e5b0d", " b68a3d7c-de9e-fc87-eec8-543d787e5b0d", "b68a3d7c-de9e-fc87-eec8-543d787e5b0d ", "b68a3d7c-de9e-fc87-eec8-543d787e5b0", "b68a3d7c-de9effc87-eec8-543d787e5b0d", "g68a3d7c-de9e-fc87-eec8-543d787e5b0d", "b68a3d7c de9e-fc87-eec8-543d787e5b0d", ""], "probe");
        // The start forms: the built-in by its UUID text FIRST, while the
        // set does not hold it yet, so the list below tells a resolver with
        // the text arm from one without; then the same built-in by name (the
        // duplicate where the gate passed), the other built-in, the two
        // not-found shouts, the inventory animation by name, and its
        // duplicate.
        llStartAnimation(DANCE1);
        dump(llGetAnimationList(AVATAR), "list1");
        llStartAnimation("dance1");
        llStartAnimation("DANCE2");
        llStartAnimation(MISSING);
        llStartAnimation("no such dance");
        llStartAnimation(WAVE);
        llStartAnimation(WAVE);
        dump(llGetAnimationList(AVATAR), "list2");

        // The stop forms: built-in by name, the other built-in by its UUID text
        // (the stop form accepts a key), the inventory animation by name — then
        // the three that answer nothing: a UUID nothing holds, an unknown name,
        // and the default itself (the pin's reset branch, which plays no pack).
        llStopAnimation("dance1");
        llStopAnimation(DANCE2);
        llStopAnimation(WAVE);
        dump(llGetAnimationList(AVATAR), "list3");
        llStopAnimation(MISSING);
        llStopAnimation("no such dance");
        llStopAnimation("STAND");
        dump(llGetAnimationList(AVATAR), "list4");

        // The override trio: unset, then set by built-in name in both cases
        // (lower case in, the table's name out), by a UUID text the table does
        // not hold, by the inventory animation's name, by a name nothing is
        // (the not-found refusal, storing nothing), the state reset, the ALL
        // reset, and the two states the final map holds.
        ovrSay("ovr0", "SIT");
        llSetAnimationOverride("SIT", "DANCE2");
        ovrSay("ovr1", "SIT");
        llSetAnimationOverride("CROUCH", "dance3");
        ovrSay("ovr2", "CROUCH");
        llSetAnimationOverride("WALK", MISSING);
        ovrSay("ovr3", "WALK");
        llSetAnimationOverride("FLY", WAVE);
        ovrSay("ovr4", "FLY");
        llSetAnimationOverride("RUN", "no such dance");
        ovrSay("ovr5", "RUN");
        llResetAnimationOverride("SIT");
        ovrSay("ovr6", "SIT");
        llSetAnimationOverride("JUMP", "DANCE4");
        llResetAnimationOverride("ALL");
        ovrSay("ovr7", "JUMP");
        llSetAnimationOverride("CROUCH", "DANCE5");
        llSetAnimationOverride("WALK", MISSING);
        // The last act: start the inventory animation again, so the two
        // granted sections end holding a scripted entry — the anim lines
        // carry the part's UUID as its object id — while the silent four
        // end on the default alone. The stop above removed it, so this
        // add plays where the gate passed.
        llStartAnimation(WAVE);
        llSay(0, "done");
    }
}
