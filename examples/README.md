# Extensions

Subarashi Player extends through folders holding an `extension.toml` manifest.
Extensions live in the player's config directory:

- macOS: `~/Library/Application Support/SubarashiPlayer/extensions`
- Windows: `%APPDATA%\SubarashiPlayer\extensions`

Copy `twilight-pack` there and restart the player: its wallpaper appears in the
settings drawer and its colour pairs in the colour list.

## Theme packs

Data-only extensions: wallpapers (image files) and colour pairs.
These fully work today.

```toml
[extension]
id = "my-pack"          # unique, lowercase
name = "My Pack"
version = "1.0.0"
kind = "theme-pack"

[[wallpapers]]
name = "Evening"        # shows in the settings drawer
file = "evening.png"    # png or jpeg, beside the manifest

[[color_pairs]]
name = "Ink & pearl"
left = "#2c3e50"        # left hand colour
right = "#ecf0f1"       # right hand colour
```

## Integrations — the seam ahead

The second kind of extension is the integration: code that talks to the
player. AI support, a YouTube uploader, editor integration. Their manifests
are already recognised, and the event stream they will subscribe to already
exists inside the player (every play, pause, seek, note and song-load is
published on the bus — see `src/events.rs`). What lands next is the execution
engine: running the extension as a process or as wasm, with the capabilities
it declares.

```toml
[extension]
id = "my-uploader"
name = "YouTube uploader"
version = "0.1.0"
kind = "integration"

[integration]
engine = "process"      # or "wasm"
entry = "uploader"
capabilities = ["events.subscribe", "video.frames", "network"]
```

Today the player logs these as "recognised — integration engine coming soon"
and keeps them inert, so a manifest written now will light up when the
engines land without any format change.
