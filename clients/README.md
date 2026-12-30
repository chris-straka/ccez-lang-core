# Words client 0.3.0

The Kotlin, Rust, Swift and TypeScript bindings use the same HTTP contract.
Words owns interpretation, caching, status and vocabulary writes. Apps own
the explicit gesture, display, consent, transport and retry queue.

1. Build a selection from the exact displayed term and its UTF-16 start
   in the sentence. Include the language and optional translation. A language
   or spelling alone does not identify an occurrence.
2. On an explicit tap, preview with POST `/review/selection`. Read `word`,
   `meaning` and `status` from the response. Discard replies for old taps.
3. Reuse the identical selection for a status change. Pass the displayed
   reading as `expectedWord` and `expectedMeaning`. These fields can reject
   a stale save but cannot choose or override a meaning. Status is `learning`,
   `known` or `new`. Queued changes preserve the original `at` in Unix ms.
4. On HTTP 409 refresh and let the learner decide. Do not automatically
   repeat without the expected pair. Treat 400 and 422 as invalid or unclear
   selections. An offline reference definition is never an approved reading.
   A legacy queue entry or an explicit save without a displayed interpretation
   can still ask Words to resolve the occurrence for the first time.

No preview writes to the deck. Never prefetch from private fields, log the
body, or send a passage in place of one sentence. Snippet sync has its own
explicit opt-in and uses the same guard on a learn operation.

## Packages

- Rust uses `ccez_lang_core::words_client` from the git tag. Run
  `cargo test --locked words_client`.
- Kotlin/JVM uses `uk.ccez:words-client:0.3.0`. Resolve only that module with
  a Gradle Ivy repository at `https://github.com/chris-straka/ccez-lang-core/releases/download`
  and artifact pattern `v[revision]/[artifact]-[revision].[ext]`, with artifact
  metadata. Android supplies org.json. To test and build the plain JVM jar,
  set `JSON_JAR` to the path to org.json and run `clients/kotlin/build.sh /tmp/out`.
- SwiftPM uses the product `WordsClient` at the same git tag.
  Run `swift test` from the repository root.
- TypeScript uses `@ccez/words-client` from the release asset
  `words-client-0.3.0.tgz`. In `clients/typescript` run `npm ci`, `npm test`
  and `npm pack`, then remove the npm scope prefix from the archive name.

When cutting a new version, publish the tested jar and tgz together with
their checksums on the same commit as the Swift and Rust sources.
