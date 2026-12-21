//! Shared multi-threaded Tokio runtime replacing Tauri's embedded async runtime.

use std::future::Future;
use std::sync::OnceLock;

pub fn rt() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("nexus-rt")
            .enable_all()
            .build()
            .expect("failed to initialize tokio runtime")
    })
}

pub fn spawn<F>(future: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    rt().spawn(future)
}

pub fn spawn_blocking<F, R>(f: F) -> tokio::task::JoinHandle<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    rt().spawn_blocking(f)
}

pub fn block_on<F: Future>(future: F) -> F::Output {
    rt().block_on(future)
}
