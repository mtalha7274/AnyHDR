// AnyHDR shared HLSL. Mirrors crates/color (CPU reference). Keep in sync:
//   cbuffer layout    <-> color::params::GpuParams
//   functions         <-> color::{transfer, itm, bt2446a, enhance, heatmap, dither, font}
// Shader Model 5.0.

#define INPUT_SCRGB 0u
#define INPUT_UNORM 1u
#define OUTPUT_SCRGB 0u
#define OUTPUT_UNORM_G22 1u
#define OUTPUT_LINEAR 2u
#define TONE_HDR 0u
#define TONE_SDR_ENHANCE 1u
#define TONE_PASSTHROUGH 2u
#define FLAG_GAMMA_FIX 1u
#define FLAG_DITHER 2u
#define FLAG_TEXT 4u
#define FLAG_BROADCAST 8u
#define FLAG_HEATMAP 16u

#define SEED_INPUT 0x12345678u
#define SEED_OUTPUT 0x0badcafeu
#define SCRGB_WHITE_NITS 80.0

cbuffer Params : register(b0)
{
    float sdr_white_scale;
    float paper_white;
    float peak;
    float threshold;

    float strength;
    float saturation_amt;
    float black_level;
    float gamma_adj;

    float wide_gamut;
    float sdr_strength;
    float split_pos;
    float pad0;

    uint input_mode;
    uint output_mode;
    uint tone_mode;
    uint flags;

    uint width;
    uint height;
    uint frame_seed;
    uint text_dims;

    uint4 text_packed[4];
};

// pow on |x|: every call site has a non-negative base (sign handled separately).
float spow(float x, float e) { return pow(abs(x), e); }
float3 spow3(float3 x, float e) { return pow(abs(x), e); }

bool has_flag(uint f) { return (flags & f) != 0u; }

float luminance(float3 c) { return dot(c, float3(0.2126, 0.7152, 0.0722)); }
float max3(float3 c) { return max(c.r, max(c.g, c.b)); }

float3 adjust_saturation(float3 c, float s)
{
    float y = luminance(c);
    return max(y + s * (c - y), 0.0);
}

// ---- transfer functions (sign-symmetric) ----------------------------------
float srgb_to_linear1(float e)
{
    float a = abs(e);
    float v = a <= 0.04045 ? a / 12.92 : spow((a + 0.055) / 1.055, 2.4);
    return e < 0.0 ? -v : v;
}
float linear_to_srgb1(float l)
{
    float a = abs(l);
    float v = a <= 0.0031308 ? a * 12.92 : 1.055 * spow(a, 1.0 / 2.4) - 0.055;
    return l < 0.0 ? -v : v;
}
float g22_to_linear1(float e) { float v = spow(abs(e), 2.2); return e < 0.0 ? -v : v; }
float linear_to_g221(float l) { float v = spow(abs(l), 1.0 / 2.2); return l < 0.0 ? -v : v; }

// ---- dither ----------------------------------------------------------------
uint hash3(uint x, uint y, uint seed)
{
    uint h = (x * 0x8da6b343u) ^ (y * 0xd8163841u) ^ (seed * 0xcb1ab31fu);
    h ^= h >> 16;
    h *= 0x7feb352du;
    h ^= h >> 15;
    h *= 0x846ca68bu;
    h ^= h >> 16;
    return h;
}
float uniform01(uint h) { return float(h >> 8) * (1.0 / 16777216.0); }
float tpdf(uint x, uint y, uint seed)
{
    return uniform01(hash3(x, y, seed)) + uniform01(hash3(x, y, seed ^ 0x9e3779b9u)) - 1.0;
}

// ---- gamut -------------------------------------------------------------------
float3 gamut_expand(float3 c, float amount)
{
    if (amount <= 0.0) return c;
    float3 m = float3(
        1.224940 * c.r - 0.224940 * c.g,
        -0.042057 * c.r + 1.042057 * c.g,
        -0.019638 * c.r - 0.078636 * c.g + 1.098274 * c.b);
    return lerp(c, m, amount);
}

// ---- pipeline steps 1-5 --------------------------------------------------------
float3 pre_tone(float3 c, uint x, uint y)
{
    float d = 0.0;
    if (has_flag(FLAG_DITHER) && tone_mode == TONE_HDR)
        d = tpdf(x, y, frame_seed ^ SEED_INPUT) / 255.0;
    float3 l = float3(0.0, 0.0, 0.0);
    [unroll] for (int k = 0; k < 3; k++)
    {
        float v = 0.0;
        if (input_mode == INPUT_SCRGB)
        {
            float n = max(c[k] / sdr_white_scale, 0.0);
            float e = linear_to_srgb1(n);
            float dd = e > 0.0 ? d : 0.0;
            v = has_flag(FLAG_GAMMA_FIX) ? g22_to_linear1(e + dd) : srgb_to_linear1(e + dd);
        }
        else
        {
            float e = c[k];
            float dd = e > 0.0 ? d : 0.0;
            v = g22_to_linear1(e + dd);
        }
        v = max(v, 0.0);
        v = max(v - black_level, 0.0) / (1.0 - black_level);
        l[k] = spow(v, gamma_adj);
    }
    l = adjust_saturation(l, saturation_amt);
    if (tone_mode == TONE_HDR) l = gamut_expand(l, wide_gamut);
    return l;
}

