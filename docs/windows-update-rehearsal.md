# Windows updater rehearsal: v0.5.5 → v0.6.0

Two disposable Windows 11 Pro KVM guests used copies of the same clean checkpoint. Each ran the published v0.5.5 Windows ZIP on its own disk overlay. One retained both tag models for the core path; the other moved the vision model outside the install, triggering the full fallback. A synthetic vault lived separately from both installs.

| Check | Core setup | Full fallback setup |
| --- | --- | --- |
| Release v0.5.5 GUI downloaded and verified v0.6.0 | Pass | Pass |
| Released **Restart & Install** relaunched v0.6.0 | **Fail** | **Fail** |
| State immediately after the failed relaunch | v0.5.5 still installed, candidate staged, no `previous`, receipt pending | Same |
| Same staged payload with corrected helper launch | v0.6.0 started and confirmed receipt; 35 files matched release ZIP | Same; missing model restored |
| Synthetic vault after upgrade | Opened and rendered a photo; SHA-256 unchanged after exit | Same |
| Manual whole-directory restore | 35 v0.5.5 files matched; Settings reported v0.5.5 | 34 files matched starting state (removed model still absent); Settings reported v0.5.5 |

The native probe launched Windows PowerShell 5.1 with the production `DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP` flags and observed exit status 0 with no script side effect. With `CREATE_NO_WINDOW`, the script ran. For the recovery runs, the probe checked staged and installed trees against the independently verified release ZIPs, then launched the unchanged installer script with only the corrected process flag. The released v0.6.0 binary confirmed the original receipts. This validates the helper and manual restoration, **not** the released in-app upgrade. The source change applies the same flag to the existing native helper tests; the full Windows Rust test suite was not run in the VM.

Windows update fault points such as interruption between directory moves and locked DLLs remain separate checks. The clean guest also reported that the shipped ONNX Runtime could not be loaded. Its DLL imports the Microsoft Visual C++ runtime; document or package the required runtime and repeat the ML smoke test on a clean Windows guest. That is independent of this updater failure.
