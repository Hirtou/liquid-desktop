// Снег: каждая снежинка и каждый столбик сугроба — один прямоугольник, форму рисует пиксельный шейдер.
struct Item { float4 a, b; };
StructuredBuffer<Item> items : register(t0);
cbuffer C : register(b0) { float4 view; float4 more; } // ширина и высота в точках экрана, точек экрана в точке кадра, время
struct V { float4 pos : SV_Position; float2 uv : TEXCOORD0; nointerpolation float4 a : TEXCOORD1; nointerpolation float4 b : TEXCOORD2; };

V vs(uint v : SV_VertexID, uint n : SV_InstanceID) {
    static const float2 Q[6] = { {-1,-1}, {1,-1}, {-1,1}, {-1,1}, {1,-1}, {1,1} };
    Item i = items[n];
    float2 q = Q[v], p;
    V o;
    if (i.b.x > 2.5) { // столбик: a — x0, x1, верх слева, верх справа; b.y — низ
        p = float2(q.x < 0 ? i.a.x : i.a.y, q.y < 0 ? min(i.a.z, i.a.w) - 2 * view.z : i.b.y);
        o.uv = p;
    } else {           // снежинка: a — x, y, радиус, поворот; b — вид, яркость, мягкость, наклон
        float2 e = q * (i.a.z + 1.5 * view.z);
        o.uv = e / i.a.z;
        e.y *= i.b.w;
        float s, c; sincos(i.a.w, s, c);
        p = i.a.xy + float2(e.x * c - e.y * s, e.x * s + e.y * c);
    }
    o.pos = float4(p.x / view.x * 2 - 1, 1 - p.y / view.y * 2, 0, 1);
    o.a = i.a; o.b = i.b;
    return o;
}
float hash(float2 p) { p = frac(p * float2(0.1031, 0.1137)); p += dot(p, p.yx + 33.33); return frac((p.x + p.y) * p.x * 43.7); }
float seg(float2 p, float2 a, float2 d, float l) { p -= a; return length(p - d * clamp(dot(p, d), 0, l)); }

float4 ps(V i) : SV_Target {
    if (i.b.x > 2.5) {
        float t = saturate((i.uv.x - i.a.x) / (i.a.y - i.a.x)), deep = i.uv.y - lerp(i.a.z, i.a.w, t);
        float tall = i.b.y - lerp(i.a.z, i.a.w, t), k = saturate(deep / view.z + 0.5) * saturate(tall / (2 * view.z));
        float slope = (i.a.w - i.a.z) / (i.a.y - i.a.x);
        float3 c = lerp(float3(0.955, 0.975, 1), float3(0.74, 0.83, 0.95), saturate(deep / (34 * i.b.z)));
        c += clamp(-slope, -1, 1) * 0.07 * saturate(1 - deep / (22 * i.b.z)); // свет слева
        float2 cell = floor(i.uv / (2 * view.z));
        float h = hash(cell);
        c += (hash(cell + 71) - 0.5) * 0.025;
        if (h > 0.988) c += 0.35 * pow(saturate(sin(view.w * (0.7 + 1.3 * hash(cell + 9)) + h * 4000)), 12);
        return float4(saturate(c), 1) * k * 0.97 * more.x;
    }
    float d = length(i.uv), k, px = view.z / i.a.z; // px — точка кадра в долях радиуса
    if (i.b.x > 1.5) { // ком снега: неровный край, свет сверху, тень снизу
        float a = atan2(i.uv.y, i.uv.x), n = i.b.z * 40;
        float edge = 0.8 + 0.1 * sin(a * 3 + n) + 0.07 * sin(a * 5 + n * 1.7) + 0.04 * sin(a * 8 + n * 2.9);
        float si, co; sincos(i.a.w, si, co);
        float low = i.uv.x * si + i.uv.y * co;
        k = 1 - smoothstep(edge - px, edge + px, d);
        return float4(lerp(float3(1, 1, 1), float3(0.72, 0.81, 0.94), smoothstep(-0.25, 0.9, low)), 1) * k * i.b.y * more.x;
    }
    if (i.b.x > 0.5) { // кристалл: шесть лучей с веточками
        float a = atan2(i.uv.y, i.uv.x) + 6.2831853 + 0.5235988;
        a = abs(fmod(a, 1.0471976) - 0.5235988);
        float2 q = d * float2(cos(a), sin(a)), u = float2(0.5, 0.8660254);
        float m = min(seg(q, 0, float2(1, 0), 0.93), min(seg(q, float2(0.42, 0), u, 0.3), seg(q, float2(0.68, 0), u, 0.19)));
        float w = 0.055, core = smoothstep(0.26, 0.1, d) * 0.7;
        k = max(saturate((w - m) / max(px, 0.05) + 0.5), core) + 0.16 * smoothstep(1, 0.1, d);
        k = saturate(k);
    } else k = 1 - smoothstep(1 - i.b.z - px, 1 + px * 0.5, d);
    return float4(0.97, 0.985, 1, 1) * k * i.b.y * more.x;
}
