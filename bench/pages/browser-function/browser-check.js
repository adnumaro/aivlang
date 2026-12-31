// Playwright CLI, from build/. Fulfil every load from disk, reject any other request.
async page => {
  const home = 'https://slip.invalid/'
  const files = new Map([[home, '../../ebb/reference/Programme.html'],
    [home + 'main.mjs', 'js/main.mjs'], [home + 'aiv-value.mjs', 'js/aiv-value.mjs']])
  const unexpected = []
  await page.context().route('**/*', route => {
    const request = route.request(), path = files.get(request.url())
    if (path && request.method() === 'GET') {
      files.delete(request.url())
      return route.fulfill({path, contentType: path.endsWith('.mjs') ? 'text/javascript' : 'text/html; charset=utf-8'})
    }
    unexpected.push(request.method())
    return route.abort()
  })
  await page.context().setOffline(true)
  await page.goto(home)
  await page.evaluate(async () => {
    const {messages} = await import('/main.mjs')
    const form = document.querySelector('.slip')
    form.closest('details').open = true
    const [name, email] = form.querySelectorAll('input')
    const visible = () => [...form.querySelectorAll('.error, .ready')].map(node => node.checkVisibility() ? node.textContent : '')
    const address = 'sample@example.invalid'
    const rows = [['', ''], ['   ', address], ['Sample', 'bad'], ['Sample', address]]
    const pairs = new Set()
    for (const [i, [person, contact]] of rows.entries()) {
      name.value = person
      email.value = contact
      form.requestSubmit()
      const flags = [name.validity.valid, email.validity.valid]
      pairs.add(flags.join())
      const got = messages(...flags)
      if (JSON.stringify(got) !== JSON.stringify(visible())) throw Error('Mismatch at row ' + i)
      form.reset()
      if (name.value || email.value || visible().some(Boolean)) throw Error('Reset failed')
    }
    if (pairs.size !== 4) throw Error('The inputs missed a validity pair')
  })
  if (files.size || unexpected.length || page.url() !== home) throw Error('Unexpected request or navigation')
  return 'All four rows agree with the slip. No further requests.'
}
