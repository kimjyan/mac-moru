# 앱 빌드와 설치

```bash
make app    # dist/Moru.app
```

- `MACOSX_DEPLOYMENT_TARGET=11.0`으로 빌드합니다. macOS 11에 없는 API는 쓰지 않거나, 버전을 확인하고 씁니다.
- 서명은 임시 서명(`codesign --sign -`)입니다. 다른 Mac에 배포하려면 Developer ID 서명과 공증이 따로 필요합니다 (아직 하지 않음).
- `packaging/Info.plist`의 문서 형식은 `public.data` + `LSHandlerRank` `Alternate`입니다. 모든 파일을 "다음으로 열기"에 보이되 기본 앱을 빼앗지 않습니다. 기본 앱이 되게 바꾸지 않습니다.
- 설치: `dist/Moru.app`을 `/Applications`로 복사합니다. 빌드 결과(`dist/`, `target/`)는 커밋하지 않습니다.
- 디스크가 부족하면 `cargo clean`과 Xcode `DerivedData`가 먼저 정리할 곳입니다.
