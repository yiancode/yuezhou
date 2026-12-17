# 安全与数据 / Security and data

发现安全问题，请通过 [@vista8](https://x.com/vista8) 私信联系维护者，注明版本、影响和最小复现步骤。请勿在公开 Issue 中发布漏洞细节、书库、Cookie、访问令牌或未打码的日志。

Report security issues privately to [@vista8](https://x.com/vista8) with the version, impact and minimal reproduction. Keep credentials, personal content and vulnerability details out of public issues.

> 本仓库是基于 Sip v0.3.7 修改的派生版本（占位名 ReaderNext）。本分支自身的漏洞报告渠道待维护者确定；上游 Sip 的问题请按上面的方式联系上游维护者。

- 凭据（AI API Key、各平台登录 Cookie / Token、微信读书 Key、WebDAV 密码等）只保存在系统钥匙串里的一个条目中（[credential_vault.rs](ext/sip-native/src/credential_vault.rs)，服务名见 `brand/brand.json` 的 bundle id + `.credentials`），内存中只有缓存，不再写入 `keys.local.json`，也不再导出成环境变量。启动时若发现上游遗留的明文 `keys.local.json`，会导入钥匙串、读回校验一致后用零覆写并删除；钥匙串不可用时文件原样保留且不会被改写，新凭据也不会被保存。
- 设置了 `SIP_DATA_DIR`（隔离的开发/测试数据目录）或 `SIP_CREDENTIAL_STORE=memory` 时，凭据只存在内存中，不读写钥匙串；`SIP_CREDENTIAL_STORE=keychain` 可强制使用钥匙串。
- 返回界面的错误、任务状态和订阅源错误会先打码（URL 中的 key/token 参数、Cookie 键值、Bearer/Basic 头、`sk-` 密钥、代理账号密码）。
- [本地存储](ext/sip-native/src/state.rs)仍包括 SQLite 文件（阅读记录、笔记、设置，不含凭据）。请把整个应用数据目录视为敏感信息。
- [本机 MCP](ext/sip-native/src/mcp_server.rs) 监听回环地址，令牌每次启动随机生成并写入 0600 的 `mcp-server.json` 供本机客户端发现。持有令牌的客户端可调用阅读和笔记工具。不要分享带有令牌的配置或截图。
- 社区共享（上游 SubCast 社区库 subcast.qiaomu.ai）默认关闭：关闭时既不上传字幕、精读、导读、章节和卡片，也不查询他人分享的结果。在「设置 → AI → 自动生成」可以开启；开启后请求可包含节目或文章标识、标题、生成内容、模型名和安装标识。仅在愿意共享且有权共享时开启。
- AI 与翻译只调用你在「设置 → AI」填写的 OpenAI 兼容接口，该服务有自己的数据政策。登录过的网页会话 Cookie 也保存在系统 WebKit 存储中。

Credentials are kept in a single system-keychain item, never in plaintext files or environment variables; a legacy `keys.local.json` is imported, verified and scrubbed. Community lookup and sharing are off by default. Errors shown in the UI are redacted. Protect the local data directory and bearer tokens.
