#[cfg(test)]
use std::cell::Cell;
use std::ffi::c_void;
use std::io;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use windows_sys::Win32::Networking::WinHttp::{
    ICU_REJECT_USERPWD, URL_COMPONENTS, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_DISABLE_AUTHENTICATION, WINHTTP_DISABLE_COOKIES, WINHTTP_FLAG_SECURE,
    WINHTTP_INTERNET_SCHEME_HTTP, WINHTTP_INTERNET_SCHEME_HTTPS, WINHTTP_OPTION_DISABLE_FEATURE,
    WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_OPTION_REJECT_USERPWD_IN_URL,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_STATUS_CODE,
    WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetOption, WinHttpSetTimeouts,
};
use windows_sys::core::w;

const PATH_ENCODE: &AsciiSet = &CONTROLS.add(b' ');

#[cfg(test)]
thread_local! {
    // 同步请求按测试线程计数，其他并行用例不会影响结果。
    pub(super) static REQUEST_ATTEMPTS: Cell<usize> = const { Cell::new(0) };
}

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

pub struct Request {
    // 请求先于连接和会话释放，网络工作全部留在发起请求的后台线程。
    request: Handle,
    _connection: Handle,
    _session: Handle,
}

impl Request {
    pub fn get(url: &str) -> Option<Self> {
        #[cfg(test)]
        REQUEST_ATTEMPTS.set(REQUEST_ATTEMPTS.get() + 1);
        let address = Address::parse(url)?;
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
            Some(Self {
                request,
                _connection: connection,
                _session: session,
            })
        }
    }

    pub(super) fn disable_redirects(&self) -> Option<()> {
        self.request.option(
            WINHTTP_OPTION_REDIRECT_POLICY,
            WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
        )
    }

    pub fn send(&self, cancelled: &AtomicBool) -> Option<u32> {
        // 关闭自动登录和 Cookie，保留系统证书验证。
        if cancelled.load(Ordering::Acquire) {
            return None;
        }
        unsafe {
            if WinHttpSendRequest(self.request.0, null(), 0, null(), 0, 0, 0) == 0
                || WinHttpReceiveResponse(self.request.0, null_mut()) == 0
            {
                return None;
            }
        }
        self.request.status()
    }

    pub(super) fn location(&self) -> Option<String> {
        let mut buffer = [0u16; 8192];
        let mut size = size_of_val(&buffer) as u32;
        let ok = unsafe {
            WinHttpQueryHeaders(
                self.request.0,
                WINHTTP_QUERY_LOCATION,
                null(),
                buffer.as_mut_ptr().cast(),
                &mut size,
                null_mut(),
            )
        };
        if ok == 0 || !size.is_multiple_of(2) {
            return None;
        }
        String::from_utf16(&buffer[..size as usize / 2]).ok()
    }

    pub fn read(
        &self,
        limit: usize,
        deadline: Instant,
        cancelled: &AtomicBool,
        mut progress: impl FnMut(usize),
    ) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 16384];
        while Instant::now() < deadline && !cancelled.load(Ordering::Acquire) {
            let mut count = 0;
            // 即使响应没有内容长度，分块读取也不能超过指定上限。
            let ok = unsafe {
                WinHttpReadData(
                    self.request.0,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                    &mut count,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            if bytes.len() + count as usize > limit {
                return Err(io::Error::other("服务器返回的内容超过大小限制。"));
            }
            if count == 0 {
                return Ok(bytes);
            }
            bytes.extend_from_slice(&buffer[..count as usize]);
            progress(bytes.len());
        }
        Err(io::Error::other("下载已取消或超时。"))
    }
}
