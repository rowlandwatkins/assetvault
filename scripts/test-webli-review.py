#!/usr/bin/env python3
"""Offline checks for the Google/WebLI evidence packet and its open gates."""
import hashlib
import json
from pathlib import Path
import re
import tomllib
import unittest
import xml.etree.ElementTree as ET
from html.parser import HTMLParser
import zipfile

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / 'docs/siglip-onnx'
SOURCES = EVIDENCE / 'webli-review-sources'
PACKET = EVIDENCE / 'webli-qualified-review-packet-2026-12-23.md'


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load(path):
    return json.loads(path.read_text(encoding='utf-8'))


class TextExtract(HTMLParser):
    def __init__(self):
        super().__init__()
        self.parts = []

    def handle_data(self, data):
        self.parts.append(data)


def source_text(path):
    raw = path.read_text(encoding='utf-8')
    if path.suffix == '.html':
        parser = TextExtract()
        parser.feed(raw)
        raw = ' '.join(parser.parts)
    return ' '.join(raw.split())


class WebliReviewTests(unittest.TestCase):
    def test_manifest_is_complete_and_byte_pinned(self):
        manifest = load(SOURCES / 'manifest.json')
        records = manifest['sources']
        self.assertEqual(len(records), 16)
        self.assertEqual(len({record['file'] for record in records}), len(records))
        expected = {record['file'] for record in records} | {'manifest.json'}
        actual = {path.name for path in SOURCES.iterdir() if path.is_file()}
        self.assertEqual(actual, expected)
        for record in records:
            path = SOURCES / record['file']
            self.assertTrue(path.is_file(), path)
            self.assertEqual(path.stat().st_size, record['bytes'], path)
            self.assertEqual(sha256(path), record['sha256'], path)
            self.assertTrue(record['url'].startswith('https://'), record['url'])
            self.assertEqual(record['retrieved'], '2026-12-23')

    def test_primary_source_passages_and_japan_container(self):
        us = (SOURCES / 'us-17-usc-107.html').read_text(encoding='utf-8')
        self.assertIn('purpose and character of the use', us)
        self.assertIn('effect of the use upon the potential market', us)
        fair_use = (SOURCES / 'us-copyright-office-fair-use.html').read_text(encoding='utf-8')
        self.assertIn('U.S. Copyright Office Fair Use Index', fair_use)
        article3 = (SOURCES / 'eu-2019-790-article-3.html').read_text(encoding='utf-8')
        self.assertIn('research organisations and cultural heritage institutions', article3)
        self.assertIn('scientific research', article3)
        article4 = (SOURCES / 'eu-2019-790-article-4.html').read_text(encoding='utf-8')
        self.assertIn('text and data mining', article4)
        self.assertIn('expressly reserved by their rightholders', article4)
        uk = (SOURCES / 'uk-cdpa-29a.html').read_text(encoding='utf-8')
        self.assertIn('non-commercial purpose', uk)
        self.assertIn('sufficient acknowledgement', uk)
        self.assertIn('transferred to any other person', uk)

        xml_path = SOURCES / 'japan-copyright-act.xml'
        root = ET.parse(xml_path).getroot()
        articles = [article for article in root.iter('Article') if article.attrib.get('Num') == '30_4']
        self.assertEqual(len(articles), 1)
        text = ' '.join(''.join(articles[0].itertext()).split())
        self.assertIn('第三十条の四', text)
        self.assertIn('情報解析', text)
        self.assertIn('不当に害することとなる場合', text)
        with zipfile.ZipFile(SOURCES / 'japan-copyright-act-html.zip') as archive:
            self.assertEqual(archive.namelist(), ['345AC0000000048_20260624_508AC0000000048.html'])
            inner = archive.read(archive.namelist()[0])
        self.assertEqual(inner, (SOURCES / 'japan-copyright-act.html').read_bytes())
        metadata = load(SOURCES / 'japan-law-metadata.json')['result']['law_data']
        self.assertEqual(metadata['EnforcementDate'], '2026-06-24')
        self.assertIn('638417_1', metadata['FilePath'])
        pali = (SOURCES / 'pali-webli-paper.html').read_text(encoding='utf-8')
        self.assertIn('PaLI: A Jointly-Scaled Multilingual', pali)
        self.assertIn('WebLI Datasheet', pali)
        self.assertEqual((SOURCES / 'pali-webli-paper.html').read_bytes(),
                         (EVIDENCE / 'webli-paper.html').read_bytes())
        siglip2 = (SOURCES / 'siglip2-paper.html').read_text(encoding='utf-8')
        self.assertIn('SigLIP 2: Multilingual Vision-Language Encoders', siglip2)
        self.assertIn('10 billion images and 12 billion alt-texts', siglip2)
        self.assertIn('109 languages', siglip2)
        self.assertIn('License: CC BY 4.0', siglip2)
        abstract = (SOURCES / 'siglip2-abs.html').read_text(encoding='utf-8')
        self.assertIn('arXiv:2502.14786v1', abstract)
        self.assertIn('Submitted on 20 Feb 2025', abstract)

    def test_packet_preserves_scope_and_open_approval(self):
        text = PACKET.read_text(encoding='utf-8')
        flat = ' '.join(text.split())
        for required in (
            'Status: HOLD', 'Maintainer disposition', 'keep all current components',
            'No target jurisdiction', 'Not recorded',
            'No legal clearance or release approval is granted',
            'sole developer/reviewer/contact', 'unused historical draft',
            'Section 2', 'Section 3', 'Section 4',
            'bab6ac4d32c1da472082108f60ff75300286d29b881b3d881293da69bfdbaca3',
            '5e04f74aee07774d7898366174d8bc90b49e99e9d4970fa0046ce1828a78e16d',
            '175e7c3bda1de44a747713629b9ef613258ef2fca202438e70ad611b4a014169',
            'webli-review-sources/manifest.json', 'maintainer authorship is an',
            'siglip2-paper.html', 'pali-webli-paper.html', 'exact WebLI snapshot',
            'webli-evidence-extract.json', 'webli-external-review-request-2026-12-23.md',
            '2021–2022', 'CLIP the Bias', 'No Filter',
        ):
            self.assertIn(required, flat)
        self.assertNotIn('co-authored', text.lower())
        for target in re.findall(r'\[[^]]*\]\(([^)]+)\)', text):
            if '://' in target or target.startswith('#'):
                continue
            self.assertTrue((PACKET.parent / target.split('#')[0]).exists(), target)

    def test_verbatim_extract_and_maintainer_contact_decision(self):
        extract = load(EVIDENCE / 'webli-evidence-extract.json')
        self.assertIsNone(extract['exact_webli_snapshot'])
        self.assertIsNone(extract['external_confirmation'])
        for record in extract['records']:
            path = EVIDENCE / record['file']
            self.assertEqual(sha256(path), record['sha256'], path)
            text = source_text(path)
            for excerpt in record['excerpts']:
                self.assertIn(excerpt['text'], text, (path, excerpt['location']))
        request = (EVIDENCE / 'webli-external-review-request-2026-12-23.md').read_text(encoding='utf-8')
        flat = ' '.join(request.split())
        for required in ('UNUSED HISTORICAL DRAFT', 'no external reviewer or written response',
                         'from the maintainer', 'No request has been sent',
                         'no response from the maintainer is required',
                         'exact WebLI snapshot', 'globe', 'CLIP the Bias', 'No Filter',
                         'Not sent — not required',
                         'No external confirmation, legal clearance, or release approval exists'):
            self.assertIn(required, flat)
        review = load(EVIDENCE / 'source-pins.json')['webli_review']
        self.assertEqual(review['evidence_extract']['sha256'], sha256(EVIDENCE / 'webli-evidence-extract.json'))
        self.assertEqual(review['external_request']['sha256'], sha256(EVIDENCE / 'webli-external-review-request-2026-12-23.md'))
        self.assertEqual(review['external_request']['status'], 'not_required_maintainer_decision')
        self.assertFalse(review['external_request']['required'])
        self.assertFalse(review['external_request']['sent'])
        self.assertIsNone(review['external_request']['response'])
        self.assertEqual(review['review_contact']['type'], 'maintainer')
        self.assertTrue(review['review_contact']['sole_developer'])
        self.assertFalse(review['review_contact']['external_review_required'])
        self.assertFalse(review['review_contact']['written_response_required'])
        self.assertFalse(review['external_review_required'])

    def test_model_notice_and_approval_pins(self):
        pins = load(EVIDENCE / 'source-pins.json')
        disposition = pins['maintainer_disposition']
        self.assertEqual(disposition['action'], 'keep_all_and_proceed_with_candidate_validation')
        self.assertEqual(disposition['candidate_version'], '0.5.5')
        cargo_manifest = ROOT / 'Cargo.toml'
        if cargo_manifest.is_file():
            with cargo_manifest.open('rb') as stream:
                self.assertEqual(tomllib.load(stream)['package']['version'], disposition['candidate_version'])
        # Playback-source archives intentionally rely on the Git tag for the
        # application manifest; they still carry and check the candidate pin.
        self.assertEqual(set(disposition['components'].values()), {'keep'})
        approval = disposition['release_approval']
        self.assertEqual(approval['status'], 'published')
        self.assertEqual(approval['tag'], 'v0.5.5')
        self.assertEqual(approval['commit'], '09d69f97bba87e001ca7e4fe2ad1e172516b85d90636637ca07b51075750dde3')
        self.assertEqual(approval['release_id'], 496458293)
        self.assertEqual(approval['asset_count'], 22)
        self.assertEqual(approval['workflow_run'], 51636716306)
        self.assertEqual(approval['manifest_sha256'], '7575c0de123f8e5bdd317686b275dedd48d3ff1ff705cf0cc79ce8a335725a5c')
        self.assertIn('PUBLISHED', pins['status'])
        review = pins['webli_review']
        self.assertEqual(review['packet_sha256'], sha256(PACKET))
        self.assertEqual(review['source_manifest_sha256'], sha256(SOURCES / 'manifest.json'))
        self.assertIsNone(review['qualified_reviewer'])  # no independent external reviewer
        self.assertEqual(review['review_contact']['type'], 'maintainer')
        self.assertEqual(review['target_jurisdictions'], [])
        self.assertEqual(review['decision'], 'published-v0.5.5')
        self.assertIn('PUBLISHED', review['status'])
        self.assertEqual(pins['webli_paper']['paper_title'],
                         'PaLI: A Jointly-Scaled Multilingual Language-Image Model')
        self.assertIsNone(pins['webli_paper']['exact_siglip2_dataset_release'])
        self.assertEqual(pins['siglip2_paper']['html_sha256'], sha256(SOURCES / 'siglip2-paper.html'))
        self.assertEqual(pins['siglip2_paper']['abstract_sha256'], sha256(SOURCES / 'siglip2-abs.html'))
        self.assertIsNone(pins['siglip2_paper']['exact_dataset_release'])
        references = pins['siglip2_paper']['filtering_references']
        self.assertEqual(len(references), 2)
        for reference in references:
            self.assertEqual(reference['html_sha256'], sha256(EVIDENCE / reference['html_file']))
            self.assertEqual(reference['abstract_sha256'], sha256(EVIDENCE / reference['abstract_file']))
            self.assertEqual(reference['license'], 'arXiv.org perpetual non-exclusive license')
            self.assertIsNone(reference['exact_checkpoint_subset'])
        self.assertEqual(pins['dataset_research']['gwern_2021_structured_license'], 'CC0-1.0')
        self.assertNotIn(' gwern_2021_structured_license', pins['dataset_research'])
        export = load(EVIDENCE / 'export-manifest.json')
        self.assertEqual(pins['google_model']['card_sha256'], sha256(EVIDENCE / 'canonical-README.md'))
        self.assertEqual(pins['assetvault_export']['vision_sha256'], export['files']['vision_model_fp16.onnx']['sha256'])
        self.assertEqual(pins['assetvault_export']['text_sha256'], export['files']['text_model_int8.onnx']['sha256'])
        for name, expected in (
            ('vision_model_fp16.onnx', pins['assetvault_export']['vision_sha256']),
            ('text_model_int8.onnx', pins['assetvault_export']['text_sha256']),
            ('tokenizer.json', pins['google_model']['tokenizer_sha256']),
        ):
            path = ROOT / 'assets/tags' / name
            if path.exists():
                self.assertEqual(sha256(path), expected, path)
        for name in ('assets/tags/README.md', 'assets/notices/TAG_MODELS.txt'):
            notice = (ROOT / name).read_text(encoding='utf-8')
            self.assertIn('Copyright 2024 Big Vision Authors', notice)
            self.assertIn('Copyright 2022 Big Vision Authors', notice)
            self.assertIn('webli-qualified-review-packet-2026-12-23.md', notice)
            self.assertNotIn('co-authored', notice.lower())


if __name__ == '__main__':
    unittest.main()
