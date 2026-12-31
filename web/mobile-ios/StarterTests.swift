import XCTest

final class StarterTests: XCTestCase {
    @MainActor func testStarter() {
        continueAfterFailure = false
        let safari = XCUIApplication(bundleIdentifier: "com.apple.mobilesafari")
        safari.activate()
        let web = safari.webViews.firstMatch
        let device = XCUIDevice.shared
        device.orientation = .portrait
        defer { device.orientation = .portrait }

        func snapshot(_ name: String) {
            let attachment = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
            attachment.name = name
            attachment.lifetime = .keepAlways
            add(attachment)
        }
        func inBounds(_ control: XCUIElement) {
            XCTAssertTrue(control.waitForExistence(timeout: 8))
            let rect = control.frame
            XCTAssertGreaterThan(rect.width, 0)
            XCTAssertGreaterThanOrEqual(rect.minX, web.frame.minX - 1)
            XCTAssertLessThanOrEqual(rect.maxX, web.frame.maxX + 1)
        }

        let language = web.descendants(matching: .any)["语言, 简体中文"].firstMatch
        XCTAssertTrue(language.waitForExistence(timeout: 25))
        let hint = safari.buttons["xmark.circle.fill"].firstMatch
        if hint.waitForExistence(timeout: 2) { hint.tap() }
        let heading = web.staticTexts["快速开始"]
        inBounds(heading)
        let originalFrame = heading.frame
        snapshot("01-zh")

        language.tap()
        let english = web.descendants(matching: .any)["English"].firstMatch
        inBounds(english)
        english.tap()
        let languageEN = web.descendants(matching: .any)["Language, English"].firstMatch
        let quickstart = web.staticTexts["Quickstart"]
        inBounds(languageEN)
        inBounds(quickstart)
        snapshot("02-en")
        device.orientation = .landscapeLeft
        inBounds(languageEN)
        inBounds(quickstart)
        XCTAssertGreaterThan(web.frame.width, web.frame.height)
        snapshot("03-landscape")
        device.orientation = .portrait
        inBounds(languageEN)
        XCTAssertLessThan(web.frame.width, web.frame.height)

        let submit = web.buttons["Try submitting"]
        inBounds(submit)
        for _ in 0..<4 {
            if submit.isHittable { break }
            web.swipeUp()
        }
        XCTAssertTrue(submit.isHittable)
        submit.tap()
        let warning = web.staticTexts["The preview needs a name. Try again."]
        inBounds(warning)
        let field = web.textFields.firstMatch
        inBounds(field)
        field.tap()
        let keyboard = safari.keyboards.firstMatch
        XCTAssertTrue(keyboard.waitForExistence(timeout: 5))
        field.typeText("73")
        XCTAssertTrue((field.value as? String)?.contains("73") == true)
        XCTAssertLessThanOrEqual(field.frame.maxY, keyboard.frame.minY)
        snapshot("04-keyboard")
        web.staticTexts["Preview only"].tap()
        XCTAssertTrue(keyboard.waitForNonExistence(timeout: 5))
        submit.tap()
        let reset = web.buttons["Reset"]
        let receipt = web.staticTexts["“73” passed validation. Your app settings are unchanged."]
        inBounds(receipt)
        inBounds(reset)
        XCTAssertFalse(warning.exists)
        snapshot("05-submitted")
        device.orientation = .landscapeLeft
        inBounds(reset)
        inBounds(receipt)
        XCTAssertGreaterThan(web.frame.width, web.frame.height)
        XCTAssertEqual(field.value as? String, "73")
        snapshot("06-submitted-landscape")
        device.orientation = .portrait
        inBounds(reset)
        XCTAssertLessThan(web.frame.width, web.frame.height)
        reset.tap()
        XCTAssertTrue(receipt.waitForNonExistence(timeout: 5))
        XCTAssertFalse(reset.isEnabled)
        XCTAssertFalse((field.value as? String)?.contains("73") == true)
        snapshot("07-reset")

        print("Chinese heading frame", originalFrame)
        // Four CJK characters. Oversized boxes can pass accessibility text checks.
        XCTAssertLessThan(originalFrame.width, originalFrame.height * 6, "Inspect Chinese glyphs in 01-zh")
    }
}
