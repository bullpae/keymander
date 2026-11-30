pub mod config;
pub mod daemon;
pub mod dojo;
pub mod emoji;
pub mod golden;
pub mod grep;
pub mod history;
pub mod index;
pub mod keymap;
pub mod launch;
pub mod memo;
pub mod plugin;
pub mod portable;
pub mod prompt;
pub mod say;
pub mod scope;
pub mod search;
pub mod upgrade;
pub mod version;

use std::path::PathBuf;

/// 인덱스 로드 순서: bincode → JSON fallback → 새로 빌드.
/// 빌드 후에는 bincode + JSON 둘 다 저장.
pub fn load_or_build_index(
    launcher_config: &kmd_core::config::LauncherConfig,
    use_emoji: bool,
) -> kmd_core::Index {
    let (bin_path, json_path) = index_cache_paths();
    // CLI는 나이를 따지지 않는다 — 데스크톱만 데몬 부재 폴백용 freshness를 건다.
    let (index, _built) =
        kmd_core::index::store::load_cached_or_build(&bin_path, &json_path, None, || {
            kmd_core::Index::build(launcher_config, use_emoji)
        });
    index
}

/// (bincode, json) 인덱스 캐시 경로 쌍 반환
pub(crate) fn index_cache_paths() -> (PathBuf, PathBuf) {
    let data_dir = kmd_core::Config::default_data_dir();
    (
        data_dir.join(kmd_core::INDEX_CACHE_BIN_FILENAME),
        data_dir.join(kmd_core::INDEX_CACHE_FILENAME),
    )
}

/// Open the database
pub fn open_db() -> color_eyre::Result<kmd_core::Database> {
    Ok(kmd_core::Database::open_default(kmd_core::DbRole::Shared)?)
}

/// Load config
pub fn load_config() -> color_eyre::Result<kmd_core::Config> {
    let config_dir = kmd_core::Config::default_config_dir();
    let config = kmd_core::Config::load(&config_dir)?;
    Ok(config)
}

/// Create a search engine loaded with the full index.
/// Shared helper used by `search` and `launch` subcommands.
pub fn create_search_engine(config: &kmd_core::Config) -> kmd_core::SearchEngine {
    let index = load_or_build_index(&config.launcher, config.general.emoji_icons);
    kmd_core::SearchEngine::with_items(&config.launcher.kind_weights, index.items)
}

/// `$EDITOR` 값으로 편집기 명령을 만든다. `code --wait` 처럼 인자가 붙은 값이 흔하다 — 통째로
/// 실행 파일 이름으로 쓰면 찾지 못한다. 값 전체가 있는 파일이면(공백 든 Windows 경로) 그대로 쓰고,
/// 따옴표로 묶은 부분(`"C:\Program Files\Notepad++\notepad++.exe" -multiInst`)은 한 덩어리로 본다.
pub fn editor_command(editor: &str) -> std::process::Command {
    let editor = editor.trim();
    if std::path::Path::new(editor).is_file() {
        return std::process::Command::new(editor);
    }
    let parts = split_command_line(editor);
    let mut parts = parts.into_iter();
    let program = parts.next().unwrap_or_else(|| editor.to_string());
    // Windows 의 `Command::new("code")` 는 PATH 에서 `code.exe` 만 찾는다 — VS Code·Sublime 처럼
    // `code.cmd` 로 깔리는 편집기를 못 찾았다. PATHEXT 순서로 찾아 전체 경로로 실행한다
    // (std 는 .cmd/.bat 를 cmd.exe 로 돌리며 인자를 안전하게 이스케이프한다)
    #[cfg(windows)]
    let program = resolve_in_path(
        &program,
        &std::env::var_os("PATH").unwrap_or_default(),
        &std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string()),
    )
    .map_or(program, |p| p.to_string_lossy().into_owned());
    let mut cmd = std::process::Command::new(program);
    cmd.args(parts);
    cmd
}

/// 확장자 없이 쓴 프로그램 이름을 PATH 폴더에서 PATHEXT 확장자 순서로 찾는다 (Windows 셸과 같은 규칙).
/// 경로가 든 이름·확장자가 이미 붙은 이름은 건드리지 않는다
#[cfg_attr(not(windows), allow(dead_code))]
fn resolve_in_path(
    program: &str,
    path_var: &std::ffi::OsStr,
    pathext: &str,
) -> Option<std::path::PathBuf> {
    let name = std::path::Path::new(program);
    if name.components().count() != 1 || name.extension().is_some() {
        return None;
    }
    std::env::split_paths(path_var).find_map(|dir| {
        pathext
            .split(';')
            .map(str::trim)
            .filter(|ext| !ext.is_empty())
            .map(|ext| dir.join(format!("{program}{}", ext.to_ascii_lowercase())))
            .find(|candidate| candidate.is_file())
    })
}

/// 공백으로 나누되 `"…"`·`'…'` 안의 공백은 지킨다. 역슬래시는 그대로 둔다 — Windows 경로 구분자다
fn split_command_line(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in s.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            None => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod editor_tests {
    #[test]
    fn 확장자_없는_편집기는_pathext_순서로_찾는다() {
        let bin = std::env::temp_dir().join(format!("kmd-editor-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&bin);
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("code.cmd"), "").unwrap();
        let path = std::env::join_paths([&bin]).unwrap();
        let found = super::resolve_in_path("code", &path, ".COM;.EXE;.BAT;.CMD").unwrap();
        assert_eq!(found, bin.join("code.cmd"));
        // .exe 가 있으면 PATHEXT 앞순서인 그것
        std::fs::write(bin.join("code.exe"), "").unwrap();
        let found = super::resolve_in_path("code", &path, ".COM;.EXE;.BAT;.CMD").unwrap();
        assert_eq!(found, bin.join("code.exe"));
        // 확장자·경로가 붙었거나 없는 이름은 그대로 둔다
        assert!(super::resolve_in_path("code.cmd", &path, ".CMD").is_none());
        assert!(super::resolve_in_path("nope", &path, ".CMD").is_none());
        let _ = std::fs::remove_dir_all(&bin);
    }

    #[test]
    fn 따옴표로_묶은_경로는_한_덩어리다() {
        let cmd = super::editor_command(r#""C:\Program Files\Notepad++\notepad++.exe" -multiInst"#);
        assert_eq!(
            cmd.get_program(),
            r"C:\Program Files\Notepad++\notepad++.exe"
        );
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(args, ["-multiInst"]);
        assert_eq!(
            super::split_command_line("vim  -c 'set nu'"),
            ["vim", "-c", "set nu"]
        );
    }

    #[test]
    fn 인자가_붙은_편집기를_나눈다() {
        let cmd = super::editor_command("code --wait");
        // Windows 는 PATH 에 VS Code 가 있으면 `...\bin\code.cmd` 로 풀린다(PATHEXT) — 이름만 본다
        let program = std::path::Path::new(cmd.get_program());
        assert_eq!(program.file_stem().and_then(|s| s.to_str()), Some("code"));
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(args, ["--wait"]);
        assert_eq!(super::editor_command("vi").get_args().count(), 0);
    }
}
