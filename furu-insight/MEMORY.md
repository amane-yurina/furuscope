# furu-insight 지원 빌드

Windows x64 · Unity 2022.3.62f2 · IL2CPP 메타데이터 v31

| 파일 | SHA-256 |
| --- | --- |
| GameAssembly.dll | `81252AC3E0CB1DD0FFAD66607B7B7023BD7AE8867A96E1D0FDF96DB1CF2B104C` |
| global-metadata.dat | `673EF518B4AC8C3928C6FEFB1A6EC0977B86A2A042DD16A8D9DED61773F29C57` |

## 오프셋 (바이트, 0x 외에는 10진수)

| 기준 | 필드 |
| --- | --- |
| GameAssembly.dll | GameManager 클래스 RVA `0x4622EA0` (타입 정의 493, byval 41394) |
| Il2CppClass | 이름 +16, 정적 필드 +184 |
| GameManager 정적 필드 | UIManager +24, GameZoneManager +32 |
| GameZoneManager | 내 플레이어 +24, 상대 +32, 카드 영역 +40, 토큰 영역 +48, 카드 데이터 +72, 카드 상태 +80, 내 선택 카드 +96 |
| PlayerView | 로컬 여부 +32, 소유자 +132 |
| TokenZoneView | 로컬·공용 +40, 종류 +44, 값 +48 |
| CardZoneView | 로컬·공용 +32, 장수 +36, 영역 ID +40, 종류 +44, 카드 목록 +48 |
| CardStateMessage | 소유자 +20, 영역 ID +24, 카드 데이터 ID +28, 상태 +44 |
| UICardData | ID +16, 카드 코드 +24 |
| UsingCardView | 사용 카드 목록 +72 |
| UsingCardItem | CardBase +64, 인스턴스 ID +168, 효과 여부 +176, 소유자 +180, 선언 +192 |
| CardBase | 카드 데이터 ID +64, 앞면 여부 +68 |
| 공개 로그 | UIManager 패널 +16 → UIBattleLogPanel 목록 +112 → ReplayRecord 액션 +32 |
| ActionMessage | 종류 +20, 비공개 대상 +36, 페이로드 +40 |
| CardMovePayload | 출발 영역 +16, 도착 영역 +20, 이동 목록 +24, 이동 전 앞면 여부 +32, 소유권 변경 +33 |
| CardPayload | 카드 ID +16, 대리 카드 ID +20, 카드 데이터 ID +24, 사용자 +64 |
| Dictionary | 배열 +24, 개수 +32, 엔트리 24바이트 (키 +8, 값 +16) |
| List / 배열 / 문자열 | List 배열 +16·개수 +24, 배열 길이 +24·시작 +32, 문자열 길이 +16·시작 +20 |

## 코드값

- 토큰 영역은 라이프 513, 오라 514, 거리 517. 상대 영역 키는 종류에 `1 << 30`을 OR한다.
- 카드 영역은 덱 257, 손패 258, 덮음패 259, 버림패 260, 비장패 261, 부여패 262, 사용 중 263.
- 비장패는 미사용 0, 사용 2. 액션은 카드 이동 1, 재구성 3, 사용 확정 206. 공개 기록은 비공개 대상 0, 대리 카드 ID 0.
