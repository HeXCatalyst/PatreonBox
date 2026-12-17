use std::path::PathBuf;

/// 派生 asset 的缩略图路径。非图像 asset 返回 None（本约定只覆盖图像；
/// 视频用 <video> poster，音频无缩略图）。
///
/// 约定（见 spec D3）：`images/{creator}/high_res/{file}` →
/// `images/{creator}/thumb/{stem}.webp`，{stem} 是原文件名去掉扩展名。
/// 缩略图位于与 high_res/ 同级的 thumb/ 子目录，确保两者一起迁移、一起删除。
pub fn thumb_path(images_dir: &std::path::Path, local_path: &str) -> Option<PathBuf> {
    let rel = local_path.strip_prefix("images/")?;
    let mut parts = rel.split('/');
    let (creator, folder, file) = (parts.next()?, parts.next()?, parts.next()?);
    if folder != "high_res" || parts.next().is_some() { return None; }
    let (stem, ext) = file.rsplit_once('.')?;
    if !is_image_ext(ext) { return None; }
    super::file_ops::checked_media_path(images_dir, rel).ok()?;
    let thumb = format!("{creator}/thumb/{stem}.webp");
    super::file_ops::checked_media_path(images_dir, &thumb).ok()
}

/// 缩略图系统处理的图像扩展名判断。需与 `mediaKindOf`（src/lib/media.ts）
/// 的 IMAGE_RE 和 `derive_media_type`（src-tauri/src/commands/scraping.rs）保持同步。
pub fn is_image_filename(file_name: &str) -> bool {
    file_name.rsplit_once('.').map(|(_, e)| is_image_ext(e)).unwrap_or(false)
}

fn is_image_ext(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp")
}

use image::imageops::FilterType;
use image::GenericImageView;

/// 缩略图边长。单级（见 spec D2）：覆盖 80–400 CSS px 网格 cell 区间；
/// 更大的原图在 lightbox（走 high_res 路径）里更清晰。
const THUMB_SIZE: u32 = 512;

