#!/usr/bin/env python3
"""Reproducibly export Google's canonical SigLIP 2 towers to ONNX.

The canonical checkpoint is Google's Apache-2.0 model at the pinned commit;
no third-party ONNX conversion is downloaded or used. The default exports only
the vision tower used by AssetVault. --with-text also exports and quantizes the
text tower used to rebuild labels.bin, then validates both against PyTorch.
"""
import argparse
import hashlib
import importlib.metadata
import json
from pathlib import Path
import shutil
import subprocess
import sys

import onnxruntime as ort
import torch
from onnxruntime.quantization import QuantType, quantize_dynamic
from transformers import SiglipModel
from huggingface_hub import snapshot_download

ROOT = Path(__file__).resolve().parent.parent
CANONICAL_REPO = 'google/siglip2-base-patch16-256'
CANONICAL_COMMIT = '3f9f96cb90da5dbc758b01813f2f6f1aee24c1ab'
CANONICAL_MODEL_SHA256 = '6125cacc01fa93bdc98a0c5101cefcd69b2ed1f8ab4f38d86f4ad5984f5dc863'
CANONICAL_CONFIG_SHA256 = '7b5aedcb8893e31376e129c1ffd7a5392f1a806dbc793ce53eda220c2ec59edf'
CANONICAL_TOKENIZER_SHA256 = 'cb9140fae3ac5122c972d37adf83e1248471a38147ad76f8215c8872c6fd8322'
VISION_SHA256 = 'bab6ac4d32c1da472082108f60ff75300286d29b881b3d881293da69bfdbaca3'
TEXT_SHA256 = '5e04f74aee07774d7898366174d8bc90b49e99e9d4970fa0046ce1828a78e16d'
FILES = [
    'README.md', 'config.json', 'model.safetensors', 'preprocessor_config.json',
    'special_tokens_map.json', 'tokenizer.json', 'tokenizer.model', 'tokenizer_config.json',
]


class VisionExport(torch.nn.Module):
    def __init__(self, model):
        super().__init__()
        self.model = model.half()

    def forward(self, pixel_values):
        outputs = self.model(pixel_values=pixel_values.half(), return_dict=False)
        return outputs[0].float(), outputs[1].float()


class TextExport(torch.nn.Module):
    def __init__(self, model):
        super().__init__()
        self.model = model

    def forward(self, input_ids):
        outputs = self.model(input_ids=input_ids, return_dict=False)
        return outputs[0], outputs[1]


def sha256(path):
    digest = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


def require_hash(path, expected):
    actual = sha256(path)
    if actual != expected:
        raise ValueError(f'{path}: SHA-256 {actual} != expected {expected}')


def download_canonical(directory):
    directory.mkdir(parents=True, exist_ok=True)
    snapshot_download(
        CANONICAL_REPO, revision=CANONICAL_COMMIT, local_dir=directory,
        allow_patterns=FILES,
    )
    require_hash(directory / 'model.safetensors', CANONICAL_MODEL_SHA256)
    require_hash(directory / 'config.json', CANONICAL_CONFIG_SHA256)
    require_hash(directory / 'tokenizer.json', CANONICAL_TOKENIZER_SHA256)


def export_vision(model, output):
    wrapper = VisionExport(model.vision_model).eval()
    pixels = torch.zeros((1, 3, 256, 256), dtype=torch.float32)
    path = output / 'vision_model_fp16.onnx'
    with torch.no_grad():
        torch.onnx.export(
            wrapper, (pixels,), str(path),
            input_names=['pixel_values'],
            output_names=['last_hidden_state', 'pooler_output'],
            dynamic_axes={
                'pixel_values': {0: 'batch_size', 1: 'num_channels', 2: 'height', 3: 'width'},
                'last_hidden_state': {0: 'floor(batch_size*floor(height/16)*floor(width/16)/256)'},
                'pooler_output': {0: 'floor(batch_size*floor(height/16)*floor(width/16)/256)'},
            },
            opset_version=14, do_constant_folding=True, dynamo=False,
        )
    require_hash(path, VISION_SHA256)
    print(f'exported {path} ({path.stat().st_size} bytes)', flush=True)


