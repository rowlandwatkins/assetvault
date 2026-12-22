#!/usr/bin/env python3
"""Validate self-exported SigLIP ONNX models against canonical PyTorch."""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

import numpy as np
import onnxruntime as ort
from PIL import Image
import torch
from tokenizers import Tokenizer
from transformers import SiglipModel


def session(path):
    options = ort.SessionOptions()
    options.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
    return ort.InferenceSession(str(path), sess_options=options, providers=['CPUExecutionProvider'])


def metrics(expected, actual):
    expected = expected.astype(np.float64)
    actual = actual.astype(np.float64)
    denominator = np.linalg.norm(expected) * np.linalg.norm(actual)
    return {
        'cosine': float(np.dot(expected, actual) / denominator),
        'max_abs': float(np.max(np.abs(expected - actual))),
        'mean_abs': float(np.mean(np.abs(expected - actual))),
        'relative_l2': float(np.linalg.norm(expected - actual) / np.linalg.norm(expected)),
    }


def summarize(rows):
    return {
        'cosine_min': min(row['cosine'] for row in rows),
        'cosine_mean': float(np.mean([row['cosine'] for row in rows])),
        'max_abs_max': max(row['max_abs'] for row in rows),
        'relative_l2_max': max(row['relative_l2'] for row in rows),
    }


def require(condition, message):
    if not condition:
        raise ValueError(message)


def image_input(path):
    image = Image.open(path).convert('RGB').resize((256, 256), Image.Resampling.BILINEAR)
    pixels = np.asarray(image, dtype=np.float32) / 255.0
    pixels = (pixels - 0.5) / 0.5
    return torch.from_numpy(pixels.transpose(2, 0, 1)[None].astype(np.float32))


def read_vlbl(path):
    data = path.read_bytes()
    require(data[:4] == b'VLBL', f'{path}: invalid vocabulary magic')
    dim, count = struct.unpack('<HI', data[4:10])
    offset = 10
    rows = []
    for _ in range(count):
        length = struct.unpack('<H', data[offset:offset + 2])[0]
        offset += 2
        label = data[offset:offset + length].decode('utf-8')
        offset += length
        vector = np.frombuffer(data, dtype='<f4', count=dim, offset=offset).copy()
        offset += dim * 4
        rows.append((label, vector))
    require(offset == len(data), f'{path}: trailing vocabulary data')
    return rows


def label_inputs(labels_path, tokenizer_path):
    labels = [
        line for line in labels_path.read_text(encoding='utf-8').splitlines()
        if line.strip() and not line.lstrip().startswith('#')
    ]
    tokenizer = Tokenizer.from_file(str(tokenizer_path))
    rows = []
    for label in labels:
        encoded = tokenizer.encode('a photo of ' + label, add_special_tokens=True)
        rows.append((encoded.ids + [0] * 64)[:64])
    return labels, np.asarray(rows, dtype=np.int64)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--canonical', type=Path, required=True)
    parser.add_argument('--models', type=Path, required=True)
    parser.add_argument('--repo-root', type=Path, required=True)
    parser.add_argument('--report', type=Path, required=True)
    parser.add_argument('--with-text', action='store_true')
    args = parser.parse_args()
    torch.set_num_threads(4)
    model = SiglipModel.from_pretrained(args.canonical).eval()
    pixels = image_input(args.repo_root / 'assets/guide/provenance/media/person-3.png')
    report = {
        'canonical_repo': 'google/siglip2-base-patch16-256',
        'canonical_commit': '3f9f96cb90da5dbc758b01813f2f6f1aee24c1ab',
        'transformers_version': model.config.transformers_version,
        'vision': {},
    }

    with torch.no_grad():
        expected = model.vision_model(pixel_values=pixels, return_dict=False)[1][0].numpy()
    actual = session(args.models / 'vision_model_fp16.onnx').run(
        ['pooler_output'], {'pixel_values': pixels.numpy()
        })[0][0]
    vision = metrics(expected, actual)
    report['vision'] = vision
    require(vision['cosine'] >= 0.9999, f"vision cosine too low: {vision}")
    require(vision['max_abs'] <= 0.02, f"vision absolute error too high: {vision}")

    if args.with_text:
        labels_path = args.repo_root / 'assets/tags/labels.txt'
        labels, ids = label_inputs(labels_path, args.models / 'tokenizer.json')
        ids_torch = torch.from_numpy(ids)
        with torch.no_grad():
            canonical = model.text_model(input_ids=ids_torch, return_dict=False)[1].numpy()
        fp32 = session(args.models / 'text_model_fp32.onnx').run(
            ['pooler_output'], {'input_ids': ids})[0]
        int8 = session(args.models / 'text_model_int8.onnx').run(
            ['pooler_output'], {'input_ids': ids})[0]
        fp32_rows = [metrics(a, b) for a, b in zip(canonical, fp32)]
        int8_rows = [metrics(a, b) for a, b in zip(fp32, int8)]
        fp32_summary = summarize(fp32_rows)
        int8_summary = summarize(int8_rows)
        report['text_fp32_vs_canonical'] = fp32_summary
        report['text_int8_vs_fp32'] = int8_summary
        require(fp32_summary['cosine_min'] >= 0.9999, f'FP32 text export mismatch: {fp32_summary}')
        require(int8_summary['cosine_min'] >= 0.85, f'INT8 quantization cosine too low: {int8_summary}')
        require(int8_summary['cosine_mean'] >= 0.95, f'INT8 mean cosine too low: {int8_summary}')
        require(int8_summary['relative_l2_max'] <= 0.55, f'INT8 relative error too high: {int8_summary}')

        with tempfile.TemporaryDirectory(prefix='siglip-labels-') as temporary:
            first = Path(temporary) / 'labels-a.bin'
            second = Path(temporary) / 'labels-b.bin'
            for output in (first, second):
                subprocess.run([
                    sys.executable, str(args.repo_root / 'scripts/make-tag-labels.py'),
                    str(args.models), str(labels_path), str(output),
                ], check=True)
            require(
                first.read_bytes() == second.read_bytes(),
                'labels.bin is not deterministic on this platform',
            )
            reviewed_path = args.repo_root / 'assets/tags/labels.bin'
            regenerated_rows = read_vlbl(first)
            reviewed_rows = read_vlbl(reviewed_path)
            require(
                [row[0] for row in regenerated_rows] == [row[0] for row in reviewed_rows],
                'regenerated label names differ from the reviewed vocabulary',
            )
            comparison = summarize([
                metrics(expected, actual)
                for (_, expected), (_, actual) in zip(reviewed_rows, regenerated_rows)
            ])
            require(comparison['cosine_min'] >= 0.998, f'label cosine mismatch: {comparison}')
            require(comparison['max_abs_max'] <= 0.01, f'label absolute mismatch: {comparison}')
            require(comparison['relative_l2_max'] <= 0.06, f'label relative mismatch: {comparison}')
            report['labels_bin_byte_identical'] = first.read_bytes() == reviewed_path.read_bytes()
            report['labels_deterministic'] = True
            report['labels_cross_platform'] = comparison
            report['labels_sha256'] = hashlib.sha256(first.read_bytes()).hexdigest()
            report['reviewed_labels_sha256'] = hashlib.sha256(reviewed_path.read_bytes()).hexdigest()
        report['label_count'] = len(labels)

    args.report.write_text(json.dumps(report, indent=2, sort_keys=True) + '\n')
    print(json.dumps(report, indent=2, sort_keys=True))


if __name__ == '__main__':
    main()
