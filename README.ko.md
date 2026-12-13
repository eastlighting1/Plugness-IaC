<h1 align="center">Plugness IaC</h1>

<p align="center">
  <strong>Plugness를 위한 엄격한 YAML 선언형 Frontend, JSON 스키마, 재사용 Pack 및 Preset.</strong>
</p>

<p align="center">
  <a href="https://github.com/eastlighting1/Plugness-IaC/releases"><img src="https://img.shields.io/github/v/release/eastlighting1/Plugness-IaC" alt="Release"></a>
  <img src="https://img.shields.io/badge/status-alpha-D97706" alt="alpha">
  <img src="https://img.shields.io/badge/engine-Rust-CE412B" alt="rust-engine">
  <img src="https://img.shields.io/badge/protocol-FEP_JSON--RPC-0F766E" alt="FEP JSON-RPC">
  <a href="LICENSE.md"><img src="https://img.shields.io/badge/license-MIT_OR_Apache--2.0-4B5563" alt="MIT OR Apache-2.0"></a>
</p>

<p align="center">
  <a href="#왜-plugness-iac인가">왜 Plugness IaC인가</a> |
  <a href="#빠른-시작">빠른 시작</a> |
  <a href="#pack과-preset">Pack과 Preset</a> |
  <a href="#아키텍처">아키텍처</a>
</p>

<p align="center">
  <a href="README.md">English</a> | <strong>한국어</strong>
</p>

