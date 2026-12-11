default
{
    state_entry()
    {
        llSetText("Hello, avatar!", <1.0, 1.0, 1.0>, 1.0);
        llSay(0, "text_plain");
        llSetText("Hello, avatar!", <1.0, 1.0, 1.0>, 1.0);
        llSay(0, "text_same");
        llSetText("clamped", <2.0, -1.0, 0.5>, 1.7);
        llSay(0, "text_clamp");
        llSetText("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx", <1.0, 1.0, 1.0>, 1.0);
        llSay(0, "text_cap");
        llSetText("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaéé", <0.5, 0.5, 0.5>, 0.5);
        llSay(0, "text_split");
        llSetText("", <0.0, 0.0, 0.0>, 0.0);
        llSay(0, "text_empty");
    }
}
