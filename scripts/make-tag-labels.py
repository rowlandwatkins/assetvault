#!/usr/bin/env python3
"""Build assets/tags/labels.bin from labels.txt using the SigLIP 2 text tower.

Requirements (Python): onnxruntime, numpy, tokenizers (<1.0, e.g. 0.23; 1.0 changed the API).
Usage: scripts/make-tag-labels.py <models-dir> <labels.txt> <labels.bin>

<models-dir> must contain text_model_int8.onnx and tokenizer.json.
"""
import struct
import sys
from pathlib import Path

import numpy as np
import onnxruntime as ort
from tokenizers import Tokenizer

PROMPT = "a photo of "
TEXT_TOKENS = 64


def main() -> int:
    if len(sys.argv) != 4:
        print(__doc__, file=sys.stderr)
        return 2
    models = Path(sys.argv[1])
    vocab_path = Path(sys.argv[2])
    out_path = Path(sys.argv[3])

    labels = [
        line.strip()
        for line in vocab_path.read_text(encoding="utf-8").splitlines()
        if line.strip() and not line.lstrip().startswith("#")
    ]
    if not labels:
        print(f"{vocab_path} has no labels", file=sys.stderr)
        return 1

    tokenizer = Tokenizer.from_file(str(models / "tokenizer.json"))
    so = ort.SessionOptions()
    so.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
    session = ort.InferenceSession(
        str(models / "text_model_int8.onnx"),
        sess_options=so,
        providers=["CPUExecutionProvider"],
    )
    input_name = session.get_inputs()[0].name

    entries = []
    for label in labels:
        enc = tokenizer.encode(PROMPT + label, add_special_tokens=True)
        ids = (enc.ids + [0] * TEXT_TOKENS)[:TEXT_TOKENS]
        arr = np.asarray([ids], dtype=np.int64)
        out = session.run(["pooler_output"], {input_name: arr})[0][0].astype(np.float32)
        norm = float(np.linalg.norm(out))
        if norm > 1e-12:
            out = out / norm
        entries.append((label, out))

    dim = entries[0][1].shape[0]
    with out_path.open("wb") as f:
        f.write(b"VLBL")
        f.write(struct.pack("<HI", dim, len(entries)))
        for label, vec in entries:
            raw = label.encode("utf-8")
            f.write(struct.pack("<H", len(raw)))
            f.write(raw)
            f.write(vec.astype("<f4").tobytes())
    print(f"wrote {len(entries)} labels at dim {dim} to {out_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
