//! Tauri 2.13.1 calls the interceptor synchronously inside Channel::send.
//! Observe only that send on this thread. A missing callback stays unmeasured.
use serde::Serialize;
use std::cell::Cell;
use tauri::ipc::InvokeResponseBody;

#[derive(Clone, Copy, Serialize)]
pub(super) struct Payload {
    pub index: usize,
    pub bytes: usize,
    pub direct: bool,
}

thread_local! {
    static TARGET: Cell<Option<u32>> = const { Cell::new(None) };
    static PAYLOAD: Cell<Option<Payload>> = const { Cell::new(None) };
}

pub(crate) fn observe_body(channel: u32, index: usize, body: &InvokeResponseBody) -> bool {
    if TARGET.get() == Some(channel)
        && let InvokeResponseBody::Json(json) = body
    {
        PAYLOAD.set(Some(Payload {
            index,
            bytes: json.len(),
            // Pinned tauri/src/ipc/channel.rs uses a strict per-message threshold.
            direct: json.len() < 8192,
        }));
    }
    false // Never consume or replace delivery.
}

pub(super) fn measure<T>(channel: u32, send: impl FnOnce() -> T) -> (T, Option<Payload>) {
    TARGET.set(Some(channel));
    PAYLOAD.set(None);
    let result = send();
    TARGET.set(None);
    (result, PAYLOAD.take())
}
