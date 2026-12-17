/**
 * [INPUT]: card_art 画布、Sip 品牌图、金句与来源。保存目录来自 SipSettings。
 * [OUTPUT]: preview 只返回内存 PNG。save 把指定预览写入独立文件。
 * [POS]: 书摘、文章、播客共用。卡片与金句分别编排内容，复用字体与主题。
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use crate::{card_art::*, state::SipState};
use anyhow::{Result, anyhow, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use cosmic_text::Align;
use once_cell::sync::Lazy;
use serde_json::{Value, json};
use std::{fs, io::Write, path::PathBuf};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Transform};

const WHITE: Rgba = Rgba(255, 253, 245, 255);
const RED: Rgba = Rgba(188, 52, 35, 255);
const GOLD: Rgba = Rgba(222, 182, 116, 255);
static LOGO: Lazy<Pixmap> = Lazy::new(|| {
    Pixmap::decode_png(crate::book_server::SIP_LOGO_PNG).expect("brand logo")
});

fn polygon(pm: &mut Pixmap, points: &[(f32, f32)], color: Rgba) {
    let mut path = PathBuilder::new();
    path.move_to(points[0].0, points[0].1);
    for &(x, y) in &points[1..] {
        path.line_to(x, y);
    }
    path.close();
    let mut paint = Paint::default();
    paint.set_color(color.skia());
    if let Some(shape) = path.finish() {
        pm.fill_path(
            &shape,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

fn backdrop(pm: &mut Pixmap, id: &str, theme: &JokaTheme) -> (Rgba, Rgba) {
    let h = pm.height() as f32;
    match id {
        "klein" => {
            pm.fill(Rgba(19, 44, 177, 255).skia());
            for i in 0..18 {
                let x = 640. + i as f32 * 30.;
                polygon(
                    pm,
                    &[(x, 0.), (x + 10., 0.), (x - 148., 194.), (x - 158., 194.)],
                    WHITE.with_alpha(180),
                );
            }
            fill_rect(pm, 88., h - 64., 910., 4., WHITE);
            return (WHITE, WHITE);
        }
        "forest" => {
            fill_gradient(pm, Rgba(12, 56, 49, 255), Rgba(11, 38, 36, 255));
            for inset in [33., 44.] {
                stroke_rrect(
                    pm,
                    inset,
                    inset,
                    1080. - 2. * inset,
                    h - 2. * inset,
                    0.,
                    GOLD.with_alpha(150),
                    2.,
                );
            }
            for i in -7..=7 {
                let x = i as f32 * 27.;
                polygon(
                    pm,
                    &[
                        (540., 212.),
                        (535. + x, 85. + x.abs() * 0.34),
                        (545. + x, 85. + x.abs() * 0.34),
                    ],
                    GOLD,
                );
            }
            return (WHITE, GOLD);
        }
        "cinema" => {
            pm.fill(Rgba(22, 21, 22, 255).skia());
            for y in [18., h - 52.] {
                for i in 0..17 {
                    fill_rrect(
                        pm,
                        30. + i as f32 * 62.,
                        y,
                        31.,
                        34.,
                        5.,
                        Rgba(222, 209, 185, 255),
                    );
                }
            }
            fill_rect(pm, 0., 69., 1080., h - 138., Rgba(52, 48, 46, 255));
            fill_radial_glow(pm, 490., h * 0.45, 655., Rgba(19, 14, 18, 255));
            return (Rgba(255, 217, 129, 255), WHITE);
        }
        "vermilion" => {
            fill_gradient(pm, RED, Rgba(131, 25, 21, 255));
            fill_circle(pm, 896., -14., 214., GOLD.with_alpha(190));
            for i in 0..14 {
                fill_rect(
                    pm,
                    0.,
                    85. + i as f32 * 10.,
                    1080.,
                    4.,
                    Rgba(169, 43, 30, 255),
                );
            }
            return (WHITE, Rgba(255, 216, 162, 255));
        }
        _ => paint_stage_backdrop(pm, theme),
    }
    match id {
        "magazine" => {
            fill_rect(pm, 42., 42., 996., h - 84., WHITE);
            fill_rect(pm, 107., 104., 866., 2., theme.ink);
            polygon(
                pm,
                &[
                    (852., 42.),
                    (922., 42.),
                    (922., 206.),
                    (887., 179.),
                    (852., 206.),
                ],
                RED,
            );
        }
        "ink" => {
            fill_circle(pm, 834., 156., 68., Rgba(201, 80, 52, 230));
            for i in 0..4 {
                fill_rect(
                    pm,
                    675. + 32. * i as f32,
                    177. + i as f32 * 11.,
                    258. - i as f32 * 20.,
                    3.,
                    WHITE.with_alpha(180),
                );
            }
        }
        "museum" => {
            for i in 0..3 {
                fill_circle(
                    pm,
                    492. + i as f32 * 48.,
                    149.,
                    32.,
                    theme.accent.with_alpha(145),
                );
            }
            fill_rect(pm, 105., h - 306., 870., 2., theme.accent);
        }
        "risograph" => {
            fill_circle(pm, 855., 110., 136., Rgba(29, 76, 196, 226));
            fill_circle(pm, 710., 123., 108., Rgba(249, 80, 29, 199));
            for i in 0..24 {
                fill_rect(
                    pm,
                    0.,
                    12. + 10. * i as f32,
                    1080.,
                    2.,
                    WHITE.with_alpha(94),
                );
            }
        }
        "swiss" => {
            for i in 0..6 {
                fill_rect(pm, 90. + i as f32 * 44., 85., 17., 124., theme.accent);
            }
            fill_circle(pm, 923., 147., 62., theme.accent);
            fill_rect(pm, 90., h - 291., 900., 6., theme.accent);
        }
        "peach" | "celadon" => {
            fill_rrect(pm, 55., 60., 970., h - 120., 42., WHITE.with_alpha(100));
            stroke_rrect(pm, 55., 60., 970., h - 120., 42., WHITE.with_alpha(203), 3.);
        }
        "obsidian" => {
            fill_circle(pm, 883., 134., 87., GOLD);
            fill_circle(pm, 872., 127., 89., theme.bg_top);
        }
        _ => {}
    }
    (theme.ink, theme.accent)
}

fn logo(pm: &mut Pixmap, x: f32, y: f32, ink: Rgba) {
    let s = 50. / LOGO.width() as f32;
    let paint = PixmapPaint {
        quality: tiny_skia::FilterQuality::Bilinear,
        ..Default::default()
    };
    pm.draw_pixmap(
        0,
        0,
        LOGO.as_ref(),
        &paint,
        Transform::from_row(s, 0., 0., s, x, y),
        None,
    );
    draw_text(
        pm,
        crate::brand::APP_NAME_ZH,
        FAM_SANS,
        x + 62.,
        y - 1.,
        80.,
        33.,
        50.,
        ink,
        true,
        Align::Left,
        1,
    );
}

fn qr(pm: &mut Pixmap, url: &str, y: f32) -> bool {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return false;
    }
    let Ok(code) = qrcode::QrCode::new(url.as_bytes()) else {
        return false;
    };
    let n = code.width();
    let scale = (172 / (n + 8)) as f32;
    if scale < 2. {
        return false;
    }
    let side = (n as f32 + 8.) * scale;
    let x = 971. - side;
    fill_rect(pm, x, y, side, side, WHITE);
    for row in 0..n {
        for col in 0..n {
            if code[(col, row)] == qrcode::Color::Dark {
                fill_rect(
                    pm,
                    x + (col + 4) as f32 * scale,
                    y + (row + 4) as f32 * scale,
                    scale,
                    scale,
                    Rgba(10, 10, 10, 255),
                );
            }
        }
    }
    true
}

fn fit_source(text: &str, width: f32, size: f32, max: usize) -> String {
    let mut clipped: String = text.chars().take(150).collect();
    if clipped == text && lines(text, FAM_SANS, width, size) <= max {
        return clipped;
    }
    while !clipped.is_empty() && lines(&format!("{clipped}…"), FAM_SANS, width, size) > max {
        clipped.pop();
    }
    format!("{clipped}…")
}

fn render(p: &Value) -> Result<Pixmap> {
    let field = |k: &str| p[k].as_str().unwrap_or("").trim();
    let orig = field("quoteOrig");
    let zh = field("quoteZh");
    let (main, sub) = if !zh.is_empty() && zh != orig {
        (zh, orig)
    } else {
        (orig, "")
    };
    ensure!(!main.is_empty(), "海报内容不能为空");
    let id = field("theme");
    let theme = theme_by_id(id);
    let h = match field("ratio") {
        "1:1" => 1080,
        "4:5" => 1350,
        _ => CARD_H,
    };
    let mut pm = Pixmap::new(CARD_W, h).ok_or_else(|| anyhow!("创建画布失败"))?;
    let h = h as f32;
    let (ink, accent) = backdrop(&mut pm, id, theme);
    let center = matches!(id, "forest" | "museum" | "peach" | "celadon" | "cinema");
    let align = if center { Align::Center } else { Align::Left };
    let font = resolve_font_override(
        p["fontId"].as_str(),
        match id {
            "ink" => FAM_WENKAI,
            "klein" | "vermilion" => FAM_SMILEY,
            "cinema" => FAM_SANS,
            _ => theme.title_font,
        },
    );
    let left = if matches!(id, "swiss" | "klein" | "risograph") {
        90.
    } else {
        119.
    };
    let width = 1080. - left * 2.;
    let start = if matches!(id, "peach" | "celadon" | "cinema") {
        155.
    } else {
        258.
    };
    let avail = h - 324. - start;
    let mut size = if matches!(id, "swiss" | "klein" | "risograph" | "vermilion") {
        105.
    } else {
        86.
    };
    let (small, block) = loop {
        let small = (size * 0.58_f32).max(21.);
        let block = lines(main, font, width, size) as f32 * size * 1.5
            + if sub.is_empty() {
                0.
            } else {
                32. + lines(sub, FAM_SANS, width, small) as f32 * small * 1.5
            };
        if block <= avail {
            break (small, block);
        }
        ensure!(size > 24., "这段文字过长，请缩短摘录或改用更高的画幅");
        size -= 2.;
    };
    let y = start + (avail - block) * 0.46;
    if matches!(
        id,
        "magazine" | "risograph" | "obsidian" | "ink" | "vermilion" | "klein"
    ) {
        draw_text(
            &mut pm,
            "“",
            FAM_SERIF,
            left - 58.,
            101.,
            260.,
            191.,
            227.,
            accent,
            false,
            Align::Left,
            1,
        );
    }
    if matches!(id, "peach" | "celadon") {
        draw_text(
            &mut pm,
            "“",
            FAM_SERIF,
            0.,
            66.,
            1080.,
            143.,
            166.,
            accent,
            false,
            Align::Center,
            1,
        );
    }
    let used = draw_text(
        &mut pm,
        main,
        font,
        left,
        y,
        width,
        size,
        size * 1.5,
        ink,
        false,
        align,
        usize::MAX,
    );
    if !sub.is_empty() {
        draw_text(
            &mut pm,
            sub,
            FAM_SANS,
            left,
            y + used + 32.,
            width,
            small,
            small * 1.5,
            ink.with_alpha(194),
            false,
            align,
            usize::MAX,
        );
    }
    let brand = p["showLogo"].as_bool().unwrap_or(true);
    let has_qr = qr(&mut pm, field("shareUrl"), h - 264.);
    let source_w = width - if has_qr { 200. } else { 0. };
    let source_align = if has_qr { Align::Left } else { align };
    let source_y = h - if brand || has_qr { 263. } else { 230. };
    let title = fit_source(field("episodeTitle"), source_w, 32., 2);
    let info = [field("showTitle"), field("timeLabel")]
        .into_iter()
        .filter(|s| !s.is_empty() && *s != crate::brand::APP_NAME_ZH && *s != "Sip · 细品")
        .collect::<Vec<_>>()
        .join("  ·  ");
    let detail = fit_source(&info, source_w, 26., 1);
    if !matches!(id, "museum" | "swiss") {
        fill_rect(
            &mut pm,
            if center && !has_qr { 504. } else { left },
            source_y - 30.,
            72.,
            4.,
            accent,
        );
    }
    let th = draw_text(
        &mut pm,
        &title,
        FAM_SANS,
        left,
        source_y,
        source_w,
        32.,
        42.,
        ink,
        false,
        source_align,
        2,
    );
    draw_text(
        &mut pm,
        &detail,
        FAM_SANS,
        left,
        source_y + th + 6.,
        source_w,
        26.,
        37.,
        ink.with_alpha(196),
        false,
        source_align,
        1,
    );
    if brand {
        logo(
            &mut pm,
            if center && !has_qr { 477. } else { left },
            h - 126.,
            ink,
        );
    }
    Ok(pm)
}

const PREFIX: &str = "data:image/png;base64,";
pub fn preview(p: &Value) -> Result<Value> {
    let pm = render(p)?;
    let png = encode_pixmap_png_fast(&pm)?;
    Ok(
        json!({"width":pm.width(),"height":pm.height(),"bytes":png.len(),"dataUri":format!("{PREFIX}{}",B64.encode(&png))}),
    )
}

fn write_png(dir: &str, uri: &str) -> Result<PathBuf> {
    let encoded = uri
        .strip_prefix(PREFIX)
        .ok_or_else(|| anyhow!("需要 PNG 图片"))?;
    let png = B64.decode(encoded)?;
    ensure!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "无效的 PNG 图片");
    let folder = match dir.trim() {
        "" => dirs::download_dir().ok_or_else(|| anyhow!("未找到下载目录"))?,
        s if s.starts_with("~/") => dirs::home_dir()
            .ok_or_else(|| anyhow!("未找到用户目录"))?
            .join(&s[2..]),
        s => PathBuf::from(s),
    };
    ensure!(folder.is_absolute(), "请设置绝对路径或以 ~/ 开头的目录");
    fs::create_dir_all(&folder)?;
    let file = folder.join(format!(
        "{}-{}.png",
        crate::brand::SLUG,
        chrono::Local::now().format("%Y%m%d-%H%M%S-%f")
    ));
    let mut f = fs::File::create_new(&file)?;
    if let Err(err) = f.write_all(&png) {
        let _ = fs::remove_file(&file);
        return Err(err.into());
    }
    Ok(file)
}

pub fn save(state: &SipState, p: &Value) -> Result<Value> {
    let dir = state.rss_db.lock().get_sip_settings().poster_directory;
    let path = write_png(&dir, p["dataUri"].as_str().unwrap_or(""))?;
    Ok(json!({"filePath":path}))
}

pub fn save_artifact_html(state: &SipState, p: &Value) -> Result<Value> {
    let html = p["html"].as_str().unwrap_or("");
    ensure!(!html.trim().is_empty(), "缺少 HTML 内容");
    let to_open_artifacts = p["toOpenArtifacts"].as_bool().unwrap_or(false);
    let raw_title = p["title"].as_str().unwrap_or("artifact").trim();
    let slug: String = raw_title
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .take(36)
        .collect::<String>()
        .trim()
        .to_string();
    let safe_slug = if slug.is_empty() { "artifact" } else { slug.as_str() };
    let folder = if to_open_artifacts {
        dirs::home_dir()
            .ok_or_else(|| anyhow!("未找到用户目录"))?
            .join("OpenArtifacts")
    } else {
        let dir = state.rss_db.lock().get_sip_settings().poster_directory;
        match dir.trim() {
            "" => dirs::download_dir().ok_or_else(|| anyhow!("未找到下载目录"))?,
            s if s.starts_with("~/") => dirs::home_dir()
                .ok_or_else(|| anyhow!("未找到用户目录"))?
                .join(&s[2..]),
            s => PathBuf::from(s),
        }
    };
    ensure!(folder.is_absolute(), "请设置绝对路径或以 ~/ 开头的目录");
    fs::create_dir_all(&folder)?;
    let file = folder.join(format!(
        "{}-{}-{}.html",
        crate::brand::SLUG,
        safe_slug,
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    ));
    fs::write(&file, html.as_bytes())?;
    Ok(json!({"filePath": file}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_and_save() {
        let dir = std::env::temp_dir().join(format!("sip-art-{}", std::process::id()));
        let mut p = json!({"theme":"magazine","quoteOrig":"父母对孩子的需求逐渐减少回应，让孩子有一点儿压力，才能更好地刺激孩子的大脑发育。","episodeTitle":"让孩子受益一生的大脑开发课","showTitle":"杨滢","timeLabel":"04 让孩子学会在交流中分享"});
        let res = preview(&p).unwrap();
        assert!(res.get("filePath").is_none());
        assert_eq!(res["height"], 1440);
        let uri = res["dataUri"].as_str().unwrap();
        let file = write_png(dir.to_str().unwrap(), uri).unwrap();
        assert_eq!(
            fs::read(&file).unwrap(),
            B64.decode(&uri[PREFIX.len()..]).unwrap()
        );
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
        if let Ok(path) = std::env::var("SIP_POSTER_PROOF") {
            for id in [
                "magazine",
                "ink",
                "museum",
                "peach",
                "swiss",
                "risograph",
                "celadon",
                "obsidian",
                "forest",
                "vermilion",
                "klein",
                "cinema",
            ] {
                p["theme"] = json!(id);
                let pm = render(&p).unwrap();
                pm.save_png(format!("{path}/{id}.png")).unwrap();
            }
        }
        p["ratio"] = json!("1:1");
        p["quoteZh"] = json!("在河岸听天亮前的鸟鸣。");
        p["shareUrl"] = json!("https://example.org");
        let brand = render(&p).unwrap();
        assert_eq!(brand.height(), 1080);
        p["showLogo"] = json!(false);
        assert_ne!(brand, render(&p).unwrap());
        p["quoteOrig"] = json!("长句".repeat(2000));
        assert!(render(&p).is_err());
    }
}
