# Face recognition models (fetched, not committed)

The face engine uses two OpenCV Zoo ONNX models:

| File | Model | Licence | SHA-256 |
|---|---|---|---|
| `face_detection_yunet_2026may.onnx` | YuNet (5 landmarks, dynamic input) | MIT | `ebafce4e3c118d6554634be5c27ab333b4c047a9a8c3faf1d7cf93101c22f0f0` |
| `face_recognition_sface_2021dec_int8.onnx` | SFace 128-d (int8, CPU) | Apache-2.0 | `2b0e941e6f16cc048c20aee0c8e31f569118f65d702914540f7bfdc14048d78a` |

Fetch them into this directory with:

```shell
./scripts/fetch-face-models.sh
```

The `.onnx` files are git-ignored. YuNet is MIT (Shiqi Yu / OpenCV Zoo);
SFace is Apache-2.0 (OpenCV Zoo); include their licences/notices in release
bundles. The int8 SFace model is the initial CPU path; GPU work may add or
switch to the 38.7 MB fp32 SFace model.
