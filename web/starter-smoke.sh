#!/bin/sh
# Run from the checkout root. The browser receives a loopback port, never GitHub credentials.
set -eu
port=${1:-5194}
case $port in ''|*[!0-9]*) echo 'Expected a loopback port' >&2; exit 2;; esac
[ "$port" -gt 0 ] && [ "$port" -le 65535 ] || exit 2
repo=
if [ "$#" -gt 1 ]; then
  [ "$#" = 3 ] && [ "$2" = --file-issues ] || exit 2
  repo=$3
  case "$(git remote get-url origin)" in
    "https://github.com/$repo.git"|"https://github.com/$repo"|"git@github.com:$repo.git") ;;
    *) echo 'Specify the owner/repository of this checkout’s origin.' >&2; exit 2;;
  esac
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# The CLI executes scripts outside this checkout. Only the numeric port is interpolated.
cat > "$work/run" <<'JS'
const name = '模板组件验收'
const url = 'http://127.0.0.1:PORT/zh/developers'
const existing = (await listTaskSpaces()).find(space => space.name === name)
if (existing && !REUSE) throw new Error("A starter check is already running")
if (!existing && REUSE) throw new Error("Missing starter space")
if (existing && existing.ownership !== 'agent') throw new Error('Starter space is in use')
const task = existing ? await useTaskSpace(name) : await createTaskSpace(name)
const page = task.page('p1')
if (existing && ![url, url.replace('/zh/', '/en/')].includes(await page.url())) throw new Error('Starter tab is busy')
const inspect = () => page.snapshot({ scope: 'full_page' })
const failures = new Set()
const check = (ok, reason) => { if (!ok) failures.add(reason) }
async function rotate(landscape) {
  const [width, height] = landscape ? [812, 375] : [375, 812]
  const type = landscape ? 'landscapePrimary' : 'portraitPrimary'
  await page.cdp('Emulation.setDeviceMetricsOverride', {
    width, height, mobile: true, deviceScaleFactor: 3, screenWidth: width, screenHeight: height,
    screenOrientation: { type, angle: landscape ? 90 : 0 },
  })
}
async function checkPhone(landscape) {
  const state = await page.evaluate(() => ({
    width: document.documentElement.clientWidth, height: innerHeight,
    landscape: matchMedia('(orientation: landscape)').matches, dpr: devicePixelRatio,
    touch: navigator.maxTouchPoints, coarse: matchMedia('(pointer: coarse)').matches,
    overflow: document.documentElement.scrollWidth > document.documentElement.clientWidth,
  }))
  console.log('Chromium mobile emulation', state)
  if (state.width !== (landscape ? 812 : 375) || state.height !== (landscape ? 375 : 812)
    || state.landscape !== landscape || state.dpr !== 3 || state.touch !== 5 || !state.coarse) {
    throw new Error('Mobile emulation unavailable')
  }
  check(!state.overflow, 'overflow')
}
async function activate(selector, label, mobile) {
  const snapshot = await inspect()
  const found = await page.evaluate(({ selector, label }) => {
    const controls = document.querySelectorAll(selector)
    if (controls.length !== 1) return false
    const control = controls[0]
    return (control.getAttribute('aria-label') || control.innerText.trim()) === label
  }, { selector, label })
  if (!found || !snapshot.includes(label)) throw new Error('Cannot locate action ' + label)
  if (!mobile) return page.click(selector)
  // CDP uses viewport CSS pixels. Verify the intended control received a touch, even if it unmounts.
  const point = await page.evaluate(async selector => {
    await document.fonts.ready
    const button = document.querySelector(selector)
    if (!button) return null
    button.scrollIntoView({ block: 'center', behavior: 'instant' })
    const rect = button.getBoundingClientRect()
    const x = rect.left + rect.width / 2, y = rect.top + rect.height / 2
    if (!button.contains(document.elementFromPoint(x, y))) return null
    window.starterTouch = false
    button.addEventListener('pointerdown', event => {
      window.starterTouch = event.isTrusted && event.pointerType === 'touch'
    }, { once: true, capture: true })
    return { x, y }
  }, selector)
  if (!point) throw new Error('Cannot target touch for ' + label)
  await page.cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point] })
  await page.cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
  if (!await page.evaluate(() => window.starterTouch)) throw new Error('No touch received by ' + label)
  console.log('Touch received', label)
}
async function run(mobile) {
  const click = (selector, label) => activate(selector, label, mobile)
  const submit = '.ui-sample button[type=submit]'
  const input = '.ui-sample form input'
  const language = '.language-selector button'
  const width = mobile ? 375 : 1360
  if (mobile) {
    await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 })
    await rotate(false)
  } else {
    await page.cdp('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: 1, mobile: false })
  }
  await page.goto(url)
  await page.waitForFunction(() => document.querySelector('.ui-sample form input') !== null, undefined, { timeout: 10000 })
  if (mobile) await checkPhone(false)
  await inspect()
  const metrics = await page.evaluate(() => {
    const button = getComputedStyle(document.querySelector('.ui-sample form button[type=submit]'))
    if (![button.color, button.backgroundColor].every(c => /^rgb\(\d+, \d+, \d+\)$/.test(c))) throw new Error("Unsupported button color")
    const luminance = rgb => rgb.match(/[\d.]+/g).slice(0,3).reduce((sum, v, i) => {
      const c = Number(v) / 255
      return sum + [.2126, .7152, .0722][i] * (c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4)
    }, 0)
    const a = luminance(button.color), b = luminance(button.backgroundColor)
    return { width: innerWidth, overflow: document.documentElement.scrollWidth > innerWidth,
      contrast: (Math.max(a, b) + .05) / (Math.min(a, b) + .05) }
  })
  if (width !== metrics.width || !Number.isFinite(metrics.contrast)) throw new Error('Invalid viewport or color measurement')
  console.log(metrics)
  check(!metrics.overflow, 'overflow')
  check(metrics.contrast >= 4.5, 'contrast')
  await page.fill(input, '   ')
  await click(submit, '试用提交')
  check(await page.evaluate(() => document.querySelector('.ui-sample [role=alert]')?.textContent === '请补全名称后重试。'
    && document.querySelector('.ui-sample input')?.getAttribute('aria-invalid') === 'true'), 'validation')
  await page.fill(input, 'Studio 73')
  if (mobile) {
    await rotate(true)
    await checkPhone(true)
    check(await page.evaluate(() => document.querySelector('.ui-sample input')?.value === 'Studio 73'), 'rotation')
  }
  await click(language, '语言, 简体中文')
  await click('.language-selector a[hreflang=en]', 'English')
  check(await page.evaluate(() => document.documentElement.lang === 'en' && location.pathname === '/en/developers'
    && document.querySelector('.ui-sample input')?.value === 'Studio 73'), 'language')
  await click(submit, 'Try submitting')
  await page.waitForFunction(() => document.querySelector('.ui-sample input:enabled') !== null, undefined, { timeout: 5000 })
  const passed = () => page.evaluate(() => document.querySelector('.ui-sample [role=status]')?.textContent
    === '“Studio 73” passed validation. Your app settings are unchanged.')
  check(await passed(), 'submit')
  check(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'overflow')
  if (mobile) {
    await rotate(false)
    await checkPhone(false)
    check(await passed(), 'rotation')
  }
  await click('.ui-sample button[type=button]', 'Reset')
  check(await page.evaluate(() => document.querySelector('.ui-sample input')?.value === ''
    && !document.querySelector('.ui-sample .ui-feedback')), 'reset')
  await click(language, 'Language, English')
  await click('.language-selector a[hreflang=zh]', '简体中文')
  check(await page.evaluate(() => document.documentElement.lang === 'zh' && location.pathname === '/zh/developers'
    && document.querySelector('.developer-intro h1')?.textContent === '开发者中心'), 'language')
  // The portal always loads config and the browser session. The preview needs neither a write nor another endpoint.
  check(await page.evaluate(() => !performance.getEntriesByType('resource').some(resource => {
    const path = new URL(resource.name).pathname
    return path.startsWith('/api/') && !['/api/app', '/api/auth/nyxid/session'].includes(path)
  })), 'api')
  await click('.developer-feature .primary-button', '从模板开始')
  check(await page.evaluate(() => location.pathname === '/zh/developers/quickstart'
    && document.querySelector('.developer-article article[lang=zh] h1') !== null), 'guide')
  await click('.developer-back', '开发者中心')
  check(await page.evaluate(() => location.pathname === '/zh/developers' && Boolean(document.querySelector('.ui-sample'))), 'guide')
}
try {
  await run(false)
  await run(true)
} finally {
  await page.cdp('Emulation.setTouchEmulationEnabled', { enabled: false })
  await page.cdp('Emulation.clearDeviceMetricsOverride')
}
console.log('STARTER_RESULT ' + ([...failures].sort().join(',') || 'pass'))
JS
run_starter() {
  sed "s/:PORT\//:$port\//;s/REUSE/$reuse/g" "$work/run" > "$work/browser"
  if ! ego-browser nodejs < "$work/browser" > "$work/log"; then cat "$work/log"; return 2; fi
  cat "$work/log"
  result=$(sed -n 's/^STARTER_RESULT //p' "$work/log")
  [ -n "$result" ] || return 2
}
reuse=false
[ "${STARTER_REUSE:-0}" != 1 ] || reuse=true
run_starter
first=$result
if [ "$first" != pass ]; then
  reuse=true
  run_starter
