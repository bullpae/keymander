# Configuration Reference

## 1. 파일 위치

| OS | 경로 |
|----|------|
| Linux | `~/.config/kmd/config.toml` |
| macOS | `~/Library/Application Support/kmd/config.toml` |
| Windows | `%APPDATA%/kmd/config.toml` |
| 포터블 모드 | 실행 파일 옆 `kmd-data/config.toml` |

확인: `kmd config path`

> **설정 파일이 없을 때**: brew·apt·dnf 설치는 설정 파일을 만들지 않는다. 그때는
> 코드 기본값(`Config::default()`)으로 동작하며, 키맵은 vim-nav 프리셋이 그대로
> 적용되지만 `global_hotkey`는 **빈 값**이라 Alt+Space가 등록되지 않는다.
> 예시 설정(`$(brew --prefix)/share/keymander/config.example.toml`, deb/rpm은
> `/usr/share/keymander/config.example.toml`)을 복사하면 `alt+space`가 들어간다.
> winget·포터블 배포본은 첫 실행 때 exe 옆 `config.default.toml`을 복사해 둔다
> (`crates/kmd-core/src/config/persist.rs` `seed_config`).

> **읽히지 않는 키**: 아래 키들은 설정 파일·`kmd config get/set`·TUI F2 화면에
> 있지만 **지금 코드가 읽지 않는다.** 바꿔도 동작이 변하지 않는다.
> - `[keybindings]` `quit`·`next`·`prev`·`select`·`toggle_preview` — TUI 키는
>   코드에 고정돼 있다(`src/tui/app/input.rs`)
> - `launcher.index_directories` — 폴더는 늘 인덱싱된다
> - `[[launcher.web_services]]` — 사용자 웹 서비스 (§6)
> - `general.theme` 는 데스크톱에만 적용된다. TUI는 고정 색이다

---

## 2. 설정 구조 개요

```mermaid
graph TB
    ConfigToml["config.toml"] --> General["[general]\nrender_fps, show_preview\npreview_width_percent, theme\nemoji_icons, reset_ime_on_launch, editor"]
    ConfigToml --> Launcher["[launcher]\nfile_search_provider, max_results\nsearch_depth, search_paths\nignore_patterns, ignore_extensions\nquit_on_launch\nindex_directories, scan_drives\ndrive_scan_depth"]
    ConfigToml --> KindWeights["[launcher.kind_weights]\ndirectory, app, file\nexecutable, system_cmd, web_search"]
    ConfigToml --> Keymap["[launcher.keymap]\nbackend, kanata_path\nprofile_dir, active_profile"]
    ConfigToml --> Keybindings["[keybindings]\nglobal_hotkey, toggle_keymap"]
```

> TUI에서 **F2** 키를 눌러 설정 모달에서 대화형으로 편집할 수 있습니다.

---

## 3. 전체 기본 설정

```toml
[general]
render_fps = 30              # TUI 렌더링 FPS
show_preview = true          # 미리보기 패널 표시 여부
preview_width_percent = 40   # 미리보기 패널 너비 (%)
theme = "default"            # 데스크톱 테마 (TUI는 무시)
emoji_icons = true           # 이모지 아이콘 (false = ASCII 폴백)
reset_ime_on_launch = true   # (Desktop) 실행 시 IME를 영문 모드로 시작
renderer = "auto"            # (Desktop) auto | software | gpu — VM/원격 데스크톱은 software 권장
brand_icons = "color"        # (Desktop) color = 풀컬러 로고 | mono = 테마 틴트 단색 글리프
window_transparency = "auto" # (Desktop) auto = 투명 창(리사이즈 없음) | off = 불투명 + 리사이즈
# editor = "code"            # 외부 에디터 (미설정 시 $EDITOR → vi/notepad)

[launcher]
file_search_provider = "auto"     # 파일 검색 프로바이더
# everything_path = "C:\\Program Files\\Everything\\es.exe"
# search_paths = ["D:\\Util"]   # 추가 검색 폴더 — 기본 사용자 폴더에 더해짐 (:scope로 관리)
max_results = 5000                # 파일 프로바이더 최대 결과 수
search_depth = 4                  # 최대 재귀 탐색 깊이
# ignore_patterns = ["plugins"]  # 추가 제외 폴더 이름 — 기본 제외 목록에 더해짐
# ignore_extensions = ["cat", "inf", "sf"]   # 파일 확장자로 제외
quit_on_launch = true             # 실행 후 kmd 자동 종료
index_directories = true          # (현재 읽히지 않음 — 폴더는 늘 포함)
scan_drives = false               # 드라이브 루트 자동 스캔 (C:\, D:\ 등)
drive_scan_depth = 2              # 드라이브 루트 스캔 깊이

# 검색 결과 우선순위 가중치 (0-100, 높을수록 상위 노출)
[launcher.kind_weights]
directory = 80
app = 70
file = 50
executable = 40
system_cmd = 30
web_search = 20

[keybindings]
global_hotkey = ""                # 데몬 글로벌 핫키 (Windows/macOS). 예시 설정은 "alt+space"
toggle_keymap = "ctrl+alt+k"      # daemon keymap on/off
# quit / next / prev / select / toggle_preview 는 받아 두기만 하고 읽지 않는다
```

