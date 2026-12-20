# Звідки код Lystuvalka

[English](LYSTUVALKA-SOURCES.md)

Шифрування Lystuvalka і її профілю в SyrnykCast, Lystuvalka Lite, складено з відомих відкритих протоколів і
бібліотек, а не з власної криптографії (вимога В-762). Ця сторінка перелічує кожен із них: першоджерело, точну
версію, ліцензію, стандарт і знайдені аудити, — а окремо те, що ми написали самі. Задум — у
[MESSENGER-PROTOCOL.md](MESSENGER-PROTOCOL.uk.md), розділ 3.5.

Аудити шукали 13 грудня 2026 на сторінках самих проєктів і аудиторів, а не з пам'яті. «Аудиту не знайдено» означає
саме це: шукали й не знайшли.

## Протоколи й стандарти

| Що | Стандарт | Стан |
|---|---|---|
| Групи й розмови | [RFC 9420](https://www.rfc-editor.org/rfc/rfc9420) (MLS) | RFC |
| Постквантові набори MLS 0x0014 і 0x0017 | [draft-ietf-mls-pq-ciphersuites](https://datatracker.ietf.org/doc/draft-ietf-mls-pq-ciphersuites/) | чернетка |
| Обмін ключами ML-KEM-1024 | [FIPS 203](https://csrc.nist.gov/pubs/fips/203/final) | стандарт |
| Підписи особи ML-DSA-87 | [FIPS 204](https://csrc.nist.gov/pubs/fips/204/final) | стандарт |
| Підписи особи SLH-DSA-SHA2-256s | [FIPS 205](https://csrc.nist.gov/pubs/fips/205/final) | стандарт |
| ECDSA на P-384 | [FIPS 186-5](https://csrc.nist.gov/pubs/fips/186-5/final), детерміноване одноразове число — [RFC 6979](https://www.rfc-editor.org/rfc/rfc6979) | стандарт |
| SHA-384 | [FIPS 180-4](https://csrc.nist.gov/pubs/fips/180-4/upd1/final) | стандарт |
| HPKE всередині MLS | [RFC 9180](https://www.rfc-editor.org/rfc/rfc9180); гібридний KEM 0x0051 з [draft-ietf-hpke-pq](https://datatracker.ietf.org/doc/draft-ietf-hpke-pq/) | RFC; чернетка |
| Ключ особи з трьох підписів | правило «мають пройти всі» з [draft-ietf-lamps-pq-composite-sigs](https://datatracker.ietf.org/doc/draft-ietf-lamps-pq-composite-sigs/) | чернетка |

## Бібліотеки, які вже використовуємо

Версії — з [Cargo.lock](../Cargo.lock); пакети самого протоколу закріплено точно (`=x.y.z`) у
[crates/syrnyk-msg/Cargo.toml](../crates/syrnyk-msg/Cargo.toml).

| Бібліотека | Версія | Ліцензія | Що реалізує | Аудити |
|---|---|---|---|---|
| [ml-dsa](https://github.com/RustCrypto/signatures/tree/master/ml-dsa) (RustCrypto) | 0.1.3 | Apache-2.0 OR MIT | FIPS 204 | немає: README пише, що незалежного аудиту не було («has never been independently audited») |
| [slh-dsa](https://github.com/RustCrypto/signatures/tree/master/slh-dsa) (RustCrypto) | 0.2.0 | Apache-2.0 OR MIT | FIPS 205 | немає: те саме в README |
| [p384](https://github.com/RustCrypto/elliptic-curves/tree/master/p384) (RustCrypto) | 0.14.0 | Apache-2.0 OR MIT | арифметика P-384 | немає: README пише, що арифметику незалежно не перевіряли |
| [ecdsa](https://github.com/RustCrypto/signatures/tree/master/ecdsa) (RustCrypto) | 0.17.1 | Apache-2.0 OR MIT | ECDSA, RFC 6979 | немає: те саме в README |
| [primeorder](https://github.com/RustCrypto/elliptic-curves/tree/master/primeorder), [elliptic-curve](https://github.com/RustCrypto/traits/tree/master/elliptic-curve) | 0.14.0, 0.14.3 | Apache-2.0 OR MIT | формули кривих, спільні трейти | primeorder: немає, сказано в README; elliptic-curve: аудиту не знайдено |
| [crypto-bigint](https://github.com/RustCrypto/crypto-bigint) (RustCrypto) | 0.7.11 | Apache-2.0 OR MIT | великі числа зі сталим часом | [огляд NCC Group](https://www.nccgroup.com/us/research-blog/public-report-entropyrust-cryptography-review/) давнішої версії; README зазначає, що код відтоді помітно змінився |
| [sha2](https://github.com/RustCrypto/hashes/tree/master/sha2) (RustCrypto) | 0.11.3 | MIT OR Apache-2.0 | FIPS 180-4 | аудиту не знайдено |

Тести на офіційних векторах NIST ACVP для ML-DSA-87 і SLH-DSA-SHA2-256s (генерація ключів, підпис, перевірка,
зокрема навмисно зіпсовані NIST підписи) — у [crates/syrnyk-msg/tests/acvp.rs](../crates/syrnyk-msg/tests/acvp.rs);
звідки вектори — у [tests/vectors/README.md](../crates/syrnyk-msg/tests/vectors/README.md).

## Бібліотеки, заплановані на наступні зрізи

У Cargo.lock їх ще немає; версії — найновіші на crates.io 13 грудня 2026, закріпимо їх, коли додамо.

| Бібліотека | Версія | Ліцензія | Що реалізує | Аудити |
|---|---|---|---|---|
| [OpenMLS](https://github.com/openmls/openmls) | 0.10.0-rc.2 (стабільна 0.9.2) | MIT | RFC 9420, постквантові набори | [аудит безпеки SRLabs](https://blog.openmls.tech/posts/2026-05-27-independent-audit/) за кошти Sovereign Tech Agency, оголошено 27 травня 2026: 8 вад, одна «High»; виправлено в OpenMLS 0.8.1 і 0.7.3, крім однієї «Low»; новіші версії цілком не перевірялися |
| [openmls_rust_crypto](https://github.com/openmls/openmls/tree/main/openmls_rust_crypto) | 0.7.0-rc.2 (стабільна 0.6.0) | MIT | постачальник OpenMLS на RustCrypto | наскільки ми змогли з'ясувати, лише як частина OpenMLS |
| [hpke-rs](https://crates.io/crates/hpke-rs) | 0.8.2 | MPL-2.0 | RFC 9180 | аудиту не знайдено; [RUSTSEC-2026-0071](https://rustsec.org/advisories/RUSTSEC-2026-0071) (повторне одноразове число, виправлено в 0.6.0) та інші знахідки статті нижче |
| [ml-kem](https://github.com/RustCrypto/KEMs/tree/master/ml-kem) (RustCrypto) | 0.3.8 | Apache-2.0 OR MIT | FIPS 203 | немає: README пише, що незалежного аудиту не було |
| [libcrux-ml-kem](https://crates.io/crates/libcrux-ml-kem), libcrux-ml-dsa | 0.0.13 | Apache-2.0 | FIPS 203, FIPS 204 | аудиту не знайдено; частину коду формально перевірили самі автори ([Cryspen](https://cryspen.com/post/ml-kem-verification/)); стаття [ePrint 2026/192](https://eprint.iacr.org/2026/192) «Verification Theatre» описує вади в libcrux і hpke-rs, яких ця перевірка не помітила |

Дві незалежні реалізації ML-KEM (`ml-kem` від RustCrypto і `libcrux-ml-kem`) у тестах перевірятимуть одна одну
(зріз 2), бо жодна не має незалежного аудиту.

## Що написали ми самі

Усе це — у [crates/syrnyk-msg](../crates/syrnyk-msg), без `unsafe` і без вводу-виводу, з тестами й ціллю фазингу
(`fuzz/fuzz_targets/msg_envelope.rs`). Нового шифру тут немає — лише склеювання й формати:

- читання й запис мовою TLS-presentation з векторами змінної довжини, як у MLS (`codec.rs`);
- формат конверта: версія протоколу, набір шифрів, тип і вміст (`envelope.rs`);
- реєстр наборів і відмова від усього поза ним, без узгодження вниз (`registry.rs`);
- ключ особи: як три підписи поєднано, позначено й записано, та ідентифікатор особи як позначений геш SHA-384
  (`identity.rs`);
- формат сертифіката пристрою (`certificate.rs`).

Заплановане, що з'явиться в цьому списку, коли буде написано: реле й доставка на сайті, файл відновлення, постачальник
набору 0x0014 для OpenMLS, якщо OpenMLS не додасть його сам (зріз 7а).

## Як ми оновлюємося разом із першоджерелами

- Версії закріплено: `Cargo.lock` у репозиторії, перевірки збирають із `--locked`; молоді постквантові пакети
  закріплено через `=`. Оновлення — свідома зміна, після якої знову проходять вектори й усі тести.
- `scripts/check.sh` запускається перед кожною зміною. Він проганяє `cargo audit` (база [RustSec](https://rustsec.org/))
  і `cargo deny` (відомі вразливості, відкликані версії, ліцензії, джерела). Залежність із відомою вразливістю зупиняє
  перевірку, тож жодну зміну не приймуть, доки її не оновлено.
- Виправлення безпеки першоджерела беремо, щойно його випущено: оновлюємо залежність, знову проганяємо тести й
  вектори, і виправлення йде в наступну збірку.
- Попередження безпеки GitHub ми бачимо лише тоді, коли вони потрапили й у RustSec; окремого стеження за GitHub ще
  немає. Нотатки до випусків OpenMLS, RustCrypto і libcrux читаємо під час кожної зміни версії.
