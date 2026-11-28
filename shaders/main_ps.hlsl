// Main conversion pass. Mirrors color::reference::shade_pixel.
#include "common.hlsl"

Texture2D<float4> src_tex : register(t0);
Texture2D<float> blur_tex : register(t1);
SamplerState linear_clamp : register(s0);

static const uint GLYPHS[39] = {
    0x0000u, 0x7B6Fu, 0x2C97u, 0x73E7u, 0x73CFu, 0x5BC9u, 0x79CFu, 0x79EFu, 0x7249u, 0x7BEFu,
    0x7BCFu, 0x0002u, 0x0410u, 0x2BEDu, 0x6BAEu, 0x7927u, 0x6B6Eu, 0x79E7u, 0x79E4u, 0x796Fu,
    0x5BEDu, 0x7497u, 0x5D35u, 0x4927u, 0x5FEDu, 0x6B6Du, 0x7B6Fu, 0x7BE4u, 0x7BADu, 0x79CFu,
    0x7492u, 0x5B6Fu, 0x5B6Au, 0x5BFDu, 0x5AADu, 0x5A92u, 0x52A5u, 0x01C0u, 0x12A4u
};

#define FONT_SCALE 2u
#define FONT_ORIGIN 8u
#define CELL_W 4u
#define CELL_H 7u

// -1 = outside, 0 = background, 1 = glyph pixel. Mirrors color::font::sample.
int text_sample(uint x, uint y)
{
    uint cols = text_dims & 0xffffu;
    uint rows = text_dims >> 16;
    if (cols == 0u || rows == 0u) return -1;
    uint bx0 = FONT_ORIGIN - FONT_SCALE * 2u;
    uint bx1 = FONT_ORIGIN + cols * CELL_W * FONT_SCALE + FONT_SCALE;
    uint by1 = FONT_ORIGIN + rows * CELL_H * FONT_SCALE;
    if (x < bx0 || y < bx0 || x >= bx1 || y >= by1) return -1;
    if (x < FONT_ORIGIN || y < FONT_ORIGIN) return 0;
    uint lx = (x - FONT_ORIGIN) / FONT_SCALE;
    uint ly = (y - FONT_ORIGIN) / FONT_SCALE;
    uint cx = lx / CELL_W, gx = lx % CELL_W;
    uint cy = ly / CELL_H, gy = ly % CELL_H;
    if (cx >= cols || cy >= rows || gx >= 3u || gy >= 5u) return 0;
    uint idx = cy * cols + cx;
    uint g = (text_packed[idx / 16u][(idx / 4u) % 4u] >> ((idx % 4u) * 8u)) & 0xffu;
    uint mask = g < 39u ? GLYPHS[g] : 0u;
    return int((mask >> (14u - (gy * 3u + gx))) & 1u);
}

static const float HEAT_N[11] = { 0.5, 1.0, 10.0, 50.0, 100.0, 200.0, 400.0, 700.0, 1000.0, 2000.0, 4000.0 };
static const float3 HEAT_C[11] = {
    float3(0.0, 0.0, 0.0), float3(0.1, 0.0, 0.3), float3(0.0, 0.0, 1.0), float3(0.0, 0.8, 1.0),
    float3(0.0, 1.0, 0.0), float3(0.6, 1.0, 0.0), float3(1.0, 1.0, 0.0), float3(1.0, 0.5, 0.0),
    float3(1.0, 0.0, 0.0), float3(1.0, 0.0, 1.0), float3(1.0, 1.0, 1.0)
};

float3 heat_colour(float nits)
{
    if (nits <= HEAT_N[0]) return HEAT_C[0];
    float t = log10(nits);
    [unroll] for (int i = 0; i < 10; i++)
    {
        if (nits <= HEAT_N[i + 1])
        {
            float l0 = log10(HEAT_N[i]);
            float l1 = log10(HEAT_N[i + 1]);
            return lerp(HEAT_C[i], HEAT_C[i + 1], (t - l0) / (l1 - l0));
        }
    }
    return HEAT_C[10];
}

float3 encode(float3 o, uint x, uint y, bool dither_ok)
{
    if (output_mode == OUTPUT_SCRGB) return o * (paper_white / SCRGB_WHITE_NITS);
    if (output_mode == OUTPUT_UNORM_G22)
    {
        float d = (dither_ok && has_flag(FLAG_DITHER)) ? tpdf(x, y, frame_seed ^ SEED_OUTPUT) / 255.0 : 0.0;
        float3 r = float3(0.0, 0.0, 0.0);
        [unroll] for (int k = 0; k < 3; k++)
        {
            float e = linear_to_g221(saturate(o[k]));
            r[k] = (e > 0.0 && e < 1.0) ? saturate(e + d) : e;
        }
        return r;
    }
    return o;
}

float3 raw_passthrough(float3 c, uint x, uint y)
{
    if ((input_mode == INPUT_SCRGB && output_mode == OUTPUT_SCRGB) ||
        (input_mode == INPUT_UNORM && output_mode == OUTPUT_UNORM_G22))
        return c;
    float3 o = float3(0.0, 0.0, 0.0);
    if (input_mode == INPUT_SCRGB) o = c * (SCRGB_WHITE_NITS / paper_white);
    else o = float3(g22_to_linear1(c.r), g22_to_linear1(c.g), g22_to_linear1(c.b));
    return encode(o, x, y, false);
}

float sample_blur(uint x, uint y)
{
    uint w, h;
    blur_tex.GetDimensions(w, h);
    float2 uv = (float2(x, y) + 0.5) / float(DOWNSCALE) / float2(w, h);
    return blur_tex.SampleLevel(linear_clamp, uv, 0);
}

float4 ps_main(float4 pos : SV_Position) : SV_Target
{
    uint x = uint(pos.x);
    uint y = uint(pos.y);
    float3 c = src_tex.Load(int3(x, y, 0)).rgb;

    if (has_flag(FLAG_TEXT))
    {
        int t = text_sample(x, y);
        if (t >= 0) return float4(encode(t == 1 ? float3(1, 1, 1) : float3(0, 0, 0), x, y, false), 1.0);
    }

    if (split_pos >= 0.0)
    {
        float sx = split_pos * float(width);
        float px = float(x) + 0.5;
        if (abs(px - sx) < 1.0) return float4(encode(float3(1, 1, 1), x, y, false), 1.0);
        if (px < sx) return float4(raw_passthrough(c, x, y), 1.0);
    }

    if (tone_mode == TONE_PASSTHROUGH) return float4(raw_passthrough(c, x, y), 1.0);

    float3 l = pre_tone(c, x, y);

    if (has_flag(FLAG_HEATMAP))
    {
        float nits = luminance(hdr_tone(l)) * paper_white;
        return float4(encode(heat_colour(nits), x, y, false), 1.0);
    }

    float3 o = float3(0.0, 0.0, 0.0);
    if (tone_mode == TONE_HDR) o = hdr_tone(l);
    else o = enhance(l, sample_blur(x, y), sdr_strength);
    return float4(encode(o, x, y, true), 1.0);
}
