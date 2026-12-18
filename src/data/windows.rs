use std::io;
use std::path::PathBuf;

use fenlune::integration::{executable, same_path};

pub(super) use fenlune::integration::registered_exe;

use crate::app::Edition;

use super::DataRoot;

pub(super) fn select(
    record: io::Result<Option<PathBuf>>,
    current: impl FnOnce() -> io::Result<PathBuf>,
    local: Option<PathBuf>,
) -> Result<DataRoot, String> {
    let Some(record) = record.map_err(|err| format!("无法读取当前用户的安装记录。{err}"))?
    else {
        return DataRoot::portable(local);
    };
    let installed = executable(&record).map_err(|err| format!("安装记录中的{err}"))?;
    let running = current().map_err(|err| format!("无法读取当前主程序路径。{err}"))?;
    let running = executable(&running).map_err(|err| format!("当前{err}"))?;
    if !same_path(&installed, &running).map_err(|err| format!("无法核对安装记录。{err}"))?
    {
        return DataRoot::portable(local);
    }
    Ok(DataRoot {
        edition: Edition::Installed,
        path: running.parent().ok_or("无法确定安装目录。")?.join("data"),
    })
}
