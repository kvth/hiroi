//! Kotlin answering the Rust: a `HiroiNative.Bridge` (HiroiNative.kt) is one method taking a
//! method's name and its arguments as text (JSON for most), answering as text (JSON for most) or
//! null, and two for bytes. The session's host, the settings, HTTP, Anki and the app itself are
//! each one; [Bridge] is what the Rust sees of them, so what's built on it is tested without a JVM.

use std::sync::Arc;

use jni::objects::{JByteArray, JObject, JString};
use jni::refs::Global;
use jni::{Env, JValue, JavaVM, jni_sig, jni_str};

/// What Kotlin answers (a `Bridge`; [Bridge::bytes] and [Bridge::send] only a `BytesBridge`).
/// Called from any thread; an error is the exception Kotlin threw (its message).
pub(crate) trait Bridge: Send + Sync {
    /// What `method` answers with `args`: its text, None for null
    fn call(&self, method: &str, args: &str) -> Result<Option<String>, String>;

    /// What `method` answers with `args` as bytes (screenshots, HTTP bodies, recordings), None for null
    fn bytes(&self, method: &str, args: &str) -> Result<Option<Vec<u8>>, String>;

    /// What `method` answers with `args` and `data` (sound to play, a picture's size to tell)
    fn send(&self, method: &str, args: &str, data: &[u8]) -> Result<Option<String>, String>;
}

/// [Bridge::call]'s answer, None for null or an error, which goes to `log` (the app's log)
pub(crate) fn ask(bridge: &dyn Bridge, method: &str, args: &str) -> Option<String> {
    match bridge.call(method, args) {
        Ok(answer) => answer,
        Err(e) => {
            crate::log(&format!("{method} failed: {e}"));
            None
        }
    }
}

/// [ask] with JSON: the answer parsed, None for null, an error or what isn't JSON
pub(crate) fn ask_json(bridge: &dyn Bridge, method: &str, args: &serde_json::Value) -> Option<serde_json::Value> {
    ask(bridge, method, &args.to_string()).and_then(|it| serde_json::from_str(&it).ok())
}

/// A Kotlin `HiroiNative.Bridge`, held as a global reference
pub(crate) struct KotlinBridge(Global<JObject<'static>>);

impl KotlinBridge {
    /// `bridge` held for as long as the Rust needs it; None for null
    pub(crate) fn new(env: &Env, bridge: &JObject) -> Result<Option<Arc<KotlinBridge>>, jni::errors::Error> {
        if bridge.is_null() {
            return Ok(None);
        }
        Ok(Some(Arc::new(KotlinBridge(env.new_global_ref(bridge)?))))
    }
}

/// Runs `f` with this thread's JNI environment, attaching it to the JVM if it isn't (a tokio
/// worker's stays attached until it ends); an exception Kotlin threw is caught and cleared
fn attached<T>(f: impl FnOnce(&mut Env) -> Result<T, jni::errors::Error>) -> Result<T, String> {
    let vm = JavaVM::singleton().map_err(|e| e.to_string())?;
    vm.attach_current_thread(f).map_err(|e| match e {
        // Its message, as Kotlin's callers showed it
        jni::errors::Error::CaughtJavaException { name, msg, .. } => {
            if msg == "<NULL>" {
                name
            } else {
                msg
            }
        }
        e => e.to_string(),
    })
}

fn string(env: &mut Env, value: JObject) -> Result<Option<String>, jni::errors::Error> {
    if value.is_null() {
        return Ok(None);
    }
    Ok(Some(env.cast_local::<JString>(value)?.try_to_string(env)?))
}

impl Bridge for KotlinBridge {
    fn call(&self, method: &str, args: &str) -> Result<Option<String>, String> {
        attached(|env| {
            let method = JString::from_str(env, method)?;
            let args = JString::from_str(env, args)?;
            let answer = env
                .call_method(
                    self.0.as_obj(),
                    jni_str!("call"),
                    jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"),
                    &[JValue::Object(&method), JValue::Object(&args)],
                )?
                .l()?;
            string(env, answer)
        })
    }

    fn bytes(&self, method: &str, args: &str) -> Result<Option<Vec<u8>>, String> {
        attached(|env| {
            let method = JString::from_str(env, method)?;
            let args = JString::from_str(env, args)?;
            let answer = env
                .call_method(
                    self.0.as_obj(),
                    jni_str!("bytes"),
                    jni_sig!("(Ljava/lang/String;Ljava/lang/String;)[B"),
                    &[JValue::Object(&method), JValue::Object(&args)],
                )?
                .l()?;
            if answer.is_null() {
                return Ok(None);
            }
            let array = env.cast_local::<JByteArray>(answer)?;
            Ok(Some(env.convert_byte_array(&array)?))
        })
    }

    fn send(&self, method: &str, args: &str, data: &[u8]) -> Result<Option<String>, String> {
        attached(|env| {
            let method = JString::from_str(env, method)?;
            let args = JString::from_str(env, args)?;
            let data = env.byte_array_from_slice(data)?;
            let answer = env
                .call_method(
                    self.0.as_obj(),
                    jni_str!("send"),
                    jni_sig!("(Ljava/lang/String;Ljava/lang/String;[B)Ljava/lang/String;"),
                    &[JValue::Object(&method), JValue::Object(&args), JValue::Object(&data)],
                )?
                .l()?;
            string(env, answer)
        })
    }
}

/// A Kotlin side for tests: answers by `answer`, and notes each call (`method`, `args`)
#[cfg(test)]
pub(crate) struct FakeBridge {
    pub answer: Box<dyn Fn(&str, &str) -> Option<String> + Send + Sync>,
    pub calls: std::sync::Mutex<Vec<(String, String)>>,
}

#[cfg(test)]
impl FakeBridge {
    pub fn new(answer: impl Fn(&str, &str) -> Option<String> + Send + Sync + 'static) -> Arc<FakeBridge> {
        Arc::new(FakeBridge {
            answer: Box::new(answer),
            calls: Default::default(),
        })
    }

    pub fn calls(&self) -> Vec<(String, String)> {
        self.calls.lock().unwrap().clone()
    }
}

#[cfg(test)]
impl Bridge for FakeBridge {
    fn call(&self, method: &str, args: &str) -> Result<Option<String>, String> {
        self.calls.lock().unwrap().push((method.to_string(), args.to_string()));
        Ok((self.answer)(method, args))
    }

    fn bytes(&self, method: &str, args: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.call(method, args)?.map(String::into_bytes))
    }

    fn send(&self, method: &str, args: &str, data: &[u8]) -> Result<Option<String>, String> {
        self.call(method, &format!("{args}|{}", data.len()))
    }
}
