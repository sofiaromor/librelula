from io import BytesIO
from typing import cast
from urllib.parse import urlsplit
from urllib.request import HTTPRedirectHandler, Request, build_opener

from PIL import Image, ImageOps

MAX_BYTES = 8 * 1024 * 1024
COVER_DOMAINS = ('casadellibro.com', 'penguinlibros.com', 'penguinrandomhouse.com', 'planetadelibros.com', 'nocturnaediciones.com')


def trusted_cover(url):
    parsed = urlsplit(url)
    host = parsed.hostname or ''
    return (parsed.scheme == 'https' and not parsed.username and not parsed.password
            and parsed.port in (None, 443)
            and any(host == domain or host.endswith('.' + domain) for domain in COVER_DOMAINS))


class CoverRedirects(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if not trusted_cover(newurl):
            raise ValueError('Redirección a un dominio de portadas no permitido')
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def cover_color(data):
    with Image.open(BytesIO(data), formats=('JPEG', 'PNG', 'WEBP')) as image:
        if image.width * image.height > 20_000_000:
            raise ValueError('Portada demasiado grande')
        image = ImageOps.exif_transpose(image)
        width, height = image.size
        if width < 300 or height < 400 or not 0.42 <= width / height <= 0.90:
            raise ValueError('Resolución o proporción no apta para cubierta frontal')
        image.thumbnail((96, 96))
        pixels_rgba = cast(tuple[tuple[int, int, int, int], ...], image.convert('RGBA').get_flattened_data())
        samples = [(r, g, b) for r, g, b, alpha in pixels_rgba if alpha >= 220]
    if not samples:
        raise ValueError('Portada sin píxeles opacos')
    chromatic = [rgb for rgb in samples if max(rgb) - min(rgb) >= 35 and max(rgb) >= 65]
    pixels = chromatic if len(chromatic) >= len(samples) * 0.04 else samples
    buckets = {}
    for rgb in pixels:
        buckets.setdefault(tuple(channel // 40 for channel in rgb), []).append(rgb)
    dominant = max(buckets.values(), key=len)
    rgb = [sum(channel) / len(dominant) for channel in zip(*dominant)]
    luma = sum(channel * weight for channel, weight in zip(rgb, (0.2126, 0.7152, 0.0722)))
    scale = min(1, 115 / max(1, luma))
    return '#' + ''.join(f'{round(channel * scale):02X}' for channel in rgb)


def download_cover_color(url):
    if not trusted_cover(url):
        raise ValueError('Dominio de portada no admitido para descarga automática')
    with build_opener(CoverRedirects()).open(Request(url, headers={'User-Agent': 'LibreLula catalog cover validator/1.0'}), timeout=12) as response:
        if response.headers.get_content_maintype() != 'image':
            raise ValueError('La URL no devolvió una imagen')
        data = response.read(MAX_BYTES + 1)
    if len(data) > MAX_BYTES:
        raise ValueError('Portada supera el límite de descarga')
    return cover_color(data)
