//! What the learner knows, one standard for every app: a word is
//! Learning (saved, not known yet), Known, or New (anything else, never
//! stored). Kept here per language and synced with ccez-words, the
//! owner's server, which every app and device shares: newest change
//! wins per word, whatever app made it.
//!
//! One file per language in `dir`, `status-<lang>.tsv`: the word's key
//! (see [`key`]), the word as written, its status. `sync.json` holds
//! where the last sync left off.
//!
//! The server (`server` in [`Statuses::sync`]) is the app's setting,
//! never written here: `GET /words?since=<seq>` answers
//! `{words: [{lang, word, status, at}], seq}`; `POST /words` takes
//! `[{lang, word, status, at, from}]`. A change that loses to a newer
//! one comes back down on the next round.

#![cfg_attr(not(feature = "net"), allow(dead_code))]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
#[cfg(feature = "net")]
use std::sync::atomic::Ordering;

use crate::ai::DeepSeekModels;
use lexicon::base_lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum Status {
    New,
    Learning,
    Known,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::New => "new",
            Status::Learning => "learning",
            Status::Known => "known",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "new" => Status::New,
            "learning" => Status::Learning,
            "known" => Status::Known,
            _ => return None,
        })
    }
}

/// A word's status as it came from another app.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct WordState {
    pub lang: String,
    pub word: String,
    pub status: Status,
}

/// The form a word is kept under, as ccez-words keys it: one Unicode
/// form, lower case, spaces and punctuation trimmed from the edges (not
/// every non-letter: Thai's ไม่ and ไม้ are two words).
pub fn key(word: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let edge = |c: char| c.is_whitespace() || c.is_ascii_punctuation() || "“”‘’«»„‚‹›…–—、。，．！？：；（）「」『』【】〈〉《》·¿¡".contains(c);
    word.nfc().collect::<String>().trim_matches(edge).to_lowercase()
}

/// key → (the word as written, status).
type Lang = BTreeMap<String, (String, Status)>;

pub struct Statuses {
    dir: PathBuf,
    models: Mutex<DeepSeekModels>,
    langs: Mutex<HashMap<String, Lang>>,
    #[cfg_attr(not(feature = "net"), allow(dead_code))]
    syncing: AtomicBool,
}

