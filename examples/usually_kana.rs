//! `cargo run --release --example usually_kana -- <jmdict-eng-*.json> > src/ja-usually-kana.txt`:
//! the JMdict entries (jmdict-simplified's English JSON) that have a
//! kanji spelling but are usually written in kana ("uk" on the first
//! sense: こんにちは, 下さい, 分かる), one id per line, for
//! [`Words::headword`](ccez_lang_core::Words::headword).
use serde_json::Value;

fn main() {
    let path = std::env::args().nth(1).expect("the jmdict-eng JSON file");
    let d: Value = serde_json::from_reader(std::io::BufReader::new(std::fs::File::open(path).expect("open"))).expect("JSON");
    let mut ids: Vec<u32> = d["words"]
        .as_array()
        .expect("words")
        .iter()
        .filter(|w| w["kanji"].as_array().is_some_and(|k| !k.is_empty()))
        .filter(|w| w["sense"][0]["misc"].as_array().is_some_and(|m| m.iter().any(|t| t == "uk")))
        .filter_map(|w| w["id"].as_str()?.parse().ok())
        .collect();
    ids.sort_unstable();
    for id in ids {
        println!("{id}");
    }
}
