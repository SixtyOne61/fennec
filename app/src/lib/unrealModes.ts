// Highlighting of Unreal's shaders (`.usf`, `.ush`) and config files (`.ini`).
// Loaded with the viewer.
import type { StreamParser } from "@codemirror/language";
import { clike } from "@codemirror/legacy-modes/mode/clike";

function words(text: string): Record<string, boolean> {
  return Object.fromEntries(text.trim().split(/\s+/).map((w) => [w, true]));
}

/** `float`, `float3`, `float4x4`... */
function shapes(...scalars: string[]): string {
  const n = [1, 2, 3, 4];
  return scalars.flatMap((s) => [s, ...n.map((a) => s + a), ...n.flatMap((a) => n.map((b) => `${s}${a}x${b}`))]).join(" ");
}

/** HLSL, as Unreal's shaders use it. */
export const hlsl: StreamParser<unknown> = clike({
  name: "hlsl",
  keywords: words(
    `break case cbuffer centroid class const continue default discard do else extern for groupshared if in inline inout
     interface linear namespace nointerpolation noperspective out packoffset precise register return row_major sample
     static struct switch tbuffer template typedef typename uniform volatile while`,
  ),
  types: words(
    `void string vector matrix dword
     ${shapes("bool", "int", "uint", "float", "half", "double", "min16float", "min16uint", "min16int", "int64_t", "uint64_t", "float16_t", "uint16_t")}
     LWCScalar FLWCVector2 FLWCVector3 FLWCVector4 FDFScalar FDFVector3 MaterialFloat MaterialFloat2 MaterialFloat3 MaterialFloat4
     Buffer ByteAddressBuffer StructuredBuffer AppendStructuredBuffer ConsumeStructuredBuffer ConstantBuffer
     RWBuffer RWByteAddressBuffer RWStructuredBuffer RasterizerOrderedTexture2D RaytracingAccelerationStructure
     Texture1D Texture1DArray Texture2D Texture2DArray Texture2DMS Texture3D TextureCube TextureCubeArray
     RWTexture1D RWTexture2D RWTexture2DArray RWTexture3D SamplerState SamplerComparisonState RayDesc
     TriangleStream LineStream PointStream InputPatch OutputPatch`,
  ),
  blockKeywords: words("case cbuffer do else for if struct switch tbuffer while"),
  atoms: words("true false NULL"),
  hooks: {
    "#": (stream: { skipToEnd(): void; match(p: RegExp): unknown; eol(): boolean; next(): unknown }) => {
      // The directive, up to a comment on its line.
      while (!stream.eol() && !stream.match(/^(?=\/[/*])/)) stream.next();
      return "meta";
    },
  },
});

interface IniState {
  /** After the `=`. */
  value: boolean;
}

/**
 * Unreal's `.ini`: `;` comments, `[/Script/Module.Class]` sections, keys with
 * an array operator (`+Key=`, `-Key=`, `.Key=`, `!Key=ClearArray`).
 */
export const unrealIni: StreamParser<IniState> = {
  name: "unreal-ini",
  startState: () => ({ value: false }),
  token(stream, state) {
    if (stream.sol()) {
      state.value = false;
      stream.eatSpace();
      if (stream.match(/^;.*/)) return "comment";
      if (stream.match(/^\[[^\]]*\]?/)) return "typeName";
      if (stream.match(/^[+\-.!@*](?=[^=]*=)/)) return "keyword";
    }
    if (!state.value) {
      if (stream.eat("=")) {
        state.value = true;
        return null;
      }
      if (stream.match(/^[^=]+/)) return "propertyName";
    }
    if (stream.match(/^"(?:[^"\\]|\\.)*"?/)) return "string";
    if (stream.match(/^[+-]?\d+(?:\.\d+)?f?(?![\w.])/)) return "number";
    if (stream.match(/^(?:true|false|none)(?!\w)/i)) return "atom";
    if (stream.match(/^\w+/)) return null;
    stream.next();
    return null;
  },
};