impl Statuses {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        let names = std::fs::read(dir.join("deepseek-models.json")).ok()
            .and_then(|bytes| serde_json::from_slice::<DeepSeekModels>(&bytes).ok())
            .filter(DeepSeekModels::valid).unwrap_or_default();
        Self { dir, models: Mutex::new(names), langs: Mutex::new(HashMap::new()), syncing: AtomicBool::new(false) }
    }

    /// Last validated names from the normal Words sync. No network or file
    /// I/O on a tap, even if the configured server is unreachable.
    pub fn deepseek_models(&self) -> DeepSeekModels {
        self.models.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn update_models(&self, defaults: &serde_json::Value) {
        let Ok(next) = <DeepSeekModels as serde::Deserialize>::deserialize(defaults) else { return };
        if !next.valid() || next == self.deepseek_models() { return }
        // An optional cache write must never affect the vocabulary cursor.
        let path = self.dir.join("deepseek-models.json");
        if write_safely(&path, &serde_json::to_string(&next).unwrap()).is_ok() {
            *self.models.lock().unwrap_or_else(|p| p.into_inner()) = next;
        }
    }

    fn path(&self, lang: &str) -> PathBuf {
        self.dir.join(format!("status-{lang}.tsv"))
    }

    fn load(&self, lang: &str) -> std::io::Result<Lang> {
        use std::io::{Error, ErrorKind};
        let text = match std::fs::read_to_string(self.path(lang)) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Lang::new()),
            Err(e) => return Err(e),
        };
        let invalid = || Error::new(ErrorKind::InvalidData, "invalid vocabulary row");
        let mut words = Lang::new();
        for line in text.lines() {
            let mut fields = line.split('\t');
            let id = fields.next().filter(|k| !k.is_empty()).ok_or_else(invalid)?;
            let word = fields.next().filter(|w| !w.is_empty()).ok_or_else(invalid)?;
            let status = fields.next().and_then(Status::parse).ok_or_else(invalid)?;
            if fields.next().is_some() || status == Status::New || words.contains_key(id) {
                return Err(invalid());
            }
            words.insert(id.to_string(), (word.to_string(), status));
        }
        Ok(words)
    }

    fn with<T>(&self, lang: &str, f: impl FnOnce(&mut Lang) -> T) -> std::io::Result<T> {
        use std::collections::hash_map::Entry;
        let mut langs = self.langs.lock().unwrap_or_else(|p| p.into_inner());
        let words = match langs.entry(lang.to_string()) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => e.insert(self.load(lang)?),
        };
        Ok(f(words))
    }

    fn save(&self, lang: &str, words: &Lang) -> std::io::Result<()> {
        let body: String = words.iter().map(|(k, (w, s))| format!("{k}\t{w}\t{}\n", s.as_str())).collect();
        std::fs::create_dir_all(&self.dir)?;
        write_safely(&self.path(lang), &body)
    }

    fn langs_on_disk(&self) -> std::io::Result<HashSet<String>> {
        let mut out = HashSet::new();
        std::fs::create_dir_all(&self.dir)?;
        for file in std::fs::read_dir(&self.dir)? {
            let name = file?.file_name();
            if let Some(lang) = name.to_string_lossy().strip_prefix("status-").and_then(|n| n.strip_suffix(".tsv")) {
                out.insert(lang.to_string());
            }
        }
        out.extend(self.langs.lock().unwrap_or_else(|p| p.into_inner()).keys().cloned());
        Ok(out)
    }

    /// A word's status (New when it was never saved or known).
    pub fn status(&self, lang: &str, word: &str) -> Status {
        let lang = base_lang(lang);
        self.with(&lang, |w| w.get(&key(word)).map_or(Status::New, |(_, s)| *s)).unwrap_or(Status::New)
    }

    /// Sets a word's status; New forgets it.
    pub fn set(&self, lang: &str, word: &str, status: Status) {
        // Preserve the original API for callers without error reporting.
        if self.try_set(lang, word, status).is_err() {
            eprintln!("Could not save vocabulary change");
        }
    }

    pub fn try_set(&self, lang: &str, word: &str, status: Status) -> std::io::Result<()> {
        self.set_with_usage(lang, word, status, None)
    }

    /// Queue only the selected form and its displayed sentence until the learning upload.
    /// The headword remains the identity, even for an inflected selection.
    pub fn learn_in(&self, lang: &str, word: &str, term: &str, sentence: &str) -> std::io::Result<()> {
        let usage = crate::selection::usage(term, sentence);
        self.set_with_usage(lang, word, Status::Learning, usage)
    }

    // Guarded by langs, like status files. Never append a sentence to a TSV or a sync receipt.
    fn usages(&self) -> BTreeMap<String, serde_json::Value> {
        std::fs::read(self.dir.join("pending-usage.json")).ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
    }

    fn save_usages(&self, usages: &BTreeMap<String, serde_json::Value>) -> std::io::Result<()> {
        write_safely(&self.dir.join("pending-usage.json"), &serde_json::to_string(usages)?)
    }

    fn set_with_usage(&self, lang: &str, word: &str, status: Status, usage: Option<serde_json::Value>) -> std::io::Result<()> {
        let lang = base_lang(lang);
        let word = word.trim();
        let k = key(word);
        if k.is_empty() {
            return Ok(());
        }
        if word.contains(['\t', '\r', '\n']) {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid vocabulary entry"));
        }
        self.with(&lang, |words| {
            let mut next = words.clone();
            let id = format!("{lang}:{k}");
            if status == Status::New {
                next.remove(&k);
            } else {
                next.insert(k, (word.to_string(), status));
            }
            self.save(&lang, &next)?;
            *words = next;
            let mut usages = self.usages();
            if let Some(usage) = usage {
                usages.insert(id, usage);
            } else if usages.remove(&id).is_none() {
                return Ok(());
            }
            self.save_usages(&usages)
        })?
    }

    /// The words with this status, as written.
    pub fn words(&self, lang: &str, status: Status) -> Vec<String> {
        let lang = base_lang(lang);
        self.with(&lang, |w| w.values().filter(|(_, s)| *s == status).map(|(w, _)| w.clone()).collect()).unwrap_or_default()
    }

    /// The share (0-1) of `words`' distinct words that are known, None
    /// when there are none.
    pub fn known_share(&self, lang: &str, words: &[String]) -> Option<f64> {
        let lang = base_lang(lang);
        let distinct: HashSet<String> = words.iter().map(|w| key(w)).filter(|w| !w.is_empty()).collect();
        if distinct.is_empty() {
            return None;
        }
        let known = self.with(&lang, |w| distinct.iter().filter(|k| w.get(*k).is_some_and(|(_, s)| *s == Status::Known)).count()).ok()?;
        Some(known as f64 / distinct.len() as f64)
    }

    /// Every word saved or known, key "lang:key" → (lang, as written, status).
    fn snapshot(&self, state: &SyncState) -> std::io::Result<BTreeMap<String, (String, String, Status)>> {
        let mut now = BTreeMap::new();
        let langs = self.langs_on_disk()?;
        // Forgetting the last word writes an empty file. A missing file is not a deletion.
        let mut checked = HashSet::new();
        for id in state.sent.keys().chain(state.pending.keys()) {
            let Some((lang, _)) = id.split_once(':') else { continue };
            if (state.sent.get(id).is_some_and(|s| *s != Status::New)
                || state.pending.get(id).is_some_and(|(s, _)| *s != Status::New))
                && checked.insert(lang) && !self.path(lang).try_exists()?
            {
                return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "missing vocabulary file"));
            }
        }
        for lang in langs {
            self.with(&lang, |w| {
                for (k, (word, s)) in w.iter() {
                    now.insert(format!("{lang}:{k}"), (lang.clone(), word.clone(), *s));
                }
            })?;
        }
        Ok(now)
    }
}

