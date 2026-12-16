#version 460
// 01_fire: the simulated soot and heat of the 2.5D fluid grid. Charcoal
// smoke lit by the flame, and the heat field shown through the Planckian
// blackbody LUT so a cooling plume runs from amber through crimson to soot.
layout(binding = 0) uniform sampler2D dye;       // R density, G heat
layout(binding = 1) uniform sampler2D blackbody; // 256x4, 800 K .. 6500 K

layout(push_constant) uniform Push {
    vec2 heroPx;
    float densityScale;
    float heatGain;   // normalised temperature per unit heat
    vec4 lightColor;  // rgb radiance, a ambient
    vec4 lightPos;    // xy hero px, z height (px), w falloff range (px)
    vec4 albedo;      // rgb soot albedo
    vec4 heatColor;   // x: highest normalised temperature the heat field reaches, y: emission gain
} pc;

layout(location = 0) in vec2 vUv;
layout(location = 0) out vec4 outColor;

void main() {
    vec2 q = texture(dye, vUv).rg;
    float alpha = 1.0 - exp(-q.r * pc.densityScale);
    float heat = q.g;
    if (alpha < 1.0 / 1024.0 && heat < 1.0 / 1024.0) discard;
    vec2 world = vUv * pc.heroPx;
    vec3 toLight = vec3(pc.lightPos.xy - world, pc.lightPos.z);
    float d2 = dot(toLight, toLight);
    float atten = 1.0 / (1.0 + d2 / (pc.lightPos.w * pc.lightPos.w));
    float t = min(heat * pc.heatGain, pc.heatColor.x);
    vec3 glow = textureLod(blackbody, vec2((0.5 + 255.0 * t) / 256.0, 0.5), 0.0).rgb
              * (1.0 - exp(-heat * 3.0)) * pc.heatColor.y;
    vec3 rgb = pc.albedo.rgb * alpha * (pc.lightColor.a + pc.lightColor.rgb * atten) + glow;
    outColor = vec4(rgb, alpha);
}
