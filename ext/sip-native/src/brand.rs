/**
 * [INPUT]: brand/brand.json via scripts/apply-brand.py（生成文件，勿手改）
 * [OUTPUT]: exports APP_NAME/APP_NAME_ZH/WINDOW_TITLE/BUNDLE_ID/SLUG/KEYCHAIN_SERVICE/LOGO_PNG/SOURCE_URL 与上游声明常量
 * [POS]: sip-native 端唯一品牌来源：数据目录、钥匙串服务名、用户可见文案与导出文件名都引用这里。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */

pub const APP_NAME: &str = "YueZhou";
pub const APP_NAME_ZH: &str = "阅舟";
pub const WINDOW_TITLE: &str = "阅舟";
pub const BUNDLE_ID: &str = "app.yuezhou.reader";
pub const SLUG: &str = "yuezhou";
/// macOS Keychain service that holds this app's credential vault.
pub const KEYCHAIN_SERVICE: &str = "app.yuezhou.reader.credentials";
pub const LOGO_PNG: &[u8] = include_bytes!("../../../brand/logo.png");
/// Where this build's source is published (AGPL); empty until decided.
pub const SOURCE_URL: &str = "https://github.com/yiancode/yuezhou";

pub const UPSTREAM_NAME: &str = "Sip · 细品";
pub const UPSTREAM_VERSION: &str = "0.3.7";
pub const UPSTREAM_URL: &str = "https://github.com/joeseesun/sip";
