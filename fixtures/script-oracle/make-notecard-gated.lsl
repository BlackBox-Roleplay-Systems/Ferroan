default
{
    state_entry()
    {
        llSay(0, "before");
        osMakeNotecard("made", "text");
        llSay(0, "done");
    }
}