---

## 4. 설정 항목 상세

### 4.1 [general]

| 키 | 타입 | 기본값 | 설명 |
|----|------|--------|------|
| render_fps | u64 | 30 | TUI 렌더링 FPS (1-60) |
| show_preview | bool | true | 미리보기 패널 표시 |
| preview_width_percent | u16 | 40 | 미리보기 너비 비율 (20-80) |
| theme | String | "default" | 데스크톱 테마: `default`(=`midnight`)·`obsidian`·`snow`·`rose_pine`·`nord`. 모르는 이름은 midnight. **TUI는 이 값을 읽지 않는다** |
| font_size | f32 | 16.0 | (Desktop) 기본 글자 크기 px, 12–32 |
| visible_rows | usize | 8 | (Desktop) 보이는 결과 줄 수, 4–20 |
| emoji_icons | bool | true | 이모지 아이콘 (false = ASCII 폴백) |
| reset_ime_on_launch | bool | true | (Desktop) 런처 오픈 시 IME를 영문 모드로 시작 (Windows·macOS. Linux는 효과 없음) |
| renderer | String | "auto" | (Desktop) 렌더러 선택. `software`는 GPU 어댑터 프로빙을 생략하고 tiny-skia로 직행 — VM·원격 데스크톱·가상 GPU 환경에서 부팅이 빨라지고 입력 지연이 줄 수 있다. `gpu`는 wgpu 강제. 환경변수 `ICED_BACKEND`가 설정돼 있으면 그쪽이 우선 |
| window_transparency | String | "auto" | (Desktop) `auto`는 투명 창을 써서 창 높이를 고정한다 — 결과가 생기고 사라질 때 창 리사이즈가 없으므로 컴포지터가 이전 프레임을 늘려 합성하는 "화면 찢어짐"이 발생하지 않고, 카드 라운드를 직접 그려 플랫폼 간 UI가 같아진다. Windows는 DirectComposition 스왑체인으로 알파를 합성한다(HWND 스왑체인은 `alpha_modes=[Opaque]`라 불가). 소프트웨어 렌더러(`renderer="software"`)에서는 자동으로 `off`로 폴백. 빈 영역이 검게 보이면 `off`로 되돌린다(불투명 창 + 리사이즈). 긴급 시 환경변수 `KMD_NO_TRANSPARENT=1` |
| brand_icons | String | "color" | (Desktop) 브랜드 아이콘 스타일. `color`는 공식 풀컬러 로고 PNG, `mono`는 Simple Icons 단색 글리프를 테마 teal로 틴트해 시스템 아이콘과 톤을 통일. `:set`의 "Brand Icons" 토글과 동일. 글리프 없는 서비스(grok/daum/papago)는 시스템 아이콘으로 폴백 |
| editor | String? | None | 외부 에디터 ($EDITOR 폴백) |

### 4.2 [launcher]

