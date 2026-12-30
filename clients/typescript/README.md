# @ccez/words-client

Use the same selection for the preview and the explicit save. The server
chooses the word and the meaning.

```ts
import { WordsClient, wordSelection } from "@ccez/words-client";

const words = new WordsClient(server);
const tap = wordSelection("fr", "sens", "Je me sens bien.", 6);
if (tap) {
  const reading = await words.preview(tap);
  // After the learner sees this reading and taps Learning
  await words.save(tap, reading, "learning");
}
```

Offsets count UTF-16 code units. A cue contains only one sentence and up to
360 units of text. A caller can pass an AbortSignal to cancel a stale preview.
For an offline edit, keep the cue, displayed word and meaning, desired status
and original time. Pass that time as `{ at }` when saving. If no preview
was available offline, resolve the cue before sending the edit.

On a 409 discard that edit, refresh the preview and wait for a new tap.
An ambiguous selection (422) is terminal too. A network failure can be
retried with the same cue and expected reading.

Run `npm ci`, `npm test` (requires Bun), and `npm pack`. The package
contains compiled ESM, TypeScript declarations and source.
