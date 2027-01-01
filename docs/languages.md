# Spanish, Japanese and Mandarin: the plan

This was the plan before the work began. The groundwork and Japanese are now in the
app; Spanish and Mandarin are not. What follows is kept as the plan for them, and
for what around the app still has to be done.

## Decided

- **Spanish is neutral Latin American Spanish** (`es-419`), with "tú" and no words
  that belong to one country. It is what `es-US`, `es-MX` and every other Spanish
  get, Spain included, which can have a few words of its own later (`es-ES`).
- **Mandarin is in**, in simplified characters (`zh-Hans`). Whether the app can be
  had in China at all is looked at under step 4.

## To decide first

1. **Traditional characters as well?** Taiwan and Hong Kong read those (`zh-Hant`).
   They are not the simplified ones with other letters: many words differ too, so it
   is a table and a font of its own. Recommended: later, if people ask.
2. **American English too?** The app's English is British (colour, favourite,
   practise). American readers would get a small table with only the words that
   differ. It is cheap once step 1 below is done.
3. **Who reads it over?** Each language needs a native speaker who plays the piano.
   Words like bar, voice, touch, take and pedal have one right translation in music
   and several wrong ones.

## Step 1: words apart from code, still only in English

The largest step, and the one that makes every later language cheap. There are
roughly 1,200 to 1,600 pieces of text in `src/`, about 200 of them with a number or a
name inside, and more in the manifests of the extensions.

- One table per language, `assets/words/en.toml` and so on, built into the app. In
  the code, `say("key")` or `say!("key", n = 3)`.
- Whole sentences with gaps in them, never pieces put together. That includes the
  lists ("MIDI, MusicXML or MP3") and the practice line under the title.
- Plurals by rule for each language: English and Spanish have one and many,
  Japanese has one form. Today they are written by hand where they are needed.
- **Names that code depends on come apart from names people read.** Today some are
  one and the same: the ids of menu commands are made from their names, a few places
  compare with a displayed word, and the menu bar finds "Window" and "Help" by name.
  Translate those as they are and things stop working.
- `title_case` for the Mac's menus is only for English.
- Dates, "Yesterday", day names, times and decimal commas go through one place.
- The search in Settings has its other words in `src/pane/seek.rs`, by English
  label. Each language brings a list of its own.
- The setting: Settings → General → Language, with "System" first. It changes at
  once, without opening the app again.
- Tests: every language has every key and the same gaps; no key is left unused; and
  a pretend language a third longer than English, to take pictures of every screen
  and find what is cut off.

Done when the app looks exactly as it does now and all its text comes from `en.toml`.

## Step 2: Spanish

- The letters are all in the bundled font already.
- Text gets 20 to 30 percent longer. At risk: the segments and buttons side by side
  in Settings, the player's top row, the side of Home, the columns of the list.
- Note names: Do Re Mi to begin with, since that is how they are taught. The app has
  them already ("fixed-do"); they only become what a new Spanish user gets.
- Search has to find "según" when somebody types "segun".
- The four starter pieces get Spanish titles where there is one, as names only.

Done when every screen is right in pictures at the smallest window size, and a
pianist has read it over.

## Step 3: Japanese

Harder, for reasons that have little to do with translating:

- **Letters.** The bundled font has no kana or kanji. Today the app borrows a font
  from the computer: on a Mac the first it finds is made for Chinese, and draws some
  kanji the wrong way for Japanese; a bare Debian may have none at all. Bundle a free
  Japanese font (SIL Open Font License) in two weights. It adds several megabytes.
- **Lines.** Text is broken only at spaces, and Japanese has none. It needs breaking
  between characters, but never before 。、）or small kana, nor after （.
- **Typing.** Kana become kanji in a small window of the system while you type. The
  window library the app is built on has no support for that on the Mac, and
  probably none on Linux; Windows has to be tried. It matters in search and in the
  names of pieces. First try it on each system, then decide between adding it to the
  library and an ordinary system text box for names. **Do this before translating**:
  it is the one part that may turn out large.
- Note names: ドレミ or ハニホ for labels, both offered.
- Labels without small capitals, and a little more height for a line.

## Step 4: Mandarin

Most of the work is that of Japanese, so it comes after it and is much smaller:

- **Letters.** The same signs are drawn differently in Japan and in China, so it needs
  a font of its own, also free (SIL Open Font License), in two weights and several
  megabytes large. Both fonts in every download may be too much: then the app fetches
  the one it needs, as it does with pianos, or uses the computer's own until it has.
- **Lines** are broken as in Japanese, with the Chinese signs 。，、；：）》 never first.
- **Typing** goes through the same small window of the system. Search should find a
  piece by its pinyin too, "kanong" for 卡农, as people there expect.
- **Plurals** have one form, but things are counted with a word between: 3 首曲子,
  5 个音.
- **Note names.** Numbers are what many people there learn first, with 1 for the
  first note of the key. The app has them already ("scale numbers"). Offer those, C D E
  and Do Re Mi, and begin with C D E.

### Can people in China get it?

As far as could be found, yes, but not comfortably. This is what was read in December
2026, and it is not legal advice.

- **GitHub isn't forbidden there, but it is unreliable.** There is no blanket block.
  Tests from inside the country find it disturbed most of the time, and the addresses
  that files come from sometimes too. Somebody there needs patience or a second place.
- **Nothing was found that forbids a free program for the computer** that works by
  itself and has no accounts. The registration that has been asked for since 2023 is
  about apps for phones and about the shops that offer them. A phone version, or a
  place in a Chinese app shop, would be another matter: ask somebody who knows the law.
- **What the app downloads comes from abroad.** The pianos come from two addresses,
  one of them GitHub, and the models of MP3 to MIDI from a third that is probably
  blocked; that wasn't tested. The app itself, its own piano and everything else work
  without a connection.

So before telling anybody there about it:

- A second place for the app, the pianos and the models that can be reached from
  China. The app tries one and then the other. Public code on a Chinese host is read
  by its staff before it appears.
- Every download says plainly when it can't be reached, and can be done by hand with
  a file you got elsewhere. For pianos that works already, with "Add a SoundFont".
- Someone in China tries all of it once.

## Step 5: around the app

- The README, the pages of the bundled extensions, the starter pieces.
- Extensions of others: a manifest may bring its words in more languages, and shows
  its English ones otherwise.
- What an extension or an assistant asks for by name stays English everywhere.

## In which order

1. Try typing Japanese and Chinese on each system (a small test, and the largest unknown).
2. Step 1 in one go, since half of it helps nobody.
3. Spanish, out to people.
4. Japanese.
5. Mandarin, once there is a second place for the downloads and someone in China has
   tried it.
