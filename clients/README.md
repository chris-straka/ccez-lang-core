# Words client 0.3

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

## Vocabulary updates

The Kotlin client includes `WordChanges({ server }) { refresh() }`. Keep one
instance, start it on screen and stop it when hidden. Callbacks run on a worker.
It watches only an opaque token. A new token requests ordinary sync, which
keeps the existing durable cursor and retry rules. A heartbeat never advances
that cursor or transfers vocabulary. Older servers can use ordinary sync alone.

## Android routing

Use Kotlin 0.3.6 with the Words Android provider. This patch preserves
the 0.3.0 selection, response and save interfaces. The other bindings
remain available at 0.3.0.

Ask Words for the exact occurrence first, even when Android reports no
public internet. A transport failure or unavailable upstream can use
the trusted Words app's resolver if enabled. Keep private fields and
cloud opt-outs private. Stop on rejected input, authorization failures,
uncertainty or conflict. Never try another model to evade those results.
The device's dictionary is for provisional display only.

Only the trusted Words app invokes `SelectionPrompt(selection).request()`
for direct inference. It owns authorization, transport, limits, validation
and handoff to the service. Use `parse(content)` on the raw assistant
content. An `UncertainSelection` ends the lookup. A malformed or mismatched
reply raises `IllegalArgumentException`. Neither can change vocabulary.
The prompt is a verbatim copy of the service's `selection-v1.txt`. Keep
that file, the Kotlin task and the prompt version in sync.

## Packages

- Rust uses `ccez_lang_core::words_client` from the git tag. Run
  `cargo test --locked words_client`.
- Kotlin/JVM uses `uk.ccez:words-client:0.3.6`. Resolve only that module with
  a Gradle Ivy repository at `https://github.com/chris-straka/ccez-lang-core/releases/download`
  and artifact pattern `v[revision]/[artifact]-[revision].[ext]`, with artifact
  metadata. Android supplies org.json. To test and build the plain JVM jar,
  set `JSON_JAR` to the path to org.json and run `clients/kotlin/build.sh /tmp/out`.
- SwiftPM uses the product `WordsClient` at the same git tag.
  Run `swift test` from the repository root.
- TypeScript uses `@ccez/words-client` from the release asset
  `words-client-0.3.0.tgz`. In `clients/typescript` run `npm ci`, `npm test`
  and `npm pack`, then remove the npm scope prefix from the archive name.

Publish each changed binding and its checksums from the tested tag.
Never replace files in an existing release.
