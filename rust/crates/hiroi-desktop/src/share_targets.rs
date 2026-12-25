//! The share targets, as the phone's (its "share" settings, so a backup's come along): links that
//! open in the browser with the text in them (DeepL, ChatGPT, Jisho…). The phone's targets that
//! send text to an Android app have no meaning here and are left out of the menu, but kept. The
//! Kotlin app's ShareTargets.kt.

use hiroi_core::settings::key_value_store::KeyValueStore;
use hiroi_core::share::share_target::{self, ShareTarget};
use hiroi_core::translation::translation_service::TargetLanguage;
use hiroi_core::translation::translation_settings::TranslationSettings;
use serde_json::Value;

use crate::desktop;

pub const PREFS: &str = "share";
const KEY: &str = "targets";

/// The targets kept in `prefs` (the profile's "share" settings), else the phone's defaults
pub fn load(prefs: &dyn KeyValueStore) -> Vec<ShareTarget> {
    prefs
        .get_string(KEY, None)
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|it| it.as_array()?.iter().map(ShareTarget::from_json).collect::<Option<Vec<_>>>())
        .unwrap_or_else(share_target::defaults)
}

pub fn save(targets: &[ShareTarget], prefs: &dyn KeyValueStore) {
    let list = Value::Array(targets.iter().map(ShareTarget::to_json).collect());
    prefs.edit().put_string(KEY, Some(&list.to_string())).apply();
}

/// The targets that work here: links
pub fn usable(prefs: &dyn KeyValueStore) -> Vec<ShareTarget> {
    load(prefs).into_iter().filter(|it| it.type_ == "url" && !it.url.trim().is_empty()).collect()
}

/// `target`'s link for `text`, the translation language's code and name in it
pub fn link(target: &ShareTarget, text: &str) -> String {
    let code = TranslationSettings::new(&*desktop::preferences("translation")).target();
    target.link(text, &code, TargetLanguage::of(&code).name)
}

/// `text` sent to `target`: its link opened in the browser
pub fn send(target: &ShareTarget, text: &str) {
    let uri = link(target, text);
    if let Err(error) = gtk::gio::AppInfo::launch_default_for_uri(&uri, Some(&crate::paths::launch_context())) {
        log::warn!("Can't open {uri}: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json_store::JsonStore;
    use crate::json_store::tests::temp_file;

    #[test]
    fn the_phones_defaults_until_changed() {
        let store = JsonStore::new(temp_file("share.json"));
        assert_eq!(share_target::defaults(), load(&store));
    }

    #[test]
    fn targets_are_kept_and_the_phones_apps_left_out_of_the_menu() {
        let store = JsonStore::new(temp_file("share.json"));
        let app = ShareTarget::new("app", "Takoboto").with_url("jp.takoboto/.Main").with_action("android.intent.action.SEND");
        let jisho = share_target::PRESETS.iter().find(|it| it.name == "Jisho").unwrap().clone();
        save(&[app.clone(), jisho.clone()], &store);
        assert_eq!(vec![app, jisho.clone()], load(&store));
        assert_eq!(vec![jisho], usable(&store));
    }
}
