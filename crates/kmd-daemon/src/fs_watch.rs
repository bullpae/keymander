//! 파일 변경 감시 — 본문 색인(docs/15 P2)과 파일 검색 색인(docs/22 F3)이 감시자 하나를 같이 쓴다.
//!
//! 검색 폴더를 재귀 감시하고:
//! - 본문 색인: 이벤트가 500ms 잠잠해지면 증분 sync (최소 간격 10초, 최대 지연 60초)
//! - 파일 검색 색인: 이벤트가 난 폴더만 다시 읽어 이름이 생기거나 지워졌으면 새 세대 (수 초).
//!   폴더 시각을 믿을 수 없는 exFAT·VeraCrypt 볼륨도 이벤트는 오므로 5분 주기를 기다리지 않는다.
//!   감시가 이벤트를 놓치면(버퍼 넘침) 폴더 시각 대조로 한 번 훑는다.
//!
//! **감시가 볼륨 분리를 막지 않게** — Windows 의 재귀 감시는 검색 폴더의 디렉터리 핸들을 열어 두어
//! VeraCrypt 마운트 해제가 "사용 중"으로 실패했다. VeraCrypt 는 해제 직전 모든 최상위 창에
//! `WM_DEVICECHANGE(DBT_DEVICEREMOVEPENDING)` 을 보내고 볼륨 잠금을 50ms 간격으로 30번 다시 시도한다
//! (VeraCrypt `UnmountVolumeBase`). 숨은 창으로 그 알림을 받아 그 드라이브의 감시를 바로 푼다.
//! macOS(FSEvents)·Linux(inotify) 감시는 마운트 해제를 막지 않는다.
//! Linux 는 본문 색인이 켜져 있을 때만 감시한다([`watch_paths`]).
//! 사라졌던 검색 폴더가 다시 나타나면(다시 마운트) 10초 안에 다시 감시한다.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use kmd_core::Config;
use notify::{RecursiveMode, Watcher};

use crate::server::{load_config, lower_indexer_thread_priority, sync_content_index};

const CONTENT_DEBOUNCE: Duration = Duration::from_millis(500);
const CONTENT_MIN_INTERVAL: Duration = Duration::from_secs(10);
const CONTENT_MAX_DELAY: Duration = Duration::from_secs(60);
/// 파일 검색 색인 — 이벤트가 이만큼 잠잠하면 반영. 계속 이벤트가 와도 `FILE_MAX_DELAY` 마다는 반영
const FILE_DEBOUNCE: Duration = Duration::from_secs(1);
const FILE_MIN_INTERVAL: Duration = Duration::from_secs(3);
const FILE_MAX_DELAY: Duration = Duration::from_secs(15);
/// 사라진 검색 폴더가 다시 나타났는지 확인하는 간격 — 감시하지 못한 폴더가 있을 때만
const RECHECK: Duration = Duration::from_secs(10);
/// 검색 폴더를 모두 감시 중일 때 폴더가 사라졌는지 확인하는 간격. 감시 오류는 이벤트로 바로 확인한다
const RECHECK_ALL_WATCHED: Duration = Duration::from_secs(5 * 60);
/// 볼륨 분리 알림 뒤 그 볼륨을 다시 감시하지 않는 시간 — 분리가 취소되면(다른 프로그램이 잡고 있음) 이 뒤에 다시 건다
#[cfg(windows)]
const RELEASE_HOLD: Duration = Duration::from_secs(15);
/// 이벤트 대기열 크기. 본문 sync·전체 대조가 몇 초 걸리는 동안 `git checkout`·압축 풀기 같은 폭주가
/// 오면 예전 무한 채널은 이벤트 경로를 끝없이 쌓았다. 넘치면 버리고 한 번 다시 훑는다
const QUEUE: usize = 1024;

/// 검색 폴더가 모두 감시 중이고 폴더 시각도 믿을 수 있는 볼륨인가 ([`fully_watched`])
static FULLY_WATCHED: AtomicBool = AtomicBool::new(false);

