//! Translation as the app's services do it, where the Rust core has the logic: the online services
//! (DeepL, LibreTranslate, a custom URL) over the Kotlin HTTP, Firefox's models' list and the
//! pairs a translation takes, LFM2's steps, prompt and cleaning, and the Translate page's direction.
//! The on-device engines (slimt, llama.cpp) stay the app's own JNI. Kotlin's side is
//! translation/RustTranslation.kt.

use hiroi_core::translation::online_translation::{Http, OnlineTranslation, Options};
use hiroi_core::translation::translate_page::translate_direction;
use hiroi_core::translation::translation_service::{TargetLanguage, TranslationService};
use hiroi_core::translation::{firefox_models, lfm2_model};
use jni::objects::{JClass, JString};
use jni::{Env, EnvUnowned};
use serde_json::{Value, json};

use crate::adapters::HttpSettings;
use crate::{Error, Thrown};

fn failed(e: impl ToString) -> Error {
    Error::Failed(e.to_string())
}

fn text<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// What `kind` says with `args`, at once; its JSON:
/// - "pairs" `{source, target}`: the Firefox models a translation takes, `[[from, to]…]` (through English)
/// - "lfm2Steps" `{source, target}`: `[{lfm2, from, to}…]`, null if LFM2 can't take part
/// - "lfm2" `{target}`: `{asset, maxTokens, prompt}`; "lfm2Clean" `{text}`: LFM2's answer cleaned
/// - "lfm2Threads" `{capacity: […], maxKhz: […], cores}`: the threads to run LFM2 with
/// - "direction" `{text, other}`: the language the Translate page's text is in
pub(crate) fn run(kind: &str, args: &Value) -> Result<Value, Error> {
    let source = || args.get("source").and_then(Value::as_str).unwrap_or(TargetLanguage::JAPANESE);
    Ok(match kind {
        "pairs" => json!(firefox_models::pairs(source(), text(args, "target"))),
        "lfm2Steps" => lfm2_model::steps(source(), text(args, "target")).map_or(Value::Null, |steps| {
            steps
                .iter()
                .map(|s| json!({ "lfm2": s.lfm2, "from": s.from, "to": s.to }))
                .collect()
        }),
        "lfm2" => json!({
            "asset": lfm2_model::ASSET,
            "maxTokens": lfm2_model::MAX_TOKENS,
            "prompt": lfm2_model::system_prompt(text(args, "target")),
        }),
        "lfm2Clean" => json!(lfm2_model::clean(text(args, "text"))),
        "lfm2Threads" => {
            let numbers = |key: &str| -> Vec<u64> {
                args.get(key)
                    .and_then(Value::as_array)
                    .map(|all| all.iter().filter_map(Value::as_u64).collect())
                    .unwrap_or_default()
            };
            let cores = args.get("cores").and_then(Value::as_u64).unwrap_or(4) as usize;
            json!(lfm2_model::threads(&numbers("capacity"), &numbers("maxKhz"), cores))
        }
        "direction" => json!(translate_direction::source_of(text(args, "text"), text(args, "other"))),
        _ => return Err(failed(format!("no such call: {kind}"))),
    })
}

fn service(v: &Value) -> TranslationService {
    TranslationService {
        type_: text(v, "type").to_string(),
        url: text(v, "url").to_string(),
        key: text(v, "key").to_string(),
    }
}

