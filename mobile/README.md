# React Native starter

**English** · [简体中文](README.zh.md)

The home screen uses your app name and accent color. Switch languages and open Settings without a website, API, login or cloud project.

<!-- template -->
## Start a new app

From the repository root, use Node.js 24 without installing dependencies first. Choose a new directory outside `mobile/` under an existing parent. The command refuses existing destinations and copies only registered template files. Local environment settings, Git history, dependencies and build outputs stay behind.

```sh
node mobile/init.ts ../my-mobile --name "North Star" --slug north-star --id com.example.northstar --scheme northstar --color '#315B8A'
cd ../my-mobile
```

`--slug` names the Expo project and npm package. Start with a lowercase letter and use lowercase letters, digits and hyphens. Supply a unique dotted iOS and Android identifier with `--id`. The scheme defaults to the slug. Optional `--color` accepts a dark `#RRGGBB` accent for white button labels. Run `node --test mobile/src/init.test.ts` from the repository root to check the initializer.

<!-- /template -->
## Run the app

Use Node.js 24, pnpm 10.2.1 and Expo Go for SDK 55. Start an iOS simulator with Xcode on macOS or an Android emulator with the Android SDK and adb.

```sh
pnpm install --frozen-lockfile
pnpm start
```

Press `i` or `a` in Metro, or start with `pnpm ios` or `pnpm android`. A phone on the same trusted network can scan the QR code. Dismiss the Expo Go introduction and disable its floating Tools button if it covers Settings.

Set `expo.name` and `expo.extra.brandColor` in `app.json`, reload and check the home screen. Replace the home content in [App.tsx](App.tsx) and edit button labels in [src/messages.ts](src/messages.ts). [Native controls](COMPONENTS.md) · [Navigation and deep links](NAVIGATION.md) · [Requests](NETWORK.md) · [QA packages](BUILDS.md)

Run `pnpm exec expo prebuild` in your copy to generate Xcode and Android projects. Generated directories are ignored. Keep native customizations in app config or config plugins. Configure signing and distribution in your own project.

## Choose an environment

Set `APP_VARIANT` in `.env.local` or in the shell before starting Expo. With no value configured, the default is `development`. A blank or unrecognized value stops configuration. Each variant derives its identifiers from `app.json`.

| APP_VARIANT | App name | iOS bundle ID and Android package | URL scheme |
| --- | --- | --- | --- |
| development | Chrono Mobile Dev | com.example.chronomobile.dev | chrono-mobile-dev |
| qa | Chrono Mobile QA | com.example.chronomobile.qa | chrono-mobile-qa |
| production | Chrono Mobile | com.example.chronomobile | chrono-mobile |

```sh
APP_VARIANT=qa pnpm exec expo config --type public
APP_VARIANT=qa pnpm start
```

Restart Metro when changing variants. Use the same setting for prebuild, native builds and JS export. Regenerate native projects in a fresh copy when changing IDs. Expo Go runs inside its own app ID. To check side-by-side installation and custom schemes, install separate native builds. Public config can include a QA capture key, so keep its output private.

## Native acceptance

Use Maestro CLI 2.14 on dedicated simulators. Stop any previous Metro process for this app before using the explicit device workflow below. Prefer IPv4 when localhost binds only to IPv6.

```sh
NODE_OPTIONS=--dns-result-order=ipv4first pnpm exec expo start --go --localhost --port 8096
```

In a second terminal in the same directory, set IOS_ID or ANDROID_ID to the listed device. Run the corresponding block. Confirm any first-run prompts before starting Maestro.

```sh
xcrun simctl list devices booted
xcrun simctl openurl "$IOS_ID" exp://127.0.0.1:8096
maestro test --device "$IOS_ID" -e APP_ID=host.exp.Exponent .maestro/starter.yaml

adb devices -l
adb -s "$ANDROID_ID" reverse --no-rebind tcp:8096 tcp:8096
adb -s "$ANDROID_ID" shell am start -a android.intent.action.VIEW -d exp://127.0.0.1:8096 -p host.exp.exponent
maestro test --device "$ANDROID_ID" -e APP_ID=host.exp.exponent .maestro/starter.yaml
adb -s "$ANDROID_ID" reverse --remove tcp:8096
```

Reload the Chinese home screen before each flow. Check the app name and open and close Settings. Substitute `.maestro/navigation.yaml` to test Back and `.maestro/language.yaml` to check language changes on both screens. Start `.maestro/landscape.yaml` in portrait and check that the dialog and language survive rotation. Use synthetic inputs. Check physical devices and signed apps separately before shipping.

Run `node --test src/starter.test.ts src/routes.test.ts` for state and navigation. The template registers installation, type checking, tests and JS export for both platforms in GitHub CI. Run simulator flows separately.

## Verify native events in PostHog QA

Android Expo Go runs Home and Settings offline. For Android sharing, [build the QA debug APK](NETWORK.md) with the local single-post module and your isolated QA configuration. Rebuild when the configuration changes. Use its application ID with Maestro. The manual Release package keeps sharing off. iOS can continue using Expo Go.

Sharing is off by default. The session control only appears in a debug session of the QA variant. Copy `.env.example` to `.env.local`, set both `APP_VARIANT=qa` and `EXPO_PUBLIC_ANALYTICS_ENV=qa`, set `EXPO_PUBLIC_POSTHOG_REGION` to `us` or `eu`, and use an isolated QA project's public ingestion token for `EXPO_PUBLIC_POSTHOG_QA_KEY`. Restart Metro. Check the project and region in PostHog first. Public variables are included in the client and the phc_ prefix cannot distinguish projects. Never supply personal credentials.

Run the device command above with `.maestro/qa.yaml` on a fresh Chinese home screen. Only use dedicated simulators. The flow changes language before consent, opts in, triggers a handled error, closes Settings, backgrounds and resumes, changes language and reopens Settings. It then opts out and changes language again. Android opens system settings and immediately goes back to resume the app.

To test Fast Refresh, open Settings on a fresh Chinese home screen, opt in and trigger the sample error. In your test copy of `App.tsx`, prefix the Chinese settings note with `界面刷新后，` and save with Fast Refresh enabled. Leave the dialog open and run the same device command with `.maestro/qa-refresh.yaml`. Sharing should be off and language changes should stay local. Check the receiver for a sample error under a fresh session ID only after the new opt-in. Restore the note.

In PostHog activity, filter by time, `environment=qa` and `platform` (ios or android). Expect one each of `settings_closed`, `language_changed`, `settings_opened` and `$exception` per platform. Check Error Tracking for `Sample error`. The local message confirms only that the app caught the sample error. Production crash reporting and symbolication need separate setup.

In Trends, filter `native_performance` by each `metric_name`, break down by platform and inspect sample counts and p75 of `metric_value` in ms. A typical run includes five samples.

| metric_name | Measurement | Count |
| --- | --- | --- |
| js_to_first_layout_ms | JS telemetry module load to first root layout, sent once after consent | 1 |
| resume_to_frame_ms | Foreground transition to next JS frame callback | 1 |
| action_to_frame_ms | Settings or language change to next JS frame callback after commit | 3 |

These timings cannot measure full process startup, display presentation or dropped frames. Set release thresholds on representative devices. Each opt-in uses a fresh random session ID. Payloads exclude app names, user and device identifiers and raw error stacks. The receiver sees the network address. Revoking aborts pending requests and stops sharing. Previously accepted events remain. Requests are never persisted or retried. Run `node --test src/telemetry.test.ts` to check payloads and failure behavior.
