import { expect, test } from "bun:test";
import { SelectionError, WordsClient, selectionCue, selectionKey, wordSelection } from "./src/index";

const line = "Avant. 🎬 Le sens du mot que je sens ici. Après.";
const tap = wordSelection("fr-CA", "sens", line, line.lastIndexOf("sens"))!;
const reading = { word: "sentir", meaning: "feel", status: "new" as const };

test("one exact UTF-16 occurrence, including after an emoji", () => {
  expect(tap).toEqual({
    lang: "fr", term: "sens", sentence: "🎬 Le sens du mot que je sens ici.",
    start: "🎬 Le sens du mot que je ".length
  });
  expect(selectionKey(tap)).not.toBe(selectionKey(wordSelection("fr", "sens", line, line.indexOf("sens"))!));
  expect(selectionCue("sens", line)).toBeUndefined();
  expect(selectionCue("sens", line, 0)).toBeUndefined();
  expect(selectionCue("東京", "前。東京に行く。次。")).toEqual({ term: "東京", sentence: "東京に行く。", start: 0 });
});

test("a long passage is clipped without cutting through a surrogate pair", () => {
  const text = "🙂".repeat(300) + "je me sens bien " + "🙂".repeat(300);
  const cue = selectionCue("sens", text)!;
  expect(cue.sentence.length).toBeLessThanOrEqual(360);
  expect(cue.sentence.slice(cue.start, cue.start + 4)).toBe("sens");
  expect(cue.sentence).not.toMatch(/\p{Cs}/u);
});

test("preview sends only the occurrence, then save checks what was shown", async () => {
  const requests: unknown[] = [];
  const client = new WordsClient("https://words.test/", async (url, init) => {
    expect(url).toBe("https://words.test/review/selection");
    const body = JSON.parse(init!.body as string);
    requests.push(body);
    return Response.json({ ...reading, status: body.status ?? "new" });
  });
  const local = { ...tap, lemma: "sens", note: "private", status: "known" };
  const shown = await client.preview(local);
  expect(await client.save(local, shown, "learning", { at: 123 })).toEqual({ ...reading, status: "learning" });
  expect(requests).toEqual([tap, {
    ...tap, expectedWord: "sentir", expectedMeaning: "feel", status: "learning", at: 123
  }]);
});

test("client never retries a conflict, never accepts a changed reading, and rejects malformed input", async () => {
  let sent = 0;
  const client = new WordsClient("https://words.test", async () => {
    sent++;
    return sent === 1 ? new Response(null, { status: 409 }) : Response.json({ ...reading, meaning: "smell" });
  });
  await expect(client.save(tap, reading, "known")).rejects.toMatchObject({ status: 409, retryable: false });
  await expect(client.save(tap, reading, "new")).rejects.toMatchObject({ status: 409 });
  await expect(client.preview({ ...tap, start: -1 })).rejects.toMatchObject({ status: 400 });
  await expect(client.save(tap, { word: "sens", meaning: "" }, "known")).rejects.toMatchObject({ status: 400 });
  expect(sent).toBe(2);
  expect(new SelectionError(503).retryable).toBe(true);
  expect(new SelectionError(422).retryable).toBe(false);
});
