/**
 * [INPUT]: depends on state::SipState, subcast_core::{db, llm, ops, picks, settings, vocab}, rss_db, book_db, rusqlite, chrono, serde_json
 * [OUTPUT]: exports record_heartbeat, get_stats_overview, and generate_portrait unifying Podcast/Video, Ebooks, WeRead, Articles, Social, Highlights, and Vocab analytics
 * [POS]: Cross-modal privacy-first Learning Analytics engine in ext/sip-native surpassing SubCast's single-modality stats
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
use crate::state::SipState;
use anyhow::{anyhow, Result};
use chrono::{Datelike, Local, NaiveDate, TimeZone, Timelike};
use rusqlite::params;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use subcast_core::{db, llm, ops, picks, settings, vocab};

fn has_cjk(s: &str) -> bool {
    s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

fn ts_ms_to_local_day_hour(ts: i64) -> Option<(String, usize)> {
    if ts <= 0 {
        return None;
    }
    let ms = if ts < 10_000_000_000 { ts * 1000 } else { ts };
    let dt = Local.timestamp_millis_opt(ms).single()?;
    Some((dt.format("%Y-%m-%d").to_string(), dt.hour() as usize))
}

fn range_days(range: &str) -> i64 {
    match range {
        "week" => 7,
        "month" => 30,
        "year" => 365,
        _ => 3650,
    }
}

fn clip_title(s: &str, max: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max {
        trimmed.to_string()
    } else {
        format!("{}…", trimmed.chars().take(max.saturating_sub(1)).collect::<String>())
    }
}

pub fn record_heartbeat(state: &SipState, payload: &Value) -> Result<Value> {
    let modality = payload
        .get("modality")
        .and_then(Value::as_str)
        .unwrap_or("article")
        .trim();
    let item_id = payload
        .get("itemId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let seconds = payload
        .get("seconds")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        .clamp(0.0, 120.0);
    if item_id.is_empty() || seconds < 1.0 {
        return Ok(json!({ "ok": true, "ignored": true }));
    }

    let source_id = payload
        .get("sourceId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let source_title = payload
        .get("sourceTitle")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let item_title = payload
        .get("itemTitle")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let foreign_flag = payload
        .get("foreign")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| !item_title.is_empty() && !has_cjk(item_title));
    let translated_flag = payload
        .get("translated")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let now = Local::now();
    let day = now.format("%Y-%m-%d").to_string();
    let hour = now.hour() as i64;

    {
        let db = state.rss_db.lock();
        db.conn().execute(
            "INSERT INTO study_pulse(day, hour, modality, item_id, source_id, source_title, item_title, seconds, foreign_flag, translated_flag)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(day, hour, modality, item_id) DO UPDATE SET
               seconds = seconds + excluded.seconds,
               source_title = CASE WHEN excluded.source_title != '' THEN excluded.source_title ELSE study_pulse.source_title END,
               item_title = CASE WHEN excluded.item_title != '' THEN excluded.item_title ELSE study_pulse.item_title END,
               foreign_flag = MAX(foreign_flag, excluded.foreign_flag),
               translated_flag = MAX(translated_flag, excluded.translated_flag)",
            params![
                day,
                hour,
                modality,
                item_id,
                source_id,
                source_title,
                item_title,
                seconds,
                foreign_flag as i64,
                translated_flag as i64,
            ],
        )?;
    }

    // Keep SubCast's native listens table 100% in sync when playing audio/video!
    if modality == "media" {
        let sid = if source_id.is_empty() { "single" } else { source_id };
        let _ = db::log_listen(&state.subcast.db.lock(), item_id, sid, seconds, translated_flag);
    }

    Ok(json!({ "ok": true }))
}

#[derive(Default, Clone)]
struct DayBucket {
    media_sec: f64,
    book_sec: f64,
    article_sec: f64,
    social_sec: f64,
    vocab_sec: f64,
    vocab_reviews: i64,
    vocab_added: i64,
    vocab_words: Vec<String>,
    highlights: i64,
    articles_read: i64,
    social_read: i64,
    items: Vec<(String, String)>, // (kind, title)
}

impl DayBucket {
    fn total_sec(&self) -> f64 {
        self.media_sec + self.book_sec + self.article_sec + self.social_sec + self.vocab_sec
    }

    fn active_points(&self) -> f64 {
        self.total_sec()
            + (self.vocab_reviews as f64) * 20.0
            + (self.vocab_added as f64) * 35.0
            + (self.highlights as f64) * 90.0
            + (self.articles_read as f64) * 120.0
            + (self.social_read as f64) * 30.0
    }

    fn push_item(&mut self, kind: &str, title: &str) {
        let clean = clip_title(title, 36);
        if clean.is_empty() {
            return;
        }
        if !self.items.iter().any(|(k, t)| k == kind && t == &clean) && self.items.len() < 12 {
            self.items.push((kind.to_string(), clean));
        }
    }
}

#[derive(Clone)]
struct SourceAgg {
    id: String,
    item_id: Option<String>,
    kind: String, // "media" | "book" | "article" | "social"
    title: String,
    subtitle: String,
    cover: Option<String>,
    seconds: f64,
    count: usize,
    done: usize,
    months: HashSet<String>,
    first_day: String,
}

fn compute_streaks(active_days: &HashSet<String>, today: NaiveDate) -> (i64, i64) {
    let mut current = 0i64;
    let mut cursor = today;
    for step in 0..3650 {
        let key = cursor.format("%Y-%m-%d").to_string();
        if active_days.contains(&key) {
            current += 1;
        } else if step > 0 {
            break;
        }
        cursor = cursor - chrono::Duration::days(1);
    }

    let mut sorted: Vec<NaiveDate> = active_days
        .iter()
        .filter_map(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        .collect();
    sorted.sort();
    let mut best = 0i64;
    let mut run = 0i64;
    let mut prev: Option<NaiveDate> = None;
    for d in sorted {
        if let Some(p) = prev {
            if d == p + chrono::Duration::days(1) {
                run += 1;
            } else {
                run = 1;
            }
        } else {
            run = 1;
        }
        best = best.max(run);
        prev = Some(d);
    }
    (current, best)
}

pub fn get_stats_overview(state: &SipState, range: &str) -> Result<Value> {
    let today = Local::now().date_naive();
    let days_span = range_days(range);
    let since_date = today - chrono::Duration::days((days_span - 1).max(0));
    let since = since_date.format("%Y-%m-%d").to_string();
    let all_since = (today - chrono::Duration::days(3650)).format("%Y-%m-%d").to_string();

    let mut by_day: BTreeMap<String, DayBucket> = BTreeMap::new();
    let mut hours_total = [0.0f64; 24];
    let mut hours_media = [0.0f64; 24];
    let mut hours_read = [0.0f64; 24];
    let mut weekday_sec = 0.0f64;
    let mut weekend_sec = 0.0f64;
    let mut weekday_days: HashSet<String> = HashSet::new();
    let mut weekend_days: HashSet<String> = HashSet::new();

    let mut media_sec = 0.0f64;
    let mut book_sec = 0.0f64;
    let mut article_sec = 0.0f64;
    let mut social_sec = 0.0f64;
    let mut vocab_sec = 0.0f64;
    let mut foreign_sec = 0.0f64;
    let mut translated_sec = 0.0f64;

    let mut sources: HashMap<String, SourceAgg> = HashMap::new();
    let mut topics: HashMap<String, f64> = HashMap::new();

    // ── 1. SubCast Listening History (all historical + live listens) ──────────
    let listen_rows = db::listens_since(&state.subcast.db.lock(), &all_since).unwrap_or_default();
    let subscribed_shows = db::list_shows(&state.subcast.db.lock()).unwrap_or_default();
    let show_cover_map: HashMap<String, String> = subscribed_shows
        .iter()
        .filter_map(|s| s.cover.as_ref().map(|c| (s.id.clone(), c.clone())))
        .collect();
    let all_picks = picks::all();

    let mut first_show_day: HashMap<String, String> = HashMap::new();
    for r in &listen_rows {
        let day = r["day"].as_str().unwrap_or("").to_string();
        let sid = r["showId"].as_str().unwrap_or("").to_string();
        let secs = r["seconds"].as_f64().unwrap_or(0.0);
        let ep_title = r["episodeTitle"].as_str().unwrap_or("");
        let entry = by_day.entry(day.clone()).or_default();
        entry.media_sec += secs;
        if secs >= 30.0 {
            entry.push_item("media", ep_title);
        }
        first_show_day
            .entry(sid)
            .and_modify(|d| {
                if day < *d {
                    *d = day.clone();
                }
            })
            .or_insert(day);
    }

    struct EpAgg {
        title: String,
        secs: f64,
        duration: f64,
        progress: f64,
        published: i64,
        first_day: String,
    }
    let mut ep_map: HashMap<String, EpAgg> = HashMap::new();
    let mut show_eps: HashMap<String, HashSet<String>> = HashMap::new();
    let mut late_item: Option<(usize, String, String, String)> = None; // (hour, day, title, kind)

    for r in &listen_rows {
        let day = r["day"].as_str().unwrap_or("");
        if day < since.as_str() {
            continue;
        }
        let hour = (r["hour"].as_i64().unwrap_or(0).clamp(0, 23)) as usize;
        let secs = r["seconds"].as_f64().unwrap_or(0.0);
        let translated = r["translated"].as_bool().unwrap_or(false);
        let ep_id = r["episodeId"].as_str().unwrap_or("");
        let show_id = r["showId"].as_str().unwrap_or("");
        let show_title = r["showTitle"].as_str().unwrap_or("");
        let ep_title = r["episodeTitle"].as_str().unwrap_or("");
        let cover = r["cover"].as_str().unwrap_or("");
        let duration = r["duration"].as_f64().unwrap_or(0.0);
        let progress = r["progress"].as_f64().unwrap_or(0.0);
        let published = r["published"].as_i64().unwrap_or(0);

        media_sec += secs;
        hours_total[hour] += secs;
        hours_media[hour] += secs;
        if translated {
            translated_sec += secs;
        }
        if !ep_title.is_empty() && !has_cjk(ep_title) {
            foreign_sec += secs;
        }
        if let Ok(nd) = NaiveDate::parse_from_str(day, "%Y-%m-%d") {
            if matches!(nd.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) {
                weekend_sec += secs;
                weekend_days.insert(day.to_string());
            } else {
                weekday_sec += secs;
                weekday_days.insert(day.to_string());
            }
        }
        if hour <= 4 && secs >= 120.0 {
            let replace = late_item
                .as_ref()
                .map(|(h, d, _, _)| hour > *h || (hour == *h && day > d.as_str()))
                .unwrap_or(true);
            if replace {
                late_item = Some((hour, day.to_string(), ep_title.to_string(), "播客".to_string()));
            }
        }

        let ep_entry = ep_map.entry(ep_id.to_string()).or_insert_with(|| EpAgg {
            title: ep_title.to_string(),
            secs: 0.0,
            duration,
            progress,
            published,
            first_day: day.to_string(),
        });
        ep_entry.secs += secs;
        if day < ep_entry.first_day.as_str() {
            ep_entry.first_day = day.to_string();
        }

        let is_single = show_title.is_empty() || show_id == "single";
        let key = if is_single {
            format!("media:ep:{ep_id}")
        } else {
            format!("media:show:{show_id}")
        };
        show_eps.entry(key.clone()).or_default().insert(ep_id.to_string());
        let resolved_cover = if !cover.is_empty() {
            Some(cover.to_string())
        } else {
            show_cover_map.get(show_id).cloned()
        };
        let s_entry = sources.entry(key).or_insert_with(|| SourceAgg {
            id: if is_single { String::new() } else { show_id.to_string() },
            item_id: if is_single { Some(ep_id.to_string()) } else { None },
            kind: "media".to_string(),
            title: if is_single { ep_title.to_string() } else { show_title.to_string() },
            subtitle: if r["video"].as_bool().unwrap_or(false) {
                "视频频道".to_string()
            } else {
                "播客节目".to_string()
            },
            cover: resolved_cover,
            seconds: 0.0,
            count: 0,
            done: 0,
            months: HashSet::new(),
            first_day: first_show_day
                .get(show_id)
                .cloned()
                .unwrap_or_else(|| day.to_string()),
        });
        s_entry.seconds += secs;
        if day.len() >= 7 {
            s_entry.months.insert(day[..7].to_string());
        }

        // Topic mapping from SubCast curated picks
        let topic = all_picks
            .iter()
            .find(|p| {
                p.title == show_title
                    || p.zh == show_title
                    || (!show_title.is_empty()
                        && p.title
                            .to_lowercase()
                            .starts_with(&show_title.to_lowercase().chars().take(10).collect::<String>()))
            })
            .and_then(|p| p.topics.iter().find(|t| t.as_str() != "乔木精读"))
            .cloned()
            .unwrap_or_else(|| "音视频精选".to_string());
        *topics.entry(topic).or_insert(0.0) += secs;
    }

    let episodes_heard = ep_map.values().filter(|e| e.secs >= 60.0).count();
    let episodes_finished = ep_map
        .values()
        .filter(|e| e.secs >= 60.0 && e.duration > 0.0 && e.progress >= e.duration * 0.9)
        .count();
    for (key, ep_ids) in &show_eps {
        if let Some(src) = sources.get_mut(key) {
            src.count = ep_ids.len();
            src.done = ep_ids
                .iter()
                .filter(|eid| {
                    ep_map
                        .get(*eid)
                        .is_some_and(|e| e.duration > 0.0 && e.progress >= e.duration * 0.9)
                })
                .count();
        }
    }

    // 12-week Ears Growth (foreign listening without Chinese subtitles)
    let monday = today - chrono::Duration::days(today.weekday().num_days_from_monday() as i64);
    let mut ears_weeks = Vec::new();
    for i in (0..12).rev() {
        let start = monday - chrono::Duration::days(i * 7);
        let end = start + chrono::Duration::days(7);
        let s_str = start.format("%Y-%m-%d").to_string();
        let e_str = end.format("%Y-%m-%d").to_string();
        let mut w_total = 0.0f64;
        let mut w_plain = 0.0f64;
        for r in &listen_rows {
            let d = r["day"].as_str().unwrap_or("");
            if d >= s_str.as_str() && d < e_str.as_str() {
                let title = r["episodeTitle"].as_str().unwrap_or("");
                if !title.is_empty() && !has_cjk(title) {
                    let secs = r["seconds"].as_f64().unwrap_or(0.0);
                    w_total += secs;
                    if !r["translated"].as_bool().unwrap_or(false) {
                        w_plain += secs;
                    }
                }
            }
        }
        ears_weeks.push(json!({
            "label": format!("{}/{}", start.month(), start.day()),
            "total": w_total,
            "plain": w_plain,
        }));
    }

    // ── 2. Sip Learning Sessions (book / article / social / vocab heartbeats) ─
    let mut tracked_book_ids: HashSet<String> = HashSet::new();
    {
        let rss_db = state.rss_read();
        if let Ok(mut stmt) = rss_db.conn().prepare(
            "SELECT day, hour, modality, item_id, source_id, source_title, item_title, seconds, foreign_flag
             FROM study_pulse WHERE day >= ?1",
        ) {
            if let Ok(rows) = stmt.query_map(params![all_since], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, f64>(7)?,
                    r.get::<_, i64>(8)? != 0,
                ))
            }) {
                for (day, hour_i, modality, item_id, source_id, source_title, item_title, secs, is_foreign) in
                    rows.flatten()
                {
                    if modality == "media" {
                        // Already accounted via SubCast listens table to avoid double counting!
                        continue;
                    }
                    let b = by_day.entry(day.clone()).or_default();
                    match modality.as_str() {
                        "book" => {
                            b.book_sec += secs;
                            tracked_book_ids.insert(item_id.clone());
                        }
                        "article" => b.article_sec += secs,
                        "social" => b.social_sec += secs,
                        "vocab" => b.vocab_sec += secs,
                        _ => b.article_sec += secs,
                    }
                    if secs >= 20.0 {
                        b.push_item(&modality, if item_title.is_empty() { &source_title } else { &item_title });
                    }
                    if day.as_str() < since.as_str() {
                        continue;
                    }
                    let hour = (hour_i.clamp(0, 23)) as usize;
                    hours_total[hour] += secs;
                    hours_read[hour] += secs;
                    if is_foreign {
                        foreign_sec += secs;
                    }
                    match modality.as_str() {
                        "book" => book_sec += secs,
                        "article" => article_sec += secs,
                        "social" => social_sec += secs,
                        "vocab" => vocab_sec += secs,
                        _ => article_sec += secs,
                    }
                    if let Ok(nd) = NaiveDate::parse_from_str(&day, "%Y-%m-%d") {
                        if matches!(nd.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) {
                            weekend_sec += secs;
                            weekend_days.insert(day.clone());
                        } else {
                            weekday_sec += secs;
                            weekday_days.insert(day.clone());
                        }
                    }
                    let src_key = format!("{modality}:{}", if source_id.is_empty() { &item_id } else { &source_id });
                    let src = sources.entry(src_key).or_insert_with(|| SourceAgg {
                        id: if source_id.is_empty() { item_id.clone() } else { source_id.clone() },
                        item_id: Some(item_id.clone()),
                        kind: modality.clone(),
                        title: if source_title.is_empty() { item_title.clone() } else { source_title.clone() },
                        subtitle: match modality.as_str() {
                            "book" => "电子书".to_string(),
                            "social" => "社交动态".to_string(),
                            "vocab" => "生词复习".to_string(),
                            _ => "文章订阅".to_string(),
                        },
                        cover: None,
                        seconds: 0.0,
                        count: 1,
                        done: 0,
                        months: HashSet::new(),
                        first_day: day.clone(),
                    });
                    src.seconds += secs;
                    if day.len() >= 7 {
                        src.months.insert(day[..7].to_string());
                    }
                    let topic_label = match modality.as_str() {
                        "book" => "深度图书",
                        "social" => "前沿动态",
                        "vocab" => "英语精进",
                        _ => "文章与博客",
                    };
                    *topics.entry(topic_label.to_string()).or_insert(0.0) += secs;
                }
            }
        }
    }

    // ── 3. Books (sip-books.db historical reading_seconds + WeRead books) ─────
    let mut books_active = 0usize;
    let mut books_finished = 0usize;
    let mut weread_books_count = 0usize;
    {
        let books = state.book_db.lock().list_books().unwrap_or_default();
        for bk in books {
            if bk.progress_fraction > 0.02 || bk.reading_seconds > 0 {
                books_active += 1;
            }
            if bk.status == "finished" || bk.progress_fraction >= 0.95 {
                books_finished += 1;
            }
            // Retroactively fold existing book reading_seconds if not already tracked in learning_sessions
            if bk.reading_seconds > 0 && !tracked_book_ids.contains(&bk.id) {
                let (day, hour) = ts_ms_to_local_day_hour(bk.last_read_at.max(bk.added_at))
                    .unwrap_or_else(|| (today.format("%Y-%m-%d").to_string(), 21));
                let secs = bk.reading_seconds as f64;
                let b = by_day.entry(day.clone()).or_default();
                b.book_sec += secs;
                b.push_item("book", &bk.title);
                if day.as_str() >= since.as_str() {
                    book_sec += secs;
                    hours_total[hour] += secs;
                    hours_read[hour] += secs;
                    if !bk.language.is_empty() && bk.language.to_ascii_lowercase().starts_with("en") {
                        foreign_sec += secs;
                    }
                    let cover = bk.cover_path.as_ref().map(|_| state.book_server.cover_url(&bk.id));
                    sources.insert(
                        format!("book:{}", bk.id),
                        SourceAgg {
                            id: bk.id.clone(),
                            item_id: Some(bk.id.clone()),
                            kind: "book".to_string(),
                            title: bk.title.clone(),
                            subtitle: if bk.author.is_empty() {
                                "电子书".to_string()
                            } else {
                                bk.author.clone()
                            },
                            cover,
                            seconds: secs,
                            count: 1,
                            done: if bk.progress_fraction >= 0.95 { 1 } else { 0 },
                            months: [day[..7].to_string()].into_iter().collect(),
                            first_day: day,
                        },
                    );
                    *topics.entry("深度图书".to_string()).or_insert(0.0) += secs;
                }
            }
        }
    }

    // ── 4. Read Articles, Social Posts, Bookmarks, Highlights & WeRead ────────
    let mut articles_read = 0i64;
    let mut social_read = 0i64;
    let bookmarks_count;
    let mut highlights_count = 0i64;
    let mut highlights_by_kind: HashMap<String, i64> = HashMap::new();

    {
        let rss_db = state.rss_read();
        if let Ok(cnt) = rss_db
            .conn()
            .query_row("SELECT COUNT(*) FROM weread_books", [], |r| r.get::<_, i64>(0))
        {
            weread_books_count = cnt as usize;
        }
        bookmarks_count = rss_db
            .conn()
            .query_row("SELECT COUNT(*) FROM bookmarks", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0);

        // Read state history (gives real daily/hourly signal even before heartbeats existed!)
        if let Ok(mut stmt) = rss_db.conn().prepare(
            "SELECT r.read_at, a.id, a.source_id, COALESCE(NULLIF(a.source_name,''), a.source_id), a.origin, a.title, COALESCE(am.reading_minutes, 0)
             FROM read_state r
             JOIN articles a ON a.id = r.article_id
             LEFT JOIN article_meta am ON am.article_id = a.id",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i32>(6)?,
                ))
            }) {
                for (read_at, art_id, src_id, src_name, origin, title, est_mins) in rows.flatten() {
                    let Some((day, hour)) = ts_ms_to_local_day_hour(read_at) else {
                        continue;
                    };
                    let is_social = origin == "social";
                    let est_sec = if is_social {
                        45.0
                    } else if est_mins > 0 {
                        (est_mins as f64).min(15.0) * 60.0
                    } else {
                        180.0
                    };
                    let b = by_day.entry(day.clone()).or_default();
                    if is_social {
                        b.social_read += 1;
                        b.push_item("social", &title);
                    } else {
                        b.articles_read += 1;
                        b.push_item("article", &title);
                    }
                    if day.as_str() < since.as_str() {
                        continue;
                    }
                    if is_social {
                        social_read += 1;
                        if b.social_sec < 1.0 {
                            social_sec += est_sec;
                            hours_total[hour] += est_sec;
                            hours_read[hour] += est_sec;
                        }
                    } else {
                        articles_read += 1;
                        if b.article_sec < 1.0 {
                            article_sec += est_sec;
                            hours_total[hour] += est_sec;
                            hours_read[hour] += est_sec;
                        }
                    }
                    if !title.is_empty() && !has_cjk(&title) {
                        foreign_sec += est_sec * 0.5;
                    }
                    let kind = if is_social { "social" } else { "article" };
                    let skey = format!("{kind}:{src_id}");
                    let src = sources.entry(skey).or_insert_with(|| SourceAgg {
                        id: src_id.clone(),
                        item_id: Some(art_id.clone()),
                        kind: kind.to_string(),
                        title: src_name.clone(),
                        subtitle: if is_social { "社交动态" } else { "文章订阅" }.to_string(),
                        cover: None,
                        seconds: 0.0,
                        count: 0,
                        done: 0,
                        months: HashSet::new(),
                        first_day: day.clone(),
                    });
                    src.count += 1;
                    src.done += 1;
                    if src.seconds < (src.count as f64) * 30.0 {
                        src.seconds += est_sec;
                    }
                    if day.len() >= 7 {
                        src.months.insert(day[..7].to_string());
                    }
                    *topics
                        .entry(if is_social { "前沿动态" } else { "文章与博客" }.to_string())
                        .or_insert(0.0) += est_sec;
                }
            }
        }

        // Highlights across all modalities
        if let Ok(hls) = rss_db.list_highlights(None, None) {
            for h in hls {
                if let Some((day, _)) = ts_ms_to_local_day_hour(h.created_at) {
                    let b = by_day.entry(day.clone()).or_default();
                    b.highlights += 1;
                    b.push_item("highlight", &h.quote_orig);
                    if day.as_str() >= since.as_str() {
                        highlights_count += 1;
                        *highlights_by_kind.entry(h.source_kind.clone()).or_insert(0) += 1;
                    }
                }
            }
        }
    }

    // ── 5. Vocab Book & Spaced Repetition (SubCast LearnStats parity + upgrade) ─
    let mut vocab_total = 0usize;
    let mut vocab_mastered = 0usize;
    let mut vocab_due = 0usize;
    let mut vocab_week_reviews = 0i64;
    let mut vocab_r30 = 0i64;
    let mut vocab_a30 = 0i64;
    let mut vocab_active_days: HashSet<String> = HashSet::new();

    if let Ok(vbook) = vocab::load_book(&state.subcast) {
        let now_ms = chrono::Utc::now().timestamp_millis();
        vocab_total = vbook.words.len();
        vocab_mastered = vbook.words.values().filter(|w| vocab::is_mastered(w)).count();
        vocab_due = vocab::review_queue(&vbook, 200, now_ms).len();

        let day7 = (today - chrono::Duration::days(6)).format("%Y-%m-%d").to_string();
        let day30 = (today - chrono::Duration::days(29)).format("%Y-%m-%d").to_string();

        for (day, log) in &vbook.log {
            let r = log.r as i64;
            let a = log.a as i64;
            if r > 0 {
                vocab_active_days.insert(day.clone());
                let b = by_day.entry(day.clone()).or_default();
                b.vocab_reviews += r;
                b.vocab_sec += (r as f64) * 18.0;
                for wid in &log.ids {
                    if !b.vocab_words.contains(wid) && b.vocab_words.len() < 20 {
                        b.vocab_words.push(wid.clone());
                    }
                }
                if day.as_str() >= since.as_str() {
                    vocab_sec += (r as f64) * 18.0;
                }
            }
            if day.as_str() >= day7.as_str() {
                vocab_week_reviews += r;
            }
            if day.as_str() >= day30.as_str() {
                vocab_r30 += r;
                vocab_a30 += a;
            }
        }
        for w in vbook.words.values() {
            if let Some((day, _)) = ts_ms_to_local_day_hour(w.added) {
                vocab_active_days.insert(day.clone());
                let b = by_day.entry(day).or_default();
                b.vocab_added += 1;
                if !b.vocab_words.contains(&w.id) && b.vocab_words.len() < 20 {
                    b.vocab_words.push(w.id.clone());
                }
            }
        }
    }
    let vocab_retention: Option<i64> = if vocab_r30 >= 10 {
        Some((((1.0 - (vocab_a30 as f64 / vocab_r30 as f64)) * 100.0).round() as i64).clamp(0, 100))
    } else {
        None
    };
    let (vocab_streak, _) = compute_streaks(&vocab_active_days, today);

    // ── 6. Synthesize Streaks, Clock Peak, Top Sources, Topics, Facts, Heatmap ─
    let active_days_set: HashSet<String> = by_day
        .iter()
        .filter(|(_, b)| b.active_points() >= 180.0) // >= 3 min equivalent study
        .map(|(d, _)| d.clone())
        .collect();
    let (streak_current, streak_best) = compute_streaks(&active_days_set, today);

    let total_sec = media_sec + book_sec + article_sec + social_sec + vocab_sec;
    let mut peak_hour = 21usize;
    let mut peak_sum = -1.0f64;
    for h in 0..24 {
        let sum = hours_total[h] + hours_total[(h + 1) % 24] + hours_total[(h + 2) % 24];
        if sum > peak_sum {
            peak_sum = sum;
            peak_hour = h;
        }
    }

    let mut top_sources: Vec<SourceAgg> = sources.into_values().filter(|s| s.seconds >= 30.0).collect();
    top_sources.sort_by(|a, b| b.seconds.partial_cmp(&a.seconds).unwrap_or(std::cmp::Ordering::Equal));
    top_sources.truncate(8);

    let recent_cutoff = (today - chrono::Duration::days(14)).format("%Y-%m-%d").to_string();
    let top_sources_json: Vec<Value> = top_sources
        .iter()
        .map(|s| {
            let badge = if s.months.len() >= 3 {
                "老朋友"
            } else if s.first_day >= recent_cutoff && !s.id.is_empty() {
                "新欢"
            } else {
                ""
            };
            json!({
                "id": s.id,
                "itemId": s.item_id,
                "kind": s.kind,
                "title": s.title,
                "subtitle": s.subtitle,
                "cover": s.cover,
                "seconds": s.seconds,
                "count": s.count,
                "done": s.done,
                "badge": badge,
            })
        })
        .collect();

    let mut topic_list: Vec<(String, f64)> = topics.into_iter().filter(|(_, v)| *v > 0.0).collect();
    topic_list.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    topic_list.truncate(7);
    let topic_total: f64 = topic_list.iter().map(|(_, v)| *v).sum::<f64>().max(1.0);
    let topics_json: Vec<Value> = topic_list
        .into_iter()
        .map(|(name, secs)| {
            json!({
                "name": name,
                "seconds": secs,
                "pct": ((secs / topic_total) * 100.0).round() as i64,
            })
        })
        .collect();

    // Small cross-modal discoveries ("碎片时光里的小发现")
    let mut facts: Vec<Value> = Vec::new();
    if let Some((best_day, best_bucket)) = by_day
        .iter()
        .filter(|(d, _)| d.as_str() >= since.as_str())
        .max_by(|a, b| {
            a.1.total_sec()
                .partial_cmp(&b.1.total_sec())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    {
        if best_bucket.total_sec() >= 900.0 {
            facts.push(json!({
                "big": format_span_zh(best_bucket.total_sec()),
                "tag": "专注峰值",
                "line": format!("{} 是这段时间你最沉浸的一天，留下了 {} 条学习足迹。", format_day_zh(best_day), best_bucket.items.len().max(1)),
            }));
        }
    }
    if let Some((hr, day, title, kind)) = late_item {
        facts.push(json!({
            "big": format!("{:02}:00", hr),
            "tag": "深夜陪伴",
            "line": format!("{} 凌晨，你还在听{}《{}》。", format_day_zh(&day), kind, clip_title(&title, 26)),
        }));
    }
    if let Some(again) = ep_map
        .values()
        .filter(|e| e.duration > 600.0 && e.secs > e.duration * 1.4)
        .max_by(|a, b| {
            (a.secs / a.duration)
                .partial_cmp(&(b.secs / b.duration))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    {
        let mult = ((again.secs / again.duration) * 10.0).round() / 10.0;
        facts.push(json!({
            "big": format!("{mult} 遍"),
            "tag": "反复回味",
            "line": format!("《{}》你听了不止一遍。值得反复听的，往往真的打动了你。", clip_title(&again.title, 26)),
        }));
    }
    let fresh_count = ep_map
        .values()
        .filter(|e| {
            e.duration > 0.0
                && e.progress >= e.duration * 0.9
                && e.published > 0
                && NaiveDate::parse_from_str(&e.first_day, "%Y-%m-%d")
                    .ok()
                    .and_then(|d| d.and_hms_opt(0, 0, 0))
                    .is_some_and(|dt| {
                        let first_ms = dt.and_utc().timestamp_millis();
                        let pub_ms = if e.published < 10_000_000_000 {
                            e.published * 1000
                        } else {
                            e.published
                        };
                        first_ms >= pub_ms && first_ms - pub_ms < 2 * 86_400_000
                    })
        })
        .count();
    if fresh_count >= 2 {
        facts.push(json!({
            "big": format!("{fresh_count} 集"),
            "tag": "最早听众",
            "line": format!("新一期节目刚上线两天内你就听完了 {fresh_count} 集，你是这些节目最早的听众之一。"),
        }));
    }
    if highlights_count >= 3 {
        let top_kind = highlights_by_kind
            .iter()
            .max_by_key(|(_, c)| *c)
            .map(|(k, _)| match k.as_str() {
                "book" => "电子书",
                "weread" => "微信读书",
                "media" => "播客视频",
                "social" => "社交动态",
                "obsidian" => "本地笔记",
                _ => "深度文章",
            })
            .unwrap_or("阅读");
        facts.push(json!({
            "big": format!("{highlights_count} 条"),
            "tag": "金句沉淀",
            "line": format!("累计收下 {highlights_count} 条金句与划线，其中来自「{top_kind}」的灵感最多。"),
        }));
    }
    if let Some(ret) = vocab_retention {
        facts.push(json!({
            "big": format!("{ret}%"),
            "tag": "词汇留存",
            "line": format!("近 30 天生词复习记住率达到 {ret}%，已牢固掌握 {vocab_mastered} 个词。"),
        }));
    }
    if streak_best >= 3 {
        facts.push(json!({
            "big": format!("{streak_best} 天"),
            "tag": "最长连击",
            "line": format!("你最长连续 {streak_best} 天都在{}里保持了每日输入或复盘。", crate::brand::APP_NAME_ZH),
        }));
    }
    facts.truncate(4);

    // 52-week unified heatmap (all 365+ days up to today, Monday aligned)
    let start_hm = {
        let s = today - chrono::Duration::days(364);
        s - chrono::Duration::days(s.weekday().num_days_from_monday() as i64)
    };
    let mut heatmap = Vec::new();
    let mut cur = start_hm;
    while cur <= today || cur.weekday() != chrono::Weekday::Mon {
        let key = cur.format("%Y-%m-%d").to_string();
        let future = cur > today;
        if let Some(b) = by_day.get(&key) {
            let items_json: Vec<Value> = b
                .items
                .iter()
                .map(|(k, t)| json!({ "kind": k, "title": t }))
                .collect();
            heatmap.push(json!({
                "day": key,
                "future": future,
                "totalSec": b.total_sec(),
                "mediaSec": b.media_sec,
                "bookSec": b.book_sec,
                "articleSec": b.article_sec,
                "socialSec": b.social_sec,
                "vocabReviews": b.vocab_reviews,
                "vocabAdded": b.vocab_added,
                "vocabWords": b.vocab_words,
                "highlights": b.highlights,
                "articlesRead": b.articles_read,
                "socialRead": b.social_read,
                "score": b.active_points(),
                "items": items_json,
            }));
        } else {
            heatmap.push(json!({
                "day": key,
                "future": future,
                "totalSec": 0.0,
                "mediaSec": 0.0,
                "bookSec": 0.0,
                "articleSec": 0.0,
                "socialSec": 0.0,
                "vocabReviews": 0,
                "vocabAdded": 0,
                "vocabWords": [],
                "highlights": 0,
                "articlesRead": 0,
                "socialRead": 0,
                "score": 0.0,
                "items": [],
            }));
        }
        cur = cur + chrono::Duration::days(1);
        if heatmap.len() > 380 {
            break;
        }
    }

    let modal_total = total_sec.max(1.0);
    let modalities = json!([
        { "id": "media", "label": "播客与视频", "seconds": media_sec, "count": episodes_heard, "pct": ((media_sec / modal_total) * 100.0).round() as i64 },
        { "id": "book", "label": "电子书阅读", "seconds": book_sec, "count": books_active, "pct": ((book_sec / modal_total) * 100.0).round() as i64 },
        { "id": "article", "label": "文章与博客", "seconds": article_sec, "count": articles_read, "pct": ((article_sec / modal_total) * 100.0).round() as i64 },
        { "id": "social", "label": "X 与微博动态", "seconds": social_sec, "count": social_read, "pct": ((social_sec / modal_total) * 100.0).round() as i64 },
        { "id": "vocab", "label": "生词与复习", "seconds": vocab_sec, "count": vocab_week_reviews, "pct": ((vocab_sec / modal_total) * 100.0).round() as i64 },
    ]);

    let estimated_foreign_words = ((foreign_sec / 60.0) * 150.0).round() as i64;
    let total_hours = (total_sec / 3600.0).max(0.1);
    let output_per_hour = (((highlights_count as f64 + vocab_total.min(50) as f64 * 0.2) / total_hours) * 10.0).round() / 10.0;

    let cached_portrait = state
        .rss_db
        .lock()
        .get_kv(&format!("stats_portrait:{range}"))
        .filter(|s| !s.trim().is_empty());

    let has_any_data = total_sec >= 10.0
        || articles_read > 0
        || social_read > 0
        || highlights_count > 0
        || vocab_total > 0
        || books_active > 0
        || weread_books_count > 0;

    let weekday_avg = if weekday_days.is_empty() { 0.0 } else { weekday_sec / weekday_days.len() as f64 };
    let weekend_avg = if weekend_days.is_empty() { 0.0 } else { weekend_sec / weekend_days.len() as f64 };

    Ok(json!({
        "range": range,
        "hasAnyData": has_any_data,
        "totals": {
            "totalSeconds": total_sec,
            "mediaSeconds": media_sec,
            "bookSeconds": book_sec,
            "articleSeconds": article_sec,
            "socialSeconds": social_sec,
            "vocabSeconds": vocab_sec,
            "foreignSeconds": foreign_sec,
            "translatedSeconds": translated_sec,
            "episodesHeard": episodes_heard,
            "episodesFinished": episodes_finished,
            "booksActive": books_active,
            "booksFinished": books_finished,
            "wereadBooks": weread_books_count,
            "articlesRead": articles_read,
            "socialRead": social_read,
            "bookmarks": bookmarks_count,
            "highlights": highlights_count,
            "estimatedForeignWords": estimated_foreign_words,
            "outputPerHour": output_per_hour,
        },
        "streak": {
            "current": streak_current,
            "best": streak_best,
            "vocab": vocab_streak,
            "activeDays": active_days_set.len(),
        },
        "modalities": modalities,
        "topSources": top_sources_json,
        "clock": {
            "hours": hours_total,
            "mediaHours": hours_media,
            "readHours": hours_read,
            "peakHour": peak_hour,
            "weekdayAvg": weekday_avg,
            "weekendAvg": weekend_avg,
        },
        "facts": facts,
        "topics": topics_json,
        "earsWeeks": ears_weeks,
        "vocab": {
            "total": vocab_total,
            "mastered": vocab_mastered,
            "due": vocab_due,
            "streak": vocab_streak,
            "weekReviews": vocab_week_reviews,
            "retention": vocab_retention,
        },
        "heatmap": heatmap,
        "portrait": cached_portrait,
    }))
}

pub async fn generate_portrait(
    state: &SipState,
    range: &str,
    stream_key: Option<&str>,
) -> Result<Value> {
    let overview = get_stats_overview(state, range)?;
    let resolved = settings::resolve_guide_provider(&state.subcast, None, None)
        .ok()
        .filter(settings::provider_ready)
        .or_else(|| {
            settings::resolve_chat_provider(&state.subcast, None, None)
                .ok()
                .filter(settings::provider_ready)
        })
        .ok_or_else(|| anyhow!("请先在「设置 → AI 模型与本机工具」配置模型 API Key 后再生成跨模态学习画像"))?;

    let range_label = match range {
        "week" => "近 7 天",
        "month" => "近 30 天",
        "year" => "近一年",
        _ => "全部时间",
    };
    let totals = &overview["totals"];
    let top_str: String = overview["topSources"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .take(8)
                .map(|s| {
                    format!(
                        "{}（{}，{}分钟）",
                        s["title"].as_str().unwrap_or(""),
                        s["subtitle"].as_str().unwrap_or(""),
                        (s["seconds"].as_f64().unwrap_or(0.0) / 60.0).round() as i64
                    )
                })
                .collect::<Vec<_>>()
                .join("；")
        })
        .unwrap_or_default();

    let brief = format!(
        "时间范围：{range_label}\n总沉浸时长：{} 分钟（播客视频 {} 分、电子书 {} 分、文章 {} 分、动态 {} 分、生词 {} 分）\n连续学习：当前 {} 天（最长 {} 天）\n单集听过：{} 集（听完 {} 集）｜读过文章：{} 篇｜浏览动态：{} 条｜在读书籍：{} 本｜沉淀金句：{} 条｜生词本：{} 词（已掌握 {} 词）\n高峰学习时段：{}:00–{}:00\n最投入的内容来源：{}",
        (totals["totalSeconds"].as_f64().unwrap_or(0.0) / 60.0).round() as i64,
        (totals["mediaSeconds"].as_f64().unwrap_or(0.0) / 60.0).round() as i64,
        (totals["bookSeconds"].as_f64().unwrap_or(0.0) / 60.0).round() as i64,
        (totals["articleSeconds"].as_f64().unwrap_or(0.0) / 60.0).round() as i64,
        (totals["socialSeconds"].as_f64().unwrap_or(0.0) / 60.0).round() as i64,
        (totals["vocabSeconds"].as_f64().unwrap_or(0.0) / 60.0).round() as i64,
        overview["streak"]["current"].as_i64().unwrap_or(0),
        overview["streak"]["best"].as_i64().unwrap_or(0),
        totals["episodesHeard"].as_i64().unwrap_or(0),
        totals["episodesFinished"].as_i64().unwrap_or(0),
        totals["articlesRead"].as_i64().unwrap_or(0),
        totals["socialRead"].as_i64().unwrap_or(0),
        totals["booksActive"].as_i64().unwrap_or(0),
        totals["highlights"].as_i64().unwrap_or(0),
        overview["vocab"]["total"].as_i64().unwrap_or(0),
        overview["vocab"]["mastered"].as_i64().unwrap_or(0),
        overview["clock"]["peakHour"].as_i64().unwrap_or(21),
        (overview["clock"]["peakHour"].as_i64().unwrap_or(21) + 3) % 24,
        top_str
    );

    let system = format!(
        "你是一位细腻、克制又严谨的私人书房编辑。根据用户在 {}里的跨模态学习数据（播客/视频、电子书、文章、社交动态、金句、生词）写一段中文学习画像。只依据给出的数据，绝不编造未出现的书名、节目或事实。格式严格为：第一行是一个 4–8 字的称号（加粗）；第二行是 3 个兴趣/习惯标签，用「·」分隔；第三段是一段 90–150 字的温润画像，有文学感但每句都能在数据里找到依据；最后一行以「下一步：」开头，给出一个结合他现有输入结构的可执行建议。不要使用任何 Markdown # 标题符号。",
        crate::brand::APP_NAME_ZH
    );
    let sink = state.stream_sink(stream_key);
    let req_id = format!("stats-portrait:{}", chrono::Utc::now().timestamp_millis());
    let res = ops::llm_chat(
        &state.subcast,
        &req_id,
        &resolved.provider,
        &system,
        &[llm::Message {
            role: "user".to_string(),
            content: brief,
        }],
        Some(1200),
        None,
        None,
        &sink,
    )
    .await;
    if let Some(k) = stream_key {
        state.clear_stream(k);
    }
    let text = res?.trim().to_string();
    if text.is_empty() {
        return Err(anyhow!("模型没有返回内容，请重试"));
    }
    let _ = state
        .rss_db
        .lock()
        .set_kv(&format!("stats_portrait:{range}"), &text);
    Ok(json!({ "text": text, "model": resolved.provider.model }))
}

fn format_span_zh(secs: f64) -> String {
    let m = (secs / 60.0).round() as i64;
    if secs < 60.0 {
        format!("{} 秒", secs.round() as i64)
    } else if m < 60 {
        format!("{m} 分钟")
    } else {
        let h = m / 60;
        let rem = m % 60;
        if rem > 0 {
            format!("{h} 小时 {rem} 分")
        } else {
            format!("{h} 小时")
        }
    }
}

fn format_day_zh(day: &str) -> String {
    if let Ok(nd) = NaiveDate::parse_from_str(day, "%Y-%m-%d") {
        format!("{} 月 {} 日", nd.month(), nd.day())
    } else {
        day.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streak_counts_consecutive_days_with_open_today() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        let set: HashSet<String> = ["2026-12-10", "2026-12-11", "2026-12-12"]
            .into_iter()
            .map(String::from)
            .collect();
        let (cur, best) = compute_streaks(&set, today);
        assert_eq!(cur, 3);
        assert_eq!(best, 3);
    }

    #[test]
    fn streak_tracks_historical_best_separately() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        let set: HashSet<String> = [
            "2026-11-01",
            "2026-11-02",
            "2026-11-03",
            "2026-11-04",
            "2026-11-05",
            "2026-12-13",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let (cur, best) = compute_streaks(&set, today);
        assert_eq!(cur, 1);
        assert_eq!(best, 5);
    }
}
