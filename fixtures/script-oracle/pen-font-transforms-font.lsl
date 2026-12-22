default
{
    state_entry()
    {
        llSay(0, "size " + osSetFontSize("f ", 24));
        llSay(0, "size-negative " + osSetFontSize("", -1));
        llSay(0, "size-large " + osSetFontSize("", 2147483647));
        llSay(0, "name " + osSetFontName("n ", "Arial"));
        llSay(0, "name-spaced " + osSetFontName("", "My Font"));
        llSay(0, "chain " + osSetFontName(osSetFontSize("", 12), "Tahoma"));
    }
}
