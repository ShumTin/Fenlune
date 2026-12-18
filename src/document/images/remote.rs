use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use fenlune::integration::http::Request;
use windows_sys::Win32::Networking::WinHttp::HTTP_STATUS_OK;

const LIMIT: usize = 32 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);

pub(super) fn fetch(url: &str, cancelled: &AtomicBool) -> Option<Vec<u8>> {
    let deadline = Instant::now() + TIMEOUT;
    let request = Request::get(url)?;
    if request.send(cancelled)? != HTTP_STATUS_OK {
        return None;
    }
    request.read(LIMIT, deadline, cancelled, |_| {}).ok()
}
