"""Avisa de las portadas que son una foto del libro sobre fondo claro.

Sin un recorte verificado, el modelo 3D mostraría el fondo como parte del libro.
No calcula esquinas ni modifica el JSON: lista los ISBN que faltan por preparar en
frontend/src/lib/productPhotoCrops.js (véase docs/painted-edges.md).

Uso: python scripts/revisar_fotos_producto.py salidas/librelula_import.json
"""
import io
import json
import re
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image

LIB = Path(__file__).resolve().parents[3] / "frontend/src/lib"
CROP_FILES = ("paintedEdgePresets.js", "productPhotoCrops.js")


def has_light_background(image):
    """Las cuatro franjas del borde son claras y neutras, como un fondo de estudio."""
    image = image.convert("RGB").resize((100, 150))
    strips = ((0, 0, 100, 2), (0, 148, 100, 150), (0, 0, 2, 150), (98, 0, 100, 150))
    for box in strips:
        strip = image.crop(box)
        raw = strip.tobytes()
        pixels = [raw[i:i + 3] for i in range(0, len(raw), 3)]
        light = sum(min(p) >= 215 and max(p) - min(p) < 16 for p in pixels)
        if light < len(pixels) * .8:
            return False
    return True


def prepared_isbns(lib=LIB):
    text = "".join((lib / name).read_text(encoding="utf-8") for name in CROP_FILES)
    return set(re.findall(r'"(97[89]\d{10})"', text))


def needs_crop(item, prepared):
    cover = str(item.get("cover") or "")
    if not cover.startswith("https://") or str(item.get("isbn") or "") in prepared:
        return False
    request = urllib.request.Request(cover, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(request, timeout=20) as response:
        return has_light_background(Image.open(io.BytesIO(response.read())))


def main(path):
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    items = data if isinstance(data, list) else data.get("books") or data.get("items") or []
    prepared = prepared_isbns()

    def check(item):
        try:
            return item, needs_crop(item, prepared), None
        except (OSError, ValueError) as error:
            return item, False, error

    with ThreadPoolExecutor(8) as pool:
        results = list(pool.map(check, items))
    for item, pending, error in results:
        if pending or error:
            state = f"no se pudo revisar ({error})" if error else "revisar foto"
            print(f"{item.get('isbn')}  {item.get('title')}: {state}")
    print(f"{sum(p for _, p, _ in results)} fotos por revisar de {len(items)}. "
          "Las portadas planas de fondo blanco no necesitan recorte.")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