| 키 | 타입 | 기본값 | 설명 |
|----|------|--------|------|
| file_search_provider | String | "auto" | 파일 검색 백엔드 |
| everything_path | Path? | None | es.exe 경로 (Windows) |
| search_paths | Vec\<Path\> | [] | **추가** 검색 폴더. `include_user_folders`가 켜져 있으면 기본 사용자 폴더에 더해진다. 런처 `:scope`·`kmd scope add`로 관리 (docs/18) |
| include_user_folders | bool | true | OS가 알려주는 **실제** 바탕 화면·문서·다운로드 위치(Windows는 OneDrive 백업으로 옮겨진 위치 포함) + OneDrive 루트(개인·회사)를 범위에 포함. **이 키 없이 `search_paths`만 적힌 예전 설정은 적힌 목록만 쓴다**(옛 "대체" 의미 유지). `:scope`로 처음 바꿀 때 같은 범위의 새 형식으로 자동 전환 |
| hidden_user_folders | Vec\<Path\> | [] | 범위에서 뺀 기본 사용자 폴더 (`:scope`에서 Ctrl+Del) |
| max_results | usize | 5000 | 최대 인덱스 항목 수 |
| search_depth | usize | 4 | 최대 재귀 디렉토리 탐색 깊이 |
| ignore_patterns | Vec\<String\> | [] | **추가로** 무시할 폴더 이름(정확히 일치, 와일드카드 없음). `use_default_ignores`가 켜져 있으면 기본 목록(`.git`·`node_modules`·`AppData` 등 36개)에 더해진다 |
| use_default_ignores | bool | true | 기본 제외 폴더 목록을 함께 쓴다. **이 키 없이 `ignore_patterns`만 적힌 예전 설정은 적힌 목록만 쓴다**(옛 "대체" 의미 유지) |
| ignore_extensions | Vec\<String\> | [] | 무시할 **파일 확장자**(`cat`·`.cat`·`*.cat`, 대소문자 무시). 파일에만 적용되고 폴더는 남는다. 본문 인덱스도 같은 규칙 |
| quit_on_launch | bool | true | 실행 후 kmd 종료 (런처 모드) |
| index_directories | bool | true | **현재 읽히지 않음** — 폴더는 값과 무관하게 인덱싱된다 |
| scan_drives | bool | false | 드라이브 루트 자동 스캔 |
| drive_scan_depth | usize | 2 | 드라이브 루트 스캔 깊이 |
| index_refresh_minutes | u64 | 360 | 데몬이 전체 인덱스를 다시 만드는 주기(분). 0 = 끔 |
| web_services | Vec\<WebService\> | [] | **현재 읽히지 않음** — §6 참고 |
| multi_llm_providers | Vec\<String\> | chatgpt,claude,… | `@llm` 대상 LLM |
| multi_llm_prefixes | Vec\<String\> | @llm,@ll,… | `@llm` 별칭 |
| llm_autopilot | bool | false | LLM 자동 제출(데몬 키 주입, Windows). `@gpt`/`@claude`는 Enter, `@gemini`는 붙여넣기+Enter를 전경창 검증 후 주입. `@@ <질문>`으로 이어서 질문. 자동 키 주입이라 opt-in (docs/09) |

### 4.2.0 [launcher.route] — `:map` (`:길`) 카카오맵 길찾기 (docs/20)

| 키 | 타입 | 기본값 | 설명 |
|----|------|--------|------|
| use_location | bool | true | 출발지를 안 적으면 현재 위치(OS 위치 서비스, 데몬이 메모리에만 보관)에서 출발. **Windows·macOS만** — Linux는 현재 위치를 못 얻으니 `origin`을 정하거나 출발지를 직접 적는다 |
| origin | String? | 없음 | 현재 위치를 못 얻었거나 `use_location = false`일 때의 출발지 (내 장소 이름) |
| places | Map\<String, String\> | {} | 내 장소: 이름 = "위도,경도" (`[launcher.route.places]`) |
| kakao_key_file | Path? | `~/.config/nextmove/kakao.env` | 처음 가는 곳의 후보 검색용 카카오 REST 키 파일. 환경 변수 `KAKAO_REST_API_KEY`가 먼저 |

### 4.2.1 [launcher.content_search] — 문서 본문 검색 (docs/15)

파일 이름이 아니라 **내용**으로 찾는 FTS5 인덱스. 스캔 범위는 `search_paths` +
`ignore_patterns` + `ignore_extensions` + `search_depth`를 그대로 공유한다. 데몬이 인덱스 리프레시
주기(`index_refresh_minutes`)마다 증분 갱신하고(mtime+size 불일치만 재인덱싱),
**파일 변경도 실시간 감시**(notify, 500ms 디바운스)해 곧바로 반영한다.
데몬이 없으면 `kmd index --rebuild`가 함께 갱신한다.
검색: 런처(데스크톱/TUI)에서 **`?질의`** 또는 `:grep 질의`, CLI는 `kmd grep <질의>`.
`?`만 입력하면 검색 범위 밖에서 최근 활동이 활발한 폴더를 제안하며
(Enter = search_paths에 추가), CLI로는 `kmd index --suggest`.

| 키 | 타입 | 기본값 | 설명 |
|----|------|--------|------|
| enabled | bool | true | 본문 인덱싱 활성화 |
| max_file_kb | u64 | 1024 | 파일당 크기 상한 (KB) — 초과 파일 제외 |
| extensions | Vec\<String\> | [] | 비우면 내장 기본 목록(플레인 텍스트·소스코드). 지정 시 통째로 대체 (점 없이: ["md","txt"]) |
| max_files | usize | 20000 | 본문 인덱스 대상 파일 수 상한 |

- 인코딩: UTF-8 우선, 실패 시 EUC-KR/CP949 자동 폴백 (legacy 한국어 텍스트)
- 바이너리는 NUL 스니핑으로 배제, 숨김 파일 제외
- 저장 위치: `<data_dir>/kmd.db` (content_files + content_fts 테이블)
- 한국어는 공백 단위 토큰 + 접두어 매칭 — 어절 중간 부분어("고용보험료"에서
  "보험료")는 현재 미지원, 재현율 부족 시 형태소 색인 도입 예정 (docs/15 P4)

