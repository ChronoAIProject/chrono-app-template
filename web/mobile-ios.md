# Check the component preview in iPhone Safari

On a Mac with full Xcode, install an iOS Simulator runtime that supports iPhone 16e. Use the default [web template](../README.md) with the component preview enabled. Start Vite on loopback, then run the check from the repository root in another terminal.

```sh
npm ci --prefix web
npm run dev --prefix web -- --host 127.0.0.1 --port 5194 --strictPort
```

```sh
sh web/starter-ios.sh 5194
```

Use the Vite port if different. The script opens `/zh/developers` on loopback, creates a fresh iPhone 16e, targets only that simulator by ID, runs one XCUITest and removes the simulator on exit. It checks Safari and the iOS software keyboard alongside the desktop and mobile emulation checks in `web/starter-smoke.sh`. The portal requests configuration and session data on startup. The component preview works without a running API or an account.

Exit 0 requires all assertions and seven PNGs. The script prints its temporary evidence directory. Inspect the images before signing off on visual quality. For a nonzero exit, check `boot.log`, `xcode.log` and `starter.xcresult`. Keep logs and screenshots local unless reviewed for sharing.

| Screenshots | What to verify |
| --- | --- |
| 01–02 | The Chinese 快速开始 heading is legible. Pick English from the language menu and check for Quickstart. |
| 03 | Landscape preserves the language and keeps the controls within the page width. Inspect the edges near the notch. |
| 04 | Return to portrait, submit an empty application name, then type 73 with the software keyboard. Check that the input remains visible above it. |
| 05–06 | Submit the preview, rotate again and check that the name and success message remain available. |
| 07 | Return to portrait and tap Reset. The name and success message should clear. |

The width check flags oversized boxes in the four-character Chinese heading. Safari accessibility can report the expected string even when glyphs are missing. Check the pixels in 01-zh as well.

For release testing, repeat on a physical iPhone with an HTTPS QA site and record the OS and Safari versions. Check the home indicator, keyboard and back gesture. Simulator timings do not describe end-user performance.

## Desktop and touch checks with EgoLite

Start the web app as above. With EgoLite and its `ego-browser` CLI available, run `sh web/starter-smoke.sh 5194` from the repository root. It checks name validation, switching languages, submission feedback, reset, contrast and the quickstart link. The desktop pass uses 1360×900. Chromium touch emulation rotates between 375×812 and 812×375 at device pixel ratio 3. The script checks that each tap reaches the intended control. Check the software keyboard and system gestures on actual target platforms.

A confirmed failure prints a draft and exits 1. To publish, explicitly append `--file-issues OWNER/REPO`. It requires a matching GitHub origin, authenticated `gh`, issue access and a `bug` label. Inside Codex it also uses `chrono-instructions`, `jq` and `uuidgen`. Only matching failures on two runs are eligible. The script checks open issues for duplicates and omits screenshots and form input. A missing control or failed lookup stops filing. Avoid concurrent reporters. A live task owner can reuse its matching task space with `STARTER_REUSE=1`.
