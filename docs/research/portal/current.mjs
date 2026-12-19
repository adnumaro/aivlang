// The offline guide accepts a small Markdown subset. Raw HTML is always text.
export function escape(text) {
  return text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');
}

export function snippet(text, label) {
  return `<div class="snippet"><div class="codehead">${escape(label)}<button class="copy js">Copy</button></div><pre tabindex="0"><code>${escape(text)}</code></pre></div>`;
}

function slug(title) {
  return title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
}

function inline(text, link) {
  const tokens = /`([^`]+)`|\[([^\]]+)\]\(([^)\s]+)\)|\*\*([^*]+)\*\*|\*([^*]+)\*/g;
  let html = '', start = 0;
  for (const match of text.matchAll(tokens)) {
    const [whole, code, label, href, bold, emphasis] = match;
    html += escape(text.slice(start, match.index));
    if (code) html += `<code>${escape(code)}</code>`;
    else if (href) html += `<a href="${escape(link(href))}">${inline(label, link)}</a>`;
    else if (bold) html += `<strong>${inline(bold, link)}</strong>`;
    else html += `<em>${escape(emphasis)}</em>`;
    start = match.index + whole.length;
  }
  return html + escape(text.slice(start));
}

function columns(line) {
  const cells = [''];
  for (const [part] of line.trim().replace(/^\||\|$/g, '').matchAll(/`[^`]+`|\\\||[^|`\\]+|./g)) {
    if (part === '|') cells.push('');
    else cells[cells.length - 1] += part === '\\|' ? '|' : part;
  }
  return cells.map(text => text.trim());
}

const heading = /^(#{1,6})\s+(.+)$/;
const list = /^\s*([-*+]|\d+[.)])\s+(.+)$/;
const fence = /^```\s*(.*)$/;
const isTable = (line, separator) => line.includes('|') && separator?.includes('|')
  && columns(separator).every(cell => /^:?-{2,}:?$/.test(cell));

export function renderCurrent(markdown, resolve, chapter = "current") {
  const lines = markdown.replaceAll('\r\n', '\n').trim().split('\n');
  if (!lines[0].startsWith('# ')) throw Error('Chapter needs a title beginning with #');
  const sections = [], blocks = [], ids = new Set();
  const render = text => inline(text, href => {
    if (href.startsWith('#') && lines.some(line => heading.test(line) && slug(line) === href.slice(1))) {
      return '#' + chapter + '-' + href.slice(1);
    }
    return resolve(href);
  });

  for (let i = 0; i < lines.length;) {
    const line = lines[i++];
    if (!line.trim()) continue;
    if (fence.test(line)) {
      const language = line.match(fence)[1].trim(), code = [];
      while (i < lines.length && lines[i].trim() !== '```') code.push(lines[i++]);
      if (i === lines.length) throw Error('Unclosed code fence in chapter');
      i++;
      if (language === 'diagram') {
        const steps = code.filter(step => step.trim()).map(step => {
          const [name, ...detail] = step.split('|');
          const note = detail.length ? `<span>${render(detail.join('|').trim())}</span>` : '';
          return `<li><b>${render(name.trim())}</b>${note}</li>`;
        });
        blocks.push(`<figure class="pipeline"><ol>${steps.join('')}</ol></figure>`);
      } else {
        blocks.push(snippet(code.join('\n') + '\n', language || 'Example'));
      }
    } else if (heading.test(line)) {
      const [, marks, title] = line.match(heading), tag = 'h' + marks.length;
      const id = chapter + '-' + slug(title);
      if (ids.has(id)) throw Error(`Duplicate heading in chapter · ${title}`);
      ids.add(id);
      if (marks.length === 2) sections.push(`<a href="#${id}">${render(title)}</a>`);
      const anchor = marks.length === 1 ? '' : `<a aria-label="Link to section" class="anchor" href="#${id}">§</a>`;
      blocks.push(`<${tag} id="${id}">${render(title)}${anchor}</${tag}>`);
    } else if (isTable(line, lines[i])) {
      const header = columns(line), rows = [];
      i++;
      while (i < lines.length && lines[i].includes('|')) {
        const row = columns(lines[i++]);
        if (row.length !== header.length) throw Error(`Table width mismatch in chapter at line ${i}`);
        const cells = row.map((cell, j) => `<td data-label="${escape(header[j])}">${render(cell)}</td>`);
        rows.push(`<tr>${cells.join('')}</tr>`);
      }
      const labels = header.map(cell => `<th>${render(cell)}</th>`).join('');
      blocks.push(`<div class="table"><table class="stack"><thead><tr>${labels}</tr></thead><tbody>${rows.join('')}</tbody></table></div>`);
    } else if (list.test(line)) {
      const ordered = /^\s*\d/.test(line), tag = ordered ? 'ol' : 'ul', items = [];
      i--;
      while (i < lines.length && list.test(lines[i]) && /^\s*\d/.test(lines[i]) === ordered) {
        let item = lines[i++].match(list)[2];
        while (i < lines.length && /^ {2,}\S/.test(lines[i]) && !list.test(lines[i])) item += ' ' + lines[i++].trim();
        items.push(`<li>${render(item)}</li>`);
      }
      blocks.push(`<${tag}>${items.join('')}</${tag}>`);
    } else if (line.startsWith('> ')) {
      blocks.push(`<blockquote><p>${render(line.slice(2))}</p></blockquote>`);
    } else {
      const paragraph = [line];
      while (i < lines.length && lines[i].trim() && !heading.test(lines[i]) && !fence.test(lines[i])
        && !list.test(lines[i]) && !lines[i].startsWith('> ') && !isTable(lines[i], lines[i + 1])) {
        paragraph.push(lines[i++]);
      }
      const intro = blocks.length === 1 ? ' class="intro"' : '';
      blocks.push(`<p${intro}>${render(paragraph.join(' '))}</p>`);
    }
  }
  const contents = sections.length ? `<details class="contents"><summary>On this page</summary><div>${sections.join('')}</div></details>` : '';
  return {contents, body: blocks.join('\n')};
}
