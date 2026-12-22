// Стекло. Формулы — те же, что в glass.py / skins.py; считает видеокарта, на процессоре ничего не остаётся.
Texture2D tex : register(t0);
Texture2D content : register(t1);
SamplerState lin : register(s0);

cbuffer P : register(b0) {
    float4 win;       // левый верх окна в точках стола, размер окна (физ. точки)
    float4 card;      // размер карточки (логич.), масштаб, тёмная ли
    float4 desk;      // размер снимка стола; 1/размер
    float4 mon;       // монитор в снимке: x0 y0 x1 y1 (за его край стекло не заглядывает)
    float4 tint0, tint1;
    float4 rim[4];
    float4 rimAt;
    float4 opt;       // дымка, сочность, толщина обводки, сила размытия (сигма, в уменьшенной копии)
    float4 mouse;     // курсор в карточке (логич.), яркость света, направление размытия (0 — вбок, 1 — вниз)
    float4 glow[4];
    float4 glowOpt;   // раскладка, размах, сила, плотность изморози
    float4 gradOpt;   // своя тема: заливка (1 ровная, 2 круговая), её угол, обводка, её угол
    float4 fillC[6], fillAt[2], edgeC[6], edgeAt[2];
    float4 fix;       // притемнить ради читаемости; прозрачность окна; чистое стекло (цвета обоев как есть)
};
struct V { float4 pos : SV_Position; float2 uv : TEXCOORD0; };
V vs(uint i : SV_VertexID) {
    V o; o.uv = float2((i << 1) & 2, i & 2);
    o.pos = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1); return o;
}
static const float SMALL = 4;

float3 desktop(float2 px) { // точка стола (физ.) из готовой копии, не вылезая за монитор
    return tex.SampleLevel(lin, clamp(px, mon.xy + SMALL * 0.5, mon.zw - SMALL * 0.5) * desk.zw, 0).rgb;
}
float4 down(V v) : SV_Target { // уменьшение в 4 раза: 4 билинейные пробы = среднее 16 точек
    float2 c = floor(v.pos.xy) * SMALL + 2;
    float3 s = 0;
    [unroll] for (int i = 0; i < 4; i++)
        s += tex.SampleLevel(lin, clamp(c + float2(i & 1 ? 1 : -1, i & 2 ? 1 : -1), mon.xy + .5, mon.zw - .5) * desk.zw, 0).rgb;
    return float4(s / 4, 1);
}
float4 blur(V v) : SV_Target {
    float sig = opt.w;
    float2 dir = (mouse.w > .5 ? float2(0, 1) : float2(1, 0)) * SMALL, c = v.pos.xy * SMALL;
    float3 s = desktop(c); float sum = 1;
    if (sig < .05) return float4(s, 1);
    int n = min(16, (int)ceil(sig * 1.5));
    [loop] for (int i = 1; i <= n; i++) { // пара соседних точек одной билинейной пробой
        float a = i * 2 - 1, b = i * 2, wa = exp(-a * a / (2 * sig * sig)), wb = exp(-b * b / (2 * sig * sig)), w = wa + wb;
        float o = (a * wa + b * wb) / max(w, 1e-6);
        s += (desktop(c + dir * o) + desktop(c - dir * o)) * w; sum += 2 * w;
    }
    return float4(s / sum, 1);
}
static const float3 LUMA = float3(.2126, .7152, .0722);
float3 calm(float3 c, float3 add) { // яркое пятно под тёмным стеклом — под порог читаемости (calm_glare)
    float k = opt.x, vivid = opt.y, m = 1 - tint0.w, sat = .5 + .6 * vivid;
    float3 W = ((1 - sat) / 3 + sat * LUMA) * ((.8 + .15 * vivid) * (1 - k) * m);
    float y = dot(c, W);
    float y0 = dot(float3(.12, .12, .14) * k * m + add, LUMA);
    float top = pow((.92 + .05) / 3.5 - .05, 1 / 2.2) - .02 - y0, knee = top * .8;
    if (top <= .02 || y <= knee) return c;
    float over = y - knee, room = top - knee;
    float t = over / (over + room), to = knee + room * t, hi = max(c.r, max(c.g, c.b)), lo = min(c.r, min(c.g, c.b));
    // притушенное белое рядом с синим кажется жёлтым: белёсому пятну даём оттенок остальной карточки, яркость та же
    float4 a = 1e-4;
    [unroll] for (int i = 0; i < 15; i++) {
        float3 q = desktop(win.xy + (18 + card.xy * (float2(i % 5, i / 5) + .5) / float2(5, 3)) * card.z);
        a += float4(q, 1) * (.03 + saturate(1 - dot(q, W) / knee));
    }
    float3 hue = a.rgb / dot(a.rgb, W);
    return lerp(c / y, hue, t * (1 - smoothstep(.05, .22, (hi - lo) / max(hi, 1e-4)))) * to;
}
float3 tone(float3 c) {
    float k = opt.x, vivid = opt.y, g = (c.r + c.g + c.b) / 3;
    if (fix.z > .5) return lerp(c, card.w > .5 ? float3(.12, .12, .14) : float3(.93, .93, .95), k);
    if (card.w > .5) return lerp((g + (c - g) * (.5 + .6 * vivid)) * (.8 + .15 * vivid), float3(.12, .12, .14), k);
    return lerp(g + (c - g) * (1.15 + .35 * vivid), float3(.93, .93, .95), k);
}
float box(float2 p, float2 size, float r) { // p — от середины
    float2 q = abs(p) - (size / 2 - r);
    return length(max(q, 0)) + min(max(q.x, q.y), 0) - r;
}
float gradAt(float2 c, float2 size, float kind, float ang) { // место точки (от середины) на градиенте
    if (kind > 1.5) return saturate(length(c) / max(length(size) / 2, 1));
    float2 d = float2(sin(ang), -cos(ang));
    return saturate(dot(c, d) / max(abs(size.x * d.x) + abs(size.y * d.y), 1e-3) + .5);
}
float4 grad6(float4 col[6], float4 at[2], float t) {
    float4 r = col[0]; float a = at[0].x;
    [unroll] for (int i = 1; i < 6; i++) { float b = at[i >> 2][i & 3]; r = lerp(r, col[i], saturate((t - a) / max(b - a, 1e-4))); a = b; }
    return r;
}
float soft(float x) { x = saturate((x - .3) / .4); return x * x * (3 - 2 * x); }
float4 glowAt(float2 p, float2 size) { // цвет свечения в точке
    float2 f = p / size;
    if (glowOpt.x < 1.5) return lerp(glow[0], glow[1], saturate((p.y + 18) / (size.y + 36)));
    if (glowOpt.x < 2.5) return lerp(glow[0], glow[1], soft(f.x));
    if (glowOpt.x < 3.5) return lerp(glow[0], glow[1], soft(f.y));
    float2 d = normalize(f * 2 - 1 + 1e-4);
    float4 w = pow(max(float4(-d.y, d.x, d.y, -d.x), 0), 3);
    return (w.x * glow[0] + w.y * glow[1] + w.z * glow[2] + w.w * glow[3]) / (dot(w, 1) + 1e-6);
}
float4 over(float4 under, float4 c) { return float4(c.rgb * c.a, c.a) + under * (1 - c.a); }

