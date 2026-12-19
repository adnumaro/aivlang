;(function () {
  const panel = document.getElementById('diagram2');
  if (!panel) return;
  const details = {
    both: ['Delegated access', 'All three modules import aiv/store/chapters. Only narrative/publish can call chapters.get or chapters.put.'],
    grants: ['Direct permissions', 'The service’s grants also allow it to import aiv/store/chapters. Constructing a key or inspecting a receipt needs no grant.'],
    effects: ['Possible effects', 'main.main declares Read<chapters> and Write<chapters> because it calls narrative/publish.run. A duplicate request can return without writing.']
  };
  const buttons = panel.querySelectorAll('button[data-view]');
  const note = document.getElementById('aivmap-detail');
  buttons.forEach(button => button.addEventListener('click', () => {
    const view = button.dataset.view;
    panel.dataset.view = view;
    buttons.forEach(b => b.setAttribute('aria-pressed', String(b === button)));
    const lead = document.createElement('b');
    lead.textContent = details[view][0];
    note.replaceChildren(lead, document.createTextNode(' ' + details[view][1]));
  }));
})();
