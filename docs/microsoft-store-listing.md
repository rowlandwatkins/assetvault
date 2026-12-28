# Microsoft Store listing — draft

**Status: draft for review; nothing here has been submitted.**

## Short description

A private photo browser for your PC. Explore folders by date or person, and lock private photos in encrypted vaults.

## Description

PrismVault helps you explore the photos already on your PC. Open a folder and start browsing: there's no account to create, nothing to upload and no adverts.

Find photos by name, date or the people in them. Lock private pictures in an encrypted vault. See where a photo was taken on a map that works offline.

Face recognition and image tagging run on your own PC, so your photos stay with you.

PrismVault is free and open source.

Please note: HEIC and AVIF photos, including many iPhone photos, need Microsoft's image and video extensions. Many PCs already have them; if yours doesn't, PrismVault tells you which to install.

## Product features

- Browse the folders you already have, with no importing
- Keep private photos in password-protected, encrypted vaults
- Group photos by person with on-device face recognition
- See automatic image tags without uploading anything
- Filter photos by the date they were taken
- See photo locations on a built-in offline map
- View camera details and add captions and keywords
- Spot images that carry signs of being AI-generated
- View STL, OBJ and 3MF 3D models
- Light and dark appearance

## Search terms

photo viewer; photo organizer; encrypted photos; photo vault; face recognition; EXIF viewer; 3D model viewer

## Other fields

| Field | Suggested value |
| --- | --- |
| Category | Photo & video |
| Secondary category | Utilities & tools |
| Age rating | IARC questionnaire answered as "All Other App Types", "No" to every question |
| Memory | 4 GB minimum, 8 GB recommended (peak 685 MB while tagging on a 4 GB Windows 11 PC) |
| Price | Free |
| Privacy policy | `https://github.com/rowlandwatkins/prismvault/blob/master/PRIVACY.md` |
| Website | `https://github.com/rowlandwatkins/prismvault` |
| Support | `https://github.com/rowlandwatkins/prismvault/issues` |

## Reason for `runFullTrust`

> PrismVault is a Win32 desktop app written in Rust. It needs full trust to browse the photo folders and encrypted vault files that the user chooses, run its bundled native image and machine-learning libraries, and offer a local command that the user can connect to an assistant. It does not run as administrator, install a service or driver, or download code.

## Notes for certification

> No account is needed. Open any folder of pictures to start. To try a vault, choose New, then New Vault, and set a password. To try face recognition, open People and choose Scan faces. All processing is local. The Store version has no online content.

## Screenshots

Retaken on 2026-12-28 from the 0.8.0 Store version with sample pictures: photos and map, full-size view, vault, offline map, Insights and dark mode. The trailer was recorded again from the same version.
