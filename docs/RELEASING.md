# Releasing a new version

1. Change `version` in `launcher/Cargo.toml` (for example `0.1.0-beta.2`).
2. Commit and push:
   ```
   git add .
   git commit -m "Version 0.1.0-beta.2"
   git push
   ```
3. Create and push a tag that matches the version:
   ```
   git tag v0.1.0-beta.2
   git push origin v0.1.0-beta.2
   ```
4. GitHub Actions builds `kilonix.exe`, zips it, writes the SHA-256 file and creates the release
   (marked pre-release when the tag contains "beta"). Watch it in the Actions tab.
5. Open the release on GitHub, check the zip, and edit the release notes if you want.

Before the first release, search the project for `YOUR-GITHUB-USERNAME` and
`[YOUR NAME]` and fill them in (`launcher/src/main.rs`, `README.md`, `LICENSE`).

## How the in-app update check works

Kilonix asks GitHub for the list of releases (`api.github.com/repos/<you>/kilonix/releases`)
and compares the newest tag with its own version. Beta builds also see pre-releases; stable
builds only see normal releases. So the tag must be a valid version such as `v0.1.0-beta.2`.
The check needs a **public** repository. It currently only tells the user a new version exists
and opens the download page; it does not install anything.