### 4.2.2 [launcher.file_search] — 파일 검색 엔진 (docs/22)

`max_results` 할당량 없이 검색 폴더 안 파일·폴더를 모두 색인한다. 색인은 스냅숏 파일로 남고
런처는 그 파일을 매핑만 해서(40만 개 0.1ms 안팎) 직접 검색한다 — 데몬과 통신하지 않는다.
런처를 열 때마다 폴더 수정 시각을 확인해 바뀐 폴더만 다시 읽는다(열 때 대조).

| 키 | 타입 | 기본값 | 설명 |
|----|------|--------|------|
| engine | String | "auto" | `"auto"` = 새 엔진으로 파일 검색(스냅숏이 없거나 깨지면 옛 엔진), `"off"` = 옛 엔진만. v0.19.0 까지의 기본값 `"legacy"` 는 `"auto"` 로 읽는다 |
| max_files | usize | 1000000 | 파일 수 안전 상한. 넘으면 로그에 "색인 불완전". 폴더는 세지 않는다 |

- v0.19.1 부터 기본으로 켜진다. 스냅숏은 데몬이 시작할 때(또는 `kmd index --rebuild`) 만들고, 그 전까지는 옛 엔진으로 검색한다
- 끄는 법: `kmd config set launcher.file_search.engine off`
- 확인: `kmd index --stats` 의 "File search"(어느 엔진으로 검색 중인지)·"File index"(세대·폴더·파일 수·검색 폴더별 상태) 줄
- 비교: `kmd index --golden` — 실행 이력의 항목마다 질의(앞 세 글자·첫 단어·머리글자)를 만들어
  옛 엔진과 새 엔진에서 몇 위에 오는지 1위·3위 안 비율로 보여 준다
- 켜면 순위도 바뀐다: 앱·실행 파일·폴더·파일을 이름 일치 품질 중심의 한 공식으로 매긴다(docs/22 §3.7)
- 저장 위치: 로밍되지 않는 사용자 데이터 폴더 `filesearch/` (Windows `%LOCALAPPDATA%\kmd\filesearch`,
  macOS `~/Library/Application Support/kmd/filesearch`). 포터블 모드여도 포터블 폴더에 두지 않는다
- FAT32·exFAT·네트워크 볼륨(UNC·매핑된 드라이브, SMB·NFS)은 폴더 시각을 믿을 수 없어 열 때 대조에서 빠지고
  데몬의 5분 갱신에서 폴더를 전부 다시 나열한다

### 4.3 [launcher.kind_weights]

검색 결과 우선순위 가중치 (0-100). 높을수록 검색 결과에서 상위에 노출됩니다.
F2 설정 모달의 **Priority** 탭에서 슬라이더로 조절 가능합니다.

| 키 | 타입 | 기본값 | 설명 |
|----|------|--------|------|
| directory | u32 | 80 | 폴더 우선순위 |
| app | u32 | 70 | 애플리케이션 우선순위 |
| file | u32 | 50 | 파일 우선순위 |
| executable | u32 | 40 | PATH 실행파일 우선순위 |
| system_cmd | u32 | 30 | 시스템 명령 우선순위 |
| web_search | u32 | 20 | 웹 검색 우선순위 |

### 4.4 file_search_provider 자동 감지

`crates/kmd-core/src/index/files.rs` `detect_provider` 기준:

```mermaid
flowchart TD
    Auto["auto (기본)"] --> EverythingCheck{"Windows + Everything(es.exe) 있음?"}
    EverythingCheck -- Yes --> UseEverything["everything"]
    EverythingCheck -- No --> FdCheck{"fd / fdfind 설치?"}
    FdCheck -- Yes --> UseFd["fd"]
    FdCheck -- No --> MacCheck{"macOS?"}
    MacCheck -- Yes --> UseMdfind["mdfind (Spotlight)"]
    MacCheck -- No --> LocateCheck{"plocate / locate 설치?"}
    LocateCheck -- Yes --> UseLocate["locate"]
    LocateCheck -- No --> UseBuiltin["builtin (직접 폴더 순회)"]
```

`winfs`는 자동으로 고르지 않는다 — 명시했을 때만 쓴다. 명시한 값의 도구가 없으면
(예: `fd`인데 fd 미설치) 위 자동 감지로 넘어간다. v0.19.1부터는 기본으로 켜진
새 파일 검색 엔진(§4.2.2)이 이 프로바이더보다 우선한다.

