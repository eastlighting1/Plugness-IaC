# Plugness YAML 프런트엔드 (`plugness-iac`)

> 언어: [English](README.md) | **한국어** | [简体中文](README.zh-CN.md)

`plugness-iac`은 Plugness용 Terraform 스타일 Strict YAML 설정 프런트엔드(`plugness-frontend-yaml`)입니다. 프로젝트 내부의 YAML 리소스를 파싱하고, 번들 팩과 계층 병합을 처리하며, `rules:` 축약 문법과 Brief 템플릿을 전개해 `plugness` 코어가 사용하는 공통 정규 IR을 생성합니다.

```mermaid
flowchart LR
  Y["YAML 파일"] --> P["Strict 파서"]
  P --> M["팩 및 계층 병합"]
  M --> R["규칙 전개"]
  R --> IR["정규 IR"]
```

## 주요 특징

Strict YAML은 설정 파일에 숨은 동작이 섞이지 않도록 엄격한 보안 경계를 둡니다. anchor(`&`), alias(`*`), merge key(`<<`), 임의 tag, 중복 키, 양방향(bidi) 제어 문자, 프로젝트 루트 밖으로 벗어나는 symlink와 junction은 모두 거부합니다. 파일 크기, 노드 수, 중첩 깊이, 파서 연산량(fuel)에도 상한을 둡니다.

설정 계층은 번들 팩(`use:`), 프로젝트 기본값, Blueprint 덮어쓰기, 명시적 `$append`/`$prepend` 목록 연산, `--set` CLI 인자 순으로 항상 일정하게 병합되며 필드별 출처(provenance)를 함께 기록합니다. 버전이 고정된 팩 6종, 시작 프리셋 7종, `rules:` 축약 전개, 주석을 보존하는 포맷터(`fmt`), 에디터용 JSON Schema 내보내기(`schema`), 재컴파일 검증을 거치는 IR 변환(`export`)을 기본 제공합니다.

두 프런트엔드는 같은 15종 리소스와 동일한 스냅샷 ID로 컴파일되므로 `plugness-iac`과 `plugness-onto` 사이를 손실 없이 변환할 수 있습니다.

## 빠른 시작

Windows x64에서 Python 3.11 이상 또는 Node.js 20 이상으로 설치합니다. 아래 방법 중 하나를 선택하세요.

`uv add "plugness-core[iac]"` · `npm i plugness-core plugness-iac`

Turtle 형식으로 변환하려면 두 프런트엔드가 모두 필요합니다. `uv add plugness` 또는 `npm i plugness`로 설치하세요. 프로젝트에 로컬로 설치했다면 아래 명령에서 `plugness` 대신 `uv run plugness` 또는 `npx plugness`를 사용하세요.

```sh
# 프리셋으로 YAML 프로젝트 초기화
plugness init --frontend yaml --preset readonly
plugness pack lock
plugness validate

# 에디터 스키마 내보내기 및 포맷 확인
plugness schema export
plugness fmt --yes
plugness fmt --check

# Golden Image 고정 또는 온톨로지 프로젝트로 변환
plugness freeze
plugness convert --to onto --out ontology-copy
```

## 문서

프리셋 초기화부터 정책, 운영 리소스, 왕복 변환까지 단계별로 익히려면 [사용자 가이드 (수준 0–3)](docs/ko/guide.md)([English](docs/en/guide.md) | [简体中文](docs/zh-CN/guide.md))부터 읽어 보세요. 파서 제약과 계층 병합 우선순위는 [Strict YAML 문법과 병합](docs/ko/syntax-and-merge.md)([English](docs/en/syntax-and-merge.md) | [简体中文](docs/zh-CN/syntax-and-merge.md))에서, 내장 기준선 구성은 [번들 팩과 프리셋](docs/ko/packs-and-presets.md)([English](docs/en/packs-and-presets.md) | [简体中文](docs/zh-CN/packs-and-presets.md))에서 확인할 수 있습니다.

추가 참고 자료: [문법 코퍼스 README](plugness-iac/corpus/syntax/README.md)

## FEP 기능 및 자산

`plugness-iac`은 필수 FEP 메서드(`handshake`, `detect`, `compile`)와 함께 작성·검사 보조용 선택 메서드(`init`, `packs.list`, `packs.show`, `packs.eject`, `fmt`, `migrate`, `schema`, `explain`, `export`)를 제공합니다. 파일을 변경하는 FEP 메서드는 변경 계획만 반환하며, 실제 경로 경계 검사, 백업, 사용자 확인과 디스크 쓰기는 `plugness` 코어가 담당합니다.

내장 자산은 번들 팩 6종(`plugness-iac/packs/`), 시작 프리셋 7종(`plugness-iac/presets/`), YAML 작성 스키마(`spec/yaml/`), 문법·오류 코퍼스(`plugness-iac/corpus/`), 공유 적합성 시나리오(`conformance/yaml/`)로 구성됩니다.

## 빌드 및 테스트

프런트엔드 crate(`iac-syntax`, `iac-loader`, `iac-model`, `iac-packs`, `iac-merge`, `iac-rules`, `iac-tools`, `iac-diagnostics`, `iac-protocol`)는 `crates/` 아래에 있으며 루트 Cargo workspace(Rust 1.85+, edition 2024)에서 빌드합니다.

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
