# Taking part

Thank you for wanting to. There is something for everyone here, also if you don't
write programs.

## Something is wrong, or missing

[Open an issue](https://github.com/jviars/Utakey/issues/new/choose). For something
wrong, say what you did, what happened, and which computer you have. If it is about
one piece of music, attach the file, as long as you may share it.

## Make an extension

Often what you want doesn't need a change to the app. An
[extension](examples/README.md) can show panels, write on the notes, bring sounds
and wallpapers, and set up practice, in any language.

## Translate, or read over a translation

The app is only in English so far. [The plan](docs/languages.md) says what comes
first and who is needed.

## Change the app

For more than a small fix, open an issue first, so that nobody works in vain.

1. `cargo run` starts it. [Building it](docs/building.md) says what you need, and
   `src/harness.rs` how to have it take its own picture.
2. Keep to the style around you: short functions, comments that say why in plain
   English, British spelling, and tests with a sentence for a name.
3. Before you send it:

   ```
   cargo test
   cargo clippy --all-targets
   ```

4. If it can be seen, put a picture in the pull request.
5. If it needs a new library, choose one whose licence goes with the AGPL v3, and run
   `python3 tools/make_notices.py`.

Don't name other products in the code, the app or its pictures unless a licence or
a file format asks for it. Music, sounds and pictures have to be free to pass on:
say where they come from.

Utakey is under the [AGPL v3](LICENSE), and what you send in comes under it too.