// ---- ITM ---------------------------------------------------------------------------
#define HIGHLIGHT_DESAT 0.25
#define DESAT_START 0.75

float game_curve(float s, float t, float a)
{
    if (s <= t) return s;
    float u = min((s - t) / (1.0 - t), 1.0);
    return s + a * u * u;
}

float bt_rho(float l) { return 1.0 + 32.0 * spow(l / 10000.0, 1.0 / 2.4); }

float bt_inverse_tone(float yc)
{
    if (yc <= 0.7399 * 1.0770) return yc / 1.0770;
    if (yc <= 0.5 * 0.9909 + 0.5)
    {
        float disc = max(2.7811 * 2.7811 - 4.0 * 1.1510 * (0.6302 + yc), 0.0);
        return max((2.7811 - sqrt(disc)) / (2.0 * 1.1510), 0.7399);
    }
    return 2.0 * yc - 1.0;
}

float bt2446a_inverse_nits(float s, float l_hdr)
{
    float ys = spow(saturate(s), 1.0 / 2.4);
    float ps = bt_rho(100.0);
    float yc = log(1.0 + (ps - 1.0) * ys) / log(ps);
    float yp = bt_inverse_tone(yc);
    float ph = bt_rho(l_hdr);
    float yh = (spow(ph, yp) - 1.0) / (ph - 1.0);
    return spow(yh, 2.4) * l_hdr;
}

float3 itm_apply(float3 c, float s, float fs)
{
    if (s <= 0.0) return c;
    float3 o = c * (fs / s);
    float r = peak / paper_white;
    if (r < 1.0)
    {
        float m0 = max3(o);
        return m0 > r ? o * (r / m0) : o;
    }
    float m = max3(o);
    float k = HIGHLIGHT_DESAT * smoothstep(DESAT_START, 1.0, m / r);
    float y = luminance(o);
    o = lerp(o, float3(y, y, y), k);
    float m2 = max3(o);
    return m2 > r ? o * (r / m2) : o;
}

float3 hdr_tone(float3 l)
{
    float s = max3(l);
    float h = saturate(strength);
    float fs = s;
    if (has_flag(FLAG_BROADCAST))
    {
        float lin = s * paper_white;
        float bt = bt2446a_inverse_nits(min(s, 1.0), max(peak, paper_white));
        fs = lerp(lin, bt, h) / paper_white;
    }
    else
    {
        float a = h * (max(peak / paper_white, 1.0) - 1.0);
        fs = game_curve(s, threshold, a);
    }
    return itm_apply(l, s, fs);
}

// ---- SDR Enhance ------------------------------------------------------------------
#define DOWNSCALE 8u
#define BLUR_RADIUS 6
#define BLUR_SIGMA 2.5
#define LC_GAIN 1.0
#define LC_SOFT 8.0
#define SHAPE 0.15
#define SAT_BOOST 0.2

float perceptual_luma(float3 c) { return linear_to_g221(max(luminance(c), 0.0)); }

float s_curve(float v, float a) { return v + 4.0 * a * (v - 0.5) * v * (1.0 - v); }

float3 enhance(float3 c, float base, float st)
{
    float y = luminance(c);
    float v = linear_to_g221(max(y, 0.0));
    float d = v - base;
    d /= 1.0 + abs(d) * LC_SOFT;
    float v2 = saturate(v + st * LC_GAIN * d);
    float v3 = s_curve(v2, SHAPE * st);
    float y3 = g22_to_linear1(v3);
    float3 o = y > 1e-6 ? c * (y3 / y) : float3(y3, y3, y3);
    o = adjust_saturation(o, 1.0 + SAT_BOOST * st);
    return saturate(o);
}

float blur_weight(int i)
{
    float sum = 0.0;
    [unroll] for (int k = 0; k <= BLUR_RADIUS; k++)
    {
        float wk = exp(-(float(k) * float(k)) / (2.0 * BLUR_SIGMA * BLUR_SIGMA));
        sum += k == 0 ? wk : 2.0 * wk;
    }
    float x = float(i);
    return exp(-(x * x) / (2.0 * BLUR_SIGMA * BLUR_SIGMA)) / sum;
}
