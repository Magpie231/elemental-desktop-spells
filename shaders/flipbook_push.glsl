// Push constants shared by sprite.vert, particles.vert and flipbook_6way.frag.
layout(push_constant) uniform Push {
    vec4 rect;       // centre xy and half-size xy, hero px (sprite.vert only)
    vec2 heroPx;
    float rotation;  // radians (sprite.vert only)
    float frame;     // continuous frame index (sprite.vert only)
    vec4 atlas;      // cols, rows, tile_px, gutter_px
    vec4 params;     // frame_count, mv_max_displacement_px, opacity, emissive gain
    vec4 lightColor; // rgb radiance of the rift core light, a = ambient
    vec4 lightPos;   // xy hero px, z height towards the viewer (px), w falloff range (px)
    vec4 albedo;     // rgb base albedo of the volume
} pc;