/// 파일 검색 색인을 감시가 다 맡고 있는가 — 데몬의 5분 폴더 시각 대조는 감시와 겹치므로 이때는 드물게
/// 돈다. Linux(파일 검색만으로는 감시 안 함)·exFAT·네트워크 볼륨·감시 실패·꺼진 볼륨이 하나라도 있으면 false.
/// Windows 는 늘 false — notify 가 ReadDirectoryChangesW 버퍼 넘침(ERROR_NOTIFY_ENUM_DIR)을 Rescan 으로
/// 알리지 않고 감시를 조용히 풀어 버려, 놓친 변경을 잡을 길이 5분 대조뿐이다
pub(crate) fn fully_watched() -> bool {
    !cfg!(windows) && FULLY_WATCHED.load(Ordering::Relaxed)
}

/// 대기열이 넘쳐 버리는 이벤트가 본문 색인에 닿는지 감시 콜백에서 판정할 재료
struct ContentFilter {
    roots: Vec<PathBuf>,
    allowed: HashSet<String>,
}

impl ContentFilter {
    fn affects_any(&self, paths: &[PathBuf]) -> bool {
        paths
            .iter()
            // 콜백 안이라 DB 를 열지 않는다 — 넘침은 드물고, 사라진 점 이름 경로는 폴더였다고 본다
            .any(|p| {
                kmd_core::content_index::may_affect_content(p, &self.roots, &self.allowed, |_| true)
            })
    }
}

pub(crate) enum Msg {
    /// 바뀐 경로들
    Paths(Vec<PathBuf>),
    /// 감시가 이벤트를 놓쳤다 — 다시 훑어야 한다
    Rescan,
    /// 볼륨이 새로 붙었다
    #[cfg(windows)]
    VolumeArrived,
    /// config.toml 이 바뀌었다 ([`crate::config_watch`])
    Config,
    /// 감시 오류 — 감시 중인 폴더가 사라졌을 수 있다
    Recheck,
}

/// 사라진 점 이름 경로(`archive.old`) 아래에 본문 인덱스 문서가 있었는가. DB 를 못 열면 있었다고 본다 —
/// 헛 sync 한 번이 지운 폴더의 문서를 검색에 남기는 것보다 싸다
fn vanished_was_indexed_dir(db: &mut Option<kmd_core::Database>, gone: &Path) -> bool {
    if db.is_none() {
        match kmd_core::Database::open_default(kmd_core::DbRole::Shared) {
            Ok(opened) => *db = Some(opened),
            Err(e) => {
                tracing::debug!("본문 인덱스 DB 열기 실패 — 사라진 경로를 폴더로 본다: {e}");
                return true;
            }
        }
    }
    let Some(conn) = db.as_ref() else {
        return true;
    };
    kmd_core::content_index::has_indexed_under(conn, gone).unwrap_or(true)
}

/// 감시 대상 검색 폴더 — 있는 것만 감시하고, 사라지면 풀고, 다시 나타나면 다시 건다
struct Roots {
    watcher: notify::RecommendedWatcher,
    desired: Vec<PathBuf>,
    watched: Vec<PathBuf>,
    /// 파일 검색 색인을 위해 감시하고, 검색 폴더가 모두 폴더 시각을 믿을 수 있는 볼륨이다
    files_trusted: bool,
    #[cfg(windows)]
    held: Vec<(PathBuf, Instant)>,
}

impl Roots {
    /// 감시를 모두 풀고 목록을 바꾼다. 다시 거는 것은 [`recheck`]
    fn set(&mut self, desired: Vec<PathBuf>, files_trusted: bool) {
        for p in self.watched.drain(..) {
            let _ = self.watcher.unwatch(&p);
        }
        self.desired = desired;
        self.files_trusted = files_trusted;
        self.publish();
    }

    fn publish(&self) {
        let all = !self.desired.is_empty() && self.watched.len() == self.desired.len();
        FULLY_WATCHED.store(self.files_trusted && all, Ordering::Relaxed);
    }

    /// 감시 상태를 실제 폴더와 맞춘다. `checked` 는 잠금 밖에서 확인한 폴더, `alive` 는 그중 있는 것.
    /// 다시 감시하게 된 폴더가 있으면 true (다시 마운트 등)
    fn sync_alive(&mut self, checked: &HashSet<PathBuf>, alive: &HashSet<PathBuf>) -> bool {
        let watcher = &mut self.watcher;
        self.watched.retain(|p| {
            // 확인하는 사이 새로 건 감시는 그대로 둔다
            let alive = !checked.contains(p) || alive.contains(p);
            if !alive {
                let _ = watcher.unwatch(p);
                tracing::info!("감시 해제 (폴더 없음): {}", p.display());
            }
            alive
        });
        #[cfg(windows)]
        self.held
            .retain(|(_, since)| since.elapsed() < RELEASE_HOLD);
        let mut armed = false;
        for p in &self.desired {
            if self.watched.contains(p) || !alive.contains(p) {
                continue;
            }
            #[cfg(windows)]
            if self.held.iter().any(|(h, _)| h == p) {
                continue;
            }
            match self.watcher.watch(p, RecursiveMode::Recursive) {
                Ok(()) => {
                    self.watched.push(p.clone());
                    armed = true;
                }
                Err(e) => tracing::warn!("경로 감시 실패 {}: {e}", p.display()),
            }
        }
        self.publish();
        armed
    }

