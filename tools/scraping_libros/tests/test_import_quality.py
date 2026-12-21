import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from scripts.preparar_importacion import transformar


class ImportQualityTests(unittest.TestCase):
    def test_collection_does_not_override_title_saga_and_format_is_kept(self):
        item = transformar({'titulo': 'El segundo (La saga lunar, #2)', 'saga': 'Biblioteca de fantasía', 'saga_numero': 9, 'autora': 'Ana y Bea', 'encuadernacion': 'Tapa dura'}, 1)
        self.assertEqual((item['saga_name'], item['saga_number']), ('La saga lunar', 2))
        self.assertEqual(item['title_base'], 'El segundo')
        self.assertEqual(item['binding'], 'Tapa dura')
        self.assertEqual(item['edition'], '')
        self.assertEqual(item['author'], 'Ana y Bea')

    def test_conflicting_named_series_is_not_guessed(self):
        item = transformar({'titulo': 'El segundo (La saga lunar, #2)', 'saga': 'Otro ciclo', 'saga_numero': 3, 'autora': 'Ana'}, 1)
        self.assertFalse(item['ready'])
        self.assertFalse(item['saga_name'])

    def test_number_only_is_not_a_saga(self):
        item = transformar({'titulo': 'Relato (Libro 1)', 'saga': 'Libro', 'saga_numero': 1, 'autora': 'Ana'}, 1)
        self.assertEqual((item['saga_name'], item['saga_number']), ('', None))

    def test_editorial_review_carries_verified_cover_color_and_volume(self):
        raw = {'titulo': 'El segundo', 'isbn': '9788419680846', 'autora': 'Jay Kristoff'}
        review = {'source': 'https://example.test/edicion', 'cover': 'https://example.test/front.jpg',
                  'hero_color': '#8c7235', 'saga_name': 'El imperio del vampiro', 'saga_number': 2}
        item = transformar(raw, 1, review)
        self.assertEqual(item['cover'], review['cover'])
        self.assertEqual(item['hero_color'], '#8C7235')
        self.assertEqual((item['saga_name'], item['saga_number']), ('El imperio del vampiro', 2))
