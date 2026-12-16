# Git 전략

`dev`에 기능을 모으고, 확인을 마친 것만 `main`으로 올려 배포합니다. 머지는 모두 **merge 커밋**으로 합니다.

> **적용 상태:** 아직 `dev` 브랜치가 없습니다. 아래 "도입 순서"를 마치기 전까지는 지금처럼 `main`에서 브랜치를 만들고 `main`으로 PR을 엽니다.

```
feature/* ─┐
fix/*     ─┼─PR(merge)─▶ dev ──PR(merge)──▶ main ──태그 vX.Y.Z──▶ make app
docs/*    ─┘                                  │
                                 hotfix/* ────┘ → main에 머지, dev에 역머지
```

## 브랜치

| 브랜치 | 역할 | 어디서 만드나 | 어디로 머지하나 |
|---|---|---|---|
| `main` | 배포한 상태만 둠. 태그는 여기에만 붙임 | — | — |
| `dev` | 기능이 모이는 곳. **기본 브랜치** | `main` | `main` (배포 때) |
| `feature/…`, `fix/…`, `docs/…` | 작업 하나 | 최신 `origin/dev` | `dev` |
| `hotfix/…` | 이미 배포한 버전의 급한 수정 | 배포 태그 또는 `main` | `main`, 그다음 `dev`에 역머지 |
| `release/X.Y` | 정기 배포나 QA 단계가 생기면 추가 (지금은 쓰지 않음) | `dev` | `main`, `dev` |

## 머지 방식
- **merge 커밋만** 씁니다 (`--no-ff`). squash와 rebase 머지는 쓰지 않습니다.
  - 커밋 번호가 바뀌지 않아 브랜치가 머지됐는지 git으로 바로 알 수 있습니다 (`git branch --merged`).
  - PR 하나가 merge 커밋 하나로 묶여, 기능 하나를 통째로 되돌릴 수 있습니다 (`git revert -m 1 <merge 커밋>`).
  - TDD로 나눈 커밋(test → feat)이 그대로 남습니다.
- 작업 브랜치를 최신 dev에 맞출 때도 rebase 대신 `git merge origin/dev`를 씁니다. 푸시한 브랜치를 rebase하고 force-push하지 않습니다.
- `dev`와 `main`에는 직접 커밋하거나 푸시하지 않습니다. 모두 PR로 머지합니다.

## 배포
1. `dev`에서 앱을 빌드해 이번에 넣은 기능을 손으로 확인합니다.
2. `dev` → `main` PR을 엽니다. 제목은 `release: vX.Y.Z`, 설명에 포함된 PR 목록을 적습니다.
3. 머지한 뒤 `main`에 태그를 붙입니다: `git tag -a vX.Y.Z -m "vX.Y.Z"` → `git push origin vX.Y.Z`.
4. 태그를 체크아웃한 상태에서 `make app`으로 배포용 앱을 만듭니다.

버전은 `MAJOR.MINOR.PATCH`입니다. 기능을 넣으면 MINOR, 버그만 고치면 PATCH를 올립니다. 1.0 전까지 MAJOR는 0입니다.

## 핫픽스
1. 배포 태그(또는 `main`)에서 `hotfix/…`를 만듭니다.
2. 버그를 재현하는 실패 테스트부터 씁니다 (TESTING.md).
3. `main`으로 PR → 머지 → PATCH 버전 태그를 붙입니다.
4. **`main`을 `dev`에 역머지합니다.** 빠뜨리면 다음 배포에서 고친 것이 사라집니다.

## 이슈 닫기
GitHub은 기본 브랜치에 머지될 때만 `Closes #N`으로 이슈를 닫습니다. 기본 브랜치를 `dev`로 두면 기능 PR이 dev에 머지될 때 이슈가 닫힙니다.

## 도입 순서
1. `main`에서 `dev`를 만들어 푸시합니다.
2. GitHub 설정 (저장소 관리자):
   - 기본 브랜치를 `dev`로 변경
   - Pull Requests에서 "Allow merge commits"만 켜고 squash·rebase 머지는 끔
   - `main`과 `dev`에 보호 규칙: PR로만 머지, 강제 푸시와 삭제 금지 (CI를 붙이면 통과 필수)
3. 열린 PR의 대상 브랜치를 `dev`로 바꿉니다.
4. 이 파일 맨 위의 "적용 상태" 안내를 지우고, WORKFLOW.md의 `origin/main`을 `origin/dev`로 바꿉니다.
