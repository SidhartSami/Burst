# Burst releases

**Burst 1.x** is the original Python desktop line. **Burst 2.0** is the Rust rewrite, currently in preview. The stable installer, About screen and historical tag may say `v2.0.0` because that number was published before this naming change. The [original release](https://github.com/SidhartSami/Burst/releases/tag/v2.0.0) keeps its tag and asset names so bookmarks, checksums and automated downloads remain valid.

## Choosing a version

Burst follows Apple's [major, minor and patch format](https://developer.apple.com/documentation/bundleresources/information-property-list/cfbundleshortversionstring). Public headings can shorten 2.0.0 to 2.0. Package metadata always uses three numbers.

| Change since the last stable release | Example | Version |
| --- | --- | --- |
| New generation or incompatible change | Replace the Python desktop engine with Rust | 2.0.0 |
| Maintenance | Fix a resume error, improve speed, or correct a layout | 2.0.1 |
| Another maintenance release | Fix a browser connection issue | 2.0.2 |
| Compatible feature | Add a data budget for hotspots | 2.1.0 |
| Maintenance after that feature | Correct data usage totals | 2.1.1 |

Increment the highest applicable field once per release and reset lower fields to zero. Commits and rebuilds do not consume patch numbers. Track build iterations separately with the CI run number and source commit.

## Publishing

1. Update the Rust package version in Cargo.toml and refresh Cargo.lock. Match the frontend package and lockfile, Windows installer and macOS short version. Run `node --test tests/version.test.cjs`.
2. Run the [native checks](https://github.com/SidhartSami/Burst/actions/workflows/native.yml) and verify upgrades, browser integration and the packaged app on each supported platform.
3. Use a distinct tag such as `desktop-v2.0.0-preview.1` for the first preview. Mark previews as prereleases and leave the stable download links alone. Reserve `desktop-v2.0.0` for the tested Rust release, then use `desktop-v2.0.1` for a fix. Never move the historical `v2.0.0` tag.
4. Use the release title **Burst 2.0 — Rust Preview 1** for a preview or **Burst 2.0.1 — Resume fixes** for a maintenance release. Publish platform packages with checksums and update the website links after verifying them.

Chrome and Firefox extensions have independent store versions. Update them only when an extension changes. Website deployments use commit IDs.