| 값 | 설명 | 플랫폼 |
|----|------|--------|
| `auto` | 자동 감지 (위 우선순위) | 전체 |
| `builtin` | 검색 폴더를 직접 순회 (walkdir) | 전체 |
| `fd` | fd / fdfind | 전체 (설치 필요) |
| `everything` | voidtools Everything (es.exe) | Windows |
| `winfs` | PowerShell Get-ChildItem | Windows |
| `mdfind` | Spotlight (mdfind) | macOS |
| `locate` | plocate / mlocate | Linux |

### 4.5 [launcher.keymap]

| 키 | 타입 | 기본값 | 설명 |
|----|------|--------|------|
| backend | String | "kanata" | `kmd keymap start`가 띄울 외부 백엔드 (kanata만 지원). 데몬의 내장 키맵은 이 값을 보지 않는다 |
| kanata_path | Path? | None | kanata 바이너리 경로 (None = PATH에서 탐색) |
| profile_dir | Path? | None | 프로파일 디렉토리 (None = `config_dir/keymap`) |
| active_profile | String | "vim-nav" | 활성 프로파일. 데몬은 이름에 `none`이 들어 있으면 끔, `minimal`이면 minimal, **그 밖의 모든 이름은 vim-nav**로 읽는다(`keymap.rs` `profile_kind`). kanata는 같은 이름의 `.kbd` 파일을 연다 |
| stats | bool | false | 손버릇 통계 — 데몬이 레이어 수 사용·맨 화살표·트리거 홀드 시간을 **횟수로만** 센다(글자는 안 셈). `kmd keymap stats on/off` 로도 바꾼다 ([19](19_key_stats.md)) |
| stats_sync | path | (없음) | 손버릇 통계를 내보낼 공유 폴더 — 데몬이 저장할 때마다 `kmd-keystats-<기기>.json` 을 쓴다. `kmd keymap stats sync <폴더\|off>` ([19 §6](19_key_stats.md)) |

```toml
[launcher.keymap]
backend = "kanata"
# kanata_path = "C:\\Users\\you\\bin\\kanata.exe"
# profile_dir = "C:\\Users\\you\\.config\\kmd\\keymap"
active_profile = "vim-nav"
```

**내장 프리셋** (데몬 기준, `crates/kmd-core/src/keymap.rs` `effective_keymap`):
- `vim-nav` (기본) — CapsLock 홀드 → nav 레이어 (0.13.0~, docs/13)
  - HJKL 화살표 · N/M PageUp/Down · I/O 단어 이동(2탭 = 줄 처음/끝) ·
    `.`/`/` Backspace/Delete · Space → kmd-desktop · `;` → kmd-desktop 메모(`:m`)
  - CapsLock 짧은 탭 = 무동작 (`tap_action = "Hangul"`로 되돌릴 수 있음)
  - RAlt 짧은 탭 = 한/영, RAlt 홀드 → 마우스 레이어 (아래 참조)
  - 트리거를 `LAlt`로 바꾸면 Windows에서 CapsLock 모드탭(탭 = CapsLock, 홀드 = Ctrl)이 더해진다
- `minimal` — 내장 레이어 없음. CapsLock을 직접 정의하지 않았으면 Windows는
  모드탭(탭 = Esc, 홀드 = Ctrl), macOS·Linux는 CapsLock → Esc 리맵이 더해진다
- `none` — 키맵 전체 끔. `global_hotkey`는 프로필과 무관하게 등록된다
- 모든 프로필에 `Shift+Space` → 한/영 콤보가 더해진다(직접 정의하면 그것을 쓴다)

사용자가 적은 레이어·매핑은 프리셋 위에 키 단위로 병합된다. 프리셋 없이 처음부터
짜려면 `minimal`을 쓴다.

kanata 프로필: `kmd keymap init vim-nav` (또는 `minimal`)이 `profile_dir`에 `.kbd`
파일을 만들고 `active_profile`을 그 이름으로 바꾼다. `kmd keymap start`로 kanata를
띄운다. kanata vim-nav 프로필은 CapsLock·RAlt 레이어가 같지만 `Alt+Space`는 없고,
단어 이동이 `Ctrl+←/→`·2탭 `Home/End`라 macOS에는 맞지 않는다. 한 기기에서 데몬
키맵과 kanata를 함께 켜지 않는다. 프리셋 목록: `kmd keymap list-presets`

#### 마우스 레이어 (RAlt 홀드)

홀드 손(오른엄지)과 조작 손(왼손)을 분리한 배치. 짧게 탭하면 한/영 전환
(Windows 한국어 배열의 물리 오른쪽 Alt = 한/영 키, macOS도 같은 자리로
통일 — 2026-08-12부터 한/영 주 경로. CapsLock 탭 한영은 폐지).

