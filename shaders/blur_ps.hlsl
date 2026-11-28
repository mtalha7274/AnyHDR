// SDR Enhance blur base: 1/8-res perceptual luma, separable Gaussian.
#include "common.hlsl"

Texture2D<float4> src_tex : register(t0);
Texture2D<float> low_tex : register(t1);

float ps_downsample(float4 pos : SV_Position) : SV_Target
{
    uint2 ij = uint2(pos.xy);
    float sum = 0.0;
    for (uint dy = 0u; dy < DOWNSCALE; dy++)
    {
        for (uint dx = 0u; dx < DOWNSCALE; dx++)
        {
            uint x = min(ij.x * DOWNSCALE + dx, width - 1u);
            uint y = min(ij.y * DOWNSCALE + dy, height - 1u);
            float3 c = src_tex.Load(int3(x, y, 0)).rgb;
            sum += perceptual_luma(pre_tone(c, x, y));
        }
    }
    return sum / float(DOWNSCALE * DOWNSCALE);
}

float low_at(int x, int y)
{
    uint w, h;
    low_tex.GetDimensions(w, h);
    return low_tex.Load(int3(clamp(x, 0, int(w) - 1), clamp(y, 0, int(h) - 1), 0));
}

float blur(float4 pos, int2 dir)
{
    int2 p = int2(pos.xy);
    float s = blur_weight(0) * low_at(p.x, p.y);
    [unroll] for (int i = 1; i <= BLUR_RADIUS; i++)
    {
        s += blur_weight(i) * (low_at(p.x - dir.x * i, p.y - dir.y * i) + low_at(p.x + dir.x * i, p.y + dir.y * i));
    }
    return s;
}

float ps_blur_h(float4 pos : SV_Position) : SV_Target { return blur(pos, int2(1, 0)); }
float ps_blur_v(float4 pos : SV_Position) : SV_Target { return blur(pos, int2(0, 1)); }
