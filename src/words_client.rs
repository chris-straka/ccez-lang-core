//! A user-selected occurrence, its preview and the corresponding change in Words.
//! Callers decide whether the text is safe to share before creating a request.
//! Only explicit saves belong in an offline queue.

use crate::{Status, selection};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Selection {
    pub lang: String,
    pub term: String,
    pub sentence: String,
    pub start: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_word: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_meaning: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reading {
    pub word: String,
    pub meaning: String,
    pub status: Status,
}

/// Avoid returning URLs, private text or response bodies in errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("Invalid selection")]
    Invalid,
    #[error("Meaning changed")]
    Conflict,
    #[error("Unclear meaning")]
    Rejected,
    #[error("Words unavailable")]
    Unavailable,
}

impl Error {
    pub fn retryable(self) -> bool {
        self == Self::Unavailable
    }
}

fn plain(s: &str, limit: usize) -> bool {
    s == s.trim()
        && s.chars().any(char::is_alphabetic)
        && !s.chars().any(char::is_control)
        && s.chars().count() <= limit
}

impl Selection {
    /// An already bounded sentence. The offset is in UTF-16 code units.
    pub fn new(lang: &str, term: &str, sentence: &str, start: usize) -> Option<Self> {
        let request = Self {
            lang: lang.split(['-', '_']).next()?.to_owned(),
            term: term.into(),
            sentence: sentence.into(),
            start,
            translation: None,
            status: None,
            at: None,
            expected_word: None,
            expected_meaning: None,
        };
        request.valid().then_some(request)
    }

    /// Extract only the enclosing sentence from a longer passage. Both offsets
    /// are in UTF-16 units and the end is exclusive.
    pub fn selected(lang: &str, text: &str, start: usize, end: usize) -> Option<Self> {
        let (term, cue) = selection::selected(text, start, end)?;
        match cue {
            None => Self::new(lang, &term, &term, 0),
            Some(cue) => Self::new(
                lang,
                &term,
                cue["sentence"].as_str()?,
                cue["start"].as_u64()?.try_into().ok()?,
            ),
        }
    }

    pub fn with_translation(mut self, value: &str) -> Self {
        self.translation = (!value.trim().is_empty()).then(|| value.to_owned());
        self
    }

    /// Attach the displayed pair to prevent a stale preview from silently
    /// turning into a different entry, including when the edit is retried.
    pub fn save(mut self, status: Status, at: Option<i64>, expected: Option<&Reading>) -> Self {
        self.status = Some(status.as_str().into());
        self.at = at;
        self.expected_word = expected.map(|r| r.word.clone());
        self.expected_meaning = expected.map(|r| r.meaning.clone());
        self
    }

    pub fn valid(&self) -> bool {
        let mut offset = 0;
        let matches = self
            .sentence
            .char_indices()
            .find(|(_, c)| {
                let pos = offset;
                offset += c.len_utf16();
                pos == self.start
            })
            .is_some_and(|(i, _)| self.sentence[i..].starts_with(&self.term));
        matches
            && (2..=8).contains(&self.lang.len())
            && self.lang.bytes().all(|b| b.is_ascii_lowercase())
            && plain(&self.term, 100)
            && !self.term.contains(['【', '】'])
            && self.sentence.chars().count() <= 1200
            && !self
                .sentence
                .chars()
                .any(|c| c.is_control() && !c.is_whitespace())
            && self
                .translation
                .as_deref()
                .is_none_or(|s| s.chars().count() <= 1200)
            && self
                .status
                .as_deref()
                .is_none_or(|s| Status::parse(s).is_some())
            && self.at.is_none_or(|t| self.status.is_some() && t > 0)
            && match (&self.expected_word, &self.expected_meaning) {
                (None, None) => true,
                (Some(w), Some(m)) => self.status.is_some() && plain(w, 64) && plain(m, 100),
                _ => false,
            }
    }

    /// The same body can go through a paired relay or direct HTTPS.
    pub fn body(&self) -> Result<String, Error> {
        if !self.valid() {
            return Err(Error::Invalid);
        }
        serde_json::to_string(self).map_err(|_| Error::Invalid)
    }

    pub fn reading(&self, body: &str) -> Result<Reading, Error> {
        let data: Value = serde_json::from_str(body).map_err(|_| Error::Rejected)?;
        let word = data["word"]
            .as_str()
            .filter(|s| plain(s, 64))
            .ok_or(Error::Rejected)?;
        let meaning = data["meaning"]
            .as_str()
            .filter(|s| plain(s, 100))
            .ok_or(Error::Rejected)?;
        let status = data["status"]
            .as_str()
            .and_then(Status::parse)
            .ok_or(Error::Rejected)?;
        if self.expected_word.as_deref().is_some_and(|s| s != word)
            || self
                .expected_meaning
                .as_deref()
                .is_some_and(|s| s != meaning)
        {
            return Err(Error::Conflict);
        }
        Ok(Reading {
            word: word.into(),
            meaning: meaning.into(),
            status,
        })
    }

