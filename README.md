# klatka

> [!WARNING]
> This app is AI slop. It works for me, but I don't promise it will work for you. I haven't read the code and take no responsibility for it. Use at your own risk.

Film strip scanning app written for one specific setup: a **Nikon Coolscan V ED (LS-50)** with the **SA-21** strip adapter. It is not a general-purpose scanning app.

Linux only. The scanner is driven by [nkscan](https://github.com/activexray/nkscan), which talks to it directly over USB, so your user needs access to the scanner's USB device (e.g. a udev rule).

## Features

- Strip preview: when a strip is inserted, the scanner's 97 dpi thumbnail of the whole strip is taken and shown.
- Scanning: a full-size scan area is placed on each frame the scanner detects and centred on the photo where its edges show in the thumbnail; drag the enlarged preview to move its area along the strip, switch off the ones you don't need (others may then cover them), pick a resolution and scan. Areas moved after a scan can be rescanned on their own.
- Colours: pictures are shown as positives for the chosen film type (colour negative, B&W negative or positive). It can be changed at any time, also after scanning. It also sets the exposure of the next scan.
- Focus: the scanner focuses each frame on the circle, which starts in the middle; drag it elsewhere, e.g. when curled film leaves part of a frame soft. A circle moved after a scan takes effect with "Rescan changed".
- Matching colours: all cropped frames of a strip scanned at the same exposure share their colours and contrast; switch this off to fit each frame on its own. A frame reaching far beyond the others, e.g. badly overexposed, doesn't change their look. Correct the crops before saving, as each crop may change the others' colours. The darkest and brightest 0.1% of the samples within the crop, its outermost 2% aside, are clipped, so single hot or dead pixels don't flatten the contrast.
- Dust removal: on unless switched off before a scan, it also reads the infrared channel and rebuilds the dust and scratches found there. Not for B&W negatives, whose silver blocks infrared too, and risky for Kodachrome. The uncleaned scan isn't kept.
- Cropping: each finished scan gets a suggested crop around the 36 × 24 mm photo (half-frame and panoramic cameras are not catered for); drag the edges, corners or inside of the frame to correct it. Each scan has its own crop, kept when it is rescanned, and stays whole in memory; moving its area resets the crop. Finished frames can be cropped, rotated and saved while the rest are being scanned.
- Saving: every switched-on frame with a cropped scan becomes a 16-bit TIFF at full resolution, looking as on screen: a positive of the chosen film type, cropped and rotated. B&W film is saved in gray. An sRGB or matching gray ICC profile is embedded, with the scanner, scan time and film type. Files go to `klatka` in your pictures directory, in folders by the strip's place in your albums: `NR/001/2/NR_001_2-3.tiff` is album NR, page 001, row 2, frame 3. The next strip can go in while files are being saved. Existing files are only replaced after asking.
- A scan that comes back incomplete is discarded with a warning, and the other frames are scanned on.
- Cancel, which keeps the frames already scanned, and Eject, which asks first when scans are not saved. Closing the window ejects the strip too, and also asks first during a scan or a save.

| Key         | Action                                                             |
| ----------- | ------------------------------------------------------------------ |
| ← →         | Previous / next frame                                              |
| Shift+← →   | Move the scan area by one step (0.26 mm)                           |
| X           | Switch the shown frame off / on                                    |
| R, Shift+R  | Rotate the view right / left                                       |
| C           | Next film type: colour negative, B&W negative, positive            |
| Ctrl+scroll | Zoom the view; plain scrolling then moves it (with Shift sideways) |
| Esc         | Cancel the scan                                                    |
| E           | Eject                                                              |
| ?           | Show the shortcuts                                                 |

Scans are shown downscaled and kept in memory at full resolution (about 140 MB per frame at 4000 dpi) until the strip is taken out.

## Usage

```sh
nix run github:sm0qs/klatka
```

Or add it as a flake input and install `inputs.klatka.packages.x86_64-linux.default`.

## Development

Requires [Nix](https://nixos.org) with flakes enabled and [direnv](https://direnv.net).

```sh
direnv allow
pnpm install
dev # cargo tauri dev
```

Without direnv:

```sh
nix develop
```

## License

[MIT](LICENSE)
