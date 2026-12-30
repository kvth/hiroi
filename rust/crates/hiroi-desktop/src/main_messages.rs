//! The messages between the window's page (main.html and its modules) and Rust
//! ([crate::main_window]), as serde enums. Three kinds:
//!
//! - [Message]: what the page posts and needs no answer for (`hiroi.post({type: …})`): `ready`,
//!   `painted`, `tab` (the page shown), `slots` (where the web views of results and kanji go),
//!   `search` (the search box's text as typed), `back`, `kanjiTab`, `selfTest`, `toast`.
//! - [Ask]: what the page asks and awaits (`await hiroi.ask({type: …})`, WebKit's script message
//!   with a reply): the answer resolves the promise, an error rejects it. `start`; the forms
//!   (`form`, `set`); `kanji`; Dictionaries (`dictionaries`, `setEnabled`, `moveDictionary`,
//!   `deleteDictionary`, `importFiles`, `exportCollection`, `checkUpdates`, `installUpdates`,
//!   `setWeeklyCheck`); Anki (`anki`, `ankiConnect`, `ankiFields`, `ankiSave`); Marks
//!   (`marksState`, `marksSync`, `markRules`, `setMarkRules`); Screen (`screen`,
//!   `setScreenMethod`, `setBrief`, `copy`, `captureSoon`, `open`); Settings (`audioSources`,
//!   `setAudioSources`, `translationServices`, `setTranslationServices`, `translationModels`,
//!   `downloadModel`, `deleteModel`, `shareTargets`,
//!   `setShareTargets`, `examples`, `profiles`, `useProfile`, `addProfile`, `renameProfile`,
//!   `profileApps`, `setProfileApps`, `removeProfile`, `importBackup`, `exportBackup`, `about`,
//!   `quit`); and `chooseFiles` (a file dialog; the paths chosen, none
//!   if cancelled), which is how the page gets the files the asks above take.
//! - [Push]: what Rust tells the page by itself (`hiroi.on(type, f)`): `tab`, `search`,
//!   `searchText`, `searchMessage`, `dictionaryWork`, `dictionaries`, `examples`, `form`,
//!   `translationModels`.

use std::collections::HashMap;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

/// A slot's place in the page, in CSS pixels (the window's)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Message {
    Ready,
    Painted,
    /// The page shows tab `name` now, painted
    Tab { name: String },
    /// Where each web view goes: the slots shown, by name (`search`, `kanjiPage`, `kanjiResults`)
    Slots { slots: HashMap<String, Rect> },
    /// The search box's text, typed (120 ms after the last key), Esc's empty text too
    Search { text: String },
    /// Back (←, Alt+←): from a word looked up in a definition, else to the search before
    Back,
    /// The kanji page's Levels or Radicals (`jlpt`, `radicals`)
    KanjiTab { tab: String },
    /// A step of the self-test's, the page's own words
    SelfTest { text: String },
    /// A short notice to show
    Toast { text: String },
}

/// What file dialog `chooseFiles` opens
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Files {
    /// Yomitan dictionaries or a collection, to import (several)
    Dictionaries,
    /// Where the collection goes
    Collection,
    /// A settings backup to import
    BackupIn,
    /// Where a backup goes
    BackupOut,
    /// Pictures or saved screens to read (several)
    Pictures,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    #[serde(rename = "type")]
    pub type_: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub query: String,
    pub color: String,
    pub enabled: bool,
}

/// A share target as the page edits it (core's ShareTarget, the phone's fields)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareTarget {
    #[serde(rename = "type")]
    pub type_: String,
    pub name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub template: String,
    #[serde(default)]
    pub action: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Ask {
    /// The version, the paths, and the tab to open first
    Start,
    /// Settings form `section` ([crate::settings_pages::form])
    Form { section: String },
    /// A form's control changed, or its button was clicked ([crate::settings_pages::set])
    Set { section: String, key: String, value: Json },
    ChooseFiles { files: Files },
    /// The kanji page's tab, as it was left (`jlpt` or `radicals`)
    Kanji,

    // Dictionaries
    Dictionaries,
    SetEnabled { id: i64, enabled: bool },
    MoveDictionary { id: i64, by: i32 },
    /// Deletes it (the page asked whether to)
    DeleteDictionary { id: i64 },
    /// Imports the Yomitan zips or collections at `paths`, in the background
    ImportFiles { paths: Vec<String> },
    ExportCollection { path: String },
    /// Asks each dictionary's update link; `quiet` is the weekly check
    CheckUpdates { quiet: bool },
    /// Downloads and imports the updates of `ids`
    InstallUpdates { ids: Vec<i64> },
    SetWeeklyCheck { on: bool },

    // Anki
    Anki,
    /// The decks and note types of AnkiConnect at `url`
    AnkiConnect { url: String, key: String },
    /// The fields of note type `model`, each with what it had (`current`) or Yomitan's default
    AnkiFields { model: String, current: IndexMap<String, String> },
    AnkiSave {
        url: String,
        key: String,
        deck: String,
        model: String,
        fields: IndexMap<String, String>,
        tags: String,
    },

    // Marks
    MarksState,
    MarksSync,
    MarkRules,
    SetMarkRules { rules: Vec<Rule> },

    // Screen
    Screen,
    SetScreenMethod { name: String },
    /// The word under the mouse in short over the screen, on or off
    SetBrief { on: bool },
    Copy { text: String },
    /// The window out of the way, and the screen read 3 s later
    CaptureSoon,
    /// Pictures or saved screens read in overlays of their own
    Open { paths: Vec<String> },

    // Settings
    AudioSources,
    SetAudioSources { sources: Vec<Source> },
    TranslationServices,
    SetTranslationServices { services: Vec<Source> },
    /// Firefox's models' and LFM2's state ([crate::offline_translation::models])
    TranslationModels,
    /// Downloads `engine`'s model ("firefox": those the language translated into needs; "lfm2"),
    /// in the background, its progress pushed as `translationModels`
    DownloadModel { engine: String },
    DeleteModel { engine: String },
    /// The share targets (the profile's, the phone's "share" settings) and the presets
    ShareTargets,
    SetShareTargets { targets: Vec<ShareTarget> },
    /// What the examples' status says now
    Examples,
    Profiles,
    UseProfile { id: i32 },
    AddProfile { name: String },
    RenameProfile { id: i32, name: String },
    /// The apps to tick for profile `id`: its own, then those Hiroi was opened over lately, and
    /// the profile another is in
    ProfileApps { id: i32 },
    /// Profile `id` is for these apps (each taken from any other)
    SetProfileApps { id: i32, apps: Vec<String> },
    RemoveProfile { id: i32 },
    ImportBackup { path: String },
    ExportBackup { path: String, keys: bool },
    About,
    Quit,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Push {
    /// Show tab `name`
    Tab { name: &'static str },
    /// `hiroi --search`: the text in the search box, searched as typed
    Search { text: String },
    /// The search box's text, set by Back or a tile, not searched again
    SearchText { text: String },
    /// A message in place of the results; None: the results
    SearchMessage { text: Option<String> },
    /// The dictionaries' work: `progress` 0–1 (None: not known), `text`; `working` until it's done
    DictionaryWork { working: bool, progress: Option<f64>, text: String },
    /// The dictionaries changed: ask for them again
    Dictionaries,
    /// Tatoeba's sentences' status, as the Settings page says it
    Examples { text: String },
    /// Form `section` changed elsewhere: ask for it again
    Form { section: &'static str },
    /// The translation models' state, as `translationModels` answers
    TranslationModels { models: Json },
}
