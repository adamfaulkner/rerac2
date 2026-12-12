"""Regression checks for the player package's extraction and persistence."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from unittest.mock import patch


sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'packaging/portmaster'))
import disc_setup


def write_data(path):
    path.mkdir(parents=True)
    for name in ('RC2.HDR', 'SCUS_972.68', 'SYSTEM.CNF'):
        (path / name).touch()
    (path / 'G').mkdir()
    (path / 'G/MISC.WAD').touch()
    (path / 'G/LEVEL0.WAD').touch()
    (path / 'extract-info.json').write_text(json.dumps({
        'game': 'rac2', 'disc': 'SCUS_972.68', 'data_format': 1,
    }))


class DiscSetupTests(unittest.TestCase):
    def setUp(self):
        temp = self.enterContext(tempfile.TemporaryDirectory())
        self.port = Path(temp) / 'rerac2'
        self.state = Path(temp) / 'rerac2-user'
        self.port.mkdir()
        self.state.mkdir()
        self.fd = os.open(self.state, os.O_DIRECTORY | os.O_RDONLY)
        self.addCleanup(os.close, self.fd)
        self.messages = []
        self.enterContext(patch.object(disc_setup, 'DATA_BYTES', 0))
        self.enterContext(patch.object(disc_setup, 'HEADROOM', 0))
        self.enterContext(patch.object(disc_setup, 'flush_card'))
        self.extractor = self.enterContext(patch.object(disc_setup, 'run_extractor', side_effect=self.extract))

    def prepare(self):
        return disc_setup.prepare_data(self.port, self.state, self.messages.append, self.fd)

    def extract(self, _executable, args, _notify, _lock_fd):
        if args[0] == 'identify':
            return {'supported': True, 'version': '2.00'}
        if args[0] == 'extract':
            write_data(args[4])

    def add_disc(self):
        inbox = self.state / 'disc'
        inbox.mkdir(exist_ok=True)
        iso = inbox / 'Owned Disc.ISO'
        iso.write_bytes(b'synthetic test input')
        return iso

    def test_install_and_reinstall_preserve_data_and_player_files(self):
        iso = self.add_disc()
        data = self.prepare()
        (self.state / 'memcard').mkdir()
        (self.state / 'memcard/save0.bin').write_bytes(b'save')
        (self.state / 'settings.toml').write_text('setting = 1\n')
        iso.unlink()
        shutil.rmtree(self.port)
        self.port.mkdir()
        self.extractor.reset_mock()
        self.assertEqual(self.prepare(), data)
        self.extractor.assert_not_called()
        self.assertEqual((self.state / 'memcard/save0.bin').read_bytes(), b'save')
        self.assertEqual((self.state / 'settings.toml').read_text(), 'setting = 1\n')

    def test_interrupted_verification_keeps_existing_data_and_retries(self):
        self.add_disc()
        data = self.state / 'data'
        data.mkdir()
        (data / 'failed-extraction').touch()

        def interrupted(*args):
            if args[1][0] == 'verify':
                raise KeyboardInterrupt
            return self.extract(*args)

        self.extractor.side_effect = interrupted
        with self.assertRaises(KeyboardInterrupt):
            self.prepare()
        self.assertTrue((data / 'failed-extraction').is_file())
        self.assertFalse((self.state / '.rerac2-setup').exists())

        staging = self.state / '.rerac2-setup'
        (staging / 'data').mkdir(parents=True)
        (staging / '.owned-by-rerac2').touch()
        (staging / 'data/part').touch()
        self.extractor.side_effect = self.extract
        self.assertEqual(self.prepare(), data)
        self.assertTrue((self.state / 'previous-data/failed-extraction').is_file())
        self.assertFalse(staging.exists())

    def test_legacy_import_copies_data_and_preserves_existing_destination_settings(self):
        write_data(self.port / 'data')
        (self.port / 'memcard').mkdir()
        (self.port / 'memcard/save0.bin').write_bytes(b'legacy')
        (self.port / 'settings.toml').write_text('legacy = true\n')
        (self.state / 'settings.toml').write_text('current = true\n')
        self.assertEqual(self.prepare(), self.state / 'data')
        self.assertTrue((self.port / 'data/RC2.HDR').is_file())
        self.assertEqual((self.state / 'memcard/save0.bin').read_bytes(), b'legacy')
        self.assertEqual((self.state / 'settings.toml').read_text(), 'current = true\n')

    def test_missing_and_ambiguous_iso(self):
        with self.assertRaisesRegex(RuntimeError, 'Copy your ISO'):
            self.prepare()
        self.add_disc().with_name('Another.iso').touch()
        with self.assertRaisesRegex(RuntimeError, 'Leave only one ISO'):
            self.prepare()
        self.extractor.assert_not_called()

    def test_unknown_staging_is_preserved(self):
        self.add_disc()
        staging = self.state / '.rerac2-setup'
        staging.mkdir()
        (staging / 'other-file').touch()
        with self.assertRaises(OSError):
            self.prepare()
        self.assertTrue((staging / 'other-file').is_file())

    def test_partially_overlaid_package_detected_even_if_size_is_unchanged(self):
        files = {}
        for name in ('engine/rerac2', 'engine/rerac2-extract', 'runtime/disc_setup.py', 'runtime/run-port.py'):
            path = self.port / name
            path.parent.mkdir(exist_ok=True)
            path.write_bytes(b'expected')
            files[name] = {'size': 8, 'sha256': hashlib.sha256(b'expected').hexdigest()}
        disc_setup.verify_package(self.port, self.state, files)
        (self.port / 'engine/rerac2').write_bytes(b'damaged!')
        with self.assertRaisesRegex(RuntimeError, 'Reinstall rerac2.zip'):
            disc_setup.verify_package(self.port, self.state, files)


if __name__ == '__main__':
    unittest.main()
