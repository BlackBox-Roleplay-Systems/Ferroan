// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// prim-params-faces.txt: Q503's face and material recording (the P4.G12.7c
// row), the same rule walk Q501 recorded widened to the fifteen rules the row
// names — colour, texture, glow, fullbright, bump and shiny, texgen, normal,
// specular, alpha mode, the render material and the four glTF rules — plus
// IW_PRIM_ALPHA, whose set case sits inside the row's setter range. Five
// sections, one harness each:
//
// - box-faces: a lone box prim (six sides), full perm, one texture item in its
//   inventory and six seeded faces. Every rule written on ALL_SIDES and on one
//   face, each read back on faces 0 and 4, with the row's clamps, the stored
//   byte round-trips, the material rules' no-op writes and their default reads,
//   the render material and the four glTF rules. The scene-side lines after the
//   run read the texture entry the script cannot: every face's id, RGBA,
//   repeats, offsets, rotation, glow, fullbright, shiny, bump, texgen mapping
//   and MaterialID, and the default face's beside them.
// - box-stops: the same prim, the walk's stops over these rules — a rule whose
//   value is missing, a face that is not an integer, an argument of the wrong
//   type, a face the prim does not have — each read back beside the rule after
//   it, so the recording shows whether the walk stopped. Two cases shout on the
//   debug channel and the run asserts exactly those two.
// - key-fullperm and key-noperm: the same script on the two owner masks, the
//   get walk's texture read of an item the inventory holds (its name), of a key
//   no inventory holds (its key on full perm, NULL_KEY otherwise) and of a face
//   past the count, over the texture rule and over the render material and the
//   glTF reads, which share ConditionalMaterialNameOrUUID.
// - linkset: a root and a child, the script in the root. The face rules through
//   the link selectors, the link target mid-list, and the two reads Halcyon
//   names from the script's own prim: a child's texture by an item name only
//   the root holds, and a child's keyed texture read back on the child.
//
// The rule codes are the pin's compiler literals (SlConst.cs at Pin10
// 7dbaf74dd6: ALL_SIDES -1, PRIM_TEXTURE 17, PRIM_COLOR 18, PRIM_BUMP_SHINY 19,
// PRIM_FULLBRIGHT 20, PRIM_TEXGEN 22, PRIM_GLOW 25, PRIM_SPECULAR 36,
// PRIM_NORMAL 37, PRIM_ALPHA_MODE 38, PRIM_GLTF_NORMAL 45, PRIM_GLTF_EMISSIVE
// 46, PRIM_GLTF_METALLIC_ROUGHNESS 47, PRIM_GLTF_BASE_COLOR 48,
// PRIM_RENDER_MATERIAL 49, PRIM_LINK_TARGET 34 and IW_PRIM_ALPHA 11001), spelled
// as literals because Ferroan's front end carries no constant table for them.
// ALL_SIDES is spelled by name, which both engines declare.
//
// The said lines are the script's own exact text: the shared ExactText F and V
// renderers and the shared RenderList R renderer, one llSay line per case on
// channel 0 in case order, and the debug-channel shouts beside the cases that
// ran them. Every read-back is a pair of single-face get lists joined with " / "
// rather than one ALL_SIDES list: a six-sided prim's SPECULAR selection is
// forty-two elements and the glTF base-colour selection fifty-four, past what a
// single say line carries, while faces 0 and 4 tell an ALL_SIDES write (both
// moved) from a single-face write (only one moved) and the scene-side lines
// carry the other four faces byte for byte.
//
// Every case that writes is one helper: the write is its own statement inside it
// and it returns only the reads, so no `llSay` argument composes a write with a
// read of the same prim. Ferroan's LSL evaluates the operands of `+` right to
// left while concatenating left to right, so a composed write would answer the
// read from the state before it (docs/found/Q503.md); the pin is immediate either
// way, so this is the harness's shape and not the row's subject.
//
// The texture entry is seeded with six faces before each run, because the
// pin's own texgen, material and IW_PRIM_ALPHA reads take `GetFace(f)` and
// dereference it with no null check (9126-9135, 7313-7317), so an entry whose
// faces were never created would throw inside the walk rather than answer. The
// seeding creates the faces and leaves every value at its default, which is what
// the initial reads record.
//
// The recording carries no `queue` line: PRIM_COLOR calls
// SendFullUpdateToAllClients() unconditionally (7884) and the texture-entry
// rules raise the pin's changed event through UpdateTextureEntry, so the queue
// a run leaves is the engine's event posting and not this row's subject; the
// Rust parse refuses a queue line rather than compare one. The pin's
// ScriptSleep(200) the non-fast setter form closes with changes no recorded
// value, and the Ferroan bridge answers the walk without it, as Q501's recording
// establishes (docs/found/Q501.md).
//
// The two rule-level ShoutErrors this row's rules can raise (RenderMaterialKeyOrName
// 19875 and PrimSetGltf 19918) are recorded on the debug channel and are the one
// divergence here: Ferroan's setter walk carries a rule's stop, not a rule
// body's, so neither line is spoken and the override simply is not set. Both
// facts are in docs/found/Q503.md and in the set's entry file.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class PrimParamsFacesSet : RecordingSet
    {
        public override string Name => "prim-params-faces";

        public override string Record(string revision, bool yengine) => RunPrimParamsFaces(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] {
                ("prim-params-faces.lsl", PPFBuild(PPFFaceCases)),
                ("prim-params-faces-cases.txt", CasesText(PPFFaceCases)),
                ("prim-params-faces-stops.lsl", PPFBuild(PPFStopCases)),
                ("prim-params-faces-stops-cases.txt", CasesText(PPFStopCases)),
                ("prim-params-faces-key.lsl", PPFBuild(PPFKeyCases)),
                ("prim-params-faces-key-cases.txt", CasesText(PPFKeyCases)),
                ("prim-params-faces-link.lsl", PPFBuild(PPFLinkCases)),
                ("prim-params-faces-link-cases.txt", CasesText(PPFLinkCases)),
            };
    }

    // ── The pinned ids of this set, distinct from every other set's ──────────

    // The box prim of the three solo sections, and the linkset's two prims.
    private static readonly UUID PPFRoot = new("00000000-0000-0000-0000-000050300001");
    private static readonly UUID PPFChild = new("00000000-0000-0000-0000-000050300002");

    // The `tex` inventory item's own id.
    private static readonly UUID PPFItem = new("00000000-0000-0000-0000-000050300003");

    // The `tex` item's asset id: a Texture the prim's inventory holds, so
    // TextureKeyOrName resolves the name and ConditionalTextureNameOrUUID names
    // it back on either owner mask (an inventory item is named, not keyed).
    private static readonly UUID PPFTex = new("00000000-0000-0000-0000-0000503000a1");

    // An asset id no inventory here holds, so the read answers the key on a
    // full-perm prim and NULL_KEY on one a bit short of it.
    private static readonly UUID PPFOutside = new("00000000-0000-0000-0000-0000503000a2");

    // Two render-material and glTF asset ids no inventory holds: the render
    // material lookup wants an AssetType.Material item and none is added here,
    // so both are given as keys, which RenderMaterialKeyOrName and GltfTexture
    // both parse.
    private static readonly UUID PPFMat = new("00000000-0000-0000-0000-0000503000a3");
    private static readonly UUID PPFMatTwo = new("00000000-0000-0000-0000-0000503000a4");

    // The item name, and the two owner masks: full (copy, modify and transfer
    // together, the IsFullPerm test) and one a bit short of it.
    private const string PPFItemName = "ppftex";
    private static readonly uint PPFFullPerm =
        (uint)(OpenSim.Framework.PermissionMask.Copy | OpenSim.Framework.PermissionMask.Modify
               | OpenSim.Framework.PermissionMask.Transfer);
    private static readonly uint PPFNoCopyPerm =
        (uint)(OpenSim.Framework.PermissionMask.Modify | OpenSim.Framework.PermissionMask.Transfer
               | OpenSim.Framework.PermissionMask.Move);

    // ── The faces section's cases (Q503, the P4.G12.7c row) ──────────────────

    // Every rule once on ALL_SIDES and once on one face, each read back on faces
    // 0 and 4. The rule code is the first element of every rule the script
    // writes, so the comment beside each helper in PPFHelpers names it.
    private static readonly (string Name, string Expr)[] PPFFaceCases =
    {
        // The initial state through the getter walk, before any write: the
        // colour and the two narrow per-face rules over all six faces, the wide
        // ones over the pair, and the five override rules over the pair.
        ("color_initial", "PFG([18, ALL_SIDES])"),
        ("texture_initial", "PFG([17, 0]) + \" / \" + PFG([17, 4])"),
        ("glow_initial", "PFG([25, ALL_SIDES])"),
        ("fullbright_initial", "PFG([20, ALL_SIDES])"),
        ("bumpshiny_initial", "PFG([19, ALL_SIDES])"),
        ("texgen_initial", "PFG([22, ALL_SIDES])"),
        ("iwalpha_initial", "PFG([11001, 0])"),
        ("normal_initial", "PFG([37, 0]) + \" / \" + PFG([37, 4])"),
        ("specular_initial", "PFG([36, 0]) + \" / \" + PFG([36, 4])"),
        ("alphamode_initial", "PFG([38, ALL_SIDES])"),
        ("rendermaterial_initial", "PFG([49, ALL_SIDES])"),
        ("gltfb_base_initial", "PFG([48, 0]) + \" / \" + PFG([48, 4])"),
        ("gltf_normal_initial", "PFG([45, 0]) + \" / \" + PFG([45, 4])"),
        ("gltf_metal_initial", "PFG([47, 0]) + \" / \" + PFG([47, 4])"),
        ("gltf_emissive_initial", "PFG([46, 0]) + \" / \" + PFG([46, 4])"),
        // The colour rule: ALL_SIDES, then face 0, then face 4, then the alpha
        // and colour clamps, then the two conversions the pin's own try blocks
        // make — the alpha string Convert.ToDouble parses and the one it cannot
        // (the rule skipped, nothing written), and the colour that is not a
        // vector (the rule skipped and the walk on to the next element).
        ("color_allsides", "PfC(ALL_SIDES, <0.25,0.5,0.75>, 0.5)"),
        ("color_face0", "PfC(0, <1.0,0.0,0.0>, 1.0)"),
        ("color_face4", "PfC(4, <0.0,1.0,0.0>, 0.25)"),
        ("color_clamp", "PfC(ALL_SIDES, <2.0,-1.0,0.5>, 1.5)"),
        ("color_alpha_string", "PfCAlphaStr()"),
        ("color_alpha_bad", "PfCAlphaBad()"),
        ("color_bad", "PfCColorBad()"),
        // The texture rule: by the inventory name on ALL_SIDES, by its key on
        // face 0, by a name nothing holds and by the empty text (neither found:
        // the texture stays and the rest still applies), and a repeats/offsets/
        // rotation past what the stored bytes carry, read back after the entry
        // round-trip.
        ("texture_allsides_byname", "PfT(\"" + PPFItemName + "\", ALL_SIDES, <2.0,3.0,0.0>, <0.5,0.25,0.0>, 0.0)"),
        ("texture_face0_bykey", "PfT(\"" + PPFTex + "\", 0, <1.0,1.0,0.0>, <0.0,0.0,0.0>, 1.5707964)"),
        ("texture_allsides_missing", "PfT(\"nothere\", ALL_SIDES, <4.0,4.0,0.0>, <0.0,0.0,0.0>, 0.0)"),
        ("texture_allsides_empty", "PfT(\"\", ALL_SIDES, <5.0,5.0,0.0>, <0.0,0.0,0.0>, 0.0)"),
        ("texture_store_round", "PfT(\"" + PPFItemName + "\", ALL_SIDES, <1000.0,0.0001,0.0>, <2.5,-3.5,0.0>, 7.853982)"),
        // The glow rule: ALL_SIDES, face 0, and the two clamps SL documents
        // (glow is 0.0 to 1.0), then a face the prim does not have.
        ("glow_allsides", "PfGlow(ALL_SIDES, 0.5)"),
        ("glow_face0", "PfGlow(0, 1.0)"),
        ("glow_clamp_high", "PfGlow(ALL_SIDES, 2.0)"),
        ("glow_clamp_low", "PfGlow(ALL_SIDES, -1.0)"),
        ("glow_face_past", "PfGlow(6, 0.5)"),
        // The fullbright rule: ALL_SIDES, face 4, a nonzero integer that is not
        // one (Convert.ToInt32(...) != 0), and a face past the count.
        ("fullbright_allsides", "PfFb(ALL_SIDES, 1)"),
        ("fullbright_face4", "PfFb(4, 0)"),
        ("fullbright_nonzero", "PfFb(ALL_SIDES, 7)"),
        ("fullbright_face_past", "PfFb(6, 1)"),
        // The bump and shiny rule: ALL_SIDES at high shiny and bump 5, face 0 at
        // none and the largest bump the five bits carry, a shiny past 3 (none),
        // a bump past the mask, and a face past the count.
        ("bumpshiny_allsides", "PfBs(ALL_SIDES, 3, 5)"),
        ("bumpshiny_face0", "PfBs(0, 0, 31)"),
        ("bumpshiny_shiny_past", "PfBs(ALL_SIDES, 4, 3)"),
        ("bumpshiny_bump_mask", "PfBs(ALL_SIDES, 1, 63)"),
        ("bumpshiny_face_past", "PfBs(6, 1, 1)"),
        // The texgen rule: planar on ALL_SIDES, the default mode, face 4, and a
        // face past the count. The read is the mapping shifted back, so
        // planar answers 1 and default 0.
        ("texgen_allsides_planar", "PfTg(ALL_SIDES, 1)"),
        ("texgen_allsides_default", "PfTg(ALL_SIDES, 0)"),
        ("texgen_face4", "PfTg(4, 1)"),
        ("texgen_face_past", "PfTg(6, 1)"),
        // IW_PRIM_ALPHA: ALL_SIDES, whose get is the sum over the faces and whose
        // set writes every face and the default, then face 0, then the clamp.
        ("iwalpha_allsides", "PfIw(ALL_SIDES, 0.5)"),
        ("iwalpha_face0", "PfIw(0, 0.25)"),
        ("iwalpha_clamp", "PfIw(ALL_SIDES, 1.5)"),
        // The three material rules. Their writes are the pin's own no-op: with no
        // IMaterialsModule in the region PrimEditFaceMaterials returns at its
        // first line (7363-7365), so every read below answers SL's FaceMaterial
        // defaults — the normal and specular maps as NULL_KEY with repeats of one
        // and offsets and rotation of zero, the specular light as <1,1,1> with
        // exponent 51 and environment 0, and the alpha mode as blend with a
        // cutoff of zero. Each rule runs on ALL_SIDES and on one face, and the
        // wrong-type argument is recorded beside it.
        ("normal_allsides", "PfNm(ALL_SIDES, \"" + PPFTex + "\", <2.0,2.0,0.0>, <0.5,0.5,0.0>, 0.5)"),
        ("normal_face0", "PfNm(0, \"\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0)"),
        ("normal_badtype", "PfNmBad()"),
        ("specular_allsides", "PfSp(ALL_SIDES, \"" + PPFTex + "\", <2.0,2.0,0.0>, <0.5,0.5,0.0>, 0.5, <0.25,0.5,0.75>, 128, 64)"),
        ("specular_face0", "PfSp(0, \"\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 255, 0)"),
        ("alphamode_allsides", "PfAm(ALL_SIDES, 3, 255)"),
        ("alphamode_face0", "PfAm(0, 1, 128)"),
        ("alphamode_mode_past", "PfAm(ALL_SIDES, 4, 0)"),
        ("alphamode_cutoff_past", "PfAm(ALL_SIDES, 1, 256)"),
        // The render material: a key on ALL_SIDES, a different key on face 0, the
        // nil key clearing every face, and a face past the count.
        ("rendermaterial_allsides", "PfRm(ALL_SIDES, \"" + PPFMat + "\")"),
        ("rendermaterial_face0", "PfRm(0, \"" + PPFMatTwo + "\")"),
        ("rendermaterial_nil", "PfRm(ALL_SIDES, \"00000000-0000-0000-0000-000000000000\")"),
        ("rendermaterial_face_past", "PfRm(6, \"" + PPFMat + "\")"),
        // The four glTF rules: base colour on ALL_SIDES and on face 0, with the
        // clamp of the repeats and the offsets and the empty texture that clears
        // the override, then each of the other three on ALL_SIDES and on face 0,
        // then a face past the count and a negative one the guard refuses.
        ("gltfb_allsides", "PfGb(ALL_SIDES, \"" + PPFItemName + "\", <2.0,2.0,0.0>, <0.5,0.5,0.0>, 0.25, <0.25,0.5,0.75>, 0.75, 1, 0.5, 1)"),
        ("gltfb_face0", "PfGb(0, \"\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 0, 0.0, 0)"),
        ("gltfb_clamp", "PfGb(ALL_SIDES, \"" + PPFItemName + "\", <20000.0,20000.0,0.0>, <3.0,-3.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 1, 0.0, 1)"),
        ("gltfb_face_past", "PfGb(6, \"" + PPFItemName + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 0, 0.0, 0)"),
        ("gltfb_negative_face", "PfGb(-2, \"" + PPFItemName + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 0, 0.0, 0)"),
        ("gltf_normal_allsides", "PfGn(ALL_SIDES, \"" + PPFItemName + "\", <3.0,3.0,0.0>, <0.25,0.25,0.0>, 1.5)"),
        ("gltf_normal_face0", "PfGn(0, \"" + PPFMat + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0)"),
        ("gltf_metal_allsides", "PfGm(ALL_SIDES, \"" + PPFItemName + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, 0.25, 0.75)"),
        ("gltf_metal_face0", "PfGm(0, \"" + PPFMatTwo + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, 1.0, 0.0)"),
        ("gltf_emissive_allsides", "PfGe(ALL_SIDES, \"" + PPFItemName + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <0.5,0.25,0.75>)"),
        ("gltf_emissive_face0", "PfGe(0, \"" + PPFMat + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <0.0,0.0,0.0>)"),
        // The final state through the getter walk: the colour and the texture of
        // the pair, the two narrow rules over all six faces, and the render
        // material over all six.
        ("final_color", "PFG([18, 0]) + \" / \" + PFG([18, 4])"),
        ("final_texture", "PFG([17, 0]) + \" / \" + PFG([17, 4])"),
        ("final_glow", "PFG([25, ALL_SIDES])"),
        ("final_fullbright", "PFG([20, ALL_SIDES])"),
        ("final_bumpshiny", "PFG([19, ALL_SIDES])"),
        ("final_texgen", "PFG([22, ALL_SIDES])"),
        ("final_rendermaterial", "PFG([49, ALL_SIDES])"),
    };

    // ── The stops section's cases ────────────────────────────────────────────

    // What happens after a rule this row owns fails: whether the walk stopped
    // and what the rules after it see. Two cases shout and the run asserts
    // exactly two debug-channel lines; the other eight do not.
    private static readonly (string Name, string Expr)[] PPFStopCases =
    {
        // The colour rule with its alpha missing: `idx + 2 >= data.Length` ends
        // the walk (7877), so nothing after it runs and the colour stands.
        ("stop_color_missing_alpha", "StopColorMissing()"),
        // The colour rule whose face is not an integer: `idx += 2; break;` (7880)
        // leaves the walk at the element after the two it skipped, so the glow
        // rule after it applies and the colour stands.
        ("stop_color_face_not_int", "StopColorFaceNotInt()"),
        // The colour rule whose alpha Convert.ToDouble cannot parse: the rule is
        // skipped and the walk goes on to the glow rule (7882).
        ("stop_color_alpha_bad", "StopColorAlphaBad()"),
        // The texture rule with its rotation missing: `idx + 4 >= data.Length`
        // ends the walk (7891), so the repeats the rule would have written do not
        // land and the texture from the call before stands.
        ("stop_texture_missing_rot", "StopTextureMissing()"),
        // The glTF base-colour rule whose texture is neither an item nor a key:
        // the pin shouts its rule name and the texture, returns from PrimSetGltf
        // (19917-19921) and the walk goes on to the glow rule. Ferroan speaks no
        // such line (docs/found/Q503.md).
        ("stop_gltf_texture_not_found", "StopGltfNotFound()"),
        // The render material rule whose material is neither an item nor a key:
        // the pin shouts (19875), PrimSetRenderMaterial does not run, and the
        // walk goes on to the glow rule. Ferroan speaks no such line.
        ("stop_rendermaterial_not_found", "StopRenderMaterialNotFound()"),
        // The alpha mode rule with a mode past PRIM_ALPHA_MODE_EMISSIVE: the rule
        // breaks (8168) and the walk goes on.
        ("stop_alphamode_mode_past", "StopAlphaModePast()"),
        // The normal rule whose repeats are not a vector: `is not Vector3` breaks
        // the rule (8184) and the walk goes on.
        ("stop_normal_wrong_type", "StopNormalWrongType()"),
        // Every rule of the row on face 6, past the six-sided prim's count: each
        // writes nothing, each leaves the walk, and the reads are the defaults.
        ("stop_face_past_every_rule", "StopFacePast()"),
        // The glTF rules' own guard: a face below zero that is not ALL_SIDES
        // returns from PrimSetGltf (19911) with no shout and no write.
        ("stop_gltf_negative_face", "StopGltfNegativeFace()"),
    };

    // ── The key-privacy section's cases ──────────────────────────────────────

    // The get walk's texture read over the two masks. The same script runs on
    // both, so the two sections' answers differ only where the pin filters.
    private static readonly (string Name, string Expr)[] PPFKeyCases =
    {
        // A texture the prim's inventory holds, set by its name.
        ("set_face0_byname", "SetKeyFace0()"),
        ("read_face0_named", "PFG([17, 0])"),
        // A texture no inventory holds, set by its key: the write is not
        // permission-checked (TextureKeyOrName 7155-7167), so both masks store
        // it and only the read differs.
        ("set_face1_bykey", "SetKeyFace1()"),
        ("read_face1_keyed", "PFG([17, 1])"),
        // The two together, then a face past the count, which answers nothing.
        ("read_pair", "PFG([17, 0]) + \" / \" + PFG([17, 1])"),
        ("read_face_past", "PFG([17, 6])"),
        // The render material and the glTF reads, which share
        // ConditionalMaterialNameOrUUID: a key no inventory holds, then an item
        // the inventory holds, which is named on either mask.
        ("set_rendermaterial_key", "SetKeyRenderMaterial()"),
        ("read_rendermaterial", "PFG([49, 0])"),
        ("set_gltf_key", "SetKeyGltf()"),
        ("read_gltf_key", "PFG([48, 0])"),
        ("set_gltf_named", "SetKeyGltfNamed()"),
        ("read_gltf_named", "PFG([45, 0])"),
        ("set_gltf_rendermaterial_key", "SetKeyGltfRender()"),
        ("read_gltf_rendermaterial", "PFG([49, 4])"),
    };

    // ── The linkset section's cases ──────────────────────────────────────────

    // The face rules through the link selectors, and the two reads Halcyon names
    // from the script's own prim rather than from the prim the read walks. Each
    // case is one helper, as the other four sections' are: the write is its own
    // statement inside the helper and the helper returns only the reads, so no
    // `llSay` argument composes a write with a read. That shape is what Q501's
    // link cases use and what the pin's own immediacy makes observable either
    // way; composing the two in one expression instead records the state as it
    // was before the write, which is the engine's evaluation of the operands and
    // not the row's subject (docs/found/Q503.md).
    private static readonly (string Name, string Expr)[] PPFLinkCases =
    {
        // A child's face written by an item name only the root holds: the name
        // resolves against the script's prim (TextureKeyOrName reads m_host), so
        // the child stores the root's asset id and the read from the child names
        // it back out of the root's inventory.
        ("child_texture_by_host_name", "PfLinkChildTexByName()"),
        // A child's face written by a key no inventory holds, read from the
        // child: ConditionalTextureNameOrUUID names from m_host and tests the
        // *target's* owner mask, so the root's inventory cannot name it and the
        // full-perm child answers its key.
        ("child_texture_outside_key", "PfLinkChildTexByKey()"),
        // ALL_SIDES over the child, read on the child's faces 0 and 4.
        ("child_allsides_colour", "PfLinkChildAllSidesColour()"),
        // LINK_SET writes several prims: the root and the child both move.
        ("link_set_colour", "PfLinkSetColour()"),
        // LINK_ALL_CHILDREN writes the child and leaves the root.
        ("link_children_colour", "PfLinkChildrenColour()"),
        // LINK_THIS is the script's own prim, the root.
        ("link_this_colour", "PfLinkThisColour()"),
        // The link target mid-list: the black applies to the selection, then the
        // target re-points the rule after it at the child, so the child ends at
        // the given colour and the root stays black.
        ("link_target_mid", "PfLinkTargetMid()"),
        // A link past the count writes nothing.
        ("link_past", "PfLinkPast()"),
        // The two override rules through the link: the child's glTF base colour
        // and its render material over ALL_SIDES, read on the child and on the
        // root, which the render material leaves at NULL_KEY.
        ("child_gltf_base", "PfLinkChildGltfBase()"),
        ("child_rendermaterial_allsides", "PfLinkChildRenderMaterial()"),
    };

    // ── The script helpers ───────────────────────────────────────────────────

    // `PFG` and `PfPair` are the reads; `Pf`-prefixed writers write and then read
    // the pair back, so the read-back is the write's proof. `PfPair` reads faces
    // 0 and 4 rather than the whole ALL_SIDES selection: face 0 is the first
    // face and face 4 the top, so a pair tells an ALL_SIDES write from a
    // single-face one and stays inside what one say line carries. Every
    // parameter is spelled with the grammar's own type names — `integer`, not
    // `int` — and the rule codes are the literals named in the block comment.
    private static string PPFHelpers =>
        "string PFG(list r)\n{\n    return R(llGetPrimitiveParams(r));\n}\n\n"
        + "string PfPair(integer code)\n{\n    return PFG([code, 0]) + \" / \" + PFG([code, 4]);\n}\n\n"
        + "string PfLK(integer link, list r)\n{\n    return R(llGetLinkPrimitiveParams(link, r));\n}\n\n"
        // 18, PRIM_COLOR: the face, the colour and the alpha, clamped to 0..1,
        // then SendFullUpdateToAllClients (7884) whether or not anything moved.
        + "string PfC(integer face, vector c, float a)\n{\n    llSetPrimitiveParams([18, face, c, a]);\n    return PfPair(18);\n}\n\n"
        // 17, PRIM_TEXTURE: the texture by name or key, the repeats, the offsets
        // and the rotation. Neither found leaves the texture as it is and the
        // rest still applies (7902-7911).
        + "string PfT(string tex, integer face, vector rep, vector off, float rot)\n{\n    llSetPrimitiveParams([17, face, tex, rep, off, rot]);\n    return PfPair(17);\n}\n\n"
        // 25, PRIM_GLOW: 0.0 to 1.0, the prim's own faces and with ALL_SIDES the
        // default face too (7921-7934).
        + "string PfGlow(integer face, float g)\n{\n    llSetPrimitiveParams([25, face, g]);\n    return PfPair(25);\n}\n\n"
        // 20, PRIM_FULLBRIGHT: any nonzero integer is bright (7941-7944).
        + "string PfFb(integer face, integer bright)\n{\n    llSetPrimitiveParams([20, face, bright]);\n    return PfPair(20);\n}\n\n"
        // 19, PRIM_BUMP_SHINY: shiny 0..3 in the material byte's top two bits,
        // anything else none, and the bump kept to five bits (7955-7965).
        + "string PfBs(integer face, integer shiny, integer bump)\n{\n    llSetPrimitiveParams([19, face, shiny, bump]);\n    return PfPair(19);\n}\n\n"
        // 22, PRIM_TEXGEN: PRIM_TEXGEN_PLANAR 1 maps the faces planar, any other
        // mode default (8231-8245).
        + "string PfTg(integer face, integer mode)\n{\n    llSetPrimitiveParams([22, face, mode]);\n    return PfPair(22);\n}\n\n"
        // 11001, IW_PRIM_ALPHA: SetAlpha's own face and ALL_SIDES, clamped to
        // 0..1, every face and the default for ALL_SIDES (7266-7299). Its get is
        // one face's alpha and the sum over the faces for ALL_SIDES (7306-7321),
        // so the read-back is face 0 alone.
        + "string PfIw(integer face, float a)\n{\n    llSetPrimitiveParams([11001, face, a]);\n    return PFG([11001, 0]);\n}\n\n"
        // 37, PRIM_NORMAL and 36, PRIM_SPECULAR: the face, the map by name or
        // key, the repeats, the offsets, the rotation, and for the specular the
        // light colour, the glossiness and the environment. Both are the pin's
        // no-op with no IMaterialsModule in the region (7363-7365).
        + "string PfNm(integer face, string tex, vector rep, vector off, float rot)\n{\n    llSetPrimitiveParams([37, face, tex, rep, off, rot]);\n    return PfPair(37);\n}\n\n"
        + "string PfSp(integer face, string tex, vector rep, vector off, float rot, vector col, integer gloss, integer env)\n{\n    llSetPrimitiveParams([36, face, tex, rep, off, rot, col, gloss, env]);\n    return PfPair(36);\n}\n\n"
        // 38, PRIM_ALPHA_MODE: the mode 0..3 and the cutoff 0..255, both stored
        // whatever the mode, and anything outside the ranges breaks the rule
        // (8162-8176).
        + "string PfAm(integer face, integer mode, integer cutoff)\n{\n    llSetPrimitiveParams([38, face, mode, cutoff]);\n    return PfPair(38);\n}\n\n"
        // 49, PRIM_RENDER_MATERIAL: the face and the material by name or key; a
        // material the prim's inventory does not hold as an AssetType.Material
        // item and that is not a key shouts and sets nothing (19866-19878).
        + "string PfRm(integer face, string mat)\n{\n    llSetPrimitiveParams([49, face, mat]);\n    return PfPair(49);\n}\n\n"
        // 48, PRIM_GLTF_BASE_COLOR: the face, the texture, the repeats, the
        // offsets, the rotation in radians, the colour, the alpha, the alpha mode,
        // the alpha mask cutoff and the double-sided flag (19910-19968).
        + "string PfGb(integer face, string tex, vector rep, vector off, float rot, vector col, float alpha, integer mode, float cutoff, integer dbl)\n{\n    llSetPrimitiveParams([48, face, tex, rep, off, rot, col, alpha, mode, cutoff, dbl]);\n    return PfPair(48);\n}\n\n"
        // 45, PRIM_GLTF_NORMAL: the face, the texture, the repeats, the offsets
        // and the rotation, with no rule of its own beyond those.
        + "string PfGn(integer face, string tex, vector rep, vector off, float rot)\n{\n    llSetPrimitiveParams([45, face, tex, rep, off, rot]);\n    return PfPair(45);\n}\n\n"
        // 47, PRIM_GLTF_METALLIC_ROUGHNESS: the same five then the metallic and
        // roughness factors.
        + "string PfGm(integer face, string tex, vector rep, vector off, float rot, float metal, float rough)\n{\n    llSetPrimitiveParams([47, face, tex, rep, off, rot, metal, rough]);\n    return PfPair(47);\n}\n\n"
        // 46, PRIM_GLTF_EMISSIVE: the same five then the emissive tint.
        + "string PfGe(integer face, string tex, vector rep, vector off, float rot, vector tint)\n{\n    llSetPrimitiveParams([46, face, tex, rep, off, rot, tint]);\n    return PfPair(46);\n}\n\n"
        // The colour rule's three conversion edges: the alpha string
        // Convert.ToDouble parses, the one it cannot (the rule skipped, the walk
        // on) and the colour that is not a vector (the rule skipped, the walk
        // past the two elements it skipped).
        + "string PfCAlphaStr()\n{\n    llSetPrimitiveParams([18, 0, <1.0,0.0,0.0>, \"0.5\"]);\n    return PfPair(18);\n}\n\n"
        + "string PfCAlphaBad()\n{\n    llSetPrimitiveParams([18, 0, <1.0,0.0,0.0>, \"abc\"]);\n    return PfPair(18);\n}\n\n"
        + "string PfCColorBad()\n{\n    llSetPrimitiveParams([18, 0, 5, 0.5]);\n    return PfPair(18);\n}\n\n"
        // The normal rule whose repeats are not a vector: PrimMaterialMap takes
        // the map, then `is not Vector3` breaks the rule (8184).
        + "string PfNmBad()\n{\n    llSetPrimitiveParams([37, 0, \"" + PPFItemName + "\", 5, <0.0,0.0,0.0>, 0.0]);\n    return PfPair(37);\n}\n\n"
        // The stops section's helpers. Each runs its rule and then reads the rule
        // after it, so the recording shows whether the walk stopped.
        + "string StopColorMissing()\n{\n    llSetPrimitiveParams([18, 0, <1.0,0.0,0.0>]);\n    return PfPair(18);\n}\n\n"
        + "string StopColorFaceNotInt()\n{\n    llSetPrimitiveParams([18, <1.0,0.0,0.0>, <1.0,0.0,0.0>, 0.5, 25, 0, 0.5]);\n    return PfPair(18) + \" / \" + PFG([25, 0]);\n}\n\n"
        + "string StopColorAlphaBad()\n{\n    llSetPrimitiveParams([18, 0, <1.0,0.0,0.0>, \"abc\", 25, 0, 0.5]);\n    return PfPair(18) + \" / \" + PFG([25, 0]);\n}\n\n"
        + "string StopTextureMissing()\n{\n    llSetPrimitiveParams([17, 0, \"" + PPFItemName + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);\n    llSetPrimitiveParams([17, 0, \"" + PPFItemName + "\", <2.0,2.0,0.0>, <0.0,0.0,0.0>]);\n    return PfPair(17);\n}\n\n"
        + "string StopGltfNotFound()\n{\n    llSetPrimitiveParams([48, 0, \"nothere\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 0, 0.0, 0, 25, 0, 0.5]);\n    return PfPair(48) + \" / \" + PFG([25, 0]);\n}\n\n"
        + "string StopRenderMaterialNotFound()\n{\n    llSetPrimitiveParams([49, 0, \"nothere\", 25, 0, 0.5]);\n    return PfPair(49) + \" / \" + PFG([25, 0]);\n}\n\n"
        + "string StopAlphaModePast()\n{\n    llSetPrimitiveParams([38, 0, 4, 0, 25, 0, 0.5]);\n    return PfPair(38) + \" / \" + PFG([25, 0]);\n}\n\n"
        + "string StopNormalWrongType()\n{\n    llSetPrimitiveParams([37, 0, \"" + PPFItemName + "\", 5, <0.0,0.0,0.0>, 0.0, 25, 0, 0.5]);\n    return PfPair(37) + \" / \" + PFG([25, 0]);\n}\n\n"
        // Every rule of the row on face 6, past the six-sided prim's count. Each
        // writes nothing and each leaves the walk, so the eight reads are the
        // defaults the entry was seeded with.
        + "string StopFacePast()\n{\n"
        + "    llSetPrimitiveParams([18, 6, <1.0,0.0,0.0>, 1.0]);\n"
        + "    llSetPrimitiveParams([17, 6, \"" + PPFItemName + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);\n"
        + "    llSetPrimitiveParams([25, 6, 1.0]);\n"
        + "    llSetPrimitiveParams([20, 6, 1]);\n"
        + "    llSetPrimitiveParams([19, 6, 3, 31]);\n"
        + "    llSetPrimitiveParams([22, 6, 1]);\n"
        + "    llSetPrimitiveParams([11001, 6, 0.5]);\n"
        + "    llSetPrimitiveParams([37, 6, \"" + PPFItemName + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);\n"
        + "    llSetPrimitiveParams([36, 6, \"" + PPFItemName + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1, 0]);\n"
        + "    llSetPrimitiveParams([38, 6, 1, 0]);\n"
        + "    llSetPrimitiveParams([49, 6, \"" + PPFMat + "\"]);\n"
        + "    llSetPrimitiveParams([48, 6, \"" + PPFItemName + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 0, 0.0, 0]);\n"
        + "    return PfPair(18) + \" / \" + PFG([25, 0]) + \" / \" + PFG([11001, 0]) + \" / \" + PfPair(49);\n}\n\n"
        + "string StopGltfNegativeFace()\n{\n    llSetPrimitiveParams([48, -2, \"" + PPFItemName + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 0, 0.0, 0]);\n    return PfPair(48);\n}\n\n"
        // The key-privacy section's helpers: the writes, then the reads the cases
        // take through PFG.
        + "string SetKeyFace0()\n{\n    llSetPrimitiveParams([17, 0, \"" + PPFItemName + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);\n    return \"ok\";\n}\n\n"
        + "string SetKeyFace1()\n{\n    llSetPrimitiveParams([17, 1, \"" + PPFOutside + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);\n    return \"ok\";\n}\n\n"
        + "string SetKeyRenderMaterial()\n{\n    llSetPrimitiveParams([49, 0, \"" + PPFMat + "\"]);\n    return \"ok\";\n}\n\n"
        + "string SetKeyGltf()\n{\n    llSetPrimitiveParams([48, 0, \"" + PPFOutside + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <1.0,1.0,1.0>, 1.0, 0, 0.0, 0]);\n    return \"ok\";\n}\n\n"
        + "string SetKeyGltfNamed()\n{\n    llSetPrimitiveParams([45, 0, \"" + PPFItemName + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);\n    return \"ok\";\n}\n\n"
        + "string SetKeyGltfRender()\n{\n    llSetPrimitiveParams([49, 4, \"" + PPFMatTwo + "\"]);\n    return \"ok\";\n}\n\n"
        // The linkset section's helpers. Each writes through the link selector as
        // its own statement and then returns the reads, so the say line carries
        // only the state the write left. `PfLK` is the read and takes the link
        // number the selector is written for: 2 the child, 1 the root, -1
        // LINK_SET, -3 LINK_ALL_CHILDREN, -4 LINK_THIS, 99 a link past the count.
        + "string PfLinkChildTexByName()\n{\n    llSetLinkPrimitiveParams(2, [17, 0, \"" + PPFItemName + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);\n    return PfLK(2, [17, 0]);\n}\n\n"
        + "string PfLinkChildTexByKey()\n{\n    llSetLinkPrimitiveParams(2, [17, 4, \"" + PPFOutside + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0]);\n    return PfLK(2, [17, 4]);\n}\n\n"
        + "string PfLinkChildAllSidesColour()\n{\n    llSetLinkPrimitiveParams(2, [18, ALL_SIDES, <1.0,0.0,0.0>, 1.0]);\n    return PfLK(2, [18, 0]) + \" \" + PfLK(2, [18, 4]);\n}\n\n"
        + "string PfLinkSetColour()\n{\n    llSetLinkPrimitiveParams(-1, [18, 0, <0.0,1.0,0.0>, 1.0]);\n    return \"root \" + PfLK(1, [18, 0]) + \" child \" + PfLK(2, [18, 0]);\n}\n\n"
        + "string PfLinkChildrenColour()\n{\n    llSetLinkPrimitiveParams(-3, [18, 0, <0.0,0.0,1.0>, 1.0]);\n    return \"root \" + PfLK(1, [18, 0]) + \" child \" + PfLK(2, [18, 0]);\n}\n\n"
        + "string PfLinkThisColour()\n{\n    llSetLinkPrimitiveParams(-4, [18, 0, <1.0,1.0,0.0>, 1.0]);\n    return PfLK(-4, [18, 0]);\n}\n\n"
        + "string PfLinkTargetMid()\n{\n    llSetLinkPrimitiveParams(-1, [18, 0, <0.0,0.0,0.0>, 1.0, 34, 2, 18, 0, <1.0,0.5,0.25>, 1.0]);\n    return \"root \" + PfLK(1, [18, 0]) + \" child \" + PfLK(2, [18, 0]);\n}\n\n"
        + "string PfLinkPast()\n{\n    llSetLinkPrimitiveParams(99, [18, 0, <1.0,1.0,1.0>, 1.0]);\n    return \"root \" + PfLK(1, [18, 0]) + \" child \" + PfLK(2, [18, 0]);\n}\n\n"
        + "string PfLinkChildGltfBase()\n{\n    llSetLinkPrimitiveParams(2, [48, 0, \"" + PPFMat + "\", <1.0,1.0,0.0>, <0.0,0.0,0.0>, 0.0, <0.25,0.5,0.75>, 1.0, 1, 0.0, 0]);\n    return PfLK(2, [48, 0]);\n}\n\n"
        + "string PfLinkChildRenderMaterial()\n{\n    llSetLinkPrimitiveParams(2, [49, ALL_SIDES, \"" + PPFMatTwo + "\"]);\n    return \"child \" + PfLK(2, [49, 0]) + \" root \" + PfLK(1, [49, 0]);\n}\n\n";

    // The script: the exact-text functions, the list renderer, the helpers, then
    // one llSay line per case in list order, as the colour, position and texture
    // cases are built.
    private static string PPFBuild((string Name, string Expr)[] cases)
    {
        var sb = new StringBuilder(ExactText);
        sb.Append(RenderList);
        sb.Append(PPFHelpers);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in cases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The five sections. The first three are one-prim harnesses and the last two
    /// the privacy pair runs the one key script on the two owner masks; the
    /// linkset section runs its own script on a root and a child.
    /// </summary>
    private static string RunPrimParamsFaces(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunPPFSolo(sb, "box-faces", yengine, PPFBuild(PPFFaceCases), PPFFaceCases.Length, PPFFullPerm, true, 0);
        RunPPFSolo(sb, "box-stops", yengine, PPFBuild(PPFStopCases), PPFStopCases.Length, PPFFullPerm, true, 2);
        RunPPFKey(sb, "key-fullperm", yengine, PPFFullPerm);
        RunPPFKey(sb, "key-noperm", yengine, PPFNoCopyPerm);
        RunPPFLinkset(sb, "linkset", yengine);
        return sb.ToString();
    }

    /// <summary>
    /// One solo section: a box prim with the given owner mask, a texture entry
    /// seeded with six faces, the `tex` item when the section names one, and the
    /// script rezzed into it. The state lines carry the section's facts, the
    /// said lines in the order they fired, and the texture entry the script
    /// cannot read after the run.
    /// </summary>
    private static void RunPPFSolo(
        StringBuilder sb, string section, bool yengine, string script, int caseCount,
        uint ownerMask, bool item, int debugShouts)
    {
        using var h = PPFHarness(yengine);
        var part = NewPPFPart(PPFRoot, section);
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        part.OwnerMask = ownerMask;
        SeedPPFEntry(part);
        if (item)
        {
            AddPPFTextureItem(part);
        }
        var said = RunPPFScript(h, part, section, script, caseCount, debugShouts);
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "sides " + part.GetNumberOfSides());
        Line(sb, "prim root " + PPFRoot + " owner " + Owner + " mask " + ownerMask.ToString("x8", CultureInfo.InvariantCulture));
        WritePPFSaid(sb, said);
        WritePPFEntry(sb, "faces", part);
    }

    /// <summary>
    /// One privacy section: the one key script on a box prim with the given owner
    /// mask. The two sections share the script, so the `script` line is the same
    /// and the mask line is the only difference between them.
    /// </summary>
    private static void RunPPFKey(StringBuilder sb, string section, bool yengine, uint ownerMask)
    {
        string script = PPFBuild(PPFKeyCases);
        using var h = PPFHarness(yengine);
        var part = NewPPFPart(PPFRoot, section);
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        part.OwnerMask = ownerMask;
        SeedPPFEntry(part);
        AddPPFTextureItem(part);
        var said = RunPPFScript(h, part, section, script, PPFKeyCases.Length, 0);
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "sides " + part.GetNumberOfSides());
        Line(sb, "prim root " + PPFRoot + " owner " + Owner + " mask " + ownerMask.ToString("x8", CultureInfo.InvariantCulture));
        WritePPFSaid(sb, said);
        WritePPFEntry(sb, "faces", part);
    }

    /// <summary>
    /// The linkset section: a root and a child as pinned parts, the script in the
    /// group's root, the `tex` item in the root, both parts' facts on the state
    /// lines and both texture entries after the run.
    /// </summary>
    private static void RunPPFLinkset(StringBuilder sb, string section, bool yengine)
    {
        string script = PPFBuild(PPFLinkCases);
        using var h = PPFHarness(yengine);
        var root = NewPPFPart(PPFRoot, section);
        var rootGroup = new SceneObjectGroup(root);
        h.Scene.AddNewSceneObject(rootGroup, false);
        rootGroup.AbsolutePosition = PrimAt;
        var child = NewPPFPart(PPFChild, section);
        var childGroup = new SceneObjectGroup(child);
        h.Scene.AddNewSceneObject(childGroup, false);
        // OnRezScript resolves the script's host through the scene's own lookup
        // (PhloxEngine.cs), so a child the scene no longer resolves after the
        // link would rez into a null host; the run fails here instead of
        // recording it.
        rootGroup.LinkToGroup(childGroup);
        Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
            "the scene does not resolve the child part after linking");
        root.OwnerMask = PPFFullPerm;
        child.OwnerMask = PPFFullPerm;
        SeedPPFEntry(root);
        SeedPPFEntry(child);
        AddPPFTextureItem(root);
        var said = RunPPFScript(h, root, section, script, PPFLinkCases.Length, 0);
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "sides " + root.GetNumberOfSides());
        Line(sb, "prim root " + PPFRoot + " owner " + Owner + " mask " + root.OwnerMask.ToString("x8", CultureInfo.InvariantCulture));
        Line(sb, "prim child " + PPFChild + " owner " + Owner + " mask " + child.OwnerMask.ToString("x8", CultureInfo.InvariantCulture));
        WritePPFSaid(sb, said);
        WritePPFEntry(sb, "root", root);
        WritePPFEntry(sb, "child", child);
    }

    /// <summary>
    /// A box prim at the region centre for one of these sections: the same shape
    /// and placement the texture and prim-params runs use, so `sides` is six and
    /// the seeded faces are the six the pin's own loops walk.
    /// </summary>
    private static SceneObjectPart NewPPFPart(UUID uuid, string section)
    {
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = uuid,
        };
        Require(part.GetNumberOfSides() == 6,
            $"the {section} prim is not a six-sided box");
        return part;
    }

    /// <summary>
    /// The texture entry seeded with one face per side, every value at its
    /// default. The pin's texgen, material and IW_PRIM_ALPHA reads dereference
    /// `GetFace(f)` with no null check, so an entry whose faces were never
    /// created would throw inside the walk rather than answer; seeding creates
    /// them and records the defaults the initial reads then read back.
    /// </summary>
    private static void SeedPPFEntry(SceneObjectPart part)
    {
        var entry = new Primitive.TextureEntry(UUID.Zero);
        for (uint i = 0; i < (uint)part.GetNumberOfSides(); i++)
        {
            entry.CreateFace(i);
        }
        part.Shape.Textures = entry;
    }

    /// <summary>
    /// The texture item the item-bearing sections' prims carry: named `ppftex`
    /// at the pinned asset id, a Texture asset, so TextureKeyOrName and
    /// GltfTexture resolve the name and ConditionalTextureNameOrUUID names it
    /// back whatever the permissions (an inventory item is named, not keyed).
    /// </summary>
    private static void AddPPFTextureItem(SceneObjectPart part)
    {
        var item = new TaskInventoryItem
        {
            Name = PPFItemName,
            AssetID = PPFTex,
            ItemID = PPFItem,
            Type = (int)global::OpenMetaverse.AssetType.Texture,
            InvType = (int)global::OpenMetaverse.InventoryType.Texture,
            BasePermissions = PPFFullPerm | (uint)OpenSim.Framework.PermissionMask.Move,
            CurrentPermissions = PPFFullPerm,
            NextPermissions = PPFFullPerm,
            EveryonePermissions = 0,
            OwnerID = part.OwnerID,
            CreatorID = part.OwnerID,
        };
        part.Inventory.AddInventoryItem(item, true);
    }

    /// <summary>
    /// One section's run: rez the script into <paramref name="part"/>, pump until
    /// it said every case and waits, and return the lines. The run fails loudly
    /// unless the script settled on every case, said on no channel but 0 and the
    /// debug channel, and shouted exactly the number the section expects.
    /// </summary>
    private static List<(int Channel, string Message)> RunPPFScript(
        SchedulerHarness h, SceneObjectPart part, string section, string script, int caseCount, int debugShouts)
    {
        // The compiler's own verdict first: a script that does not compile never
        // reaches an interpreter, and the loader drops the load to the engine's
        // log, which the run cannot see, so the run says it here.
        var compiler = PhloxCompiler.Compile(script);
        Require(!compiler.HasErrors(), $"the {section} script does not compile: {compiler.Report}");
        // The rez resolves the script's host through the scene's own lookup, so
        // the part must be live before the script goes in.
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the part before the rez");
        UUID item = h.RezScriptInto(part, script);
        Require(part.Inventory.GetInventoryItem(item) != null,
            "the script item is not in the part's inventory after the rez");
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => h.SaidOn.Count(s => s.Channel == 0) >= caseCount && h.RunStateOf(item) == "Waiting",
                Cap))
            throw new InvalidOperationException("the prim-params-faces script did not say every case: "
                + h.Diagnose(item) + h.StatusOf(item) + DiagnoseLoader(h.Loader, item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the prim-params-faces script is " + h.RunStateOf(item));
        foreach (var (channel, _) in h.SaidOn)
            if (channel != 0 && channel != DebugChannel)
                throw new InvalidOperationException("the prim-params-faces script said on channel " + channel);
        int said = h.SaidOn.Count(s => s.Channel == 0);
        if (said != caseCount)
            throw new InvalidOperationException($"the prim-params-faces run said {said} channel-0 lines, not {caseCount}");
        int debug = h.SaidOn.Count(s => s.Channel == DebugChannel);
        if (debug != debugShouts)
            throw new InvalidOperationException($"the prim-params-faces run shouted {debug} times, not {debugShouts}");
        return h.SaidOn.ToList();
    }

    /// <summary>One section's said lines in the order they fired, each with its
    /// channel: the debug-channel shouts sit beside the case says they belong
    /// to, which is the order the pin spoke them in.</summary>
    private static void WritePPFSaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }

    /// <summary>
    /// One part's texture entry after its run, as the recording's state lines:
    /// every face in turn and then the default face, each with the id, the RGBA,
    /// the repeats, the offsets, the rotation, the glow, the fullbright bit, the
    /// shiny and bump values, the texgen mapping and the MaterialID — the fields
    /// the script's own reads either filter or never reach. A face the entry
    /// holds no face for reads `null`, which is what the pin's own per-face read
    /// answers a null face for.
    /// </summary>
    private static void WritePPFEntry(StringBuilder sb, string prefix, SceneObjectPart part)
    {
        var tex = part.Shape.Textures;
        Require(tex is not null, "the part carries no TextureEntry");
        int sides = part.GetNumberOfSides();
        for (int f = 0; f < sides; f++)
        {
            var face = tex!.GetFace((uint)f);
            Line(sb, face is null
                ? $"{prefix}-face {f} null"
                : $"{prefix}-face {f} " + PPFEntryFields(face));
        }
        var def = tex!.DefaultTexture;
        Line(sb, def is null ? $"{prefix}-default null" : $"{prefix}-default " + PPFEntryFields(def));
    }

    /// <summary>One face's stored fields, in the order the state lines carry
    /// them. The floats are the shared round-trip renderer, so a value the stored
    /// bytes cannot carry shows as the value it was cut to.</summary>
    private static string PPFEntryFields(Primitive.TextureEntryFace face)
        => "tex " + face.TextureID
           + " rgba " + F(face.RGBA.R) + " " + F(face.RGBA.G) + " " + F(face.RGBA.B) + " " + F(face.RGBA.A)
           + " rep " + F(face.RepeatU) + " " + F(face.RepeatV)
           + " off " + F(face.OffsetU) + " " + F(face.OffsetV)
           + " rot " + F(face.Rotation)
           + " glow " + F(face.Glow)
           + " fullbright " + (face.Fullbright ? "1" : "0")
           + " shiny " + ((int)face.Shiny >> 6).ToString(CultureInfo.InvariantCulture)
           + " bump " + ((int)face.Bump).ToString(CultureInfo.InvariantCulture)
           + " texgen " + ((int)face.TexMapType >> 1).ToString(CultureInfo.InvariantCulture)
           + " material " + face.MaterialID;

    /// <summary>
    /// A harness for these sections: the chat throttle's config the said runs use
    /// and the ChatModule that records every llSay, as the texture and prim-params
    /// sections run on. The scene loads no materials module, so the three material
    /// rules' writes are the pin's own no-op and their reads SL's defaults.
    /// </summary>
    private static SchedulerHarness PPFHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }
}