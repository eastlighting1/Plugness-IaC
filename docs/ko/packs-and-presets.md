# 번들 팩과 프리셋

> 언어: [English](../en/packs-and-presets.md) | **한국어** | [简体中文](../zh-CN/packs-and-presets.md)

`plugness-iac`은 **버전 고정 팩 6종**(`spec.use: [plugness:pack/<이름>@1]`으로 참조)과 **초기화 프리셋 7종**(`plugness init --frontend yaml --preset <이름>`)을 내장합니다. 모든 팩은 기본 거부(fail-closed) 원칙을 따르며 명시적으로 켜지 않는 한 웹과 네트워크 접근을 비활성 상태로 유지합니다.

## 번들 팩 (`plugness-iac/packs/`)

| 팩 참조 | 용도 |
| --- | --- |
| `plugness:pack/starter@1` | 공통 Project 기본값(기본 Domain 및 표준 Class 기준선) |
| `plugness:pack/readonly@1` | 읽기 전용 Blueprint 기본값과 쓰기 거부 Policy |
| `plugness:pack/code-worker@1` | Workcell 경계 내 코드 수정과 테스트 작업 기준선 |
| `plugness:pack/reviewer@1` | 구조화된 검토 Policy, Check 및 검토 기본값 |
| `plugness:pack/net-closed@1` | 엄격한 네트워크 차단 기준선(`web: off`, 외부 송신 차단) |
| `plugness:pack/shield-basic@1` | 비밀값과 PII 유출을 차단하는 기본 Input·Output Shield |

CLI로 팩을 조회하거나 프로젝트에 복사(eject)하고 잠글 수 있습니다.

```sh
plugness pack list
plugness pack show code-worker --version 1
plugness pack eject code-worker --version 1
plugness pack lock
```

## 시작 프리셋 (`plugness-iac/presets/`)

| 프리셋 | 생성 Blueprint | 대표 용도 |
| --- | --- | --- |
| `starter` | `assistant` | 최소 읽기 전용 어시스턴트 출발점 |
| `readonly` | `explorer` | 쓰기 거부 Policy가 적용된 저장소 탐색 |
| `code-worker` | `coder` | 격리된 Workcell 내 코드 구현 작업자 |
| `reviewer` | `reviewer` | 구조화된 Check·Brief 기반 코드 검토자 |
| `net-closed` | `offline-worker` | 네트워크가 완전히 닫힌 실행 환경 |
| `shield-basic` | `guarded-worker` | 기본 Input·Output Shield가 켜진 작업자 |
| `multi-agent` | 다중 역할 (`agents.yaml`) | Main–Sub-agent 위임 및 협업 구성 |

7개 프리셋은 `plugness-onto`에도 동일하게 제공되며 두 프런트엔드 모두에서 동일한 정규화 IR 스냅샷을 생성합니다.
