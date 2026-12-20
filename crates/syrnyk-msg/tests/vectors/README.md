# NIST ACVP test vectors (subset)

The two JSON files here are a small subset of the official test vectors of NIST's Automated
Cryptographic Validation Protocol, used by `tests/acvp.rs` to check the ML-DSA-87 and
SLH-DSA-SHA2-256s implementations that the identity key relies on.

- Source: <https://github.com/usnistgov/ACVP-Server>, commit
  `c719d09ba78c58c8a2083f0967c23fafb2e088bc` (2026-12-01), files
  `gen-val/json-files/{ML-DSA,SLH-DSA}-{keyGen,sigGen,sigVer}-FIPS20{4,5}/internalProjection.json`.
- Downloaded and reduced on 2026-12-13.
- Status: work of the National Institute of Standards and Technology, a US government agency; not
  subject to copyright protection within the United States. The repository's notice, kept below
  as it asks, applies everywhere else.

## What was changed

The files were cut down from about 84 MB to about 420 KB; no value inside a kept test was changed.

- Only the parameter sets the identity key uses: ML-DSA-87 and SLH-DSA-SHA2-256s.
- Only the interface the identity key uses: `signatureInterface: external`, `preHash: pure`, and for
  signing `deterministic: true`.
- From each group, a few tests: the first two key generation tests; the signing tests with the
  shortest messages (two for ML-DSA, one for SLH-DSA, whose signature alone is 29 792 bytes); for
  verification the shortest passing test and the shortest failing test of each reason (three for
  ML-DSA; two for SLH-DSA, where "modified signature - R" was left out because it fails through the
  same message digest as "modified message").
- Fields a test does not use were dropped: `sk` in verification tests, `additionalRandomness` in
  SLH-DSA verification tests. Each mode keeps the file's top-level fields (`vsId`, `algorithm`,
  `mode`, `revision`, `isSample`) and its group's fields, under `testGroup`.

The test IDs (`tcId`) are the original ones, so every test can be compared with the source file.

## Notice of the source repository (ACVP-Server, README, section "License")

NIST-developed software is provided by NIST as a public service. You may use, copy, and distribute
copies of the software in any medium, provided that you keep intact this entire notice. You may
improve, modify, and create derivative works of the software or any portion of the software, and you
may copy and distribute such modifications or works. Modified works should carry a notice stating
that you changed the software and should note the date and nature of any such change. Please
explicitly acknowledge the National Institute of Standards and Technology as the source of the
software.

NIST-developed software is expressly provided "AS IS." NIST MAKES NO WARRANTY OF ANY KIND, EXPRESS,
IMPLIED, IN FACT, OR ARISING BY OPERATION OF LAW, INCLUDING, WITHOUT LIMITATION, THE IMPLIED WARRANTY
OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE, NON-INFRINGEMENT, AND DATA ACCURACY. NIST
NEITHER REPRESENTS NOR WARRANTS THAT THE OPERATION OF THE SOFTWARE WILL BE UNINTERRUPTED OR
ERROR-FREE, OR THAT ANY DEFECTS WILL BE CORRECTED. NIST DOES NOT WARRANT OR MAKE ANY REPRESENTATIONS
REGARDING THE USE OF THE SOFTWARE OR THE RESULTS THEREOF, INCLUDING BUT NOT LIMITED TO THE
CORRECTNESS, ACCURACY, RELIABILITY, OR USEFULNESS OF THE SOFTWARE.

You are solely responsible for determining the appropriateness of using and distributing the
software and you assume all risks associated with its use, including but not limited to the risks
and costs of program errors, compliance with applicable laws, damage to or loss of data, programs or
equipment, and the unavailability or interruption of operation. This software is not intended to be
used in any situation where a failure could cause risk of injury or damage to property. The software
developed by NIST employees is not subject to copyright protection within the United States.

## SHA-256 of the source files

```text
d4f2771fcb883f8cb77503b6e10416b0e2d4f7c20f5cd4998fa387a3b8ac9c8c  ML-DSA-keyGen-FIPS204/internalProjection.json
ba88872cab864233a00a440bd8702fc6592ab28c46f556d608c82e36a6b0d3b6  ML-DSA-sigGen-FIPS204/internalProjection.json
4854f7925098fab1a5d934ad9d18c7173588257fded326749977630d5fe9173a  ML-DSA-sigVer-FIPS204/internalProjection.json
37e3005b8c9592ea602157e46eb7d9cd17d95455b9c5fc0c1a1a4726609c8592  SLH-DSA-keyGen-FIPS205/internalProjection.json
88ebee9d9aa95a38cd4ecf6c0bb63668782c3af9a931acbcd6364f86e6693347  SLH-DSA-sigGen-FIPS205/internalProjection.json
fc63f0985992bad1e68d24a74b3eec2b82199b4a94b06ba7195b61c44ec092d0  SLH-DSA-sigVer-FIPS205/internalProjection.json
```
