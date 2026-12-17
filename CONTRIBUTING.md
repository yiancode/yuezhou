# 参与 Sip / Contributing

请用中文或英文提交 Issue 和 PR。大改前先说明使用场景。请使用合成数据复现，不要附上个人书库、登录资料或完整日志。安全问题请看 [SECURITY.md](SECURITY.md)。

Use Chinese or English. Describe the user-visible change, include checks and use synthetic data. Discuss larger changes first. Submit only code and assets you have the right to contribute.

## 开发与测试

按 [docs/BUILD-MACOS.md](docs/BUILD-MACOS.md) 准备环境。`subcast-core` 与离线词典已内嵌在本仓库 `ext/subcast-core/` 与 `ext/sip-native/assets/dict/en.json`，无需克隆相邻 `../subcast` 目录。使用 Rust 1.99.1、NSH 0.9.0、CMake 和 Xcode 命令行工具。缺少 Rust 工具链时执行 `rustup toolchain install 1.99.1`。

```sh
export RUSTUP_TOOLCHAIN=1.99.1
export SIP_DATA_DIR="$(mktemp -d)"
export SUBCAST_DATA_DIR="$(mktemp -d)"
bash scripts/prepare.sh
nsh check
nsh test
cargo test --locked --manifest-path ext/sip-native/Cargo.toml
```

`tests/` 使用合成数据。`App.test.tsx` 还会访问在线节目搜索和 RSS。可单独运行 Rust 测试。Cohere 模型下载是手动联网测试，默认跳过。不要使用发布脚本测试本地改动。

`scripts/prepare.sh` 只在缺少快照时写入示例数据。持有授权数据时，可用 `python3 scripts/pack-hackerbooks.py /path/to/site` 将 data 和 covers 目录打包，需安装 cwebp。生成的快照留在本地。

## 可选：重建离线资源 / Optional asset rebuild

常规构建无需 Node.js。更新离线脚本时，在独立的空父目录下准备 Sip 和下列依赖。以下命令从 Sip 根目录执行，假定已完成 `nsh check`。使用 Node.js 24、npm 和本机 Chrome。Joka 的本地目录名沿用 `joka-mobile`。

```sh
git clone https://github.com/joeseesun/qiaomu-reader.git ../qiaomu-reader
git -C ../qiaomu-reader checkout --detach 44c04ed3c501ffc5616e184530d0574174e9b4b9
(cd ../qiaomu-reader && npm ci --ignore-scripts && node patch-pdfjs.cjs)
git clone https://github.com/joeseesun/joka.git ../joka-mobile
git -C ../joka-mobile checkout --detach 197c1fc65b9122d73fca1409db4b3b77f7887150
npm install --prefix .. --no-save --no-package-lock --ignore-scripts uqr@0.1.3 playwright@1.61.1
node book-engine/build.mjs
node book-engine/build-joka.mjs
```

The reader and poster bundles are committed. Only run these commands to regenerate them. Use a fresh parent directory because npm writes dependencies to its `node_modules`. The scripts update the offline engine, Kindle converter and poster previews. Check the new files and licenses before submitting.
