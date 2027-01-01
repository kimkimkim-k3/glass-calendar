# 🪟 유리 캘린더 (Glass Calendar)

리퀴드 글래스 스타일의 월간 캘린더 데스크톱 앱입니다. 흐르는 색 배경 위 반투명 유리 패널, 부드러운 전환 효과와 WebGL 셰이더 배경을 갖춘 Windows용 플래너입니다.
단일 HTML 파일로 만들어진 원본을 [Tauri v2](https://v2.tauri.app/)로 감싸 Windows 네이티브 앱(`.exe` / `.msi`)으로 제공합니다.

## 다운로드 및 설치 (GitHub Releases)

1. 이 저장소 오른쪽의 **Releases** → 최신 릴리스(`v0.1.0`)로 이동합니다.
2. 아래 설치 파일 중 하나를 내려받습니다.
   - **`Glass.Calendar_0.1.0_x64-setup.exe`** (NSIS 설치 프로그램, 추천 — 약 1.9 MB, WebView2 런타임도 함께 설치)
   - `Glass.Calendar_0.1.0_x64_ko-KR.msi` (MSI 설치 패키지 — 약 2.9 MB, 한국어 설치 UI)
3. 내려받은 파일을 실행하고 안내에 따라 설치합니다.
4. Windows에서 **Windows의 PC 보호** 파란 경고 창(SmartScreen)이 뜨면 **추가 정보 → 실행**을 누릅니다.
   이 앱은 코드 서명 인증서가 없는 개인 프로젝트라서 처음 실행할 때 한 번 경고가 나타날 수 있습니다.

> 설치 없이 사용하고 싶다면 저장소의 `dist/index.html`을 브라우저(Chrome/Edge 등)에서 열어도 그대로 동작합니다.

## 사용 방법

- **날짜 클릭**: 오른쪽에 그 날짜의 일정 목록이 표시됩니다. 같은 날짜를 다시 클릭하면 새 일정 창이 열립니다.
- **일정 추가 / 수정 / 삭제**: 오른쪽 아래 **일정 추가** 버튼 또는 일정 항목을 클릭합니다. 삭제는 **삭제** 버튼을 두 번 눌러 확인합니다.
- **반복 일정**: 매일·매주·매월·매년 반복과 반복 종료일을 지정할 수 있고, 반복 일정을 수정할 때는 **이 날짜만 삭제**로 예외 처리할 수 있습니다.
- **보기 전환**: 상단 `‹` `›`로 달 이동, **오늘**로 오늘 날짜로 이동, **주 보기 / 월 보기** 전환, 달력 위 좌우 스와이프(드래그)로 달 넘기기.
- **검색**: 오른쪽 검색창에 제목 일부를 입력하면 반복 일정까지 포함해 찾아 줍니다.
- **테마**: `자동 / 밝게 / 어둡게` 화면 모드와 `바다 / 노을 / 숲` 색 테마를 고를 수 있습니다.

## 데이터 저장 및 백업

- 일정과 설정은 계정 동기화 없이 **이 PC의 앱 저장소(`localStorage`)** 에만 저장됩니다. 앱을 껐다 켜도 유지됩니다.
- **백업 저장**: 오른쪽 아래 **백업 저장** 버튼을 누르면 `calendar-backup.json` 파일이 저장됩니다.
- **백업 불러오기**: **백업 불러오기**로 이전에 저장한 JSON 파일을 선택하면 일정이 복원·병합됩니다.
- 앱을 삭제(제거)하거나 웹뷰 데이터를 초기화하면 저장된 일정도 함께 사라지므로, 중요한 일정은 백업 파일을 만들어 두세요.

## 그래픽 (WebGL)

- WebGL을 사용할 수 있으면 캔버스 셰이더로 유리 패널 굴절 배경이 그려지고, 사용할 수 없으면 CSS 그라데이션 배경으로 자동 대체됩니다.
- Windows 설정에서 **애니메이션 효과 줄이기**가 켜져 있으면 모션이 최소화됩니다.
- 글꼴은 IBM Plex Sans KR(Google Fonts)을 불러오며, 오프라인일 때는 시스템 글꼴로 표시됩니다.

## 프로젝트 구조

```
.
├─ dist/
│  └─ index.html            # 앱 화면 (유리 캘린더 단일 HTML)
├─ src-tauri/
│  ├─ Cargo.toml            # Tauri v2 (Rust)
│  ├─ build.rs
│  ├─ tauri.conf.json       # 창 크기·번들(NSIS/MSI)·아이콘 설정
│  ├─ capabilities/default.json
│  ├─ icons/                # 앱 아이콘 (.ico, .png)
│  └─ src/main.rs, lib.rs
├─ .github/workflows/release.yml   # GitHub Actions 자동 빌드·배포
└─ README.md
```

## 빌드 및 릴리스

- **자동 릴리스**: `v*` 태그(예: `v0.1.0`)를 푸시하면 GitHub Actions(`windows-latest`)가 Tauri CLI로 빌드해 `.exe`(NSIS)와 `.msi` 설치파일을 GitHub Release에 자동 업로드합니다. Actions 탭에서 **Release** 워크플로를 직접 실행(`workflow_dispatch`)할 수도 있습니다.
- **로컬 빌드** (Windows + Rust + Node.js 필요):

  ```powershell
  npm install -g @tauri-apps/cli@v2
  tauri build
  ```

  결과물은 `src-tauri/target/release/bundle/nsis/` 와 `bundle/msi/` 에 생성됩니다.

## 원본

- 원본 화면·모션·셰이더는 단일 HTML(`dist/index.html`)을 그대로 유지했습니다.
- Tauri/WebView2처럼 `window.claude`가 없는 환경에서도 **백업 저장** 버튼이 보이도록, 기존 `#export` 버튼에 `Blob` 다운로드 동작만 최소한으로 추가했습니다.