/// Where the last sync left off: the server's count, each word's status
/// as last sent or taken in, and the changes made here not yet sent,
/// each with when it was first seen (an offline change keeps its own
/// time, not the time it finally goes up).
#[derive(Default)]
struct SyncState {
    cursor: i64,
    sent: BTreeMap<String, Status>,
    pending: BTreeMap<String, (Status, i64)>,
    /// No sync.json yet (a fresh install, cleared data): what's here has no known time.
    fresh: bool,
}

impl SyncState {
    fn read(path: &Path) -> std::io::Result<Self> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self { fresh: true, ..Self::default() }),
            Err(e) => return Err(e),
        };
        let v: serde_json::Value = serde_json::from_slice(&bytes)?;
        let sent = v["sent"].as_object().into_iter().flatten().filter_map(|(k, s)| Some((k.clone(), Status::parse(s.as_str()?)?))).collect();
        let pending = v["pending"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, p)| Some((k.clone(), (Status::parse(p["status"].as_str()?)?, p["at"].as_i64()?))))
            .collect();
        Ok(Self { cursor: v["cursor"].as_i64().unwrap_or(0), sent, pending, fresh: false })
    }

    fn json(&self) -> String {
        let sent: serde_json::Map<String, serde_json::Value> = self.sent.iter().map(|(k, s)| (k.clone(), s.as_str().into())).collect();
        let pending: serde_json::Map<String, serde_json::Value> =
            self.pending.iter().map(|(k, (st, at))| (k.clone(), serde_json::json!({ "status": st.as_str(), "at": at }))).collect();
        serde_json::json!({ "cursor": self.cursor, "sent": sent, "pending": pending }).to_string()
    }

    /// A pending upload might have been accepted before the reply was lost.
    /// Undoing it is another edit, even when back at the last confirmed state.
    fn note(&mut self, now: &BTreeMap<String, (String, String, Status)>, at: i64) {
        for (k, (status, when)) in &mut self.pending {
            let local = now.get(k).map_or(Status::New, |(_, _, s)| *s);
            if *status != local {
                *status = local;
                *when = at.max(when.saturating_add(1));
            }
        }
        for (k, (_, _, st)) in now {
            if self.sent.get(k) != Some(st) {
                self.pending.entry(k.clone()).or_insert((*st, at));
            }
        }
        for (k, s) in &self.sent {
            if *s != Status::New && !now.contains_key(k) {
                self.pending.entry(k.clone()).or_insert((Status::New, at));
            }
        }
    }
}

/// A pull remains useful even if the upload must be retried.
#[cfg(feature = "net")]
pub struct SyncRound {
    pub changes: Vec<WordState>,
    pub upload_pending: bool,
}

#[cfg(feature = "net")]
impl Statuses {
    /// One round with ccez-words at `server`: what changed elsewhere
    /// comes down first and is taken in (newest wins, so a later change
    /// here stays), then what changed here goes up. Returns what came
    /// down, for the app's own lists. `from` names this app and device
    /// ("ccez-keys:phone"). A round already running makes this a no-op.
    pub async fn sync(&self, server: &str, from: &str) -> crate::Result<Vec<WordState>> {
        use crate::LangError;
        let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().unwrap_or_default();
        let base = server.trim_end_matches('/');
        let net = |e: reqwest::Error| if e.is_timeout() { LangError::Timeout } else { LangError::Network };
        let http = &http;
        let round = self.sync_with(
            from,
            |since| async move {
                let res = http.get(format!("{base}/words?since={since}")).send().await.map_err(net)?;
                res.error_for_status().map_err(net)?.text().await.map_err(net)
            },
            |body| {
                let req = http.post(format!("{base}/words"))
                    .header("content-type", "application/json").body(body);
                async move { req.send().await.is_ok_and(|res| res.status().is_success()) }
            },
        ).await?;
        Ok(round.changes)
    }

