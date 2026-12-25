//! Every screen is a page in a WebKitGTK web view: its files come from the `hiroi://` scheme
//! (`hiroi://app/…` the built-in [assets], `hiroi://picture/N` a picture an overlay shows) under a
//! strict Content-Security-Policy; the page posts JSON messages to Rust
//! (`window.webkit.messageHandlers.hiroi.postMessage(json)`, `hiroi.post` in hiroi.js), and Rust
//! calls `hiroi.receive(message)` in it ([Page::send]).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gtk::{gio, glib};
use serde::Serialize;
use serde::de::DeserializeOwned;
use webkit6::prelude::*;
use webkit6::{
    LoadEvent, NavigationPolicyDecision, PolicyDecisionType, URISchemeRequest, URISchemeResponse, UserContentManager, WebContext, WebView,
};

use crate::assets;

pub const SCHEME: &str = "hiroi";

/// The script message handler's name: `window.webkit.messageHandlers.hiroi`
const HANDLER: &str = "hiroi";

/// The handler of questions, whose `postMessage` gives a promise of the answer:
/// `window.webkit.messageHandlers.hiroiAsk` (`hiroi.ask` in hiroi.js)
const ASK_HANDLER: &str = "hiroiAsk";

/// Only the app's own files: no inline scripts or styles, no eval, nothing from the network
/// (lookups, audio and translations go through Rust)
const CSP: &str = "default-src 'none'; script-src hiroi:; style-src hiroi:; img-src hiroi: data:; \
    font-src hiroi:; media-src hiroi:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// The results page's (core's ResultsHtml, the phone's page): its script and styles are inline
/// in it, and its HTML has inline event handlers (`onclick="toggleMore(this)"`) and style
/// attributes (rule colours, structured content), so it needs 'unsafe-inline' for scripts and
/// styles. Nothing else is allowed beyond [CSP]: still no eval, no files of the app's (no
/// `hiroi:` scripts), nothing from the network (no connect-src, images only as `data:`, which
/// the dictionaries' are), no forms, no frames; links out open in the browser ([decide_policy]).
pub const RESULTS_CSP: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; \
    img-src data:; font-src data:; media-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Which policy a page served gets
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    App,
    Results,
}

impl Policy {
    fn csp(self) -> &'static str {
        match self {
            Policy::App => CSP,
            Policy::Results => RESULTS_CSP,
        }
    }
}

/// Registers the `hiroi://` scheme on the default web context, before any page loads
pub fn register_scheme() {
    let context = WebContext::default().expect("WebKit has no default context");
    context.register_uri_scheme(SCHEME, serve);
    if let Some(security) = context.security_manager() {
        // A secure context, as https is: the pages may use what browsers keep for those
        security.register_uri_scheme_as_secure(SCHEME);
    }
}

fn serve(request: &URISchemeRequest) {
    let uri = request.uri().map(|it| it.to_string()).unwrap_or_default();
    match resource(&uri) {
        Some((bytes, media_type, policy)) => {
            let length = bytes.len() as i64;
            let response = URISchemeResponse::new(&gio::MemoryInputStream::from_bytes(&bytes), length);
            // With headers given, WebKit takes the type from them, not from set_content_type
            response.set_content_type(media_type);
            let headers = webkit6::soup::MessageHeaders::new(webkit6::soup::MessageHeadersType::Response);
            headers.append("Content-Type", media_type);
            headers.append("Content-Security-Policy", policy.csp());
            headers.append("X-Content-Type-Options", "nosniff");
            response.set_http_headers(headers);
            request.finish_with_response(&response);
        }
        None => {
            log::warn!("Nothing at {uri}");
            let mut error = glib::Error::new(gio::IOErrorEnum::NotFound, &format!("Nothing at {uri}"));
            request.finish_error(&mut error);
        }
    }
}

/// What's at `uri` (`hiroi://app/overlay.html`), its media type and its policy
fn resource(uri: &str) -> Option<(glib::Bytes, &'static str, Policy)> {
    let rest = uri.strip_prefix("hiroi://")?;
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    match host {
        "app" => assets::get(path).map(|(bytes, kind)| (glib::Bytes::from_static(bytes), kind, Policy::App)),
        "picture" | "page" => SERVED.with_borrow(|it| it.get(path).cloned()),
        _ => None,
    }
}

