# ccez-lang-core

The language-learning core the owner's apps share, in Rust: ccez-keys
(the Android keyboard) first, ccez-tube and ccez-lang later. Pulled out
of ccez-tube's core; nothing in it touches YouTube.

- **Words** (`words`, `dict`): the offline dictionaries ccez-lang builds
  (Wiktionary via kaikki, JMdict, CC-CEDICT), packed on the device and
  read a block at a time; a line cut into words with readings laid over
  them (furigana and pitch accent for Japanese, pinyin for Chinese); a
  word's entry with its meanings, dictionary form, gender and article.
  `romaja`: Korean as written and as it sounds.
- **Statuses** (`status`): Learning / Known / New for every word, kept
  on the device and synced with ccez-words (the owner's server; its
  address is the app's setting). Newest change wins per word.
- **AI** (`ai`, `correction`): one small streaming client for an
  OpenAI-style `chat/completions` server (DeepSeek's `deepseek-flash` by
  default; the address and model are the app's settings, so another
  model is a settings change), the prompts the apps share, and
  ccez-llm's corrections (a correction block and a word diff). Two
  modes: `Quick` (corrections, glosses, tips, translation: thinking
  off) and `Ask` (a chat: DeepSeek's lowest thinking, and its own web
  search and link reading, with what it looked up in the reply).

## Default models

The Words hub resolves the built-in Flash and Pro aliases at request time.
For direct DeepSeek requests, the optional `modelDefaults` in a normal
word sync refreshes `Statuses::deepseek_models()`, including on an empty
delta. Use `resolve(url, model)` to apply the Flash default to a direct
request. Leave an explicit choice or custom provider alone. The last valid
names survive restarts and outages. This metadata contains no URLs or keys.

## Selections

Use the [Words client](clients/README.md) for tap previews and vocabulary saves.

Use `selection::selected(text, start, end)` for an exact word or phrase.
Offsets are UTF-16 with an exclusive end. The result contains the selected
term and an optional cue of at most 360 characters. The cue's `start` is
the UTF-16 offset in its own sentence after normalizing spaces. Long
sentences keep the text around the tap. Use `selection::usage`
for a known surface form in a caption. `Statuses::learn_in` retains this
cue for offline saves and drops it after acknowledgement. Keep the full
passage local unless the learner explicitly saves a snippet.

## Use

    [dependencies]
    ccez-lang-core = { git = "https://github.com/chris-straka/ccez-lang-core", tag = "v0.3.0" }

Features: `net` (default: sync and the AI client, over rustls),
`ja` (Japanese words and furigana with lindera; IPAdic's files are read
from `root/ipadic` at run time, not built in), `uniffi` (UniFFI
derives on the records, for an app that hands them to Kotlin).

    let words = Words::new(dir);                       // packs live here
    words.install("fr", Path::new("fr.tsv.gz"))?;      // once, off the main thread
    let line = words.tokens("ja", "猫が好きです");      // words + furigana
    let entry = words.lookup("fr", "allons", None);    // → aller, "to go"

    let statuses = Statuses::new(dir);
    statuses.set("fr", "maison", Status::Learning);
    let came = statuses.sync(server, "ccez-keys:phone").await?;

    let ai = ai::Ai::new(url_setting, model_setting, key);    // blank: DeepSeek
    let m = correction::correction_messages("fr", typed, "en", Some(replying_to));
    let reply = ai::chat(&ai, &m, ai::Mode::Quick, |_| {}).await?;
    let fix = correction::parse_correction(typed, &reply.text);   // text, why, diff

## Tests

    cargo test
    CCEZ_LANG_ASSETS=<folder with ja.tsv.gz, ja-pitch.tsv.gz, ipadic.zip> cargo test --release --features ja

Fixtures and examples are French, Japanese and Chinese. Android:
`cargo ndk -t arm64-v8a --platform 26 build --release`.

## Later

ccez-llm (`scripts/dict-build.ts`, binary `.dict.gz` packs) and
ccez-lang (`scripts/dict.ts`, the `.tsv.gz` lines this crate reads)
still build dictionaries in two formats from the same sources (kaikki,
JMdict; both download into `~/.cache/ccez-dict`). A candidate to merge
into one pipeline and one pack format.

MIT (LICENSE). Data credits: CREDITS.md.

`Statuses::sync_with` accepts an app-provided pull and push for the same
word protocol. It uses the existing cursor and pending changes. Return true
from push only after the server accepts the batch. Check `upload_pending`
to retry after an interrupted upload. An undo while a reply is missing
stays pending, even if it restores the last confirmed status. The cursor
advances only after incoming changes are saved.