    /// Use the same on-disk cursor, conflict resolution and offline timestamps
    /// with a transport supplied by the app. Pull returns the /words JSON.
    /// Push accepts a JSON array and returns true only after acknowledgement.
    /// Retries reuse the original timestamps, including after a partial upload.
    pub async fn sync_with<Read, Write>(
        &self,
        from: &str,
        pull: impl FnOnce(i64) -> Read,
        push: impl Fn(String) -> Write,
    ) -> crate::Result<SyncRound>
    where
        Read: std::future::Future<Output = crate::Result<String>>,
        Write: std::future::Future<Output = bool>,
    {
        use crate::LangError;
        if self.syncing.swap(true, Ordering::SeqCst) {
            return Ok(SyncRound { changes: Vec::new(), upload_pending: false });
        }
        struct Done<'a>(&'a AtomicBool);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::SeqCst);
            }
        }
        let _done = Done(&self.syncing);

        let state_path = self.dir.join("sync.json");
        let storage = |e: std::io::Error| LangError::Storage { reason: e.to_string() };
        let mut state = SyncState::read(&state_path).map_err(storage)?;
        let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let now = self.snapshot(&state).map_err(storage)?;
        let usages = self.usages();
        // Noted before any network: offline, a change keeps the time it
        // was made. A fresh install's words have no time, so anything
        // another app changed beats them.
        state.note(&now, if state.fresh { 1 } else { clock });
        let checkpoint = |state: &SyncState| {
            std::fs::create_dir_all(&self.dir)
                .and_then(|_| write_safely(&state_path, &state.json()))
                .map_err(storage)
        };
        if state.fresh || !state.pending.is_empty() {
            checkpoint(&state)?;
        }

        let down: serde_json::Value = serde_json::from_str(&pull(state.cursor).await?).map_err(|_| LangError::BadResponse)?;
        let seq = down["seq"].as_i64().filter(|n| *n >= 0).ok_or(LangError::BadResponse)?;
        // Validate the whole batch before changing a word or advancing the cursor.
        let changes = down["words"].as_array().ok_or(LangError::BadResponse)?;
        let parsed = changes.iter().map(|w| {
            let lang = w["lang"].as_str().filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))?;
            let word = w["word"].as_str().filter(|s| !s.is_empty() && !s.contains(['\t', '\r', '\n']))?;
            Some((lang, word, Status::parse(w["status"].as_str()?)?, w["at"].as_i64()?))
        }).collect::<Option<Vec<_>>>().ok_or(LangError::BadResponse)?;
        let mut came = Vec::new();
        let mut updates = BTreeMap::new();
        for (lang, word, status, at) in parsed {
            let lang = base_lang(lang);
            let k = format!("{lang}:{}", key(word));
            // Changed here later than there: ours goes up instead.
            if state.pending.get(&k).is_some_and(|(_, mine)| *mine > at) {
                continue;
            }
            state.pending.remove(&k);
            state.sent.insert(k.clone(), status);
            let here = now.get(&k).map(|(_, _, s)| *s);
            if here == Some(status) || (status == Status::New && here.is_none()) {
                continue;
            }
            updates.entry(lang).or_insert_with(Vec::new).push((word, status, here));
        }
        // Publish each language to memory only after its file is replaced.
        // A failed write leaves the cursor in place for the next pull.
        for (lang, edits) in updates {
            self.with(&lang, |words| {
                let mut next = words.clone();
                for (word, status, here) in edits {
                    let id = key(word);
                    // Preserve edits made while the pull was in flight.
                    if words.get(&id).map(|(_, s)| *s) != here {
                        continue;
                    }
                    if status == Status::New {
                        next.remove(&id);
                    } else {
                        next.insert(id, (word.to_string(), status));
                    }
                    came.push(WordState { lang: lang.clone(), word: word.to_string(), status });
                }
                self.save(&lang, &next).map_err(storage)?;
                *words = next;
                Ok::<_, LangError>(())
            }).map_err(storage)??;
        }
        if seq != state.cursor || !changes.is_empty() {
            state.cursor = seq;
            checkpoint(&state)?;
        }

        self.update_models(&down["modelDefaults"]);
        if !state.pending.is_empty() {
            let up: Vec<serde_json::Value> = state
                .pending
                .iter()
                .filter_map(|(k, (st, at))| {
                    let (lang, w) = k.split_once(':')?;
                    let word = now.get(k).map_or(w, |(_, written, _)| written.as_str());
                    let mut row = serde_json::json!({ "lang": lang, "word": word, "status": st.as_str(), "at": at, "from": from });
                    if *st == Status::Learning && let Some(usage) = usages.get(k) {
                        row["context"] = usage.clone();
                    }
                    Some(row)
                })
                .collect();
            for batch in up.chunks(256) {
                if !push(serde_json::to_string(batch).map_err(|_| LangError::BadResponse)?).await {
                    return Ok(SyncRound { changes: came, upload_pending: true });
                }
            }
            for (k, (st, _)) in std::mem::take(&mut state.pending) {
                state.sent.insert(k, st);
            }
            checkpoint(&state)?;
        }
        if !usages.is_empty() {
            let _guard = self.langs.lock().unwrap_or_else(|p| p.into_inner());
            let mut remaining = self.usages();
            // Do not consume a selection made during this round.
            remaining.retain(|k, v| !now.contains_key(k) || usages.get(k) != Some(v));
            self.save_usages(&remaining).map_err(storage)?;
        }
        Ok(SyncRound { changes: came, upload_pending: false })
    }
}

