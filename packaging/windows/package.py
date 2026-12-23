import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zlib

from notices import EMBEDDED, ROOT, TARGET, notices

HERE = Path(__file__).resolve().parent
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
NAME = f"Fenlune-{VERSION}-windows-x64"
BINS = ROOT / "target" / TARGET / "release"
APP = "Fenlune.exe"
ENGINE = "fenlune-setup.exe"
SETUP = f"{NAME}-setup.exe"
# 与 src/integration/update/release.rs 的更新附件上限保持一致。
PACKAGE_LIMIT = 32 * 1024 * 1024
NOTICE_DIVIDER = b"\n\n" + b"=" * 72 + b"\n\n"


def build():
    host = subprocess.check_output(["rustc", "-vV"], encoding="utf-8")
    if f"host: {TARGET}" not in host or os.environ.get("CARGO_BUILD_TARGET", TARGET) != TARGET:
        raise RuntimeError("请使用 Windows x64 MSVC 工具链。")
    flags = ["-C", "target-feature=+crt-static"]
    for directory in [ROOT, Path.home(), Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))]:
        flags.extend(f"--remap-path-prefix={s}=." for s in [str(directory), directory.as_posix()])
    env = dict(os.environ, CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags), CARGO_TARGET_DIR=str(ROOT / "target"))
    # 显式指定目标后 Cargo 会多建一层目录。构建、测试和取包必须使用同一目标，避免读到旧的同版本程序。
    for args in [["build", "--bins", "--tests", "--jobs", "3"], ["test", "--quiet"]]:
        subprocess.run(["cargo", *args, "--target", TARGET, "--release", "--locked"], cwd=ROOT, env=env, check=True)


def inspect(name, content):
    if name in (APP, SETUP) and not 1 <= len(content) <= PACKAGE_LIMIT:
        raise ValueError(f"{name} 的大小必须在 1 字节至 {PACKAGE_LIMIT // 1024**2} MiB 之间。")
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


def installer(compiler, folder, media):
    output = folder / SETUP
    subprocess.run([
        str(compiler), "/INPUTCHARSET", "UTF8", "/WX", "/V2", f"/DOUTPUT={output}",
        f"/DVERSION={VERSION}", f"/DBIN={media}",
        str(HERE / "setup.nsi"),
    ], cwd=ROOT, check=True)
    return output


def check_payload(setup, payload):
    seven = shutil.which("7z") or str(Path(os.environ["ProgramFiles"]) / "7-Zip/7z.exe")
    with tempfile.TemporaryDirectory() as destination:
        subprocess.run([
            seven, "e", str(setup), *(rf"$PLUGINSDIR\{name}" for name in payload),
            f"-o{destination}", "-aos",
        ], check=True, stdout=subprocess.DEVNULL)
        for name, expected in payload.items():
            if (Path(destination) / name).read_bytes() != expected:
                raise ValueError(f"安装包中的 {name} 与发布构建不同。")


def checksum(files):
    return "".join(f"{hashlib.sha256(data).hexdigest()}  {name}\n" for name, data in files.items())


def bundled_notices(application):
    project = (ROOT / "LICENSE").read_bytes()
    notice = (ROOT / "NOTICE").read_bytes()
    third_party = notices().encode()
    embedded = EMBEDDED.read_bytes()
    if zlib.decompress(embedded) != third_party:
        raise ValueError("第三方声明已过期，请运行 python -B packaging/windows/notices.py 后重新打包。")
    for name, text in [("LICENSE", project), ("NOTICE", notice), ("第三方声明", embedded)]:
        if not text or text not in application:
            raise ValueError(f"主程序未包含当前的 {name}。")
    return project, notice, third_party


def installer_files(compiler):
    nsis = compiler.parent
    if nsis.name.lower() == "bin":
        nsis = nsis.parent
    application = (BINS / APP).read_bytes()
    project, notice, third_party = bundled_notices(application)
    nsis_license = "NSIS  ·  安装器许可\n\n".encode() + (nsis / "COPYING").read_bytes()
    return {
        APP: application,
        ENGINE: (BINS / ENGINE).read_bytes(),
        "LICENSE": project,
        "NOTICE": NOTICE_DIVIDER.join([notice, third_party, nsis_license]),
    }


def package(compiler, output):
    if output.exists():
        raise FileExistsError(f"{output.name} 已存在，请另选输出目录。")
    version = subprocess.check_output([compiler, "/VERSION"], encoding="utf-8").strip()
    print("NSIS", version, flush=True)
    payload = installer_files(compiler)
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        media = Path(tmp) / "media"
        media.mkdir()
        for name, content in payload.items():
            inspect(name, content)
            (media / name).write_bytes(content)
        folder = Path(tmp) / NAME
        folder.mkdir()
        setup = installer(compiler, folder, media)
        check_payload(setup, payload)
        files = {APP: payload[APP], SETUP: setup.read_bytes()}
        inspect(SETUP, files[SETUP])
        (folder / APP).write_bytes(files[APP])
        folder.rename(output)
        for name, data in files.items():
            print(f"{name}  {len(data):,} 字节（{len(data) / 1024**2:.2f} MiB）")
        print(checksum(files), end="")


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3):
        raise SystemExit("用法：python -B package.py makensis.exe的路径 [新建输出目录]")
    compiler = Path(sys.argv[1]).resolve(strict=True)
    destination = Path(sys.argv[2]).resolve() if len(sys.argv) == 3 else ROOT / "target" / NAME
    if destination.exists():
        raise FileExistsError(f"{destination.name} 已存在，请另选输出目录。")
    build()
    package(compiler, destination)