/// What `kind` asks over `http` (the network), with `args`; its JSON, or the reason it failed:
/// - "translate" `{service: {type, url, key}, text, target, source}`: the translation
/// - "translateAll" `{service, texts, target, source, context, formality}`: each one's (DeepL's in one request)
/// - "deeplUsage" `{key}`: `{used, limit}` characters this month
/// - "firefoxModels" `{pairs: [[from, to]…]}`: each pair's model from Mozilla's list,
///   `[{from, to, version, files: [{type, name, url, sha256}]}…]`, an error for a pair it hasn't
pub(crate) async fn ask(http: impl Http, kind: &str, args: &Value) -> Result<Value, String> {
    let online = OnlineTranslation::new(&http);
    let source = args.get("source").and_then(Value::as_str).unwrap_or(TargetLanguage::JAPANESE);
    let options = Options {
        source,
        context: args.get("context").and_then(Value::as_str),
        formality: args
            .get("formality")
            .and_then(Value::as_str)
            .unwrap_or(Options::default().formality),
    };
    let target = text(args, "target");
    match kind {
        "translate" => online
            .translate(&service(&args["service"]), text(args, "text"), target, &options)
            .await
            .map(Value::String)
            .map_err(|e| e.to_string()),
        "translateAll" => {
            let texts: Vec<String> = args["texts"]
                .as_array()
                .map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            online
                .translate_all(&service(&args["service"]), &texts, target, &options)
                .await
                .map(|all| json!(all))
                .map_err(|e| e.to_string())
        }
        "deeplUsage" => online
            .deepl_usage(text(args, "key"))
            .await
            .map(|u| json!({ "used": u.used, "limit": u.limit }))
            .map_err(|e| e.to_string()),
        "firefoxModels" => {
            let response = http
                .request(firefox_models::RECORDS_URL, &[], None)
                .await
                .map_err(|e| e.to_string())?;
            if response.code != 200 {
                return Err(format!("Mozilla's list of models: HTTP {}", response.code));
            }
            let models = firefox_models::models(&response.text()).map_err(|e| format!("Mozilla's list of models: {e}"))?;
            let pairs = args["pairs"].as_array().cloned().unwrap_or_default();
            let mut out = Vec::new();
            for pair in pairs {
                let (from, to) = (text_at(&pair, 0), text_at(&pair, 1));
                let model = models
                    .get(&(from.clone(), to.clone()))
                    .ok_or_else(|| format!("Firefox can't translate {from} into {to}"))?;
                let files: Vec<Value> = model
                    .files
                    .iter()
                    .map(|f| json!({ "type": f.type_, "name": f.name, "url": f.url(), "sha256": f.sha256 }))
                    .collect();
                out.push(json!({ "from": model.from, "to": model.to, "version": model.version, "files": files }));
            }
            Ok(Value::Array(out))
        }
        _ => Err(format!("no such request: {kind}")),
    }
}

fn text_at(v: &Value, i: usize) -> String {
    v.get(i).and_then(Value::as_str).unwrap_or_default().to_string()
}

// ---- JNI --------------------------------------------------------------------------------------------

/// `HiroiNative.translationRun(kind, args)`: [run]; its JSON
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_translationRun<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    args: JString<'local>,
) -> JString<'local> {
    env.with_env(|env: &mut Env<'local>| -> Result<JString<'local>, Error> {
        let kind = kind.try_to_string(env)?;
        let args: Value = serde_json::from_str(&args.try_to_string(env)?).map_err(failed)?;
        Ok(JString::from_str(env, run(&kind, &args)?.to_string())?)
    })
    .resolve::<Thrown>()
}

/// `HiroiNative.translationAsk(kind, args)`: [ask] over the app's HTTP; its JSON, or a
/// RuntimeException with the reason it failed. Blocks: call it off the main thread.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kvth_hiroi_HiroiNative_translationAsk<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    args: JString<'local>,
) -> JString<'local> {
    env.with_env(|env: &mut Env<'local>| -> Result<JString<'local>, Error> {
        let kind = kind.try_to_string(env)?;
        let args: Value = serde_json::from_str(&args.try_to_string(env)?).map_err(failed)?;
        let http = crate::app::app()?.http.with(HttpSettings::TRANSLATION);
        let answer = crate::runtime().block_on(ask(http, &kind, &args)).map_err(Error::Failed)?;
        Ok(JString::from_str(env, answer.to_string())?)
    })
    .resolve::<Thrown>()
}

#[cfg(test)]
#[path = "translation_tests.rs"]
mod tests;