    /// 분리될 드라이브 위의 감시를 바로 푼다 — 디렉터리 핸들이 열려 있으면 분리가 실패한다
    #[cfg(windows)]
    fn release_drives(&mut self, mask: u32) {
        let watcher = &mut self.watcher;
        let held = &mut self.held;
        self.watched.retain(|p| {
            let on_drive = drive_bit(p).is_some_and(|bit| mask & bit != 0);
            if on_drive {
                let _ = watcher.unwatch(p);
                held.push((p.clone(), Instant::now()));
                tracing::info!("볼륨 분리 알림 — 감시 해제: {}", p.display());
            }
            !on_drive
        });
        self.publish();
    }
}

/// 감시 상태를 실제 폴더와 맞춘다 ([`Roots::sync_alive`]). `is_dir` 은 꺼진 네트워크 경로에서 몇 초씩
/// 막힐 수 있어 잠금 밖에서 부른다 — 잠근 채 부르면 같은 잠금을 기다리는 볼륨 분리 알림(Windows
/// `on_removing`)이 늦어져 VeraCrypt 해제가 실패한다
fn recheck(roots: &Mutex<Roots>) -> bool {
    let checked: HashSet<PathBuf> = with_roots(roots, |r| {
        r.watched.iter().chain(&r.desired).cloned().collect()
    });
    let alive: HashSet<PathBuf> = checked.iter().filter(|p| p.is_dir()).cloned().collect();
    with_roots(roots, |r| r.sync_alive(&checked, &alive))
}

/// 검색 폴더 목록을 바꾸고 다시 건다. 볼륨 판별(statfs 등)도 잠금 밖에서 한다
fn set_roots(roots: &Mutex<Roots>, cfg: &Config) {
    let desired = watch_paths(cfg);
    let files_trusted = watches_files(cfg)
        && desired
            .iter()
            .all(|p| kmd_core::filesearch::scan::mtime_reliable(p));
    with_roots(roots, |r| r.set(desired, files_trusted));
    recheck(roots);
    let n = with_roots(roots, |r| r.watched.len());
    tracing::info!("파일 감시: 검색 폴더 {n}개");
}

/// 감시하지 못한 검색 폴더가 있는가 (없는 폴더·분리 대기 중인 볼륨) — 있으면 자주 다시 확인한다
fn any_unwatched(roots: &Mutex<Roots>) -> bool {
    with_roots(roots, |r| r.watched.len() < r.desired.len())
}

/// 모아 둔 변경을 반영할 수 있는 가장 이른 시각 — 잠잠해졌거나(`quiet`) 너무 오래 미뤘고(`starved`),
/// 직전 반영에서 최소 간격이 지났을 때(`ready`)
fn flush_at(quiet: Instant, starved: Instant, ready: Instant) -> Instant {
    quiet.min(starved).max(ready)
}

/// 루프가 다음에 깨어날 이유들
struct Wakeups {
    content: Option<Instant>,
    file: Option<Instant>,
    recheck: Instant,
}

/// 가장 이른 깨울 시각까지 남은 시간
fn next_wake(w: &Wakeups) -> Duration {
    let at = [w.content, w.file]
        .into_iter()
        .flatten()
        .fold(w.recheck, Instant::min);
    at.saturating_duration_since(Instant::now())
}

