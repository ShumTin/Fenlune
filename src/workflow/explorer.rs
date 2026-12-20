#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::ptr::{null, null_mut};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use cpui::{Ui, Waker};
#[cfg(windows)]
use fenlune::integration::{Association, Status};
#[cfg(windows)]
use windows_sys::Win32::System::Com::{CoInitialize, CoTaskMemFree, CoUninitialize};
#[cfg(windows)]
use windows_sys::Win32::UI::Shell::{
    SHOpenFolderAndSelectItems, SHParseDisplayName, ShellExecuteW,
};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
#[cfg(windows)]
use windows_sys::core::w;

const TIMEOUT: Duration = Duration::from_secs(15);

pub(crate) struct Reveal {
    result: Receiver<Result<(), String>>,
    started: Instant,
}

impl Reveal {
    pub(super) fn file(waker: Waker, path: PathBuf) -> Result<Self, String> {
        Self::start(waker, move || reveal(&path))
    }

    pub(crate) fn url(waker: Waker, address: String) -> Result<Self, String> {
        Self::start(waker, move || open_url(&address))
    }

    #[cfg(windows)]
    pub(crate) fn defaults(waker: Waker, edition: fenlune::Edition) -> Result<Self, String> {
        Self::start(waker, move || {
            // 只有用户主动点击设为默认才补齐候选。已有其他副本时须先确认重新登记。
            let app = Association::current(edition)?;
            match app.status().map_err(|err| err.to_string())? {
                Status::Registered => {}
                Status::Other(_) => {
                    return Err(
                        "已登记其他位置的 Fenlune。请先在「设置 → 文件管理」重新登记当前程序。"
                            .into(),
                    );
                }
                Status::Available | Status::Incomplete => {
                    app.register().map_err(|err| err.to_string())?
                }
            }
            open_target(edition.defaults_uri().as_ref())
                .map_err(|_| "请在 Windows 设置的「默认应用」中搜索 .md。".into())
        })
    }

    pub(crate) fn folder(waker: Waker, path: PathBuf) -> Result<Self, String> {
        Self::start(waker, move || {
            crate::file::check_directory(&path)
                .map_err(|_| format!("目录尚未创建或无法访问。\n{}", path.display()))?;
            open_target(path.as_os_str()).map_err(|_| format!("无法打开目录。\n{}", path.display()))
        })
    }

    fn start(
        waker: Waker,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) -> Result<Self, String> {
        let (send, result) = mpsc::channel();
        // 文件检查和系统外壳调用都可能阻塞。整个 COM 生命周期留在工作线程，窗口只接收结果。
        thread::Builder::new()
            .name("fenlune-shell".into())
            .spawn(move || {
                if send.send(work()).is_ok() {
                    waker.wake();
                }
            })
            .map_err(|_| "无法启动系统打开任务。")?;
        Ok(Self {
            result,
            started: Instant::now(),
        })
    }

    pub(crate) fn poll(&self, ui: &mut Ui<'_>) -> Option<Result<(), String>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Disconnected) => Some(Err("系统打开任务意外结束。".into())),
            Err(TryRecvError::Empty) => {
                let remaining = TIMEOUT.saturating_sub(self.started.elapsed());
                if remaining.is_zero() {
                    return Some(Err("系统尚未响应，请稍后重试。".into()));
                }
                ui.request_repaint_after(remaining);
                None
            }
        }
    }
}

fn open_url(address: &str) -> Result<(), String> {
    if !crate::reader::links::external(address) {
        return Err("不支持此链接类型。".into());
    }
    open_target(address.as_ref()).map_err(|_| "无法打开链接，请检查地址和系统默认应用。".into())
}

#[cfg(windows)]
fn open_target(address: &std::ffi::OsStr) -> Result<(), ()> {
    let target: Vec<u16> = address.encode_wide().chain([0]).collect();
    // 只将已验证的地址或目录传给默认应用，不使用命令行解析。
    let status = unsafe {
        if CoInitialize(null()) < 0 {
            return Err(());
        }
        let result = ShellExecuteW(
            null_mut(),
            w!("open"),
            target.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
        CoUninitialize();
        result as isize
    };
    if status <= 32 {
        return Err(());
    }
    Ok(())
}

#[cfg(not(windows))]
fn open_target(_: &std::ffi::OsStr) -> Result<(), ()> {
    Err(())
}

#[cfg(windows)]
fn reveal(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("原文件已移动或不存在，无法在资源管理器中显示。".into());
    }
    let path = std::path::absolute(path).map_err(|_| "无法定位原文件。")?;
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut item = null_mut();
    // 只传入以零结尾的本地文件名，系统返回的标识列表在调用后释放。
    let status = unsafe {
        let init = CoInitialize(null());
        if init < 0 {
            return Err("无法初始化资源管理器。".into());
        }
        let parsed = SHParseDisplayName(name.as_ptr(), null_mut(), &mut item, 0, null_mut());
        let result = if parsed >= 0 && !item.is_null() {
            let opened = SHOpenFolderAndSelectItems(item, 0, null(), 0);
            CoTaskMemFree(item.cast());
            opened
        } else {
            parsed.min(-1)
        };
        CoUninitialize();
        result
    };
    if status < 0 {
        return Err(format!("无法在资源管理器中显示文件（{status:#x}）。"));
    }
    Ok(())
}

#[cfg(not(windows))]
fn reveal(_: &Path) -> Result<(), String> {
    Err("此操作仅在 Windows 上可用。".into())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use cpui::{Shortcut, Waker};
    use cpui_test::{Harness, Role};

    use super::{Reveal, TIMEOUT};
    use crate::app::Fenlune;
    use crate::workflow::Flow;

    #[test]
    fn slow_explorer_does_not_block_typing_or_override_a_save_prompt() {
        let mut h = Harness::new(Fenlune::with_draft());
        let (release, wait) = mpsc::channel();
        let (ready, done) = mpsc::channel();
        let waker = Waker::new(move || ready.send(()).unwrap());
        h.app.reveal = Some(
            Reveal::start(waker, move || {
                wait.recv_timeout(Duration::from_secs(5)).unwrap();
                Err("定位失败".into())
            })
            .unwrap(),
        );
        h.type_text("继续写作");
        h.settle();
        assert_eq!(h.app.tabs.current().document.source, "继续写作");
        h.shortcut(Shortcut::command('w'));
        h.settle();
        assert!(matches!(h.app.flow, Flow::Unsaved(_)));
        release.send(()).unwrap();
        done.recv_timeout(Duration::from_secs(5)).unwrap();
        h.frame();
        assert!(matches!(h.app.flow, Flow::Unsaved(_)));
        h.click(Role::Button, "取消");
        h.settle();
        assert!(matches!(&h.app.flow, Flow::Notice(s) if s == "定位失败"));
        assert_eq!(h.app.tabs.current().document.source, "继续写作");
        assert!(h.app.tabs.current().document.dirty());
    }

    #[test]
    fn stalled_explorer_releases_the_slot_and_ignores_late_results() {
        let mut h = Harness::new(Fenlune::with_draft());
        let (send, result) = mpsc::channel();
        h.app.reveal = Some(Reveal {
            result,
            started: std::time::Instant::now() - TIMEOUT,
        });
        h.frame();
        h.settle();
        assert!(h.app.reveal.is_none());
        assert!(matches!(&h.app.flow, Flow::Notice(s) if s.contains("重试")));
        assert!(send.send(Ok(())).is_err());
    }
}
