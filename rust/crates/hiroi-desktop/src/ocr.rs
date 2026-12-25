//! PaddleOCR's models ([PaddleOcr], run by tract), as the Kotlin app's Ocr.kt: loaded once, in
//! the background as Hiroi starts ([preload]), and kept. The models are found in (the first that
//! has them) `$HIROI_OCR_MODELS`, `<the program's folder>/../share/hiroi/ocr` (installed) and the
//! repository's `build/ocr-models/ocr` (a development build).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use hiroi_core::ocr::engines::tract_paddle_ocr;
use hiroi_core::ocr::paddle_ocr::{PaddleOcr, Picture};
use hiroi_core::ocr_blocks;
use hiroi_core::screen_source::Box as PixelBox;
use hiroi_core::screen_text::ScreenBlock;

use crate::paths;

/// The models, once loaded (or why they couldn't be)
static OCR: OnceLock<Result<Arc<PaddleOcr>, String>> = OnceLock::new();
/// Held while they load, so a read waits for the loading that's under way
static LOADING: Mutex<()> = Mutex::new(());

/// Where the models are: the first folder with a `det.onnx` in it
pub fn models_dir() -> Option<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("HIROI_OCR_MODELS") {
        dirs.push(PathBuf::from(dir));
    }
    if let Some(exe) = paths::exe_dir() {
        dirs.push(exe.join("../share/hiroi/ocr"));
    }
    dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../build/ocr-models/ocr"));
    dirs.into_iter().find(|it| it.join("det.onnx").is_file())
}

/// Loads the models now, on a thread of its own, so the first screen is read sooner; then gets the
/// detector ready for a screen of `width` × `height`
pub fn preload(width: i32, height: i32) {
    std::thread::Builder::new()
        .name("hiroi-ocr-load".into())
        .spawn(move || {
            if let Ok(ocr) = load() {
                let started = Instant::now();
                ocr.warm_up(width, height);
                log::info!("OCR ready for {width}x{height} in {} ms", started.elapsed().as_millis());
            }
        })
        .ok();
}

/// The models, loaded the first time; blocks until they are
pub fn load() -> Result<Arc<PaddleOcr>, String> {
    if let Some(ocr) = OCR.get() {
        return ocr.clone();
    }
    let _loading = LOADING.lock().unwrap_or_else(|it| it.into_inner());
    OCR.get_or_init(|| {
        let started = Instant::now();
        let dir = models_dir().ok_or_else(|| "the OCR models aren't installed (set HIROI_OCR_MODELS to their folder)".to_owned())?;
        let ocr = tract_paddle_ocr(&dir).map_err(|it| it.to_string())?;
        log::info!("OCR models loaded from {} in {} ms", dir.display(), started.elapsed().as_millis());
        Ok(Arc::new(ocr))
    })
    .clone()
}

/// The text of `picture`, in blocks ([ocr_blocks::of_picture]). Blocks until it's read.
pub fn read(picture: &Picture) -> Result<Vec<ScreenBlock>, String> {
    let ocr = load()?;
    let started = Instant::now();
    let lines = ocr.read(picture).map_err(|it| it.to_string())?;
    log::info!("{}x{} read in {} ms", picture.width, picture.height, started.elapsed().as_millis());
    Ok(ocr_blocks::of_picture(&lines))
}

/// The text in `area` of `picture`, read from it alone ([PaddleOcr::read_area]), in blocks, each with `area`
pub fn read_area(picture: &Picture, area: PixelBox) -> Result<Vec<ScreenBlock>, String> {
    let ocr = load()?;
    let lines = ocr.read_area(picture, &area).map_err(|it| it.to_string())?;
    Ok(ocr_blocks::of_picture(&lines)
        .into_iter()
        .map(|it| ScreenBlock { area: Some(area), ..it })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The desktop's OCR on core's test page (skipped without the models)
    #[test]
    fn a_page_is_read_in_blocks_and_an_area_by_itself() {
        if models_dir().is_none() {
            eprintln!("no OCR models: skipped");
            return;
        }
        let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/ocr/p1.png")).unwrap();
        let page = crate::images::decode(&bytes).unwrap();
        let blocks = read(&page).unwrap();
        let texts: Vec<&str> = blocks.iter().map(|it| it.text.as_str()).collect();
        assert!(texts.contains(&"駅前の喫茶店で"), "{texts:?}");
        // A paragraph's rows are one block, as on the phone
        assert!(
            texts
                .iter()
                .any(|it| it.starts_with("朝の駅前は通勤客で") && it.ends_with("評判がいい。")),
            "{texts:?}"
        );
        let title = blocks.iter().find(|it| it.text == "駅前の喫茶店で").unwrap().bounds;
        let area = PixelBox::new(title.left - 20, title.top - 20, title.right + 20, title.bottom + 20);
        let read = read_area(&page, area).unwrap();
        assert_eq!(read.iter().map(|it| it.text.as_str()).collect::<Vec<_>>(), ["駅前の喫茶店で"]);
        assert_eq!(read[0].area, Some(area));
    }
}
