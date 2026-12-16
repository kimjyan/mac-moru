# objc2로 AppKit 부르기

## 클래스와 unsafe
- `define_class!` 바로 위에 **왜 안전한지 한 줄 주석**을 씁니다. 예: `// WKWebView has no subclass invariants; AppKit sends it dragging messages on the main thread.` (`drop.rs`)
- `unsafe` 블록에도 같은 이유를 주석으로 남깁니다. 프레임워크 상수(`UTTypePDF` 등)는 "macOS 11부터 있다"고 적습니다 (`file.rs`).
- 메인 스레드에서만 쓰는 클래스는 `#[thread_kind = MainThreadOnly]`, 만들 때는 `MainThreadMarker`를 받습니다.

## 바인딩에 없는 속성
- objc2 바인딩에 없는 비공개 속성은 KVC로 설정합니다. 예: WKWebView의 `drawsBackground`를 `setValue_forKey`로 끔 (`afbce63`). 이런 곳에는 왜 필요한지 주석을 꼭 남깁니다.
- 새 AppKit 타입이나 메서드를 쓰려면 `crates/moru/Cargo.toml`의 objc2 feature 목록에 추가해야 합니다.

## macOS 버전
- 최소 버전은 macOS 11입니다. 그 뒤에 생긴 API는 버전을 확인하고 부르고, 동작이 버전마다 다르면 주석으로 남깁니다 (예: `line_ruler.rs`의 "Views no longer clip to their bounds (macOS 14)").
