// Q371's id-text section: the five id forms the delivery
// must tell apart, in call order, to the child at link 2.
default
{
    state_entry()
    {
        llSay(0, "sender entry");
        llSay(0, "fire nullkey 2 401");
        llMessageLinked(2, 401, "p", NULL_KEY);
        llSay(0, "fire tokentext 2 402");
        llMessageLinked(2, 402, "p", "token");
        llSay(0, "fire emptyid 2 403");
        llMessageLinked(2, 403, "p", "");
        llSay(0, "fire nodashid 2 404");
        llMessageLinked(2, 404, "p", "0000000000000000000000000000c001");
        llSay(0, "fire upperid 2 405");
        llMessageLinked(2, 405, "p", "00000000-0000-0000-0000-00000371C001");
        llSay(0, "sender fired");
    }
}
