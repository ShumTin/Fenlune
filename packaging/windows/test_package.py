import os
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import package


class PackageTests(unittest.TestCase):
    def test_release_downloads_use_the_updater_size_limit(self):
        header = b"MZ" + package.VERSION.encode("utf-16-le")
        largest = header.ljust(32 * 1024 * 1024, b"\0")
        for name in [package.APP, package.SETUP]:
            with self.subTest(name=name):
                package.inspect(name, largest)
                with self.assertRaisesRegex(ValueError, "大小"):
                    package.inspect(name, largest + b"x")
                with self.assertRaisesRegex(ValueError, "大小"):
                    package.inspect(name, b"")

    def test_readme_downloads_match_the_release_being_built(self):
        base = "https://github.com/ShumTin/Fenlune/releases"
        page = f"{base}/tag/v{package.VERSION}"
        assets = f"{base}/download/v{package.VERSION}"
        expected = {page, f"{assets}/{package.APP}", f"{assets}/{package.SETUP}"}
        for name in ["README.md", "README.zh-CN.md"]:
            with self.subTest(name=name):
                text = (package.ROOT / name).read_text(encoding="utf-8")
                self.assertIn(f"[{package.VERSION}]({page})", text)
                links = re.findall(rf'{re.escape(base)}/(?:tag|download)/[^\s")]+', text)
                self.assertEqual(set(links), expected)

    def test_packaging_reads_both_current_binaries_with_or_without_build_target(self):
        for target in [None, package.TARGET]:
            with self.subTest(target=target), TemporaryDirectory() as directory, patch.dict(os.environ):
                root = Path(directory)
                if target is None:
                    os.environ.pop("CARGO_BUILD_TARGET", None)
                else:
                    os.environ["CARGO_BUILD_TARGET"] = target
                (root / "Cargo.toml").write_text(
                    f'[package]\nname = "sample"\nversion = "{package.VERSION}"\nedition = "2024"\n[workspace]\n',
                    encoding="utf-8",
                )
                sources = root / "src/bin"
                sources.mkdir(parents=True)
                # 两个同版本旧文件都留在普通发布目录，用实际编译的标记判断安装载荷取自哪一轮。
                previous = root / "target/release"
                previous.mkdir(parents=True)
                for name in [package.APP, package.ENGINE]:
                    (previous / name).write_bytes(b"previous build")
                    (sources / Path(name).with_suffix(".rs")).write_text(
                        f'fn main() {{ println!("current build of {name}"); }}\n', encoding="utf-8"
                    )
                subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=root, check=True)
                (root / "COPYING").write_bytes(b"sample")
                bins = root / package.BINS.relative_to(package.ROOT)
                with (
                    patch.object(package, "ROOT", root),
                    patch.object(package, "BINS", bins),
                    patch.object(package, "bundled_notices", return_value=(b"", b"", b"")),
                ):
                    package.build()
                    payload = package.installer_files(root / "makensis.exe")
                for name in [package.APP, package.ENGINE]:
                    self.assertTrue(f"current build of {name}".encode() in payload[name], name)
