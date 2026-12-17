/**
 * [INPUT]: depends on macos_pdf.m FFI (sip_render_html_to_pdf, sip_free_cstr), tokio::sync::Mutex, dirs::download_dir
 * [OUTPUT]: exports export_pdf_to_downloads(title, html) saving paginated A4 PDF files into ~/Downloads
 * [POS]: Native A4 PDF export backend for ext/sip-native called by `/export/pdf` route
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use anyhow::{anyhow, Result};
use once_cell::sync::Lazy;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tokio::sync::Mutex;

static PDF_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn sip_render_html_to_pdf(
        html_utf8: *const std::ffi::c_char,
        title_utf8: *const std::ffi::c_char,
        dest_path_utf8: *const std::ffi::c_char,
    ) -> *mut std::ffi::c_char;
    fn sip_free_cstr(ptr: *mut std::ffi::c_char);
}

fn sanitize_pdf_filename(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\n' | '\r' | '\t' => ' ',
            _ if c.is_control() => ' ',
            _ => c,
        })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let clipped: String = collapsed.chars().take(80).collect();
    let base = clipped.trim_matches(|c: char| c == '.' || c == ' ');
    if base.is_empty() {
        format!("{}-Export", crate::brand::APP_NAME)
    } else {
        base.to_string()
    }
}

fn unique_download_path(dir: &Path, title: &str) -> PathBuf {
    let base = sanitize_pdf_filename(title);
    let first = dir.join(format!("{base}.pdf"));
    if !first.exists() {
        return first;
    }
    for n in 2..1000 {
        let cand = dir.join(format!("{base} ({n}).pdf"));
        if !cand.exists() {
            return cand;
        }
    }
    dir.join(format!("{base}-{}.pdf", chrono::Utc::now().timestamp()))
}

fn finalize_pdf_file(temp_path: &Path, dest_path: &Path) -> Result<()> {
    let meta = std::fs::metadata(temp_path)?;
    if meta.len() == 0 {
        let _ = std::fs::remove_file(temp_path);
        return Err(anyhow!("生成的 PDF 内容为空"));
    }
    if std::fs::rename(temp_path, dest_path).is_err() {
        std::fs::copy(temp_path, dest_path)?;
        let _ = std::fs::remove_file(temp_path);
    }
    Ok(())
}

#[cfg(target_os = "macos")]
async fn render_html_to_path(title: String, html: String, dest_path: PathBuf) -> Result<()> {
    use std::ffi::{CStr, CString};

    let parent = dest_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| anyhow!("无效的导出路径"))?;
    if !parent.exists() {
        std::fs::create_dir_all(parent)?;
    }

    let temp_path = std::env::temp_dir().join(format!(
        "sip-pdf-{}-{}.pdf",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1)
    ));
    let html_c = CString::new(html).map_err(|_| anyhow!("HTML 包含非法空字符"))?;
    let title_c = CString::new(title).unwrap_or_else(|_| CString::new(format!("{} 导出", crate::brand::APP_NAME_ZH)).unwrap_or_default());
    let temp_c = CString::new(temp_path.to_string_lossy().as_ref())
        .map_err(|_| anyhow!("临时路径包含非法字符"))?;

    let err_msg: Option<String> = tokio::task::spawn_blocking(move || unsafe {
        let ptr = sip_render_html_to_pdf(html_c.as_ptr(), title_c.as_ptr(), temp_c.as_ptr());
        if ptr.is_null() {
            None
        } else {
            let msg = CStr::from_ptr(ptr).to_string_lossy().into_owned();
            sip_free_cstr(ptr);
            Some(msg)
        }
    })
    .await
    .map_err(|e| anyhow!("PDF 渲染线程中断：{e}"))?;

    if let Some(msg) = err_msg {
        let _ = std::fs::remove_file(&temp_path);
        return Err(anyhow!(msg));
    }
    finalize_pdf_file(&temp_path, &dest_path)
}

#[cfg(not(target_os = "macos"))]
async fn render_html_to_path(_title: String, _html: String, _dest_path: PathBuf) -> Result<()> {
    Err(anyhow!("当前平台暂不支持原生 PDF 导出"))
}

pub async fn export_pdf_to_downloads(payload: &Value) -> Result<Value> {
    let title = payload["title"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{} 导出", crate::brand::APP_NAME_ZH));
    let html = payload["html"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| anyhow!("缺少可导出的 HTML 内容"))?
        .to_string();

    let downloads = dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
        .ok_or_else(|| anyhow!("找不到下载文件夹"))?;

    let _guard = PDF_LOCK.lock().await;
    let dest = unique_download_path(&downloads, &title);
    render_html_to_path(title, html, dest.clone()).await?;
    Ok(json!({ "path": dest.to_string_lossy() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_pdf_filenames_safely() {
        assert_eq!(sanitize_pdf_filename("  AI / 播客: 精读? "), "AI 播客 精读");
        let fallback = format!("{}-Export", crate::brand::APP_NAME);
        assert_eq!(sanitize_pdf_filename("..."), fallback);
        assert_eq!(sanitize_pdf_filename(""), fallback);
    }

    #[test]
    fn unique_path_avoids_collisions() {
        let tmp = std::env::temp_dir().join(format!("sip-pdf-uniq-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let first = tmp.join("Demo.pdf");
        std::fs::write(&first, b"pdf").unwrap();
        let next = unique_download_path(&tmp, "Demo");
        assert_eq!(next, tmp.join("Demo (2).pdf"));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
