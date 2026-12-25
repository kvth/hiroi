//! The tokio runtime, started once beside GTK's main loop, for what waits on I/O (sockets, files,
//! later HTTP and AnkiConnect). GTK code is async on GTK's own main context
//! (`glib::spawn_future_local`) and awaits tokio work with [run]; tokio never touches a widget.

use std::future::Future;
use std::sync::OnceLock;

use tokio::runtime::{Builder, Runtime};

static RUNTIME: OnceLock<Runtime> = OnceLock::new();

/// The runtime, started on first use
pub fn runtime() -> &'static Runtime {
    RUNTIME.get_or_init(|| {
        Builder::new_multi_thread()
            // Its tasks only wait on I/O: CPU work goes to spawn_blocking's threads, made as needed
            .worker_threads(2)
            .thread_name("hiroi-io")
            .enable_io()
            .enable_time()
            .build()
            .expect("can't start tokio's runtime")
    })
}

/// Runs `future` on tokio and gives its output back to the (GTK) task awaiting it
pub async fn run<T: Send + 'static>(future: impl Future<Output = T> + Send + 'static) -> T {
    match runtime().spawn(future).await {
        Ok(output) => output,
        Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
        // The runtime is never shut down while the app runs
        Err(error) => panic!("a tokio task was cancelled: {error}"),
    }
}
