use std::io::Write;
use std::path::{Path, PathBuf, absolute};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tempfile::NamedTempFile;

use super::{Destination, FileError, commit, resolve, stage};

#[derive(Clone, Default)]
pub(crate) struct Control(Arc<AtomicBool>);

impl Control {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    pub fn check(&self) -> Result<(), String> {
        if self.cancelled() {
            Err("操作已取消。".into())
        } else {
            Ok(())
        }
    }
}

pub(crate) struct Rendered {
    pub bytes: Vec<u8>,
    pub missing_image: Option<usize>,
}

pub(crate) struct Export {
    path: PathBuf,
    destination: Destination,
}

impl Export {
    // 文件选择器返回时记录真实目标和原始内容，避免后台开始生成后才采集基线。
    pub fn prepare(path: &Path, extension: &str) -> Result<Self, String> {
        let path = absolute(path).map_err(|e| e.to_string())?;
        let target = resolve(&path).map_err(|e| e.to_string())?;
        for name in [&path, &target] {
            if !name
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
                || name
                    .file_name()
                    .is_some_and(|name| name.as_encoded_bytes().contains(&b':'))
            {
                return Err(format!("请选择扩展名为 .{extension} 的文件。"));
            }
        }
        let destination = Destination::capture(target).map_err(|e| e.to_string())?;
        Ok(Self { path, destination })
    }

    pub fn stage(self, bytes: &[u8]) -> Result<StagedExport, String> {
        let temp = stage(&self.destination.target, |file| file.write_all(bytes))
            .map_err(|e| e.to_string())?;
        Ok(StagedExport { export: self, temp })
    }
}

pub(crate) struct StagedExport {
    export: Export,
    temp: NamedTempFile,
}

impl StagedExport {
    pub fn path(&self) -> &Path {
        &self.export.path
    }

    // 只有主窗口接收未取消的结果后才发布临时文件。未接收的结果随对象释放。
    pub fn commit(self) -> Result<(), String> {
        let Export { path, destination } = self.export;
        let conflict = "导出期间目标已更改，请核对文件后重试。";
        if resolve(&path).map_err(|e| e.to_string())? != destination.target {
            return Err(conflict.into());
        }
        commit(
            self.temp,
            &destination.target,
            destination.original.as_ref(),
        )
        .map_err(|e| match e {
            FileError::Conflict => conflict.into(),
            _ => e.to_string(),
        })
    }
}
