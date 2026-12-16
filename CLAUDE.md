# CLAUDE.md

이 레포에서 Claude Code가 따르는 규칙입니다. 사람이 작업할 때도 같은 규칙을 따릅니다.

@.claude/memory/WORKFLOW.md
@.claude/memory/GIT_STRATEGY.md
@.claude/memory/ENGINEERING.md
@.claude/memory/TESTING.md

## Rules (필요할 때 읽기)

- `.claude/rules/file-format-rule.md` — 새 파일 형식을 추가할 때 고칠 곳, 크기 상한과 Quick Look 넘기기
- `.claude/rules/preview-drop-rule.md` — 미리보기 뷰(WKWebView, PDFView, Quick Look)와 끌어 놓기 함정
- `.claude/rules/packaging-rule.md` — `make app`, 서명, Info.plist 문서 형식, 설치
- `.claude/rules/objc2-rule.md` — `define_class!`·`unsafe` 주석, KVC, macOS 11 하한
- `.claude/rules/security-rule.md` — 믿을 수 없는 파일, 원격 이미지, 임시 파일, SSH 비밀번호는 키체인
- `.claude/rules/ui-rule.md` — 다크 모드 깜빡임, 단축키, 탭과 분할

## 프로젝트

Moru는 읽기 전용 macOS 파일 뷰어입니다. 미리보기, 텍스트, 16진수 세 가지로 파일을 봅니다. Rust로 쓰고 AppKit은 objc2로 부릅니다.

- `crates/reader`: 화면과 상관없는 파일 읽기 (쪽 단위 읽기, 인코딩, 16진수, ZIP, 한글 문서). 테스트는 `crates/reader/tests/`.
- `crates/moru`: macOS 앱 (`src/macos/`). 화면에 보이는 글자는 모두 `strings.rs`에 한국어·영어로 둡니다.
- 제품 방향은 `PRODUCT.md`, 디자인 규칙은 `DESIGN.md`를 따릅니다.
- 설계와 계획 문서는 `docs/superpowers/specs/`, `docs/superpowers/plans/`에 둡니다.

## 명령

```bash
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
make app          # dist/Moru.app 빌드 (macOS 11 이상)
```