// Чистое стекло не перекрашиваем: читаемость даёт мягкая тень только вокруг букв, и только там, где фон с ними сливается.
float3 halo(float3 g, float2 px, float2 at, float dark, float s) {
    float y = dot(g, LUMA) * 2, w = 2, a = content.Load(int3(px, 0)).a * 2;
    uint cw, ch; content.GetDimensions(cw, ch);
    [unroll] for (int i = 0; i < 20; i++) { // спираль: ближние пробы весомее
        float r = 1.2 + i * .42, f = i * 2.39996, k = exp(-r * r / 36); float2 o = float2(cos(f), sin(f)) * r * s;
        a += content.SampleLevel(lin, (px + o) / float2(cw, ch), 0).a * k; w += k;
        y += dot(desktop(at + o * 2), LUMA) * k;
    }
    a = saturate(a / w * 1.9); y /= w;
    return dark > .5 ? g * (1 - .68 * a * smoothstep(.28, .75, y)) : lerp(g, 1, .7 * a * smoothstep(.6, .2, y));
}
float4 glass(V v) : SV_Target {
    const float SHADOW = 18, R = 26;
    float s = card.z, dark = card.w;
    float2 size = card.xy, p = v.pos.xy / s - SHADOW, c = p - size / 2;
    float d = box(c, size, R), aa = s;
    float a = saturate(.5 - d * aa);
    // тень
    float ds = box(c - float2(0, 6), size - 4, R - 2);
    float4 o = float4(0, 0, 0, (dark > .5 ? .22 : .16) / (1 + exp(clamp(ds * 1.7 / 5.5, -30, 30))));
    if (glowOpt.x > 0 && d > 0) { // ореол
        float f = saturate((SHADOW - d) / (SHADOW * .55)); float4 gc = glowAt(p, size);
        o = over(o, float4(gc.rgb, gc.a * glowOpt.z * pow(saturate(1 - d / (15 * glowOpt.y)), 2.2) * f * f * (3 - 2 * f)));
    }
    if (a > 0) {
        float2 e = float2(.5, 0), n = float2(box(c + e.xy, size, R) - box(c - e.xy, size, R), box(c + e.yx, size, R) - box(c - e.yx, size, R));
        n /= max(length(n), 1e-4);
        float2 at = win.xy + v.pos.xy; float t = saturate(1 + d / 18); t *= t;
        float3 tint = lerp(tint0.rgb, tint1.rgb, (p.x / size.x + p.y / size.y) / 2) * tint0.w, g;
        if (gradOpt.x > 0) { float4 fc = grad6(fillC, fillAt, gradAt(c, size, gradOpt.x, gradOpt.y)); tint = fc.rgb * fc.a * .42; }
        if (glowOpt.w > 0) g = dark > .5 ? float3(58, 58, 64) / 255 : float3(232, 232, 236) / 255;
        else [unroll] for (int i = 0; i < 3; i++) { // преломление у края, у каждого цвета своё
            float3 q = desktop(at + n * t * 10 * s * (1.12 - .12 * i));
            if (dark > .5 && fix.z < .5) q = calm(q, tint);
            g[i] = saturate(tone(q))[i];
        }
        float yn = p.y / size.y, dn = max(n.y, 0), up = max(-n.y, 0), l;
        if (dark > .5) {
            float w = saturate(1 - yn / .35), b = saturate(1 + d / 10);
            l = 12 * w * w + saturate(1 + d / 2.5) * 30 * (.45 + .55 * up + .5 * dn) + b * b * 9;
        } else {
            float w = saturate((yn - .45) / .55), b = saturate(1 + d / 16), rimw = pow(saturate(1 + d / 7), 1.5);
            l = 24 * w * w + b * b * 46 * dn - saturate(1 + d / 12) * 12 * (1 - dn) - (saturate(1 + d / 22) - rimw) * 6 * max(n.x, 0);
        }
        if (fix.z > .5) l = d > -12 ? l - (dark > .5 ? 12 * pow(saturate(1 - yn / .35), 2) : 24 * pow(saturate((yn - .45) / .55), 2)) : 0; // блик — только у кромки
        g = saturate((g + l / 255) * (1 - tint0.w) + tint);
        if (fix.z > .5) g = halo(g, v.pos.xy, at, dark, s);
        g = lerp(g, dark > .5 ? .05 : .97, fix.x);
        // свет за курсором
        if (mouse.z > 0) {
            float h = distance(p, mouse.xy) / 170, m = h < .4 ? lerp(1, .45, h / .4) : lerp(.45, 0, saturate((h - .4) / .6));
            g = lerp(g, 1, m * mouse.z);
        }
        // объёмная кромка: обводки убывающей ширины, ярче по диагонали
        float diag = saturate(dot(p, size) / dot(size, size));
        float dg = diag < .4 ? lerp(1, .2, diag / .4) : diag < .6 ? .2 : lerp(.2, .75, (diag - .6) / .4);
        static const float2 BV[6] = { float2(17, 6), float2(13, 7), float2(9.5, 13), float2(6.5, 22), float2(3.8, 38), float2(1.8, 64) };
        [unroll] for (int j = 0; j < 6; j++)
            g = lerp(g, 1, saturate((BV[j].x / 2 + d) * aa + .5) * BV[j].y / 255 * dg * (dark > .5 ? .6 : 1));
        // тонкая обводка цвета темы
        float ry = saturate(yn); float4 rc = rim[3];
        [unroll] for (int k = 2; k >= 0; k--) if (ry < rimAt[k + 1]) rc = lerp(rim[k], rim[k + 1], saturate((ry - rimAt[k]) / max(rimAt[k + 1] - rimAt[k], 1e-4)));
        if (gradOpt.z > 0) { rc = grad6(edgeC, edgeAt, gradAt(c, size, gradOpt.z, gradOpt.w)); rc.a *= dark > .5 ? .75 : 1; }
        float rima = rc.a * saturate((opt.z + d) * aa + .5);
        g = lerp(g, rc.rgb, rima);
        o = over(o, float4(g, a * (glowOpt.w > 0 ? max(glowOpt.w, rima) : 1)));
    }
    float4 k = content.Load(int3(v.pos.xy, 0)); // подписи и кольца, уже умноженные на прозрачность
    return (k + o * (1 - k.a)) * (1 - fix.y);
}
// Желе: content — сетка сдвигов (точки окна), tex — готовая картинка окна.
float4 warp(V v) : SV_Target {
    float2 q = v.uv;
    [unroll] for (int i = 0; i < 4; i++) q = v.uv - content.SampleLevel(lin, q, 0).rg * win.zw;
    return any(q < 0) || any(q > 1) ? 0 : tex.SampleLevel(lin, q, 0);
}
