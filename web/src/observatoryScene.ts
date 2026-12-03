// The three visual treatments follow trureturing-live's observatory at d907967.
// Coordinates are local to the illustration. There is no research or telemetry feed.
type Look = 'holo' | 'matrix' | 'light'
type Context = CanvasRenderingContext2D
type Point = [number, number]
const turn = Math.PI * 2

const metal = {
  holo: { edge: '#6cc8d2', rim: '#b4b1fa', dark: '#142134', side: '#314a5e', face: '#446d80', shine: '#a9eded', gold: '#eabb7a' },
  matrix: { edge: '#28b857', rim: '#58d77e', dark: '#031609', side: '#084121', face: '#146638', shine: '#b3ffd2', gold: '#85ff97' },
  light: { edge: '#59818a', rim: '#757d9e', dark: '#c1cacf', side: '#bac7ca', face: '#e7efec', shine: '#fffef7', gold: '#a18252' },
}

function ring(ctx: Context, x: number, y: number, rx: number, ry: number, tilt: number, color: string, width = 1) {
  ctx.beginPath()
  ctx.ellipse(x, y, rx, ry, tilt, 0, turn)
  ctx.strokeStyle = color
  ctx.lineWidth = width
  ctx.stroke()
}

function face(ctx: Context, vertices: Point[], fill: string | CanvasGradient, edge: string) {
  ctx.beginPath()
  ctx.moveTo(...vertices[0])
  for (const point of vertices.slice(1)) ctx.lineTo(...point)
  ctx.closePath()
  ctx.fillStyle = fill
  ctx.fill()
  ctx.strokeStyle = edge
  ctx.lineWidth = 0.8
  ctx.stroke()
}

// A spiral disc seen obliquely, with a compact bright nucleus and two winding arms.
function galaxy(ctx: Context, x: number, y: number, radius: number, tilt: number, color: string, phase: number) {
  ctx.save()
  ctx.translate(x, y)
  ctx.rotate(tilt)
  ctx.scale(1, 0.40)
  const halo = ctx.createRadialGradient(0, 0, 0, 0, 0, radius)
  halo.addColorStop(0, '#fff3da')
  halo.addColorStop(0.05, color + 'cc')
  halo.addColorStop(0.26, color + '38')
  halo.addColorStop(1, color + '00')
  ctx.fillStyle = halo
  ctx.fillRect(-radius, -radius, 2 * radius, 2 * radius)
  for (let i = 0; i < 380; i++) {
    const distance = radius * Math.sqrt((i + 1) / 380)
    const angle = (i % 2) * Math.PI + distance / radius * 3.8 + 0.44 * Math.sin(i * 19.2) + phase
    const dotX = Math.cos(angle) * distance + 3 * Math.cos(i * 2.7)
    const dotY = Math.sin(angle) * distance + 6 * Math.sin(i * 5.2)
    ctx.fillStyle = i % 5 ? color + 'aa' : '#e6efff'
    const size = 0.55 + (i % 4) * 0.26
    ctx.fillRect(dotX, dotY, size, size * 2)
  }
  ctx.restore()
}

function sky(ctx: Context, width: number, height: number, time: number) {
  for (let i = 1; i <= 220; i++) {
    const x = ((i * 0.61803398875) % 1 - 0.5) * width
    const y = ((i * 0.7548776662) % 1 - 0.5) * height
    const size = i % 11 ? 0.8 : 1.6
    ctx.fillStyle = i % 7 ? '#a5c7ea7d' : '#e5ddcc'
    ctx.fillRect(x, y, size, size)
  }
  galaxy(ctx, -96, -62, 87, -0.27, '#abbaf2', time * 0.028)
  galaxy(ctx, 113, -88, 62, 0.31, '#9ed4d7', -time * 0.025)
}

function binaryRain(ctx: Context, width: number, height: number, time: number) {
  ctx.font = '10px monospace'
  for (let column = -Math.ceil(width / 28); column <= Math.ceil(width / 28); column++) {
    const seed = Math.abs(column * 73 + 37)
    const period = height + 150
    const head = ((seed * 13 + time * (13 + seed % 17)) % period) - height / 2
    for (let tail = 0; tail < 10; tail++) {
      const y = head - tail * 12
      if (y > 55 || y < -height / 2 - 12) continue
      ctx.fillStyle = tail === 0 ? '#8dfbb2' : 'rgba(55, 208, 105, ' + (0.5 - tail * 0.047) + ')'
      ctx.fillText((seed >> (tail % 7)) & 1 ? '1' : '0', column * 14, y)
    }
  }
}