/// 解码 `src`，居中裁切为正方形，resize 到 512×512，编码 WebP q80，写入 `dst`。
/// 自动创建父目录。错误返回（不 panic），调用方可记日志后继续——缩略图失败
/// 永不阻塞下载或网格（前端回退到原图）。
pub fn generate_thumb(src: &std::path::Path, dst: &std::path::Path) -> Result<(), String> {
    let img = image::open(src).map_err(|e| format!("decode {}: {}", src.display(), e))?;
    let (w, h) = img.dimensions();
    // 居中裁切到较小边（正方形 cover，对应 aspectRatio:1 + object-cover 的网格 cell）
    let side = w.min(h);
    let x = (w - side) / 2;
    let y = (h - side) / 2;
    let cropped = img.crop_imm(x, y, side, side);
    // Triangle (bilinear) filter: at 512px the quality difference vs Lanczos3 is
    // invisible, but the resize is 2-4× faster — critical for the first-launch
    // backfill of thousands of images (P1-6). Lanczos3's sharper edges matter
    // for full-res viewing, not for 80-400px grid cells.
    let resized = cropped.resize_exact(THUMB_SIZE, THUMB_SIZE, FilterType::Triangle);
    // 创建 thumb/ 目录，首次为新建的 creator 目录创建
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {}", parent.display(), e))?;
    }
    // 先写临时文件再 rename，避免编码中途崩溃留下半截 .webp 被懒加载误当真缩略图
    let mut tmp = tempfile::Builder::new().suffix(".webp.tmp")
        .tempfile_in(dst.parent().ok_or("Invalid thumbnail directory")?)
        .map_err(|e| e.to_string())?;
    // 用 webp crate 做有损 q80 编码。`image` 自带的 WebP 编码器仅支持无损
    // （image-webp encoder.rs:12），无法满足 spec D1 的有损 q80 存储预期。
    let bytes = webp::Encoder::from_image(&resized)
        .map_err(|e| format!("encode {}: {}", dst.display(), e))?
        .encode(80.0);
    std::io::Write::write_all(&mut tmp, &bytes).map_err(|e| e.to_string())?;
    tmp.persist(dst).map_err(|e| e.error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnail_paths_stay_in_the_media_library() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for invalid in [
            "images/../high_res/sample.jpg", "images//high_res/sample.jpg",
            "images/c/high_res/sample.jpg/child", "images/c/high_res/..\\x.jpg",
        ] {
            assert_eq!(thumb_path(root, invalid), None);
        }
        #[cfg(unix)]
        {
            std::fs::create_dir(root.join("c")).unwrap();
            std::os::unix::fs::symlink(root, root.join("c/thumb")).unwrap();
            assert_eq!(thumb_path(root, "images/c/high_res/sample.jpg"), None);
        }
    }

    #[test]
    fn thumb_path_png() {
        let dir = PathBuf::from("/imgs");
        let got = thumb_path(&dir, "images/abc/high_res/sample_001.png");
        assert_eq!(got, Some(PathBuf::from("/imgs/abc/thumb/sample_001.webp")));
    }

    #[test]
    fn thumb_path_jpeg() {
        let dir = PathBuf::from("/imgs");
        let got = thumb_path(&dir, "images/abc/high_res/pic.JPEG");
        assert_eq!(got, Some(PathBuf::from("/imgs/abc/thumb/pic.webp")));
    }

    #[test]
    fn thumb_path_webp_source() {
        // .webp 原图是合法图像源；缩略图同样是 .webp
        let dir = PathBuf::from("/imgs");
        let got = thumb_path(&dir, "images/abc/high_res/foo.webp");
        assert_eq!(got, Some(PathBuf::from("/imgs/abc/thumb/foo.webp")));
    }

    #[test]
    fn thumb_path_strips_images_prefix() {
        // 镜像 asset_full_path：去掉 "images/" 前缀，images_dir 是根
        let dir = PathBuf::from("/imgs");
        let got = thumb_path(&dir, "images/abc/high_res/x.png").unwrap();
        assert!(got.starts_with("/imgs/abc/thumb/"));
        assert!(!got.starts_with("/imgs/images/")); // 不会出现 images/images/
    }

    #[test]
    fn thumb_path_rejects_non_image() {
        let dir = PathBuf::from("/imgs");
        assert_eq!(thumb_path(&dir, "images/abc/high_res/clip.mp4"), None);
        assert_eq!(thumb_path(&dir, "images/abc/high_res/song.mp3"), None);
        assert_eq!(thumb_path(&dir, "images/abc/high_res/noext"), None);
    }

    #[test]
    fn thumb_path_rejects_wrong_layout() {
        let dir = PathBuf::from("/imgs");
        // 不在 high_res/ 下
        assert_eq!(thumb_path(&dir, "images/abc/low_res/x.png"), None);
        // 缺 creator 段
        assert_eq!(thumb_path(&dir, "images/high_res/x.png"), None);
        // 无 images/ 前缀
        assert_eq!(thumb_path(&dir, "abc/high_res/x.png"), None);
    }

    #[test]
    fn is_image_filename_cases() {
        assert!(is_image_filename("a.png"));
        assert!(is_image_filename("A.PNG"));
        assert!(is_image_filename("foo.bar.JPEG"));
        assert!(!is_image_filename("foo.mp4"));
        assert!(!is_image_filename("noext"));
    }

    use std::io::Write;
    use image::{ImageBuffer, Rgba, GenericImageView};

    fn make_test_png(path: &std::path::Path, w: u32, h: u32) {
        // 纯红 255,0,0,255 图像，指定尺寸
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(w, h, |_, _| Rgba([255, 0, 0, 255]));
        img.save(path).unwrap();
    }

    #[test]
    fn generate_thumb_creates_512_webp() {
        let tmp = std::env::temp_dir().join(format!("thumb_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let src = tmp.join("orig.png");
        let dst = tmp.join("thumb").join("orig.webp"); // thumb/ 子目录还不存在
        make_test_png(&src, 1000, 800);
        assert!(!dst.exists());

        generate_thumb(&src, &dst).expect("生成应成功");

        assert!(dst.exists(), "缩略图文件应被创建");
        // 重新解码验证是合法的 512x512 图像
        let decoded = image::open(&dst).expect("缩略图应是合法图像");
        assert_eq!(decoded.dimensions(), (512, 512));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn generate_thumb_is_idempotent() {
        let tmp = std::env::temp_dir().join(format!("thumb_idem_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let src = tmp.join("orig.png");
        let dst = tmp.join("out.webp");
        make_test_png(&src, 600, 400);

        generate_thumb(&src, &dst).unwrap();
        let size1 = std::fs::metadata(&dst).unwrap().len();
        generate_thumb(&src, &dst).unwrap(); // 覆盖
        let size2 = std::fs::metadata(&dst).unwrap().len();
        assert_eq!(size1, size2, "第二次调用产出相同字节");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn generate_thumb_center_crops_non_square() {
        // 800x200 源 → 200x200 居中裁切 → 放大到 512x512。验证输出是正方形 512 且为合法 webp
        let tmp = std::env::temp_dir().join(format!("thumb_crop_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let src = tmp.join("wide.png");
        let dst = tmp.join("out.webp");
        make_test_png(&src, 800, 200);

        generate_thumb(&src, &dst).unwrap();
        let decoded = image::open(&dst).unwrap();
        assert_eq!(decoded.dimensions(), (512, 512));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn generate_thumb_corrupt_source_returns_err() {
        let tmp = std::env::temp_dir().join(format!("thumb_bad_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let src = tmp.join("bad.png");
        let dst = tmp.join("out.webp");
        let mut f = std::fs::File::create(&src).unwrap();
        f.write_all(b"not a png").unwrap();

        let res = generate_thumb(&src, &dst);
        assert!(res.is_err(), "损坏源必须返回错误，不能 panic");
        assert!(!dst.exists(), "失败时无半成品输出");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn in_flight_claim_dedupes_and_guard_releases() {
        let key = "images/example-creator/high_res/a.png";
        let other = "images/example-creator/high_res/b.png";

        // 首次认领成功，第二次同 key 失败（并发请求合并），异 key 不受影响。
        assert!(claim_in_flight(key), "首次认领应成功");
        assert!(!claim_in_flight(key), "同 asset 的第二次认领应被拒绝");
        assert!(claim_in_flight(other), "不同 asset 互不影响");

        // 守卫析构即释放——覆盖提前返回与 future 被丢弃两条路径。
        drop(InFlightGuard(key.to_string()));
        assert!(claim_in_flight(key), "释放后应可重新认领");
        assert!(!claim_in_flight(other), "另一个 key 仍在飞行中");

        // 清掉本测试留下的认领，避免污染同进程内的其他用例。
        drop(InFlightGuard(key.to_string()));
        drop(InFlightGuard(other.to_string()));
    }
}

use tauri::{AppHandle, Emitter};
use super::file_ops::images_dir;

/// Assets whose thumbnail is being generated right now (P2-4), keyed by
/// `local_path`. A media wall that finds `thumb/` missing fires one invoke per
/// cell — several of which can name the *same* asset (media grid + filmstrip +
/// lightbox) — and every request used to start its own decode of the same file.
static IN_FLIGHT: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
    std::sync::OnceLock::new();

fn in_flight() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    IN_FLIGHT.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

/// Caps how many thumbnails decode at once. 100+ concurrent `image::open` +
/// resize calls saturate every core (and thrash a spinning disk) for no extra
/// throughput; 4 matches the rayon width the backfill already uses.
static THUMB_PERMITS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

/// Claims `key` for the calling request. `false` means another request is
/// already generating this exact thumbnail.
fn claim_in_flight(key: &str) -> bool {
    in_flight().lock().unwrap_or_else(|e| e.into_inner()).insert(key.to_string())
}

/// Releases a claim on drop, so an early return — or the whole command future
/// being dropped mid-flight (window closed while the wall loads) — can't wedge
/// that asset's thumbnail forever.
struct InFlightGuard(String);
impl Drop for InFlightGuard {
    fn drop(&mut self) {
        in_flight().lock().unwrap_or_else(|e| e.into_inner()).remove(&self.0);
    }
}

/// 返回缩略图的 local_path 风格字符串（即带 `images/` 前缀，与 DB 存原图一致），
/// 文件不存在时生成。非图像 asset 返回 `Ok(None)`——前端据此跳到原图。
///
/// 幂等：缩略图已存在则不做任何工作。生成失败返回 Err，前端回退原图，
/// 而非在缺失文件上空转。
///
/// P2-4: 同一 asset 的并发请求合并——第二个请求立即得到 `Ok(None)`（前端渲染
/// 原图），不再排队做重复解码；下次挂载时缩略图已就位，自然命中幂等快路径。
#[tauri::command]
pub async fn ensure_thumbnail(app: AppHandle, local_path: String) -> Result<Option<String>, String> {
    super::image_migration::check_not_migrating(&app)?;
    // 非图像 asset 直接拒绝：视频/音频无缩略图。这条快路径留在异步体内，
    // 避免为非图像 asset 白白调度一次 spawn_blocking。
    let file_name = local_path.rsplit('/').next().unwrap_or("");
    if !is_image_filename(file_name) {
        return Ok(None);
    }

    // 去重：认领失败说明已有同 asset 的请求在做同样的事。
    if !claim_in_flight(&local_path) {
        return Ok(None);
    }
    // 认领后即挂上守卫：任何返回路径（含 future 被丢弃）都会释放。
    let _guard = InFlightGuard(local_path.clone());

    // 限流：排队等许可期间 key 已认领，因此后续同 asset 请求仍会被去重。
    let _permit = match THUMB_PERMITS.acquire().await {
        Ok(p) => p,
        Err(_) => return Err("缩略图并发许可已关闭".into()),
    };

    // decode + Lanczos3 resize + WebP encode (10–50ms+, 更久 on 大图) 不能在
    // 主线程上跑：MediaView 懒回退每张图触发一次，逐张冻结 UI。挪到 blocking
    // 线程（与下载完成时的主动生成同一模式，见 download_manager.rs 的 spawn_blocking）。
    tauri::async_runtime::spawn_blocking(move || {
        let _writer = super::library::mutate(&app)?;
        let images_root = images_dir(&app)?;
        let thumb = thumb_path(&images_root, &local_path)
            .ok_or_else(|| format!("无法派生缩略图路径: {}", local_path))?;
        if !thumb.exists() {
            // 从同一 local_path 派生原图路径
            let rel = local_path.strip_prefix("images/").unwrap_or(&local_path);
            let src = images_root.join(rel);
            if !src.exists() {
                return Err(format!("原图未找到: {}", src.display()));
            }
            generate_thumb(&src, &thumb)?;
        }
        // 返回 local_path 风格字符串，前端可直接喂给 buildAssetUrl
        // 重建：images/{creator}/thumb/{stem}.webp
        let rel = thumb.strip_prefix(&images_root)
            .map_err(|e| format!("缩略图不在 images_dir 下: {}", e))?;
        Ok(Some(format!("images/{}", rel.to_string_lossy())))
    })
    .await
    .map_err(|e| format!("ensure thumbnail task failed: {}", e))?
}

use super::util::open_db;

/// 遍历每个已下载的图像 asset，缺失则生成缩略图。跑在后台线程（沿用
/// image_migration 的 spawn 模式）；发送 `thumbnail-backfill-progress` 事件，
///     带字段 `{done, total, failed}`。可重跑——已存在的缩略图跳过。失败计数并发送，
/// 永不中止运行（单个损坏文件不应阻塞整个库的回填）。
///
/// P1-6: 使用 rayon 并行生成（4 线程有界并发，避免 HDD 磁头过载）+ Triangle 滤波器
/// （见 generate_thumb），相比串行 + Lanczos3 速度提升 4-8×。
/// Marked with Tauri's `async` command flag so the migration check + thread spawn
/// don't run inline on the main thread; the backfill itself already runs on its
/// own spawned thread. (On a non-async fn that flag routes the body to
/// `sync_threadpool`, with no signature change.)
#[tauri::command(async)]
pub fn backfill_thumbnails(app: AppHandle) -> Result<(), String> {
    super::image_migration::check_not_migrating(&app)?;
    let app2 = app.clone();
    std::thread::spawn(move || {
        let conn = match open_db(&app2) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("ERROR: backfill_thumbnails open_db: {}", e);
                let _ = app2.emit("thumbnail-backfill-progress", serde_json::json!({ "done": 0, "total": 0, "failed": 0, "finished": true, "error": e }));
                return;
            }
        };
        // 先收集任务：在数千行上做文件 IO 时持有 DB 连接会阻塞其他读请求
        let rows: Vec<(String, String)> = match conn.prepare(
            "SELECT id, local_path FROM assets
             WHERE downloaded_at IS NOT NULL AND media_type = 'image'"
        ) {
            Ok(mut stmt) => stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                .ok()
                .map(|iter| iter.filter_map(|x| x.ok()).collect())
                .unwrap_or_default(),
            Err(e) => {
                eprintln!("ERROR: backfill_thumbnails query: {}", e);
                let _ = app2.emit("thumbnail-backfill-progress", serde_json::json!({ "done": 0, "total": 0, "failed": 0, "finished": true, "error": e.to_string() }));
                return;
            }
        };
        drop(conn);

        let total = rows.len();
        let images_root = match images_dir(&app2) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("ERROR: backfill_thumbnails images_dir: {}", e);
                return;
            }
        };

        // Bounded 4-thread pool: enough to overlap CPU work (decode + resize +
        // encode) with I/O, but not so many that HDD seek contention dominates.
        // On SSD, 4 is conservative but still ~4× faster than serial.
        let pool = match rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
        {
            Ok(p) => p,
            Err(e) => {
                eprintln!("WARN: rayon pool build failed ({}), falling back to serial", e);
                // Fallback: serial generation (still works, just slower)
                let mut done = 0usize;
                let mut failed = 0usize;
                for (id, local_path) in &rows {
                    let _writer = tauri::async_runtime::block_on(super::library::checkpoint(&app2));
                    if let Some(thumb) = thumb_path(&images_root, local_path) {
                        if thumb.exists() { done += 1; continue; }
                        let rel = local_path.strip_prefix("images/").unwrap_or(local_path.as_str());
                        let src = images_root.join(rel);
                        if src.exists() {
                            if let Err(e) = generate_thumb(&src, &thumb) {
                                eprintln!("WARN: 回填缩略图 asset {}: {}", id, e);
                                failed += 1;
                            }
                        }
                    }
                    done += 1;
                    if done % 25 == 0 {
                        let _ = app2.emit("thumbnail-backfill-progress", serde_json::json!({ "done": done, "total": total, "failed": failed }));
                    }
                }
                let _ = app2.emit("thumbnail-backfill-progress", serde_json::json!({ "done": done, "total": total, "failed": failed, "finished": true }));
                return;
            }
        };

        let done = std::sync::atomic::AtomicUsize::new(0);
        let failed = std::sync::atomic::AtomicUsize::new(0);
        let last_emit_done = std::sync::atomic::AtomicUsize::new(0);

        pool.scope(|s| {
            for (id, local_path) in &rows {
                let images_root = &images_root;
                let app2 = &app2;
                let done = &done;
                let failed = &failed;
                let last_emit_done = &last_emit_done;
                s.spawn(move |_| {
                    let _writer = tauri::async_runtime::block_on(super::library::checkpoint(app2));
                    if let Some(thumb) = thumb_path(images_root, local_path) {
                        if !thumb.exists() {
                            let rel = local_path.strip_prefix("images/").unwrap_or(local_path.as_str());
                            let src = images_root.join(rel);
                            if src.exists() {
                                if let Err(e) = generate_thumb(&src, &thumb) {
                                    eprintln!("WARN: 回填缩略图 asset {}: {}", id, e);
                                    failed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                }
                            }
                        }
                    }
                    let d = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    // Emit progress every 25 files. fetch_max would be ideal but
                    // AtomicUsize::fetch_max isn't stable on all targets; compare-
                    // swap loop is a portable substitute.
                    let mut last = last_emit_done.load(std::sync::atomic::Ordering::Relaxed);
                    while d >= last + 25 {
                        match last_emit_done.compare_exchange(
                            last, d,
                            std::sync::atomic::Ordering::Relaxed,
                            std::sync::atomic::Ordering::Relaxed,
                        ) {
                            Ok(_) => {
                                let _ = app2.emit("thumbnail-backfill-progress", serde_json::json!({
                                    "done": d,
                                    "total": total,
                                    "failed": failed.load(std::sync::atomic::Ordering::Relaxed),
                                }));
                                break;
                            }
                            Err(actual) => { last = actual; }
                        }
                    }
                });
            }
        });

        let done_val = done.load(std::sync::atomic::Ordering::Relaxed);
        let failed_val = failed.load(std::sync::atomic::Ordering::Relaxed);
        let _ = app2.emit("thumbnail-backfill-progress", serde_json::json!({ "done": done_val, "total": total, "failed": failed_val, "finished": true }));
    });
    Ok(())
}