`Plugness IaC`는 [Plugness](https://github.com/eastlighting1/plugness)의 엄격한 YAML frontend(`plugness-frontend-yaml`)입니다. 암묵적 타입 변환이나 숨겨진 앵커 확장을 허용하는 일반 YAML 로더와 달리, **Plugness IaC는 무손실 CST를 갖춘 엄격한 위치 기반 YAML 파싱, 출처 추적이 보존되는 계층 병합, `rules:` 축약 및 Brief 템플릿 컴파일을 수행해 읽기 전용 JSON-RPC 프로토콜(FEP)로 Plugness 정규 IR을 생성합니다**.

## 빠른 시작

### 설치

사전 빌드된 `plugness-frontend-yaml` 바이너리는 [`eastlighting1/plugness`](https://github.com/eastlighting1/plugness/releases)의 Windows x64 번들, PyPI wheel, npm 패키지에 코어 CLI와 함께 포함됩니다(`frontends.lock` 해시 고정).

```bash
pip install plugness
```

또는

```bash
npm install -g plugness
```

소스에서 직접 `plugness-frontend-yaml`을 빌드하려면 [소스에서 빌드](#소스에서-빌드)를 참고하세요.

## 30초 퀵스타트

```bash
# YAML frontend와 내장 preset으로 프로젝트 생성
plugness init --frontend yaml --preset code-worker

# 번들 pack 해시 고정, 정규 IR 검증, 포맷 검사
plugness pack lock
plugness validate
plugness fmt --check
```

또는 최소 프로젝트를 직접 작성할 수 있습니다.

`plugness.yaml`

```yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata:
  name: guide
spec:
  use: [plugness:pack/starter@1]
```

`.plugness/blueprints/worker.yaml`

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: worker
spec:
  use: [plugness:pack/readonly@1]
  instructions: Read the project and report findings.
```

`.plugness/policies/no-curl.yaml`

```yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata:
  name: no-curl
spec:
  rules:
    - id: block-curl
      tool: Bash
      match:
        argv: [curl, "**"]
      decide: deny
```

## 시작 문서

- YAML 작성 가이드 (한국어): [`docs/user/yaml.md`](https://github.com/eastlighting1/plugness/blob/main/docs/user/yaml.md)
- Preset 가이드 (한국어): [`docs/user/presets.md`](https://github.com/eastlighting1/plugness/blob/main/docs/user/presets.md)
- YAML Frontend 사용자 가이드 (영문): [`plugness-iac/USER-GUIDE.md`](plugness-iac/USER-GUIDE.md)
- 기술 아키텍처 및 단계별 기록 (영문): [`plugness-iac/README.md`](plugness-iac/README.md)
- YAML 표면 JSON 스키마: [`spec/yaml/`](spec/yaml/)
- 적합성 시나리오: [`conformance/yaml/`](conformance/yaml/)

## 왜 Plugness IaC인가

Plugness IaC는 YAML 소스에서 정규 IR까지(그리고 역변환까지) 결정론적인 컴파일 파이프라인을 제공합니다.

```mermaid
flowchart LR
    A["YAML 프로젝트<br/>& 번들 Pack"] --> B["iac-syntax<br/>엄격한 AST & 무손실 CST"]
    B --> C["iac-loader<br/>루트 격리 파일 로더"]
    C --> D["iac-model & iac-packs<br/>봉투 검증 & Pack 해석"]
    D --> E["iac-merge & iac-rules<br/>5계층 병합 & 축약 확장"]
    E --> F["iac-protocol<br/>읽기 전용 FEP JSON-RPC"]
    F --> G["Plugness Core<br/>정규 IR"]
    G --> H["iac-tools<br/>결정론적 YAML 내보내기"]
```

- **엄격한 YAML 부분집합.** 앵커, 별칭, merge key, 임의 태그, 중복 키를 모두 거부하고 1-based Unicode-scalar 기준의 정확한 행·열 진단을 제공합니다.
- **부동소수점 오차 차단.** 유한 숫자 금액은 이진 부동소수점을 거치지 않고 원문 소수 문자열을 보존해 코어 검증기로 넘깁니다.
- **제한된 파싱 예산.** 파일 크기(파일당 1 MiB, 프로젝트 16 MiB), 중첩 깊이, AST 노드, 키·항목 수, 공유 fuel 상한을 엄격히 적용합니다.
- **무손실 포맷팅과 출처 보존.** CST가 주석·빈 줄·키 순서·스칼라 형식을 유지하며, 병합 엔진은 최종 값마다 원래 파일과 계층 출처를 추적합니다.
- **코어 주도 파일 쓰기.** `init`, `fmt`, `migrate`, `schema`, `packs.eject`, `export`는 파일 계획만 반환하고, 실제 디스크 쓰기와 백업은 Plugness 코어가 담당합니다.

## CLI 활용 (`plugness` 경유)

```bash
# 오프라인 에디터용 JSON 스키마를 .plugness/schema/에 생성
plugness schema export

# rules: 축약 확장 결과와 오류 코드 상세 확인
plugness explain --compile
plugness explain PLG-3104

# 번들 pack 조회 및 프로젝트로 복사(eject)
plugness pack list
plugness pack show readonly
plugness pack eject readonly

# 주석을 유지하며 YAML 포맷 적용 (백업과 쓰기는 코어가 수행)
plugness fmt --yes

# 공통 IR을 통해 Ontology frontend로 왕복 변환
plugness convert --to onto --out converted-onto
```

## Pack과 Preset

| 이름 | Pack (`plugness:pack/<name>@1`) | Init Preset (`--preset`) | 용도 |
| --- | --- | --- | --- |
| `starter` | 지원 | 지원 | 기본 거부 정책이 적용된 최소 프로젝트 기준선 |
| `readonly` | 지원 | 지원 | 쓰기와 셸을 차단한 읽기 전용 탐색 에이전트 |
| `code-worker` | 지원 | 지원 | Workcell 쓰기 경계를 갖춘 코드 구현 에이전트 |
| `reviewer` | 지원 | 지원 | 읽기 중심 코드 리뷰어 기준선 |
| `net-closed` | 지원 | 지원 | 웹 및 외부 Egress를 명시적으로 닫은 프로필 |
| `shield-basic` | 지원 | 지원 | 기본 입출력 Shield 검사 규칙 |
| `multi-agent` | — | 지원 | 다중 에이전트 위임 구조 시작 템플릿 |

## FEP 지원 메서드

`plugness-frontend-yaml`은 읽기 전용 JSON-RPC 프로토콜(FEP)로 다음 메서드를 제공합니다.

| 메서드 | 역할 |
| --- | --- |
| `handshake` / `detect` | 지원 기능 협상 및 YAML 프로젝트(`plugness.yaml`) 탐지 |
| `compile` | 로드·검증·병합·`rules:` 확장 후 정규 IR 및 진단 반환 |
| `export` | 정규 IR을 결정론적 YAML 파일 계획으로 역변환(반환 전 재컴파일 검증) |
| `init` | 신규 프로젝트용 preset 파일 계획 생성 |
| `packs.list` / `packs.show` / `packs.eject` | 번들 pack 목록·내용 조회 및 eject 파일 계획 생성 |
| `fmt` / `migrate` / `schema` / `explain` | 포맷 계획, API 버전 검사, 오프라인 JSON 스키마, 컴파일 출처 해설 |

## 아키텍처

Plugness IaC는 자체 워크스페이스에 9개 Rust crate와 pack, preset, 스키마, 코퍼스, 퍼징 도구를 제공합니다.

```text
crates/
  iac-syntax/             ← 엄격한 위치 기반 YAML 파서, fuel 예산, 무손실 CST
  iac-loader/             ← 결정론적 루트 격리 프로젝트 탐색 및 입력 해싱
  iac-model/              ← 리소스 봉투·표면 스키마 검증, Brief 템플릿 문법
  iac-packs/              ← 번들 pack 카탈로그, 의존성 해석, lock 검사, 파일 계획
  iac-merge/              ← 출처 추적 및 --set 오버라이드를 지원하는 순수 5계층 병합기
  iac-rules/              ← 병합 4c 단계에 연결되는 순수 `rules:` 축약 컴파일러
  iac-tools/              ← 순수 Brief 렌더러, 포매터, 마이그레이션, IR→YAML 내보내기
  iac-diagnostics/        ← 카탈로그 코드·출처·비밀값 마스킹이 적용된 와이어 진단
  iac-protocol/           ← 순차 읽기 전용 JSON-RPC 서버 (`plugness-frontend-yaml`)

plugness-iac/
  packs/                  ← 버전 관리되는 6종 YAML pack 및 `RELEASED.yaml`
  presets/                ← 7종 init preset
  corpus/                 ← 엄격한 YAML 허용/거부 구문 테스트 코퍼스
  tools/                  ← 워크스페이스 검사기 및 감독형 변이 퍼저 실행기
  vendor/yaml-rust2/      ← 패치된 스캐너 전용 YAML 파생본

spec/yaml/                ← 원격 `$ref` 없는 17종 오프라인 JSON 스키마
conformance/yaml/         ← 적합성 벡터 및 종단간 YAML 컴파일 시나리오
```

### 컴파일 파이프라인

```text
YAML 파일 + --set 오버라이드
    │
    ▼
iac-syntax (계량 UTF-8 스캐너 -> AST + 무손실 CST)
    │
    ▼
iac-loader (루트 격리 탐색, `include`, `file://`, SHA-256 입력 매니페스트)
    │
    ▼
iac-model (봉투·표면 스키마 검증) ◄── iac-packs (번들 pack 해석 및 lock 확인)
    │
    ▼
iac-merge (5계층 병합 + 출처 추적) ──► iac-rules (4c 단계 `rules:` 확장)
    │
    ▼
iac-protocol (IR 조립 + iac-diagnostics 마스킹) ──► 정규 IR
```

### Crate 의존성 그래프

```text
iac-protocol ──┬──► iac-diagnostics ──┐
               ├──► iac-rules ────────┤
               ├──► iac-tools ────────┼──► iac-merge ──► iac-packs ──► iac-model ──► iac-loader ──► iac-syntax
               └──────────────────────┘                                                                 │
                                                                                                        ▼
plugness-ir ◄── (iac-model, iac-packs, iac-merge, iac-rules, iac-tools, iac-diagnostics 공유)       yaml-rust2
```

## 저장소 구성

| 저장소 | 역할 | 주요 산출물 |
| --- | --- | --- |
| [`eastlighting1/plugness`](https://github.com/eastlighting1/plugness) | 코어 런타임, CLI, IR, Python·Node 바인딩, 문서, 릴리스 패키징 | `plugness`, PyPI `plugness`, npm `plugness`, Windows x64 번들 |
| [`eastlighting1/plugness-iac`](https://github.com/eastlighting1/plugness-iac) | 엄격한 YAML 선언형 frontend, JSON 스키마, Pack 및 Preset | `plugness-frontend-yaml` |
| [`eastlighting1/plugness-onto`](https://github.com/eastlighting1/plugness-onto) | RDF/Turtle 온톨로지 frontend, 어휘, SHACL Shape 및 감사 질의 | `plugness-frontend-onto`, `plugness-onto` |

## 소스에서 빌드

이 저장소는 자체 Cargo 워크스페이스와 릴리스 버전을 관리합니다. `python assemble.py`는 고정된 커밋에서 빌드 의존성을 가져와 `.sdk/`에 준비합니다. 설치 명령은 `uv add "plugness-core[iac]"`. Node.js: `npm i plugness-core plugness-iac`.

**사전 요구 사항:** Python 3.11+, Rust 1.85+ (edition 2024), Git.

일반 코드 변경 시 라이브러리 테스트와 wheel 설치 검사를 실행합니다. 패키징만 변경하면 빌드와 설치를 검사합니다. 일반 CI는 변환 32건과 결정론 및 프로세스 간 재현성 각 12건을 검사합니다. 기본 로컬 실행, 매일 정기 검사, 수동 실행과 릴리스는 각각 1,000건, 200건, 200건을 검사합니다.

```bash
git clone https://github.com/eastlighting1/plugness-iac.git plugness-iac-build
cd plugness-iac-build
python assemble.py

# YAML frontend 바이너리 빌드
cargo build --release --locked -p iac-protocol --bin plugness-frontend-yaml

# YAML frontend 전체 crate 테스트 실행
cargo test --release --locked --workspace --lib
cargo test --release --locked -p iac-protocol --test m1_generated
```

## 비목표 (Non-goals)

- **허용적인 YAML 문법 미지원.** 보안 정책의 모호성을 없애기 위해 앵커, 별칭, merge key, 임의 태그, 중복 키를 의도적으로 거부합니다.
- **암묵적 환경 변수 보간 및 원격 `$ref`/URL 조회 금지.** 모든 컴파일 입력은 로컬에 한정되며 해시로 고정됩니다.
- **직접 디스크 변경 금지.** `plugness-frontend-yaml`은 읽기 전용 프로세스이며 파일 쓰기는 전적으로 Plugness 코어가 수행합니다.
- **코어 기본값 중복 정의 금지.** 명시적인 코어 기본값은 `plugness-ir`·`plugness-core`가 소유합니다.

## 기여하기

이슈, PR, 보안 신고는 [`eastlighting1/plugness`](https://github.com/eastlighting1/plugness)의 공통 정책을 따릅니다.

- [기여 안내](https://github.com/eastlighting1/plugness/blob/main/CONTRIBUTING.md)
- [보안 정책](https://github.com/eastlighting1/plugness/blob/main/SECURITY.md)
- [행동 강령](https://github.com/eastlighting1/plugness/blob/main/CODE_OF_CONDUCT.md)

`plugness-iac` 핵심 제약:

1. `iac-syntax`, `iac-model`, `iac-packs`, `iac-merge`, `iac-rules`, `iac-tools`는 파일시스템·네트워크 I/O 없는 순수 crate로 유지합니다.
2. 병합과 `rules:` 확장 전 과정에서 무손실 CST와 값 출처 정보를 보존합니다.
3. `export`로 생성한 YAML은 반환 전에 재컴파일해 동일한 정규 IR이 나오는지 반드시 검증합니다.

## 라이선스

[MIT License](LICENSE-MIT) 또는 [Apache License, Version 2.0](LICENSE-APACHE) 중 하나를 선택해 사용할 수 있습니다. 자세한 내용은 [LICENSE.md](LICENSE.md)를 참고하세요.
