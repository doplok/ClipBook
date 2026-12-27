<p align="center"><img src="media/banner.png" alt="ClipBook" width="420"></p>

# ClipBook

**A frame-by-frame animation app for Android.** Draw, animate, add sound and export, all on your phone.

**[Download the APK](../../releases)** · Android 8.0 or newer · English and Portuguese

<p align="center">
  <img src="media/welcome.png" alt="Welcome screen" width="24%">
  <img src="media/editor.png" alt="Editor" width="24%">
  <img src="media/tweening.png" alt="Introduction to tweening" width="24%">
  <img src="media/export.png" alt="Export screen" width="24%">
</p>

## Features

**Draw**
- Four brushes: Brush, Pencil, Airbrush and Textured, each with its own settings
- An eraser with the same four types
- Stabilizer, finger pressure, fill, text and ruler
- Lasso to move, rotate, stretch, warp and change perspective
- Layers with opacity, blend modes and masks
- Onion skin and up to 40x zoom

**Animate**
- A timeline you flip through with your finger, like a real flipbook
- Loops, and frames that last as long as you want
- Inbetween: draw the path and the app creates the frames in between
- Tweening layers at 30 or 60 fps, with a speed graph
- Move, split and stretch tweens right on the timeline
- Axis lock to drag only sideways, or only up and down
- Camera with position, zoom and rotation, at your project's fps, 30 or 60

**Symbols**
- Turn a drawing or an animation into a symbol and reuse it
- Color, shadow, blur and glow for each copy
- Library with folders

**Sound**
- Import mp3, m4a, wav, ogg or flac
- Record your voice while the animation plays

**Export**
- MP4 video, GIF and PNG images, with transparent backgrounds for GIF and PNG
- Sparrow v2 or JSON spritesheets

**Import**
- FlipaClip projects (`.fc`). Some effects may not carry over.

## Installation

1. Download the APK from **[Releases](../../releases)**.
2. Open the file on your phone.
3. If Android asks, allow installing apps from this source.

To update, install the new version over the old one. **Do not uninstall first**, or your projects will be deleted.

## Privacy

ClipBook does not request internet access. The microphone is only used when you record audio.

## Found a bug?

ClipBook is still in development and may have bugs. If you find one, open an **[Issue](../../issues)** and tell us what happened, your phone model and your Android version.

## For developers

Run on desktop:

```bash
cargo run -p clipbook_app --release
```

Run the tests:

```bash
cargo test --workspace
```

Build the APK (requires the Android SDK, NDK, JDK 17 and cargo-ndk):

```bash
scripts/compilar_apk.sh release
```

## Disclaimer

ClipBook is an independent project. It is not affiliated with FlipaClip or Adobe.

## License

ClipBook is licensed under the [GNU GPL v3.0](LICENSE). The ClipBook name and logo are not covered by this license and may not be used in modified versions.

Made by **doplok**.
