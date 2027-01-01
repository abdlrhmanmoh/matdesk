# Make a release

A release is a tag and two files, `matdesk-linux-x86_64.zip` and `matdesk-linux-x86_64.zip.sha256`, with [two more for Windows](#windows). Their names never change, so the links to the latest ones always work, and `scripts/install.sh` gets both: a release without the second one cannot be installed by it. `scripts/release.sh` does all of it.

Before a change goes into `main`, and again before a release:

```sh
sh scripts/check.sh
```

It checks format and lints, runs every test with overflow checks on and the main ones again as an older processor would, builds the Linux and Windows programs, tries them and compares their maps. That takes some minutes and nothing leaves the computer. What the computer lacks for a part is listed as not checked: `rustup target add x86_64-unknown-linux-musl x86_64-pc-windows-gnu`, `mingw-w64` and Wine. The release scripts run it themselves unless it has passed at the same commit.

`MATDESK_DAMAGE=20000 cargo test --profile checked --test damaged` tries many more broken pictures, fonts, drawings and models than the usual few. Do that after changing a file reader.

1. Set the new version in `Cargo.toml`, run `cargo check` so that `Cargo.lock` follows, and merge that into `main` with everything else that goes in. Versions are `0.MINOR.PATCH`: MINOR for new nodes, graphs or tools, PATCH for corrections.
2. On an unchanged checkout of `main`, build and try the file:

   ```sh
   sh scripts/release.sh
   ```

   It needs `rustup target add x86_64-unknown-linux-musl` once. The program is static, so it runs on any distribution. The script unpacks the zip into an empty folder and checks the version, the four agent tools and one material, then runs the installer on it in an empty home folder.
3. Write a few plain lines on what is new and publish:

   ```sh
   sh scripts/release.sh --publish NOTES.md
   ```

   This needs `gh` signed in with write access. It builds and checks again, refuses a commit that is not `main` on GitHub or a version that is already out, uploads to a draft, downloads the file back, compares it, and only then publishes. The tag `vVERSION` lands on the commit that was built.

A published version is not replaced. A mistake gets a new PATCH version.

The [web pages](../web/README.md) are built and put out apart from a release, with `scripts/pages.sh`.

`scripts/package-linux.sh` is a separate way to build a folder, a `.tar.gz` and, when `appimagetool` is on `PATH` or `APPIMAGETOOL` names it, an `.AppImage` for the machine it runs on.

## Windows

`scripts/release-windows.sh` builds `matdesk-windows-x86_64.zip` and its `.sha256`, and does not publish: [Windows](windows.md). Every release needs these two as well, because the links to the latest Windows files would otherwise lead nowhere. Right after the release, from the same commit:

```sh
sh scripts/release-windows.sh
gh release upload vVERSION target/release-zip/matdesk-windows-x86_64.zip target/release-zip/matdesk-windows-x86_64.zip.sha256
```