thread_local! {
    /// The pictures and pages served while they're kept, by their number; only the main thread
    /// serves the scheme
    static SERVED: RefCell<HashMap<String, (glib::Bytes, &'static str, Policy)>> = RefCell::default();
    static NEXT: Cell<u64> = const { Cell::new(1) };
}

/// A picture served at its [url](Picture::url) while this is kept
pub struct Picture {
    id: String,
    host: &'static str,
}

impl Picture {
    pub fn new(bytes: glib::Bytes, media_type: &'static str) -> Picture {
        Picture::serve("picture", bytes, media_type, Policy::App)
    }

    /// A page of HTML made in Rust (the results' shell), served under `policy`
    pub fn page(html: String, policy: Policy) -> Picture {
        Picture::serve(
            "page",
            glib::Bytes::from_owned(html.into_bytes()),
            "text/html; charset=utf-8",
            policy,
        )
    }

    fn serve(host: &'static str, bytes: glib::Bytes, media_type: &'static str, policy: Policy) -> Picture {
        let id = NEXT.replace(NEXT.get() + 1).to_string();
        SERVED.with_borrow_mut(|it| it.insert(id.clone(), (bytes, media_type, policy)));
        Picture { id, host }
    }

    pub fn url(&self) -> String {
        format!("{SCHEME}://{}/{}", self.host, self.id)
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        SERVED.with_borrow_mut(|it| it.remove(&self.id));
    }
}

/// A web view showing one of the app's pages, and the bridge between it and Rust
#[derive(Clone)]
pub struct Page {
    pub view: WebView,
    manager: UserContentManager,
    /// Scripts run before the page had loaded, which wait for it (its scripts define `hiroi`)
    pending: Rc<RefCell<Option<Vec<String>>>>,
    /// Whether they wait for [Page::release] too, not only for the page to load
    held: Rc<Cell<bool>>,
    loaded: Rc<Cell<bool>>,
}

impl Page {
    pub fn new() -> Page {
        Page::with_script(None)
    }

    /// With `script` run before each page's own (a user script, which the page's policy doesn't
    /// block)
    pub fn with_script(script: Option<&str>) -> Page {
        let manager = UserContentManager::new();
        manager.register_script_message_handler(HANDLER, None);
        manager.register_script_message_handler_with_reply(ASK_HANDLER, None);
        if let Some(script) = script {
            manager.add_script(&webkit6::UserScript::new(
                script,
                webkit6::UserContentInjectedFrames::TopFrame,
                webkit6::UserScriptInjectionTime::Start,
                &[],
                &[],
            ));
        }
        let view = WebView::builder().user_content_manager(&manager).build();
        if let Some(settings) = WebViewExt::settings(&view) {
            settings.set_enable_developer_extras(cfg!(debug_assertions));
            settings.set_enable_back_forward_navigation_gestures(false);
            settings.set_enable_write_console_messages_to_stdout(cfg!(debug_assertions));
        }
        view.connect_decide_policy(decide_policy);
        let pending: Rc<RefCell<Option<Vec<String>>>> = Rc::new(RefCell::new(Some(Vec::new())));
        let held = Rc::new(Cell::new(false));
        let loaded = Rc::new(Cell::new(false));
        let (waiting, holding, done) = (pending.clone(), held.clone(), loaded.clone());
        view.connect_load_changed(move |view, event| {
            if event != LoadEvent::Finished {
                return;
            }
            done.set(true);
            if holding.get() {
                return;
            }
            if let Some(scripts) = waiting.take() {
                scripts.iter().for_each(|script| evaluate(view, script));
            }
        });
        view.connect_web_process_terminated(|view, reason| {
            log::error!("The web process of {} ended: {reason:?}", view.uri().unwrap_or_default());
        });
        Page {
            view,
            manager,
            pending,
            held,
            loaded,
        }
    }

    /// Scripts wait for [Page::release] (the page saying it's ready), not only for it to load
    pub fn hold_until_released(&self) {
        self.held.set(true);
    }

    /// Runs the scripts waiting, and those after them at once
    pub fn release(&self) {
        self.held.set(false);
        if let Some(scripts) = self.pending.take() {
            scripts.iter().for_each(|script| evaluate(&self.view, script));
        }
    }

    /// [Page::eval] once the page has loaded
    pub async fn eval_waiting(&self, script: &str) -> Result<String, glib::Error> {
        while !self.loaded.get() {
            glib::timeout_future(std::time::Duration::from_millis(10)).await;
        }
        self.eval(script).await
    }

    /// Loads the app's page `path` (`overlay.html`), light or dark as the theme is
    pub fn load(&self, path: &str) {
        self.view
            .load_uri(&format!("{SCHEME}://app/{path}?theme={}", crate::theme::page_theme()));
    }

    /// Calls `on_message` with each message the page posts, read as an `M`
    pub fn on_message<M: DeserializeOwned>(&self, on_message: impl Fn(M) + 'static) {
        self.on_text(move |json| match serde_json::from_str::<M>(&json) {
            Ok(message) => on_message(message),
            Err(error) => log::warn!("A message the page posted isn't one: {error}: {json}"),
        });
    }

    /// Calls `on_text` with each message the page posts, as it is
    pub fn on_text(&self, on_text: impl Fn(String) + 'static) {
        self.manager.connect_script_message_received(Some(HANDLER), move |_, value| {
            on_text(value.to_str().to_string());
        });
    }

    /// Calls `on_ask` with each question the page asks (`hiroi.ask(question)`), read as an `A`,
    /// and the [Reply] its promise waits for
    pub fn on_ask<A: DeserializeOwned>(&self, on_ask: impl Fn(A, Reply) + 'static) {
        self.manager
            .connect_script_message_with_reply_received(Some(ASK_HANDLER), move |_, value, reply| {
                let reply = Reply {
                    reply: reply.clone(),
                    context: value.context(),
                };
                let json = value.to_str().to_string();
                match serde_json::from_str::<A>(&json) {
                    Ok(question) => on_ask(question, reply),
                    Err(error) => {
                        log::warn!("A question the page asked isn't one: {error}: {json}");
                        reply.send(Err(format!("Not a question: {error}")));
                    }
                }
                true
            });
    }

    /// Hands `message` to the page's `hiroi.receive`
    pub fn send(&self, message: &impl Serialize) {
        let json = serde_json::to_string(message).expect("a message is always JSON");
        self.run(&format!("hiroi.receive({json})"));
    }

    /// Runs `script` in the page once it has loaded, logging what goes wrong
    pub fn run(&self, script: &str) {
        match self.pending.borrow_mut().as_mut() {
            Some(pending) => pending.push(script.to_owned()),
            None => evaluate(&self.view, script),
        }
    }

    /// Runs `script` in the page and gives its value as text
    pub async fn eval(&self, script: &str) -> Result<String, glib::Error> {
        let value = self.view.evaluate_javascript_future(script, None, None).await?;
        Ok(value.to_str().to_string())
    }
}

/// The answer a page's question waits for: `{ok: value}` resolves `hiroi.ask`'s promise with the
/// value, `{error: text}` rejects it with an Error of that text. Dropped unanswered, the promise
/// is rejected by WebKit.
pub struct Reply {
    reply: webkit6::ScriptMessageReply,
    context: Option<webkit6::javascriptcore::Context>,
}

impl Reply {
    pub fn send(self, answer: Result<serde_json::Value, String>) {
        let json = match answer {
            Ok(value) => serde_json::json!({ "ok": value }),
            Err(error) => serde_json::json!({ "error": error }),
        };
        let Some(context) = &self.context else { return };
        let value = webkit6::javascriptcore::Value::new_string(context, Some(&json.to_string()));
        self.reply.return_value(&value);
    }

    pub fn ok(self, value: impl Serialize) {
        self.send(serde_json::to_value(value).map_err(|it| it.to_string()));
    }

    pub fn error(self, text: impl Into<String>) {
        self.send(Err(text.into()));
    }
}

fn evaluate(view: &WebView, script: &str) {
    view.evaluate_javascript(script, None, None, None::<&gio::Cancellable>, |result| {
        if let Err(error) = result {
            log::warn!("A script in a page failed: {error}");
        }
    });
}

/// Pages stay the app's: links out (a dictionary's, Jisho's) open in the browser, anything else
/// that isn't `hiroi://` is refused
fn decide_policy(_: &WebView, decision: &webkit6::PolicyDecision, kind: PolicyDecisionType) -> bool {
    if !matches!(kind, PolicyDecisionType::NavigationAction | PolicyDecisionType::NewWindowAction) {
        return false;
    }
    let Some(navigation) = decision.downcast_ref::<NavigationPolicyDecision>() else {
        return false;
    };
    let uri = navigation
        .navigation_action()
        .and_then(|mut it| it.request())
        .and_then(|it| it.uri())
        .map(|it| it.to_string())
        .unwrap_or_default();
    if uri.starts_with("hiroi:") && kind == PolicyDecisionType::NavigationAction {
        return false;
    }
    decision.ignore();
    if uri.starts_with("https:") || uri.starts_with("http:") {
        if let Err(error) = gio::AppInfo::launch_default_for_uri(&uri, Some(&crate::paths::launch_context())) {
            log::warn!("Can't open {uri}: {error}");
        }
    } else {
        log::warn!("A page went to {uri}, which isn't Hiroi's");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_files_are_served() {
        let (bytes, kind, policy) = resource("hiroi://app/overlay.js?v=1").unwrap();
        assert_eq!(policy, Policy::App);
        assert!(!bytes.is_empty());
        assert_eq!(kind, "text/javascript; charset=utf-8");
        assert!(resource("hiroi://app/../Cargo.toml").is_none());
        assert!(resource("file:///etc/passwd").is_none());
    }

    #[test]
    fn pictures_are_served_while_kept() {
        let picture = Picture::new(glib::Bytes::from_static(b"\x89PNG"), "image/png");
        let url = picture.url();
        assert_eq!(resource(&url).unwrap().1, "image/png");
        drop(picture);
        assert!(resource(&url).is_none());
        let page = Picture::page("<p>".into(), Policy::Results);
        assert!(page.url().starts_with("hiroi://page/"));
        assert_eq!(resource(&page.url()).unwrap().2, Policy::Results);
    }
}
