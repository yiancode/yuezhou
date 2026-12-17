# WordPress 与知识星球：登录与订阅方案

本分支在上游 Sip v0.3.7 的「社交平台」体系上新增两个平台。两者都复用上游的动态订阅管线：
`SocialTarget` 解析订阅地址 → 抓取成文章 → 写入 SQLite → 出现在「动态」里，订阅、刷新、分组、退订与上游其他平台相同。

| | WordPress | 知识星球 |
| --- | --- | --- |
| 设置入口 | 设置 → 社交平台 → WordPress | 设置 → 社交平台 → 知识星球 |
| 订阅地址 | `wordpress:https://站点`（在 WordPress 标签页里粘贴站点地址会自动补前缀） | `https://wx.zsxq.com/group/<星球ID>` 或 `zsxq:<星球ID>` |
| 登录方式 | 用户名 + 应用密码（Application Password） | 应用内网页扫码登录，自动读取 `zsxq_access_token` Cookie；也可手动粘贴 |
| 凭据存放 | 系统钥匙串，槽位 `wordpress:<站点>`（JSON：用户名、应用密码） | 系统钥匙串，槽位 `social_zsxq_token` |
| 接口 | 官方 REST API v2（`/wp-json/wp/v2/*`） | 非官方网页接口 `api.zsxq.com/v2/*` |
| 代码 | `ext/sip-native/src/wordpress_api.rs`（纯函数）、`wordpress.rs`（网络）、`src/components/SocialWordPressTab.tsx` | `ext/sip-native/src/zsxq_api.rs`（纯函数）、`zsxq.rs`（网络）、`src/components/SocialZsxqTab.tsx` |

## WordPress

### 为什么选应用密码

- WordPress 5.6 起核心自带 Application Passwords，不需要装插件。用户在站点后台「用户 → 个人资料 → 应用密码」生成一串 24 位密码。
- 应用密码只能用于 REST API / XML-RPC，不能登录后台；可以单独撤销，不影响账号本身的密码。
- 未登录时也能订阅：公开文章本来就能通过 REST API 读取。

### 流程

1. **规范化站点地址**（`normalize_site_url`）：补 `https://`，去掉 `/wp-admin`、`/wp-json`、`/feed` 等后缀，保留子目录（`https://example.com/blog`）。**非本机地址必须是 https**，避免应用密码以明文传输；`localhost`、`*.local`、`*.test` 允许 http，方便本机开发。
2. **发现 REST 根**（`discover`）：先读首页 `Link: <…>; rel="https://api.w.org/"`，再依次尝试 `/wp-json/` 与 `/?rest_route=/`（未开启固定链接的站点）。只有返回 `namespaces` 含 `wp/v2` 的才算 WordPress。结果按站点缓存。
3. **登录**（`/wordpress/connect`）：用 `Authorization: Basic base64(用户名:应用密码)` 请求 `/wp/v2/users/me?context=edit`。返回 200 才保存凭据到钥匙串，并自动订阅该站点。
4. **拉取文章**（`fetch_site`）：`/wp/v2/posts?per_page=20&orderby=date&_embed=author,wp:featuredmedia`。
   - 已登录时先带 `status=publish,private`：编辑及以上角色能看到私密文章；没有权限（400/403）时退回只取已发布文章，但仍带凭据，这样会员插件按当前用户放行的正文也能读到。
   - 凭据失效（401）时退回匿名读取公开文章，并在订阅上提示重新登录。
   - 受密码保护的文章不显示正文，只提示去原文输入密码。
5. **阅读**：WordPress 文章在阅读器里按长文显示（编辑式标题 + 原生 HTML 渲染），不套用社交卡片。

### 安全约束

- 凭据**只发给与站点同源**的 REST 地址。如果 Link 头把 REST 根指到别的域名，登录会被拒绝（仍可匿名订阅）。
- HTTP 客户端（reqwest）在跳转到其他主机或端口时会自动去掉 `Authorization` 头。
- 应用密码从不回显：界面只显示站点和用户名；错误信息经 `credential_vault::redact` 打码（`Basic …` 头会被遮住）。
- 退出登录会删除钥匙串中该站点的条目；订阅保留，之后只读取公开文章。

### 已知限制

- WordPress.com 托管站点不支持应用密码（它们用 OAuth），只能订阅公开文章。
- 安全插件（如禁用 REST API、只允许登录用户访问 REST）会导致发现失败，错误信息会说明原因。
- 只拉取最新 20 篇，不做历史分页；不支持页面（pages）与自定义文章类型。
- 会员插件是否通过 REST API 放行正文取决于插件本身，无法保证。

## 知识星球

### 方案

知识星球没有开放 API。本实现只做「**用户本人登录后，读取自己已加入的星球**」，与在浏览器里打开 wx.zsxq.com 看到的内容一致：

1. **登录**：设置页点「扫码登录」，在应用内 WebKit 窗口打开 `https://wx.zsxq.com/login`，用户用知识星球 App 或微信扫码。登录成功后从 WebKit Cookie 中读取 `zsxq_access_token`（与上游 X / 微博 / 即刻 / 知乎的一键登录同一机制），校验格式后存入钥匙串。也支持手动粘贴该 Cookie。
2. **读取星球**：`GET /v2/groups` 列出已加入的星球，用户逐个点「订阅」。
3. **拉取主题**：`GET /v2/groups/{id}/topics?scope=all&count=20`，解析「主题 / 问答 / 作业」；`<e type="web|hashtag|mention|text_bold" …/>` 富文本标签被安全地转成链接或文字（只允许 http/https 链接，其余全部转义）；长文以链接卡片形式附在主题后；图片走应用内防盗链代理（Referer 为 wx.zsxq.com）。
4. **测试连接**：`GET /v2/users/self` 校验登录，再统计已加入的星球数。

请求头只有 Cookie、浏览器 UA、Origin/Referer 与 Accept，**不伪造任何签名头**。

### 账号安全与限速

- 所有知识星球请求经一个全局锁串行，**相邻两次至少间隔 1.5 秒**。
- 收到 1059（请求过于频繁）时按 3 / 6 / 12 秒指数退避，最多重试 3 次。
- 「全部刷新」时，每个星球**最多 20 分钟自动刷新一次**；每次只取最新 20 条，不翻页、不抓评论、不批量下载附件。

### 风险（请用户知悉）

1. **非官方接口**：接口随时可能变化或增加签名校验，届时会出现「返回了非 JSON 内容」或权限错误，需要更新代码。若将来必须签名，可行的替代方案是在已登录的 WebKit 页面内发起请求（由网页自身计算签名），本版本未实现。
2. **服务条款与账号风险**：用自动化方式访问可能违反知识星球的用户协议；即使有限速，频繁访问也可能触发风控、验证码或账号限制。建议只订阅少量常读的星球。
3. **版权**：付费星球内容受版权保护。内容只缓存在本机 SQLite 中供本人阅读；社区共享默认关闭，本分支不会上传这些内容。请勿导出或传播。
4. **登录态有效期**：`zsxq_access_token` 过期或在别处退出登录后会失效，界面会提示重新登录。
5. **未加入的星球**：读不到，也不会尝试绕过。

### 测试

- `zsxq_api.rs`、`wordpress_api.rs` 的单元测试全部使用合成数据（虚构的 token、星球 ID、站点 `example.com`），不访问网络。
- 开发过程中**没有登录任何真实的知识星球或 WordPress 账号**，网络层只经过编译检查；首次在真实账号上使用时请留意上面的风险，并先用「测试连接」确认。
