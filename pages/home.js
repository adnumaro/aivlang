'use strict'

// A recorded repair, animated locally. Seeking and playback use the same clock in milliseconds.
{
  const duration = 16500
  const byId = id => document.getElementById(id)
  const attr = (id, name, value) => byId(id).setAttribute(name, value)
  const transform = (id, value) => attr(id, 'transform', value)
  const clamp = n => Math.min(1, Math.max(0, n))
  const ease = n => n * n * (3 - 2 * n)
  const fade = (t, start, length) => ease(clamp((t - start) / length))
  const pulse = (t, center, half) => 1 - ease(clamp(Math.abs(t - center) / half))

  // Each key gives the time and one or more positions, with a soft stop at each end.
  function curve(t, keys, axis = 1) {
    for (let i = 1; i < keys.length; i++) {
      const a = keys[i - 1], b = keys[i]
      if (t < b[0]) return a[axis] + fade(t, a[0], b[0] - a[0]) * (b[axis] - a[axis])
    }
    return keys.at(-1)[axis]
  }

  // The lids move independently from the head. Each blink closes, holds, then opens.
  const blinks = [
    [2170, 110, 75, 164],
    [6740, 95, 74, 154],
    [9910, 86, 68, 153],
    [14430, 122, 94, 200]
  ]
  function lids(t) {
    let blink = 0
    for (const [ms, down, hold, up] of blinks) {
      if (t < ms - down || t > ms + hold + up) continue
      blink = fade(t, ms - down, down) * (1 - fade(t, ms + hold, up))
      break
    }
    const edge = -4 + 8 * blink, center = -4 + 22 * blink
    const lid = x => 'M' + (x - 13) + ' 15 V' + edge + ' Q' + x + ' ' + center + ' ' + (x + 13) + ' ' + edge + ' V15 Z'
    attr('sloth-aperture', 'd', lid(0) + ' ' + lid(106.6))
    attr('sloth-closed', 'opacity', fade(blink, .61, .35))
  }

  const lift = [
    [0, 0], [2030, .12], [3990, .045], [4910, .05], [5810, .93], [6410, .74],
    [7080, .74], [7830, .87], [8870, .8], [10030, .89], [11080, .79],
    [11870, .79], [12780, .97], [14120, .94], [14770, .94], [16060, 0], [duration, 0]
  ]
  const lean = [[0, 0], [980, 0], [2460, -4], [3250, -4], [4260, 0], [13580, 0], [14950, 4.2], [16060, 0], [duration, 0]]
  const gaze = [
    [0, 0, 0], [340, 0, 0], [610, -3.3, .65], [1200, -3.3, .65], [1550, -5.7, -.6],
    [2480, -5.7, -.6], [2720, -2.4, 1.3], [3430, -2.4, 1.3], [3620, -4.7, .8],
    [4620, -4.7, .8], [5050, -6.1, -.9], [5750, -6.1, -.9], [5970, -4.2, .1],
    [6320, -1.7, 1.65], [7010, -1.7, 1.65], [7300, -3.8, 1.35], [8160, -3.8, 1.35],
    [8410, -1.4, 1.45], [9010, -1.4, 1.45], [9290, -5.8, -.4], [10060, -5.8, -.4],
    [10320, -2.7, 1.45], [11150, -2.7, 1.45], [11640, -4.5, .75], [12390, -4.5, .75],
    [12700, -6.1, -.8], [14080, -6.1, -.8], [14440, -3.1, .9], [15230, -3.1, .9], [15790, 0, 0], [duration, 0, 0]
  ]
  const coat = byId('aiv-sloth-coat').getAttribute('d')
  function sloth(t) {
    const up = curve(t, lift)
    // The single nod follows the successful run. Four breaths keep the loop continuous.
    const nod = fade(t, 13030, 288) * (1 - fade(t, 13350, 424))
    const cycle = 2 * Math.PI * (t % duration) / duration
    const breath = .5 - .5 * Math.cos(4 * cycle + .25 * Math.sin(cycle))
    const shoulder = 7.6 * breath
    attr('aiv-sloth-coat', 'd', coat
      .replace('251 275 401 294.9', '251 ' + (275 - shoulder * .7) + ' 401 ' + (294.9 - shoulder))
      .replace('501 310 563 395', '501 ' + (310 - shoulder * .96) + ' 563 ' + (395 - shoulder * .35)))
    const x = -22 * up - 1.6 * breath + curve(t, lean), y = -34 * up + 15 * nod - 4.1 * breath
    transform('head', 'translate(' + x + ' ' + y + ') rotate(' + (15 * up - 5.3 * nod) + ' 298 381)')
    transform('aiv-sloth-face', 'translate(' + (-8 * up) + ' ' + (1.6 * nod) + ')')
    transform('pupils', 'translate(' + curve(t, gaze) + ' ' + curve(t, gaze, 2) + ')')
    transform('sloth-gaze', 'scale(1 ' + (1 + .15 * up) + ')')
    lids(t)
  }

  const tilt = [
    [0, 0], [720, -5], [1300, 1], [4400, 2], [4780, 1], [5110, -16], [5550, -10],
    [6240, -9], [7200, 1], [8800, 4], [9360, -6], [10120, -3], [10980, 4], [11720, -2],
    [12400, 4], [12800, -11], [13560, -7], [14780, 1], [duration, 0]
  ]
  const drift = [
    [0, 3], [4750, 3], [5080, -.8], [6080, 5], [7170, -1], [8450, 6], [9610, 4],
    [10800, -1], [11750, 5], [12600, 5], [13300, 7], [14700, 3]
  ]
  const dip = [[0, 3], [4600, 6], [5200, -2], [5840, 4], [7090, 7], [9700, 4], [11300, 5], [12700, 0], [14900, 3]]
  const sensorBlinks = [1040, 3600, 5150, 8410, 9600, 12140, 14440]
  const outputAt = 12650
  function agent(t) {
    const tick = 2 * Math.PI * t / 322
    const typing = fade(t, 1360, 135) * (1 - fade(t, 4310, 190)) + fade(t, 9420, 95) * (1 - fade(t, 10050, 140))
    const read = fade(t, 4760, 410) * (1 - fade(t, 9320, 530))
    const enter = pulse(t, 10120, 150) + pulse(t, 11850, 190)
    const nod = pulse(t, 9480, 290) + pulse(t, 13240, 385) * .72
    const angle = curve(t, tilt) + nod * 8 + typing * (1.35 * Math.sin(tick / 2))
    // Pivot at the cable socket so the plug stays attached.
    transform('agent', 'rotate(' + angle + ' -117 337)')
    transform('left-key', 'translate(0 ' + (-9 - 5 * typing * Math.sin(tick) - read * 7 + enter * 8) + ')')
    transform('right-key', 'translate(0 ' + (-9 + 6 * typing * Math.sin(tick) - read * 7) + ')')
    let blink = 1
    for (const ms of sensorBlinks) blink -= .9 * pulse(t, ms, 94)
    transform('sensors', 'translate(' + curve(t, drift) + ' ' + curve(t, dip) + ') scale(1 ' + blink + ')')
    const flash = pulse(t, 5080, 420) + pulse(t, 7210, 360) + pulse(t, 9750, 300) + pulse(t, 12900, 420)
    const color = t >= outputAt && t < 14500 ? '#368960' : '#c55252'
    transform('lamp', 'translate(-12 -79) scale(' + (1 + .38 * flash) + ') translate(12 79)')
    attr('lamp', 'fill', color)
    for (const [id, delay] of [['call', 0], ['echo', 130]]) {
      attr(id, 'opacity', pulse(t, 5160 + delay, 310) + pulse(t, 12990 + delay, 310))
      attr(id, 'stroke', color)
    }
    const flight = clamp((t - 12850) / 1110)
    const position = flight - .073 * Math.sin(2 * Math.PI * flight)
    attr('signal', 'stroke-dashoffset', -position * 1000)
    attr('signal', 'opacity', fade(t, 12850, 150) * (1 - fade(t, 13810, 150)))
  }

  const prompt = byId('prompt')
  const command = 'Greet Ada by name.'
  const lineA = byId('lineA'), lineB = byId('lineB')
  const first = [['main', 'fn'], ['!Print', 'effect'], [' = '], ['greting', 'typo'], ['('], ['"Ada"', 'lit'], [')']]
  const second = [['greeting', 'fn'], ['!Print', 'effect'], [' name'], [' = '], ['print', 'fn'], ['('], ['f"Hello, $name!"', 'lit'], [')']]
  const typeA = [[0, 0], [1300, 0], [1650, .36], [1850, .48], [2150, .74], [2440, 1]]
  const typeB = [[0, 0], [2530, 0], [2920, .24], [3410, .52], [3750, .68], [4280, 1]]
  const errorAt = 4940, suggestionAt = 6880, insertAt = 10350, fixedAt = 10670

  function span(text, style = '') {
    const node = document.createElement('span')
    node.className = style
    node.textContent = text
    return node
  }

  // Keep the text nodes between keystrokes, including when seeking backwards.
  function typeLine(line, tokens, keys) {
    const length = tokens.reduce((sum, [text]) => sum + text.length, 0)
    const parts = tokens.map(([text, style]) => span(text, style))
    const typo = parts.find(part => part.className === 'typo')
    const letter = span('e')
    letter.id = 'resize-e'
    line.replaceChildren(...parts)
    let visible = -1
    return t => {
      const count = Math.round(length * curve(t, keys))
      if (count !== visible) {
        let left = count
        tokens.forEach(([text], i) => {
          parts[i].textContent = text.slice(0, Math.max(0, left))
          left -= text.length
        })
        visible = count
      }
      if (!typo) return
      if (t >= insertAt) {
        if (!letter.parentNode) typo.replaceChildren('gre', letter, 'ting')
        letter.style.width = fade(t, insertAt, fixedAt - insertAt) + 'ch'
        typo.className = t < 12420 ? 'fixedName' : 'fn'
      } else {
        if (letter.parentNode) typo.textContent = 'greting'
        typo.className = t >= errorAt ? 'errorName' : 'typo'
      }
    }
  }
  const writeA = typeLine(lineA, first, typeA), writeB = typeLine(lineB, second, typeB)
  const proposal = [span('greting', 'bad'), ' → ', span('greeting', 'good')]

  function logLine(row) {
    let previous
    return (t, start = 0, speaker = '', message = '', style = '') => {
      if (previous !== message) {
        const content = document.createElement('strong')
        content.className = style
        content.append(...(Array.isArray(message) ? message : [message]))
        row.replaceChildren(span(speaker), content)
        previous = message
      }
      const opacity = fade(t, start, 145)
      row.style.opacity = opacity
      row.style.transform = 'translateY(' + ((1 - opacity) * 4) + 'px)'
    }
  }
  const logA = logLine(byId('logA')), logB = logLine(byId('logB'))
  function terminal(t) {
    const task = command.slice(0, Math.floor(command.length * clamp((t - 80) / 1070)))
    if (prompt.textContent !== task) prompt.textContent = task
    prompt.classList.toggle('caret', t < 1340)
    writeA(t)
    writeB(t)
    lineA.classList.toggle('caret', t >= 1340 && t < 2530)
    lineB.classList.toggle('caret', t >= 2530 && t < 4600)

    if (t < 1280) logA(t, 0, 'Agent', 'Reading the prompt…', 'muted')
    else if (t < 4420) logA(t, 1280, 'Agent', 'Writing src/main.aivl…', 'muted')
    else if (t < errorAt) logA(t, 4420, 'Agent', 'aivk check hello')
    else if (t < 9420) logA(t, errorAt, 'Compiler', 'T001 · greting does not exist.', 'bad')
    else if (t < 11840) {
      const reply = 'Apply the fix.'
      logA(t, 9420, 'Agent', reply.slice(0, Math.floor(reply.length * clamp((t - 9420) / 640))))
    } else logA(t, 11840, 'Agent', 'aivk run hello')

    if (t < suggestionAt) logB(t)
    else if (t < insertAt) logB(t, suggestionAt, 'Aiv Kit', proposal)
    else if (t < 11840) logB(t, fixedAt, 'Aiv Kit', '✓ Fix applied.', 'good')
    else if (t < outputAt) logB(t, 11840, 'Aiv Kit', 'Running…', 'muted')
    else logB(t, outputAt, 'Output', '✓ Hello, Ada!', 'good')
    byId('logB').dataset.state = t >= outputAt ? 'ok' : ''
  }

  const toggle = byId('toggle'), restart = byId('restart'), seek = byId('seek')
  const progress = byId('progress')
  const motion = matchMedia('(prefers-reduced-motion: reduce)')
  let time = motion.matches ? duration : 0
  let playing = !motion.matches
  let last, frame

  function draw() {
    sloth(time)
    agent(time)
    terminal(time)
    progress.style.transform = 'scaleX(' + time / duration + ')'
    progress.style.background = time >= outputAt ? '#8dcfa5' : '#e87670'
    seek.value = time
    seek.setAttribute('aria-valuetext', (time / 1000).toFixed(1) + ' of ' + duration / 1000 + ' seconds')
  }

  function tick(now) {
    time = (time + Math.max(0, now - last)) % duration
    last = now
    draw()
    frame = requestAnimationFrame(tick)
  }

  // Pause the clock while the tab is hidden, preserving the user's play state.
  function schedule() {
    cancelAnimationFrame(frame)
    if (playing && !document.hidden) {
      last = performance.now()
      frame = requestAnimationFrame(tick)
    }
  }

  function play(run, from = time) {
    playing = run
    time = run && from === duration ? 0 : from
    toggle.classList.toggle('paused', !run)
    toggle.title = run ? 'Pause' : 'Play'
    toggle.setAttribute('aria-label', toggle.title)
    draw()
    schedule()
  }

  toggle.addEventListener('click', () => play(!playing))
  restart.addEventListener('click', () => play(true, 0))
  seek.addEventListener('input', () => play(false, seek.valueAsNumber))
  document.addEventListener('keydown', event => {
    if (event.code !== 'Space' || event.target !== document.body || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
    const box = toggle.getBoundingClientRect()
    if (box.bottom < 0 || box.top > innerHeight) return
    event.preventDefault()
    if (!event.repeat) play(!playing)
  })
  document.addEventListener('visibilitychange', schedule)
  motion.addEventListener('change', () => {
    if (motion.matches) play(false, duration)
  })
  play(playing)
  toggle.hidden = restart.hidden = seek.closest('.progress').hidden = false
}
