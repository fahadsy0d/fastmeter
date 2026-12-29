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

float noise(float2 p) {
    float2 i = floor(p);
    float2 f = frac(p);
    float2 u = f * f * (3.0 - 2.0 * f);
    return lerp(
        lerp(hash(i + float2(0.0, 0.0)), hash(i + float2(1.0, 0.0)), u.x),
        lerp(hash(i + float2(0.0, 1.0)), hash(i + float2(1.0, 1.0)), u.x),
        u.y
    );
}

float fbm(float2 p) {
    float v = 0.0;
    float a = 0.5;
    for (int i = 0; i < 3; i++) {
        v += a * noise(p);
        p *= 2.02;
        a *= 0.5;
    }
    return v;
}

float4 main(float4 pos : SV_POSITION, float2 uv : TEXCOORD0) : SV_TARGET {
    float2 p = (uv - 0.5) * float2(uAspect, 1.0);
    float t = uTime * 0.06;

    // Warm alabaster / architectural stone daylight gradient
    float3 topCol = float3(0.955, 0.945, 0.925);
    float3 botCol = float3(0.845, 0.822, 0.785);
    float3 col = lerp(topCol, botCol, smoothstep(0.0, 1.0, uv.y * 0.92 + uv.x * 0.14));

    // Soft curved architectural light & shadow sweep
    float curve = sin(p.x * 1.45 - 0.35 + t * 0.4) * 0.22 - p.y;
    float ridge = smoothstep(-0.32, 0.26, curve);
    col = lerp(col * 0.91, col + float3(0.03, 0.025, 0.015), ridge);

    // Subtle flowing topographic contour lines
    float n = fbm(p * 2.2 + float2(t * 0.35, -t * 0.2));
    float contour = abs(frac(n * 9.0) - 0.5);
    float lineMask = 1.0 - smoothstep(0.0, 0.055, contour);
    col -= float3(0.055, 0.052, 0.048) * lineMask * 0.42;

    // Gentle sunlit mist in upper center so dark floating clock stays ultra-clean
    float sun = exp(-length(p - float2(0.0, -0.22)) * 1.7);
    col = lerp(col, float3(0.98, 0.972, 0.955), sun * 0.45);

    return float4(saturate(col), 1.0);
}
