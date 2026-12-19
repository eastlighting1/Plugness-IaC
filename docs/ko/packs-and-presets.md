# 번들 팩과 프리셋

> 언어 : [English](../en/packs-and-presets.md) | **한국어** | [简体中文](../zh-CN/packs-and-presets.md)

`plugness-iac`은 **버전 고정 팩 6종**과 **초기화 프리셋 13종**을 내장합니다.

팩은 `spec.use: [plugness:pack/<이름>@1]`로 참조하고, 프리셋은 `plugness init --frontend yaml --preset <이름>`으로 초기화합니다.

모든 팩은 기본 거부 원칙을 따르며 명시적으로 켜지 않는 한 웹과 네트워크 접근을 비활성 상태로 유지합니다.

## 번들 팩 (`plugness-iac/packs/`)

번들 팩은 프로젝트가 반복 설정을 복제하지 않고 `spec.use`로 조합해 쓸 수 있는 버전 고정 기준선입니다.

- **프로젝트 공통 기준선**
  - `plugness:pack/starter@1` : 기본 Domain과 표준 Class 기준선을 포함한 프로젝트 공통 기본값
- **읽기 전용 탐색 및 코드 검토**
  - `plugness:pack/readonly@1` : 읽기 전용 Blueprint 기본값과 쓰기 거부 Policy
  - `plugness:pack/reviewer@1` : 구조화된 코드 검토 Policy, Output Check, 검토 기본값
- **코드 수정 및 실행 격리**
  - `plugness:pack/code-worker@1` : Workcell 경계 내 코드 편집과 테스트 실행 기준선
  - `plugness:pack/net-closed@1` : `web: off`와 외부 송신 차단을 강제하는 네트워크 차단 기준선
  - `plugness:pack/shield-basic@1` : 비밀값과 PII 유출을 막는 기본 Input·Output Shield 구성

CLI로 번들 팩을 조회하거나 프로젝트 내부로 복사해 직접 수정하고 해시를 잠글 수 있습니다.

```sh
plugness pack list
plugness pack show code-worker --version 1
plugness pack eject code-worker --version 1
plugness pack lock
```

## 시작 프리셋 (`plugness-iac/presets/`)

팩이 조합 가능한 계층이라면 프리셋은 알맞은 팩과 시작 Blueprint를 미리 연결해 바로 검증·편집할 수 있는 프로젝트 디렉터리를 생성합니다.

| 프리셋 | 생성 Blueprint | 대표 용도 |
| --- | --- | --- |
| `starter` | `assistant` | 최소 읽기 전용 어시스턴트 출발점 |
| `readonly` | `explorer` | 쓰기 거부 Policy가 적용된 저장소 탐색 |
| `code-worker` | `coder` | 격리된 Workcell 내 코드 구현 작업자 |
| `reviewer` | `reviewer` | 구조화된 Check·Brief 기반 코드 검토자 |
| `net-closed` | `offline-worker` | 네트워크가 완전히 닫힌 실행 환경 |
| `shield-basic` | `guarded-worker` | 기본 Input·Output Shield가 켜진 작업자 |
| `multi-agent` | 다중 역할 (`agents.yaml`) | Main–Sub-agent 위임 및 협업 구성 |
| `paper-writing` | `lead`, `researcher`, `writer`, `reviewer` | 논문 작성 업무 흐름 전체 설정 |
| `market-research` | `lead`, `scout`, `writer` | 시장·경쟁사 조사 |
| `bug-fix` | `lead`, `implementer`, `reviewer` | 테스트 자동 실행과 검토를 포함한 버그 수정 |
| `data-analysis` | `lead`, `analyst`, `writer` | 고정 쿼리로 만드는 데이터 분석 보고서 |
| `translation` | `lead`, `translator`, `reviewer` | 문서 번역과 대조 검토 |
| `customer-support` | `product-support`, `order-support` | 사람이 승인하는 고객 문의 답변 |

13개 프리셋은 `plugness-onto`에도 동일하게 제공되며 두 프런트엔드 모두에서 동일한 정규화 IR 스냅샷을 생성합니다.
