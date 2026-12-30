//! Dictionaries packed and read the way an app does, from small files in
//! ccez-lang's formats (tests/fixtures; see CREDITS.md): French
//! (Wiktionary via kaikki), Chinese (CC-CEDICT), Japanese (JMdict).

use std::path::{Path, PathBuf};

use ccez_lang_core::Words;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn words() -> Words {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("ccez-lang-words-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let w = Words::new(&root);
    w.install("fr", &fixture("fr.tsv")).unwrap();
    w.install("de", &fixture("de.tsv")).unwrap();
    w.install("zh", &fixture("cedict.txt")).unwrap();
    w.install("ja", &fixture("ja.tsv")).unwrap();
    w
}

#[test]
fn shared_pack_supplies_both_lookups_and_headwords_without_copying() {
    let root = std::env::temp_dir().join(format!("words-shared-pack-{}", std::process::id()));
    let sender = Words::new(root.join("source"));
    sender.install("fr", &fixture("fr.tsv")).unwrap();
    let reader = Words::new(root.join("reader"));
    let file = std::fs::File::open(root.join("source/fr.pack")).unwrap();
    reader.attach_pack("fr-CA", file.try_clone().unwrap()).unwrap();
    drop(file);
    assert!(reader.ready("fr"));
    assert!(reader.attach_pack("fr", std::fs::File::open(fixture("fr.tsv")).unwrap()).is_err());
    assert_eq!(reader.lookup("fr", "maison", None).unwrap().senses[0].meanings, ["house"]);
    assert_eq!(reader.headword("fr", "freinent", None).as_deref(), Some("freiner"));
    assert!(!root.join("reader").exists());
    reader.detach_pack("fr");
    assert!(!reader.ready("fr-CA"));
    assert!(reader.lookup("fr", "maison", None).is_none());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn french_entries_bring_gender_article_and_lemma() {
    let w = words();
    assert!(w.ready("fr-CA"));
    let maison = w.lookup("fr", "maison", None).unwrap();
    assert_eq!(maison.senses[0].meanings, ["house"]);
    assert_eq!(maison.gender.as_deref(), Some("feminine"));
    assert_eq!(maison.article.as_deref(), Some("la"));
    assert_eq!(maison.ipa.as_deref(), Some("/mɛ.zɔ̃/"));
    // A form points at its dictionary word.
    let allons = w.lookup("fr", "allons", None).unwrap();
    assert_eq!(allons.lemma.as_deref(), Some("aller"));
    assert!(allons.senses[0].meanings.iter().any(|m| m == "to go"));
    // Elision and a capital at the start of a sentence.
    assert_eq!(w.lookup("fr", "L'hôtel", None).unwrap().word, "hôtel");
    assert_eq!(w.lookup("fr", "Maison", None).unwrap().senses[0].meanings, ["house"]);
    assert!(w.lookup("fr", "zzzz", None).is_none());
}

#[test]
fn french_lines_keep_every_character() {
    let w = words();
    let line = "« J'ai hâte de te voir », dit-elle.";
    let t = w.tokens("fr", line);
    assert_eq!(t.iter().map(|t| t.text.as_str()).collect::<String>(), line);
    let words: Vec<&str> = t.iter().filter(|t| t.word).map(|t| t.text.as_str()).collect();
    assert_eq!(words, ["J'ai", "hâte", "de", "te", "voir", "dit", "elle"]);
}

#[test]
fn chinese_is_cut_into_words_with_pinyin_over_each_character() {
    let w = words();
    let t = w.tokens("zh-Hans", "我喜欢猫。");
    let cut: Vec<(&str, bool)> = t.iter().map(|t| (t.text.as_str(), t.word)).collect();
    assert_eq!(cut, [("我", true), ("喜欢", true), ("猫", true), ("。", false)]);
    let xihuan = &t[1];
    assert_eq!(xihuan.reading.as_deref(), Some("xǐ huan"));
    assert_eq!(xihuan.ruby.iter().map(|p| p.rt.as_deref().unwrap_or("")).collect::<Vec<_>>(), ["xǐ", "huan"]);
    let mao = w.lookup("zh", "猫", None).unwrap();
    assert_eq!(mao.word, "猫 (貓)");
    assert_eq!(mao.reading.as_deref(), Some("māo"));
    assert_eq!(w.sound("zh", "我喜欢猫"), "wǒxǐhuanmāo");
}

#[test]
fn japanese_entries_from_jmdict() {
    let w = words();
    let neko = w.lookup("ja", "猫", None).unwrap();
    assert_eq!(neko.reading.as_deref(), Some("ねこ"));
    assert!(neko.common);
    assert_eq!(neko.senses[0].meanings[0], "cat");
    // Katakana finds the hiragana headword.
    assert_eq!(w.lookup("ja", "ネコ", None).unwrap().senses[0].meanings[0], "cat");
    // Without the analyser (no `ja` feature, or no IPAdic files), a
    // Japanese line is still cut and kept whole.
    let line = "猫が好きです。";
    assert_eq!(w.tokens("ja", line).iter().map(|t| t.text.as_str()).collect::<String>(), line);
}

#[test]
fn furigana_and_pinyin_helpers() {
    use ccez_lang_core::words::{furigana, numbered_to_marks, to_hiragana};
    let parts = furigana("食べる", "たべる");
    assert_eq!(parts[0].text, "食");
    assert_eq!(parts[0].rt.as_deref(), Some("た"));
    assert_eq!(parts[1].rt, None);
    assert_eq!(to_hiragana("ネコ"), "ねこ");
    assert_eq!(numbered_to_marks("ni3 hao3"), "nǐ hǎo");
}

#[test]
fn every_app_saves_a_word_under_its_headword() {
    let w = words();
    let h = |lang: &str, t: &str| w.headword(lang, t, None);
    // Forms go to their word; a form that is a word of its own stays.
    assert_eq!(h("fr", "freinent").as_deref(), Some("freiner"));
    assert_eq!(h("fr", "gare").as_deref(), Some("gare"));
    // Elision and a sentence's capital go; the dictionary's spelling stays.
    assert_eq!(h("fr", "l'ardoise").as_deref(), Some("ardoise"));
    assert_eq!(h("fr", "s’attardent").as_deref(), None, "a form the dictionary doesn't have");
    assert_eq!(h("fr", "s'freinent").as_deref(), Some("s'freiner"), "a reflexive keeps its s'");
    assert_eq!(h("fr-CA", "Maison").as_deref(), Some("maison"));
    // A phrase: its first word's headword, then the rest.
    assert_eq!(h("fr", "découlent  de").as_deref(), Some("découler de"));
    // Nothing to save: numbers, names, fragments.
    assert_eq!(h("fr", "2024"), None);
    assert_eq!(h("fr", "Trump"), None);
    // A city whose lower case is only a form of another word: the city.
    assert_eq!(h("fr", "Paris"), None);
    assert_eq!(h("fr", "paris").as_deref(), Some("pari"));
    assert_eq!(h("fr", "mais0n"), None);
    assert_eq!(h("fr", "fre"), None);
    // German nouns keep their capital, whoever lower-cased them; a verb
    // spelled like a noun stays the verb.
    assert_eq!(h("de", "wasser").as_deref(), Some("Wasser"));
    assert_eq!(h("de", "urteil").as_deref(), Some("Urteil"));
    assert_eq!(h("de", "spur").as_deref(), Some("Spur"));
    assert_eq!(h("de", "fressen").as_deref(), Some("fressen"));
    assert_eq!(h("de", "Fressen").as_deref(), Some("Fressen"));
    // No dictionary for the language yet: as it is.
    assert_eq!(h("sv", " hej ").as_deref(), Some("hej"));
    // Japanese: the analyser's base form, as the apps pass it.
    assert_eq!(w.headword("ja", "食べた", Some("食べる")).as_deref(), Some("食べる"));
    assert_eq!(h("ja", "猫").as_deref(), Some("猫"));
    // One spelling whatever the script (review, 2026-11-13): the kanji,
    // or the kana for a word usually written in kana.
    assert_eq!(h("ja", "ねこ").as_deref(), Some("猫"));
    assert_eq!(h("ja", "ネコ").as_deref(), Some("猫"));
    assert_eq!(h("ja", "下さい").as_deref(), Some("ください"));
    assert_eq!(h("ja", "ください").as_deref(), Some("ください"));
    assert_eq!(h("ja", "解る").as_deref(), Some("わかる"));
    assert_eq!(h("ja", "頑張る").as_deref(), Some("がんばる"), "no kanji in use (ateji)");
    // Kana that could be several words stays as met.
    assert_eq!(h("ja", "はし").as_deref(), Some("はし"));
    assert_eq!(h("ja", "橋").as_deref(), Some("橋"));
    assert_eq!(h("ja", "いる").as_deref(), Some("いる"));
    assert_eq!(h("ja", "はいる").as_deref(), Some("入る"));
    // A conjugated form needs the analyser (the `ja` feature, tests/japanese.rs).
    assert_eq!(h("ja", "食べます"), None);
    // Chinese words don't change; traditional characters go to the simplified.
    assert_eq!(h("zh", "喜欢").as_deref(), Some("喜欢"));
    assert_eq!(h("zh", "喜歡").as_deref(), Some("喜欢"));
}
