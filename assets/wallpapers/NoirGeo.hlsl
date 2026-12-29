// fastmeter-shader-v2
cbuffer Params : register(b0) {
    float2 uResolution;
    float2 uMouse;
    float uTime;
    float uCpu;
    float uPlaying;
    float uAspect;
};

float hash(float2 p) {
    float3 p3 = frac(float3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return frac((p3.x + p3.y) * p3.z);
}

float4 main(float4 pos : SV_POSITION, float2 uv : TEXCOORD0) : SV_TARGET {
    float2 p = (uv - 0.5) * float2(uAspect, 1.0);
    float t = uTime * 0.05;

    // Deep obsidian architectural monochrome backdrop
    float3 col = float3(0.035, 0.038, 0.044);

    // Layered brutalist diagonal concrete planes with crisp light/shadow facets
    float diag1 = p.x * 0.78 + p.y * 0.62;
    float diag2 = -p.x * 0.62 + p.y * 0.78;

    float step1 = smoothstep(0.0, 0.015, sin(diag1 * 5.2 + 0.6));
    float step2 = smoothstep(0.0, 0.018, sin(diag2 * 3.8 - 0.4));
    float lightDir = saturate(0.65 - diag1 * 0.55 + sin(t) * 0.08);

    float shade = 0.04 + step1 * 0.095 * lightDir + step2 * 0.065 * (1.0 - lightDir * 0.4);
    float edgeHighlight = exp(-abs(sin(diag1 * 5.2 + 0.6)) * 28.0) * 0.09 * lightDir;

    // Subtle drifting gallery spotlight across center-right geometry
    float2 spotPos = float2(sin(t * 0.8) * 0.18, -0.1 + cos(t * 0.6) * 0.08);
    float spot = exp(-length(p - spotPos) * 1.9);

    float mono = shade + edgeHighlight + spot * 0.11;
    // Micro concrete grain
    float grain = (hash(floor(pos.xy * 0.5)) - 0.5) * 0.014;
    col = float3(mono + grain, mono + grain, mono * 1.03 + grain);

    float vig = 1.0 - dot(p * 0.55, p * 0.55);
    return float4(saturate(col * saturate(vig + 0.35)), 1.0);
}
