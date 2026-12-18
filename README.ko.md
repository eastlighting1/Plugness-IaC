<h1 align="center">Plugness IaC</h1>

<p align="center">
  <strong>재사용 가능한 팩, 프리셋, 계층별 설정을 지원하는 Plugness의 Strict YAML 프런트엔드</strong>
</p>

<p align="center">
  <a href="https://pypi.org/project/plugness-iac/"><img src="https://img.shields.io/pypi/v/plugness-iac" alt="PyPI version"></a>
  <a href="https://www.npmjs.com/package/plugness-iac"><img src="https://img.shields.io/npm/v/plugness-iac" alt="npm version"></a>
  <img src="https://img.shields.io/badge/status-alpha-D97706" alt="Alpha">
  <img src="https://img.shields.io/badge/engine-Rust-CE412B" alt="Rust">
  <img src="https://img.shields.io/badge/focus-Strict_YAML-0F766E" alt="Strict YAML">
  <a href="https://github.com/eastlighting1/Plugness-IaC/blob/main/LICENSE.md"><img src="https://img.shields.io/badge/license-MIT_OR_Apache--2.0-4B5563" alt="MIT OR Apache-2.0"></a>
</p>

<p align="center">
  <a href="https://github.com/eastlighting1/Plugness-IaC/actions/workflows/release.yml"><img src="https://github.com/eastlighting1/Plugness-IaC/actions/workflows/release.yml/badge.svg" alt="Test and release"></a>
</p>

<p align="center">
  <a href="#주요-특징">주요 특징</a> |
  <a href="#빠른-시작">빠른 시작</a> |
  <a href="#문서-안내">문서 안내</a> |
  <a href="#fep-기능-및-저장소-자산">FEP 기능 및 저장소 자산</a> |
  <a href="#빌드-및-테스트">빌드 및 테스트</a>
</p>

<p align="center">
  <a href="https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md">English</a> · <strong>한국어</strong> · <a href="https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md">简体中文</a>
</p>

`plugness-iac`은 Plugness용 Terraform 스타일 Strict YAML 설정 프런트엔드입니다. 프로젝트 내부의 YAML 리소스를 파싱하고, 번들 팩과 계층 병합을 처리하며, `rules:` 축약 문법과 Brief 템플릿을 전개해 `plugness` 코어가 사용하는 공통 정규 IR을 생성합니다.

```mermaid
flowchart LR
  Y["YAML 파일"] --> P["Strict 파서"]
  P --> M["팩 및 계층 병합"]
  M --> R["규칙 전개"]
  R --> IR["정규 IR"]
```

두 프런트엔드는 같은 15종 리소스와 동일한 스냅샷 ID로 컴파일되므로 `plugness-iac`과 `plugness-onto` 사이를 손실 없이 변환할 수 있습니다.

## 주요 특징

Strict YAML은 설정 파일에 숨은 동작이 섞이지 않도록 엄격한 보안 경계를 제공합니다.

- **엄격한 파서 안전성** : 앵커, 별칭, 병합 키, 임의 태그, 중복 키, 양방향 제어 문자, 프로젝트 루트 밖으로 벗어나는 심볼릭 링크와 정션을 모두 거부하며, 파일 크기·노드 수·중첩 깊이·파서 연산량에 상한을 둡니다.
- **일관된 계층 병합** : 번들 팩, 프로젝트 기본값, Blueprint 덮어쓰기, 명시적 `$append`/`$prepend` 목록 연산, `--set` CLI 인자를 고정된 순서로 병합하고 필드별 출처를 함께 기록합니다.
- **작성 및 검증 도구** : 버전 고정 팩 6종, 시작 프리셋 7종, `rules:` 축약 전개, 주석을 보존하는 포맷터(`fmt`), 로컬 에디터 JSON Schema 내보내기(`schema`), 재컴파일 검증을 거치는 IR 변환(`export`)을 기본 제공합니다.

## 빠른 시작