def export_text(model, output):
    wrapper = TextExport(model.text_model).eval()
    ids = torch.zeros((1, 64), dtype=torch.int64)
    fp32_path = output / 'text_model_fp32.onnx'
    with torch.no_grad():
        torch.onnx.export(
            wrapper, (ids,), str(fp32_path),
            input_names=['input_ids'],
            output_names=['last_hidden_state', 'pooler_output'],
            dynamic_axes={
                'input_ids': {0: 'batch_size', 1: 'sequence_length'},
                'last_hidden_state': {0: 'batch_size', 1: 'sequence_length'},
                'pooler_output': {0: 'batch_size'},
            },
            opset_version=14, do_constant_folding=True, dynamo=False,
        )
    print(f'exported {fp32_path} ({fp32_path.stat().st_size} bytes)', flush=True)
    path = output / 'text_model_int8.onnx'
    quantize_dynamic(
        str(fp32_path), str(path), weight_type=QuantType.QInt8,
        per_channel=True, reduce_range=True,
    )
    require_hash(path, TEXT_SHA256)
    print(f'quantized {path} ({path.stat().st_size} bytes)', flush=True)
    return fp32_path


def package_versions():
    versions = {}
    for name in [
        'torch', 'transformers', 'onnx', 'onnxruntime', 'tokenizers',
        'numpy', 'safetensors', 'huggingface-hub', 'pillow',
    ]:
        try:
            versions[name] = importlib.metadata.version(name)
        except importlib.metadata.PackageNotFoundError:
            pass
    return versions


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--canonical-dir', type=Path, default=ROOT / 'target/siglip-canonical')
    parser.add_argument('--output-dir', type=Path, required=True)
    parser.add_argument('--evidence-dir', type=Path, default=ROOT / 'docs/siglip-onnx')
    parser.add_argument('--with-text', action='store_true')
    parser.add_argument('--skip-validation', action='store_true')
    args = parser.parse_args()
    torch.set_num_threads(4)
    download_canonical(args.canonical_dir)
    args.output_dir.mkdir(parents=True, exist_ok=True)
    args.evidence_dir.mkdir(parents=True, exist_ok=True)
    model = SiglipModel.from_pretrained(args.canonical_dir).eval()
    export_vision(model, args.output_dir)
    fp32_path = export_text(model, args.output_dir) if args.with_text else None
    shutil.copyfile(args.canonical_dir / 'tokenizer.json', args.output_dir / 'tokenizer.json')
    shutil.copyfile(args.canonical_dir / 'README.md', args.evidence_dir / 'canonical-README.md')
    shutil.copyfile(args.canonical_dir / 'config.json', args.evidence_dir / 'canonical-config.json')

    if not args.skip_validation:
        command = [
            sys.executable, str(ROOT / 'scripts/validate-siglip-export.py'),
            '--canonical', str(args.canonical_dir), '--models', str(args.output_dir),
            '--repo-root', str(ROOT), '--report', str(args.evidence_dir / 'validation.json'),
        ]
        if args.with_text:
            command.append('--with-text')
        subprocess.run(command, check=True)
    if fp32_path:
        fp32_path.unlink()

    manifest = {
        'canonical_repo': CANONICAL_REPO,
        'canonical_commit': CANONICAL_COMMIT,
        'canonical_safetensors_sha256': CANONICAL_MODEL_SHA256,
        'canonical_config_sha256': CANONICAL_CONFIG_SHA256,
        'canonical_tokenizer_sha256': CANONICAL_TOKENIZER_SHA256,
        'packages': package_versions(),
        'files': {},
    }
    for path in sorted(args.output_dir.iterdir()):
        if path.is_file():
            record = {'bytes': path.stat().st_size, 'sha256': sha256(path)}
            if path.suffix == '.onnx':
                session = ort.InferenceSession(str(path), providers=['CPUExecutionProvider'])
                record['inputs'] = [(x.name, x.shape, x.type) for x in session.get_inputs()]
                record['outputs'] = [(x.name, x.shape, x.type) for x in session.get_outputs()]
            manifest['files'][path.name] = record
    (args.evidence_dir / 'export-manifest.json').write_text(
        json.dumps(manifest, indent=2, sort_keys=True) + '\n'
    )
    print(f'wrote {args.evidence_dir / "export-manifest.json"}')


if __name__ == '__main__':
    main()
