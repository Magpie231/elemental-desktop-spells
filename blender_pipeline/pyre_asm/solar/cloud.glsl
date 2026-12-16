struct Mote {
    vec4 state;    // xy position, life left, original life
    vec4 dynamics; // xy velocity, radius, heat/tint
    vec4 optics;   // random phase, depth, brightness, family
};
// The final MiB aliases the Water impact grid and the smoke occupancy mask.
layout(binding = 6, std430) buffer Cloud {
    Mote motes[131072];
    uint impacts[];
};
