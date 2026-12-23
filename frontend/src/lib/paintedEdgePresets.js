// Verified 2026-09-13 against the public product photographs, one ISBN at a time.
// Pixel coordinates refer to each ORIGINAL s7 photograph, not a generic mockup.
// Keep provisional artwork, box sets and photos without a visible fore-edge out.
// Public source links and the review procedure are in docs/painted-edges.md.
import { EDGE_PHOTOS, FRONT_ONLY_PHOTOS, PHOTOS_WITHOUT_ISBN } from "./productPhotoCrops.js";

const photos = [
  // ISBN, original height (width 552), front corners, fore-edge corners.
  ["9788408326472", 786, [[76,74],[424,42],[425,739],[76,700]], [[430,44],[466,51],[466,730],[430,739]]],
  ["9788408327271", 777, [[78,89],[407,64],[407,722],[78,695]], [[419,86],[471,89],[471,684],[419,707]]],
  ["9788410425811", 845, [[37,59],[433,31],[433,813],[39,770]], [[446,58],[491,60],[491,791],[446,806]]],
  ["9791387711818", 807, [[23,65],[413,24],[413,790],[23,752]], [[420,37],[513,32],[513,777],[420,777]]],
  ["9788410425569", 855, [[28,40],[476,24],[476,832],[33,792]], [[482,28],[523,41],[522,794],[482,826]]],
  ["9788418431227", 777, [[95,80],[431,57],[431,716],[95,682]], [[443,90],[479,82],[479,700],[443,704]]],
  ["9791387788698", 766, [[58,43],[437,11],[437,750],[58,699]], [[447,25],[480,24],[480,732],[447,742]]],
  ["9788427257757", 852, [[57,111],[425,92],[425,764],[57,740]], [[435,112],[483,102],[483,750],[435,759]]],
  ["9788427257627", 675, [[84,72],[422,55],[422,602],[88,555]], [[430,69],[461,69],[461,583],[430,596]]],
  ["9788410163652", 826, [[19,57],[414,14],[414,802],[19,757]], [[427,29],[521,29],[521,781],[427,783]]],
  ["9788445017210", 674, [[59,65],[380,87],[358,630],[63,547]], [[385,89],[419,80],[406,579],[370,608]]],
  ["9788410648371", 552, [[128,70],[350,39],[350,509],[128,470]], [[360,59],[395,68],[395,487],[360,503]]],
  ["9788491058090", 690, [[107,87],[409,65],[410,630],[107,597]], [[418,106],[455,109],[455,610],[418,621]]],
  ["9788408322108", 839, [[63,81],[436,46],[436,790],[64,746]], [[446,59],[479,68],[479,771],[446,781]]],
  ["9788467079517", 777, [[78,86],[407,63],[407,716],[78,686]], [[415,75],[472,96],[472,684],[415,708]]],
  ["9788401038280", 790, [[45,39],[431,63],[431,744],[45,674]], [[442,59],[491,59],[491,681],[442,710]]],
  ["9788401034367", 651, [[105,67],[402,85],[402,601],[105,546]], [[412,84],[447,79],[447,547],[412,573]]],
  ["9788427257702", 661, [[85,97],[335,66],[337,595],[85,553]], [[346,83],[403,97],[405,569],[346,589]]],
  ["9788408310129", 713, [[91,81],[410,50],[410,658],[91,623]], [[419,56],[492,69],[492,642],[419,652]]],
  ["9788410190443", 724, [[117,96],[436,62],[436,663],[117,632]], [[445,79],[487,88],[487,639],[445,650]]],
  ["9788410190603", 724, [[118,97],[437,64],[437,663],[118,632]], [[446,81],[487,91],[487,639],[446,650]]],
  ["9788410190108", 724, [[118,97],[437,64],[437,663],[118,632]], [[446,81],[487,91],[487,639],[446,650]]],
  ["9791387711269", 765, [[36,58],[402,19],[402,744],[36,706]], [[413,32],[500,29],[500,727],[413,729]]],
  ["9788410163638", 812, [[27,61],[414,20],[414,790],[27,750]], [[428,36],[521,33],[521,772],[428,774]]],
  ["9788408324294", 815, [[22,52],[435,26],[435,787],[25,733]], [[448,65],[518,61],[518,757],[448,773]]],
  ["9791387711443", 807, [[25,59],[414,19],[414,790],[25,751]], [[428,31],[518,31],[518,774],[428,776]]],
  ["9791387711894", 807, [[22,65],[407,25],[407,790],[22,751]], [[419,40],[519,42],[519,775],[419,777]]],
  ["9788408326632", 713, [[92,82],[409,50],[409,658],[92,622]], [[419,56],[463,65],[463,641],[419,651]]],
  ["9788410163645", 834, [[13,60],[411,19],[411,809],[13,767]], [[426,31],[519,35],[519,791],[426,793]]],
  ["9788410163676", 812, [[27,60],[414,20],[414,790],[27,750]], [[428,36],[521,34],[521,770],[428,774]]],
  ["9788410163669", 812, [[27,60],[414,20],[414,790],[27,750]], [[428,36],[521,34],[521,770],[428,774]]],
  ["9788410163690", 812, [[27,60],[414,20],[414,790],[27,750]], [[428,36],[521,34],[521,770],[428,774]]],
  ["9788410163683", 812, [[27,60],[414,20],[414,790],[27,750]], [[428,36],[521,34],[521,770],[428,774]]],
  ["9788410163621", 812, [[24,65],[412,23],[412,793],[24,751]], [[427,40],[517,43],[517,777],[427,779]]],
  ["9788408324706", 849, [[22,53],[436,26],[436,821],[31,761]], [[448,47],[510,53],[510,791],[448,807]]],
  ["9791387871185", 690, [[108,89],[407,56],[407,630],[108,599]], [[418,68],[455,80],[455,610],[418,619]]],
  ["9788408304012", 794, [[54,62],[423,32],[423,752],[57,704]], [[436,49],[495,49],[495,724],[436,737]]],
  ["9788408292678", 794, [[54,62],[423,32],[423,752],[57,704]], [[436,49],[485,49],[485,724],[436,737]]],
  ["9788408290964", 794, [[54,34],[423,4],[423,752],[57,704]], [[436,17],[488,18],[488,723],[436,737]]],
  ["9788408285298", 750, [[54,46],[423,15],[423,736],[57,685]], [[437,31],[488,29],[488,714],[437,724]]],
];

