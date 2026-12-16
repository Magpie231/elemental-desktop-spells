// Fixed world coordinates on the foreshortened surface. A 512 x 320 grid
// covers the full width, extending past the horizon and near edge.
const vec2 lakeCorner = vec2(0., 480.);
const vec2 lakeSpan = vec2(1280., 800. / 3.);
float waterfall(float x) {
    return 560. + 7. * cos(x * .027) - 3. * sin(.093 * x);
}
