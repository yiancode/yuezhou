/**
 * [INPUT]: brand/brand.json via scripts/apply-brand.py（生成文件，勿手改）
 * [OUTPUT]: exports APP_NAME/APP_NAME_ZH/WINDOW_TITLE/BUNDLE_ID/SLUG/KEYCHAIN_SERVICE/LOGO_PNG 与上游声明常量
 * [POS]: sip-native 端唯一品牌来源：数据目录、钥匙串服务名、用户可见文案与导出文件名都引用这里。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */

pub const APP_NAME: &str = "ReaderNext";
pub const APP_NAME_ZH: &str = "ReaderNext";
pub const WINDOW_TITLE: &str = "ReaderNext";
pub const BUNDLE_ID: &str = "app.readernext.desktop";
pub const SLUG: &str = "readernext";
/// macOS Keychain service that holds this app's credential vault.
pub const KEYCHAIN_SERVICE: &str = "app.readernext.desktop.credentials";
pub const LOGO_PNG: &[u8] = include_bytes!("../../../brand/logo.png");

pub const UPSTREAM_NAME: &str = "Sip · 细品";
pub const UPSTREAM_VERSION: &str = "0.3.7";
pub const UPSTREAM_URL: &str = "https://github.com/joeseesun/sip";
