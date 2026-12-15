# Strict YAML 문법, 병합 규칙 및 `rules:` 축약

> 언어: [English](../en/syntax-and-merge.md) | **한국어** | [简体中文](../zh-CN/syntax-and-merge.md)

`plugness-iac`은 설정 파일이 암묵적 태그·앵커·파일시스템 탈출 뒤에 동작을 숨기지 못하도록 YAML 1.2를 결정론적이고 감사 가능한 부분집합으로 제한합니다.

## 1. Strict YAML 제약 및 상한

| 항목 | 동작 |
| --- | --- |
| Anchor(`&`), Alias(`*`), Merge Key(`<<`) | **거부** (`PLG-2xxx`) — YAML 폭탄 및 숨은 참조 방지 |
| 임의 YAML Tag(`!custom`) | **거부** |
| 중복 매핑 키 | 최초 정의 줄 번호와 함께 **거부** (`PLG-2001`) |
| 양방향(bidi) 제어 문자 · 잘못된 UTF-8 | 키·값·주석 모든 위치에서 **거부** |
| 금액·소수 값 | 부동소수점 변환 없이 원문 텍스트 그대로 코어에 전달 |
| 크기·개수 제한 | 파일당 1 MiB, 프로젝트 전체 16 MiB, 최대 파일 1,024개, IR 리소스 2,048개 |
| 파일시스템 경계 | 프로젝트 루트 밖 symlink/junction 탈출 거부; `file://` 참조는 루트 내부로 제한(환경변수 보간 없음) |

## 2. 파일 탐색 및 `include`

1. 진입 파일: `plugness.yaml` (`kind: Project`).
2. 종류별 폴더: `.plugness/<kind>/` 13개 폴더 바로 아래의 `.yaml` 파일(`blueprints`, `briefs`, `policies`, `shields`, `checks`, `connectors`, `egress`, `knowledge`, `caches`, `budgets`, `routes`, `operations`, `watch`). 종류별 폴더 안의 하위 폴더는 오류(`PLG-1007`)입니다.
3. 명시적 포함: `Project.spec.include`는 지정 파일 또는 지정 디렉터리 바로 아래의 `.yaml` 파일을 비전이적으로 읽습니다(`Extension` 선언이나 팀별 폴더에 사용).

## 3. 계층 병합 규칙

설정은 낮은 우선순위에서 높은 우선순위로 결정론적 병합됩니다.
1. 번들 팩 (`spec.use`, 선언 순서대로)
2. 프로젝트 기본값
3. 개별 리소스 선언 (예: `Blueprint`)
4. `rules:` 축약 전개
5. CLI `--set` 오버라이드 (`--golden` 실행에서는 거부)

병합 연산자:
- **스칼라**: 나중 레이어가 이전 값을 교체합니다.
- **맵(객체)**: 키 단위 재귀 병합. 타입이 다르면 오류(`PLG-5001`).
- **리스트(배열)**: 일반 리스트는 교체하며, 지원되는 리스트 필드는 `$append`·`$prepend`를 지원합니다(비리스트에 쓰면 `PLG-5002`).
- **`default_domain`**: 생략 시 단일 Domain을 기본값으로 도출하며, 기본 Domain 부재를 명시하려면 `default_domain: null`을 씁니다(작성 전용 표식으로 IR 출력 전 제거).

## 4. `rules:` 축약 및 Brief 템플릿

- `rules:` 축약은 `--set` 적용 및 최종 IR 검증 전에 결정론적으로 `Blueprint`, `Policy`, `Check`, `Brief`, `Shield`, `Watch` 리소스로 전개됩니다. 전개 결과는 `plugness explain --compile`로 확인합니다.
- Brief 템플릿은 템플릿 I/O가 없는 닫힌 문법으로 검증·정규 렌더링됩니다.
- `plugness fmt`는 무손실 CST를 사용해 주석과 빈 줄을 유지하면서 키 순서·인용·들여쓰기를 정리합니다.