fi
if [ "${STARTER_REUSE:-0}" != 1 ]; then
  ego-browser nodejs <<'JS'
const task = await useTaskSpace('模板组件验收')
await task.finish({ keep: [] })
JS
fi
[ "$result" = "$first" ] || { echo 'Inconsistent results, investigate locally.' >&2; exit 2; }
[ "$result" != pass ] || exit 0
if [ -n "$repo" ] && [ -n "${CODEX_THREAD_ID:-}" ]; then task=${STARTER_TASK:-$(uuidgen | tr A-Z a-z)}; fi
for key in $(echo "$result" | tr ',' ' '); do
  case $key in
    rotation) defect='转屏后预览内容改变'; expected='转屏后保留应用名称与校验结果' ;;
    contrast) defect='试用提交按钮的文字对比度低于 4.5 比 1'; expected='试用提交按钮的普通文本对比度至少为 4.5 比 1' ;;
    api) defect='组件预览期间出现额外接口请求'; expected='默认未登录门户只请求应用配置和会话接口' ;;
    overflow) defect='开发者中心超出视口'; expected='页面宽度不超过视口' ;;
    validation) defect='空白名称未显示校验提示'; expected='空白名称无法通过并显示提示' ;;
    language) defect='切换语言后页面或名称不符'; expected='切换语言后保留预览中的名称并更新页面语言' ;;
    submit) defect='组件预览未显示成功提示'; expected='提交后显示带应用名称的校验结果' ;;
    reset) defect='重置预览后名称或提示仍在'; expected='重置后清空名称和提示' ;;
    guide) defect='快速开始指南跳转异常'; expected='打开中文快速开始指南后可以返回开发者中心' ;;
    *) exit 2 ;;
  esac
  title="[EgoLite] $defect"
  {
    echo "在本地开发者中心连续两次观察到同一问题。${defect}。"
    echo
    echo '用默认未登录门户打开 /zh/developers，在组件预览提交空白名称，再填入 Studio 73。移动端从 375×812 转为 812×375。切到英文，试用提交，再转回竖屏。重置并切回中文，打开快速开始指南后返回。'
    echo
    if [ "$key" = contrast ]; then
      echo '在输入前读取提交按钮的文字和背景计算样式，按相对亮度计算。'
      sed -n 's/.*contrast: \([0-9.]*\).*/实测对比度为 \1 比 1。/p' "$work/log" | sort -u
    fi
    echo
    echo "- [ ] ${expected}。"
    echo '- [ ] 桌面和移动网页横竖屏回归通过。'
    echo
    echo "<!-- starter-smoke-$key -->"
    if [ -n "$repo" ] && [ -n "${CODEX_THREAD_ID:-}" ]; then
      echo
      jq -n --arg task "$task" --arg session "$CODEX_THREAD_ID" --arg event "$(uuidgen | tr A-Z a-z)" \
        --arg model "${STARTER_MODEL:-unknown}" \
        '{agent:"codex/starter",parent:"-",task:$task,session:$session,event:$event,model:$model,action:"issue",state:"started",target:"self"}' > "$work/event"
      chrono-instructions event-format < "$work/event"
    fi
  } > "$work/body"
  cat "$work/body"
  [ -n "$repo" ] || continue
  gh api --paginate "repos/$repo/issues?state=open&per_page=100" \
    --jq ".[] | select(.pull_request == null and ((.body // \"\") | contains(\"<!-- starter-smoke-$key -->\"))) | .html_url" > "$work/matches"
  if [ -s "$work/matches" ]; then
    cat "$work/matches"
  else
    gh issue create --repo "$repo" --label bug --title "$title" --body-file "$work/body"
  fi
done
exit 1
