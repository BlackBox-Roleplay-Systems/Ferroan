default
{
    state_entry()
    {
        llSay(0, "size " + osSetPenSize("p ", 3));
        llSay(0, "size-negative " + osSetPenSize("", -2));
        llSay(0, "size-large " + osSetPenSize("", 2147483647));
        llSay(0, "colour-name " + osSetPenColor("c ", "Red"));
        llSay(0, "colour-hex " + osSetPenColor("", "FFFF0000"));
        llSay(0, "colour-vector " + osSetPenColor("v ", <1, 0, 0>));
        llSay(0, "colour-alpha " + osSetPenColor("a ", <0.5, 0.25, 0>, 0.5));
        llSay(0, "colour " + osSetPenColour("k ", "Blue"));
        llSay(0, "cap " + osSetPenCap("b ", "both", "round"));
        llSay(0, "cap-chain " + osSetPenCap(osSetPenSize("", 5), "end", "flat"));
    }
}
