# tests/
> L2 | Parent: ../AGENTS.md

Subscriptions.tsx: 为 App.test.tsx 提供内存订阅和节目。保留原生的搜索与设置接口。
Folders.tsx: 在内存保存分组。 模拟本地文件夹与文章。隔离磁盘读取。
Folders.test.tsx: 验证分组弹窗和设置共用顺序、书房导航与音视频入口。 验证建议、浏览、改名、取消移除与切换来源。

Shelf.tsx: 双书架独立测试窗口。生成大书架，替换网络请求。
Shelf.test.tsx: 验证书籍详情和分章时的全书数量、弹层关闭、大书架、书摘、返回、暂停同步、隐藏与恢复。

Selection.tsx: 合成文章、书籍和字幕。隔离翻译和收藏写入。
Selection.test.tsx: 验证工具位置、笔记、选色、生词、金句去重、原书定位和返回节目。

Walk.tsx: 按单集和起止时间模拟原声。 无浏览器时注入原生图片渲染器。以四类合成内容挂载 SipShell。模拟字幕与词典。
Walk.test.tsx: 验证词卡暂停、原声和续播。 验证点按词卡外部关闭。 验证英文界面字标独立于译文、工具隐藏与恢复、译文选词、生词出处、字幕翻译、换书、译文补全、对照、海报复制、双向历史回看、左右箭头与 J/K/空格键盘切换、弹层拦截和返回。


Player.tsx: 模拟万句字幕轨和单句校订。 模拟上一版标识。提供离线合成视频节目与精读窗口。

Player.test.tsx: 验证双语搜索、手动翻阅、时间映射、漏译、校订与导出。 验证恢复上一版和切回。验证万行字幕定位和单次重新识别。验证全屏往返、语速分离、逐句控制和引擎选择。
SocialStats.tsx: 提供动态订阅、单篇预览和跨模态学习统计的离线隔离窗口。
SocialStats.test.tsx: 验证动态卡片流、人物搜索、动态开关显隐、公众号/RSS 正文内联图片与引用图片全局灯箱及缩放/首尾快捷键、单篇预览直读与返回，以及跨模态学习统计工作台。
Theme.test.tsx: 验证五套四字界面主题、设置页与侧栏一键明暗切换及默认霜银琥珀配置。
SubscriptionManagement.tsx: 为全类型订阅管理、探索发现预览/Readwise榜单、Cmd+K 搜索及侧栏模块显隐开关提供离线隔离窗口。
SubscriptionManagement.test.tsx: 验证目录与已订阅源分离、探索发现书店式浏览/预览/Readwise榜单/返回、Cmd+K 回车直接搜索、X 书签显隐开关及设置页全类型订阅管理。
SettingsRedesign.tsx: 内存中单航道（singleflight）初始化并模拟 Claude Code (3 档)、Codex CLI (带原生 `modelEfforts`) 与 OpenCode (30 档) 本机 Agent 及设置持久化，隔离验证设置重设计交互。
SettingsRedesign.test.tsx: 验证大量 Agent 模型默认折叠与关键词搜索选型、按模型条件显露原始原生推理档（无推理档模型自动隐藏）、8 大场景路由（含知识卡片与双语对照及条件推理档选择）下拉搜索分配及设置左栏全局搜索直达。
SidebarOrder.tsx: 为侧栏跨模态分组折叠、四维排序、本地多文件夹导入与书房三项聚合导航提供离线隔离窗口。
SidebarOrder.test.tsx: 验证侧栏分组默认折叠、四维排序切换、拖拽命中计算纯函数、多本地文件夹连续添加及书房标签页显隐联动。
SubcastAbsorption.test.tsx: 验证从 SubCast 吸收的中文词边界折行、词级时间推进、并发空洞与直播未开播检测、字幕颜色与观影场景预设、跟读词级比对与停顿时长、无左竖线 A4 PDF HTML 生成以及播放器内实时样式编辑器交互。
CoreReliability.test.tsx: 验证阅读器退出进度刷盘串行门禁、跨全频道与前后台切换阅读心跳必刷与防后台虚增、短摘要个人 RSS 非阻塞单次全文补抓、列表突破 120/200 上限的 offset 分页与 J 键按可见筛选列表预取导航、单源刷新零冗余 bootstrap、500 段长文划线 AST 纯函数注入性能、个人/动态源未读角标实时同步、中文周刊跨行 HTML 标签防双语误判、CLI Agent 路由自愈及双语对照统一单 TextView 跨段选中与译文划线。
CindyAbsorption.test.tsx: 验证从 makecindy/cindy 吸收的流式 Markdown 自愈、滚动跟随意图与程序滚动保护窗、对话工作节奏条分类、SipButton 4s/45s 慢网与超时解锁状态机、以及后台辅助模型健康监控与轻量思考档降级。
NewPlatforms.tsx: 本分支新增的知识星球与 WordPress 的离线隔离窗口。内存社交配置、合成星球列表与应用密码登录，不访问网络、不碰钥匙串。
NewPlatforms.test.tsx: 验证知识星球手动凭证、读取并订阅已加入星球与风险说明，WordPress 应用密码错误提示、登录订阅、密码不回显与退出，以及链接识别、登录平台推断和地址前缀补全。

[PROTOCOL]: Update this header on change, then check AGENTS.md
