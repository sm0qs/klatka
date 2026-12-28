# klatka

> [!WARNING]
> This app is AI slop. It works for me, but I don't promise it will work for you. I haven't read the code and take no responsibility for it. Use at your own risk.

A personal film strip scanning program, built for my own requirements and hardware, not a universal scanning app: a **Nikon Coolscan V ED (LS-50)** with the **SA-21** strip adapter, on Linux only. [nkscan](https://github.com/activexray/nkscan) drives the scanner over USB, so your user needs access to the USB device (e.g. a udev rule).

## What it does

- Previews the strip, places a scan area on each frame and suggests a crop.
- Scans colour negative, B&W negative and positive film, with optional infrared dust removal.
- Saves frames as 16-bit TIFFs to `klatka` in your pictures directory, named by name, page, row and frame: `NR-001/NR-001_R2_F3.tiff`.

Press `?` in the app to see the keyboard shortcuts.

## Usage

```sh
nix run github:sm0qs/klatka
```

## Development

Requires [Nix](https://nixos.org) with flakes enabled.

```sh
nix develop # or: direnv allow
pnpm install
dev # cargo tauri dev
```

## License

[MIT](LICENSE)
