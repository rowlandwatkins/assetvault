#!/usr/bin/env python3
"""Offline regression checks for the reviewed guide and vocabulary assets."""
import ast
import hashlib
import importlib.util
import json
from pathlib import Path
import runpy
import struct
import sys
import unittest
import urllib.parse
import zipfile

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
PROVENANCE = ROOT / 'assets/guide/provenance'
SPEC = importlib.util.spec_from_file_location('guide_inventory', PROVENANCE / 'build-guide-inventory.py')
INVENTORY = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(INVENTORY)


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load(name):
    return json.loads((PROVENANCE / name).read_text(encoding='utf-8'))


class GuideProvenanceTests(unittest.TestCase):
    def test_every_guide_jpeg_matches_the_reviewed_inventory(self):
        records = load('guide-inventory.json')['files']
        self.assertEqual(len(records), 26)
        expected = {record['file'] for record in records}
        actual = {str(path.relative_to(ROOT)) for path in (ROOT / 'assets/guide').glob('*.jpg')}
        self.assertEqual(actual, expected)
        for record in records:
            path = ROOT / record['file']
            data = path.read_bytes()
            self.assertEqual(sha256(path), record['sha256'], path)
            self.assertEqual(len(data), record['bytes'], path)
            self.assertEqual(list(INVENTORY.jpeg_size(data)), record['dimensions'], path)
            self.assertEqual(record['dimensions'], [900, 600], path)

    def test_capture_hashes_match_the_complete_inventory(self):
        inventory = {record['file']: record['sha256'] for record in load('guide-inventory.json')['files']}
        captures = load('capture-manifest.json')['captures']
        self.assertEqual(len(captures), 26)
        self.assertEqual({record['file'] for record in captures}, set(inventory))
        for record in captures:
            self.assertEqual(inventory[record['file']], record['jpeg_sha256'], record['file'])
            self.assertIn(record['capture_dimensions'], ([2400, 1600], [2400, 1602]))
            self.assertRegex(record['capture_png_sha256'], r'^[0-9a-f]{64}$')

    def test_mock_catalogue_is_fictional_loopback_and_complete(self):
        catalogue = load('mock-catalogue.json')
        self.assertEqual(len(catalogue['models']), 16)
        self.assertEqual(len(catalogue['images']), 34)
        media = PROVENANCE / 'media'
        self.assertEqual(len(list(media.glob('*.png'))), 34)
        urls = [image['url'] for image in catalogue['images']]
        for model in catalogue['models']:
            self.assertRegex(model['creator']['username'], r'^[a-z]+_lab$')
            for version in model['modelVersions']:
                urls.extend(image['url'] for image in version['images'])
        for raw in urls:
            parsed = urllib.parse.urlsplit(raw)
            self.assertEqual(parsed.scheme, 'http', raw)
            self.assertEqual(parsed.hostname, '127.0.0.1', raw)
            self.assertEqual(parsed.port, 8765, raw)
            self.assertIsNone(parsed.username, raw)
            self.assertIsNone(parsed.password, raw)
            self.assertEqual(parsed.query, '', raw)
            self.assertEqual(parsed.fragment, '', raw)
            self.assertTrue(parsed.path.startswith('/media/'), raw)
            self.assertTrue((media / Path(parsed.path).name).is_file(), raw)

    def test_original_examples_match_hashes_and_zip_entries(self):
        records = load('examples-manifest.json')['files']
        self.assertEqual(len(records), 20)
        directory = PROVENANCE / 'examples'
        self.assertEqual({path.name for path in directory.iterdir()}, {record['file'] for record in records})
        for record in records:
            path = directory / record['file']
            self.assertFalse(path.is_symlink(), path)
            self.assertEqual(path.stat().st_size, record['bytes'], path)
            self.assertEqual(sha256(path), record['sha256'], path)
            if record['file'] == '19-pyramid.3mf':
                with zipfile.ZipFile(path) as archive:
                    entries = {name: hashlib.sha256(archive.read(name)).hexdigest() for name in archive.namelist()}
                self.assertEqual(entries, record['entries'])

    def test_original_vocabulary_and_embedding_header(self):
        labels = ROOT / 'assets/tags/labels.txt'
        binary = ROOT / 'assets/tags/labels.bin'
        self.assertEqual(sha256(labels), '040ce6ce911aa1999e000c337671f9ec937893e17ae0f6e0940ad26d4e3954c4')
        self.assertEqual(sha256(binary), 'e3d472f0e086002effc45280dec762795134f416893dcab5c1017b2c3f1a7d7a')
        lines = [line for line in labels.read_text(encoding='utf-8').splitlines() if line.strip() and not line.lstrip().startswith('#')]
        self.assertEqual(len(lines), 140)
        data = binary.read_bytes()
        self.assertEqual(data[:4], b'VLBL')
        self.assertEqual(struct.unpack('<HI', data[4:10]), (768, 140))

    def test_siglip_export_evidence(self):
        manifest = json.loads((ROOT / 'docs/siglip-onnx/export-manifest.json').read_text())
        self.assertEqual(
            manifest['files']['vision_model_fp16.onnx']['sha256'],
            'bab6ac4d32c1da472082108f60ff75300286d29b881b3d881293da69bfdbaca3',
        )
        self.assertEqual(
            manifest['files']['text_model_int8.onnx']['sha256'],
            '5e04f74aee07774d7898366174d8bc90b49e99e9d4970fa0046ce1828a78e16d',
        )
        producer = runpy.run_path(str(ROOT / 'scripts/update-manifest.py'))
        self.assertEqual(
            producer['MODELS']['vision_model_fp16.onnx'],
            manifest['files']['vision_model_fp16.onnx']['sha256'],
        )
        for report in ('validation.json', 'validation-macos.json'):
            validation = json.loads((ROOT / 'docs/siglip-onnx' / report).read_text())
            self.assertTrue(validation['labels_deterministic'], report)
            comparison = validation['labels_cross_platform']
            self.assertGreaterEqual(comparison['cosine_min'], 0.998, report)
            self.assertLessEqual(comparison['max_abs_max'], 0.01, report)
            self.assertLessEqual(comparison['relative_l2_max'], 0.06, report)
        reproducibility = json.loads((ROOT / 'docs/siglip-onnx/reproducibility.json').read_text())
        self.assertTrue(reproducibility['model_files_byte_identical_across_repeated_exports_and_platforms'])
        self.assertTrue(reproducibility['labels_bin']['same_platform_regeneration_deterministic'])
        pins = json.loads((ROOT / 'docs/siglip-onnx/source-pins.json').read_text())
        self.assertEqual(pins['assetvault_export']['vision_sha256'], manifest['files']['vision_model_fp16.onnx']['sha256'])
        self.assertEqual(pins['assetvault_export']['text_sha256'], manifest['files']['text_model_int8.onnx']['sha256'])
        self.assertEqual(pins['wd_model']['selected_tags_sha256'], sha256(ROOT / 'assets/tags/danbooru_tags.csv'))
        self.assertEqual(pins['google_model']['card_sha256'], sha256(ROOT / 'docs/siglip-onnx/canonical-README.md'))
        source_notices = ROOT / 'docs/siglip-onnx/big-vision-source-notices.txt'
        self.assertEqual(pins['big_vision_source']['evidence_sha256'], sha256(source_notices))
        self.assertFalse(pins['big_vision_source']['notice_file_present'])
        source_notice_text = source_notices.read_text(encoding='utf-8')
        self.assertIn('Copyright 2024 Big Vision Authors', source_notice_text)
        self.assertIn('Copyright 2022 Big Vision Authors', source_notice_text)
        wd_card = ROOT / 'docs/siglip-onnx/wd-README.md'
        self.assertEqual(pins['wd_model']['card_sha256'], sha256(wd_card))
        self.assertIn('license: apache-2.0', wd_card.read_text(encoding='utf-8'))
        self.assertIn('docs/siglip-onnx/wd-README.md whitespace=-trailing-space',
                      (ROOT / '.gitattributes').read_text(encoding='utf-8'))
        self.assertIsNone(pins['wd_model']['training_dataset_release'])
        self.assertFalse(pins['wd_model']['public_downstream_confirmation_found'])
        terms_path = ROOT / 'docs/siglip-onnx/danbooru-terms.erb'
        terms = terms_path.read_text(encoding='utf-8')
        self.assertEqual(pins['danbooru_terms']['sha256'], sha256(terms_path))
        self.assertEqual(pins['danbooru_terms']['current_master_sha256'], pins['danbooru_terms']['sha256'])
        self.assertTrue(pins['danbooru_terms']['current_master_identical'])
        self.assertIn('By submitting Content to the Site, you grant', terms)
        self.assertIn('transferable, and sublicensable', terms)
        self.assertEqual(pins['current_distribution_review_sha256'], sha256(ROOT / 'docs/distribution-review-2026-12-23.md'))
        self.assertEqual(pins['current_model_review_sha256'], sha256(ROOT / 'docs/siglip-onnx/review-2026-12-23.md'))
        recipient_notice = (ROOT / 'assets/tags/README.md').read_text(encoding='utf-8')
        for required in ('Modification notice — 2026-12-22', 'Copyright 2024 Big Vision Authors',
                         'Copyright 2022 Big Vision Authors', '../SOURCE-OFFER.md',
                         '../THIRD_PARTY_NOTICES.txt', 'docs/siglip-onnx/review-2026-12-23.md'):
            self.assertIn(required, recipient_notice)
        self.assertNotIn('](../../docs/', recipient_notice)
        aggregated_notice = (ROOT / 'assets/notices/TAG_MODELS.txt').read_text(encoding='utf-8')
        self.assertIn('MODIFICATION NOTICE — 2026-12-22', aggregated_notice)
        self.assertIn('Copyright 2024 Big Vision Authors', aggregated_notice)
        self.assertIn('Copyright 2022 Big Vision Authors', aggregated_notice)
        self.assertIn('uploader grants Danbooru', aggregated_notice)
        self.assertTrue((ROOT / 'docs/siglip-onnx/review-2026-12-22.md').is_file())
        self.assertFalse(pins['jaxcv']['training_code_distributed'])
        vision = ROOT / 'assets/tags/vision_model_fp16.onnx'
        if vision.exists():
            self.assertEqual(
                sha256(vision),
                'bab6ac4d32c1da472082108f60ff75300286d29b881b3d881293da69bfdbaca3',
            )

    def test_provenance_python_sources_parse(self):
        paths = list(PROVENANCE.glob('*.py')) + [
            ROOT / 'scripts/build-land-data.py',
            ROOT / 'scripts/test-build-land-data.py',
            ROOT / 'scripts/package-notices.py',
            ROOT / 'scripts/package-playback-source.py',
            ROOT / 'scripts/package-macos-source.py',
            ROOT / 'scripts/export-siglip-onnx.py',
            ROOT / 'scripts/validate-siglip-export.py',
            ROOT / 'scripts/test-webli-review.py',
            ROOT / 'scripts/update-manifest.py',
            ROOT / 'scripts/test-update-manifest.py',
        ]
        for path in paths:
            # Windows and macOS source archives intentionally carry different
            # platform packagers; every shared input above remains mandatory.
            if not path.exists() and path.name in {
                'package-playback-source.py', 'package-macos-source.py'
            }:
                continue
            self.assertTrue(path.is_file(), path)
            ast.parse(path.read_text(encoding='utf-8'), filename=str(path))


if __name__ == '__main__':
    unittest.main()