function photoUrls(isbn) {
  const suffix = isbn.slice(-2);
  const host = `https://imagessl${isbn.slice(-1)}.casadellibro.com/a/l`;
  return [`${host}/s5/${suffix}/${isbn}.webp`, `${host}/s7/${suffix}/${isbn}.webp`];
}

function casaDelLibroPreset([isbn, height, front, edge]) {
  const [thumbnail, original] = photoUrls(isbn);
  const normalized = (points) => points.map(([x, y]) => [x / 552, y / height]);
  return {
    isbn,
    cover_urls: [thumbnail, original],
    product_image_url: original,
    image_gallery: [thumbnail, original],
    front_quad: normalized(front),
    fore_edge_quad: edge ? normalized(edge) : null,
  };
}

export const VERIFIED_PAINTED_EDGE_PRESETS = [...photos, ...EDGE_PHOTOS].map(casaDelLibroPreset);

// Portada recortada, sin canto pintado.
export const VERIFIED_FRONT_PRESETS = FRONT_ONLY_PHOTOS.map(casaDelLibroPreset);

const PRESETS_WITHOUT_ISBN = PHOTOS_WITHOUT_ISBN.map(({ url, width, height, front, edge }) => {
  const normalized = (points) => points.map(([x, y]) => [x / width, y / height]);
  return {
    isbn: "",
    cover_urls: [url],
    product_image_url: url,
    image_gallery: [url],
    front_quad: normalized(front),
    fore_edge_quad: edge ? normalized(edge) : null,
  };
});

// Preserve the already approved treatment unchanged.
VERIFIED_PAINTED_EDGE_PRESETS.push({
  isbn: "9791388108112",
  cover_urls: photoUrls("9791388108112"),
  product_image_url: photoUrls("9791388108112")[1],
  image_gallery: photoUrls("9791388108112"),
  front_quad: [[.252,.148],[.685,.129],[.686,.874],[.252,.846]],
  fore_edge_quad: [[.700,.148],[.750,.148],[.750,.855],[.700,.856]],
});

// Estas dos fichas se identificaron por el campo técnico «Encuadernación
// especial» de Casa del Libro, no por el título ni la sinopsis. Las esquinas
// separan la cubierta del lateral pintado y dejan fuera el fondo blanco.
VERIFIED_PAINTED_EDGE_PRESETS.push({
  isbn: "9791387901813",
  cover_urls: photoUrls("9791387901813"),
  product_image_url: photoUrls("9791387901813")[1],
  image_gallery: photoUrls("9791387901813"),
  front_quad: [[.1884,.1506],[.77899,.0833],[.77899,.8947],[.1884,.8830]],
  fore_edge_quad: [[.7862,.0994],[.8822,.0994],[.8822,.9254],[.7862,.9327]],
});

VERIFIED_PAINTED_EDGE_PRESETS.push({
  isbn: "9788410399341",
  cover_urls: photoUrls("9788410399341"),
  product_image_url: photoUrls("9788410399341")[1],
  image_gallery: photoUrls("9788410399341"),
  front_quad: [[.1377,.0862],[.78986,.0374],[.78986,.9497],[.1377,.9095]],
  fore_edge_quad: [[.7989,.0675],[.8478,.0761],[.8478,.9310],[.7989,.9425]],
});

const withIsbn = [...VERIFIED_PAINTED_EDGE_PRESETS, ...VERIFIED_FRONT_PRESETS];
const byIsbn = new Map(withIsbn.map((preset) => [preset.isbn, preset]));
const byCover = new Map([...withIsbn, ...PRESETS_WITHOUT_ISBN].flatMap((preset) => preset.cover_urls.map((url) => [url, preset])));

export function verifiedPaintedEdgePreset(isbn, cover) {
  const preset = byIsbn.get(String(isbn || "").replace(/[^0-9X]/gi, ""));
  if (preset?.cover_urls.includes(cover)) return preset;
  const byPhoto = byCover.get(cover);
  return byPhoto && !byPhoto.isbn ? byPhoto : null;
}

export function verifiedOriginalImage(cover) {
  return byCover.get(cover)?.product_image_url || cover;
}