/// Writes `body` to `path` whole or not at all.
fn write_safely(path: &Path, body: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, body)?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> (Statuses, PathBuf) {
        let dir = std::env::temp_dir().join(format!("ccez-status-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (Statuses::new(&dir), dir)
    }

    #[cfg(feature = "net")]
    #[tokio::test]
    async fn default_models_follow_empty_syncs_and_survive_offline_restarts() {
        use crate::ai::{DEFAULT_MODEL, DEFAULT_URL};
        use serde_json::json;
        let (s, dir) = store("models");
        let pull = |names| s.sync_with("test", move |_| std::future::ready(Ok(
            json!({"words":[],"seq":0,"modelDefaults":names}).to_string()
        )), |_| std::future::ready(false));
        assert_eq!(s.deepseek_models().flash, DEFAULT_MODEL);
        pull(json!({"flash":"deepseek-test-flash","pro":"deepseek-test-pro"})).await.unwrap();
        let m = s.deepseek_models();
        assert_eq!(m.resolve(DEFAULT_URL, DEFAULT_MODEL), "deepseek-test-flash");
        assert_eq!(m.resolve("", ""), "deepseek-test-flash");
        assert_eq!(m.resolve("https://api.deepseek.com.invalid", DEFAULT_MODEL), DEFAULT_MODEL);
        assert_eq!(m.resolve(DEFAULT_URL, "chosen-model"), "chosen-model");
        assert_eq!(m.resolve(DEFAULT_URL, "deepseek-v4-pro"), "deepseek-v4-pro");
        for bad in [json!(null), json!({"flash":"https://example.org","pro":"deepseek-pro"}),
            json!({"flash":"deepseek-flash","pro":"deepseek-flash"})] {
            pull(bad).await.unwrap();
            assert_eq!(s.deepseek_models(), m);
        }
        assert_eq!(Statuses::new(&dir).deepseek_models(), m);
        pull(json!({"flash":DEFAULT_MODEL,"pro":"deepseek-v4-pro"})).await.unwrap();
        assert_eq!(Statuses::new(&dir).deepseek_models(), DeepSeekModels::default());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keys_keep_marks_and_one_unicode_form() {
        assert_ne!(key("ไม่"), key("ไม้"));
        assert_eq!(key("e\u{301}te\u{301}"), key("été"));
        assert_eq!(key("« Maison, »"), "maison");
        assert_eq!(key("「食べる」"), "食べる");
    }

    #[test]
    fn statuses_are_kept_and_new_forgets() {
        let (s, dir) = store("keep");
        assert_eq!(s.status("fr", "maison"), Status::New);
        s.set("fr-FR", "Maison", Status::Learning);
        s.set("ja", "猫", Status::Known);
        assert_eq!(s.status("fr", "maison,"), Status::Learning);
        let again = Statuses::new(&dir);
        assert_eq!(again.status("ja", "猫"), Status::Known);
        assert_eq!(again.words("fr", Status::Learning), ["Maison"]);
        again.set("fr", "maison", Status::New);
        assert_eq!(Statuses::new(&dir).status("fr", "maison"), Status::New);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn known_share_counts_distinct_words() {
        let (s, dir) = store("share");
        s.set("zh", "猫", Status::Known);
        let w: Vec<String> = ["猫", "狗", "猫"].iter().map(|x| x.to_string()).collect();
        assert_eq!(s.known_share("zh", &w), Some(0.5));
        assert_eq!(s.known_share("zh", &[]), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
