//! Times the on-device translation (a development aid):
//!   translate slimt MODEL_DIR [PIVOT_DIR] -- TEXT…   Firefox's models (a folder with model, lex,
//!                                                   vocab or srcvocab and trgvocab), all texts in one go
//!   translate lfm2 MODEL.gguf [THREADS] -- TEXT…     LFM2 into English, one text after another
//!                                                   (HIROI_GGML_CPU=base: without x86-64-v3's code)
use std::path::Path;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let split = args.iter().position(|it| it == "--").expect("-- before the texts");
    let (head, texts) = (&args[..split], &args[split + 1..]);
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    match head.first().map(String::as_str) {
        #[cfg(feature = "slimt")]
        Some("slimt") => slimt(Path::new(&head[1]), head.get(2).map(Path::new), &texts),
        #[cfg(feature = "lfm2")]
        Some("lfm2") => lfm2(Path::new(&head[1]), head.get(2).map_or(4, |it| it.parse().unwrap()), &texts),
        _ => panic!("slimt or lfm2 (in this build?)"),
    }
}

#[cfg(feature = "slimt")]
fn slimt(dir: &Path, pivot: Option<&Path>, texts: &[&str]) {
    use hiroi_translation::slimt::{Model, Service};
    let load = |dir: &Path| {
        let file = |name: &str| Some(dir.join(name)).filter(|it| it.is_file());
        let vocabulary = file("vocab").or_else(|| file("srcvocab")).expect("a vocabulary");
        Model::load(&dir.join("model"), &vocabulary, file("trgvocab").as_deref(), &dir.join("lex")).unwrap()
    };
    let started = Instant::now();
    let mut service = Service::new().unwrap();
    let mut model = load(dir);
    let mut pivot = pivot.map(load);
    println!("loaded in {} ms", started.elapsed().as_millis());
    for round in 0..3 {
        let started = Instant::now();
        let out = service.translate(&mut model, pivot.as_mut(), texts).unwrap();
        println!("round {round}: {} texts in {} ms", texts.len(), started.elapsed().as_millis());
        if round == 0 {
            for (text, translation) in texts.iter().zip(&out) {
                println!("  {text} → {translation}");
            }
        }
    }
    let started = Instant::now();
    for text in texts {
        service.translate(&mut model, pivot.as_mut(), &[text]).unwrap();
    }
    println!(
        "one at a time: {} ms a text",
        started.elapsed().as_millis() / texts.len().max(1) as u128
    );
}

#[cfg(feature = "lfm2")]
fn lfm2(path: &Path, threads: usize, texts: &[&str]) {
    use hiroi_translation::llm::{self, Llm};
    llm::init(std::env::var_os("HIROI_GGML_BACKENDS").as_deref().map(Path::new));
    let started = Instant::now();
    let mut model = Llm::load(path, threads, 1).unwrap();
    println!(
        "loaded in {} ms ({threads} threads, CPU code {:?})",
        started.elapsed().as_millis(),
        llm::cpu_code()
    );
    let mut total = 0;
    for (i, text) in texts.iter().enumerate() {
        let started = Instant::now();
        let mut first = None;
        let mut pieces = 0;
        let out = model
            .generate("Translate to English.", text, 512, &mut |_| {
                first.get_or_insert_with(|| started.elapsed().as_millis());
                pieces += 1;
                true
            })
            .unwrap();
        let ms = started.elapsed().as_millis();
        if i > 0 {
            total += ms;
        }
        println!(
            "  {ms} ms (first piece {} ms, {pieces} pieces): {text} → {}",
            first.unwrap_or(0),
            out.trim()
        );
    }
    if texts.len() > 1 {
        println!("after the first: {} ms a text", total / (texts.len() - 1) as u128);
    }
}
