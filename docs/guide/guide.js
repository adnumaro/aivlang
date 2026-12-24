// The menu works without this file. It adds folding, filtering, tabs and copying.
const all = (selector, inside = document) => [...inside.querySelectorAll(selector)];
const menu = document.querySelector('#menu');
const lists = all('.list', menu), tabs = all('.tabs a', menu);
const field = menu.querySelector('input'), none = menu.querySelector('#menu-none');
document.documentElement.classList.add('ready');
field.parentElement.hidden = false;

function choose(name) {
  for (const list of lists) list.hidden = list.id !== 'tab-' + name;
  for (const tab of tabs) tab.dataset.tab === name ? tab.setAttribute('aria-current', 'true') : tab.removeAttribute('aria-current');
}
for (const tab of tabs) tab.addEventListener('click', event => {
  event.preventDefault();
  field.value = '';
  filter();
  choose(tab.dataset.tab);
});

for (const button of all('li button', menu)) button.addEventListener('click', () => {
  const open = button.getAttribute('aria-expanded') !== 'true';
  button.setAttribute('aria-expanded', open);
  button.parentElement.nextElementSibling.hidden = !open;
});

const start = tabs.find(tab => tab.hasAttribute('aria-current')).dataset.tab;
// While there is a text to look for, show the matches of both tabs with their parents.
function filter() {
  const text = field.value.trim().toLowerCase();
  menu.classList.toggle('filtering', !!text);
  for (const item of all('li', menu)) item.classList.toggle('miss', !!text && !item.textContent.toLowerCase().includes(text));
  for (const section of all('section', menu)) section.classList.toggle('miss', !!text && !section.querySelector('li:not(.miss)'));
  none.hidden = !text || !!menu.querySelector('li:not(.miss)');
  if (text) for (const list of lists) list.hidden = false;
}
field.addEventListener('input', () => {
  filter();
  if (!field.value.trim()) choose(start);
});

const open = menu.querySelector('#menu-open');
open.addEventListener('click', () => {
  open.setAttribute('aria-expanded', menu.classList.toggle('open'));
});
menu.querySelector('nav').addEventListener('click', event => {
  if (event.target.closest('a')) menu.classList.remove('open'), open.setAttribute('aria-expanded', 'false');
});

for (const block of all('.example')) {
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'copy';
  button.textContent = 'Copy';
  button.addEventListener('click', async () => {
    await navigator.clipboard.writeText(block.querySelector('code').textContent + '\n');
    button.textContent = 'Copied';
    setTimeout(() => button.textContent = 'Copy', 1500);
  });
  block.append(button);
}
const here = menu.querySelector('.list:not([hidden]) [aria-current="page"]');
// Move the menu alone. scrollIntoView would move the page too.
const nav = menu.querySelector('nav');
if (here) nav.scrollTop = here.getBoundingClientRect().top - nav.getBoundingClientRect().top - nav.clientHeight / 3;
