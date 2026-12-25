//! ocr-bench <command> [--engine E] [--threads N] [--reps R]
//!
//! Commands:
//! - info: the models' declared inputs and operators, whether tract optimizes them
//! - bench: load times, detector and recognizer inference times, a page's pipeline
//! - compare: tract's and ort's outputs on the same inputs, and the CTC text of strips
//!
//! Engines: tract-sym (one plan, symbolic dims), tract-fixed (a plan per input size, made when
//! first seen), ort (ONNX Runtime 1.31).

use ocr_bench::*;
use std::time::Instant;

fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

fn pictures() -> Vec<(String, Picture)> {
    let mut out: Vec<(String, Picture)> = (1..=8)
        .map(|i| {
            let name = format!("p{i}");
            let p = Picture::load_png(&test_pictures_dir().join(format!("{name}.png"))).unwrap();
            (name, p)
        })
        .collect();
    out.push(("phone1080x2400".into(), Picture::synthetic(1080, 2400)));
    out
}

fn load(engine: &str, which: &str, threads: usize) -> Result<Box<dyn Model>> {
    let path = models_dir().join(format!("{which}.onnx"));
    let dims = if which == "det" { [Some(1), Some(3), None, None] } else { [Some(1), Some(3), Some(48), None] };
    let _ = (&path, dims, threads);
    match engine {
        #[cfg(feature = "tract")]
        // The detector can't be optimized with symbolic sides (`info`): a plan per size for it
        "tract-sym" if which == "det" => Ok(Box::new(tract::PerShape { model: tract::parse(&path)?, threads, plans: Default::default() })),
        "tract-sym" => Ok(Box::new(tract::Symbolic(tract::symbolic(tract::parse(&path)?, dims, 1, threads)?))),
        #[cfg(feature = "tract")]
        "tract-fixed" => Ok(Box::new(tract::PerShape { model: tract::parse(&path)?, threads, plans: Default::default() })),
        #[cfg(feature = "ort")]
        "ort" => Ok(Box::new(ort::Ort(ort::load(&path, threads)?))),
        _ => Err(format!("unknown engine {engine}").into()),
    }
}

fn main() -> Result<()> {
    let command = std::env::args().nth(1).unwrap_or_else(|| "bench".into());
    let engine = arg("--engine").unwrap_or_else(|| "tract-sym".into());
    let threads: usize = arg("--threads").map(|t| t.parse().unwrap()).unwrap_or(4);
    let reps: usize = arg("--reps").map(|t| t.parse().unwrap()).unwrap_or(5);
    match command.as_str() {
        "info" => info(),
        "bench" => bench(&engine, threads, reps),
        "compare" => compare(threads),
        "pages-par" => pages_par(&engine, threads, reps),
        "duel" => duel(&arg("--engines").unwrap_or_else(|| "tract-sym,ort".into()), threads, reps),
        _ => Err(format!("unknown command {command}").into()),
    }
}

