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
    float t = uTime * 0.06;

    // Clean studio matte-slate gradient (zero visual noise, crisp productivity backdrop)
    float3 darkSlate = float3(0.085, 0.112, 0.152);
    float3 midSlate = float3(0.155, 0.195, 0.248);
    float3 deepCorner = float3(0.065, 0.088, 0.122);

    float diag = saturate(uv.x * 0.68 + (1.0 - uv.y) * 0.42);
    float3 col = lerp(darkSlate, midSlate, smoothstep(0.15, 0.85, diag));

    // Very subtle diagonal metallic studio sheen
    float sheenPos = sin(t * 0.5) * 0.08;
    float sheen = exp(-pow((p.x * 0.55 + p.y * 0.72 - sheenPos) * 2.2, 2.0));
    col += float3(0.055, 0.072, 0.095) * sheen;

    // Subtle bottom-left depth so the left productivity rail stands out crisply
    float corner = smoothstep(0.2, 1.1, length(p - float2(0.2, -0.1)));
    col = lerp(col, deepCorner, corner * 0.35);

    return float4(saturate(col), 1.0);
}
