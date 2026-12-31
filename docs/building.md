# Building it

```
cargo run --release
```

It takes Rust 1.87 or later, and on Debian `libasound2-dev`, `libwayland-dev` and
`pkg-config`. Everything else is in the repository: the Canon in D, the pieces to
start with, the piano, and the fonts of the music and the app.

The extensions that come with it are beside the program in the packages. From a
checkout, say where they are: `UTAKEY_SHIPPED="$PWD/extensions" cargo run --release`.

## Packages and icons

The logo in `assets/branding` is the app's face: on a tile with round corners as
the icon, white or black as the computer is set, and with nothing behind it
inside the app. On a Mac the icon in the Dock changes while the app is open; when
it is closed it follows the icon style in System Settings, under Appearance. Windows
builds embed the icon in the exe automatically, and
`sh packaging/make_macos_app.sh` produces a real `Utakey.app`
with the icon in the Dock and the extensions inside. On Windows,
`sh packaging/make_windows_zip.sh` in Git Bash makes the zip (on a Mac too, with
mingw-w64), and on Debian `sh packaging/make_deb.sh` makes the package. GitHub can
do and test both when asked to (`.github/workflows/packages.yml`). Regenerate every icon from a new master with
`python3 packaging/make_icons.py` (needs Pillow).

## Movement

Movement (`src/motion.rs`) follows the Mac's "Reduce motion" setting, and
"Less motion" in Settings: with either on, everything goes where it goes at once.

## Extensions and their programs

`sh packaging/make_utaext.sh extensions/video-export` packs an extension's
folder into one `.utaext` file, in `packaging/dist/`, as **Pack it** does on the
page of one you are writing.

MP3 to MIDI runs a program of its own, from `programs/mp3-to-midi`. The packages
above build it too; to have it in a checkout, run `sh packaging/build_programs.sh`,
which fetches the newer Rust it needs.

## Where things are kept

Settings live beside your other app settings (`~/Library/Application
Support/Utakey` on macOS, `%APPDATA%\Utakey` on Windows,
`~/.config/Utakey` on Debian),
extensions in an `extensions` folder there.

## Tests, pictures and what is generated

`cargo test` runs the tests. `src/harness.rs` lists environment variables that
make the app run by itself and write a screenshot; `tools/make_wallpapers.py`
draws the wallpapers again (needs NumPy and Pillow). `tools/make_piano.py` prepares the
built-in piano, and `tools/make_notices.py` collects the licences of the libraries:
run that one again whenever a library is added or updated.
