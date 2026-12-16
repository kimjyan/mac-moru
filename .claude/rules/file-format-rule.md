# 새 파일 형식 추가

Moru가 직접 그리는 형식을 하나 늘릴 때 바꿔야 하는 곳입니다. 하나라도 빠지면 미리보기는 되는데 상태 표시가 틀리거나, 처음 여는 탭이 텍스트가 되는 식으로 어긋납니다.

| # | 위치 | 할 일 |
|---|---|---|
| 1 | `crates/reader/src/` | 화면과 상관없는 읽기 함수. 테스트는 `crates/reader/tests/`에서 바이트로 만든 샘플로 |
| 2 | `crates/moru/src/macos/file.rs` `OpenFile::open` | 확장자로 갈라 `Rendered`를 만듦. 구조화 텍스트(JSON/XML/YAML/CSV 류)는 `structured.rs`의 `Kind::for_extension`에만 추가 |
| 3 | `file.rs` `Rendered` / `Rendered::html` / `Rendered::label` | 새 변형이면 HTML 그리기와 상태 표시 이름 |
| 4 | `file.rs` `initial_mode` | 미리보기를 먼저 보여 줄지 |
| 5 | `strings.rs` | 화면에 보이는 글자 (한국어·영어) |
| 6 | `README.md` "파일 보기" | 지원 형식 목록 |

## 지켜야 할 것
- **텍스트 탭은 파일 그대로** 보여 줍니다. 정리(beautify)·색칠은 미리보기에서만 합니다. YAML은 색만 칠합니다.
- 통째로 읽어야 하는 형식은 크기 상한을 둡니다 (`MAX_MARKDOWN_BYTES` 8 MiB, `MAX_HWP` 64 MiB, 표 `MAX_TABLE_ROWS` 1만 줄). 넘거나 읽다 실패하면 `None`을 돌려 **Quick Look으로 넘깁니다.** 오류 창을 띄우지 않습니다.
- 압축·인코딩·문서 형식은 macOS 프레임워크(Compression, CoreFoundation, PDFKit)로 풉니다. 서드파티 크레이트는 쓰지 않습니다.
- SVG처럼 Quick Look이 더 잘 그리는 형식은 일부러 넘깁니다. 그런 결정은 코드에 한 줄 주석으로 남깁니다.
- `packaging/Info.plist`는 `public.data`(모든 파일)를 `Alternate`로 받으므로 형식을 추가해도 고칠 필요가 없습니다.
