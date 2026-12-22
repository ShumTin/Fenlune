import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import package


class PackageTests(unittest.TestCase):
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
