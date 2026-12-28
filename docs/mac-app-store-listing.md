# Mac App Store listing — draft

**Status: draft for review; nothing here has been submitted.**

## Name and subtitle

PrismVault

Private photos and vaults

## Promotional text

Browse the photos already on your Mac, find them by date or person, and lock private pictures in encrypted vaults. No account, no uploads, no adverts.

## Description

PrismVault helps you explore the photos already on your Mac. Open a folder and start browsing: there's no account to create, nothing to upload and no adverts.

Find photos by name, date or the people in them. Lock private pictures in an encrypted vault. See where a photo was taken on a map that works offline.

Face recognition and image tagging run on your own Mac, so your photos stay with you.

• Browse the folders you already have, with no importing
• Keep private photos in password-protected, encrypted vaults
• Group photos by person with on-device face recognition
• See automatic image tags without uploading anything
• Filter photos by the date they were taken
• See photo locations on a built-in offline map
• View camera details and add captions and keywords
• Open JPEG, PNG, HEIC, AVIF, WebP, TIFF, GIF and BMP pictures
• Spot images that carry signs of being AI-generated
• View STL, OBJ and 3MF 3D models
• Light and dark appearance

Keep your vault password safe: nobody can recover it for you.

PrismVault is free and open source.

## Keywords

photo viewer,organizer,encrypted,private,album,face recognition,EXIF,HEIC,metadata,map,STL,gallery

## Other fields

| Field | Suggested value |
| --- | --- |
| Primary category | Photo & Video |
| Secondary category | Utilities |
| Version | 0.8.0 |
| Copyright | 2026 Rowland Watkins |
| Price | Free |
| Age rating | "None" or "No" to every question |
| App privacy | Data Not Collected |
| Content rights | Does not contain, show or access third-party content |
| Sign-in required | No |
| Release | Manually release this version |
| Privacy policy | `https://github.com/rowlandwatkins/prismvault/blob/master/PRIVACY.md` |
| Marketing URL | `https://github.com/rowlandwatkins/prismvault` |
| Support URL | `https://github.com/rowlandwatkins/prismvault/issues` |

The maintainer answers the trader-status and encryption questions. For encryption,
the facts are: vaults use published algorithms (XChaCha20-Poly1305, Argon2 and
BLAKE3) from open-source Rust libraries, not Apple's. The source is public. France
has its own rules for secure-storage apps.

## Notes for App Review

> No account is needed, and the app has no online content. It opens the Pictures folder at launch; choose Open to pick another folder. To try a vault, choose New, then New Vault, save it anywhere and set a password. To try face recognition, open People and choose Scan faces: it runs only when asked, entirely on the Mac, and nothing is uploaded. Pictures access is used to show the user's photos and to save captions beside them. Security-scoped bookmarks reopen vaults the user has already picked.

## Screenshots

Six 2880 × 1800 pictures of the App Store build with sample files: photos and map,
full-size view, encrypted vault, People, 3D models and dark mode. A 27-second
1920 × 1080 app preview shows browsing, a vault, People, the map and dark mode.
