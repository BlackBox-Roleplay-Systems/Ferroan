// P4.G4.1's writer: in the root prim of the two-prim linkset, it runs
// the row's sequence inside state_entry and says every figure.
default
{
    state_entry()
    {
        integer r;
        llSay(0, "writer entry");
        r = llLinksetDataWrite("alpha", "one");
        llSay(0, "writer w1 " + (string)r);
        llSay(0, "writer c1 " + (string)llLinksetDataCountKeys());
        llSay(0, "writer a1 " + (string)llLinksetDataAvailable());
        llSay(0, "writer r1 " + llLinksetDataRead("alpha"));
        r = llLinksetDataWrite("alpha", "two");
        llSay(0, "writer w2 " + (string)r);
        r = llLinksetDataWrite("alpha", "two");
        llSay(0, "writer w3 " + (string)r);
        llSay(0, "writer a2 " + (string)llLinksetDataAvailable());
        llSay(0, "writer r2 " + llLinksetDataRead("beta"));
        r = llLinksetDataWrite("", "x");
        llSay(0, "writer w4 " + (string)r);
        r = llLinksetDataWrite("gamma", "v");
        llSay(0, "writer w5 " + (string)r);
        llSay(0, "writer a3 " + (string)llLinksetDataAvailable());
        r = llLinksetDataWrite("gamma", "");
        llSay(0, "writer w6 " + (string)r);
        llSay(0, "writer a4 " + (string)llLinksetDataAvailable());
        llSay(0, "writer r3 " + llLinksetDataRead("gamma"));
        r = llLinksetDataWrite("delta", "");
        llSay(0, "writer w7 " + (string)r);
        r = llLinksetDataWrite(" ", "x");
        llSay(0, "writer w8 " + (string)r);
        llSay(0, "writer c2 " + (string)llLinksetDataCountKeys());
        llLinksetDataReset();
        llSay(0, "writer c3 " + (string)llLinksetDataCountKeys());
        llSay(0, "writer a5 " + (string)llLinksetDataAvailable());
        llSay(0, "writer r4 " + llLinksetDataRead("alpha"));
        llLinksetDataReset();
        llSay(0, "writer done");
    }
    linkset_data(integer action, string name, string value)
    {
        llSay(0, "writer got " + (string)action + " " + name + " " + value);
    }
}
