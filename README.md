# Viyal

A fast, open-source icon manager for macOS.

![Viyal showing the Vadivam icon set](assets/screenshot.png)

- Keep SVG and PNG icons in one library, sorted into sets, groups and tags
- Find any icon in milliseconds, even in a library of 50,000
- Copy as SVG or JSX, or drag straight into Figma, Finder or your editor
- Install free icon sets from Iconify
- Export at any size and colour

![Searching the Vadivam set in Viyal](assets/demo.gif)

## Install

```sh
brew trust praveenjuge/tap
brew install --cask praveenjuge/tap/viyal
```

Or grab the DMG from [Releases](https://github.com/praveenjuge/viyal/releases). Needs macOS 15 or later.

## Build

```sh
cargo run -p viyal-app
```

Built in Rust with [Rune](https://github.com/anomalyco/rune). MIT licensed.
