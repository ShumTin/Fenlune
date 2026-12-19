import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]
TARGET = "x86_64-pc-windows-msvc"
LAYOUT = ROOT / "src/reader/formula/layout"


def cargo(*args):
    return subprocess.check_output(
        ["cargo", *args, "--locked", "--offline"], cwd=ROOT, encoding="utf-8"
    )


def inventory():
    tree = cargo("tree", "--package", "fenlune", "--target", TARGET, "--edges", "normal", "--prefix", "none",
                 "--no-dedupe", "--format", "{p}")
    runtime = {tuple(line.split()[:2]) for line in tree.splitlines() if line}
    data = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", TARGET))
    packages = [
        entry for entry in data["packages"]
        if (entry["name"], "v" + entry["version"]) in runtime
    ]
    if len(packages) != len(runtime):
        raise ValueError("依赖树与包清单不一致，请检查第三方组件。")
    packages = [entry for entry in packages if entry["id"] not in data["workspace_members"]]
    return sorted(packages, key=lambda item: (item["name"], item["version"]))


def license_files(package):
    root = Path(package["manifest_path"]).parent
    names = ("license", "copying", "licence", "notice", "copyright", "unlicense")
    files = {p for p in root.iterdir() if p.is_file() and p.name.lower().startswith(names)}
    if package["license_file"]:
        files.add((root / package["license_file"]).resolve())
    if not files and package["name"].startswith("winc-"):
        repo = next(p for p in root.parents if (p / ".git").exists())
        files.update(p for p in [repo / "LICENSE", repo / "NOTICE"] if p.exists())
    return sorted(files)


def references(name, files, texts):
    refs = []
    for path in files:
        text = path.read_text(encoding="utf-8-sig").strip()
        if not text:
            raise ValueError(f"{name} 的许可文件为空。")
        digest = hashlib.sha256(text.encode()).digest()
        number, _ = texts.setdefault(digest, (len(texts) + 1, text))
        refs.append(f"{path.name} [{number:03d}]")
    return ", ".join(refs)


def notices():
    packages = inventory()
    base64 = next(item for item in packages if item["name"] == "base64")
    apache = next(path for path in license_files(base64) if path.name == "LICENSE-APACHE")
    index, texts = [], {}
    for item in packages:
        files = license_files(item)
        extra = ""
        shared_license = item["name"].startswith("accesskit") or item["name"] in {"fluent-langneg", "intl_pluralrules"}
        if not files and shared_license and "Apache-2.0" in (item["license"] or ""):
            files = [apache]
            extra = " · 使用随其他依赖一并提供的 Apache 2.0 通用正文"
        if not files or not item["license"]:
            raise ValueError(f"请核对 {item['name']} 的许可。")
        refs = references(item["name"], files, texts)
        index.append(f"{item['name']} {item['version']}  |  {item['license']}  |  {refs}{extra}")
    layout = references("数学排版", [LAYOUT / "LICENSE", LAYOUT / "NOTICE"], texts)
    sections = [
        "Fenlune  ·  第三方组件清单和许可文本",
        f"以下 {len(index)} 个组件按 Cargo.lock 与 Windows x64 的普通依赖树列出，包含传递依赖。相同的许可文本仅附一次。组件声明取自随包元数据。未单独列入构建脚本和测试专用依赖。",
        "应用界面图标采用 Lucide，另附 Lucide 和 Feather 许可。下列声明仅对应所列组件。",
        f"本地数学排版代码改编自 Antheia-MD 0.3.0 的 antheia-typeset，部分算法源自 Winc。Apache-2.0  |  {layout}",
        "组件及版本  |  组件声明  |  文件及正文编号\n" + "\n".join(index),
        "Lucide / Feather\n" + (ROOT / "src/style/icon/LICENSE").read_text(encoding="utf-8").strip(),
    ]
    sections.extend(f"[{n:03d}]\n{text}" for n, text in texts.values())
    return "\n\n".join(sections) + "\n"