| 키 | 기능 |
|----|------|
| E / S / D / F | 포인터 ↑ ← ↓ → (시간 가속: 180→1300px/s) |
| W / R | 좌 / 우 클릭 — 이동 클러스터 왼쪽/오른쪽 = 버튼 좌/우 |
| T / G | 휠 ↑ / ↓ — 위 키 = 위로, 아래 키 = 아래로 |
| Space | 좌클릭 — 누르고 있으면 드래그 (엄지 담당) |
| J / K / L | 좌 / 우 / 중 클릭 (오른손 병행용 별칭) |
| LShift 홀드 | 저속 정밀 모드 (×0.25) |
| 그 외 | 차단 (오타 방지) |

이동축이 **ESDF**인 이유: WASD는 검지를 D에 묶어 타이핑 홈포지션(검지 F)을
한 칸 어긋나게 만든다. ESDF는 손을 홈에 둔 채로 조작되고, 덤으로
Q/W/R/T/A/G/Z/X/C/V/B가 확장 자리로 열려 클릭·휠을 같은 손에 붙일 수 있다.
클릭·휠은 이동 클러스터 기준의 공간 대응(2026-08-12): W/R가 이동열(E)의
왼쪽·오른쪽이라 마우스 버튼 좌/우와 일치하고, 휠 T/G는 검지 세로열이라
"위 키=위로"가 직관적이다. Space 좌클릭을 남긴 것은 드래그 때문 —
W(약지)는 S(←이동)와 같은 손가락이라 클릭 홀드 중 왼쪽 이동이 불가능하다.

> WASD와 ESDF는 병행할 수 없다. S가 (아래 → 왼쪽), D가 (오른쪽 → 아래)로
> 의미가 뒤집혀 서로 덮어쓴다. 되돌리는 방법은 아래 커스터마이징 절 참고.

#### tap-hold(모드탭) 커스터마이징

nav 레이어 트리거가 CapsLock(기본)인 동안 CapsLock 모드탭을 적으면 둘이 같은 키를
두고 다툰다 — 트리거를 `LAlt` 등으로 바꾼 뒤에 쓴다.

```toml
[launcher.keymap.tap_holds.CapsLock]
tap = "CapsLock"    # 짧게 탭했을 때 (생략 시 무동작)
hold = "LCtrl"      # 홀드 중 다른 키와 조합할 수정자
timeout_ms = 200    # tap 판정 시간
```

#### 마우스 레이어 커스터마이징

`mouse:` 접두어 액션을 레이어 매핑에 쓸 수 있다:
`mouse:up/down/left/right`(이동), `mouse:click/rclick/mclick`(버튼),
`mouse:wheel-up/wheel-down`(휠), `mouse:slow`(저속 모드).

기본 배치 위에 병합되며, 지정하지 않은 키는 기본값이 그대로 남는다.
따라서 이동축을 통째로 바꿀 때는 **기본 이동키 4개(E/S/D/F)를 전부 덮어써야**
한다 — 남겨두면 옛 키가 계속 포인터를 움직인다. 무동작 액션은 없으므로,
비우고 싶은 키는 다른 기능으로 돌려준다.

WASD로 되돌리는 예 (E/F는 휠로 재활용):

```toml
[launcher.keymap.layers.mouse]
trigger = "RAlt"
[launcher.keymap.layers.mouse.mappings]
W = "mouse:up"
A = "mouse:left"
S = "mouse:down"
D = "mouse:right"
E = "mouse:wheel-up"    # 기본 이동 매핑을 덮어써 잔상 제거
F = "mouse:wheel-down"
```

### 4.6 [keybindings]

| 키 | 기본값 | 설명 |
|----|--------|------|
| toggle_keymap | ctrl+alt+k | 데몬 키맵 일시 끄기/켜기 (Windows·macOS) |
| global_hotkey | (빈 값) | 데몬이 kmd-desktop을 띄울 전역 핫키 (Windows·macOS). 예시·winget·포터블 설정은 `alt+space`. Linux 데몬은 키 훅이 없어 등록하지 못한다 — 데스크톱 환경 단축키로 연결 |
| quit | ctrl+c | **읽히지 않음** — TUI 종료는 Ctrl+C·Esc 고정 |
| next | down | **읽히지 않음** — ↓ 고정 |
| prev | up | **읽히지 않음** — ↑ 고정 |
| select | enter | **읽히지 않음** — Enter 고정 |
| toggle_preview | ctrl+p | **읽히지 않음** — Ctrl+P 고정 |

> **참고**: TUI의 Ctrl+Space(한/영 입력 전환)도 코드에 고정돼 있다.

### 4.7 [clipboard] — 클립보드 히스토리 (docs/12)

데몬이 시스템 클립보드 변화를 수집해 링 버퍼에 쌓고, `clip:N` 레이어 바인딩이
n번째 최근 항목을 현재 전경 앱에 붙여넣는다 (macOS Cmd+V / Windows Ctrl+V 주입,
붙여넣기 후 원래 클립보드 자동 복원).

