import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib
from zipfile import ZIP_DEFLATED, ZipFile

from notices import ROOT, TARGET, notices

HERE = Path(__file__).resolve().parent
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
NAME = f"Fenlune-{VERSION}-windows-x64"
BINS = ROOT / "target/release"
APP = "fenlune.exe"
ENGINE = "fenlune-setup.exe"
SETUP = f"{NAME}-setup.exe"
SUMS = "SHA256SUMS.txt"


def build():
    host = subprocess.check_output(["rustc", "-vV"], encoding="utf-8")
    if f"host: {TARGET}" not in host or os.environ.get("CARGO_BUILD_TARGET", TARGET) != TARGET:
        raise RuntimeError("请使用 Windows x64 MSVC 工具链。")
    flags = ["-C", "target-feature=+crt-static"]
    for directory in [ROOT, Path.home(), Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))]:
        flags.extend(f"--remap-path-prefix={s}=." for s in [str(directory), directory.as_posix()])
    env = dict(os.environ, CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags), CARGO_TARGET_DIR=str(ROOT / "target"))
    for args in [["build", "--bins", "--tests", "--jobs", "3"], ["test", "--quiet"]]:
        subprocess.run(["cargo", *args, "--release", "--locked"], cwd=ROOT, env=env, check=True)


def inspect(name, content):
    lowered = content.lower()
    for directory in [ROOT, Path.home(), Path(tempfile.gettempdir())]:
        for spelling in [str(directory), directory.as_posix()]:
            for codec in ["utf-8", "utf-16-le"]:
                if spelling.encode(codec).lower() in lowered:
                    raise ValueError(f"{name} 含本机构建路径。")
    if name.endswith(".exe"):
        if not content.startswith(b"MZ") or VERSION.encode("utf-16-le") not in content:
            raise ValueError(f"{name} 缺少版本信息。")
        if b"FENLUNE_TEST_DIR" in content:
            raise ValueError(f"{name} 含测试入口。")
    if name == APP and len(content) > 10 * 1024 * 1024:
        raise ValueError("主程序超过 10 MiB，请检查新增资源。")


def installer(compiler, folder):
    output = folder / SETUP
    subprocess.run([
        str(compiler), "/INPUTCHARSET", "UTF8", "/WX", "/V2", f"/DOUTPUT={output}",
        f"/DVERSION={VERSION}", f"/DBIN={BINS}",
        str(HERE / "setup.nsi"),
    ], cwd=ROOT, check=True)
    return output


def check_payload(setup):
    seven = shutil.which("7z") or str(Path(os.environ["ProgramFiles"]) / "7-Zip/7z.exe")
    with tempfile.TemporaryDirectory() as destination:
        subprocess.run([
            seven, "e", str(setup), rf"$PLUGINSDIR\{APP}", rf"$PLUGINSDIR\{ENGINE}",
            f"-o{destination}", "-aos",
        ], check=True, stdout=subprocess.DEVNULL)
        for name in [APP, ENGINE]:
            if (Path(destination) / name).read_bytes() != (BINS / name).read_bytes():
                raise ValueError(f"安装包中的 {name} 与发布构建不同。")


def checksum(files):
    return "".join(f"{hashlib.sha256(data).hexdigest()}  {name}\n" for name, data in files.items())


def archive(path, files):
    contents = dict(files)
    contents[SUMS] = checksum(files).encode()
    with ZipFile(path, mode="x", compression=ZIP_DEFLATED, compresslevel=9) as bundle:
        for name, payload in contents.items():
            bundle.writestr(name, payload)
    with ZipFile(path) as bundle:
        if bundle.testzip() or bundle.namelist() != list(contents):
            raise ValueError("压缩包内容与清单不同。")
        for name, payload in contents.items():
            if bundle.read(name) != payload:
                raise ValueError(f"压缩包回读失败，文件为 {name}。")


def package(compiler, output):
    if output.exists():
        raise FileExistsError(f"{output.name} 已存在，请另选输出目录。")
    version = subprocess.check_output([compiler, "/VERSION"], encoding="utf-8").strip()
    print("NSIS", version, flush=True)
    nsis = compiler.parent
    if nsis.name.lower() == "bin":
        nsis = nsis.parent
    application = (BINS / APP).read_bytes()
    inspect(APP, application)
    inspect(ENGINE, (BINS / ENGINE).read_bytes())
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        folder = Path(tmp) / NAME
        folder.mkdir()
        setup = installer(compiler, folder)
        check_payload(setup)
        guide = (HERE / "使用说明.md").read_text(encoding="utf-8").replace("{VERSION}", VERSION)
        shared = {"使用说明.md": guide.encode(), "THIRD-PARTY-NOTICES.txt": notices().encode()}
        portable = {APP: application, **shared}
        installed = {SETUP: setup.read_bytes(), **shared, "NSIS-COPYING.txt": (nsis / "COPYING").read_bytes()}
        files = {**portable, **installed}
        for name, content in files.items():
            inspect(name, content)
            if name != SETUP:
                (folder / name).write_bytes(content)
        for kind, entries in [("portable", portable), ("setup", installed)]:
            path = folder / f"{NAME}-{kind}.zip"
            archive(path, entries)
            files[path.name] = path.read_bytes()
        manifest = checksum(files)
        (folder / SUMS).write_bytes(manifest.encode())
        folder.rename(output)
        print(manifest, end="")


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3):
        raise SystemExit("用法：python -B package.py makensis.exe的路径 [新建输出目录]")
    compiler = Path(sys.argv[1]).resolve(strict=True)
    destination = Path(sys.argv[2]).resolve() if len(sys.argv) == 3 else ROOT / "target" / NAME
    if destination.exists():
        raise FileExistsError(f"{destination.name} 已存在，请另选输出目录。")
    build()
    package(compiler, destination)
