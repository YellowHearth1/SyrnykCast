# Publishing a version

[Українською](RELEASING.uk.md)

For the maintainer. Pushing a tag such as `v0.1.0` starts `.github/workflows/release.yml`. It builds the ready image
for ordinary computers (amd64) and for ARM (arm64), puts it into GitHub's registry as
`ghcr.io/yellowhearth1/syrnykcast` and prepares the release page as a draft. Nothing else starts it: ordinary pushes
publish nothing.

## Before the tag

1. Run `sh scripts/check.sh` and open the site from a phone.
2. Choose the number `X.Y.Z`. While the first number is `0`, raise `Y` for new features and `Z` for fixes alone.
3. Write the same number in `version` of the `Cargo.toml` in the root and run `cargo check`, so that `Cargo.lock`
   follows.
4. In `CHANGELOG.md`, turn «Unreleased» into `## X.Y.Z`, and do the same in `CHANGELOG.uk.md`. Check the text of the
   release page:

   ```bash
   scripts/release-notes.sh X.Y.Z
   ```

5. Commit and push to `main`.

## The tag

```bash
git tag vX.Y.Z
```

```bash
git push origin vX.Y.Z
```

The workflow stops by itself when the tag, `Cargo.toml` and `CHANGELOG.md` name different versions, or when the built
image does not start.

## After the workflow

1. After the first version only: open the package's settings on GitHub and make it public. GitHub creates it private.
2. Try the image on a computer without the source build:

   ```bash
   deploy/container/start.sh --ready X.Y.Z
   ```

3. Open the draft on the releases page and press «Publish release». From then on every site learns of the version within
   a day.

## What the image carries

`/usr/share/doc/syrnykcast` in the image holds `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES.md` and
`third-party-crates.txt`, the licence texts of every crate the server is built from. `scripts/crate-licences.sh` collects
them during the build. The nudity filter's model lies in `/usr/share/syrnykcast/nudenet` with its own licence.
