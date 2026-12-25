//! Yomitan's Anki note building (the app's assets/yomitan/anki.js, built in), run as the app runs
//! it: in a web view of its own that's never shown (the Kotlin app's AnkiTemplates.kt), on GTK's
//! thread. [Templates] is core's [TemplateCall]: a call is handed to GTK's thread and its answer
//! awaited, so any thread may call it. The page is `anki.html`, under the app's policy (anki.js
//! has no eval and fetches nothing).
//!
//! Also the field script of the marks' sync ([run_field_script]), in a second hidden web view
//! (`sandbox.html`: the app's policy, nothing from the network; the user's script is run by
//! WebKit's API, which the policy doesn't stop, but whatever it tries to load is).

use std::cell::RefCell;
use std::collections::HashMap;
use std::io;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

use gtk::glib;
use hiroi_core::anki::yomitan_renderer::TemplateCall;
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};

use crate::web::Page;

/// How long a call may take
const TIMEOUT: Duration = Duration::from_secs(30);

enum Request {
    /// A method of hiroi-anki.js with its arguments; the answer's JSON (`{result}` or `{error}`)
    Template {
        method: String,
        args: Value,
        answer: oneshot::Sender<String>,
    },
    /// A script for the sandbox; its value as text
    Script {
        script: String,
        answer: oneshot::Sender<Result<String, String>>,
    },
}

static REQUESTS: OnceLock<mpsc::UnboundedSender<Request>> = OnceLock::new();

/// Takes the calls on GTK's thread (the one calling this, once, as the app starts); the web views
/// are made when first needed
pub fn install() {
    let (sender, mut requests) = mpsc::unbounded_channel::<Request>();
    if REQUESTS.set(sender).is_err() {
        return;
    }
    glib::spawn_future_local(async move {
        let mut templates: Option<Rc<TemplatesPage>> = None;
        let mut sandbox: Option<Page> = None;
        while let Some(request) = requests.recv().await {
            match request {
                Request::Template { method, args, answer } => {
                    let page = templates.get_or_insert_with(TemplatesPage::new).clone();
                    page.call(&method, &args, answer);
                }
                Request::Script { script, answer } => {
                    let page = sandbox
                        .get_or_insert_with(|| {
                            let page = Page::new();
                            page.load("sandbox.html");
                            page
                        })
                        .clone();
                    glib::spawn_future_local(async move {
                        let _ = answer.send(page.eval_waiting(&script).await.map_err(|it| it.to_string()));
                    });
                }
            }
        }
    });
}

/// What anki.html's bridge posts
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Message {
    Ready,
    Done { id: u64, json: String },
}

struct TemplatesPage {
    page: Page,
    next: std::cell::Cell<u64>,
    calls: RefCell<HashMap<u64, oneshot::Sender<String>>>,
}

impl TemplatesPage {
    fn new() -> Rc<TemplatesPage> {
        let page = Page::new();
        let templates = Rc::new(TemplatesPage {
            page,
            next: std::cell::Cell::new(1),
            calls: RefCell::default(),
        });
        let weak = Rc::downgrade(&templates);
        templates.page.on_message(move |message| {
            let Some(templates) = weak.upgrade() else { return };
            match message {
                Message::Ready => templates.page.release(),
                Message::Done { id, json } => {
                    if let Some(answer) = templates.calls.borrow_mut().remove(&id) {
                        let _ = answer.send(json);
                    }
                }
            }
        });
        // Scripts wait until hiroi-anki.js says it's ready, not only until the page has loaded
        templates.page.hold_until_released();
        templates.page.load("anki.html");
        templates
    }

    fn call(&self, method: &str, args: &Value, answer: oneshot::Sender<String>) {
        let id = self.next.replace(self.next.get() + 1);
        self.calls.borrow_mut().retain(|_, it| !it.is_closed());
        self.calls.borrow_mut().insert(id, answer);
        let method = serde_json::to_string(method).unwrap_or_default();
        self.page.run(&format!("hiroiAnki.call({id}, {method}, {args})"));
    }
}

/// hiroi-anki.js's methods, called through the hidden web view: core's [TemplateCall]
#[derive(Debug, Clone, Copy, Default)]
pub struct Templates;

impl TemplateCall for Templates {
    async fn call(&self, method: &str, args: Value) -> io::Result<Value> {
        let requests = REQUESTS.get().ok_or_else(|| io::Error::other("Yomitan's templates aren't there"))?;
        let (answer, answered) = oneshot::channel();
        requests
            .send(Request::Template {
                method: method.to_owned(),
                args,
                answer,
            })
            .map_err(|_| io::Error::other("Yomitan's templates are gone"))?;
        let json = tokio::time::timeout(TIMEOUT, answered)
            .await
            .map_err(|_| io::Error::other("Yomitan's templates didn't answer"))?
            .map_err(|_| io::Error::other("Yomitan's templates didn't load"))?;
        let mut reply: Value = serde_json::from_str(&json).map_err(io::Error::other)?;
        if let Some(error) = reply.get("error") {
            return Err(io::Error::other(
                error.as_str().map(str::to_owned).unwrap_or_else(|| error.to_string()),
            ));
        }
        Ok(reply.get_mut("result").map(Value::take).unwrap_or(Value::Null))
    }
}

/// Runs `script` (an expression) in the sandbox and gives its value as text
pub async fn run_field_script(script: String) -> io::Result<String> {
    let requests = REQUESTS.get().ok_or_else(|| io::Error::other("no web view for the field script"))?;
    let (answer, answered) = oneshot::channel();
    requests
        .send(Request::Script { script, answer })
        .map_err(|_| io::Error::other("the field script's web view is gone"))?;
    tokio::time::timeout(Duration::from_secs(60), answered)
        .await
        .map_err(|_| io::Error::other("The field script didn't finish within 60 s."))?
        .map_err(|_| io::Error::other("the field script's web view is gone"))?
        .map_err(|it| io::Error::other(format!("The field script failed: {it}")))
}