#[cfg(feature = "tract")]
fn info() -> Result<()> {
    use tract_onnx::prelude::*;
    for which in ["det", "rec"] {
        let path = models_dir().join(format!("{which}.onnx"));
        let as_is = tract::parse_as_is(&path)?;
        println!("{which}: declared input {}", tract::declared_input(&as_is)?);
        let t = Instant::now();
        match as_is.into_optimized() {
            Ok(m) => println!("{which}: as is (declared symbols, batch symbolic): optimized in {:.0} ms, output {:?}", ms(t), m.output_fact(0)?),
            Err(e) => println!("{which}: as is: fails to optimize: {e:#}"),
        }
        let t = Instant::now();
        let model = tract::parse(&path)?;
        println!("{which}: parsed without value info in {:.0} ms; declared input {}", ms(t), tract::declared_input(&model)?);
        let mut ops: Vec<String> = model.nodes().iter().map(|n| n.op.name().to_string()).collect();
        ops.sort();
        ops.dedup();
        println!("{which}: {} nodes, ops: {}", model.nodes().len(), ops.join(" "));
        let dims = if which == "det" { [Some(1), Some(3), None, None] } else { [Some(1), Some(3), Some(48), None] };
        for multiple in [1, 32] {
            let t = Instant::now();
            match tract::with_symbols(model.clone(), dims, multiple)?.into_optimized() {
                Ok(o) => println!("{which}: symbolic dims x{multiple}: optimized in {:.0} ms, output {:?}", ms(t), o.output_fact(0)?),
                Err(e) => println!("{which}: symbolic dims x{multiple}: fails to optimize: {e:#}"),
            }
        }
        let t = Instant::now();
        let opt = if which == "det" {
            let t = Instant::now();
            let o = tract::with_symbols(model.clone(), [Some(1), Some(3), Some(960), Some(448)], 1)?.into_optimized()?;
            println!("{which}: optimized for 1x3x960x448 in {:.0} ms", ms(t));
            o
        } else {
            tract::with_symbols(model.clone(), dims, 1)?.into_optimized()?
        };
        println!("{which}: optimized in {:.0} ms, output {:?}", ms(t), opt.output_fact(0)?);
        let mut ops: Vec<String> = opt.nodes().iter().map(|n| n.op.name().to_string()).collect();
        ops.sort();
        ops.dedup();
        println!("{which}: optimized: {} nodes, ops: {}", opt.nodes().len(), ops.join(" "));
    }
    Ok(())
}

#[cfg(not(feature = "tract"))]
fn info() -> Result<()> {
    Err("needs tract".into())
}

fn bench(engine: &str, threads: usize, reps: usize) -> Result<()> {
    println!("engine={engine} threads={threads} reps={reps}");
    // 1. Load
    let t = Instant::now();
    let mut det = load(engine, "det", threads)?;
    println!("load det {:.1} ms", ms(t));
    let t = Instant::now();
    let mut rec = load(engine, "rec", threads)?;
    println!("load rec {:.1} ms", ms(t));

    // 2. Detector, on each picture's input as PaddleOcr.kt makes it
    let pictures = pictures();
    for (name, picture) in &pictures {
        let (input, shape) = det_input(picture);
        let t = Instant::now();
        det.run(&input, shape)?;
        let first = ms(t);
        let mut times = Vec::new();
        for _ in 0..reps {
            let t = Instant::now();
            det.run(&input, shape)?;
            times.push(ms(t));
        }
        println!("det {name} {}x{} first {first:.1} ms median {:.1} ms", shape[3], shape[2], median(times));
    }

    // 3. Recognizer, strips of typical widths, batch 1 as PaddleOcr.kt (and a batch for interest)
    for (width, batch) in [(80, 1), (160, 1), (320, 1), (640, 1), (960, 1), (1600, 1), (320, 6)] {
        let (input, shape) = rec_pattern(width, batch);
        let t = Instant::now();
        let oshape = match rec.run(&input, shape) {
            Ok((_, s)) => s,
            Err(e) => {
                // tract-sym's recognizer has its batch fixed at 1, as PaddleOcr.kt feeds it
                println!("rec 48x{width} batch {batch}: {e}");
                continue;
            }
        };
        let first = ms(t);
        let mut times = Vec::new();
        for _ in 0..reps {
            let t = Instant::now();
            rec.run(&input, shape)?;
            times.push(ms(t));
        }
        println!("rec 48x{width} batch {batch} first {first:.1} ms median {:.1} ms (output {:?})", median(times), oshape);
    }

    // 4. A page's pipeline: detector, the strips it finds, each read (batch 1). Twice: the first
    // pass pays tract-fixed's plan for each new size, the second is warm
    for pass in ["cold", "warm"] {
        let mut total_all = 0.0;
        for (name, picture) in &pictures {
            if name.starts_with("phone") {
                continue;
            }
            let t = Instant::now();
            let (input, shape) = det_input(picture);
            let (prob, _) = det.run(&input, shape)?;
            let det_ms = ms(t);
            let boxes = boxes(&prob, shape[3], shape[2], picture);
            let t = Instant::now();
            let mut widths = Vec::new();
            for b in &boxes {
                let (input, shape) = rec_input(&strip(picture, b));
                widths.push(shape[3]);
                rec.run(&input, shape)?;
            }
            let rec_ms = ms(t);
            total_all += det_ms + rec_ms;
            widths.sort();
            println!(
                "page {pass} {name} det {det_ms:.1} ms, {} strips (widths median {} max {}) rec {rec_ms:.1} ms, total {:.1} ms",
                boxes.len(),
                widths.get(widths.len() / 2).unwrap_or(&0),
                widths.last().unwrap_or(&0),
                det_ms + rec_ms
            );
        }
        println!("pages {pass} total {total_all:.1} ms");
    }
    Ok(())
}