/// 감시 목록을 잠그고 `f` — 잠근 쪽이 패닉했어도 목록은 그대로 쓸 수 있다
fn with_roots<T>(roots: &Mutex<Roots>, f: impl FnOnce(&mut Roots) -> T) -> T {
    f(&mut roots.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `E:\MyOffice` → E: 의 비트. UNC 등 드라이브 문자가 없으면 None
#[cfg(any(windows, test))]
fn drive_bit(p: &Path) -> Option<u32> {
    let s = p.as_os_str().to_str()?;
    let s = s.strip_prefix(r"\\?\").unwrap_or(s);
    let mut chars = s.chars();
    let letter = chars.next()?.to_ascii_uppercase();
    (letter.is_ascii_uppercase() && chars.next() == Some(':'))
        .then(|| 1u32 << (letter as u32 - 'A' as u32))
}

/// 이벤트 경로 → 다시 읽을 폴더 (그 경로가 든 폴더). 색인 자신의 쓰기는 거른다
fn dirty_dir(path: &Path, own: &[PathBuf]) -> Option<PathBuf> {
    if own.iter().any(|d| path.starts_with(d)) {
        return None;
    }
    Some(path.parent().unwrap_or(path).to_path_buf())
}

/// 감시할 검색 폴더. Linux 는 파일 검색만으로는 감시하지 않는다 — inotify 재귀 감시는 하위 폴더마다
/// 감시를 하나씩 걸어 한도(옛 커널 8,192)에 걸리고, ext4 는 폴더 시각을 믿을 수 있어 열 때 대조로 충분하다.
fn watch_paths(cfg: &Config) -> Vec<PathBuf> {
    if cfg.launcher.content_search.enabled || watches_files(cfg) {
        cfg.launcher.effective_search_paths()
    } else {
        Vec::new()
    }
}

/// 파일 검색 색인을 위해 감시하는가
fn watches_files(cfg: &Config) -> bool {
    cfg.launcher.file_search.enabled() && !cfg!(target_os = "linux")
}

pub(crate) fn spawn(shutdown: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        lower_indexer_thread_priority();

        let (tx, rx) = mpsc::sync_channel::<Msg>(QUEUE);
        let event_tx = tx.clone();
        // 대기열이 넘쳐 버린 이벤트가 있다 — 루프가 한 번 다시 훑는다
        let overflow = Arc::new(AtomicBool::new(false));
        let event_overflow = overflow.clone();
        // 버린 이벤트 중 본문에 영향이 있을 것이 있었나 — 빌드 산출물 폭주로 넘친 것까지 본문 전체 sync 를
        // 부르지 않게 버리는 순간 거른다. 필터(검색 폴더·허용 확장자)는 설정을 읽은 뒤 채운다 — 그 전엔 다 본다
        let content_overflow = Arc::new(AtomicBool::new(false));
        let event_content_overflow = content_overflow.clone();
        let content_filter: Arc<Mutex<Option<ContentFilter>>> = Arc::new(Mutex::new(None));
        let event_content_filter = content_filter.clone();
        let watcher =
            match notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                let Ok(event) = res else {
                    // 감시 중인 폴더가 사라지면(드라이브 분리 등) 오류로 온다 — 루프가 바로 확인한다
                    let _ = event_tx.try_send(Msg::Recheck);
                    return;
                };
                let msg = if event.need_rescan() {
                    Msg::Rescan
                } else if !matches!(event.kind, notify::EventKind::Access(_)) {
                    Msg::Paths(event.paths)
                } else {
                    return;
                };
                if let Err(TrySendError::Full(msg)) = event_tx.try_send(msg) {
                    event_overflow.store(true, Ordering::Relaxed);
                    let content = match &msg {
                        Msg::Paths(paths) => {
                            let filter = event_content_filter
                                .lock()
                                .unwrap_or_else(|e| e.into_inner());
                            filter.as_ref().is_none_or(|f| f.affects_any(paths))
                        }
                        _ => true,
                    };
                    if content {
                        event_content_overflow.store(true, Ordering::Relaxed);
                    }
                }
            }) {
                Ok(w) => w,
                Err(e) => {
                    tracing::warn!("파일 감시자 생성 실패 (주기 리프레시로만 동작): {e}");
                    return;
                }
            };
        let mut config = load_config();
        // 볼륨 분리 알림은 알림 창 스레드가 직접 푼다 — 이 루프가 본문 sync·전체 대조로 몇 초 바쁜 동안
        // 기다리면 VeraCrypt 의 잠금 재시도(약 1.5초)가 끝나 해제가 실패한다
        let roots = Arc::new(Mutex::new(Roots {
            watcher,
            desired: Vec::new(),
            watched: Vec::new(),
            files_trusted: false,
            #[cfg(windows)]
            held: Vec::new(),
        }));
        set_roots(&roots, &config);
        #[cfg(windows)]
        volume_events::spawn(roots.clone(), tx.clone());
        // 설정은 바뀔 때만 다시 읽는다 — 예전엔 60초마다 읽었다
        let config_tx = tx.clone();
        crate::config_watch::on_change(move || {
            let _ = config_tx.try_send(Msg::Config);
        });
        drop(tx);
        let own = kmd_core::filesearch::data_dirs();

        let mut content_dirty = false;
        // 사라진 점 이름 경로가 폴더였는지 물을 때만 연다 (드물다)
        let mut content_db: Option<kmd_core::Database> = None;
        let mut content_event = Instant::now();
        let mut content_sync = Instant::now();
        let mut file_dirty: HashSet<PathBuf> = HashSet::new();
        let mut file_rescan = false;
        let mut file_first_event = Instant::now();
        let mut file_event = Instant::now();
        let mut file_apply = Instant::now();
        let mut config_changed = false;
        let mut last_recheck = Instant::now();
        let mut force_recheck = false;
        let mut content_allowed = kmd_core::content_index::allowed_extensions(&config.launcher);
        let mut content_roots = config.launcher.effective_search_paths();
        let publish_filter = |roots: &[PathBuf], allowed: &HashSet<String>| {
            *content_filter.lock().unwrap_or_else(|e| e.into_inner()) = Some(ContentFilter {
                roots: roots.to_vec(),
                allowed: allowed.clone(),
            });
        };
        publish_filter(&content_roots, &content_allowed);

        loop {
            if shutdown.load(Ordering::Relaxed) {
                return;
            }
            // 다음 할 일(모아 둔 변경 반영·폴더 재확인)까지 잔다. 예전엔 할 일이 없어도 0.5초마다 깨어났다
            let wait = next_wake(&Wakeups {
                // 아래 반영 조건과 같은 식이다: (잠잠함 또는 너무 오래 미룸) 그리고 최소 간격
                content: (config.launcher.content_search.enabled && content_dirty).then(|| {
                    flush_at(
                        content_event + CONTENT_DEBOUNCE,
                        content_sync + CONTENT_MAX_DELAY,
                        content_sync + CONTENT_MIN_INTERVAL,
                    )
                }),
                file: (file_rescan || !file_dirty.is_empty()).then(|| {
                    flush_at(
                        file_event + FILE_DEBOUNCE,
                        file_first_event + FILE_MAX_DELAY,
                        file_apply + FILE_MIN_INTERVAL,
                    )
                }),
                recheck: last_recheck
                    + if any_unwatched(&roots) {
                        RECHECK
                    } else {
                        RECHECK_ALL_WATCHED
                    },
            });
            let mut on_event = |dirty: &mut HashSet<PathBuf>, rescan: bool, content: bool| {
                let now = Instant::now();
                if content {
                    content_dirty = true;
                    content_event = now;
                }
                if dirty.is_empty() && !file_rescan {
                    file_first_event = now;
                }
                file_event = now;
                file_rescan |= rescan;
            };
            match rx.recv_timeout(wait) {
                Ok(Msg::Paths(paths)) => {
                    let dirs: Vec<PathBuf> =
                        paths.iter().filter_map(|p| dirty_dir(p, &own)).collect();
                    if !dirs.is_empty() {
                        // 본문 대상이 아닌 파일(캐시·빌드 산출물·.git)만 바뀌었으면 본문 sync 는 건너뛴다
                        let content = paths.iter().any(|p| {
                            dirty_dir(p, &own).is_some()
                                && kmd_core::content_index::may_affect_content(
                                    p,
                                    &content_roots,
                                    &content_allowed,
                                    |gone| vanished_was_indexed_dir(&mut content_db, gone),
                                )
                        });
                        on_event(&mut file_dirty, false, content);
                        file_dirty.extend(dirs);
                    }
                }
                Ok(Msg::Rescan) => on_event(&mut file_dirty, true, true),
                #[cfg(windows)]
                Ok(Msg::VolumeArrived) => {
                    if recheck(&roots) {
                        on_event(&mut file_dirty, true, true);
                    }
                }
                Ok(Msg::Config) => config_changed = true,
                Ok(Msg::Recheck) => force_recheck = true,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if overflow.swap(false, Ordering::Relaxed) {
                tracing::info!("파일 감시 대기열 넘침 — 다시 훑는다");
                let content = content_overflow.swap(false, Ordering::Relaxed);
                on_event(&mut file_dirty, true, content);
            }

            if std::mem::take(&mut config_changed) {
                let fresh = load_config();
                let rewatch = watch_paths(&fresh) != watch_paths(&config);
                config = fresh;
                content_allowed = kmd_core::content_index::allowed_extensions(&config.launcher);
                content_roots = config.launcher.effective_search_paths();
                publish_filter(&content_roots, &content_allowed);
                if rewatch {
                    set_roots(&roots, &config);
                }
            }
            let recheck_every = if any_unwatched(&roots) {
                RECHECK
            } else {
                RECHECK_ALL_WATCHED
            };
            if std::mem::take(&mut force_recheck) || last_recheck.elapsed() >= recheck_every {
                last_recheck = Instant::now();
                // 다시 마운트된 검색 폴더 — 꺼져 있던 동안의 변경은 이벤트가 없으니 훑는다
                // 본문도 같이 — 꺼져 있던 사이 바뀐 문서가 있다 (Windows VolumeArrived 와 같게)
                if recheck(&roots) {
                    on_event(&mut file_dirty, true, true);
                }
            }

            if config.launcher.content_search.enabled {
                let quiet = content_event.elapsed() >= CONTENT_DEBOUNCE;
                let starved = content_sync.elapsed() >= CONTENT_MAX_DELAY;
                if content_dirty
                    && (quiet || starved)
                    && content_sync.elapsed() >= CONTENT_MIN_INTERVAL
                {
                    content_dirty = false;
                    content_sync = Instant::now();
                    sync_content_index(&config);
                }
            } else {
                content_dirty = false;
            }

            if !config.launcher.file_search.enabled() {
                file_dirty.clear();
                file_rescan = false;
                continue;
            }
            let pending = file_rescan || !file_dirty.is_empty();
            let quiet = file_event.elapsed() >= FILE_DEBOUNCE;
            let starved = file_first_event.elapsed() >= FILE_MAX_DELAY;
            if pending && (quiet || starved) && file_apply.elapsed() >= FILE_MIN_INTERVAL {
                file_apply = Instant::now();
                let started = Instant::now();
                let result = if std::mem::take(&mut file_rescan) {
                    file_dirty.clear();
                    kmd_core::filesearch::refresh(&config.launcher)
                } else {
                    let dirs: Vec<PathBuf> = file_dirty.drain().collect();
                    kmd_core::filesearch::apply_dirty(&config.launcher, &dirs)
                };
                match result {
                    Ok(Some(s)) => tracing::info!(
                        "파일 색인 감시 반영: 폴더 {}개 다시 읽음, +{} −{} ({}ms)",
                        s.checked_dirs,
                        s.added,
                        s.removed,
                        started.elapsed().as_millis()
                    ),
                    Ok(None) => {}
                    Err(e) => tracing::warn!("파일 색인 감시 반영 실패: {e}"),
                }
            }
        }
    });
}

