use super::*;
use crate::anki::example_sentences;

/// Pairs from examples.utf, as the EDRDG writes it: the sentence, its translation and Tatoeba's numbers (English_Japanese), then its index line
const EXAMPLES: &str = "A: 彼は風呂敷を十分に活用した。\tHe took full advantage of the wrapper.#ID=303443_100254
B: 彼(かれ)[01] は 風呂敷~ を 十分(じゅうぶん)[01] に 活用[01] 為る(する){した}
A: 彼は年こそ若いが十分その仕事をやっていける。\tYoung as he is, he is equal to the task.#ID=299094_101380
B: 彼(かれ)[01] は 年(とし)[02] こそ[02]~ 若い が(#2028930) 十分(じゅうぶん)[03] 其の[01]{その} 仕事[01] を 遣って行く{やっていける}
A: 彼は当選の見込みが十分ある。\tHe is in a fair way to being elected.#ID=301956_101737
B: 彼(かれ)[01] は 当選[01] の 見込み が(#2028930) 十分(じゅうぶん)[01] 有る{ある}
A: 時間は十分だ。\tThere's plenty of time.#ID=1_2
B: 時間[01] は 十分(じゅうぶん)~ だ
A: 彼は帽子を取って、丁寧にお辞儀した。\tHe took off his hat and made a polite bow.#ID=303681_100016
B: 彼(かれ)[01] は 帽子を取る{帽子を取っ} て(#2654270)[02]~ 丁寧 に お辞儀 為る(する){した}
A: 彼は生の魚を食べない。\tHe doesn't eat raw fish.#ID=295273_103257
B: 彼(かれ)[01] は 生(なま)[01]{生の} 魚 を 食べる{食べない}
A: 生を感じる。\tI feel alive.#ID=271755_142814
B: 生(せい) を 感じる";

/// Tatoeba's furigana (jpn_transcriptions.tsv): the last one's isn't of its sentence, so it's left out
const FURIGANA: &str = "100254\tjpn\tHrkt\tgillux\t[彼|かれ]は[風呂敷|ふ|ろ|しき]を[十分|じゅう|ぶん]に[活用|かつ|よう]した。
2\tjpn\tHrkt\tgillux\t[時間|じ|かん]は[十分|じゅう|ぶん]だ。
142814\tjpn\tHrkt\tgillux\t[生|せい]をかんじる。";

/// Tatoeba's recordings (jpn_sentences_with_audio.tsv): only those with a license may be used outside Tatoeba
const AUDIO: &str = "2\t5001\tyomi\tCC BY-NC 4.0\t\n101737\t5002\tsomeone\t\\N\t\n";

/// The corpus built in a directory of its own, deleted when dropped
struct Built {
    dir: PathBuf,
    corpus: ExampleCorpus,
}

impl Drop for Built {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn build_corpus() -> Built {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "corpus-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("examples.bin");
    let count = build(
        &|| Ok(EXAMPLES.as_bytes()),
        Some(&mut FURIGANA.as_bytes()),
        Some(&mut AUDIO.as_bytes()),
        &file,
        &|_| {},
    )
    .unwrap();
    assert_eq!(7, count);
    let corpus = ExampleCorpus::open(&file).unwrap();
    Built { dir, corpus }
}

fn sentences(examples: &[Example]) -> Vec<&str> {
    examples.iter().map(|e| e.sentence.as_str()).collect()
}

fn word_of(example: &Example) -> String {
    example.sentence.chars().skip(example.word.as_ref().unwrap().start).take(example.word.as_ref().unwrap().len()).collect()
}

#[test]
fn groups_a_words_examples_by_the_particle_after_it() {
    let built = build_corpus();
    let corpus = &built.corpus;
    let mut groups = corpus.groups("十分", Some("じゅうぶん"), false);
    groups.sort_by_key(|g| g.particle.is_none());
    assert_eq!(vec![Group::new(Some("に"), 1), Group::new(Some("だ"), 1), Group::new(None, 2)], groups);
    assert_eq!(4, corpus.count("十分", Some("じゅうぶん")));
    // Without a reading, any reading
    assert_eq!(4, corpus.count("十分", None));
}

#[test]
fn groups_them_by_the_particle_before_it_too() {
    let built = build_corpus();
    let corpus = &built.corpus;
    // As Akebi groups them: 十分 after が, を, は
    assert_eq!(
        vec![Group::new(Some("が"), 2), Group::new(Some("は"), 1), Group::new(Some("を"), 1)],
        corpus.groups("十分", Some("じゅうぶん"), true)
    );
    assert_eq!(
        vec!["彼は当選の見込みが十分ある。", "彼は年こそ若いが十分その仕事をやっていける。"],
        sentences(&corpus.page("十分", Some("じゅうぶん"), Some("が"), 0, 10, true))
    );
    // A particle in the form before (生の) counts too
    assert_eq!(vec![Group::new(Some("の"), 1)], corpus.groups("魚", None, true));
}

#[test]
fn a_particle_in_the_words_form_is_the_one_after_it() {
    let built = build_corpus();
    let corpus = &built.corpus;
    // 生(なま){生の}: the word is 生, followed by の
    assert_eq!(vec![Group::new(Some("の"), 1)], corpus.groups("生", Some("なま"), false));
    let best = corpus.best("生", Some("なま"), 1);
    assert_eq!(1, best.len());
    assert_eq!("生", word_of(&best[0]));
    assert_eq!(Some("の"), Token::new("生", Some("なま"), "生の", false).particle());
    assert_eq!(None, Token::new("食べる", None, "食べない", false).particle());
    assert_eq!(Some("の"), Token::new("事", Some("こと"), "ことの", false).particle());
}

#[test]
fn a_page_has_the_checked_examples_first_then_the_shortest() {
    let built = build_corpus();
    let corpus = &built.corpus;
    let others = corpus.page("十分", Some("じゅうぶん"), None, 0, 10, false);
    assert_eq!(vec!["彼は当選の見込みが十分ある。", "彼は年こそ若いが十分その仕事をやっていける。"], sentences(&others));
    assert_eq!(vec!["彼は年こそ若いが十分その仕事をやっていける。"], sentences(&corpus.page("十分", Some("じゅうぶん"), None, 1, 10, false)));
    assert_eq!(vec!["時間は十分だ。"], sentences(&corpus.page("十分", Some("じゅうぶん"), Some("だ"), 0, 10, false)));
}

#[test]
fn an_example_has_the_sentence_with_the_word_its_furigana_translation_recording_and_source() {
    let built = build_corpus();
    let corpus = &built.corpus;
    let page = corpus.page("十分", Some("じゅうぶん"), Some("だ"), 0, 1, false);
    assert_eq!(1, page.len());
    let example = &page[0];
    assert_eq!(example_sentences::TATOEBA, example.source);
    assert_eq!("十分", word_of(example));
    assert_eq!("時間[じかん]は 十分[じゅうぶん]だ。", example.furigana);
    assert_eq!("There's plenty of time.", example.translation);
    assert_eq!(Some("https://api.tatoeba.org/v1/audios/5001/file"), example.audio.as_deref());
    assert_eq!(
        "<a href=\"https://tatoeba.org/sentences/show/2\">Tatoeba #2</a> (CC BY 2.0 FR) · audio: yomi, CC BY-NC 4.0",
        example.credit
    );
    assert_eq!("hiroi_tatoeba_2", example.media);
    // A recording without a license can't be downloaded
    let other = corpus.page("十分", Some("じゅうぶん"), None, 0, 1, false);
    assert_eq!(1, other.len());
    assert_eq!(None, other[0].audio);
}

#[test]
fn the_best_for_a_card_has_a_recording_then_was_checked() {
    let built = build_corpus();
    let corpus = &built.corpus;
    assert_eq!(vec!["時間は十分だ。"], sentences(&corpus.best("十分", Some("じゅうぶん"), 1)));
    assert_eq!(4, corpus.best("十分", Some("じゅうぶん"), 10).len());
}

#[test]
fn a_reading_tells_words_written_the_same_apart() {
    let built = build_corpus();
    let corpus = &built.corpus;
    assert_eq!(vec!["彼は生の魚を食べない。"], sentences(&corpus.best("生", Some("なま"), 5)));
    assert_eq!(vec!["生を感じる。"], sentences(&corpus.best("生", Some("せい"), 5)));
    assert_eq!(2, corpus.count("生", None));
}

#[test]
fn a_word_in_kana_finds_it_written_in_kana_under_its_kanji() {
    let built = build_corpus();
    let corpus = &built.corpus;
    // する: 為る, written した in both sentences
    let examples = corpus.best("する", Some("する"), 5);
    assert_eq!(2, examples.len());
    assert!(examples.iter().all(|e| word_of(e) == "した"));
    assert_eq!(2, corpus.count("為る", Some("する")));
}

#[test]
fn no_examples_for_a_word_it_hasnt() {
    let built = build_corpus();
    let corpus = &built.corpus;
    assert_eq!(Vec::<Group>::new(), corpus.groups("猫", Some("ねこ"), false));
    assert_eq!(0, corpus.count("", None));
}

#[test]
fn reads_index_lines() {
    let tokens = tokens("彼(かれ)[01] は 其の[01]{その} が(#2028930) 十分(じゅうぶん)~ 有る{ある}");
    assert_eq!(
        vec![
            Token::new("彼", Some("かれ"), "彼", false),
            Token::new("は", None, "は", false),
            Token::new("其の", None, "その", false),
            Token::new("が", None, "が", false),
            Token::new("十分", Some("じゅうぶん"), "十分", true),
            Token::new("有る", None, "ある", false),
        ],
        tokens
    );
    assert_eq!(vec![0, 1, 2, 5, 6, -1], positions("彼はその!が十分", &tokens));
}

#[test]
fn sentence_html_puts_the_word_in_bold_in_its_furigana() {
    let built = build_corpus();
    let corpus = &built.corpus;
    let example = &corpus.page("十分", Some("じゅうぶん"), Some("だ"), 0, 1, false)[0];
    assert_eq!(
        "<ruby><rb>時間</rb><rt>じかん</rt></ruby>は<b><ruby><rb>十分</rb><rt>じゅうぶん</rt></ruby></b>だ。",
        example_sentences::sentence_html(example)
    );
    let without_furigana = &corpus.page("十分", Some("じゅうぶん"), None, 0, 1, false)[0];
    assert_eq!("彼は当選の見込みが<b>十分</b>ある。", example_sentences::sentence_html(without_furigana));
}

#[test]
fn positions_and_lengths_in_the_file_are_kotlins_utf16_ones() {
    // 𠮟 and 😀 take two UTF-16 units each: 𠮟 0-1, る 2, 😀 3-4, は 5, 叱 6, る 7
    let tokens = tokens("𠮟る は 叱る");
    assert_eq!(vec![0, 5, 6], positions("𠮟る😀は叱る", &tokens));
    assert_eq!(3, Token::new("𠮟る", None, "𠮟るの", false).word_length());

    let dir = std::env::temp_dir().join(format!("corpus-utf16-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("examples.bin");
    let examples = "A: 😀𠮟られた。\tI was scolded.#ID=1_2\nB: 𠮟る{𠮟られた}";
    assert_eq!(1, build(&|| Ok(examples.as_bytes()), None, None, &file, &|_| {}).unwrap());
    let corpus = ExampleCorpus::open(&file).unwrap();
    let postings = corpus.postings("𠮟る", None);
    assert_eq!(1, postings.len());
    // The sentence's length as Kotlin's: 8 units for 6 chars
    assert_eq!(8, postings[0] & 0xff);
    // The word's start and length as Kotlin writes them (the start + 1 in the file)
    let records = corpus.record(0).unwrap();
    assert_eq!((vec![2], vec![5]), (records[0].starts.clone(), records[0].lengths.clone()));
    let page = corpus.page("𠮟る", None, None, 0, 1, false);
    assert_eq!(Some(1..5), page[0].word);
    assert_eq!("𠮟られた", word_of(&page[0]));
    drop(corpus);
    let _ = std::fs::remove_dir_all(&dir);
}
