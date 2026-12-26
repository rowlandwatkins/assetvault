# Stage the full portable payload shared by Windows CI and tagged releases.
param([Parameter(Mandatory)][string] $Stage)

$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $Stage) { throw "Staging path already exists: $Stage" }
New-Item -ItemType Directory -Path $Stage -Force | Out-Null
Copy-Item target\x86_64-pc-windows-gnu\release\assetvault.exe $Stage
Copy-Item playback/dlls/*.dll $Stage
Copy-Item -LiteralPath $env:ORT_DYLIB_PATH -Destination $Stage
New-Item -ItemType Directory -Path "$Stage\faces\licenses", "$Stage\tags\licenses" -Force | Out-Null
Copy-Item assets\faces\*.onnx, assets\faces\README.md, assets\faces\NOTICES.md "$Stage\faces"
Copy-Item assets\faces\licenses\* "$Stage\faces\licenses"
Copy-Item assets\tags\vision_model_fp16.onnx, assets\tags\wd-vit-tagger-v3.onnx, assets\tags\labels.bin, assets\tags\labels.txt, assets\tags\danbooru_tags.csv, assets\tags\README.md "$Stage\tags"
Copy-Item assets\tags\licenses\* "$Stage\tags\licenses"
Copy-Item README.md, LICENSE, SOURCE-OFFER.md $Stage
python scripts/package-notices.py (Resolve-Path $Stage).Path
if ($LASTEXITCODE -ne 0) { throw 'Notice generation failed' }