/// 볼륨 분리·연결 알림 (Windows) — `WM_DEVICECHANGE` 는 최상위 창에만 방송되므로 숨은 창을 하나 둔다.
/// 메시지 전용 창(HWND_MESSAGE)은 방송을 받지 못한다.
#[cfg(windows)]
mod volume_events {
    use super::{with_roots, Msg, Roots};
    use std::sync::mpsc::SyncSender;
    use std::sync::{Arc, Mutex, OnceLock};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
        TranslateMessage, DBT_DEVICEARRIVAL, DBT_DEVICEQUERYREMOVE, DBT_DEVICEREMOVEPENDING,
        DBT_DEVTYP_VOLUME, DEV_BROADCAST_HDR, DEV_BROADCAST_VOLUME, MSG, WM_DEVICECHANGE,
        WNDCLASSW, WS_OVERLAPPED,
    };

    struct Shared {
        roots: Arc<Mutex<Roots>>,
        tx: Mutex<SyncSender<Msg>>,
    }

    static SHARED: OnceLock<Shared> = OnceLock::new();

    pub(super) fn spawn(roots: Arc<Mutex<Roots>>, tx: SyncSender<Msg>) {
        let shared = Shared {
            roots,
            tx: Mutex::new(tx),
        };
        if SHARED.set(shared).is_err() {
            return;
        }
        std::thread::spawn(|| unsafe {
            let class: Vec<u16> = "kmd-volume-events\0".encode_utf16().collect();
            let instance = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            if RegisterClassW(&wc) == 0 {
                tracing::warn!(
                    "볼륨 알림 창 등록 실패 — VeraCrypt 해제 시 감시가 해제를 막을 수 있음"
                );
                return;
            }
            // 보이지 않는 최상위 창 (WS_VISIBLE 없음)
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                tracing::warn!(
                    "볼륨 알림 창 생성 실패 — VeraCrypt 해제 시 감시가 해제를 막을 수 있음"
                );
                return;
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
    }

    fn on_removing(mask: u32) {
        if let Some(shared) = SHARED.get() {
            with_roots(&shared.roots, |r| r.release_drives(mask));
        }
    }

    fn on_arrived() {
        if let Some(shared) = SHARED.get() {
            if let Ok(tx) = shared.tx.lock() {
                // 창 프로시저를 막지 않는다 — 대기열이 차 못 보내도 10초 재확인이 다시 건다
                let _ = tx.try_send(Msg::VolumeArrived);
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_DEVICECHANGE {
            let event = wparam as u32;
            // 방송한 쪽(VeraCrypt)은 100ms 안에 답을 기다린다 — 감시 해제는 핸들 닫기 요청만 보내 바로 끝난다
            if lparam != 0 {
                // SAFETY: WM_DEVICECHANGE 의 lparam 은 DEV_BROADCAST_HDR 로 시작하는 구조체이고,
                // 장치 종류가 볼륨이면 DEV_BROADCAST_VOLUME 이다 (Win32 문서)
                let hdr = unsafe { &*(lparam as *const DEV_BROADCAST_HDR) };
                if hdr.dbch_devicetype == DBT_DEVTYP_VOLUME {
                    let vol = unsafe { &*(lparam as *const DEV_BROADCAST_VOLUME) };
                    match event {
                        DBT_DEVICEREMOVEPENDING | DBT_DEVICEQUERYREMOVE => {
                            on_removing(vol.dbcv_unitmask)
                        }
                        DBT_DEVICEARRIVAL => on_arrived(),
                        _ => {}
                    }
                }
            }
            return 1; // TRUE — 분리를 거부하지 않는다
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 반영_시각은_잠잠함_또는_한도_중_이른_쪽이되_최소_간격_뒤() {
        let t = Instant::now();
        let s = Duration::from_secs;
        // 잠잠해지는 쪽이 먼저
        assert_eq!(flush_at(t + s(1), t + s(15), t), t + s(1));
        // 이벤트가 계속 와도 한도에선 반영
        assert_eq!(flush_at(t + s(30), t + s(15), t), t + s(15));
        // 직전 반영 직후면 최소 간격까지 미룬다
        assert_eq!(flush_at(t + s(1), t + s(15), t + s(3)), t + s(3));
    }

    #[test]
    fn 할_일이_없으면_폴더_재확인까지_잔다() {
        let later = Instant::now() + Duration::from_secs(300);
        let w = Wakeups {
            content: None,
            file: None,
            recheck: later,
        };
        assert!(next_wake(&w) > Duration::from_secs(290));
        let soon = Instant::now() + Duration::from_secs(2);
        let w = Wakeups {
            content: None,
            file: Some(soon),
            recheck: later,
        };
        assert!(next_wake(&w) <= Duration::from_secs(2));
    }

    #[test]
    fn 드라이브_문자() {
        assert_eq!(drive_bit(Path::new(r"E:\MyOffice")), Some(1 << 4));
        assert_eq!(drive_bit(Path::new(r"o:\")), Some(1 << 14));
        assert_eq!(drive_bit(Path::new(r"\\?\E:\MyOffice")), Some(1 << 4));
        assert_eq!(drive_bit(Path::new(r"\\server\share")), None);
        assert_eq!(drive_bit(Path::new("/Users/me")), None);
    }

    #[test]
    fn 이벤트_경로는_든_폴더로_색인_자신의_쓰기는_거름() {
        let own = vec![PathBuf::from("/data/kmd")];
        assert_eq!(
            dirty_dir(Path::new("/docs/2026/보고서.hwp"), &own),
            Some(PathBuf::from("/docs/2026"))
        );
        assert_eq!(
            dirty_dir(Path::new("/data/kmd/filesearch/files.3.snap"), &own),
            None
        );
    }
}
