# Strict YAML 문법, 병합 규칙 및 `rules:` 축약

> 언어 : [English](../en/syntax-and-merge.md) | **한국어** | [简体中文](../zh-CN/syntax-and-merge.md)

`plugness-iac`은 설정 파일이 암묵적 태그, 앵커, 파일시스템 탈출 뒤에 동작을 숨기지 못하도록 YAML 1.2를 감사 가능한 안전한 부분집합으로 제한합니다.

```mermaid
flowchart LR
  D["파일 탐색"] --> P["Strict YAML 파서"]
  P --> M["팩 및 계층 병합"]
  M --> R["rules: 축약 전개"]
  R --> S["CLI --set 오버라이드"]
  S --> IR["정규 IR"]
```

## 1. Strict YAML 제약 및 상한

YAML 폭탄, 숨은 참조, 모호한 해석을 막기 위해 파서는 문법·수치·파일시스템 경계를 엄격하게 제한합니다.

- **거부하는 YAML 문법**
  - 앵커(`&`), 별칭(`*`), 병합 키(`<<`), 임의 사용자 태그(`!custom`)는 `PLG-2xxx` 오류로 거부합니다.
  - 중복 매핑 키는 최초 정의 줄 번호와 함께 `PLG-2001` 오류로 거부합니다.
  - 키·값·주석 어느 위치에서도 양방향 제어 문자와 잘못된 UTF-8을 허용하지 않습니다.
- **수치 및 파일시스템 경계**
  - 금액과 소수 값은 부동소수점으로 변환하지 않고 원문 텍스트 그대로 코어에 전달합니다.
  - 입력 규모는 파일당 1 MiB, 프로젝트 전체 16 MiB, 최대 파일 1,024개, IR 리소스 2,048개로 제한합니다.
  - 프로젝트 루트 밖으로 벗어나는 심볼릭 링크나 정션은 즉시 거부하며, `file://` 참조는 루트 내부로 제한하고 환경 변수 보간을 지원하지 않습니다.

## 2. 파일 탐색 및 `include`

`plugness-iac`은 다음 세 경로에서 설정 파일을 읽습니다.

- **진입 파일** : 프로젝트 루트의 `plugness.yaml` (`kind: Project`)입니다.
- **종류별 폴더** : `.plugness/<kind>/` 아래 13개 폴더의 바로 아래에 있는 `.yaml` 파일만 읽습니다. 종류별 폴더 안의 하위 폴더는 `PLG-1007` 오류로 거부합니다.
  - 핵심 및 정책 : `blueprints`, `briefs`, `policies`, `shields`, `checks`
  - 외부 연동 및 데이터 : `connectors`, `egress`, `knowledge`, `caches`
  - 운영 및 관측 : `budgets`, `routes`, `operations`, `watch`
- **명시적 포함** : `Project.spec.include`는 지정한 파일이나 디렉터리 바로 아래의 `.yaml` 파일을 비전이적으로 읽습니다. `Extension` 선언이나 팀별 디렉터리에 사용하세요.

## 3. 계층 병합 규칙

설정은 낮은 우선순위에서 높은 우선순위로 항상 일정한 순서에 따라 병합됩니다.

1. 번들 팩 (`spec.use`, 선언 순서대로)
2. 프로젝트 기본값
3. 개별 리소스 선언 (예 : `Blueprint`)
4. `rules:` 축약 전개
5. CLI `--set` 오버라이드 (`--golden` 실행에서는 거부합니다)

병합 시 각 값 타입은 다음 규칙을 따릅니다.

- **스칼라** : 나중 레이어가 이전 값을 덮어씁니다.
- **매핑** : 키 단위로 재귀 병합하며 타입이 다르면 `PLG-5001` 오류를 반환합니다.
- **목록** : 일반 목록은 이전 레이어 값을 통째로 교체합니다. 팩에서 상속한 항목을 유지하면서 추가하려면 지원하는 목록 필드에 `$append`나 `$prepend`를 사용하세요. 목록이 아닌 필드에 쓰면 `PLG-5002` 오류가 발생합니다.

```yaml
spec:
  policy:
    $prepend: [no-curl]
```

`Project.spec.default_domain`을 생략하면 단일 Domain을 기본값으로 자동 도출합니다. 기본 Domain을 두지 않으려면 작성 전용 표식인 `default_domain: null`을 명시하세요. 이 표식은 IR 출력 전에 제거됩니다.

## 4. `rules:` 축약 및 Brief 템플릿

`rules:` 축약은 `--set` 적용과 최종 IR 검증 전에 추적 가능한 `Blueprint`, `Policy`, `Check`, `Brief`, `Shield`, `Watch` 리소스로 결정론적 전개됩니다. 전개 결과는 `plugness explain --compile`로 언제든 확인할 수 있습니다.

Brief 템플릿은 템플릿 측 I/O가 없는 닫힌 문법으로 검증하고 정규 형식으로 렌더링합니다. `plugness fmt`는 무손실 CST를 사용해 주석과 빈 줄을 유지하면서 키 순서, 인용, 들여쓰기를 정리합니다.
