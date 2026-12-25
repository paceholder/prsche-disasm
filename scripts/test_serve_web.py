import importlib.util
import tempfile
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location('serve_web', Path(__file__).with_name('serve-web.py'))
serve_web = importlib.util.module_from_spec(spec)
spec.loader.exec_module(serve_web)


class TranslatePathTest(unittest.TestCase):
    def test_percent_escapes_are_decoded(self):
        with tempfile.TemporaryDirectory() as tmp:
            game = Path(tmp).resolve()
            (game / 'FEData' / 'Controls').mkdir(parents=True)
            target = game / 'FEData' / 'Controls' / 'Two Words.txt'
            target.write_text('x')
            h = serve_web.Handler.__new__(serve_web.Handler)
            serve_web.Handler.game_dir = game
            serve_web.Handler.ui_assets_dir = None
            try:
                self.assertEqual(h.translate_path('/game/FEData/Controls/Two%20Words.txt?x=1'), str(target))
                self.assertEqual(h.translate_path('/game/FEData/Controls/Two Words.txt'), str(target))
                # traversal through an escaped dot-dot stays refused
                self.assertEqual(h.translate_path('/game/%2e%2e/secret'), '')
            finally:
                serve_web.Handler.game_dir = None


if __name__ == '__main__':
    unittest.main()
