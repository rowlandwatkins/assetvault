# Platform screenshot capture notes

[Project README](../../README.md#screenshots) · [macOS](macos.md) · [Windows](windows.md) · [Linux](linux.md)

The galleries show local development builds of AssetVault. They are separate from the versioned in-app User Guide screenshots. No personal photos, live catalogue content, or personal vaults were used.

- **macOS:** Apple silicon, GPUI offscreen captures at 2× from a scratch home. Cropped the two extra bottom pixels before resizing to 1200 × 800.
- **Windows:** Windows 11 Pro on KVM, captured from the guest display and cropped to the app window, including the native title bar. The screenshot build used Direct3D shaders compiled in the guest.
- **Linux:** Manjaro Linux under Xvfb, with GPUI driver input and app-window captures. The guest and Xvfb screenshots are not hardware compatibility tests.

All three runs used the same 12 images from the [synthetic guide examples](../../assets/guide/provenance/README.md): `01` through `10`, `15`, and `16`. Capture copies of `05-ai-generated.jpg`, `15-panorama.jpg`, and `16-grayscale.jpg` received synthetic EXIF `DateTime` values (`2025:09:07 14:30:00`, `2026:05:16 16:15:00`, and `2026:10:03 10:40:00`, respectively) for the Insights chart. Original sample files and image pixels were not changed.

The images in [`assets/screenshots`](../../assets/screenshots) are 1200-pixel-wide JPEGs. Apart from cropping, resizing, and JPEG conversion, the captured app views were not altered.