    #[cfg(feature = "net")]
    pub async fn send(&self, server: &str) -> Result<Reading, Error> {
        let url = endpoint(server)?;
        let body = self.body()?;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(35))
            .build()
            .map_err(|_| Error::Invalid)?;
        let mut reply = client
            .post(url)
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        check_status(reply.status().as_u16())?;
        let mut bytes = Vec::new();
        while let Some(chunk) = reply.chunk().await.map_err(|_| Error::Unavailable)? {
            if bytes.len() + chunk.len() > 8192 {
                return Err(Error::Rejected);
            }
            bytes.extend_from_slice(&chunk);
        }
        self.reading(std::str::from_utf8(&bytes).map_err(|_| Error::Rejected)?)
    }
}

// Clients can invoke another transport on Unavailable. A denial, an
// unprocessable response or a changed reading must stop that chain.
#[cfg(any(feature = "net", test))]
fn check_status(code: u16) -> Result<(), Error> {
    match code {
        200 => Ok(()),
        409 => Err(Error::Conflict),
        408 | 429 | 500..=599 => Err(Error::Unavailable),
        _ => Err(Error::Rejected),
    }
}

#[cfg(feature = "net")]
fn endpoint(server: &str) -> Result<reqwest::Url, Error> {
    let base = server.trim().trim_end_matches('/');
    let url =
        reqwest::Url::parse(&format!("{base}/review/selection")).map_err(|_| Error::Invalid)?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if !(url.scheme() == "https" || local && url.scheme() == "http")
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(Error::Invalid);
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_only_for_transient_errors() {
        assert_eq!(check_status(200), Ok(()));
        assert_eq!(check_status(409), Err(Error::Conflict));
        for code in [408, 429, 500, 502, 503, 599] {
            assert!(check_status(code).unwrap_err().retryable());
        }
        for code in [204, 302, 400, 401, 403, 404, 413, 422, 451, 600] {
            assert_eq!(check_status(code), Err(Error::Rejected));
        }
        let tap = Selection::new("fr", "sens", "Je me sens bien.", 6).unwrap();
        for bad in [
            "invalid",
            "{}",
            r#"{"word":"sens","meaning":"meaning","status":"invalid"}"#,
        ] {
            assert_eq!(tap.reading(bad), Err(Error::Rejected));
        }
    }

    #[test]
    fn exact_selection_and_expected_pair_survive_queue() {
        let text = "Avant.  😀 Je sens le sens du mot. Après.";
        let start = text[..text.rfind("sens").unwrap()].encode_utf16().count();
        let q = Selection::selected("fr-FR", text, start, start + 4).unwrap();
        assert_eq!(q.sentence, "😀 Je sens le sens du mot.");
        assert_eq!(q.start, 14);
        assert!(!q.body().unwrap().contains("status"));
        assert!(Selection::new("fr", "sens", &q.sentence, 1).is_none());
        assert!(Selection::new("fr", "sentir", &q.sentence, 14).is_none());
        let reply = r#"{"word":"sens","meaning":"meaning","status":"new"}"#;
        let displayed = q.reading(reply).unwrap();
        let save = q.save(Status::Known, Some(42), Some(&displayed));
        let queued: Selection = serde_json::from_str(&save.body().unwrap()).unwrap();
        assert_eq!(queued.expected_word.as_deref(), Some("sens"));
        assert_eq!(queued.expected_meaning.as_deref(), Some("meaning"));
        assert_eq!(queued.reading(reply).unwrap(), displayed);
        assert_eq!(
            queued.reading(&reply.replace("meaning\":\"meaning", "meaning\":\"direction")),
            Err(Error::Conflict)
        );
        assert!(!Error::Conflict.retryable());
    }

    #[cfg(feature = "net")]
    #[tokio::test]
    async fn a_server_conflict_is_terminal() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            let (mut conn, _) = listener.accept().await.unwrap();
            let mut buf = [0; 4096];
            let n = conn.read(&mut buf).await.unwrap();
            assert!(buf[..n].starts_with(b"POST /review/selection "));
            conn.write_all(b"HTTP/1.1 409 Conflict\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
        });
        let q = Selection::new("fr", "sens", "Je me sens bien.", 6).unwrap();
        let displayed = Reading {
            word: "se sentir".into(),
            meaning: "feel".into(),
            status: Status::New,
        };
        assert_eq!(
            q.save(Status::Learning, None, Some(&displayed))
                .send(&server)
                .await,
            Err(Error::Conflict)
        );
        task.await.unwrap();
    }
}