/// The pages' pipeline with the lines read [threads] at a time, each by a single-threaded
/// recognizer (tract-sym: one plan shared by the threads; ort: a session for each, as ort's
/// `run` takes `&mut self`); the detector with [threads] threads
fn pages_par(engine: &str, threads: usize, reps: usize) -> Result<()> {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    println!("engine={engine} threads={threads} (lines in parallel)");
    let mut det = load(engine, "det", threads)?;
    let workers: Vec<Mutex<Box<dyn Model + Send>>> = match engine {
        #[cfg(feature = "tract")]
        "tract-sym" => {
            let plan = tract::symbolic(tract::parse(&models_dir().join("rec.onnx"))?, [Some(1), Some(3), Some(48), None], 1, 1)?;
            (0..threads).map(|_| Mutex::new(Box::new(tract::Symbolic(plan.clone())) as Box<dyn Model + Send>)).collect()
        }
        #[cfg(feature = "ort")]
        "ort" => (0..threads)
            .map(|_| Ok(Mutex::new(Box::new(ort::Ort(ort::load(&models_dir().join("rec.onnx"), 1)?)) as Box<dyn Model + Send>)))
            .collect::<Result<_>>()?,
        _ => return Err("tract-sym or ort".into()),
    };
    let pictures = pictures();
    for pass in 0..=reps {
        let mut total_all = 0.0;
        for (name, picture) in &pictures {
            if name.starts_with("phone") {
                continue;
            }
            let t = Instant::now();
            let (input, shape) = det_input(picture);
            let (prob, _) = det.run(&input, shape)?;
            let det_ms = ms(t);
            let boxes = boxes(&prob, shape[3], shape[2], picture);
            let t = Instant::now();
            let next = AtomicUsize::new(0);
            std::thread::scope(|s| {
                for w in &workers {
                    let (next, boxes) = (&next, &boxes);
                    s.spawn(move || {
                        let mut model = w.lock().unwrap();
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some(b) = boxes.get(i) else { break };
                            let (input, shape) = rec_input(&strip(picture, b));
                            model.run(&input, shape).unwrap();
                        }
                    });
                }
            });
            let rec_ms = ms(t);
            total_all += det_ms + rec_ms;
            if pass > 0 {
                println!("page par {name} det {det_ms:.1} ms, {} strips rec {rec_ms:.1} ms, total {:.1} ms", boxes.len(), det_ms + rec_ms);
            }
        }
        if pass > 0 {
            println!("pages par total {total_all:.1} ms");
        }
    }
    Ok(())
}

