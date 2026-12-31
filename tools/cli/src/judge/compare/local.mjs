// Fills in one form that stays in the browser, as a person does: empty, wrong, right and cleared.
// It answers what does not show when it should, or shows when it should not. Whether the page
// asked for anything meanwhile is for the Kit to say, because a script of a page cannot know it.
async (at) => {
  const form = document.querySelectorAll("form[method=dialog]")[at];
  if (!form) return null;
  // Whatever is closed around the form is open, and nothing closes it again.
  for (let e = form.parentElement; e; e = e.parentElement) {
    e.removeAttribute("popover");
    if (e.localName === "details") {
      e.removeAttribute("name");
      e.open = true;
    }
  }
  // A field can have the name of a property of its form, so these ask the browser's own definition.
  const all = HTMLFormElement.prototype;
  const own = [...Object.getOwnPropertyDescriptor(all, "elements").get.call(form)];
  const found = [];
  const send = own.find((e) => e.matches("button") && e.type === "submit");
  const clear = own.find((e) => e.matches("button") && e.type === "reset");
  const place = (e) => e.closest("[data-aiv-place]")?.dataset.aivPlace;
  // Each control or group of choices with the words for a mistake in it.
  const fields = own.flatMap((e) => {
    const ids = (e.getAttribute("aria-describedby") ?? "").split(" ").filter((id) => id.endsWith("-error"));
    const words = ids.length && document.getElementById(ids.at(-1));
    return words ? [{ e, words, name: e.name || e.querySelector("[name]")?.name || "", needed: e.required || e.hasAttribute("aria-required") }] : [];
  });
  const shows = ({ words }) => words.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && words.innerText.trim() !== "";
  const tell = (what, field) => found.push({ what, field: field.name, place: place(field.e) });
  const type = (e, text) => {
    e.focus();
    e.value = text;
    e.dispatchEvent(new InputEvent("input", { bubbles: true, data: text, inputType: "insertText" }));
    e.dispatchEvent(new Event("change", { bubbles: true }));
  };
  const written = (e) => e.matches("input, textarea") && !/^(checkbox|radio|hidden)$/.test(e.type);
  const number = (e) => e.inputMode === "numeric" || /\\d/.test(e.pattern);
  // A field for a number says so by its pattern. Only spaces are no name, and letters no address.
  const right = (e) => ({ email: "abc@example.org", url: "https://example.org/", date: "2027-09-03" })[e.type] ?? (number(e) ? "12" : "Abc 12");
  const wrong = (e) => (/^(email|url)$/.test(e.type) || number(e) ? "Abc 12" : e.required && e.pattern ? "   " : undefined);
  const texts = own.filter(written);

  for (const field of fields) if (shows(field)) tell("rest", field);
  // Empty the fields that a person can clear. A radio group or a select with an initial
  // choice and no blank option can already be valid, even when it is required.
  for (const e of texts) if (e.value) type(e, "");
  for (const e of own) {
    if (e.localName === "select" && e.value && [...e.options].some((one) => !one.value)) {
      e.value = "";
      e.dispatchEvent(new Event("change", { bubbles: true }));
    }
  }
  send?.click();
  for (const field of fields) if (field.needed && field.e.matches(":invalid") && !shows(field)) tell("empty", field);

  all.reset.call(form);
  const bad = texts.filter((e) => wrong(e) !== undefined);
  for (const e of texts) type(e, wrong(e) ?? right(e));
  send?.click();
  for (const field of fields) if (bad.includes(field.e) && !shows(field)) tell("wrong", field);

  all.reset.call(form);
  for (const e of texts) type(e, right(e));
  for (const e of own) {
    if (e.localName === "select") {
      const option = [...e.options].find((one) => one.value);
      if (option) option.selected = true;
      e.dispatchEvent(new Event("change", { bubbles: true }));
    }
    if (e.type === "radio" && e.required && !own.some((one) => one.name === e.name && one.checked)) e.click();
  }
  send?.click();
  // Enter sends the form too, also if its button is not there any more.
  all.requestSubmit.call(form);
  for (const field of fields) if (shows(field)) tell("right", field);

  if (clear) {
    clear.click();
    for (const field of fields) if (shows(field)) tell("cleared", field);
    const kept = own.find((e) => written(e) ? e.value !== e.defaultValue : e.matches("input[type=checkbox], input[type=radio]") && e.checked !== e.defaultChecked);
    if (kept) found.push({ what: "kept", field: kept.name, place: place(clear) });
  }
  // A request begins after the script that caused it.
  await new Promise((done) => setTimeout(done, 100));
  return { found, place: place(form) };
}
