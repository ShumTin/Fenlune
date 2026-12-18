use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use windows_sys::Win32::Networking::WinHttp::{
    HTTP_STATUS_OK, ICU_REJECT_USERPWD, URL_COMPONENTS, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_DISABLE_AUTHENTICATION, WINHTTP_DISABLE_COOKIES, WINHTTP_FLAG_SECURE,
    WINHTTP_INTERNET_SCHEME_HTTP, WINHTTP_INTERNET_SCHEME_HTTPS, WINHTTP_OPTION_DISABLE_FEATURE,
    WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS, WINHTTP_OPTION_REJECT_USERPWD_IN_URL,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};
use windows_sys::core::w;

const LIMIT: usize = 32 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);
const PATH_ENCODE: &AsciiSet = &CONTROLS.add(b' ');

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> Option<Self> {
        (!raw.is_null()).then(|| Self(raw))
    }

    fn option(&self, name: u32, value: u32) -> Option<()> {
        // 同步调用只在函数返回前读取这个 DWORD。
        let ok = unsafe {
            WinHttpSetOption(
                self.0,
                name,
                (&value as *const u32).cast(),
                size_of::<u32>() as u32,
            )
        };
        (ok != 0).then_some(())
    }

    fn status(&self) -> Option<u32> {
        let mut status = 0u32;
        let mut length = size_of::<u32>() as u32;
        let ok = unsafe {
            WinHttpQueryHeaders(
                self.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut length,
                null_mut(),
            )
        };
        (ok != 0).then_some(status)
    }

    fn read(&self, started: Instant, cancelled: &AtomicBool) -> Option<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 16384];
        while started.elapsed() < TIMEOUT && !cancelled.load(Ordering::Acquire) {
            let mut count = 0;
            // 即使响应没有内容长度，分块读取也不能超过单图上限。
            let ok = unsafe {
                WinHttpReadData(
                    self.0,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                    &mut count,
                )
            };
            if ok == 0 || bytes.len() + count as usize > LIMIT {
                return None;
            }
            if count == 0 {
                return Some(bytes);
            }
            bytes.extend_from_slice(&buffer[..count as usize]);
        }
        None
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // 句柄在创建它的后台线程上按请求、连接、会话的顺序释放。
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

struct Address {
    host: Vec<u16>,
    path: Vec<u16>,
    port: u16,
    flags: u32,
}

impl Address {
    fn parse(url: &str) -> Option<Self> {
        let wide: Vec<_> = url.encode_utf16().chain([0]).collect();
        let mut parts = URL_COMPONENTS {
            dwStructSize: size_of::<URL_COMPONENTS>() as u32,
            dwHostNameLength: u32::MAX,
            ..Default::default()
        };
        // 由系统解析端口与主机名，拒绝内嵌账号密码。主机名借用仍存活的 wide。
        let ok = unsafe { WinHttpCrackUrl(wide.as_ptr(), 0, ICU_REJECT_USERPWD, &mut parts) };
        if ok == 0 || parts.dwHostNameLength == 0 || parts.lpszHostName.is_null() {
            return None;
        }
        let flags = match parts.nScheme {
            WINHTTP_INTERNET_SCHEME_HTTPS => WINHTTP_FLAG_SECURE,
            WINHTTP_INTERNET_SCHEME_HTTP => 0,
            _ => return None,
        };
        let host = unsafe {
            std::slice::from_raw_parts(parts.lpszHostName, parts.dwHostNameLength as usize)
        };
        let host = host.iter().copied().chain([0]).collect();
        let (_, rest) = url.split_once("://")?;
        let tail = &rest[rest.find(['/', '?']).unwrap_or(rest.len())..];
        let mut path = String::new();
        if !tail.starts_with('/') {
            path.push('/');
        }
        path.extend(utf8_percent_encode(tail, PATH_ENCODE));
        Some(Self {
            host,
            path: path.encode_utf16().chain([0]).collect(),
            port: parts.nPort,
            flags,
        })
    }
}

pub(super) fn fetch(url: &str, cancelled: &AtomicBool) -> Option<Vec<u8>> {
    let address = Address::parse(url)?;
    let started = Instant::now();
    // 仅在工作线程使用同步会话。沿用系统证书验证，不提供来源页、登录信息或 Cookie。
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("Fenlune"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 4000, 5000, 5000, 8000) == 0 {
            return None;
        }
        session.option(WINHTTP_OPTION_REJECT_USERPWD_IN_URL, 1)?;
        session.option(WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS, 4)?;
        let connection = Handle::new(WinHttpConnect(
            session.0,
            address.host.as_ptr(),
            address.port,
            0,
        ))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            address.path.as_ptr(),
            null(),
            null(),
            null(),
            address.flags,
        ))?;
        request.option(
            WINHTTP_OPTION_DISABLE_FEATURE,
            WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION,
        )?;
        if cancelled.load(Ordering::Acquire)
            || WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
            || request.status()? != HTTP_STATUS_OK
        {
            return None;
        }
        request.read(started, cancelled)
    }
}
