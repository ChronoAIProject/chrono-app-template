#!/bin/sh
# Run on macOS from the repo root. Exercise the actual workflow and install snippets.
set -eu
tmp=$(mktemp -d "${TMPDIR:-/tmp}/native-qa.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
mkdir "$tmp/bin"
export PATH="$tmp/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export QA_IOS_ID=com.example.chronomobile.qa QA_ANDROID_ID=com.example.chronomobile.qa
export JAVA_HOME_17_X64="$tmp/jdk" NODE_ENV=production
export REPO=example/test RUN_ID=42 ATTEMPT=2 EXPECTED_SHA=abcdef ANDROID_ID=emulator IOS_ID=simulator

# Keep builds, signing, network and device commands offline. Use real plutil, ditto and ZIPs.
cat > "$tmp/mock" <<'MOCK'
#!/bin/sh
set -eu
case ${0##*/} in
    pod) test "$*" = install ;;
    xcodebuild)
        test "$*" = "-workspace QA App.xcworkspace -scheme QA App -configuration Release -sdk iphonesimulator -destination generic/platform=iOS Simulator -derivedDataPath $RUNNER_TEMP/Derived ARCHS=arm64 CODE_SIGN_IDENTITY=- build"
        touch "$RUNNER_TEMP/built" ;;
    vtool)
        test "$*" = "-arch arm64 -show-build $APP/QA App"
        if [ "$fault" = device-binary ]; then echo ' platform IOS'; else echo ' platform IOSSIMULATOR'; fi ;;
    codesign) test "$*" = "--verify --strict $APP" && test "$fault" != bad-signature ;;
    gradlew) test "$*" = '--no-daemon :app:assembleRelease'; touch "$RUNNER_TEMP/built" ;;
    keytool)
        test "$*" = '-exportcert -keystore app/debug.keystore -alias androiddebugkey -storepass android'
        printf test-cert ;;
    apksigner)
        cert=$(printf test-cert | shasum -a 256 | cut -d ' ' -f 1)
        case "$0" in
            */37.0.0/apksigner) echo "V3.0 Signer: certificate SHA-256 digest: $cert"; exit 0 ;;
        esac
        test "$*" = "verify --verbose --print-certs $APK"
        if [ "$fault" = multi-signer ]; then echo 'Number of signers: 2'; else echo 'Number of signers: 1'; fi
        if [ "$fault" = wrong-key ]; then cert=other; fi
        echo "Signer #1 certificate SHA-256 digest: $cert"
        echo "Source Stamp Signer certificate SHA-256 digest: other"
        if [ "$fault" = extra-key ]; then echo 'Signer #2 certificate SHA-256 digest: other'; fi
        if [ "$fault" = mixed ]; then echo "V2 Signer: certificate SHA-256 digest: $cert"; fi
        # Even plausible certificate output cannot override a failed verification.
        test "$fault" != invalid-apk ;;
    aapt)
        test "$0" = "$ANDROID_HOME/build-tools/36.0.0/aapt"
        test "$*" = "dump badging $APK"
        id=$QA_ANDROID_ID
        if [ "$fault" = wrong-id ]; then id=com.example.chronomobile; fi
        echo "package: name='$id' versionCode='1'" ;;
    gh)
        test "$*" = "run download $RUN_ID -R $REPO -n native-qa-$platform-$EXPECTED_SHA-$ATTEMPT"
        cp "$ARTIFACT"/* .
        test "$fault" != download
        if [ "$fault" = corrupt ]; then printf damage >> "$package"; fi
        if [ "$fault" = forged ]; then
            printf damage >> "$package"
            shasum -a 256 "$package" REVISION > SHA256SUMS
        fi
        if [ "$fault" = revision ]; then
            echo other > REVISION
            shasum -a 256 "$package" REVISION > SHA256SUMS
        fi
        if [ "$fault" = manifest ]; then echo bad > SHA256SUMS; fi ;;
    sudo)
        case "$*" in 'chgrp '*'/dev/kvm'|'chmod g+rw /dev/kvm') ;; *) exit 97 ;; esac ;;
    sdkmanager) test "$*" = 'emulator system-images;android-36;default;x86_64' ;;
    avdmanager)
        test "$*" = 'create avd -n starter -k system-images;android-36;default;x86_64 -d pixel_6'
        read -r answer
        test "$answer" = no
        test "$fault" != create-error || exit 14
        # Without an explicit directory, CLI 12 can index under XDG while the emulator looks in HOME.
        avd=${ANDROID_AVD_HOME:-"$XDG_CONFIG_HOME/.android/avd"}
        mkdir -p "$avd/starter.avd"
        [ "$fault" = no-index ] || echo "path=$avd/starter.avd" > "$avd/starter.ini"
        [ "$fault" = no-config ] || echo abi.type=x86_64 > "$avd/starter.avd/config.ini" ;;
    emulator)
        avd=${ANDROID_AVD_HOME:-"$HOME/.android/avd"}
        test "$avd" = "$RUNNER_TEMP/avd"
        if [ "$*" = -list-avds ]; then
            test -s "$avd/starter.ini"
            if [ "$fault" = wrong-name ]; then echo starter-extra; else echo starter; fi
            test "$fault" != list-error
            exit 0
        fi
        test "$*" = '-avd starter -port 5554 -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader'
        echo "$$" > "$RUNNER_TEMP/pid"
        case "$fault" in exited|stale-boot) exit 19 ;; esac
        exec /bin/sleep 30 ;;
    sleep) exit 96 ;;
    adb|xcrun)
        echo "$*" >> "$RUNNER_TEMP/device"
        case "$*" in
            "simctl install $IOS_ID simulator/QA App.app") test -s "$4/main.jsbundle" ;;
            "-s $ANDROID_ID install -r mobile-qa.apk") test -s "$5" ;;
            '-s emulator-5554 shell getprop sys.boot_completed')
                case "$fault" in exited|stale-boot) /bin/sleep 0.1 ;; esac
                if [ "$fault" = exited ]; then echo 0; else printf '1\r\n'; fi ;;
            '-s emulator-5554 emu avd name')
                if [ "$fault" = wrong-device ]; then echo other; else printf 'starter\r\nOK\r\n'; fi ;;
            '-s emulator-5554 shell settings put secure show_ime_with_hard_keyboard 1'|'-s emulator-5554 shell wm dismiss-keyguard') ;;
            "-s emulator-5554 install $RUNNER_TEMP/qa-packages/mobile-qa.apk") test -s "$4" ;;
            "simctl launch $IOS_ID $QA_IOS_ID"|"-s $ANDROID_ID shell am start -n $QA_ANDROID_ID/.MainActivity") ;;
            *) exit 98 ;;
        esac ;;
    *) exit 99 ;;
esac
MOCK
chmod +x "$tmp/mock"
for cmd in pod xcodebuild vtool codesign keytool gh adb xcrun; do ln -s "$tmp/mock" "$tmp/bin/$cmd"; done

workflow=.github/workflows/native-test-builds.yml
export platform fault RUNNER_TEMP ARTIFACT APP APK package
APK=app/build/outputs/apk/release/app-release.apk
for platform in ios android; do
    # Only the platform-specific run block, never the install/prebuild steps.
    sed -n "/^        if: matrix.platform == '$platform'$/,/^      - /p" "$workflow" |
        sed -n '/^        run: |$/,$s/^          //p' > "$tmp/build"
    test -s "$tmp/build"
    if [ "$platform" = ios ]; then
        section='iOS Simulator'
        package=mobile-qa.app.zip
        faults='no-workspace two-workspaces no-scheme two-schemes no-app two-apps
            no-plist no-id wrong-id wrong-type device wrong-platform bad-executable
            device-binary bad-signature no-js empty-js'
    else
        section=Android
        package=mobile-qa.apk
        faults='only-36 only-37 no-apksigner no-aapt non-executable invalid-apk wrong-key multi-signer
            extra-key mixed wrong-id no-js empty-js'
    fi
    for fault in good $faults; do
        RUNNER_TEMP="$tmp/$platform $fault"
        out="$RUNNER_TEMP/qa-packages"
        mkdir -p "$out" "$RUNNER_TEMP/$platform"
        if [ "$platform" = ios ]; then
            ios="$RUNNER_TEMP/ios"
            schemes="$ios/QA App.xcodeproj/xcshareddata/xcschemes"
            APP="$RUNNER_TEMP/Derived/Build/Products/Release-iphonesimulator/QA App.app"
            mkdir -p "$schemes" "$APP"
            [ "$fault" = no-workspace ] || mkdir "$ios/QA App.xcworkspace"
            [ "$fault" = no-scheme ] || touch "$schemes/QA App.xcscheme"
            plist="$APP/Info.plist"
            plutil -create binary1 "$plist"
            plutil -insert CFBundleIdentifier -string "$QA_IOS_ID" "$plist"
            plutil -insert CFBundlePackageType -string APPL "$plist"
            plutil -insert DTPlatformName -string iphonesimulator "$plist"
            plutil -insert CFBundleSupportedPlatforms -json '["iPhoneSimulator"]' "$plist"
            plutil -insert CFBundleExecutable -string 'QA App' "$plist"
            printf binary > "$APP/QA App"
            printf bundle > "$APP/main.jsbundle"
            case $fault in
                two-workspaces) mkdir "$ios/Z.xcworkspace" ;;
                two-schemes) touch "$schemes/Z.xcscheme" ;;
                no-app) mv "$APP" "$ios/unused" ;;
                two-apps) mkdir "${APP%/*}/Z.app" ;;
                no-plist) rm "$plist" ;;
                no-id) plutil -remove CFBundleIdentifier "$plist" ;;
                wrong-id) plutil -replace CFBundleIdentifier -string com.example.chronomobile "$plist" ;;
                wrong-type) plutil -replace CFBundlePackageType -string FMWK "$plist" ;;
                device) plutil -replace DTPlatformName -string iphoneos "$plist" ;;
                wrong-platform) plutil -replace CFBundleSupportedPlatforms -json '["iPhoneOS"]' "$plist" ;;
                bad-executable) plutil -replace CFBundleExecutable -string ../other "$plist" ;;
                no-js) rm "$APP/main.jsbundle" ;;
                empty-js) : > "$APP/main.jsbundle" ;;
            esac
        else
            export ANDROID_HOME="$RUNNER_TEMP/sdk"
            tools="$ANDROID_HOME/build-tools"
            if [ "$fault" != only-36 ]; then
                mkdir -p "$tools/37.0.0"
                for cmd in aapt apksigner; do ln -s "$tmp/mock" "$tools/37.0.0/$cmd"; done
            fi
            if [ "$fault" != only-37 ]; then
                mkdir -p "$tools/36.0.0"
                for cmd in aapt apksigner; do
                    if [ "$fault" = non-executable ]; then
                        touch "$tools/36.0.0/$cmd"
                    elif [ "$fault" != "no-$cmd" ]; then
                        ln -s "$tmp/mock" "$tools/36.0.0/$cmd"
                    fi
                done
            fi
            (
                cd "$RUNNER_TEMP/android"
                ln -s "$tmp/mock" gradlew
                mkdir -p "${APK%/*}" assets
                printf bundle > assets/index.android.bundle
                case $fault in
                    no-js) mv assets/index.android.bundle assets/other ;;
                    empty-js) : > assets/index.android.bundle ;;
                esac
                zip -q "$APK" assets/*
            )
        fi
        rc=0
        (cd "$RUNNER_TEMP" && /bin/bash --noprofile --norc -e -o pipefail "$tmp/build") > "$tmp/log" 2>&1 || rc=$?
        echo "$platform $fault exit=$rc"
        if [ "$fault" = good ] || [ "$fault" = only-36 ]; then
            [ "$rc" = 0 ] && [ -s "$out/$package" ] || { cat "$tmp/log"; exit 1; }
            ARTIFACT=$out
        else
            [ "$rc" != 0 ] && [ ! -e "$out/$package" ] || { cat "$tmp/log"; exit 1; }
            case $fault in *workspace*|*scheme*) test ! -e "$RUNNER_TEMP/built" ;; esac
            case $fault in only-37|no-apksigner|no-aapt|non-executable)
                test ! -e "$RUNNER_TEMP/built"
                grep -q 'build-tools/36.0.0/' "$tmp/log" ;;
            esac
        fi
    done

    sed -n "/^### $section"'$/,/^```$/p' mobile/BUILDS.md | sed '1,/^```sh$/d; /^```$/d' > "$tmp/install"
    test -s "$tmp/install"
    sed -n '/^      - name: Record revision and SHA-256$/,/^      - /p' "$workflow" |
        sed -n '/^        run: |$/,$s/^          //p' > "$tmp/checksums"
    RUNNER_TEMP=${ARTIFACT%/*}
    GITHUB_SHA="$EXPECTED_SHA" GITHUB_STEP_SUMMARY="$tmp/summary-$platform" \
        /bin/bash --noprofile --norc -e -o pipefail "$tmp/checksums"
    cmp "$ARTIFACT/SHA256SUMS" "$tmp/summary-$platform"
    PACKAGE_SHA256=$(head -n 1 "$tmp/summary-$platform" | cut -d ' ' -f 1)
    export PACKAGE_SHA256
    for fault in good download corrupt manifest forged revision; do
        RUNNER_TEMP="$tmp/$platform-install-$fault"
        mkdir "$RUNNER_TEMP"
        rc=0
        (cd "$RUNNER_TEMP" && /bin/bash "$tmp/install") > "$tmp/log" 2>&1 || rc=$?
        echo "$platform install $fault exit=$rc"
        if [ "$fault" = good ]; then
            [ "$rc" = 0 ] || { cat "$tmp/log"; exit 1; }
            grep -q ' install ' "$RUNNER_TEMP/device"
        else
            [ "$rc" != 0 ] && [ ! -e "$RUNNER_TEMP/device" ] || { cat "$tmp/log"; exit 1; }
        fi
    done
done

# Exercise the workflow's device setup through installation. Never invoke a real SDK or device.
for cmd in sudo sdkmanager avdmanager emulator sleep; do ln -s "$tmp/mock" "$tmp/bin/$cmd"; done
sed -n '/^      - name: Install the uploaded package /,/^      - /p' "$workflow" |
    sed -n '/^        run: |$/,/^          failed=0$/s/^          //p' > "$tmp/setup"
test -s "$tmp/setup"
export TARGET=android ANDROID_HOME="$tmp/empty-sdk" HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/home/.config"
unset ANDROID_AVD_HOME
for fault in good create-error no-index no-config wrong-name list-error exited stale-boot wrong-device; do
    RUNNER_TEMP="$tmp/avd $fault"
    mkdir -p "$RUNNER_TEMP/qa-packages"
    printf apk > "$RUNNER_TEMP/qa-packages/mobile-qa.apk"
    rc=0
    /bin/bash --noprofile --norc -e -o pipefail "$tmp/setup" > "$tmp/log" 2>&1 || rc=$?
    echo "android avd $fault exit=$rc"
    if [ "$fault" = good ]; then
        [ "$rc" = 0 ] || { cat "$tmp/log"; exit 1; }
        grep -Fxq -- "-s emulator-5554 install $RUNNER_TEMP/qa-packages/mobile-qa.apk" "$RUNNER_TEMP/device"
    else
        [ "$rc" != 0 ] && ! grep -q ' install ' "$RUNNER_TEMP/device" 2>/dev/null || exit 1
        case "$fault" in
            create-error) test "$rc" = 14 ;;
            no-index|no-config) grep -q 'Missing starter AVD' "$tmp/log" ;;
            wrong-name|list-error) grep -q 'cannot find the starter AVD' "$tmp/log" ;;
            exited|stale-boot) grep -q 'exited before APK installation (status 19)' "$tmp/log" ;;
            wrong-device) grep -q 'Expected starter on emulator-5554' "$tmp/log" ;;
        esac
    fi
    case "$fault" in
        good|exited|stale-boot|wrong-device)
            pid=$(cat "$RUNNER_TEMP/pid")
            ! kill -0 "$pid" 2>/dev/null || exit 1 ;;
        *) test ! -e "$RUNNER_TEMP/pid" ;;
    esac
done