/// Engines' inference times on the same inputs, run in turns (the machine is shared: whatever
/// else runs slows each alike), after a warm-up run each (which makes tract's per-size plans)
fn duel(engines: &str, threads: usize, reps: usize) -> Result<()> {
    let engines: Vec<&str> = engines.split(',').collect();
    let mut models: Vec<(Box<dyn Model>, Box<dyn Model>)> =
        engines.iter().map(|e| Ok((load(e, "det", threads)?, load(e, "rec", threads)?))).collect::<Result<_>>()?;
    let pictures = pictures();
    let mut inputs: Vec<(String, bool, Vec<f32>, [usize; 4])> = Vec::new();
    for name in ["phone1080x2400", "p1", "p6"] {
        let p = &pictures.iter().find(|(n, _)| n == name).unwrap().1;
        let (i, s) = det_input(p);
        inputs.push((format!("det {name} {}x{}", s[3], s[2]), true, i, s));
    }
    for w in [160, 320, 960] {
        let (i, s) = rec_pattern(w, 1);
        inputs.push((format!("rec 48x{w}"), false, i, s));
    }
    println!("threads={threads} reps={reps} engines={engines:?}");
    for (label, is_det, input, shape) in &inputs {
        let mut times = vec![Vec::new(); engines.len()];
        for round in 0..=reps {
            for (k, (det, rec)) in models.iter_mut().enumerate() {
                let m = if *is_det { det } else { rec };
                let t = Instant::now();
                m.run(input, *shape)?;
                if round > 0 {
                    times[k].push(ms(t));
                }
            }
        }
        let cells: Vec<String> = engines.iter().zip(times).map(|(e, t)| format!("{e} {:.1}", median(t))).collect();
        println!("{label}: {} ms", cells.join(", "));
    }
    Ok(())
}

#[cfg(all(feature = "tract", feature = "ort"))]
fn compare(threads: usize) -> Result<()> {
    let classes = Classes::load(&models_dir().join("characters.txt"))?;
    let mut tdet = load("tract-sym", "det", threads)?;
    let mut odet = load("ort", "det", threads)?;
    let mut trec = load("tract-sym", "rec", threads)?;
    let mut orec = load("ort", "rec", threads)?;
    let mut fdet = load("tract-fixed", "det", threads)?;
    let mut frec = load("tract-fixed", "rec", threads)?;
    let diff = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0f32, f32::max);
    let mut same = 0;
    let mut strips = 0;
    let mut worst_rec = 0f32;
    for (name, picture) in pictures() {
        let (input, shape) = det_input(&picture);
        let (t, ts) = tdet.run(&input, shape)?;
        let (o, os) = odet.run(&input, shape)?;
        let (f, _) = fdet.run(&input, shape)?;
        assert_eq!(ts, os);
        // Pixels on the other side of the 0.3 threshold
        let flips = t.iter().zip(&o).filter(|(a, b)| (**a > 0.3) != (**b > 0.3)).count();
        println!(
            "det {name} {:?}: max |tract-sym - ort| {:.2e}, |tract-fixed - ort| {:.2e}, pixels across 0.3: {flips} of {}",
            os,
            diff(&t, &o),
            diff(&f, &o),
            o.len()
        );
        if name.starts_with("phone") {
            continue;
        }
        // The strips ort's map finds, read by each
        for b in boxes(&o, shape[3], shape[2], &picture) {
            let (input, shape) = rec_input(&strip(&picture, &b));
            let (t, ts) = trec.run(&input, shape)?;
            let (o, os) = orec.run(&input, shape)?;
            let (f, _) = frec.run(&input, shape)?;
            assert_eq!(ts, os);
            let d = diff(&t, &o).max(diff(&f, &o));
            worst_rec = worst_rec.max(d);
            let tt = classes.decode(&t, ts[1], ts[2]);
            let ot = classes.decode(&o, os[1], os[2]);
            let ft = classes.decode(&f, os[1], os[2]);
            strips += 1;
            if tt == ot && ft == ot {
                same += 1;
            } else {
                println!("  DIFFERENT {name} 48x{}: tract-sym {tt:?} tract-fixed {ft:?} ort {ot:?}", shape[3]);
            }
            if strips % 10 == 1 {
                println!("  rec {name} 48x{} max diff {d:.2e}: {ot}", shape[3]);
            }
        }
    }
    println!("rec: {same} of {strips} strips read the same by tract-sym, tract-fixed and ort; worst max |diff| {worst_rec:.2e}");
    Ok(())
}

#[cfg(not(all(feature = "tract", feature = "ort")))]
fn compare(_threads: usize) -> Result<()> {
    Err("needs tract and ort".into())
}