```toml
[clipboard]
history_enabled = false   # 수집 활성화 (기본 off — opt-in)
history_size = 50         # 링 버퍼 상한 (초과 시 오래된 것부터 밀림)
expire_minutes = 0        # 복사 후 이만큼 지나면 버림 (0 = 만료 없음)
```

| 키 | 기본값 | 설명 |
|----|--------|------|
| history_enabled | false | 히스토리 수집. **기본 off** — 클립보드는 비밀번호·토큰이 지나가는 통로라 수집 자체를 사용자가 켜게 한다(opt-in). Concealed 마크 제외는 **구현돼 있다**(아래) |
| history_size | 50 | 저장 개수 (1~1000) |
| expire_minutes | 0 | 복사한 지 이만큼(분) 지난 항목은 버린다. 0 이면 데몬이 꺼질 때까지 남는다. 터미널·브라우저에서 표시 없이 복사한 비밀번호·토큰이 오래 남지 않게 하려면 켠다 (예: 60) |

지금 쌓인 것을 바로 지우려면 `kmd daemon clip-clear` (시스템 클립보드는 그대로).

**프라이버시**: 히스토리는 **메모리에만** 산다(디스크 비저장). 1MB 초과 텍스트는
수집하지 않고, 내용은 로그에 남기지 않는다.

비밀번호 관리자가 "민감"으로 표시한 항목은 **수집 단계에서 건너뛴다** —
macOS는 `org.nspasteboard.ConcealedType`, Windows는
`ExcludeClipboardContentFromMonitorProcessing`을 본다
(`crates/kmd-daemon/src/clipboard.rs`). **Linux는 이 보호가 없고**, 수집은 되지만
붙여넣기 주입이 구현되지 않아 `clip:N`·`;` Enter가 동작하지 않는다
(`keybind/mod.rs` `inject_paste`). `;` 검색은 데스크톱 전용이다(TUI는 일반 검색으로 처리).
그래도 기본 off를 유지하는 이유는 플랫폼 마크를 **붙이지 않는** 앱이 있어
제외가 완전할 수 없기 때문이다.

**`clip:N` 매핑은 기본 프리셋에 없다** — 켜면 Alt+숫자를 가로채 Windows
브라우저의 탭 전환과 충돌하고, 히스토리가 opt-in이라 기본 매핑은 부적절하다.
히스토리를 켠 뒤 원하는 슬롯만 직접 매핑한다 (`N`=몇 번째 최근):

```toml
[launcher.keymap.layers.nav.mappings]
"1" = "clip:1"   # 트리거+1 = 최신 복사 항목 붙여넣기 (= P와 동일)
"2" = "clip:2"   # 트리거+2 = 두 번 전 복사 항목
"3" = "clip:3"
# 필요한 만큼 (근육 기억의 실용 상한은 9)
```

> macOS는 Cmd+숫자가 탭 전환이라 Alt+숫자가 비어 충돌이 없다. Windows는
> Alt+숫자가 일부 앱에서 탭/메뉴 단축이므로, 겹치지 않는 슬롯만 고르거나
> 다른 키에 매핑한다 (예: `"clip:2"`를 다른 키로).

### 4.8 [say] — 입버릇 영어 노출 (docs/21)

런처를 열 때 빈 입력이면 결과 아래(상태 줄)에 영어 문장 한 줄을 보이고, `:say` 로
타이핑 떠올리기를 한다. 문장은 `<data_dir>/say/deck.json` 에 입버릇(SayHabit)과 같은
필드로 저장한다.

```toml
[say]
enabled = false   # 기본 off — :say 첫 Enter 또는 kmd say on 으로 켠다
card = true       # 빈 입력 카드
pass_score = 0.8  # 타이핑 통과 기준 (0~1)
```

| 키 | 기본값 | 설명 |
|----|--------|------|
| enabled | false | 켜기. **기본 off** — 런처는 검색 도구이고 화면을 다른 사람이 볼 수 있다 |
| card | true | 빈 입력일 때 상태 줄 카드. 떠올리기 단계(상자 2 이상)는 한국어만 보이고 Tab 으로 영어를 연다 |
| pass_score | 0.8 | 이 점수 이상이면 통과. 통과해도 상자는 올리지 않고 3시간 미룬다 — 상자는 폰에서 말해야 오른다 |

---

### 4.9 [notes] — `:m` 메모·`:pomo` 뽀모도로 (docs/23)

```toml
[notes]
dir = "~/Dropbox/kmd-notes"   # 없으면 <data_dir>/notes (이 기기에만 저장)
focus_minutes = 25            # :pomo 집중 시간
break_minutes = 5             # :pomo 휴식 시간
```

