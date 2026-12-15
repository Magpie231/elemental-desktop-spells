#version 460
// Draws the simulated dye of the 2.5D fluid grid: smoke that the rift
// injects and that the solver carries around the desktop's windows, lit by
// the rift core, plus residual heat as emissive.
layout(binding = 0) uniform sampler2D dye; // R density, G heat

layout(push_constant) uniform Push {
    vec2 heroPx;
    float densityScale;
    float heatGain;
    vec4 lightColor; // rgb radiance, a ambient
    vec4 lightPos;   // xy hero px, z height (px), w falloff range (px)
    vec4 albedo;     // rgb smoke albedo
    vec4 heatColor;  // rgb radiance per unit heat
} pc;

layout(location = 0) in vec2 vUv;
layout(location = 0) out vec4 outColor;

void main() {
    vec2 q = texture(dye, vUv).rg;
    float alpha = 1.0 - exp(-q.r * pc.densityScale);
    float heat = q.g * pc.heatGain;
    if (alpha < 1.0 / 1024.0 && heat < 1.0 / 1024.0) discard;
    vec2 world = vUv * pc.heroPx;
    vec3 toLight = vec3(pc.lightPos.xy - world, pc.lightPos.z);
    float d2 = dot(toLight, toLight);
    float atten = 1.0 / (1.0 + d2 / (pc.lightPos.w * pc.lightPos.w));
    vec3 rgb = pc.albedo.rgb * alpha * (pc.lightColor.a + pc.lightColor.rgb * atten)
             + pc.heatColor.rgb * heat;
    outColor = vec4(rgb, alpha);
}
