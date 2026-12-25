//! The smallest program that loads both models and runs each once, for the binary's size:
//! build with only one engine's feature (README of RESULTS.md).

use ocr_bench::{Model, models_dir, rec_pattern};

fn main() -> ocr_bench::Result<()> {
    let dir = models_dir();
    let det_input = vec![0.5f32; 3 * 320 * 320];
    let (rec_input, rec_shape) = rec_pattern(320, 1);
    #[cfg(feature = "tract")]
    let (mut det, mut rec): (Box<dyn Model>, Box<dyn Model>) = {
        use ocr_bench::tract::*;
        let rec = symbolic(parse(&dir.join("rec.onnx"))?, [Some(1), Some(3), Some(48), None], 1, 4)?;
        (Box::new(PerShape { model: parse(&dir.join("det.onnx"))?, threads: 4, plans: Default::default() }), Box::new(Symbolic(rec)))
    };
    #[cfg(all(feature = "ort", not(feature = "tract")))]
    let (mut det, mut rec): (Box<dyn Model>, Box<dyn Model>) = {
        use ocr_bench::ort::*;
        (Box::new(Ort(load(&dir.join("det.onnx"), 4)?)), Box::new(Ort(load(&dir.join("rec.onnx"), 4)?)))
    };
    let (d, _) = det.run(&det_input, [1, 3, 320, 320])?;
    let (r, s) = rec.run(&rec_input, rec_shape)?;
    println!("det {} values, rec {:?} {}", d.len(), s, r.len());
    Ok(())
}
