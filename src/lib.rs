//! The language-learning core the owner's apps share (ccez-keys first;
//! ccez-tube and ccez-lang to follow), pulled out of ccez-tube's core:
//!
//! - [`words`]: the offline dictionaries ([`dict`] packs), lines cut into
//!   words with their readings (furigana with the `ja` feature, pinyin,
//!   Japanese pitch accent), and a word's entry (meanings, gender,
//!   article). [`romaja`]: Korean as written and as it sounds.
//! - [`status`]: Learning / Known / New for every word, synced with
//!   ccez-words (`net` feature).
//! - [`ai`]: the shared prompts and one streaming chat-completions client
//!   (`net`; DeepSeek by default, address and model as settings);
//!   [`correction`]: ccez-llm's corrections.
//! - [`sense`]: which dictionary meaning a translation uses.
//! - [`fsrs`]: when a learning word comes back (FSRS), one schedule for
//!   the screen words and what the owner watches.
//!
//! Features: `net` (default) for HTTP, `ja` for lindera, `uniffi` for
//! UniFFI derives on the records.

pub mod ai;
pub mod correction;
pub mod dict;
pub mod fsrs;
mod error;
pub mod romaja;
pub mod selection;
pub mod sense;
pub mod status;
pub mod words;
pub mod words_client;

pub use error::{LangError, Result};
pub use lexicon;
pub use lexicon::base_lang;
pub use status::{Status, Statuses, WordState};
pub use words::{Entry, RubyPart, Sense, Token, Words};

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!("ccez_lang_core");
