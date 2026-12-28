default
{
    state_entry()
    {
        osSetParcelMusicURL("http://oracle.invalid/q521-other"); llSay(0, "other-music");
        osSetParcelMediaURL("http://oracle.invalid/q521-other-media"); llSay(0, "other-media");
        osSetParcelSIPAddress("sip:other@oracle.invalid"); llSay(0, "other-sip");
    }
}