function draftingPlate(ctx: Context, time: number) {
  const skylight = ctx.createLinearGradient(-170, -140, 120, 20)
  skylight.addColorStop(0, '#ffffff00')
  skylight.addColorStop(0.35, '#ffffff7d')
  skylight.addColorStop(0.55, '#ffffff00')
  skylight.addColorStop(0.7, '#ffffff66')
  skylight.addColorStop(1, '#ffffff00')
  ctx.fillStyle = skylight
  ctx.fillRect(-300, -180, 600, 350)
  ctx.save()
  ctx.translate(0, -23)
  for (const radius of [66, 96, 126]) ring(ctx, 0, 0, radius, radius, 0, '#66838b55', 0.8)
  ctx.setLineDash([14, 9])
  ring(ctx, 0, 0, 110, 110, time * 0.012, '#a8885578')
  ctx.setLineDash([])
  ctx.strokeStyle = '#8a785a88'
  ctx.beginPath()
  for (let i = 0; i < 72; i++) {
    const angle = turn * i / 72
    const outer = i % 6 ? 103 : 108
    ctx.moveTo(Math.cos(angle) * 98, Math.sin(angle) * 98)
    ctx.lineTo(Math.cos(angle) * outer, Math.sin(angle) * outer)
  }
  ctx.moveTo(-150, 0)
  ctx.lineTo(150, 0)
  ctx.moveTo(0, -136)
  ctx.lineTo(0, 136)
  ctx.stroke()
  ctx.restore()
}

function floor(ctx: Context, look: Look, time: number, width: number, height: number) {
  const edge = metal[look].edge
  const bottom = height / 2
  ctx.beginPath()
  for (let i = -12; i <= 12; i++) {
    ctx.moveTo(i * 7, 38)
    ctx.lineTo(i * width / 7, bottom)
  }
  for (let row = 0; row < 14; row++) {
    const y = 38 + row * row * 1.9
    ctx.moveTo(-width / 2, y)
    ctx.lineTo(width / 2, y)
  }
  ctx.strokeStyle = edge + '38'
  ctx.lineWidth = 0.7
  ctx.stroke()
  for (const radius of [126, 160, 194]) ring(ctx, 0, 74, radius, radius * 0.23, 0, edge + '5c', 0.7)
  if (look === 'matrix') {
    const radius = 34 + (time * 29) % 165
    ring(ctx, 0, 74, radius, radius * 0.23, 0, '#58ff99', 1.7)
    ring(ctx, 0, 74, radius + 3, radius * 0.23 + 0.6, 0, '#42ed784d', 3)
  }
}

function crystal(ctx: Context, x: number, y: number, size: number, look: Look, phase: number) {
  const paint = metal[look]
  const equator: Point[] = Array.from({ length: 6 }, (_, i) => {
    const angle = phase + turn * i / 6
    return [x + size * 0.6 * Math.cos(angle), y + size * 0.21 * Math.sin(angle)]
  })
  const peak: Point = [x, y - size]
  const keel: Point = [x, y + size * 0.54]
  // Draw back facets first so the nearer triangular planes occlude them.
  const panels = equator.map((a, i) => ({ a, b: equator[(i + 1) % 6] }))
  panels.sort((p, q) => (p.a[1] + p.b[1]) - (q.a[1] + q.b[1]))
  for (const { a, b } of panels) {
    const left = (a[0] + b[0]) / 2 < x
    face(ctx, [a, b, keel], left ? paint.side : paint.dark, paint.edge)
    const glass = ctx.createLinearGradient(0, peak[1], 0, y + size * 0.2)
    glass.addColorStop(0, left ? paint.shine : paint.face)
    glass.addColorStop(0.4, left ? paint.face : paint.side)
    glass.addColorStop(1, left ? paint.side : paint.dark)
    face(ctx, [a, b, peak], glass, paint.edge)
  }
}

// Three stereographically projected Hopf fibres form the central verification sculpture.
// Walk both sides of each ribbon, then paint its panels from farthest to nearest.
function hopfHub(ctx: Context, look: Look, time: number) {
  const paint = metal[look]
  const panels: { vertices: Point[]; depth: number; color: string }[] = []
  for (let fibre = 0; fibre < 3; fibre++) {
    const longitude = 0.28 + turn * fibre / 3 + time * 0.09
    const vertices = Array.from({ length: 48 }, (_, i) => {
      const phase = turn * i / 48
      const radius = 15.8 / (1 - Math.cos(0.96) * Math.sin(phase))
      return [-0.13, 0.13].map(offset => {
        const azimuth = phase + longitude + offset
        const x = radius * Math.sin(0.96) * Math.cos(azimuth)
        const y = radius * Math.cos(0.96) * Math.cos(phase)
        const z = radius * Math.sin(0.96) * Math.sin(azimuth)
        return { point: [x, -22 - y + z * 0.37] as Point, depth: z }
      })
    })
    for (let i = 0; i < vertices.length; i++) {
      const [a, b] = vertices[i]
      const [c, d] = vertices[(i + 1) % vertices.length]
      const facing = (c.point[0] - a.point[0]) * (b.point[1] - a.point[1])
        - (c.point[1] - a.point[1]) * (b.point[0] - a.point[0])
      const color = facing > 0 ? (fibre === 1 ? paint.rim : paint.shine) : paint.side
      panels.push({ vertices: [a.point, c.point, d.point, b.point], depth: (a.depth + c.depth) / 2, color })
    }
  }
  panels.sort((a, b) => a.depth - b.depth)
  for (const panel of panels) face(ctx, panel.vertices, panel.color, panel.color)
}

