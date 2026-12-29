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
    float t = uTime * 0.25;

    // Warm golden-hour rainy twilight sky & cozy lamp backdrop
    float3 skyTop = float3(0.16, 0.11, 0.17);
    float3 skyMid = float3(0.42, 0.22, 0.18);
    float3 skyBot = float3(0.14, 0.09, 0.08);
    float3 col = lerp(skyTop, skyMid, smoothstep(0.0, 0.62, uv.y));
    col = lerp(col, skyBot, smoothstep(0.58, 1.0, uv.y));

    // Warm blurred bokeh city / cafe lights
    float2 b1 = float2(-0.35 + sin(t * 0.12) * 0.04, 0.12);
    float2 b2 = float2(0.12 + cos(t * 0.10) * 0.05, 0.04);
    float2 b3 = float2(0.42, 0.18 + sin(t * 0.14) * 0.03);
    float2 b4 = float2(-0.10, -0.06);

    col += float3(0.95, 0.58, 0.24) * exp(-length(p - b1) * 3.4) * 0.42;
    col += float3(0.98, 0.72, 0.34) * exp(-length(p - b2) * 3.8) * 0.48;
    col += float3(0.88, 0.42, 0.26) * exp(-length(p - b3) * 3.2) * 0.36;
    col += float3(0.96, 0.64, 0.38) * exp(-length(p - b4) * 2.4) * 0.22;

    // Gentle diagonal rain streaks on window glass
    float2 rainUv = float2(uv.x * 42.0 + uv.y * 5.0, uv.y * 12.0 - t * 2.4);
    float2 cell = floor(rainUv);
    float2 f = frac(rainUv);
    float rnd = hash(float2(cell.x, floor(cell.y * 0.25)));
    float drop = smoothstep(0.07, 0.0, abs(f.x - 0.5)) * smoothstep(0.0, 0.7, f.y) * smoothstep(1.0, 0.65, f.y);
    float rainMask = step(0.68, rnd) * drop;
    col += float3(1.0, 0.86, 0.68) * rainMask * 0.26;

    // Soft warm vignette framing
    float vig = 1.0 - dot(p * 0.48, p * 0.48);
    return float4(saturate(col * saturate(vig + 0.48)), 1.0);
}
