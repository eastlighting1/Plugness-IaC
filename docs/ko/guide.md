# YAML 프런트엔드 사용자 가이드

> 언어 : [English](../en/guide.md) | **한국어** | [简体中文](../zh-CN/guide.md)

이 가이드는 `frontends.lock`으로 검증된 `plugness` 코어와 `plugness-frontend-yaml` 실행 파일을 기준으로 설명합니다. 프로젝트 디렉터리에서 실행하거나 `--root <directory>`로 경로를 지정하세요.

## 수준 0 : 프리셋으로 시작하기

프리셋으로 프로젝트 뼈대를 생성한 뒤 번들 팩 해시를 고정하고 설정을 검증합니다.

```sh
plugness init --frontend yaml --preset code-worker
plugness pack lock
plugness validate
```

`starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent` 7개 프리셋을 제공합니다.

각 프리셋의 상세 구성은 [번들 팩과 프리셋](packs-and-presets.md)을 참고하세요. `.plugness/packs.lock`은 코어가 관리하며 프런트엔드는 파일 계획만 반환합니다.

## 수준 1 : Policy 추가 및 에디터 스키마

`Bash` 도구로 `curl`을 실행하지 못하도록 `.plugness/policies/no-curl.yaml` 파일을 추가합니다.

```yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: no-curl}
spec:
  rules:
    - id: block-curl
      tool: Bash
      match: {argv: [curl, "**"]}
      decide: deny
      reason: Network access is not part of this task.
```

Blueprint의 순서가 있는 `spec.policy` 목록에 `no-curl`을 연결합니다. 일반 YAML 목록은 팩에서 상속한 목록을 통째로 덮어쓰므로, 기존 팩 정책을 유지하려면 `$prepend` 또는 `$append`로 감싸세요.

```yaml
spec:
  policy:
    $prepend: [no-curl]
```

Policy는 선언 순서대로 평가되므로 앞선 `deny`를 뒤 규칙이 되돌릴 수 없습니다. 이어서 에디터 스키마를 내보내고 서식과 설정을 검증합니다.

```sh
plugness schema export
plugness fmt --yes
plugness fmt --check
plugness validate
plugness explain PLG-3104
```

`schema export`는 원격 `$ref`가 없는 로컬 에디터 스키마를 `.plugness/schema/` 아래에 생성합니다. `fmt --check`는 읽기 전용으로 서식만 검사하며, `fmt --yes`는 코어를 통해 백업을 남기고 포맷 변경을 적용합니다.

## 수준 2 : 운영 리소스 및 호스트 점검

단일 Blueprint와 Policy를 넘어 운영 정책을 구성할 때는 `.plugness/<kind>/` 아래에 운영 리소스를 선언하고 필요한 위치에 연결합니다.

| 리소스 | 설정 내용 | 연결 위치 |
| --- | --- | --- |
| `Egress` | 허용 목적지, 프로토콜, 강제 수준 | `Blueprint.spec.egress` |
| `Budget` | 세션·턴 비용 상한과 단가표 | `Blueprint.spec.budget` |
| `Routes` | 도메인 간 경로 규칙과 요청 라우팅 | `Project` 도메인 |
| `Operations` | 배정, 디스패치, 스케일링 정책 | 프로젝트 운영 리소스 |
| `Watch` | 지표 수집, 알람, OTLP 내보내기 | 알람 대상 `blueprint` 참조 |

리소스를 추가한 뒤 변경 계획을 확인하고, 호스트 실측 점검을 거쳐 적용합니다.

```sh
plugness plan --host codex
plugness doctor --probe --host codex
plugness apply --host codex --dry-run
plugness apply --host codex --yes
plugness drift
```

## 수준 3 : Connector, 고정 및 변환

Connector 도구는 `.plugness/connectors/`에 선언하고 `Blueprint.spec.tools`에 `<connector>.<tool>` 형식으로 부여합니다. 자격 증명은 반드시 `secret://name` 참조로 두고 평문 비밀값은 넣지 마세요.

검증된 설정은 공통 IR을 통해 Golden Image로 고정하거나 온톨로지 프로젝트로 변환할 수 있습니다.

```sh
plugness freeze
plugness golden verify sha256:<golden-id>
plugness diff sha256:<golden-id> sha256:<other-id>
plugness convert --to onto --out ontology-copy
```

`golden verify`는 리소스가 일치하면 `0`, 소스 드리프트가 있으면 `10`을 반환합니다. `convert`는 내보낸 파일을 대상 프런트엔드로 다시 컴파일해 일치 여부를 확인한 뒤 `roundtrip_verified`를 보고합니다.

## 다음 단계

- 파서 제약, 계층 병합 우선순위, `rules:` 축약 규칙 : [Strict YAML 문법과 병합](syntax-and-merge.md)
- 내장 팩 6종과 프리셋 7종 비교 : [번들 팩과 프리셋](packs-and-presets.md)
