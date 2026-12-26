// fastmeter-shader-v2
cbuffer Params : register(b0) {
    float2 uResolution;
    float2 uMouse;
    float uTime;
    float uCpu;
    float uPlaying;
    float uAspect;
};

float4 main(float4 pos : SV_POSITION, float2 uv : TEXCOORD0) : SV_TARGET {
    float2 p = (uv - 0.5) * float2(uAspect, 1.0);
    float2 m = (uMouse - 0.5) * float2(uAspect, 1.0);
    float t = uTime * 0.14;

    // Deep periwinkle-indigo base
    float3 baseA = float3(0.24, 0.27, 0.62);
    float3 baseB = float3(0.16, 0.22, 0.52);
    float3 col = lerp(baseA, baseB, uv.x);

    // Sweeping pastel silk waves (violet -> luminous sky cyan -> warm rose/peach)
    float w1 = sin(p.x * 2.1 + t * 0.65) * 0.24 + cos(p.x * 1.1 - t * 0.35) * 0.12;
    float d1 = p.y - w1;
    float ribbonViolet = exp(-pow((d1 + 0.26) * 2.5, 2.0));
    float ribbonCyan = exp(-pow((d1 + 0.04 - p.x * 0.18) * 2.6, 2.0));
    float ribbonPeach = exp(-pow((d1 - 0.24 + p.x * 0.16) * 2.2, 2.0));
    float ribbonPink = exp(-pow((p.y + 0.18 - sin(p.x * 1.7 - t * 0.4) * 0.20) * 2.3, 2.0));

    col = lerp(col, float3(0.62, 0.46, 0.92), ribbonViolet * 0.72);
    col = lerp(col, float3(0.36, 0.76, 0.98), ribbonCyan * 0.85);
    col = lerp(col, float3(0.95, 0.52, 0.72), ribbonPink * 0.68);
    col = lerp(col, float3(0.98, 0.72, 0.54), ribbonPeach * 0.82);

    // Silky specular highlight along the main S-curve crest
    float crest = exp(-abs(d1 - 0.02) * 9.0);
    col += float3(0.24, 0.22, 0.28) * crest * (0.55 + 0.15 * uPlaying);

    // Subtle cursor bloom
    float cursorGlow = exp(-length(p - m) * 2.6);
    col += float3(0.14, 0.18, 0.26) * cursorGlow * 0.22;

    // Gentle edge vignette so frosted white glass borders pop crisply
    float vig = 1.0 - dot(p * 0.42, p * 0.42);
    return float4(saturate(col * saturate(vig + 0.55)), 1.0);
}
