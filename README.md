# Furuscope

Convert replays to statistics.

Furuscope analyzes Furuyoni Digital replays on Windows and macOS. Review your record with each goddess trio, compare both players’ decks, and see which cards dealt the most damage. The app includes matches where each player brought three candidate goddesses and fielded two. [furuscope.com](https://furuscope.com)

<img width="1690" height="1009" alt="image" src="https://github.com/user-attachments/assets/4fdf9516-3ac5-4cfe-b15d-43a48e41a5b3" />

## Getting started

1. Download the artifact from a successful **Build Tauri desktop** run in GitHub Actions. On Windows x64, extract the artifact ZIP and run `furuscope.exe` directly. On Apple Silicon Macs, open the DMG. Windows uses the shared WebView2 runtime. macOS uses the system WebKit runtime.
2. The left panel lists the goddess combinations found in your Steam replays. If Steam is installed on another drive, click **Change folder** and select the game's `replay` folder.
3. Select one of your combinations on the left, then choose a match under **Opponent Goddesses** in the middle panel. The app shows that match's card statistics and both players' decks.

The default Windows Steam replay folder is

```text
C:\Program Files (x86)\Steam\steamapps\common\Furuyoni Digital\replay
```

On macOS you can select an existing replay folder or import files copied from another machine. While the app is open, it checks this folder for MessagePack replay files (`.reply`) every five seconds. To add files from another folder, select them with **Import replays** or drag them onto the window. Files with identical contents count as one match, even if their names or locations differ.

## Reading your match history

**Game statistics** shows each card's life damage, aura damage, play count, and the number of times it was covered to pay for a basic action. Each tab lists cards with a positive value in descending order. Your cards appear on the left and your opponent's on the right. The number at the right of each row is the card's value for the selected statistic.

- To share a single deck, click **📤 Export** beside the goddess names in its header. To share both decks side by side, click **Export** beside the match summary in **Opponent Goddesses**. Each deck header shows the two active goddesses followed by the dimmed, banned goddess. Choose whether to copy the image to the clipboard or save it as a JPEG.
- **Opponent Goddesses** lists matches played with the selected trio, most recent first. The line below the opponent's candidates summarizes the game from your perspective, for example `Went first · Cycle 2, turn 12 · L`. The right edge shows how many days ago you played. Your deck starts on cycle 1 and advances one cycle each time you finish a reshuffle. Select a row to open that match's statistics and decks.
- **ALL** includes every eligible match. Select up to three goddesses to find matches where all of them were among your candidates, including any who sat out. Each goddess filter includes her base and alternate forms. Selecting a fourth goddess clears the earliest selection.
- Each candidate trio appears once in the left panel. A record of `3-1` means three wins and one loss. The teal part of the ring represents your win rate. Draws and interrupted matches are excluded from the calculation. A trio with no wins or losses has a neutral ring.

## Viewing match decks

The circle before a card name shows its main type: red for Attack, blue for Action, and green for Enchantment. A card with the Reaction (purple) or Full Power (yellow) subtype has a circle split along the line from one o'clock to seven o'clock, with the main color above and the subtype color below. The counts beside **Normal cards** and **Special cards** show how many cards have each color combination. A dual-type card counts once. A hollow circle marks an unknown type.

The left panel orders your trios by the last time you played each one and shows all three candidates at full brightness. The middle panel dims the opponent's benched goddess for each match. The right panel shows the two active goddesses and the deck for each player. Selecting another match updates both decks. Hover over a card row to see its name and a larger image. If the image is unavailable, the app displays the card name and identifier.

**Confirmed** and **Partially confirmed** describe how much of a deck the app could identify from the starting card zones. In an AI match where the opponent's starting cards are unavailable, the app shows identifiable cards from the AI configuration and labels them **AI setup list · deck unconfirmed**.

## Card analysis API

The app analyzes MessagePack replays in a Web Worker. Node.js tools can call the same decoder through `core/replay.ts`. Each entry in `Cards` contains the side (0 for you, 1 for your opponent), card ID, aura damage, life damage, plays and basic-action covers. Damage is the net loss of crystals from the target during each resolution interval. Responses suspend the original card and recovery offsets losses from the same resource within the interval. The lower-level `statistics` function also returns the underlying events, including unidentified cards.

```ts
import { readFile } from 'node:fs/promises';
import { analyze } from './core/replay.ts';

const game = analyze(await readFile('match.reply'));
const myLifeDamage = game.Cards.filter(([side, , , life]) => side === 0 && life > 0)
  .sort((a, b) => b[3] - a[3]);
```

## Options and artwork

- Open **Options** on the right of the title bar to select the system language, Korean, Japanese, or English. On first launch, the app uses the system display language and falls back to English for unsupported languages. It remembers an explicit language choice on subsequent launches.
- Zoom ranges from 75% to 200%. Use `Ctrl` + `+` or `Ctrl` + `-` to move one step, and `Ctrl` + `0` to return to 100%. In windowed mode, the window resizes with its contents within the monitor's work area. When maximized, only the contents change size.
- On first launch, the app downloads the official Commons ZIP in the background. You can browse your matches during the download. Thumbnails appear in the open deck when the images are ready. Images are cached in the app data directory’s `commons-cards` subfolder for future launches. Download progress appears at the right of the menu bar and in **Options**.
- The Korean interface also downloads 251 Korean card images for 재연 1-2 from [YoniCodex](https://yonicodex.com/), starting with the selected match. The app requests public WebP files directly and caches them under `artwork/ko`. Changing the language pauses new Korean requests and keeps the cached files. Japanese and English use the Commons images.
- A matching custom image takes priority. For replay version 4117 the Korean interface prefers Korean artwork for that printing, then Japanese artwork for the same card code. Other or unknown versions prefer the matching Japanese code. When an exact match is missing, the app can display a different printing with a tooltip warning.
- The app updates an existing image cache once after an upgrade. When the season in a replay differs from the printed card's season, it uses verified filename mappings. If another printing of the same card is shown, the list and preview indicate **Other edition artwork**. Printed effects can vary between editions.
- If a download is interrupted, restart the app to retry. Previously configured custom image folders remain in use.
- Language, zoom, and image folder settings are stored in `settings.json` in the app data directory.

This is an unofficial fan tool for [桜降る代に決闘を](https://furuyoni.sekiseiro.com/). Card names are taken from Furuyoni Digital. Artwork credit: **ふるよに再演コモンズ/BakaFire,TOKIAME**. The app loads artwork from its local cache or a folder you choose. [Commons terms of use and downloads](https://furuyoni.sekiseiro.com/re/add-contents/commons/) · [Fan work guidelines](https://furuyoni.sekiseiro.com/re/add-contents/guidelines/)

## Replay storage and read errors

The app data directory is `%LOCALAPPDATA%\furuscope` on Windows and `~/Library/Application Support/furuscope` on macOS. Set `FURUSCOPE_DATA` to use a custom directory. The app stores the selected replay folder path in `folder.txt` and copies manually imported replays into the adjacent `imports` subfolder, so they remain in your history after a restart or a change of watched folder.

If the game is still writing a replay, the app retries on the next scan. A file that cannot be read does not prevent other matches from appearing in your statistics.

## Building from source

Install Node.js 24, stable Rust, and the [Tauri platform prerequisites](https://v2.tauri.app/start/prerequisites/). Install the CLI with `cargo install tauri-cli --version "^2" --locked`, then run the following from the project root:

```sh
npm ci
npm test
npm start
```

The frontend build generates `out/` from the UI and analysis worker. Tauri embeds those files when packaging.

The checked-in `data/card-artwork-ko.json` contains YoniCodex source paths and SHA-256 hashes. To refresh it after the web project's card sync, run `node scripts/import-korean-art.mjs ../furuyoni-server/web`. This checks each cached original against the published WebP. Review upstream artwork changes and hosting permissions before releasing an updated mapping. Ordinary builds only need this repository.

Run `npm run package` on the target operating system. The standalone Windows executable is `src-tauri/target/release/furuscope.exe`. The macOS disk image is in `src-tauri/target/release/bundle/dmg/`. GitHub Actions packages Windows x64 and Apple Silicon builds. The macOS build is unsigned and has not been notarized.

## Portable Windows releases

Windows x64 checks for updates on launch and from Options. Downloads stay in memory until the user chooses to restart. Closing the app discards a pending download. Keep the executable in a writable folder. A temporary copy beside it verifies the signed release again, replaces the original after exit and waits up to 60 seconds for the journal UI to initialize. On launch failure it restores the previous executable. The profile stays in place. If automatic installation fails, download the [latest executable](https://github.com/amane-yurina/furuscope/releases/latest/download/furuscope.exe) manually.

### One-time configuration

1. Keep the existing Git-ignored Ed25519 key `update-key.pem` in a trusted local checkout and back it up securely. The public key is pinned in `scripts/update-release.mjs`. Local builds sign automatically when the matching key is present.
2. CI uses only the public key. Remove any previously configured update signing secrets from GitHub. Never publish the unsigned manifest.
3. Install the Windows SDK with MakeAppx for local builds. Configure the Store identity below.

### Publishing

For local update tests, edit only the version in a copy of the matching version.json and run `npm run sign -- artifacts/windows --ignore-version`. This signs the manifest version without comparing versions. Size, SHA-256 and key checks still apply. The executable keeps its embedded version, so it may prompt again after restart.

The portable updater fetches [version.json](https://github.com/amane-yurina/furuscope/releases/latest/download/version.json) from the latest public GitHub release. After verifying the signature and comparing versions it downloads `https://github.com/amane-yurina/furuscope/releases/download/v{version}/furuscope.exe`. The signed version pins the executable even if another release becomes latest during the update.

1. Match Cargo, Tauri and npm versions and push a matching stable tag such as `v1.0.5`. The Windows release workflow creates a draft containing `furuscope.exe` and uploads the `unsigned-windows` Actions artifact.
2. Extract the artifact from that same trusted run into `artifacts/windows`. From a trusted local checkout of the tagged version run `npm run sign -- artifacts/windows`. This signs version.json without rebuilding the executable.
3. Attach the signed `version.json` to that draft next to the original `furuscope.exe`. Verify the tag, asset names and SHA-256. Publish as the latest stable release. Never replace a published executable in place.
4. Confirm both public downloads work without login. Older clients that still check furuscope.com need a one-time manual download of the first GitHub-enabled release. Store installations continue updating through Microsoft Store.

To withdraw a release, mark the previous complete release as latest. Already upgraded clients need a higher version for fixes.

## Microsoft Store (Windows x64)

In Partner Center, open the MSIX product and select **Product management → Product identity**. Copy these values exactly into local environment variables or GitHub Actions repository variables.

| Variable | Partner Center field |
| --- | --- |
| MSIX_PUBLISHER | Package/Identity/Publisher (include CN=) |
| MSIX_PUBLISHER_DISPLAY_NAME | Package/Properties/PublisherDisplayName |

Run `npm run package` on Windows. Both Windows workflows include `furuscope.msix` alongside the two portable files. The Store identity name is fixed at `amane-yurina.furuscope`. With the default publisher `CN=8A82F693-DF8B-4160-8A2D-B28769E75642` the package family is `amane-yurina.furuscope_v48hf9gc5cp98`. The publisher display name defaults to `amane-yurina`. The app appears as `Furuscope`. Run `.\scripts\package-msix.ps1` to repackage the local release or `.\scripts\package-msix.ps1 -ReleaseDirectory .` for a matching exe and version.json extracted into the repository root.

Submit only `src-tauri/target/release/furuscope.msix` to Partner Center. The package is unsigned locally. Microsoft Store handles signing and distribution. The full-trust desktop capability supports the existing Win32 app and local replay access. Increment the app version for subsequent submissions. The fourth package version component stays zero. With Windows package identity the app disables the portable updater and Microsoft Store manages updates. Verify the Store settings label and replay access on a Store flight before publishing.

### Regression checks

The Node test suite uses generated MessagePack fixtures. To also compare the parser against the captured WPF results for 66 development replays, run the following from the project root:

```sh
node test/parity.ts "/path/to/sample-replays"
```

Only expected results are included in the repository. See [PROGRESS.md](PROGRESS.md) for platform validation and migration status.
