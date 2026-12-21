// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// text.txt: Q506 (P4.G12.9 — text, sit and touch text, click action and
// particles) recording: nineteen sections, one per part state or function
// cluster, each a harness run that rezzes one LSL script into a part (or a
// linkset child), pumps it to a stop, and records what the script said and
// what every part of the group holds.
//
// The row's functions have no read-back but llGetLinkSitFlags, so the
// recording's evidence is the part dump: every section records every part's
// state before the run — the fresh-part baseline the replay fixture has to
// reproduce, the pin's constructor defaults and all — and after it: the
// floating text and its packed ARGB colour, the touch and sit labels, the
// click-action byte, the particle blob, and the sit-flag word (the derived
// SIT_FLAG_* word, SitFlagsStored, the three readable bits and
// IsSitTargetSet). Every dump line also carries the part's PseudoCRC before
// and after, pinned to one base so the lines do not move between runs: the
// pin's ScheduleFullUpdate increments it even with zero
// clients (SceneObjectPart.cs 3402-3408), so the after-minus-before delta is
// exactly the number of full updates the script's calls scheduled — text
// schedules only when the text or the colour changed (SetText 4321/4330),
// touch and click always (4151/4181), sit never (4128-4138), particles
// always (10093), sit flags never (17063-17067). A handler that schedules
// the wrong count, or none, fails the delta compare.
//
// The sections, each with its own script whose SHA-256 the `script` line ties
// to it:
//
// - text: llSetText on a fresh root — plain, an identical rewrite (the
//   no-schedule case), a clamped colour and an over-one alpha, a 300-byte
//   text cut to 254 with an identical 254-byte rewrite that schedules
//   nothing (the cut's proof), a 253-byte text plus two e-acute cut at the
//   character boundary (both dropped whole) with an identical 253-byte
//   rewrite, and an empty write.
// - touch_sit: llSetTouchText (plain, empty, and a 40-byte label cut to
//   36 — the last write, so the dump's final state carries the cut) and
//   llSetSitText (plain, a 40-byte label cut to 36); the touch calls each
//   schedule, the sit calls schedule nothing, and the final dump carries
//   both labels' cuts.
// - click: the ten CLICK_ACTION_* values in order, the last one final.
// - click_pay: PAY alone — the pin's fallback to NONE with no money event in
//   the script (PrimSetClickAction 4175-4178). Ferroan applies the fallback
//   unconditionally; docs/found/Q506.md records the divergence.
// - click_wrap_300 / click_wrap_minus: the byte-cast wraps (300 to 44, -1 to
//   255), each final in its own section, so a saturating handler fails one.
// - particles_full: one llParticleSystem carrying every rule with
//   distinctive binary-exact values, INNERANGLE/OUTERANGLE before
//   ANGLE_BEGIN/ANGLE_END — the deprecated rules clear PartFlags' 0x02 bit
//   and the replacement rules set it, so the final word and the final angles
//   both prove the order — and a valid texture and target key.
// - particles_defaults: a one-rule list; the blob proves every SL default
//   (GetNewParticleSystemWithSLDefaultValues 9938-9959).
// - particles_empty: the empty list — RemoveParticleSystem's empty blob and
//   its schedule (9961-9967, 10093).
// - particles_limits: the over-limit values — max age 100 to 30, accel
//   200/-200/150 to 100/-100/100, burst radius 100 to 50, scales 10/-3 and
//   7.96875/8 to 7.96875/0 and 7.96875/7.96875, burst rate 0.01 to the 0.05
//   floor, and SRC_MAX_AGE -5 (unlimited, packs as zero).
// - particles_nan: a NaN burst rate (llSqrt(-1.0)) — the floor is an `if`,
//   not a clamp (9990-9993), so the NaN rides to the packer, which answers
//   zero bytes.
// - particles_fallback: an unparseable texture key (KeyOrName's UUID.Zero)
//   and an unparseable target key (the part's own UUID, 10055-10060); the
//   part carries the shared Source id, so the blob's embedded UUID is the
//   fixture's.
// - particles_odd: an unknown rule id, a string rule id and a trailing odd
//   element — the pair loop (9975-9977) ignores all three.
// - particles_pack: the two byte positions the port's fixed packing
//   divergences sat in, each carrying a value that tells them apart — a
//   texture and a target key whose first eight bytes are all non-zero (the
//   probed 11f8aa9c-… and the index-run UUID; the old double reversal
//   permuted exactly those bytes, and every other UUID the recording
//   carries — the fixture parts and the …5065/…5066 keys — is zero there,
//   the pin packs text order at BitPack.cs 250-273), and a glow pair
//   (-1.0 against 1.0: HasGlow's || at ParticleSystem.cs 218 keeps the
//   two bytes on the blob, and the pin's unchecked cast at 364-365 wraps
//   the start byte to 1, where a saturating cast answers 0).
// - sitflags: a root with a sit target set; eight llGetLinkSitFlags
//   readbacks the script says itself (the row's only in-script observable),
//   across LINK_THIS, LINK_ALL_OTHERS (the empty solo selection answers 0)
//   and LINK_ROOT, with the sit-target bit surviving every write (it is
//   read-only).
// - sitflags_linkset: the same word over a linked root and child with the
//   script in the child: LINK_SET, LINK_ALL_CHILDREN and LINK_ROOT
//   selections, the first part of each selection answering the readbacks.
// - link_particles: llLinkParticleSystem over LINK_SET, LINK_ALL_OTHERS and
//   LINK_THIS with the script in the child — the root's and the child's final
//   blobs differ in exactly one byte (max age 11 against 22), and the two
//   calls advance the root's CRC twice; the child's dump carries one more
//   than its two calls from the engine's script-load schedule on the
//   non-root part (docs/found/Q506.md).
// - host_linkset: llSetText, llSetTouchText, llSetSitText and
//   llSetClickAction with the script in the child: every write lands on the
//   child (m_host), the root stays at its fresh state, and the child's dump
//   carries four — the three the functions schedule (text, touch, click; sit
//   schedules nothing) and the engine's script-load one.
// - link_numbers: the numeric link selectors with the script in the child —
//   the child picked by its positive link number (two readbacks around a
//   sit-flags write and a particle write whose blob lands on the child
//   alone), the four negative selectors as literals (the pin's own
//   SlConst.cs 134-138 values; the child's write before the readbacks
//   leaves the root's fresh word and the child's written word different,
//   so a transposed OTHERS/CHILDREN pair reads back swapped words), a
//   number past the last prim and an unknown negative (each answering 0,
//   the unknown negative's particle write landing nowhere — the child keeps
//   the positive write's blob, the dropped one's value proving it).
//
// The said lines are the script's own markers — and, in the sitflags
// sections, the readbacks' values as truncated integers, exact for these
// values — one per case in list order, as the scale recording's are. The
// Rust compare in crates/ferroan-scene/src/frame/tests/text_replay.rs
// replays each section on the Ferroan frame through the region-start path —
// the entry the production region start runs — and reads every part back
// through the frame's part-state read.
//
// The section runs rez into the placed part (the harness's RezScriptInto, the
// engine's OnRezScript through reflection), which is the rez entry; the
// answers are the engine's and the parts', not the region start's.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class TextSet : RecordingSet
    {
        public override string Name => "text";

        public override string Record(string revision, bool yengine) => RunText(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("text.lsl", TextScript),
                ("touch-sit.lsl", TouchSitScript),
                ("click.lsl", ClickScript),
                ("click-pay.lsl", ClickPayScript),
                ("click-wrap-300.lsl", ClickWrap300Script),
                ("click-wrap-minus.lsl", ClickWrapMinusScript),
                ("particles-full.lsl", ParticlesFullScript),
                ("particles-defaults.lsl", ParticlesDefaultsScript),
                ("particles-empty.lsl", ParticlesEmptyScript),
                ("particles-limits.lsl", ParticlesLimitsScript),
                ("particles-nan.lsl", ParticlesNanScript),
                ("particles-fallback.lsl", ParticlesFallbackScript),
                ("particles-odd.lsl", ParticlesOddScript),
                ("particles-pack.lsl", ParticlesPackScript),
                ("sitflags.lsl", SitFlagsScript),
                ("sitflags-linkset.lsl", SitFlagsLinksetScript),
                ("link-particles.lsl", LinkParticlesScript),
                ("host-linkset.lsl", HostLinksetScript),
                ("link-numbers.lsl", LinkNumbersScript),
            };
    }

    // ── The fixed ids the recording carries ───────────────────────────────────

    // The dump records every part's UUID, and the fallback section's blob
    // embeds the part's own UUID (the SRC_TARGET_KEY fallback is part.UUID),
    // so the ids must not move between runs — the Scale set's linkset UUIDs
    // are random because it records none. The solo sections keep the shared
    // Source id.
    private static readonly UUID TextRootId = new("00000000-0000-0000-0000-000000506001");
    private static readonly UUID TextChildId = new("00000000-0000-0000-0000-000000506002");

    // The pinned PseudoCRC base every section's parts start from. The
    // constructor seeds the field from DateTime.UtcNow.Ticks
    // (SceneObjectPart.cs 463), and the engine's clock seam does not move
    // that reading, so the dump's crc lines would move between runs; the
    // field is public, and the replay compares the after-minus-before
    // delta, so pinning the base keeps every delta and makes the file
    // deterministic. The base is the one the replay fixture admits its
    // parts with (the text replay's TEXT_CRC_BASE), so the two worlds start
    // at the same number.
    private const int TextCrcBase = 0x50600001;

    // The long literals, built as the hash set builds its repeats: the source
    // stays ASCII and the e-acute is the escape, so the file's own encoding
    // cannot move the recorded bytes. The two short-of-the-cut literals are
    // the text echoes' texts: each is exactly what the cut before it stores,
    // so an identical rewrite that schedules nothing proves the stored width,
    // and a cut that landed elsewhere answers a different delta.
    private static readonly string Text300 = new string('x', 300);
    private static readonly string Text254 = new string('x', 254);
    private static readonly string Text253Ee = new string('a', 253) + "\u00e9\u00e9";
    private static readonly string Text253A = new string('a', 253);
    private static readonly string Label40T = new string('t', 40);
    private static readonly string Label40S = new string('s', 40);

    // ── The scripts ───────────────────────────────────────────────────────────

    /// <summary>One section's script: the standard default/state_entry shape with the calls inside.</summary>
    private static string LslScript(params string[] calls)
    {
        var sb = new StringBuilder("default\n{\n    state_entry()\n    {\n");
        foreach (var call in calls)
            sb.Append("        ").Append(call).Append('\n');
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>One LSL list literal: every rule and value pair, one per line.</summary>
    private static string RuleList(params (string Rule, string Value)[] rules)
        => "[\n" + string.Join(",\n", rules.Select(r => "            " + r.Rule + ", " + r.Value)) + "\n        ]";

    // The text cases, in the order the recording runs them: the identical
    // rewrite follows the write it repeats, so its no-schedule answer is the
    // pin's SetText comparison (4321/4330) and not an accident of order. The
    // two echo writes repeat the text each cut before them stores — the
    // 254 x the 300-byte write cuts to, the 253 a's the 253-byte-plus-two-
    // e-acute write cuts to at the character boundary — so each echo's
    // no-schedule answer is the cut's proof: a cut that landed at any other
    // width leaves different stored bytes, the echo is no longer identical,
    // and the section's delta answers one schedule more per echo. The empty
    // write is last on purpose and carries the clamp write's out-of-range
    // colour and alpha: the section's final dump is then the empty text's
    // clearing and the packed colour together, and the recorded colour is
    // the API-side clamp (PrimSetText clamps the components and the alpha to
    // 0..1 in float) and the pack's (int) truncation at once — 0.5 * 255 is
    // 127.5 and lands as 127 = 0x7f per channel and in the alpha, so a
    // rounding or an unclamped pack records a different final colour.
    private static string TextScript => LslScript(
        "llSetText(\"Hello, avatar!\", <1.0, 1.0, 1.0>, 1.0);",
        "llSay(0, \"text_plain\");",
        "llSetText(\"Hello, avatar!\", <1.0, 1.0, 1.0>, 1.0);",
        "llSay(0, \"text_same\");",
        "llSetText(\"clamped\", <2.0, -1.0, 0.5>, 1.7);",
        "llSay(0, \"text_clamp\");",
        "llSetText(\"" + Text300 + "\", <1.0, 1.0, 1.0>, 1.0);",
        "llSay(0, \"text_cap\");",
        "llSetText(\"" + Text254 + "\", <1.0, 1.0, 1.0>, 1.0);",
        "llSay(0, \"text_cap_echo\");",
        "llSetText(\"" + Text253Ee + "\", <0.5, 0.5, 0.5>, 0.5);",
        "llSay(0, \"text_split\");",
        "llSetText(\"" + Text253A + "\", <0.5, 0.5, 0.5>, 0.5);",
        "llSay(0, \"text_split_echo\");",
        "llSetText(\"\", <2.0, -1.0, 0.5>, 1.7);",
        "llSay(0, \"text_empty\");");

    // The touch label's cut has no echo to carry it — llSetTouchText
    // schedules unconditionally (4151), so a re-send would schedule the
    // same count whatever the cut stored — so the section ends with the
    // over-limit touch write instead: the dump's final state carries the
    // 36 t's the 40-byte write cuts to, which is the call site's width
    // read back, and the sit label's cut rides the same final dump. The
    // empty write keeps its schedule and its markers and moves to the
    // middle; the say count and the section's delta are the original's.
    private static string TouchSitScript => LslScript(
        "llSetTouchText(\"Enter\");",
        "llSay(0, \"touch_plain\");",
        "llSetTouchText(\"\");",
        "llSay(0, \"touch_empty\");",
        "llSetSitText(\"Sit here\");",
        "llSay(0, \"sit_plain\");",
        "llSetSitText(\"" + Label40S + "\");",
        "llSay(0, \"sit_cap\");",
        "llSetTouchText(\"" + Label40T + "\");",
        "llSay(0, \"touch_cap\");");

    private static string ClickScript => LslScript(
        "llSetClickAction(CLICK_ACTION_NONE);",
        "llSay(0, \"click_none\");",
        "llSetClickAction(CLICK_ACTION_SIT);",
        "llSay(0, \"click_sit\");",
        "llSetClickAction(CLICK_ACTION_BUY);",
        "llSay(0, \"click_buy\");",
        "llSetClickAction(CLICK_ACTION_PAY);",
        "llSay(0, \"click_pay\");",
        "llSetClickAction(CLICK_ACTION_OPEN);",
        "llSay(0, \"click_open\");",
        "llSetClickAction(CLICK_ACTION_PLAY);",
        "llSay(0, \"click_play\");",
        "llSetClickAction(CLICK_ACTION_OPEN_MEDIA);",
        "llSay(0, \"click_open_media\");",
        "llSetClickAction(CLICK_ACTION_ZOOM);",
        "llSay(0, \"click_zoom\");",
        "llSetClickAction(CLICK_ACTION_DISABLED);",
        "llSay(0, \"click_disabled\");",
        "llSetClickAction(CLICK_ACTION_IGNORE);",
        "llSay(0, \"click_ignore\");");

    private static string ClickPayScript => LslScript(
        "llSetClickAction(CLICK_ACTION_PAY);",
        "llSay(0, \"click_pay_fallback\");");

    private static string ClickWrap300Script => LslScript(
        "llSetClickAction(300);",
        "llSay(0, \"click_wrap_300\");");

    private static string ClickWrapMinusScript => LslScript(
        "llSetClickAction(-1);",
        "llSay(0, \"click_wrap_minus\");");

    // Every rule of the serializer, with values that are exact in binary and
    // distinctive against the SL defaults, so a wrong pack, clamp, order or
    // default answers different bytes. The deprecated angle rules come before
    // the replacement rules on purpose: the pair loop is order-sensitive
    // (INNERANGLE/OUTERANGLE clear PartFlags' 0x02, ANGLE_BEGIN/ANGLE_END
    // set it and replace the angles), and the final blob proves both. The
    // scale vectors carry the grammar's three components — a two-component
    // `<x, y>` is not a vector literal to this engine's parser — and the
    // serializer reads only x and y of them (10000-10007). The burst count
    // rides a text value on purpose: the integer rules read their value
    // through GetLSLIntegerItem (414-435), so the blob's count byte is the
    // text element's parse made end to end, while the flags, pattern and
    // blend rules keep int literals for the int element's own path.
    private static string ParticlesFullScript => LslScript(
        "llParticleSystem(" + RuleList(
            ("PSYS_PART_FLAGS", "0x103"),
            ("PSYS_PART_START_COLOR", "<0.25, 0.5, 0.75>"),
            ("PSYS_PART_START_ALPHA", "0.125"),
            ("PSYS_PART_END_COLOR", "<1.0, 0.5, 0.0>"),
            ("PSYS_PART_END_ALPHA", "0.875"),
            ("PSYS_PART_START_SCALE", "<0.5, 0.25, 0.0>"),
            ("PSYS_PART_END_SCALE", "<1.0, 0.75, 0.0>"),
            ("PSYS_PART_MAX_AGE", "12.5"),
            ("PSYS_SRC_ACCEL", "<1.5, -2.25, 0.125>"),
            ("PSYS_SRC_PATTERN", "PSYS_SRC_PATTERN_ANGLE_CONE"),
            ("PSYS_SRC_INNERANGLE", "0.375"),
            ("PSYS_SRC_OUTERANGLE", "0.625"),
            ("PSYS_SRC_TEXTURE", "\"00000000-0000-0000-0000-000000005065\""),
            ("PSYS_SRC_BURST_RATE", "0.25"),
            ("PSYS_SRC_BURST_PART_COUNT", "\"3\""),
            ("PSYS_SRC_BURST_RADIUS", "2.5"),
            ("PSYS_SRC_BURST_SPEED_MIN", "1.25"),
            ("PSYS_SRC_BURST_SPEED_MAX", "3.75"),
            ("PSYS_SRC_MAX_AGE", "30.0"),
            ("PSYS_SRC_TARGET_KEY", "\"00000000-0000-0000-0000-000000005066\""),
            ("PSYS_SRC_OMEGA", "<0.125, -0.25, 0.5>"),
            ("PSYS_SRC_ANGLE_BEGIN", "0.5"),
            ("PSYS_SRC_ANGLE_END", "1.5"),
            ("PSYS_PART_START_GLOW", "0.75"),
            ("PSYS_PART_END_GLOW", "0.25"),
            ("PSYS_PART_BLEND_FUNC_SOURCE", "PSYS_PART_BF_SOURCE_COLOR"),
            ("PSYS_PART_BLEND_FUNC_DEST", "PSYS_PART_BF_ONE_MINUS_DEST_COLOR")
        ) + ");",
        "llSay(0, \"particles_full\");");

    private static string ParticlesDefaultsScript => LslScript(
        "llParticleSystem([PSYS_PART_MAX_AGE, 5.0]);",
        "llSay(0, \"particles_defaults\");");

    private static string ParticlesEmptyScript => LslScript(
        "llParticleSystem([]);",
        "llSay(0, \"particles_empty\");");

    // The over-limit values, each past a different clamp, plus the one rule
    // with no limit at all (SRC_MAX_AGE, 10042-10044) going negative: the
    // packer answers its zero for a value at or below 1e-6.
    private static string ParticlesLimitsScript => LslScript(
        "llParticleSystem(" + RuleList(
            ("PSYS_PART_MAX_AGE", "100.0"),
            ("PSYS_SRC_ACCEL", "<200.0, -200.0, 150.0>"),
            ("PSYS_SRC_BURST_RADIUS", "100.0"),
            ("PSYS_PART_START_SCALE", "<10.0, -3.0, 0.0>"),
            ("PSYS_SRC_BURST_RATE", "0.01"),
            ("PSYS_PART_END_SCALE", "<7.96875, 8.0, 0.0>"),
            ("PSYS_SRC_MAX_AGE", "-5.0")
        ) + ");",
        "llSay(0, \"particles_limits\");");

    // The NaN rides the `if` floor (9990-9993: NaN < 0.05 is false, so the
    // floor does not fire) to the packer, whose `value <= 1e-6` test is also
    // false for a NaN and whose saturating cast answers zero.
    private static string ParticlesNanScript => LslScript(
        "llParticleSystem([PSYS_SRC_BURST_RATE, llSqrt(-1.0), PSYS_PART_MAX_AGE, 5.0]);",
        "llSay(0, \"particles_nan\");");

    // Neither key parses: the texture answers UUID.Zero (KeyOrName 7132-7146,
    // no inventory item carries either string), and the target answers the
    // part's own UUID (10055-10060) — the shared Source id, which the
    // replay's fixture part carries too.
    private static string ParticlesFallbackScript => LslScript(
        "llParticleSystem(" + RuleList(
            ("PSYS_SRC_TEXTURE", "\"not-a-uuid-key\""),
            ("PSYS_SRC_TARGET_KEY", "\"also-not-a-uuid\""),
            ("PSYS_PART_MAX_AGE", "6.0")
        ) + ");",
        "llSay(0, \"particles_fallback\");");

    // The pair loop's three refusals: an unknown rule id, a rule id that is
    // not a number (int.TryParse fails, the rule answers -1, 9972-9973), and
    // a trailing odd element the loop's `i + 1 < length` never pairs.
    private static string ParticlesOddScript => LslScript(
        "llParticleSystem([999, 1.0, \"abc\", 2.0, PSYS_PART_MAX_AGE, 4.0, 5.0]);",
        "llSay(0, \"particles_odd\");");

    // The two byte positions the port's fixed packing divergences sat in,
    // with the values that tell them apart: the keys' first eight bytes all
    // non-zero — the probed UUID and the index run, the two the pin's own
    // compiled packer answered (BitPack.cs 250-273) — so the text order the
    // pin packs is the order the blob carries, where every other recorded
    // UUID is zero in its first eight bytes and invariant under any
    // permutation; and the glow pair whose start product (-255) wraps to 1
    // under the pin's unchecked cast (ParticleSystem.cs 364-365, HasGlow's
    // || at 218 keeping the end's 1.0 on the blob) while a saturating cast
    // answers 0. MAX_AGE carries the defaults section's own value, so the
    // blob's shape is the defaults' plus the two positions above.
    private static string ParticlesPackScript => LslScript(
        "llParticleSystem(" + RuleList(
            ("PSYS_SRC_TEXTURE", "\"11f8aa9c-b071-4242-836b-13b7abe0d489\""),
            ("PSYS_SRC_TARGET_KEY", "\"01020304-0506-0708-090a-0b0c0d0e0f10\""),
            ("PSYS_PART_START_GLOW", "-1.0"),
            ("PSYS_PART_END_GLOW", "1.0"),
            ("PSYS_PART_MAX_AGE", "5.0")
        ) + ");",
        "llSay(0, \"particles_pack\");");

    // The readbacks the script says itself: the fresh word (the sit-target
    // bit plus the part's fresh ALLOW_UNSIT), the word after each write, the
    // empty solo selection's 0, and the root selection's word after the last
    // write. SIT_FLAG_SIT_TARGET is read-only: every write ignores it and
    // the target survives all of them.
    private static string SitFlagsScript => LslScript(
        "llSay(0, \"get_fresh \" + (string)(llGetLinkSitFlags(LINK_THIS)));",
        "llSetLinkSitFlags(LINK_THIS, 6);",
        "llSay(0, \"get_after_6 \" + (string)(llGetLinkSitFlags(LINK_THIS)));",
        "llSetLinkSitFlags(LINK_THIS, 48);",
        "llSay(0, \"get_after_48 \" + (string)(llGetLinkSitFlags(LINK_THIS)));",
        "llSetLinkSitFlags(LINK_THIS, 51);",
        "llSay(0, \"get_after_51 \" + (string)(llGetLinkSitFlags(LINK_THIS)));",
        "llSetLinkSitFlags(LINK_THIS, 1);",
        "llSay(0, \"get_after_1 \" + (string)(llGetLinkSitFlags(LINK_THIS)));",
        "llSay(0, \"get_others \" + (string)(llGetLinkSitFlags(LINK_ALL_OTHERS)));",
        "llSetLinkSitFlags(LINK_ALL_OTHERS, 48);",
        "llSay(0, \"get_after_others \" + (string)(llGetLinkSitFlags(LINK_THIS)));",
        "llSetLinkSitFlags(LINK_ROOT, 34);",
        "llSay(0, \"get_root \" + (string)(llGetLinkSitFlags(LINK_ROOT)));");

    // The linkset walk: the fresh child word, the LINK_SET write over both,
    // the ALL_CHILDREN write over the child only, the ROOT write over the
    // root only, and the first-part-of-each-selection readbacks.
    private static string SitFlagsLinksetScript => LslScript(
        "llSay(0, \"get_this \" + (string)(llGetLinkSitFlags(LINK_THIS)));",
        "llSetLinkSitFlags(LINK_SET, 6);",
        "llSay(0, \"get_root_after_set \" + (string)(llGetLinkSitFlags(LINK_ROOT)));",
        "llSay(0, \"get_this_after_set \" + (string)(llGetLinkSitFlags(LINK_THIS)));",
        "llSetLinkSitFlags(LINK_ALL_CHILDREN, 16);",
        "llSay(0, \"get_this_after_children \" + (string)(llGetLinkSitFlags(LINK_THIS)));",
        "llSetLinkSitFlags(LINK_ROOT, 48);",
        "llSay(0, \"get_root_after_root \" + (string)(llGetLinkSitFlags(LINK_ROOT)));",
        "llSay(0, \"get_all_children \" + (string)(llGetLinkSitFlags(LINK_ALL_CHILDREN)));",
        "llSay(0, \"get_set_first \" + (string)(llGetLinkSitFlags(LINK_SET)));");

    // The link selection walk with the script in the child: LINK_SET writes
    // both (then ALL_OTHERS overwrites the root and THIS the child), so the
    // final blobs differ per part and each part's CRC advanced twice.
    private static string LinkParticlesScript => LslScript(
        "llLinkParticleSystem(LINK_SET, [PSYS_PART_MAX_AGE, 33.0]);",
        "llSay(0, \"link_set_done\");",
        "llLinkParticleSystem(LINK_ALL_OTHERS, [PSYS_PART_MAX_AGE, 11.0]);",
        "llSay(0, \"link_all_others_done\");",
        "llLinkParticleSystem(LINK_THIS, [PSYS_PART_MAX_AGE, 22.0]);",
        "llSay(0, \"link_this_done\");");

    // The m_host walk: every write lands on the child, the root stays fresh.
    private static string HostLinksetScript => LslScript(
        "llSetText(\"child text\", <0.25, 0.5, 0.75>, 0.5);",
        "llSay(0, \"host_text\");",
        "llSetTouchText(\"child touch\");",
        "llSay(0, \"host_touch\");",
        "llSetSitText(\"child sit\");",
        "llSay(0, \"host_sit\");",
        "llSetClickAction(CLICK_ACTION_BUY);",
        "llSay(0, \"host_click\");");

    // The numeric link selectors, with the script in the child (root 1,
    // child 2). The child is picked by its positive link number: a
    // readback of its fresh word, a sit-flags write (6: allow-unsit and
    // scripted-only, the two stored-adjacent bits the dump carries) and a
    // readback of the written word, then a particle write whose blob lands
    // on the child alone. The four negative selectors ride as literals —
    // the pin's SlConst.cs 134-138 values, -1 LINK_SET, -2
    // LINK_ALL_OTHERS, -3 LINK_ALL_CHILDREN and -4 LINK_THIS — read back
    // after the child's write, so the root's fresh word and the child's
    // written word differ and a transposed OTHERS/CHILDREN pair reads back
    // swapped words (the SET and OTHERS literals answer the root's word
    // either way here, the script's own prim being last in SET's selection
    // and absent from OTHERS'; the pair's own transposition the write
    // sections carry — sitflags_linkset's SET write and link_particles'
    // CRC deltas). A number past the last prim (3 in this two-part linkset)
    // and an unknown negative (-99) each answer 0, and the unknown
    // negative's particle write lands nowhere: the child keeps the 12.0
    // blob the positive write stored. The two max ages sit below the pin's
    // 30.0 clamp (10013's LimitFloat, the particles_limits section's
    // "max age 100 to 30"), so the dropped write's 7.0 would answer a
    // different blob byte than the kept 12.0 were it to land — a 33.0 and
    // a 44.0 would both clamp to 30 and prove nothing. The sit-flags
    // readbacks are the row's only in-script observable; the particle
    // writes ride the dumps and the CRC deltas (the positive write's
    // schedule on the child, nothing from the unknown negative).
    private static string LinkNumbersScript => LslScript(
        "llSay(0, \"get_child_by_2 \" + (string)(llGetLinkSitFlags(2)));",
        "llSetLinkSitFlags(2, 6);",
        "llSay(0, \"get_child_after_2 \" + (string)(llGetLinkSitFlags(2)));",
        "llSay(0, \"get_set_by_minus1 \" + (string)(llGetLinkSitFlags(-1)));",
        "llSay(0, \"get_others_by_minus2 \" + (string)(llGetLinkSitFlags(-2)));",
        "llSay(0, \"get_children_by_minus3 \" + (string)(llGetLinkSitFlags(-3)));",
        "llSay(0, \"get_this_by_minus4 \" + (string)(llGetLinkSitFlags(-4)));",
        "llSay(0, \"get_none_by_3 \" + (string)(llGetLinkSitFlags(3)));",
        "llSay(0, \"get_none_by_minus99 \" + (string)(llGetLinkSitFlags(-99)));",
        "llLinkParticleSystem(2, [PSYS_PART_MAX_AGE, 12.0]);",
        "llSay(0, \"particles_by_2\");",
        "llLinkParticleSystem(-99, [PSYS_PART_MAX_AGE, 7.0]);",
        "llSay(0, \"particles_by_minus99\");");

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The eighteen sections in the order above: fourteen solo runs on the
    /// shared Source part (the sitflags section's part with its sit target
    /// set) and four linkset runs on a fixed root and child with the script
    /// in the child.
    /// </summary>
    private static string RunText(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        RunSoloSection(sb, yengine, "text", TextScript, _ => { }, 8);
        RunSoloSection(sb, yengine, "touch_sit", TouchSitScript, _ => { }, 5);
        RunSoloSection(sb, yengine, "click", ClickScript, _ => { }, 10);
        RunSoloSection(sb, yengine, "click_pay", ClickPayScript, _ => { }, 1);
        RunSoloSection(sb, yengine, "click_wrap_300", ClickWrap300Script, _ => { }, 1);
        RunSoloSection(sb, yengine, "click_wrap_minus", ClickWrapMinusScript, _ => { }, 1);
        RunSoloSection(sb, yengine, "particles_full", ParticlesFullScript, _ => { }, 1);
        RunSoloSection(sb, yengine, "particles_defaults", ParticlesDefaultsScript, _ => { }, 1);
        RunSoloSection(sb, yengine, "particles_empty", ParticlesEmptyScript, _ => { }, 1);
        RunSoloSection(sb, yengine, "particles_limits", ParticlesLimitsScript, _ => { }, 1);
        RunSoloSection(sb, yengine, "particles_nan", ParticlesNanScript, _ => { }, 1);
        RunSoloSection(sb, yengine, "particles_fallback", ParticlesFallbackScript, _ => { }, 1);
        RunSoloSection(sb, yengine, "particles_odd", ParticlesOddScript, _ => { }, 1);
        RunSoloSection(sb, yengine, "particles_pack", ParticlesPackScript, _ => { }, 1);
        RunSoloSection(sb, yengine, "sitflags", SitFlagsScript,
            part => part.SetSitTarget(true, new Vector3(0.0f, 1.0f, 0.0f), Quaternion.Identity), 8);
        RunLinksetSection(sb, yengine, "sitflags_linkset", SitFlagsLinksetScript, 7);
        RunLinksetSection(sb, yengine, "link_particles", LinkParticlesScript, 3);
        RunLinksetSection(sb, yengine, "host_linkset", HostLinksetScript, 4);
        RunLinksetSection(sb, yengine, "link_numbers", LinkNumbersScript, 10);

        return sb.ToString();
    }

    /// <summary>
    /// One solo section: a fresh part on the shared Source id, the section's
    /// setup (the sit target, where the section sets one), the script rezzed
    /// into it, and the part dumped before and after.
    /// </summary>
    private static void RunSoloSection(StringBuilder sb, bool yengine, string name, string script,
        Action<SceneObjectPart> setup, int sayCount)
    {
        using var h = TextHarness(yengine);
        var part = NewTextPart(PrimName, Source);
        setup(part);
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        RunTextSection(sb, h, name, script, part, new[] { part }, sayCount);
    }

    /// <summary>
    /// One linkset section: a fixed root and child linked into one group, the
    /// script rezzed into the child (the pin's m_host is the part itself),
    /// and both parts dumped before and after.
    /// </summary>
    private static void RunLinksetSection(StringBuilder sb, bool yengine, string name, string script, int sayCount)
    {
        using var h = TextHarness(yengine);
        var rootPart = NewTextPart("TextRoot", TextRootId);
        var root = new SceneObjectGroup(rootPart);
        h.Scene.AddNewSceneObject(root, false);
        root.AbsolutePosition = PrimAt;
        var childPart = NewTextPart("TextChild", TextChildId);
        var child = new SceneObjectGroup(childPart);
        h.Scene.AddNewSceneObject(child, false);
        root.LinkToGroup(child);
        // OnRezScript resolves the script's host through this very lookup
        // (PhloxEngine.cs), so a child the scene no longer resolves would
        // rez into a null host and answer nothing — the run fails here
        // instead of recording it (the Scale set's linkset rule).
        Require(h.Scene.GetSceneObjectPart(childPart.LocalId) != null,
            "the scene does not resolve the child part after linking");
        RunTextSection(sb, h, name, script, childPart, new[] { rootPart, childPart }, sayCount);
    }

    private static SceneObjectPart NewTextPart(string name, UUID uuid)
        => new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = uuid,
            // The constructor seeds PseudoCRC from the UTC clock; pin it so
            // the dump's crc lines are the base plus the run's own schedules.
            PseudoCRC = TextCrcBase,
        };

    /// <summary>
    /// One section's run: rez the script into <paramref name="scriptPart"/>,
    /// dump every part before the pump, pump until the script said every case
    /// and waits, dump again, and record the lines, the dumps and the queue.
    /// The run fails loudly unless the script settled on every case.
    /// </summary>
    private static void RunTextSection(StringBuilder sb, SchedulerHarness h, string name, string script,
        SceneObjectPart scriptPart, SceneObjectPart[] dumpParts, int sayCount)
    {
        string scriptHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script)));
        UUID item = h.RezScriptInto(scriptPart, script);
        // Before the pump: the fresh state the replay's fixture has to
        // reproduce, and the CRC the script's own deltas are taken from (the
        // setup's and the rez path's own increments — a linkset root carries
        // the link's AdjustChildPrimPermissions schedule — are in this
        // baseline and out of every delta).
        string before = DumpTextParts("before", dumpParts);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= sayCount && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException($"the {name} script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException($"the {name} script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != sayCount)
            throw new InvalidOperationException($"the {name} run said {h.SaidOn.Count} lines, not {sayCount}");
        Line(sb, "section " + name);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + scriptHash);
        WriteTextSaid(sb, h.SaidOn);
        sb.Append(before);
        sb.Append(DumpTextParts("after", dumpParts));
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>A harness for the text sections: the chat throttle's config the said runs use and the ChatModule that records every llSay.</summary>
    private static SchedulerHarness TextHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>One section's said lines, every one on channel 0, as hex.</summary>
    private static void WriteTextSaid(StringBuilder sb, IReadOnlyList<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            if (channel != 0)
                throw new InvalidOperationException("the text script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }

    /// <summary>
    /// Every part's state as one line each, in link-number order: the UUID,
    /// the four text fields as UTF-8 hex ("-" when empty), the colour as
    /// eight hex digits, the click byte, the particle blob as hex, and the
    /// sit-flag word with its parts — the derived SIT_FLAG_* word (the same
    /// rule PartSitFlags, LSLSystemAPI.cs 17035-17042, runs), SitFlagsStored
    /// and the three readable bits — plus the PseudoCRC the schedule deltas
    /// are taken from.
    /// </summary>
    private static string DumpTextParts(string when, SceneObjectPart[] parts)
    {
        var sb = new StringBuilder();
        foreach (var part in parts.OrderBy(p => p.LinkNum))
        {
            sb.Append("part ").Append(when).Append(' ').Append(part.LinkNum)
              .Append(" uuid ").Append(part.UUID)
              .Append(" text ").Append(OrDash(part.Text))
              .Append(" color ").Append(part.Color.ToString("x8"))
              .Append(" touch ").Append(OrDash(part.TouchName))
              .Append(" sit ").Append(OrDash(part.SitName))
              .Append(" click ").Append(part.ClickAction)
              .Append(" particles ").Append(OrDash(part.ParticleSystem))
              .Append(" sitflags ").Append(PartSitFlagsOf(part))
              .Append(" stored ").Append(part.SitFlagsStored)
              .Append(" unsit ").Append(part.AllowUnsit ? 1 : 0)
              .Append(" scripted ").Append(part.ScriptedSitOnly ? 1 : 0)
              .Append(" target ").Append(part.IsSitTargetSet ? 1 : 0)
              .Append(" crc ").Append(part.PseudoCRC)
              .Append('\n');
        }
        return sb.ToString();
    }

    /// <summary>The sit word of one part: the rule PartSitFlags (LSLSystemAPI.cs 17035-17042) runs, read from the part.</summary>
    private static int PartSitFlagsOf(SceneObjectPart part)
    {
        int flags = part.SitFlagsStored & (0x10 | 0x20);
        if (part.IsSitTargetSet)
            flags |= 0x01;
        if (part.AllowUnsit)
            flags |= 0x02;
        if (part.ScriptedSitOnly)
            flags |= 0x04;
        return flags;
    }

    /// <summary>A text field or blob as hex, or "-" when empty.</summary>
    private static string OrDash(string value)
        => value.Length == 0 ? "-" : Hex(Encoding.UTF8.GetBytes(value));

    private static string OrDash(byte[] bytes)
        => bytes.Length == 0 ? "-" : Hex(bytes);
}