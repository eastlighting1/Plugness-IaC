# Plugness YAML 프런트엔드 (`plugness-iac`)

> 언어: [English](README.md) | **한국어** | [简体中文](README.zh-CN.md)

**`plugness-iac`**은 Plugness용 Terraform 스타일 Strict YAML 설정 프런트엔드(`plugness-frontend-yaml`)입니다. 프로젝트 내부의 YAML 리소스를 파싱하고, 번들 팩과 계층 병합을 해석하며, `rules:` 축약 문법과 Brief 템플릿을 전개해 `plugness` 코어가 소비하는 공통 정규 IR을 생성합니다.

## 주요 특징

- **Strict YAML 보안 경계**: anchor(`&`), alias(`*`), merge key(`<<`), 임의 tag, 중복 key, 양방향(bidi) 제어 문자, 프로젝트 루트 밖 symlink/junction 탈출을 모두 거부합니다. 파일 크기·노드·중첩·연산량(fuel) 상한을 강제합니다.
- **결정론적 계층 병합**: 번들 팩(`use:`), 프로젝트 기본값, Blueprint 덮어쓰기, 명시적 `$append`/`$prepend` 목록 연산자, `--set` CLI 오버라이드를 필드별 출처(provenance)와 함께 조합합니다.
- **작성 편의 기능**: 버전 고정 팩 6종, 시작 프리셋 7종, `rules:` 축약 전개, 주석 보존 포맷터(`fmt`), 에디터 JSON Schema 내보내기(`schema`), 검증된 IR 왕복 변환(`export`)을 제공합니다.
- **Ontology 프런트엔드와 완전한 IR 동등성**: `plugness-onto`와 동일한 15종 리소스와 스냅샷 ID를 생성합니다.

## 빠른 시작

Windows x64에서 Python 3.11 이상 또는 Node.js 20 이상으로 설치하세요. 아래 방법 중 하나를 선택하세요.

`uv add "plugness-core[iac]"` · `npm i plugness-core plugness-iac`

Turtle 변환에는 두 프런트엔드가 필요합니다. `uv add plugness` 또는 `npm i plugness`로 설치하세요.

프로젝트에 설치했다면 아래 `plugness` 대신 `uv run plugness` 또는 `npx plugness`를 사용하세요.

```powershell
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

| 문서 | English | 한국어 | 简体中文 |
| --- | --- | --- | --- |
| 사용자 가이드 (수준 0–3) | [guide.md](docs/en/guide.md) | [guide.md](docs/ko/guide.md) | [guide.md](docs/zh-CN/guide.md) |
| Strict YAML 문법과 병합 | [syntax-and-merge.md](docs/en/syntax-and-merge.md) | [syntax-and-merge.md](docs/ko/syntax-and-merge.md) | [syntax-and-merge.md](docs/zh-CN/syntax-and-merge.md) |
| 번들 팩과 프리셋 | [packs-and-presets.md](docs/en/packs-and-presets.md) | [packs-and-presets.md](docs/ko/packs-and-presets.md) | [packs-and-presets.md](docs/zh-CN/packs-and-presets.md) |

기존 경로 안내: [USER-GUIDE.md](USER-GUIDE.md) · [corpus/syntax/README.md](plugness-iac/corpus/syntax/README.md).

## FEP 기능 및 자산

- **필수 FEP 메서드**: `handshake`, `detect`, `compile`
- **선택 FEP 메서드**: `init`, `packs.list`, `packs.show`, `packs.eject`, `fmt`, `migrate`, `schema`, `explain`, `export`
- **파일 쓰기는 코어가 소유**: 모든 파일 변경 메서드는 계획만 반환하며, 실제 경로 제한·백업·확인은 `plugness` 코어가 담당합니다.
- **자산**: 번들 팩 6종(`plugness-iac/packs/`), 시작 프리셋 7종(`plugness-iac/presets/`), YAML 작성 스키마(`spec/yaml/`), 문법·오류 코퍼스(`plugness-iac/corpus/`), 공유 적합성 시나리오(`conformance/yaml/`).

## 빌드 및 테스트

프런트엔드 crate(`iac-syntax`, `iac-loader`, `iac-model`, `iac-packs`, `iac-merge`, `iac-rules`, `iac-tools`, `iac-diagnostics`, `iac-protocol`)는 `crates/`에 있으며 루트 Cargo workspace(Rust 1.85+ / edition 2024)에서 빌드합니다.

```sh
python assemble.py
cargo test --release --locked --workspace --lib
```

결정론적 변이 fuzz 실행:

```powershell
# Windows
pwsh -File plugness-iac/tools/fuzz.ps1 -Seconds 600
```

```sh
# Linux
sh plugness-iac/tools/fuzz-linux.sh 600
```
