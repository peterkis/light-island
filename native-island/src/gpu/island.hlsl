// All intermediate texels are premultiplied RGBA *integers*. UNORM
// conversion happens exactly once, on output to the composition target.
Texture2D<uint4> inputPixels : register(t0);
Texture2D<uint4> layer : register(t1);
Texture2D<uint> coverage : register(t2);
Texture2D<uint> axes : register(t3);
cbuffer Parameters : register(b0) {
    uint2 extent;
    uint radius;
    uint vertical;
    int2 origin;
    uint2 layerSize;
    float layerAlpha;
    uint opacity;
    uint hasMask;
    float fade;
    int2 clipRows;
    float sourceTop;
    uint padding;
    uint4 light;
    uint4 taps[4];
    uint4 cut[64];
    uint4 opacityTable[16];
};

float4 screen(uint id : SV_VertexID) : SV_POSITION {
    return float4(id == 2 ? 3.0 : -1.0, id == 1 ? 3.0 : -1.0, 0.0, 1.0);
}

uint4 readPixel(int2 p) {
    // Scratch textures can be larger than the current layer.
    if (any(p < 0) || any(uint2(p) >= extent)) return 0;
    return inputPixels.Load(int3(p, 0));
}

uint weight(uint i) { return taps[i >> 2][i & 3]; }
uint threshold(uint i) { return cut[i >> 2][i & 3]; }
uint4 transfer(uint4 v, uint4 lower) {
    uint4 boundary = uint4(threshold(lower.r), threshold(lower.g),
                           threshold(lower.b), threshold(lower.a));
    return lower + uint4(v >= boundary);
}

// A small blur uses a single 2-D kernel and no intermediate rounding.
uint4 compact(float4 pos : SV_POSITION) : SV_Target {
    int2 p = int2(pos.xy);
    uint4 total = 0;
    [loop] for (int y = -int(radius); y <= int(radius); ++y) {
        [loop] for (int x = -int(radius); x <= int(radius); ++x) {
            total += readPixel(p + int2(x, y)) * weight(3 * abs(y) + abs(x));
        }
    }
    return transfer(total, total >> 24);
}

// The sum of all weights is 2^24. A channel never exceeds 255 * 2^24.
uint4 gaussian(float4 pos : SV_POSITION) : SV_Target {
    int2 p = int2(pos.xy);
    int2 step = vertical != 0 ? int2(0,1) : int2(1,0);
    uint4 total = readPixel(p) * weight(0);
    [loop] for (uint i = 1; i <= radius; ++i) {
        int2 d = step * int(i);
        total += (readPixel(p - d) + readPixel(p + d)) * weight(i);
    }
    return transfer(total, total >> 24);
}

// Adjacent 8-bit subtexel weights are computed from the same double
// precision grid as the software renderer, once per row and column.
uint4 resample(float4 pos : SV_POSITION) : SV_Target {
    uint2 axis = uint2(axes.Load(int3(int(pos.x),0,0)), axes.Load(int3(int(pos.y),1,0)));
    uint2 p = axis >> 8;
    uint2 q = min(p+1u, extent-1u);
    uint2 t = axis & 255u;
    uint4 a = inputPixels.Load(int3(p,0)) * (256u-t.x) + inputPixels.Load(int3(q.x,p.y,0)) * t.x;
    uint4 b = inputPixels.Load(int3(p.x,q.y,0)) * (256u-t.x) + inputPixels.Load(int3(q,0)) * t.x;
    uint4 v = a * (256u-t.y) + b * t.y;
    if (fade == 1.0) return transfer(v << 8, v >> 16);
    // Only the lower byte estimate is floating point. The rounding
    // decision itself is an integer comparison on either side of a tie.
    return transfer(v, min(255u, uint4(float4(v) * (fade / 65536.0))));
}

uint bodyAlpha(int2 p) {
    if (any(p < 0) || any(uint2(p) >= extent)) return 0;
    if (uint(p.y) < light.w) {
        uint span = axes.Load(int3(p.y,0,0));
        if (uint(p.x) >= (span & 65535u) && uint(p.x) < (span >> 16)) return 255;
    }
    return inputPixels.Load(int3(p,0)).a;
}

uint faded(uint value) {
    uint packed = opacityTable[value >> 4][(value >> 2) & 3u];
    return (packed >> (8u * (value & 3u))) & 255u;
}

float4 compose(float4 pos : SV_POSITION) : SV_Target {
    int2 p = int2(pos.xy);
    uint4 result = inputPixels.Load(int3(p, 0));
    // Optional inner light. Sample the shared geometry at one physical
    // pixel in each direction, never outside the premultiplied edge.
    if (light.x > 0) {
        uint a = bodyAlpha(p);
        uint up = p.y == 0 ? a : bodyAlpha(p-int2(0,1));
        uint side = min(bodyAlpha(p-int2(1,0)), bodyAlpha(p+int2(1,0)));
        uint inside = min(up, min(side, bodyAlpha(p+int2(0,1))));
        uint y = uint(p.y);
        uint strength = (light.y*(light.x-y)+light.z*y+light.x/2u)/light.x;
        uint mix = (strength*(a-min(a,inside))+127u)/255u;
        result.rgb += ((a-min(a,result.rgb))*mix+127u)/255u;
    }
    int x = p.x - origin.x;
    if (x >= 0 && x < int(layerSize.x) && p.y >= clipRows.x && p.y < clipRows.y) {
        int2 local = int2(x, clamp(int(pos.y - sourceTop), 0, int(layerSize.y) - 1));
        uint4 ink=layer.Load(int3(local,0));
        if (layerAlpha < 1.0) ink=uint4(faded(ink.r),faded(ink.g),faded(ink.b),faded(ink.a));
        precise float4 color = float4(ink) * (1.0 / 255.0);
        if (hasMask != 0) color *= asfloat(threshold(coverage.Load(int3(p, 0))));
        precise float4 under = float4(result) * (1.0 / 255.0);
        precise float4 mixed = under * (1.0 - color.a) + color;
        result = uint4(round(saturate(mixed)*255.0));
    }
    return float4((result * opacity + 127u) / 255u) / 255.0;
}
