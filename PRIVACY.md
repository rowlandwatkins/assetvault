# PrismVault privacy policy

Last updated: 28 December 2026

PrismVault is a free, open-source app by Rowland Watkins. It works on files on your own device. It has no accounts, adverts, analytics or crash reporting, and its developer does not receive your photos, face data or any other information from the app.

## What stays on your device

- **Photos and vaults.** Your files stay where you put them. Items you import into a `.pvlib` vault are encrypted. PrismVault never stores or sends your vault password, and nobody can recover it for you.
- **Settings and caches.** PrismVault saves your preferences, favourites, vault locations, thumbnails and photo details such as dates and GPS positions, so folders open faster. Thumbnails and details for ordinary folders are not encrypted. Those for vault items are encrypted inside the vault. Opening a HEIC or AVIF photo from a vault may briefly place a decrypted copy in a private temporary folder, which is deleted straight away.
- **Captions and keywords.** For ordinary folders, these are saved in a file beside the photo.
- **Image tags.** Tags are worked out on your device by models included with the app.

## Face recognition

Face recognition is optional and runs only when you start a scan. PrismVault finds faces and calculates numerical face data so it can group photos of the same person. All of this happens on your device and is never uploaded.

For ordinary folders, face data, and any names, dates and profile pictures you add, are saved in an unencrypted database in the app's data folder. For vaults, they are encrypted inside the vault. You can remove faces and people in the **People** screen without changing your photos.

## When PrismVault uses the internet

- **Microsoft Store version:** the app does not contact any online service itself. Microsoft handles downloads and updates under the [Microsoft Privacy Statement](https://privacy.microsoft.com/privacystatement).
- **Mac App Store version:** the app does not contact any online service itself. Apple handles downloads and updates under the [Apple Privacy Policy](https://www.apple.com/legal/privacy/).
- **Other versions:** if you use the AI Browser, your searches, requests and IP address go to Civitai and the services that host its files. If you check for or install an update, your request and IP address go to GitHub. Their own privacy policies apply.
- **All versions:** if you choose **Open in Maps**, your browser or maps app opens Apple Maps with that photo's location. The built-in map works offline.

## AI assistants

You can choose to connect an AI assistant to PrismVault through its MCP command. The Mac App Store version does not include this command. The assistant can then read details such as file names, metadata, keywords and people's names from the folders and vaults you allow. If it runs online, its provider may receive those details under its own privacy policy. PrismVault does not connect to an assistant unless you set this up.

## Deleting your data

Uninstalling PrismVault does not delete your photos, vaults or caption files. The Microsoft Store version's own settings, caches and face data are normally removed when you uninstall it. If you also used another version, they may be shared and stay in the `assetvault` folders inside `%APPDATA%` and `%LOCALAPPDATA%`. You can delete those folders after uninstalling. The Mac App Store version keeps its settings, caches and face data in `~/Library/Containers/me.rowlandwatkins.prismvault`, which you can delete after removing the app.

## Children

PrismVault does not knowingly collect information from anyone, including children.

## Changes and questions

Changes to this policy will be published on this page. For questions, [open an issue on GitHub](https://github.com/rowlandwatkins/prismvault/issues). Issues are public, so please don't include private information.
