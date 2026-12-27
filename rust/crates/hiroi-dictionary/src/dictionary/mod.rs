//! Port of the `dictionary` package.

pub mod bank_reader;
pub mod dictionary_db;
pub mod dictionary_file;
pub mod dictionary_images;
pub mod dictionary_info;
pub mod dictionary_kind;
pub mod dictionary_settings;
pub mod dictionary_updates;
pub mod found_updates;
pub mod headword_mark;
pub mod meanings;
pub mod raster_header;
pub mod result_tabs;
pub mod spelling;
pub mod tags;
pub mod translator;
pub mod wadoku;
pub mod yomitan;

// hiroi-base's part of the package (settings and saved screens write zips too), whole here
pub use hiroi_base::dictionary::{hiroi_collection, zip_archive, zip_stream};
