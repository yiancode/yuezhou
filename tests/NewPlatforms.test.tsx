/**
 * [INPUT]: NewPlatforms.tsx 提供离线隔离窗口与合成数据；socialMeta / format / SocialWordPressTab 的纯函数。
 * [OUTPUT]: 验证知识星球与 WordPress 的设置入口、登录/读取星球/订阅/退出流程、链接识别、登录平台推断与站点地址前缀补全。
 * [POS]: 本分支新增平台的无头回归测试。不访问网络，不使用真实凭证。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
import { expect, open, test } from "nsh/test";
import { toWordPressInput } from "../src/components/SocialWordPressTab";
import { isLikelySocialUrl, looksLikeLink } from "../src/utils/format";
import { inferSocialAuthPlatform, platformBadgeMeta, PLATFORM_ORDER } from "../src/utils/socialMeta";

test("新平台的链接识别、登录平台推断与 WordPress 地址前缀", () => {
  expect(isLikelySocialUrl("https://wx.zsxq.com/group/88885124155152")).toBe(true);
  expect(isLikelySocialUrl("zsxq:123456789")).toBe(true);
  expect(isLikelySocialUrl("wordpress:https://example.com")).toBe(true);
  expect(isLikelySocialUrl("https://example.com/blog")).toBe(false);
  expect(looksLikeLink("wordpress:https://example.com")).toBe(true);
  expect(toWordPressInput(" https://example.com ")).toBe("wordpress:https://example.com");
  expect(toWordPressInput("WordPress:https://example.com")).toBe("WordPress:https://example.com");

  expect(inferSocialAuthPlatform("知识星球登录已失效，请重新登录")).toBe("zsxq");
  expect(inferSocialAuthPlatform("无法读取该星球（可能未加入或已退出）：知识星球", "https://wx.zsxq.com/group/1")).toBe(null);
  expect(platformBadgeMeta("zsxq").label).toBe("知识星球");
  expect(platformBadgeMeta("wordpress").displayHint).toBe("longform");
  expect(PLATFORM_ORDER.includes("zsxq")).toBe(true);
  expect(PLATFORM_ORDER.includes("wordpress")).toBe(true);
});

test("知识星球：登录入口、手动凭证、读取并订阅已加入的星球、风险说明", async () => {
  using app = await open("./NewPlatforms.tsx", { locale: "zh-CN" });
  await app.setViewport(1380, 860);
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-nav-social");
  await app.press("id:settings-nav-social");
  await app.waitFor("id:settings-tab-zsxq");
  await app.press("id:settings-tab-zsxq");
  await app.waitFor("id:social-tab-zsxq");
  await app.waitFor("id:social-zsxq-login-btn");
  await app.waitFor("id:zsxq-risk-note");

  // 手动粘贴凭证（合成值）后变为已连接，出现「读取我的星球」
  await app.press("text:手动粘贴登录凭证");
  await app.type("id:zsxq-manual-token", "zsxq_access_token=FAKE-TOKEN-FOR-TESTS-ONLY-0000");
  await app.press("id:zsxq-manual-save");
  await app.waitFor("id:zsxq-load-groups");
  await app.press("id:zsxq-load-groups");
  await app.waitFor("id:zsxq-groups-card");
  await app.waitFor("text:合成星球甲");
  await app.waitFor("text:星主 星主甲 · 付费星球");
  await app.press("id:zsxq-subscribe-111111111");
  await app.waitFor("id:zsxq-subscribed-111111111");
  expect(app.shows("id:zsxq-subscribe-222222222")).toBe(true);
});

test("WordPress：应用密码登录并订阅、错误提示、退出登录", async () => {
  using app = await open("./NewPlatforms.tsx", { locale: "zh-CN" });
  await app.setViewport(1380, 860);
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-nav-social");
  await app.press("id:settings-nav-social");
  await app.waitFor("id:settings-tab-wordpress");
  await app.press("id:settings-tab-wordpress");
  await app.waitFor("id:social-tab-wordpress");

  await app.type("id:wordpress-site", "https://blog.example.test/");
  await app.type("id:wordpress-username", "editor");
  await app.type("id:wordpress-app-password", "wrong password");
  await app.press("id:wordpress-connect");
  await app.waitFor("id:wordpress-error");

  await app.clear("id:wordpress-app-password");
  await app.type("id:wordpress-app-password", "abcd efgh ijkl mnop qrst uvwx");
  await app.press("id:wordpress-connect");
  await app.waitFor("id:wordpress-sites-card");
  await app.waitFor("text:https://blog.example.test");
  await app.waitFor("text:用户 editor");
  expect(app.shows("text:abcd efgh ijkl mnop qrst uvwx")).toBe(false);

  await app.press("id:wordpress-disconnect-https://blog.example.test");
  await app.waitUntil(() => !app.shows("id:wordpress-sites-card"));
});
