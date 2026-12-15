#version 460
// Hero sigil: baked PBR maps lit by the rift core light, with burn-in and
// burn-out driven by the erosion mask in ORM.A.
layout(push_constant) uniform Push {
    vec4 rect;
    vec2 heroPx;
    float rotation;
    float frame;
    vec4 erosion;    // x threshold, y burn band width, z burn-front gain, w opacity
    vec4 lightColor; // rgb radiance, a ambient
    vec4 lightPos;   // xy hero px, z height towards the viewer (px), w falloff range (px)
    vec4 burnColor;  // rgb radiance of the burn front, a emissive gain
} pc;

layout(binding = 0) uniform sampler2D texAlbedo;    // premultiplied rgb, a = coverage
layout(binding = 1) uniform sampler2D texNormal;    // BC5, OpenGL Y-up tangent space
layout(binding = 2) uniform sampler2D texOrm;       // R AO, G roughness, B curvature, A erosion
layout(binding = 3) uniform sampler2D texEmissive;  // BC6H, premultiplied
layout(binding = 4) uniform sampler2D texThickness; // BC4

layout(location = 0) in vec2 vUv;
layout(location = 1) in vec2 vWorld;

layout(location = 0) out vec4 outColor;

void main() {
    vec4 albedo = texture(texAlbedo, vUv);
    float cover = albedo.a;
    if (cover < 1.0 / 255.0) discard;
    vec4 orm = texture(texOrm, vUv);

    // ORM.A: 1 at the core (burns in first, erodes last), 0 at the outer tips.
    float thr = pc.erosion.x;
    float vis = smoothstep(thr - 0.012, thr + 0.012, orm.a);
    if (vis <= 0.0) discard;
    float front = 1.0 - clamp((orm.a - thr) / max(pc.erosion.y, 1e-4), 0.0, 1.0);
    float burn = front * front * vis * pc.erosion.z;

    // OpenGL Y-up tangent normal to top-left screen space: negate ny.
    vec2 nxy = texture(texNormal, vUv).rg * 2.0 - 1.0;
    vec3 n = vec3(nxy.x, -nxy.y, sqrt(max(0.0, 1.0 - dot(nxy, nxy))));
    float s = sin(pc.rotation), c = cos(pc.rotation);
    n.xy = vec2(n.x * c - n.y * s, n.x * s + n.y * c);

    vec3 toLight = vec3(pc.lightPos.xy - vWorld, pc.lightPos.z);
    float dist = length(toLight);
    vec3 L = toLight / max(dist, 1e-3);
    vec3 V = vec3(0.0, 0.0, 1.0);
    vec3 H = normalize(L + V);
    float atten = 1.0 / (1.0 + (dist * dist) / (pc.lightPos.w * pc.lightPos.w));
    float ndl = max(dot(n, L), 0.0);
    float ndh = max(dot(n, H), 0.0);

    float rough = clamp(orm.g, 0.06, 1.0);
    float a2 = rough * rough * rough * rough;
    float denom = ndh * ndh * (a2 - 1.0) + 1.0;
    float D = a2 / (3.14159265 * denom * denom);
    // The bake is a polished metal: specular takes the surface colour.
    vec3 straight = albedo.rgb / max(cover, 1e-4);
    vec3 F0 = mix(vec3(0.04), straight, 0.85);
    vec3 F = F0 + (1.0 - F0) * pow(1.0 - max(dot(H, V), 0.0), 5.0);
    vec3 spec = F * min(D * 0.25, 8.0) * ndl;
    vec3 diffuse = straight * (1.0 - 0.85) * ndl;
    // Curvature picks out bevel edges under the ambient term.
    vec3 ambient = straight * pc.lightColor.a * (0.6 + 0.8 * orm.b);
    float thick = texture(texThickness, vUv).r;
    vec3 back = pc.lightColor.rgb * atten * (1.0 - thick) * 0.03;

    vec3 lit = ((diffuse + spec) * pc.lightColor.rgb * atten + ambient + back) * orm.r * cover;
    vec3 emissive = texture(texEmissive, vUv).rgb * pc.burnColor.a;
    vec3 rgb = (lit + emissive) * vis + pc.burnColor.rgb * burn * cover;
    outColor = vec4(rgb, cover * vis) * pc.erosion.w;
}
