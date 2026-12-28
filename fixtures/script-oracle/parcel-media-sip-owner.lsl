default
{
    state_entry()
    {
        osSetParcelMusicURL("http://oracle.invalid/q521-music"); llSay(0, "owner-music-accepted");
        osSetParcelMusicURL("not a url"); llSay(0, "owner-music-refused");
        osSetParcelMusicURL("HTTP://ORACLE.INVALID/UPPER"); llSay(0, "owner-music-upper");
        osSetParcelMusicURL("   "); llSay(0, "owner-music-blank");
        osSetParcelMediaURL("https://oracle.invalid:8443/stream?a=1#b"); llSay(0, "owner-media-accepted");
        osSetParcelMediaURL("oracle.invalid/q521"); llSay(0, "owner-media-refused");
        osSetParcelMediaURL(""); llSay(0, "owner-media-blank");
        osSetParcelMediaURL("http://oracle.invalid/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"); llSay(0, "owner-media-long");
        osSetParcelSIPAddress("sip:owner@oracle.invalid"); llSay(0, "owner-sip");
    }
}