function station(ctx: Context, look: Look, time: number) {
  const paint = metal[look]
  // Outer hull, paired bridges and suspended octagonal hub.
  ring(ctx, 0, 50, 148, 35, 0, paint.dark, 5)
  ring(ctx, 0, 48, 148, 35, 0, paint.edge, 1.4)
  ring(ctx, 0, 48, 139, 32, 0, paint.rim + '86', 0.8)
  face(ctx, [[-136, 41], [-106, 34], [136, 42], [105, 53]], paint.side, paint.edge)
  for (const [x, scale] of [[-97, 0.76], [98, 0.8], [0, 1.5]]) {
    ctx.save()
    ctx.translate(x, x === 0 ? 48 : 43)
    ctx.scale(scale, scale)
    const deck: Point[] = [[-27, -6], [-13, -12], [15, -12], [29, -5], [29, 4], [14, 11], [-15, 11], [-27, 4]]
    face(ctx, [[-27, 4], [29, 4], [14, 17], [-15, 17]], paint.dark, paint.edge)
    face(ctx, deck, paint.side, paint.edge)
    ring(ctx, 0, 0, 17, 6, 0, paint.shine)
    if (x === 0) {
      hopfHub(ctx, look, time)
    } else if (x < 0) {
      crystal(ctx, 0, -20, 25, look, x + time * 0.18)
    } else {
      // The suspended archive on the other wing is a stack of glass sheets.
      for (let page = 0; page < 8; page++) {
        const y = -8 - page * 3.5
        const shift = Math.sin(page * 0.5 + time * 0.12) * 2
        face(ctx, [[shift - 18, y], [shift - 5, y - 5], [shift + 18, y - 2], [shift + 5, y + 4]],
          page % 2 ? paint.face : paint.side, paint.edge)
      }
    }
    ctx.restore()
  }
  // The live observatory's crown is an aperture suspended above the station.
  ring(ctx, 0, -69, 33, 8, -0.13, paint.gold, 2.3)
  ring(ctx, 0, -70, 25, 13, 0.27 + time * 0.028, paint.gold, 1)
  ring(ctx, 0, -70, 7, 9, 0, paint.shine, 1.5)
}

// Fit the station into the current canvas and extend the sky and floor to its edges.
export function mountObservatoryScene(canvas: HTMLCanvasElement, ctx: Context, look: Look) {
  const motion = matchMedia('(prefers-reduced-motion: reduce)')
  const start = performance.now()
  let frame = 0
  let last = -Infinity
  let width = 0
  let height = 0
  function draw(time: number) {
    if (!width || !height) return
    const scale = Math.min(width / 365, height / 227)
    const w = width / scale
    const h = height / scale
    const pixelScale = canvas.width / width * scale
    ctx.setTransform(pixelScale, 0, 0, pixelScale, canvas.width / 2, canvas.height / 2)
    ctx.fillStyle = { holo: '#050911', matrix: '#000603', light: '#e1e2df' }[look]
    ctx.fillRect(-w / 2 - 1, -h / 2 - 1, w + 2, h + 2)
    if (look === 'holo') sky(ctx, w, h, time)
    if (look === 'matrix') binaryRain(ctx, w, h, time)
    if (look === 'light') draftingPlate(ctx, time)
    floor(ctx, look, time, w, h)
    station(ctx, look, time)
  }
  // A short entrance gives the live looks their motion, then leaves a still preview.
  function animate(now: number) {
    const elapsed = Math.min(4.5, (now - start) / 1000)
    if (now - last >= 1000 / 24 || elapsed === 4.5) {
      draw(elapsed)
      last = now
    }
    if (elapsed < 4.5 && !motion.matches) frame = requestAnimationFrame(animate)
  }
  function resize() {
    const rect = canvas.getBoundingClientRect()
    width = rect.width
    height = rect.height
    const dpr = Math.min(devicePixelRatio || 1, 2)
    canvas.width = Math.ceil(width * dpr)
    canvas.height = Math.ceil(height * dpr)
    cancelAnimationFrame(frame)
    if (motion.matches) draw(0)
    else {
      last = -Infinity
      animate(performance.now())
    }
  }
  const observer = new ResizeObserver(resize)
  observer.observe(canvas)
  motion.addEventListener('change', resize)
  resize()
  return () => {
    observer.disconnect()
    motion.removeEventListener('change', resize)
    cancelAnimationFrame(frame)
  }
}
