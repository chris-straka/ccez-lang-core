/** Shared wire contract for contextual vocabulary previews and edits. */
export type WordStatus = "new" | "learning" | "known";

export interface Cue {
  term: string;
  sentence: string;
  /** UTF-16 index in sentence, including when the spelling repeats. */
  start: number;
}

export interface Selection extends Cue {
  lang: string;
  translation?: string;
}

export interface Reading {
  word: string;
  meaning: string;
  status: WordStatus;
}

export type ExpectedReading = Pick<Reading, "word" | "meaning">;

export class SelectionError extends Error {
  constructor(readonly status: number) {
    super(status === 409 ? "The reading changed. Review it again." :
      status === 422 ? "Words couldn't identify that use." :
      status === 400 ? "Invalid selection." : "Words unavailable.");
    this.name = "SelectionError";
  }

  get retryable(): boolean {
    return this.status === 408 || this.status === 429 || this.status >= 500;
  }
}

const boundary = /[.!?。！？…\r\n؟।]/u;

/** Keep the tapped occurrence and its sentence, including for unspaced
 * scripts. If a legacy caller has no offset, refuse repeated spellings. */
export function selectionCue(term: string, text: string, at?: number): Cue | undefined {
  if (!term || term !== term.trim() || Array.from(term).length > 100 ||
    !/\p{L}/u.test(term) || boundary.test(term) || /[\p{Cc}【】]/u.test(term)) return;
  const pos = at ?? text.indexOf(term);
  if (!Number.isSafeInteger(pos) || pos < 0 || !text.startsWith(term, pos)) return;
  if (at === undefined && text.indexOf(term, pos + 1) >= 0) return;
  const head = text.slice(0, pos).split(boundary).at(-1)!;
  const tail = text.slice(pos + term.length);
  const stop = tail.search(boundary);
  const before = head.replace(/\s+/gu, " ").trimStart();
  const after = (stop < 0 ? tail : tail.slice(0, stop + 1)).replace(/\s+/gu, " ").trimEnd();
  // Bound the text in UTF-16 units and leave surrogate pairs intact at both edges.
  const room = 360 - term.length;
  const left = Math.max(Math.floor(room / 2), room - after.length);
  const prefix = before.slice(-left).replace(/^[\uDC00-\uDFFF]/u, "").trimStart();
  const suffix = after.slice(0, room - prefix.length).replace(/[\uD800-\uDBFF]$/u, "").trimEnd();
  const sentence = prefix + term + suffix;
  if (/[\p{Cc}\p{Cs}]/u.test(sentence)) return;
  return { term, sentence, start: prefix.length };
}

export function wordSelection(lang: string, term: string, text: string, at?: number): Selection | undefined {
  const cue = selectionCue(term, text, at);
  const base = lang.split(/[-_]/, 1)[0]!.toLowerCase();
  if (cue && /^[a-z]{2,8}$/.test(base)) return { lang: base, ...cue };
}

/** Only use within a view. It contains the selected sentence. */
export function selectionKey(s: Selection): string {
  return JSON.stringify([s.lang, s.term, s.sentence, s.start, s.translation ?? ""]);
}

function validText(value: unknown): value is string {
  return typeof value === "string" && value.trim().length > 0;
}

function validStatus(value: unknown): value is WordStatus {
  return value === "new" || value === "learning" || value === "known";
}

/** Inject a transport for native bridges or tests. The client holds no cache,
 * credentials, chat history or offline storage. */
export class WordsClient {
  constructor(
    private readonly server: string,
    private readonly send: typeof fetch = (...args) => fetch(...args)
  ) {}

  preview(selection: Selection, signal?: AbortSignal): Promise<Reading> {
    return this.request(selection, undefined, signal);
  }

  /** A save must agree with the preview. On 409 discard that edit and
   * present a fresh preview before accepting another explicit action. */
  async save(
    selection: Selection,
    expected: ExpectedReading,
    status: WordStatus,
    options: { at?: number; signal?: AbortSignal } = {}
  ): Promise<Reading> {
    const { at, signal } = options;
    if (!validText(expected?.word) || !validText(expected?.meaning) || !validStatus(status) ||
      (at !== undefined && (!Number.isSafeInteger(at) || at <= 0))) throw new SelectionError(400);
    return this.request(selection, {
      expectedWord: expected.word, expectedMeaning: expected.meaning, status, at
    }, signal);
  }

  private async request(
    { lang, term, sentence, start, translation }: Selection,
    edit?: { expectedWord: string; expectedMeaning: string; status: WordStatus; at?: number },
    signal?: AbortSignal
  ): Promise<Reading> {
    // Whitelist the wire fields. Callers can hold private metadata on a queued selection.
    if (!/^[a-z]{2,8}$/.test(lang) || !validText(term) || !validText(sentence) ||
      !Number.isSafeInteger(start) || start < 0 || !sentence.startsWith(term, start) ||
      Array.from(term).length > 100 || Array.from(sentence).length > 360 ||
      (translation !== undefined && (typeof translation !== "string" || Array.from(translation).length > 1200)))
      throw new SelectionError(400);
    const timeout = AbortSignal.timeout(45_000);
    const response = await this.send(this.server.replace(/\/+$/, "") + "/review/selection", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ lang, term, sentence, start, translation, ...edit }),
      signal: signal ? AbortSignal.any([signal, timeout]) : timeout
    });
    if (!response.ok) throw new SelectionError(response.status);
    const data = await response.json() as Partial<Reading> | null;
    if (!validText(data?.word) || !validText(data?.meaning) || !validStatus(data?.status))
      throw new SelectionError(502);
    if (edit && (edit.expectedWord !== data.word || edit.expectedMeaning !== data.meaning))
      throw new SelectionError(409);
    return { word: data.word, meaning: data.meaning, status: data.status };
  }
}