폴더를 바꿀 때는 메모를 함께 옮기는 `kmd memo dir <폴더|off>` 를 쓴다. 정한 폴더가 없으면(드라이브 빠짐 등)
새로 만들지 않고 알린다.

## 5. CLI 설정 관리

### 5.1 kmd portable

```bash
kmd portable enable   # use kmd-data/ next to exe (portable mode)
kmd portable disable # use standard config/data dirs
```

### 5.2 kmd config

```mermaid
flowchart LR
    subgraph ReadOps ["읽기"]
        Path["kmd config path<br/>→ 설정 파일 경로"]
        Get["kmd config get key<br/>→ 값 출력"]
    end
    subgraph WriteOps ["쓰기"]
        Set["kmd config set key value<br/>→ 저장"]
        Edit["kmd config edit<br/>→ $EDITOR로 열기"]
    end
```

```bash
# 설정 파일 경로 확인
kmd config path
# → C:\Users\user\AppData\Roaming\kmd\config.toml

# 값 조회
kmd config get general.theme
# → default
# (get/set 가능한 키: crates/kmd-core/src/config/registry.rs 의 config_registry! 목록과
#  EXPLICIT_KEYS. font_size·visible_rows·renderer·clipboard.*·notes.*·route.*·
#  content_search.* 등은 get/set 대상이 아니다 — config.toml을 직접 고치거나 :set 사용.
#  launcher.prompt_templates 는 get 만 되고 set 은 `kmd prompt add/remove` 로 한다)

# 값 설정
kmd config set launcher.quit_on_launch true
# → Set launcher.quit_on_launch = true

# 에디터로 직접 편집
kmd config edit
# → notepad/vi/$EDITOR로 config.toml 열기
```

---

## 6. 커스텀 웹 서비스 — ⚠️ 현재 동작하지 않음

> `[[launcher.web_services]]`는 설정 구조체에 필드(`config/types.rs`)만 있고, 웹 접두어
> 파서(`crates/kmd-core/src/web/parsers.rs`)는 내장 목록만 본다. 아래처럼 적어도
> `@ddg`는 인식되지 않는다. 아래는 구현될 때의 형식 초안으로 남겨 둔다
> (docs/17 백로그).

config.toml에 `[[launcher.web_services]]` 배열로 추가(예정):

```toml
[[launcher.web_services]]
name = "DuckDuckGo"
prefixes = ["@ddg", "@duck"]
icon = "🦆"
url_template = "https://duckduckgo.com/?q={query}"
description = "DuckDuckGo 검색"

[[launcher.web_services]]
name = "MDN"
prefixes = ["@mdn"]
icon = "📗"
url_template = "https://developer.mozilla.org/search?q={query}"
description = "MDN Web Docs 검색"
```

`{query}` 자리에 검색어가 URL 인코딩되어 삽입됨.

### 6.1 웹 서비스 사용 흐름

```mermaid
sequenceDiagram
    actor User
    participant TUI
    participant WebModule as web.rs
    participant Browser as OS Browser

    User->>TUI: "@ddg rust tutorial"
    TUI->>WebModule: parse_web_query("@ddg rust tutorial")
    WebModule-->>TUI: (DuckDuckGo, "rust tutorial")
    TUI->>WebModule: build_search_url(service, "rust tutorial")
    WebModule-->>TUI: "https://duckduckgo.com/?q=rust+tutorial"
    TUI-->>User: 결과 표시: DuckDuckGo: "rust tutorial"

    User->>TUI: Enter
    TUI->>Browser: open_url(url)
    Browser-->>User: 브라우저에서 열림
```

---

## 7. 환경변수

| 변수 | 설명 |
|------|------|
| `EDITOR` / `VISUAL` | `kmd config edit`·`kmd memo edit`의 에디터. `general.editor`가 먼저, 그다음 `EDITOR`, `VISUAL` 순 |
| `KAKAO_REST_API_KEY` | `:map` 장소 검색용 카카오 키 (`kakao_key_file`보다 먼저) |
| `ICED_BACKEND` | 데스크톱 렌더러 강제 (`general.renderer`보다 우선) |
| `KMD_NO_TRANSPARENT` | 설정돼 있으면(값 무관) 데스크톱 투명 창을 끈다 |
| `KMD_E2E` | `1`이면 `cargo test`가 데몬 프로세스 E2E까지 돈다 (개발용) |
| `RUST_LOG` | 로깅 레벨 (e.g. `kmd_core=debug`) |

`KMD_CONFIG_DIR`·`KMD_DATA_DIR`는 구현돼 있지 않다 — 위치를 옮기려면 포터블 모드
(`kmd portable enable`)를 쓴다.