사전 빌드된 패키지는 **Windows x64** 환경의 **Python 3.11 이상** 또는 **Node.js 20 이상**을 지원합니다. 용도에 맞는 패키지를 설치하세요.

| 사용 목적 | Python | Node.js |
| --- | --- | --- |
| YAML + JSON IR | `uv add "plugness-core[iac]"` | `npm i plugness-core plugness-iac` |
| YAML + Turtle + JSON IR (상호 변환 포함) | `uv add plugness` | `npm i plugness` |

프로젝트 로컬로 설치했다면 아래 명령 앞에 `uv run` 또는 `npx`를 붙여 실행하세요.

```sh
# 1. 프리셋으로 YAML 프로젝트 초기화 및 팩 해시 고정
plugness init --frontend yaml --preset readonly
plugness pack lock
plugness validate

# 2. 로컬 에디터 스키마 내보내기 및 서식 확인
plugness schema export
plugness fmt --yes
plugness fmt --check

# 3. Golden Image 고정 또는 온톨로지 프로젝트로 변환
plugness freeze
plugness convert --to onto --out ontology-copy
```

## 문서 안내

사용자 가이드로 기본 흐름을 익힌 뒤 문법과 번들 기준선 문서를 참고하세요.

- [사용자 가이드 (수준 0–3)](docs/ko/guide.md) : 프리셋 초기화, 정책, 운영 리소스, Connector, 왕복 변환을 단계별로 안내합니다.
- [Strict YAML 문법과 병합](docs/ko/syntax-and-merge.md) : 파서 제약, 파일 탐색, 계층 병합 우선순위, `rules:` 축약 규칙을 설명합니다.
- [번들 팩과 프리셋](docs/ko/packs-and-presets.md) : 내장 팩 6종과 시작 프리셋 7종의 구성과 용도를 비교합니다.
- [문법 코퍼스 README](plugness-iac/corpus/syntax/README.md) : 유효·무효 YAML 문법 테스트 사례를 모아 둔 안내입니다.

## FEP 기능 및 저장소 자산

`plugness-iac`은 `plugness` 코어와 FEP 프로토콜로 통신합니다. 파일을 변경하는 FEP 메서드는 변경 계획만 반환하며, 실제 경로 경계 검사·백업·사용자 확인·디스크 쓰기는 코어가 담당합니다.

- **FEP 메서드**
  - 필수 메서드 : `handshake`, `detect`, `compile`
  - 선택 작성·검사 메서드 : `init`, `packs.list`, `packs.show`, `packs.eject`, `fmt`, `migrate`, `schema`, `explain`, `export`
- **내장 자산**
  - `plugness-iac/packs/` : 버전 고정 번들 팩 6종
  - `plugness-iac/presets/` : 시작 프리셋 7종
  - `spec/yaml/` : YAML 작성용 JSON Schema
  - `plugness-iac/corpus/` : 문법 및 오류 입력 코퍼스
  - `conformance/yaml/` : 공유 적합성 테스트 시나리오
- **프런트엔드 크레이트 (`crates/`)**
  - `iac-syntax`, `iac-loader`, `iac-model` : Strict YAML 파싱, 파일 탐색, 모델 타입
  - `iac-packs`, `iac-merge`, `iac-rules` : 팩 해석, 계층 병합, `rules:` 축약 전개
  - `iac-tools`, `iac-diagnostics`, `iac-protocol` : 포맷터·스키마·내보내기 도구, 진단 메시지, FEP 프로토콜

## 빌드 및 테스트

소스에서 직접 빌드하고 테스트하려면 Rust 1.85 이상(edition 2024)이 필요합니다.

```sh
python assemble.py
cargo test --release --locked --workspace --lib
```

결정론적 변이 fuzz 테스트는 아래 명령으로 실행합니다.

```powershell
# Windows
pwsh -File plugness-iac/tools/fuzz.ps1 -Seconds 600
```

```sh
# Linux
sh plugness-iac/tools/fuzz-linux.sh 600
```
